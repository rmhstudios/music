//! rMhusic's own settings, kept in `settings.json` next to the data.
//!
//! Every integration starts off. Nothing talks to Discord, Last.fm,
//! ListenBrainz or the OS media controls, and no global shortcut is taken,
//! until it is turned on in the Settings window. The only thing on by default
//! is checking GitHub for a newer rMhusic.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub ui: Ui,
    /// Media keys and the OS "now playing" panel (MPRIS, SMTC, macOS).
    pub media_controls: bool,
    pub discord: Discord,
    pub lastfm: Lastfm,
    pub listenbrainz: ListenBrainz,
    /// An icon in the system tray or menu bar with playback controls.
    pub tray: bool,
    /// Closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    pub launch_at_login: bool,
    /// Keep the mini player above other windows.
    pub mini_on_top: bool,
    pub hotkeys: Hotkeys,
    pub updates: Updates,
    /// The main window's page zoom, remembered between launches.
    pub zoom: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ui: Ui::default(),
            media_controls: false,
            discord: Discord::default(),
            lastfm: Lastfm::default(),
            listenbrainz: ListenBrainz::default(),
            tray: false,
            close_to_tray: false,
            launch_at_login: false,
            mini_on_top: true,
            hotkeys: Hotkeys::default(),
            updates: Updates::default(),
            zoom: 1.0,
        }
    }
}

/// rMhusic's own interface over Apple's page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ui {
    /// Show rMhusic view (our player) over Apple's page at launch.
    pub enabled: bool,
    pub theme: Theme,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            enabled: true,
            theme: Theme::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Discord {
    pub enabled: bool,
    /// The Discord application whose name shows as "Listening to …".
    /// Create one at discord.com/developers; its name is what people see.
    pub client_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lastfm {
    pub enabled: bool,
    /// From last.fm/api/account/create.
    pub api_key: String,
    pub api_secret: String,
    /// Filled in by "Connect".
    pub session_key: String,
    pub username: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListenBrainz {
    pub enabled: bool,
    /// From listenbrainz.org/settings.
    pub token: String,
}

/// Global shortcuts, written like `Ctrl+Shift+KeyP`. Empty means not set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub play_pause: String,
    pub next: String,
    pub previous: String,
    pub mini_player: String,
    pub show_window: String,
}

impl Hotkeys {
    /// Every set shortcut: (setting name, keys, action).
    pub fn bound(&self) -> Vec<(&'static str, &str, HotkeyAction)> {
        [
            ("play_pause", &self.play_pause, HotkeyAction::PlayPause),
            ("next", &self.next, HotkeyAction::Next),
            ("previous", &self.previous, HotkeyAction::Previous),
            ("mini_player", &self.mini_player, HotkeyAction::MiniPlayer),
            ("show_window", &self.show_window, HotkeyAction::ShowWindow),
        ]
        .into_iter()
        .filter(|(_, k, _)| !k.trim().is_empty())
        .map(|(n, k, a)| (n, k.trim(), a))
        .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    PlayPause,
    Next,
    Previous,
    MiniPlayer,
    ShowWindow,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Updates {
    /// Look for a newer release on GitHub at launch and every few hours.
    pub check: bool,
    /// Download and install it without asking; it takes effect at the next launch.
    pub auto_install: bool,
    pub channel: Channel,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            check: true,
            auto_install: true,
            channel: Channel::of_this_build(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// Tagged releases (`v1.2.3`).
    Stable,
    /// The rolling `nightly` release, rebuilt from every commit to main.
    Nightly,
}

impl Channel {
    /// The channel this binary came from: tag builds are stable, builds of
    /// main are nightly.
    pub fn of_this_build() -> Self {
        match crate::update::build_ref() {
            Some(r) if r.starts_with("refs/tags/") => Channel::Stable,
            _ => Channel::Nightly,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        let mut s = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        // Write then rename, so a crash never leaves half a file.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        restrict(&tmp);
        std::fs::rename(&tmp, path)
    }

    /// Clamp values a hand-edited file could get wrong.
    pub fn sanitize(&mut self) {
        if !self.zoom.is_finite() {
            self.zoom = 1.0;
        }
        self.zoom = self.zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        self.discord.client_id.retain(|c| c.is_ascii_digit());
        for s in [
            &mut self.lastfm.api_key,
            &mut self.lastfm.api_secret,
            &mut self.lastfm.session_key,
            &mut self.listenbrainz.token,
        ] {
            *s = s.trim().to_string();
        }
    }
}

pub const ZOOM_MIN: f64 = 0.5;
pub const ZOOM_MAX: f64 = 2.0;

/// The file holds API keys and tokens: keep it readable by the user only.
fn restrict(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_optional_starts_off() {
        let s = Settings::default();
        assert!(!s.media_controls && !s.tray && !s.close_to_tray && !s.launch_at_login);
        assert!(!s.discord.enabled && !s.lastfm.enabled && !s.listenbrainz.enabled);
        assert!(s.hotkeys.bound().is_empty());
        assert!(s.updates.check);
    }

    #[test]
    fn round_trips_and_fills_in_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("settings.json");
        assert_eq!(Settings::load(&f), Settings::default());

        let s = Settings {
            tray: true,
            zoom: 1.25,
            hotkeys: Hotkeys {
                next: "Ctrl+Alt+ArrowRight".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        s.save(&f).unwrap();
        assert_eq!(Settings::load(&f), s);
        assert_eq!(
            s.hotkeys.bound(),
            vec![("next", "Ctrl+Alt+ArrowRight", HotkeyAction::Next)]
        );

        // An older or hand-written file with only some fields still loads.
        std::fs::write(
            &f,
            r#"{"tray":true,"zoom":9,"discord":{"client_id":"12 34x"}}"#,
        )
        .unwrap();
        let s = Settings::load(&f);
        assert!(s.tray);
        assert_eq!(s.zoom, ZOOM_MAX);
        assert_eq!(s.discord.client_id, "1234");
        assert!(!s.media_controls);
    }
}
