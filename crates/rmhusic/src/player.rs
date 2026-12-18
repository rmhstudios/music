//! What's playing, as read from Apple's page, and the commands rMhusic sends
//! back to it.
//!
//! `bridge.js` runs inside music.apple.com. It reads the page's own player
//! (the state Apple's web app already shows) and reports it here; it also
//! presses play, pause, next and previous on that player when asked. It fails
//! quietly: if Apple changes the page and the bridge can't read it, playback
//! still works in the window and only the extras (media keys, Discord,
//! scrobbling, mini player) go quiet.
//!
//! The rMhusic view (`overlay/`) asks the same in-page player for music
//! (catalog, library, editorial pages), the requests Apple's page makes for
//! its own screens. Tokens stay inside Apple's page; rMhusic's code never
//! reads or stores them.

use serde::{Deserialize, Serialize};

/// The script injected into Apple's page.
const BRIDGE_JS: &str = include_str!("bridge.js");
/// rMhusic's own interface, drawn over Apple's page: fragments that share
/// one scope, in this order (later ones use what earlier ones define).
const OVERLAY_JS: &str = concat!(
    include_str!("overlay/core.js"),
    include_str!("overlay/data.js"),
    include_str!("overlay/play.js"),
    include_str!("overlay/menu.js"),
    include_str!("overlay/views.js"),
    include_str!("overlay/now.js"),
    include_str!("overlay/boot.js"),
);
/// Its stylesheet.
const OVERLAY_CSS: &str = include_str!("overlay/style.css");

/// The whole script for Apple's page, with its starting configuration.
pub fn page_script(config: &serde_json::Value) -> String {
    let style = serde_json::Value::from(OVERLAY_CSS);
    let script = format!(
        "(() => {{\n'use strict';\nconst CONFIG = {config};\nconst STYLE = {style};\n{BRIDGE_JS}\n{OVERLAY_JS}\n}})();\n"
    );
    // Debug builds with RMHUSIC_DEMO=1 get a pretend player, for working on
    // the interface without an Apple Music subscription.
    #[cfg(debug_assertions)]
    if std::env::var_os("RMHUSIC_DEMO").is_some() {
        return format!("{}\n{script}", include_str!("demo.js"));
    }
    script
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    /// Apple's catalog or library id when the page has one.
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// An https URL to the cover, about 512 px square.
    pub artwork: Option<String>,
    /// Seconds.
    pub duration: f64,
}

impl Track {
    /// Same song, whatever the position.
    pub fn same_song(&self, other: &Track) -> bool {
        if !self.id.is_empty() && !other.id.is_empty() {
            return self.id == other.id;
        }
        self.title == other.title && self.artist == other.artist && self.album == other.album
    }
}

/// The player's state at one moment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NowPlaying {
    pub track: Option<Track>,
    pub playing: bool,
    /// Seconds into the track.
    pub position: f64,
}

/// Messages from the bridge in Apple's page.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PageMsg {
    State {
        track: Option<RawTrack>,
    },
    Zoom {
        dir: ZoomDir,
    },
    Open {
        what: OpenWhat,
    },
    /// Pause after this many minutes; 0 turns the timer off.
    Sleep {
        minutes: u32,
    },
}

/// The track as the bridge sends it, before it is checked.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct RawTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub artwork: Option<String>,
    pub duration: f64,
    pub position: f64,
    pub playing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ZoomDir {
    In,
    Out,
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenWhat {
    Settings,
    Mini,
}

const MAX_TEXT: usize = 512;

fn clean(s: String) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim();
    match s.char_indices().nth(MAX_TEXT) {
        Some((i, _)) => s[..i].to_string(),
        None => s.to_string(),
    }
}

fn seconds(x: f64) -> f64 {
    if x.is_finite() && x > 0.0 {
        x.min(24.0 * 3600.0)
    } else {
        0.0
    }
}

impl RawTrack {
    /// Check what the page sent: trim text, keep only https artwork from
    /// Apple's image servers, and keep times in range.
    pub fn into_state(self) -> NowPlaying {
        let artwork = self.artwork.filter(|u| {
            u.len() < 2048
                && url_host(u).is_some_and(|h| h == "mzstatic.com" || h.ends_with(".mzstatic.com"))
        });
        let title = clean(self.title);
        if title.is_empty() {
            return NowPlaying::default();
        }
        let duration = seconds(self.duration);
        let mut position = seconds(self.position);
        if duration > 0.0 {
            position = position.min(duration);
        }
        NowPlaying {
            track: Some(Track {
                id: clean(self.id),
                title,
                artist: clean(self.artist),
                album: clean(self.album),
                artwork,
                duration,
            }),
            playing: self.playing,
            position,
        }
    }
}

/// The host of an https URL, or None for anything else.
fn url_host(u: &str) -> Option<&str> {
    let rest = u.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains('@') {
        return None;
    }
    Some(authority.split(':').next().unwrap_or(authority))
}

/// What rMhusic can ask the page's player to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    /// Seconds from the start.
    Seek(f64),
}

impl Command {
    /// The script that runs the command in Apple's page.
    pub fn script(self) -> String {
        let (name, arg) = match self {
            Command::Play => ("play", 0.0),
            Command::Pause => ("pause", 0.0),
            Command::Toggle => ("toggle", 0.0),
            Command::Next => ("next", 0.0),
            Command::Previous => ("previous", 0.0),
            Command::Stop => ("stop", 0.0),
            Command::Seek(t) => ("seek", seconds(t)),
        };
        format!("window.__rmhusic && window.__rmhusic.cmd({name:?}, {arg})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bridge_messages() {
        let m: PageMsg = serde_json::from_str(
            r#"{"type":"state","track":{"id":"1","title":" Song ","artist":"A","album":"B",
            "artwork":"https://is1-ssl.mzstatic.com/image/x/512x512bb.jpg","duration":200,
            "position":250,"playing":true}}"#,
        )
        .unwrap();
        let PageMsg::State { track: Some(t) } = m else {
            panic!("{m:?}")
        };
        let s = t.into_state();
        let track = s.track.unwrap();
        assert_eq!(track.title, "Song");
        assert!(track.artwork.is_some());
        assert_eq!(s.position, 200.0);
        assert!(s.playing);

        let m: PageMsg = serde_json::from_str(r#"{"type":"state","track":null}"#).unwrap();
        assert_eq!(m, PageMsg::State { track: None });
        let m: PageMsg = serde_json::from_str(r#"{"type":"zoom","dir":"in"}"#).unwrap();
        assert_eq!(m, PageMsg::Zoom { dir: ZoomDir::In });
        assert!(serde_json::from_str::<PageMsg>(r#"{"type":"eval","js":"x"}"#).is_err());
    }

    #[test]
    fn rejects_untrusted_artwork_and_bad_numbers() {
        let s = RawTrack {
            title: "T".into(),
            artwork: Some("https://evil.example/x.jpg".into()),
            duration: f64::NAN,
            position: -4.0,
            ..Default::default()
        }
        .into_state();
        let t = s.track.unwrap();
        assert_eq!(t.artwork, None);
        assert_eq!(t.duration, 0.0);
        assert_eq!(s.position, 0.0);
        assert_eq!(
            url_host("https://a.mzstatic.com@evil.example/x"),
            None,
            "credentials in the URL are refused"
        );
        assert_eq!(RawTrack::default().into_state(), NowPlaying::default());
    }

    #[test]
    fn page_script_carries_the_whole_overlay() {
        let script = page_script(&serde_json::json!({ "theme": "dark" }));
        assert!(script.contains(r#"const CONFIG = {"theme":"dark"};"#));
        // The stylesheet goes in as one JSON string, so nothing in it can end
        // the script early.
        assert!(script.contains(&format!(
            "const STYLE = {};",
            serde_json::Value::from(OVERLAY_CSS)
        )));
        for marker in [
            "function viewLibrary",
            "function viewAlbum",
            "function mount",
        ] {
            assert!(script.contains(marker), "{marker} is missing");
        }
        assert!(
            script.find("function viewLibrary") < script.find("function mount"),
            "boot.js goes last"
        );
    }

    #[test]
    fn command_scripts_are_plain_calls() {
        assert_eq!(
            Command::Toggle.script(),
            r#"window.__rmhusic && window.__rmhusic.cmd("toggle", 0)"#
        );
        assert_eq!(
            Command::Seek(f64::INFINITY).script(),
            r#"window.__rmhusic && window.__rmhusic.cmd("seek", 0)"#
        );
        assert_eq!(
            Command::Seek(12.5).script(),
            r#"window.__rmhusic && window.__rmhusic.cmd("seek", 12.5)"#
        );
    }
}
