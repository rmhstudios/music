//! Two-way library sync.
//!
//! * **Push**: edits made in rmhusic (add to library, new playlists, adding
//!   tracks, love/dislike) are applied to the local mirror right away and
//!   queued in the outbox. Each sync sends the outbox to Apple first, in order.
//! * **Pull**: the whole library is then fetched and the local mirror made to
//!   match it exactly, removals included, so changes made on an iPhone, a Mac or
//!   music.apple.com show up here. Playlist track lists are only fetched again
//!   when Apple reports a new `lastModifiedDate` for the playlist.

use anyhow::Result;
use apple_music_api::client::TrackRef;
use apple_music_api::{ApiError, AppleMusicClient, RatingTarget};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;

use crate::store::{AlbumRow, ArtistRow, Diff, PlaylistRow, SongRow, Store};

/// A change waiting to be sent to Apple.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PendingOp {
    AddToLibrary {
        #[serde(default)]
        songs: Vec<String>,
        #[serde(default)]
        albums: Vec<String>,
        #[serde(default)]
        playlists: Vec<String>,
    },
    CreatePlaylist {
        /// Placeholder id (`pending:…`) used locally until Apple assigns one.
        local_id: String,
        name: String,
        description: Option<String>,
        tracks: Vec<String>,
    },
    AddToPlaylist {
        playlist_id: String,
        tracks: Vec<String>,
    },
    /// `value` is 1 (love), -1 (dislike) or 0 (clear).
    SetRating { song_id: String, value: i8 },
}

impl PendingOp {
    pub fn describe(&self) -> String {
        match self {
            PendingOp::AddToLibrary {
                songs,
                albums,
                playlists,
            } => {
                format!(
                    "add {} song(s), {} album(s), {} playlist(s) to library",
                    songs.len(),
                    albums.len(),
                    playlists.len()
                )
            }
            PendingOp::CreatePlaylist { name, tracks, .. } => {
                format!("create playlist \"{name}\" ({} tracks)", tracks.len())
            }
            PendingOp::AddToPlaylist {
                playlist_id,
                tracks,
            } => format!("add {} track(s) to {playlist_id}", tracks.len()),
            PendingOp::SetRating { song_id, value } => {
                let what = match value {
                    1 => "love",
                    -1 => "dislike",
                    _ => "clear rating of",
                };
                format!("{what} {song_id}")
            }
        }
    }
}

/// The remote side of the sync. Implemented by [`AppleMusicClient`]; tests use a fake.
pub trait Remote: Sync {
    fn songs(&self) -> impl Future<Output = Result<Vec<SongRow>, ApiError>> + Send;
    fn albums(&self) -> impl Future<Output = Result<Vec<AlbumRow>, ApiError>> + Send;
    fn artists(&self) -> impl Future<Output = Result<Vec<ArtistRow>, ApiError>> + Send;
    fn playlists(&self) -> impl Future<Output = Result<Vec<PlaylistRow>, ApiError>> + Send;
    fn playlist_tracks(
        &self,
        id: &str,
    ) -> impl Future<Output = Result<Vec<SongRow>, ApiError>> + Send;
    fn song_ratings(
        &self,
        ids: &[String],
    ) -> impl Future<Output = Result<HashMap<String, i8>, ApiError>> + Send;
    /// Apply one change; for `CreatePlaylist`, returns the new playlist id.
    fn apply(
        &self,
        op: &PendingOp,
    ) -> impl Future<Output = Result<Option<String>, ApiError>> + Send;
}

impl Remote for AppleMusicClient {
    async fn songs(&self) -> Result<Vec<SongRow>, ApiError> {
        Ok(self
            .library_songs(|_, _| {})
            .await?
            .iter()
            .map(SongRow::from_resource)
            .collect())
    }
    async fn albums(&self) -> Result<Vec<AlbumRow>, ApiError> {
        Ok(self
            .library_albums(|_, _| {})
            .await?
            .iter()
            .map(AlbumRow::from_resource)
            .collect())
    }
    async fn artists(&self) -> Result<Vec<ArtistRow>, ApiError> {
        Ok(self
            .library_artists(|_, _| {})
            .await?
            .iter()
            .map(ArtistRow::from_resource)
            .collect())
    }
    async fn playlists(&self) -> Result<Vec<PlaylistRow>, ApiError> {
        Ok(self
            .library_playlists(|_, _| {})
            .await?
            .iter()
            .map(PlaylistRow::from_resource)
            .collect())
    }
    async fn playlist_tracks(&self, id: &str) -> Result<Vec<SongRow>, ApiError> {
        Ok(self
            .library_playlist_tracks(id)
            .await?
            .iter()
            .map(SongRow::from_resource)
            .collect())
    }
    async fn song_ratings(&self, ids: &[String]) -> Result<HashMap<String, i8>, ApiError> {
        let (library, catalog): (Vec<String>, Vec<String>) =
            ids.iter().cloned().partition(|id| id.starts_with("i."));
        let mut out = self.ratings_for("library-songs", &library).await?;
        out.extend(self.ratings_for("songs", &catalog).await?);
        Ok(out)
    }
    async fn apply(&self, op: &PendingOp) -> Result<Option<String>, ApiError> {
        match op {
            PendingOp::AddToLibrary {
                songs,
                albums,
                playlists,
            } => {
                self.add_to_library(songs, albums, playlists).await?;
                Ok(None)
            }
            PendingOp::CreatePlaylist {
                name,
                description,
                tracks,
                ..
            } => {
                let refs: Vec<TrackRef> = tracks.iter().map(|t| TrackRef::song(t)).collect();
                let p = self
                    .create_library_playlist(name, description.as_deref(), &refs)
                    .await?;
                Ok(Some(p.id))
            }
            PendingOp::AddToPlaylist {
                playlist_id,
                tracks,
            } => {
                let refs: Vec<TrackRef> = tracks.iter().map(|t| TrackRef::song(t)).collect();
                self.add_tracks_to_library_playlist(playlist_id, &refs)
                    .await?;
                Ok(None)
            }
            PendingOp::SetRating { song_id, value } => {
                let target = RatingTarget::for_song_id(song_id);
                if *value == 0 {
                    self.clear_rating(&target).await?;
                } else {
                    self.set_rating(&target, *value).await?;
                }
                Ok(None)
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SyncReport {
    pub pushed: usize,
    pub push_failures: Vec<String>,
    pub songs: Diff,
    pub albums: Diff,
    pub artists: Diff,
    pub playlists: Diff,
    pub playlist_tracks_refreshed: usize,
    pub ratings: Diff,
}

impl std::fmt::Display for SyncReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "pushed {} · songs {} · albums {} · artists {} · playlists {} ({} track lists refreshed) · ratings {}",
            self.pushed, self.songs, self.albums, self.artists, self.playlists, self.playlist_tracks_refreshed, self.ratings
        )?;
        if !self.push_failures.is_empty() {
            write!(f, " · {} change(s) rejected", self.push_failures.len())?;
        }
        Ok(())
    }
}

/// Progress messages for the UI.
pub type Progress<'a> = &'a (dyn Fn(&str) + Send + Sync);

pub struct SyncOptions {
    pub ratings: bool,
}

/// Send the outbox to Apple, in order. Stops at the first transient error
/// (offline, rate-limited) so ordering is kept; permanently rejected changes
/// are marked failed and skipped.
pub async fn push<R: Remote>(remote: &R, store: &Store, report: &mut SyncReport) -> Result<()> {
    let mut entries = store.outbox(false)?;
    let mut renames: HashMap<String, String> = HashMap::new();
    for i in 0..entries.len() {
        let entry = entries[i].clone();
        let mut op = entry.op.clone();
        if let PendingOp::AddToPlaylist { playlist_id, .. } = &mut op {
            if let Some(real) = renames.get(playlist_id) {
                *playlist_id = real.clone();
            }
        }
        match remote.apply(&op).await {
            Ok(new_id) => {
                store.complete_outbox(entry.id)?;
                report.pushed += 1;
                if let (PendingOp::CreatePlaylist { local_id, .. }, Some(real)) = (&op, new_id) {
                    store.rename_playlist_id(local_id, &real)?;
                    // Point later queued edits at the real playlist.
                    for later in entries.iter_mut().skip(i + 1) {
                        if let PendingOp::AddToPlaylist { playlist_id, .. } = &mut later.op {
                            if playlist_id == local_id {
                                *playlist_id = real.clone();
                                store.update_outbox_op(later.id, &later.op)?;
                            }
                        }
                    }
                    renames.insert(local_id.clone(), real);
                }
            }
            Err(e) if e.is_transient() => {
                store.fail_outbox(entry.id, &e.to_string(), false)?;
                return Err(e.into());
            }
            Err(e @ (ApiError::Unauthorized { .. } | ApiError::NotSignedIn)) => {
                store.fail_outbox(entry.id, &e.to_string(), false)?;
                return Err(e.into());
            }
            Err(e) => {
                store.fail_outbox(entry.id, &e.to_string(), true)?;
                if let PendingOp::CreatePlaylist { local_id, .. } = &op {
                    store
                        .rename_playlist_id(local_id, &format!("failed:{local_id}"))
                        .ok();
                }
                report.push_failures.push(format!("{}: {e}", op.describe()));
            }
        }
    }
    Ok(())
}

/// Full two-way sync: push the outbox, then mirror the remote library.
pub async fn sync<R: Remote>(
    remote: &R,
    store: &Store,
    opts: &SyncOptions,
    progress: Progress<'_>,
) -> Result<SyncReport> {
    let mut report = SyncReport::default();

    progress("sending local changes…");
    push(remote, store, &mut report).await?;

    progress("fetching library songs…");
    let songs = remote.songs().await?;
    report.songs = store.mirror_songs(&songs)?;

    progress("fetching albums…");
    report.albums = store.mirror_albums(&remote.albums().await?)?;

    progress("fetching artists…");
    report.artists = store.mirror_artists(&remote.artists().await?)?;

    progress("fetching playlists…");
    let playlists = remote.playlists().await?;
    report.playlists = store.mirror_playlists(&playlists)?;

    for (i, p) in playlists.iter().enumerate() {
        let version = p.last_modified.clone().unwrap_or_default();
        let stored = store.playlist_tracks_version(&p.id)?;
        // Without a lastModifiedDate we cannot tell, so always refresh.
        if stored.as_deref() == Some(version.as_str()) && !version.is_empty() {
            continue;
        }
        progress(&format!(
            "playlist {}/{}: {}",
            i + 1,
            playlists.len(),
            p.name
        ));
        let tracks = remote.playlist_tracks(&p.id).await?;
        store.set_playlist_tracks(&p.id, &tracks, Some(&version))?;
        report.playlist_tracks_refreshed += 1;
    }

    if opts.ratings {
        progress("fetching ratings…");
        let ids: Vec<String> = songs.iter().map(|s| s.id.clone()).collect();
        let remote_ratings = remote.song_ratings(&ids).await?;
        report.ratings = store.mirror_ratings(&ids, &remote_ratings)?;
    }

    store.set_meta("last_sync", &chrono::Utc::now().to_rfc3339())?;
    progress("sync complete");
    Ok(report)
}

/// Local edits. Each one updates the mirror at once and queues the change.
pub mod edit {
    use super::*;

    pub fn add_to_library(
        store: &Store,
        songs: &[SongRow],
        albums: &[String],
        playlists: &[String],
    ) -> Result<()> {
        let ids: Vec<String> = songs.iter().map(|s| s.play_id().to_string()).collect();
        for s in songs {
            store.insert_song(s)?;
        }
        store.enqueue(&PendingOp::AddToLibrary {
            songs: ids,
            albums: albums.to_vec(),
            playlists: playlists.to_vec(),
        })?;
        Ok(())
    }

    pub fn create_playlist(
        store: &Store,
        name: &str,
        description: Option<&str>,
        tracks: &[SongRow],
    ) -> Result<String> {
        let local_id = format!("pending:{}", chrono::Utc::now().timestamp_millis());
        store.insert_playlist(&PlaylistRow {
            id: local_id.clone(),
            name: name.to_string(),
            description: description.map(str::to_string),
            can_edit: true,
            ..Default::default()
        })?;
        store.append_playlist_tracks(&local_id, tracks)?;
        store.enqueue(&PendingOp::CreatePlaylist {
            local_id: local_id.clone(),
            name: name.to_string(),
            description: description.map(str::to_string),
            tracks: tracks.iter().map(|t| t.id.clone()).collect(),
        })?;
        Ok(local_id)
    }

    pub fn add_to_playlist(store: &Store, playlist_id: &str, tracks: &[SongRow]) -> Result<()> {
        store.append_playlist_tracks(playlist_id, tracks)?;
        store.enqueue(&PendingOp::AddToPlaylist {
            playlist_id: playlist_id.to_string(),
            tracks: tracks.iter().map(|t| t.id.clone()).collect(),
        })?;
        Ok(())
    }

    pub fn rate(store: &Store, song_id: &str, value: i8) -> Result<()> {
        store.set_rating(song_id, value)?;
        store.enqueue(&PendingOp::SetRating {
            song_id: song_id.to_string(),
            value,
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Fake {
        songs: Mutex<Vec<SongRow>>,
        playlists: Mutex<Vec<PlaylistRow>>,
        tracks: Mutex<HashMap<String, Vec<SongRow>>>,
        ratings: Mutex<HashMap<String, i8>>,
        track_fetches: Mutex<usize>,
        applied: Mutex<Vec<PendingOp>>,
        offline: Mutex<bool>,
        reject_ratings: bool,
    }

    impl Remote for Fake {
        async fn songs(&self) -> Result<Vec<SongRow>, ApiError> {
            Ok(self.songs.lock().unwrap().clone())
        }
        async fn albums(&self) -> Result<Vec<AlbumRow>, ApiError> {
            Ok(vec![])
        }
        async fn artists(&self) -> Result<Vec<ArtistRow>, ApiError> {
            Ok(vec![])
        }
        async fn playlists(&self) -> Result<Vec<PlaylistRow>, ApiError> {
            Ok(self.playlists.lock().unwrap().clone())
        }
        async fn playlist_tracks(&self, id: &str) -> Result<Vec<SongRow>, ApiError> {
            *self.track_fetches.lock().unwrap() += 1;
            Ok(self
                .tracks
                .lock()
                .unwrap()
                .get(id)
                .cloned()
                .unwrap_or_default())
        }
        async fn song_ratings(&self, _ids: &[String]) -> Result<HashMap<String, i8>, ApiError> {
            Ok(self.ratings.lock().unwrap().clone())
        }
        async fn apply(&self, op: &PendingOp) -> Result<Option<String>, ApiError> {
            if *self.offline.lock().unwrap() {
                return Err(ApiError::RateLimited);
            }
            if self.reject_ratings && matches!(op, PendingOp::SetRating { .. }) {
                return Err(ApiError::Api {
                    status: 400,
                    message: "bad".into(),
                    details: vec![],
                });
            }
            self.applied.lock().unwrap().push(op.clone());
            match op {
                PendingOp::CreatePlaylist { name, tracks, .. } => {
                    let id = format!("p.{}", name.to_lowercase());
                    self.playlists.lock().unwrap().push(PlaylistRow {
                        id: id.clone(),
                        name: name.clone(),
                        can_edit: true,
                        last_modified: Some("v1".into()),
                        ..Default::default()
                    });
                    let rows = tracks
                        .iter()
                        .map(|t| SongRow {
                            id: t.clone(),
                            ..Default::default()
                        })
                        .collect();
                    self.tracks.lock().unwrap().insert(id.clone(), rows);
                    Ok(Some(id))
                }
                PendingOp::SetRating { song_id, value } => {
                    self.ratings.lock().unwrap().insert(song_id.clone(), *value);
                    Ok(None)
                }
                _ => Ok(None),
            }
        }
    }

    fn song(id: &str) -> SongRow {
        SongRow {
            id: id.into(),
            name: id.into(),
            ..Default::default()
        }
    }

    const OPTS: SyncOptions = SyncOptions { ratings: true };

    #[tokio::test]
    async fn pull_mirrors_remote_and_skips_unchanged_playlists() {
        let store = Store::open_in_memory().unwrap();
        let fake = Fake::default();
        *fake.songs.lock().unwrap() = vec![song("i.1"), song("i.2")];
        *fake.playlists.lock().unwrap() = vec![PlaylistRow {
            id: "p.1".into(),
            name: "Mix".into(),
            last_modified: Some("v1".into()),
            ..Default::default()
        }];
        fake.tracks
            .lock()
            .unwrap()
            .insert("p.1".into(), vec![song("i.2")]);
        fake.ratings.lock().unwrap().insert("i.1".into(), 1);

        let r = sync(&fake, &store, &OPTS, &|_| {}).await.unwrap();
        assert_eq!(r.songs.added, 2);
        assert_eq!(r.playlist_tracks_refreshed, 1);
        assert_eq!(store.rating("i.1").unwrap(), 1);

        // Song deleted on another device; playlist unchanged.
        *fake.songs.lock().unwrap() = vec![song("i.2")];
        let r = sync(&fake, &store, &OPTS, &|_| {}).await.unwrap();
        assert_eq!(r.songs.removed, 1);
        assert_eq!(r.playlist_tracks_refreshed, 0);
        assert_eq!(*fake.track_fetches.lock().unwrap(), 1);
        assert_eq!(
            store.rating("i.1").unwrap(),
            0,
            "rating of removed song is dropped"
        );

        // Playlist edited elsewhere → refetched.
        fake.playlists.lock().unwrap()[0].last_modified = Some("v2".into());
        fake.tracks
            .lock()
            .unwrap()
            .insert("p.1".into(), vec![song("i.2"), song("i.2")]);
        let r = sync(&fake, &store, &OPTS, &|_| {}).await.unwrap();
        assert_eq!(r.playlist_tracks_refreshed, 1);
        assert_eq!(store.playlist_tracks("p.1").unwrap().len(), 2);
    }

    #[tokio::test]
    async fn push_creates_playlist_then_redirects_queued_adds() {
        let store = Store::open_in_memory().unwrap();
        let fake = Fake::default();
        let local = edit::create_playlist(&store, "Road", None, &[song("1")]).unwrap();
        edit::add_to_playlist(&store, &local, &[song("2")]).unwrap();
        edit::rate(&store, "i.9", -1).unwrap();

        let r = sync(&fake, &store, &OPTS, &|_| {}).await.unwrap();
        assert_eq!(r.pushed, 3);
        let applied = fake.applied.lock().unwrap().clone();
        assert_eq!(
            applied[1],
            PendingOp::AddToPlaylist {
                playlist_id: "p.road".into(),
                tracks: vec!["2".into()]
            }
        );
        let playlists = store.playlists().unwrap();
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].id, "p.road");
        assert!(store.outbox(true).unwrap().is_empty());
    }

    #[tokio::test]
    async fn offline_push_keeps_outbox_and_aborts_pull() {
        let store = Store::open_in_memory().unwrap();
        let fake = Fake::default();
        *fake.offline.lock().unwrap() = true;
        *fake.songs.lock().unwrap() = vec![song("i.1")];
        edit::rate(&store, "i.1", 1).unwrap();
        assert!(sync(&fake, &store, &OPTS, &|_| {}).await.is_err());
        assert_eq!(store.outbox(false).unwrap().len(), 1, "kept for retry");
        assert_eq!(
            store.rating("i.1").unwrap(),
            1,
            "optimistic value not clobbered"
        );

        *fake.offline.lock().unwrap() = false;
        sync(&fake, &store, &OPTS, &|_| {}).await.unwrap();
        assert!(store.outbox(false).unwrap().is_empty());
        assert_eq!(store.rating("i.1").unwrap(), 1);
    }

    #[tokio::test]
    async fn rejected_changes_are_reported_and_skipped() {
        let store = Store::open_in_memory().unwrap();
        let fake = Fake {
            reject_ratings: true,
            ..Default::default()
        };
        edit::rate(&store, "i.1", 1).unwrap();
        let r = sync(&fake, &store, &OPTS, &|_| {}).await.unwrap();
        assert_eq!(r.push_failures.len(), 1);
        assert!(store.outbox(false).unwrap().is_empty());
        assert_eq!(store.outbox(true).unwrap().len(), 1);
    }
}
