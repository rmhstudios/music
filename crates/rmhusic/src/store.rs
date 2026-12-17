//! Local SQLite mirror of the iCloud Music Library, plus the outbox of
//! changes waiting to be sent to Apple and the index of local lossless files.

use anyhow::Result;
use apple_music_api::{Album, Artist, Playlist, Song};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SongRow {
    /// Library id (`i.…`) for library songs, catalog id otherwise.
    pub id: String,
    pub catalog_id: Option<String>,
    pub name: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: Option<u64>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub genre: Option<String>,
    pub release_date: Option<String>,
    pub date_added: Option<String>,
    pub artwork_url: Option<String>,
    pub isrc: Option<String>,
    /// Comma-separated Apple audio traits: `lossless`, `hi-res-lossless`, `atmos`…
    pub audio_traits: String,
    pub preview_url: Option<String>,
    pub content_rating: Option<String>,
}

impl SongRow {
    pub fn from_resource(song: &Song) -> Self {
        let a = song.attributes.clone().unwrap_or_default();
        let cat = song.catalog_attributes();
        let traits = if a.audio_traits.is_empty() {
            cat.as_ref()
                .map(|c| c.audio_traits.clone())
                .unwrap_or_default()
        } else {
            a.audio_traits.clone()
        };
        let preview = a
            .previews
            .first()
            .or_else(|| cat.as_ref().and_then(|c| c.previews.first()))
            .map(|p| p.url.clone());
        SongRow {
            id: song.id.clone(),
            catalog_id: song.catalog_id(),
            name: a.name,
            artist: a.artist_name,
            album: a.album_name.unwrap_or_default(),
            duration_ms: a.duration_in_millis,
            track_number: a.track_number,
            disc_number: a.disc_number,
            genre: a.genre_names.first().cloned(),
            release_date: a.release_date,
            date_added: a.date_added,
            artwork_url: a.artwork.map(|w| w.url),
            isrc: a.isrc.or_else(|| cat.as_ref().and_then(|c| c.isrc.clone())),
            audio_traits: traits.join(","),
            preview_url: preview,
            content_rating: a.content_rating,
        }
    }

    pub fn has_trait(&self, t: &str) -> bool {
        self.audio_traits.split(',').any(|x| x == t)
    }

    /// Short quality badge from Apple's audio traits.
    pub fn quality_badge(&self) -> &'static str {
        if self.has_trait("hi-res-lossless") {
            "Hi-Res"
        } else if self.has_trait("lossless") {
            "Lossless"
        } else if self.has_trait("atmos") {
            "Atmos"
        } else {
            ""
        }
    }

    /// The id MusicKit should play.
    pub fn play_id(&self) -> &str {
        self.catalog_id.as_deref().unwrap_or(&self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AlbumRow {
    pub id: String,
    pub catalog_id: Option<String>,
    pub name: String,
    pub artist: String,
    pub track_count: Option<u32>,
    pub release_date: Option<String>,
    pub date_added: Option<String>,
    pub genre: Option<String>,
    pub artwork_url: Option<String>,
}

impl AlbumRow {
    pub fn from_resource(album: &Album) -> Self {
        let a = album.attributes.clone().unwrap_or_default();
        AlbumRow {
            id: album.id.clone(),
            catalog_id: a
                .play_params
                .as_ref()
                .and_then(|p| p.catalog_id.clone())
                .or_else(|| (!album.kind.starts_with("library-")).then(|| album.id.clone())),
            name: a.name,
            artist: a.artist_name,
            track_count: a.track_count,
            release_date: a.release_date,
            date_added: a.date_added,
            genre: a.genre_names.first().cloned(),
            artwork_url: a.artwork.map(|w| w.url),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ArtistRow {
    pub id: String,
    pub name: String,
}

impl ArtistRow {
    pub fn from_resource(artist: &Artist) -> Self {
        ArtistRow {
            id: artist.id.clone(),
            name: artist
                .attributes
                .as_ref()
                .map(|a| a.name.clone())
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PlaylistRow {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub can_edit: bool,
    pub date_added: Option<String>,
    pub last_modified: Option<String>,
    pub artwork_url: Option<String>,
    /// Catalog id, for playlists you subscribed to from Apple Music.
    pub catalog_id: Option<String>,
}

impl PlaylistRow {
    pub fn from_resource(p: &Playlist) -> Self {
        let a = p.attributes.clone().unwrap_or_default();
        PlaylistRow {
            id: p.id.clone(),
            name: a.name,
            description: a.description.and_then(|d| d.standard.or(d.short)),
            can_edit: a.can_edit.unwrap_or(false),
            date_added: a.date_added,
            last_modified: a.last_modified_date,
            artwork_url: a.artwork.map(|w| w.url),
            catalog_id: a.play_params.and_then(|pp| pp.global_id.or(pp.catalog_id)),
        }
    }

    pub fn is_pending(&self) -> bool {
        self.id.starts_with("pending:")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LocalFile {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_number: Option<u32>,
    pub duration_ms: Option<u64>,
    pub isrc: Option<String>,
    pub codec: String,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub lossless: bool,
    pub mtime: i64,
}

impl LocalFile {
    /// e.g. `FLAC 24/96`.
    pub fn format_label(&self) -> String {
        match (self.bit_depth, self.sample_rate) {
            (Some(b), Some(r)) => {
                let khz = r as f64 / 1000.0;
                let khz = if (khz - khz.round()).abs() < 0.05 {
                    format!("{}", khz.round() as u32)
                } else {
                    format!("{khz:.1}")
                };
                format!("{} {b}/{khz}", self.codec)
            }
            _ => self.codec.clone(),
        }
    }
}

/// Counts of what changed in one mirrored collection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Diff {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
}

impl Diff {
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.added + self.updated + self.removed == 0
    }
}

impl std::fmt::Display for Diff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "+{} ~{} -{}", self.added, self.updated, self.removed)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutboxEntry {
    pub id: i64,
    pub op: crate::sync::PendingOp,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub failed: bool,
}

/// Shared handle to the database. Lock briefly; never across an `.await`.
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;",
        )?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < SCHEMA_VERSION {
            conn.execute_batch(include_str!("schema.sql"))?;
            conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))?;
        }
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ------------------------------------------------------------------
    // Mirroring
    // ------------------------------------------------------------------

    /// Make `table` hold exactly `rows` (keyed by id), returning what changed.
    fn mirror<T: Serialize>(
        &self,
        table: &str,
        rows: &[(String, T)],
        bind: impl Fn(&rusqlite::Transaction, &str, &T, &str) -> rusqlite::Result<()>,
    ) -> Result<Diff> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let existing: HashMap<String, String> = {
            let mut stmt = tx.prepare(&format!(
                "SELECT id, json FROM {table} WHERE id NOT LIKE 'pending:%'"
            ))?;
            let rows =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut diff = Diff::default();
        let mut seen = std::collections::HashSet::with_capacity(rows.len());
        for (id, row) in rows {
            if !seen.insert(id.as_str()) {
                continue;
            }
            let json = serde_json::to_string(row)?;
            match existing.get(id) {
                Some(old) if *old == json => continue,
                Some(_) => diff.updated += 1,
                None => diff.added += 1,
            }
            bind(&tx, id, row, &json)?;
        }
        for id in existing.keys() {
            if !seen.contains(id.as_str()) {
                tx.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
                diff.removed += 1;
            }
        }
        tx.commit()?;
        Ok(diff)
    }

    pub fn mirror_songs(&self, songs: &[SongRow]) -> Result<Diff> {
        let rows: Vec<_> = songs.iter().map(|s| (s.id.clone(), s.clone())).collect();
        self.mirror("songs", &rows, |tx, id, s, json| {
            tx.execute(
                "INSERT OR REPLACE INTO songs (id, catalog_id, name, artist, album, duration_ms, track_number,
                    disc_number, genre, release_date, date_added, artwork_url, isrc, audio_traits, preview_url,
                    content_rating, json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    id, s.catalog_id, s.name, s.artist, s.album, s.duration_ms, s.track_number, s.disc_number,
                    s.genre, s.release_date, s.date_added, s.artwork_url, s.isrc, s.audio_traits, s.preview_url,
                    s.content_rating, json
                ],
            )?;
            Ok(())
        })
    }

    pub fn mirror_albums(&self, albums: &[AlbumRow]) -> Result<Diff> {
        let rows: Vec<_> = albums.iter().map(|a| (a.id.clone(), a.clone())).collect();
        self.mirror("albums", &rows, |tx, id, a, json| {
            tx.execute(
                "INSERT OR REPLACE INTO albums (id, catalog_id, name, artist, track_count, release_date,
                    date_added, genre, artwork_url, json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![id, a.catalog_id, a.name, a.artist, a.track_count, a.release_date, a.date_added, a.genre, a.artwork_url, json],
            )?;
            Ok(())
        })
    }

    pub fn mirror_artists(&self, artists: &[ArtistRow]) -> Result<Diff> {
        let rows: Vec<_> = artists.iter().map(|a| (a.id.clone(), a.clone())).collect();
        self.mirror("artists", &rows, |tx, id, a, json| {
            tx.execute(
                "INSERT OR REPLACE INTO artists (id, name, json) VALUES (?1, ?2, ?3)",
                params![id, a.name, json],
            )?;
            Ok(())
        })
    }

    /// Mirror the playlist list. Track lists are kept for playlists whose
    /// row didn't change; removed playlists lose their tracks.
    pub fn mirror_playlists(&self, playlists: &[PlaylistRow]) -> Result<Diff> {
        let rows: Vec<_> = playlists
            .iter()
            .map(|p| (p.id.clone(), p.clone()))
            .collect();
        self.mirror("playlists", &rows, |tx, id, p, json| {
            tx.execute(
                "INSERT INTO playlists (id, name, description, can_edit, date_added, last_modified, artwork_url, catalog_id, json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET name=excluded.name, description=excluded.description,
                    can_edit=excluded.can_edit, date_added=excluded.date_added, last_modified=excluded.last_modified,
                    artwork_url=excluded.artwork_url, catalog_id=excluded.catalog_id, json=excluded.json",
                params![id, p.name, p.description, p.can_edit, p.date_added, p.last_modified, p.artwork_url, p.catalog_id, json],
            )?;
            Ok(())
        })
    }

    /// The `last_modified` value the stored track list was fetched at.
    pub fn playlist_tracks_version(&self, playlist_id: &str) -> Result<Option<String>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT tracks_version FROM playlists WHERE id = ?1",
                [playlist_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    pub fn set_playlist_tracks(
        &self,
        playlist_id: &str,
        tracks: &[SongRow],
        version: Option<&str>,
    ) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
        )?;
        for (pos, t) in tracks.iter().enumerate() {
            tx.execute(
                "INSERT INTO playlist_tracks (playlist_id, position, json) VALUES (?1, ?2, ?3)",
                params![playlist_id, pos as i64, serde_json::to_string(t)?],
            )?;
        }
        tx.execute(
            "UPDATE playlists SET tracks_version = ?2 WHERE id = ?1",
            params![playlist_id, version.unwrap_or("")],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn append_playlist_tracks(&self, playlist_id: &str, tracks: &[SongRow]) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let start: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
            |r| r.get(0),
        )?;
        for (i, t) in tracks.iter().enumerate() {
            tx.execute(
                "INSERT INTO playlist_tracks (playlist_id, position, json) VALUES (?1, ?2, ?3)",
                params![playlist_id, start + i as i64, serde_json::to_string(t)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Queries
    // ------------------------------------------------------------------

    pub fn songs(&self) -> Result<Vec<SongRow>> {
        self.json_rows(
            "SELECT json FROM songs ORDER BY artist COLLATE NOCASE, album COLLATE NOCASE,
                    COALESCE(disc_number, 1), COALESCE(track_number, 0), name COLLATE NOCASE",
            [],
        )
    }

    pub fn album_songs(&self, album: &AlbumRow) -> Result<Vec<SongRow>> {
        self.json_rows(
            "SELECT json FROM songs WHERE album = ?1 AND (artist = ?2 OR ?2 IN ('Various Artists', '')
                OR artist LIKE '%' || ?2 || '%')
             ORDER BY COALESCE(disc_number, 1), COALESCE(track_number, 0)",
            params![album.name, album.artist],
        )
    }

    pub fn artist_songs(&self, artist: &str) -> Result<Vec<SongRow>> {
        self.json_rows(
            "SELECT json FROM songs WHERE artist = ?1 OR artist LIKE ?1 || ' &%' OR artist LIKE ?1 || ',%'
                OR artist LIKE '%& ' || ?1 OR artist LIKE '%feat. ' || ?1 || '%'
             ORDER BY album COLLATE NOCASE, COALESCE(disc_number, 1), COALESCE(track_number, 0)",
            [artist],
        )
    }

    pub fn albums(&self) -> Result<Vec<AlbumRow>> {
        self.json_rows(
            "SELECT json FROM albums ORDER BY artist COLLATE NOCASE, name COLLATE NOCASE",
            [],
        )
    }

    pub fn artists(&self) -> Result<Vec<ArtistRow>> {
        self.json_rows("SELECT json FROM artists ORDER BY name COLLATE NOCASE", [])
    }

    pub fn playlists(&self) -> Result<Vec<PlaylistRow>> {
        self.json_rows(
            "SELECT json FROM playlists ORDER BY name COLLATE NOCASE",
            [],
        )
    }

    pub fn playlist_tracks(&self, playlist_id: &str) -> Result<Vec<SongRow>> {
        self.json_rows(
            "SELECT json FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position",
            [playlist_id],
        )
    }

    pub fn counts(&self) -> Result<(u64, u64, u64, u64)> {
        let c = self.conn();
        let n = |t: &str| -> rusqlite::Result<u64> {
            c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
        };
        Ok((n("songs")?, n("albums")?, n("artists")?, n("playlists")?))
    }

    fn json_rows<T: for<'de> Deserialize<'de>>(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
    ) -> Result<Vec<T>> {
        let conn = self.conn();
        let mut stmt = conn.prepare_cached(sql)?;
        let rows = stmt.query_map(params, |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for json in rows {
            out.push(serde_json::from_str(&json?)?);
        }
        Ok(out)
    }

    // ------------------------------------------------------------------
    // Local optimistic edits (mirrored into the outbox by `sync`)
    // ------------------------------------------------------------------

    pub fn insert_song(&self, s: &SongRow) -> Result<()> {
        self.conn().execute(
            "INSERT OR IGNORE INTO songs (id, catalog_id, name, artist, album, duration_ms, track_number,
                disc_number, genre, release_date, date_added, artwork_url, isrc, audio_traits, preview_url,
                content_rating, json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                s.id, s.catalog_id, s.name, s.artist, s.album, s.duration_ms, s.track_number, s.disc_number,
                s.genre, s.release_date, s.date_added, s.artwork_url, s.isrc, s.audio_traits, s.preview_url,
                s.content_rating, serde_json::to_string(s)?
            ],
        )?;
        Ok(())
    }

    pub fn insert_playlist(&self, p: &PlaylistRow) -> Result<()> {
        self.conn().execute(
            "INSERT OR REPLACE INTO playlists (id, name, description, can_edit, date_added, last_modified, artwork_url, catalog_id, json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![p.id, p.name, p.description, p.can_edit, p.date_added, p.last_modified, p.artwork_url, p.catalog_id, serde_json::to_string(p)?],
        )?;
        Ok(())
    }

    /// Replace a `pending:` placeholder playlist with the id Apple assigned.
    pub fn rename_playlist_id(&self, old: &str, new: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let json: Option<String> = tx
            .query_row("SELECT json FROM playlists WHERE id = ?1", [old], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(json) = json {
            let mut row: PlaylistRow = serde_json::from_str(&json)?;
            row.id = new.to_string();
            tx.execute("DELETE FROM playlists WHERE id = ?1", [new])?;
            tx.execute(
                "UPDATE playlists SET id = ?2, json = ?3 WHERE id = ?1",
                params![old, new, serde_json::to_string(&row)?],
            )?;
            tx.execute(
                "UPDATE playlist_tracks SET playlist_id = ?2 WHERE playlist_id = ?1",
                params![old, new],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Ratings
    // ------------------------------------------------------------------

    pub fn set_rating(&self, song_id: &str, value: i8) -> Result<()> {
        let c = self.conn();
        if value == 0 {
            c.execute("DELETE FROM ratings WHERE id = ?1", [song_id])?;
        } else {
            c.execute(
                "INSERT OR REPLACE INTO ratings (id, value) VALUES (?1, ?2)",
                params![song_id, value],
            )?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn rating(&self, song_id: &str) -> Result<i8> {
        Ok(self
            .conn()
            .query_row("SELECT value FROM ratings WHERE id = ?1", [song_id], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or(0))
    }

    pub fn ratings(&self) -> Result<HashMap<String, i8>> {
        let c = self.conn();
        let mut stmt = c.prepare("SELECT id, value FROM ratings")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Replace ratings for exactly these song ids with the remote values.
    pub fn mirror_ratings(
        &self,
        song_ids: &[String],
        remote: &HashMap<String, i8>,
    ) -> Result<Diff> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut diff = Diff::default();
        for id in song_ids {
            let old: Option<i8> = tx
                .query_row("SELECT value FROM ratings WHERE id = ?1", [id], |r| {
                    r.get(0)
                })
                .optional()?;
            let new = remote.get(id).copied();
            match (old, new) {
                (a, b) if a == b => {}
                (None, None) => {}
                (None, Some(v)) => {
                    tx.execute(
                        "INSERT INTO ratings (id, value) VALUES (?1, ?2)",
                        params![id, v],
                    )?;
                    diff.added += 1;
                }
                (Some(_), Some(v)) => {
                    tx.execute(
                        "UPDATE ratings SET value = ?2 WHERE id = ?1",
                        params![id, v],
                    )?;
                    diff.updated += 1;
                }
                (Some(_), None) => {
                    tx.execute("DELETE FROM ratings WHERE id = ?1", [id])?;
                    diff.removed += 1;
                }
            }
        }
        // Library songs that are gone take their ratings with them. Ratings on
        // catalog ids (rated from search results) can't be listed, so they stay.
        let stale: Vec<String> = {
            let keep: std::collections::HashSet<&str> =
                song_ids.iter().map(String::as_str).collect();
            let mut stmt = tx.prepare("SELECT id FROM ratings WHERE id LIKE 'i.%'")?;
            let ids = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ids.into_iter()
                .filter(|id| !keep.contains(id.as_str()))
                .collect()
        };
        for id in stale {
            tx.execute("DELETE FROM ratings WHERE id = ?1", [&id])?;
            diff.removed += 1;
        }
        tx.commit()?;
        Ok(diff)
    }

    // ------------------------------------------------------------------
    // Outbox
    // ------------------------------------------------------------------

    pub fn enqueue(&self, op: &crate::sync::PendingOp) -> Result<i64> {
        let c = self.conn();
        c.execute(
            "INSERT INTO outbox (op, created_at) VALUES (?1, strftime('%s','now'))",
            [serde_json::to_string(op)?],
        )?;
        Ok(c.last_insert_rowid())
    }

    pub fn outbox(&self, include_failed: bool) -> Result<Vec<OutboxEntry>> {
        let c = self.conn();
        let mut stmt = c.prepare(
            "SELECT id, op, attempts, last_error, failed FROM outbox WHERE failed = 0 OR ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([include_failed], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, u32>(2)?,
                r.get(3)?,
                r.get::<_, bool>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, op, attempts, last_error, failed) = row?;
            out.push(OutboxEntry {
                id,
                op: serde_json::from_str(&op)?,
                attempts,
                last_error,
                failed,
            });
        }
        Ok(out)
    }

    pub fn update_outbox_op(&self, id: i64, op: &crate::sync::PendingOp) -> Result<()> {
        self.conn().execute(
            "UPDATE outbox SET op = ?2 WHERE id = ?1",
            params![id, serde_json::to_string(op)?],
        )?;
        Ok(())
    }

    pub fn complete_outbox(&self, id: i64) -> Result<()> {
        self.conn()
            .execute("DELETE FROM outbox WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn fail_outbox(&self, id: i64, error: &str, permanent: bool) -> Result<()> {
        self.conn().execute(
            "UPDATE outbox SET attempts = attempts + 1, last_error = ?2, failed = ?3 WHERE id = ?1",
            params![id, error, permanent],
        )?;
        Ok(())
    }

    pub fn clear_failed_outbox(&self) -> Result<usize> {
        Ok(self
            .conn()
            .execute("DELETE FROM outbox WHERE failed = 1", [])?)
    }

    // ------------------------------------------------------------------
    // Local lossless files
    // ------------------------------------------------------------------

    pub fn local_file_mtimes(&self) -> Result<HashMap<PathBuf, i64>> {
        let c = self.conn();
        let mut stmt = c.prepare("SELECT path, mtime FROM local_files")?;
        let rows = stmt.query_map([], |r| {
            Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn upsert_local_file(&self, f: &LocalFile) -> Result<()> {
        self.conn().execute(
            "INSERT OR REPLACE INTO local_files (path, mtime, json) VALUES (?1, ?2, ?3)",
            params![f.path.to_string_lossy(), f.mtime, serde_json::to_string(f)?],
        )?;
        Ok(())
    }

    pub fn remove_local_files_not_in(
        &self,
        keep: &std::collections::HashSet<PathBuf>,
    ) -> Result<usize> {
        let existing: Vec<PathBuf> = self.local_file_mtimes()?.into_keys().collect();
        let c = self.conn();
        let mut n = 0;
        for p in existing {
            if !keep.contains(&p) {
                c.execute(
                    "DELETE FROM local_files WHERE path = ?1",
                    [p.to_string_lossy()],
                )?;
                n += 1;
            }
        }
        Ok(n)
    }

    pub fn local_files(&self) -> Result<Vec<LocalFile>> {
        self.json_rows("SELECT json FROM local_files ORDER BY path", [])
    }

    pub fn set_local_matches(&self, matches: &[(String, PathBuf)]) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM local_matches", [])?;
        for (song, path) in matches {
            tx.execute(
                "INSERT OR REPLACE INTO local_matches (song_id, path) VALUES (?1, ?2)",
                params![song, path.to_string_lossy()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Song id (library or catalog id) → local file, for every match.
    pub fn local_matches(&self) -> Result<HashMap<String, LocalFile>> {
        let c = self.conn();
        let mut stmt = c.prepare(
            "SELECT m.song_id, f.json FROM local_matches m JOIN local_files f ON f.path = m.path",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = HashMap::new();
        for row in rows {
            let (id, json) = row?;
            out.insert(id, serde_json::from_str(&json)?);
        }
        Ok(out)
    }

    // ------------------------------------------------------------------
    // Key/value metadata
    // ------------------------------------------------------------------

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn()
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn().execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    /// Forget everything synced from the account (used on sign-out).
    pub fn wipe_library(&self) -> Result<()> {
        self.conn().execute_batch(
            "DELETE FROM playlist_tracks; DELETE FROM playlists; DELETE FROM songs; DELETE FROM albums;
             DELETE FROM artists; DELETE FROM ratings; DELETE FROM outbox; DELETE FROM local_matches;
             DELETE FROM meta;",
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn song(id: &str, name: &str) -> SongRow {
        SongRow {
            id: id.into(),
            name: name.into(),
            artist: "Artist".into(),
            album: "Album".into(),
            ..Default::default()
        }
    }

    #[test]
    fn mirror_reports_adds_updates_and_removals() {
        let store = Store::open_in_memory().unwrap();
        let d = store
            .mirror_songs(&[song("i.1", "A"), song("i.2", "B")])
            .unwrap();
        assert_eq!(
            d,
            Diff {
                added: 2,
                updated: 0,
                removed: 0
            }
        );

        let d = store
            .mirror_songs(&[song("i.1", "A"), song("i.2", "B")])
            .unwrap();
        assert!(d.is_empty());

        let d = store
            .mirror_songs(&[song("i.1", "A2"), song("i.3", "C")])
            .unwrap();
        assert_eq!(
            d,
            Diff {
                added: 1,
                updated: 1,
                removed: 1
            }
        );
        let names: Vec<_> = store.songs().unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["A2", "C"]);
    }

    #[test]
    fn playlist_tracks_survive_unchanged_playlist_mirror() {
        let store = Store::open_in_memory().unwrap();
        let p = PlaylistRow {
            id: "p.1".into(),
            name: "Mix".into(),
            last_modified: Some("t1".into()),
            ..Default::default()
        };
        store.mirror_playlists(std::slice::from_ref(&p)).unwrap();
        store
            .set_playlist_tracks("p.1", &[song("i.1", "A"), song("i.2", "B")], Some("t1"))
            .unwrap();
        store.mirror_playlists(std::slice::from_ref(&p)).unwrap();
        assert_eq!(store.playlist_tracks("p.1").unwrap().len(), 2);
        assert_eq!(
            store.playlist_tracks_version("p.1").unwrap().as_deref(),
            Some("t1")
        );

        store.mirror_playlists(&[]).unwrap();
        assert!(
            store.playlist_tracks("p.1").unwrap().is_empty(),
            "cascade delete"
        );
    }

    #[test]
    fn pending_playlist_is_renamed_and_not_mirrored_away() {
        let store = Store::open_in_memory().unwrap();
        store
            .insert_playlist(&PlaylistRow {
                id: "pending:1".into(),
                name: "New".into(),
                can_edit: true,
                ..Default::default()
            })
            .unwrap();
        store
            .append_playlist_tracks("pending:1", &[song("1", "A")])
            .unwrap();
        store.mirror_playlists(&[]).unwrap();
        assert_eq!(store.playlists().unwrap().len(), 1);
        store.rename_playlist_id("pending:1", "p.real").unwrap();
        let p = store.playlists().unwrap();
        assert_eq!(p[0].id, "p.real");
        assert_eq!(store.playlist_tracks("p.real").unwrap().len(), 1);
    }

    #[test]
    fn ratings_mirror() {
        let store = Store::open_in_memory().unwrap();
        store.set_rating("i.1", 1).unwrap();
        store.set_rating("i.2", -1).unwrap();
        let remote: HashMap<_, _> = [("i.2".to_string(), 1i8), ("i.3".to_string(), 1i8)].into();
        let d = store
            .mirror_ratings(&["i.1".into(), "i.2".into(), "i.3".into()], &remote)
            .unwrap();
        assert_eq!(
            d,
            Diff {
                added: 1,
                updated: 1,
                removed: 1
            }
        );
        assert_eq!(store.rating("i.1").unwrap(), 0);
        assert_eq!(store.rating("i.2").unwrap(), 1);
    }

    #[test]
    fn format_label() {
        let f = LocalFile {
            codec: "FLAC".into(),
            bit_depth: Some(24),
            sample_rate: Some(96_000),
            ..Default::default()
        };
        assert_eq!(f.format_label(), "FLAC 24/96");
        let f = LocalFile {
            codec: "ALAC".into(),
            bit_depth: Some(16),
            sample_rate: Some(44_100),
            ..Default::default()
        };
        assert_eq!(f.format_label(), "ALAC 16/44.1");
    }
}
