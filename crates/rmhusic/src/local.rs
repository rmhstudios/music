//! Lossless playback from audio files you own.
//!
//! Apple's lossless streams are FairPlay-encrypted, and rmhusic does not get
//! around that DRM. To hear a library song in true lossless, keep your own copy
//! (a CD rip, or a FLAC/ALAC purchase from Qobuz, Bandcamp, HDtracks and so on)
//! in a music folder. rmhusic indexes those files and matches them to library
//! songs by ISRC, or by title, artist and duration. A matched song plays from
//! the file, decoded locally at its native sample rate and bit depth.

use anyhow::Result;
use lofty::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::store::{LocalFile, SongRow, Store};

const AUDIO_EXTENSIONS: &[&str] = &[
    "flac", "m4a", "alac", "wav", "aif", "aiff", "mp3", "ogg", "opus",
];

#[derive(Debug, Default, Clone, Copy)]
pub struct ScanReport {
    pub scanned: usize,
    pub indexed: usize,
    pub unchanged: usize,
    pub removed: usize,
    pub errors: usize,
    pub lossless: usize,
    pub matched: usize,
}

impl std::fmt::Display for ScanReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} files ({} lossless), {} new/changed, {} removed, {} unreadable · {} library songs matched to local files",
            self.scanned, self.lossless, self.indexed, self.removed, self.errors, self.matched
        )
    }
}

fn collect_audio_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            if !entry.file_name().to_string_lossy().starts_with('.') {
                collect_audio_files(&path, out);
            }
        } else if ft.is_file() || ft.is_symlink() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            if ext.is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.as_str())) {
                out.push(path);
            }
        }
    }
}

fn mtime(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Read tags and stream properties of one file.
pub fn probe(path: &Path) -> Result<LocalFile> {
    let tagged = lofty::read_from_path(path)?;
    let props = tagged.properties();
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    let (codec, lossless) = match tagged.file_type() {
        lofty::file::FileType::Flac => ("FLAC".to_string(), true),
        lofty::file::FileType::Wav => ("WAV".to_string(), true),
        lofty::file::FileType::Aiff => ("AIFF".to_string(), true),
        lofty::file::FileType::Mp4 => match mp4_codec(path) {
            Some(lofty::mp4::Mp4Codec::ALAC) => ("ALAC".to_string(), true),
            Some(lofty::mp4::Mp4Codec::FLAC) => ("FLAC".to_string(), true),
            _ => ("AAC".to_string(), false),
        },
        lofty::file::FileType::Mpeg => ("MP3".to_string(), false),
        lofty::file::FileType::Vorbis => ("Vorbis".to_string(), false),
        lofty::file::FileType::Opus => ("Opus".to_string(), false),
        other => (format!("{other:?}"), false),
    };

    Ok(LocalFile {
        path: path.to_path_buf(),
        title: tag
            .and_then(|t| t.title().map(|s| s.into_owned()))
            .unwrap_or(stem),
        artist: tag
            .and_then(|t| t.artist().map(|s| s.into_owned()))
            .unwrap_or_default(),
        album: tag
            .and_then(|t| t.album().map(|s| s.into_owned()))
            .unwrap_or_default(),
        track_number: tag.and_then(|t| t.track()),
        duration_ms: Some(props.duration().as_millis() as u64).filter(|d| *d > 0),
        isrc: tag
            .and_then(|t| t.get_string(&lofty::tag::ItemKey::Isrc).map(str::to_string))
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty()),
        codec,
        sample_rate: props.sample_rate(),
        bit_depth: props.bit_depth(),
        channels: props.channels(),
        lossless,
        mtime: mtime(path),
    })
}

fn mp4_codec(path: &Path) -> Option<lofty::mp4::Mp4Codec> {
    use lofty::config::ParseOptions;
    use lofty::mp4::Mp4File;
    let mut f = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let file = Mp4File::read_from(&mut f, ParseOptions::new().read_tags(false)).ok()?;
    Some(*file.properties().codec())
}

/// Index every audio file under `dirs` (skipping unchanged ones), then re-match.
pub fn scan(
    store: &Store,
    dirs: &[PathBuf],
    progress: &dyn Fn(usize, &Path),
) -> Result<ScanReport> {
    let mut files = Vec::new();
    for d in dirs {
        collect_audio_files(d, &mut files);
    }
    let known = store.local_file_mtimes()?;
    let mut report = ScanReport {
        scanned: files.len(),
        ..Default::default()
    };
    let keep: HashSet<PathBuf> = files.iter().cloned().collect();

    for (i, path) in files.iter().enumerate() {
        if i % 25 == 0 {
            progress(i, path);
        }
        if known.get(path) == Some(&mtime(path)) {
            report.unchanged += 1;
            continue;
        }
        match probe(path) {
            Ok(f) => {
                store.upsert_local_file(&f)?;
                report.indexed += 1;
            }
            Err(e) => {
                tracing::warn!("skipping {}: {e}", path.display());
                report.errors += 1;
            }
        }
    }
    report.removed = store.remove_local_files_not_in(&keep)?;
    report.lossless = store.local_files()?.iter().filter(|f| f.lossless).count();
    report.matched = rematch(store)?;
    Ok(report)
}

/// Match local files to library songs and store the result. Returns the match count.
pub fn rematch(store: &Store) -> Result<usize> {
    let files = store.local_files()?;
    let songs = store.songs()?;
    let matches = match_songs(&songs, &files);
    store.set_local_matches(&matches)?;
    Ok(matches.len())
}

/// Pair songs with files. ISRC wins; otherwise title and primary artist must
/// match after normalization, with durations within 3 seconds. Lossless files
/// are preferred over lossy ones, and a matching album name breaks ties.
pub fn match_songs(songs: &[SongRow], files: &[LocalFile]) -> Vec<(String, PathBuf)> {
    let mut by_isrc: HashMap<&str, Vec<&LocalFile>> = HashMap::new();
    let mut by_key: HashMap<(String, String), Vec<&LocalFile>> = HashMap::new();
    for f in files {
        if let Some(isrc) = &f.isrc {
            by_isrc.entry(isrc.as_str()).or_default().push(f);
        }
        by_key
            .entry((normalize_title(&f.title), primary_artist(&f.artist)))
            .or_default()
            .push(f);
    }

    let score = |s: &SongRow, f: &LocalFile| -> i32 {
        let mut sc = 0;
        if f.lossless {
            sc += 100;
        }
        if normalize_title(&f.album) == normalize_title(&s.album) {
            sc += 10;
        }
        sc + f.bit_depth.unwrap_or(0) as i32 / 8
    };

    let mut out = Vec::new();
    for s in songs {
        let isrc_hit = s
            .isrc
            .as_deref()
            .and_then(|i| by_isrc.get(i.to_ascii_uppercase().as_str()))
            .and_then(|c| c.iter().max_by_key(|f| score(s, f)));
        let hit = isrc_hit.or_else(|| {
            let key = (normalize_title(&s.name), primary_artist(&s.artist));
            by_key.get(&key).and_then(|c| {
                c.iter()
                    .filter(|f| match (s.duration_ms, f.duration_ms) {
                        (Some(a), Some(b)) => a.abs_diff(b) <= 3_000,
                        _ => true,
                    })
                    .max_by_key(|f| score(s, f))
            })
        });
        if let Some(f) = hit {
            out.push((s.id.clone(), f.path.clone()));
            if let Some(c) = &s.catalog_id {
                if c != &s.id {
                    out.push((c.clone(), f.path.clone()));
                }
            }
        }
    }
    out
}

/// Lowercase, drop "feat." credits and remaster/version notes, and keep only
/// letters and digits, so `Song (feat. X) [2011 Remaster]` equals `song`.
pub fn normalize_title(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::with_capacity(lower.len());
    let mut depth = 0usize;
    let mut bracket = String::new();
    for ch in lower.chars() {
        match ch {
            '(' | '[' | '{' => {
                depth += 1;
                if depth == 1 {
                    bracket.clear();
                    continue;
                }
            }
            ')' | ']' | '}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    if !is_ignorable_note(&bracket) {
                        out.push(' ');
                        out.push_str(&bracket);
                    }
                    continue;
                }
            }
            _ => {}
        }
        if depth > 0 {
            bracket.push(ch);
        } else {
            out.push(ch);
        }
    }
    // "Song - 2011 Remaster", "Song - Remastered"
    if let Some((head, tail)) = out.rsplit_once(" - ") {
        if is_ignorable_note(tail) {
            out = head.to_string();
        }
    }
    for marker in [" feat. ", " feat ", " ft. ", " featuring "] {
        if let Some(i) = out.find(marker) {
            out.truncate(i);
        }
    }
    out.replace('&', " and ")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn is_ignorable_note(note: &str) -> bool {
    let n = note.trim();
    n.starts_with("feat")
        || n.starts_with("ft.")
        || n.starts_with("with ")
        || n.contains("remaster")
        || n == "explicit"
        || n == "clean"
        || n.contains("album version")
        || n.contains("single version")
        || n.contains("mono") && n.contains("remaster")
}

/// The first credited artist, normalized: `A, B & C feat. D` → `a`.
pub fn primary_artist(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut cut = lower.len();
    for sep in [
        ",", " & ", " and ", " feat", " ft.", " x ", " with ", ";", "/",
    ] {
        if let Some(i) = lower.find(sep) {
            if i > 0 {
                cut = cut.min(i);
            }
        }
    }
    lower[..cut]
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn normalizes_titles() {
        assert_eq!(
            normalize_title("Song (feat. Someone) [2011 Remaster]"),
            "song"
        );
        assert_eq!(normalize_title("Song - Remastered 2009"), "song");
        assert_eq!(normalize_title("Rock & Roll"), "rockandroll");
        assert_eq!(
            normalize_title("Song (Live)"),
            "songlive",
            "live versions are different recordings"
        );
        assert_ne!(normalize_title("Song (Live)"), normalize_title("Song"));
    }

    #[test]
    fn primary_artist_takes_first_credit() {
        assert_eq!(primary_artist("Simon & Garfunkel"), "simon");
        assert_eq!(primary_artist("Daft Punk feat. Pharrell"), "daftpunk");
        assert_eq!(
            primary_artist("AC/DC"),
            "ac",
            "slash splits; consistent on both sides"
        );
    }

    #[test]
    fn matches_by_isrc_then_metadata_preferring_lossless() {
        let songs = vec![
            SongRow {
                id: "i.1".into(),
                catalog_id: Some("101".into()),
                name: "Alpha".into(),
                artist: "Band".into(),
                album: "LP".into(),
                duration_ms: Some(200_000),
                isrc: Some("usabc0000001".into()),
                ..Default::default()
            },
            SongRow {
                id: "i.2".into(),
                name: "Beta (2011 Remaster)".into(),
                artist: "Band feat. X".into(),
                album: "LP".into(),
                duration_ms: Some(180_000),
                ..Default::default()
            },
            SongRow {
                id: "i.3".into(),
                name: "Gamma".into(),
                artist: "Band".into(),
                duration_ms: Some(100_000),
                ..Default::default()
            },
        ];
        let f = |p: &str, title: &str, dur: u64, lossless: bool, isrc: Option<&str>| LocalFile {
            path: p.into(),
            title: title.into(),
            artist: "Band".into(),
            album: "LP".into(),
            duration_ms: Some(dur),
            lossless,
            isrc: isrc.map(str::to_string),
            ..Default::default()
        };
        let files = vec![
            f(
                "/m/renamed.flac",
                "Totally Different Title",
                200_500,
                true,
                Some("USABC0000001"),
            ),
            f("/m/beta.mp3", "Beta", 180_400, false, None),
            f("/m/beta.flac", "Beta", 181_000, true, None),
            f("/m/gamma.flac", "Gamma", 150_000, true, None), // duration too far off
        ];
        let m: HashMap<_, _> = match_songs(&songs, &files).into_iter().collect();
        assert_eq!(m["i.1"], PathBuf::from("/m/renamed.flac"));
        assert_eq!(
            m["101"],
            PathBuf::from("/m/renamed.flac"),
            "catalog id also maps"
        );
        assert_eq!(m["i.2"], PathBuf::from("/m/beta.flac"));
        assert!(!m.contains_key("i.3"));
    }

    #[test]
    fn probes_a_generated_wav() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Tone.wav");
        write_wav(&path, 48_000, 0.2);
        let f = probe(&path).unwrap();
        assert!(f.lossless);
        assert_eq!(f.codec, "WAV");
        assert_eq!(f.sample_rate, Some(48_000));
        assert_eq!(f.bit_depth, Some(16));
        assert_eq!(f.title, "Tone");

        let store = Store::open_in_memory().unwrap();
        let r = scan(&store, &[dir.path().to_path_buf()], &|_, _| {}).unwrap();
        assert_eq!((r.scanned, r.indexed, r.lossless), (1, 1, 1));
        let r = scan(&store, &[dir.path().to_path_buf()], &|_, _| {}).unwrap();
        assert_eq!(r.unchanged, 1);
    }

    /// Write a 16-bit mono sine-wave WAV file.
    pub(crate) fn write_wav(path: &Path, rate: u32, seconds: f32) {
        let n = (rate as f32 * seconds) as u32;
        let mut data = Vec::with_capacity(44 + n as usize * 2);
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&(36 + n * 2).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&rate.to_le_bytes());
        data.extend_from_slice(&(rate * 2).to_le_bytes());
        data.extend_from_slice(&2u16.to_le_bytes());
        data.extend_from_slice(&16u16.to_le_bytes());
        data.extend_from_slice(b"data");
        data.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            let v =
                ((i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
            data.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, data).unwrap();
    }
}
