//! Media keys and the operating system's "now playing" controls: MPRIS on
//! Linux, the System Media Transport Controls on Windows, and the Now
//! Playing widget on macOS. Off until turned on in Settings.

use crate::player::{Command, NowPlaying};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::time::Duration;

/// What the OS controls ask for, besides player commands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Request {
    Player(Command),
    SeekBy(f64),
    Raise,
    Quit,
}

pub struct Media {
    controls: MediaControls,
    last: Option<NowPlaying>,
}

impl Media {
    /// `hwnd` is the main window's handle; Windows needs it.
    pub fn start(
        hwnd: Option<*mut std::ffi::c_void>,
        on_request: impl Fn(Request) + Send + 'static,
    ) -> Result<Self, String> {
        let config = PlatformConfig {
            display_name: "rMhusic",
            dbus_name: "rmhusic",
            hwnd,
        };
        let mut controls = MediaControls::new(config).map_err(|e| format!("{e:?}"))?;
        controls
            .attach(move |e: MediaControlEvent| {
                let r = match e {
                    MediaControlEvent::Play => Request::Player(Command::Play),
                    MediaControlEvent::Pause => Request::Player(Command::Pause),
                    MediaControlEvent::Toggle => Request::Player(Command::Toggle),
                    MediaControlEvent::Next => Request::Player(Command::Next),
                    MediaControlEvent::Previous => Request::Player(Command::Previous),
                    MediaControlEvent::Stop => Request::Player(Command::Stop),
                    MediaControlEvent::SetPosition(MediaPosition(p)) => {
                        Request::Player(Command::Seek(p.as_secs_f64()))
                    }
                    MediaControlEvent::Seek(dir) => Request::SeekBy(signed(dir, 10.0)),
                    MediaControlEvent::SeekBy(dir, d) => {
                        Request::SeekBy(signed(dir, d.as_secs_f64()))
                    }
                    MediaControlEvent::Raise => Request::Raise,
                    MediaControlEvent::Quit => Request::Quit,
                    _ => return,
                };
                on_request(r);
            })
            .map_err(|e| format!("{e:?}"))?;
        Ok(Self {
            controls,
            last: None,
        })
    }

    pub fn update(&mut self, state: &NowPlaying) {
        let track_changed = self.last.as_ref().map(|l| &l.track) != Some(&state.track);
        if track_changed {
            let t = state.track.as_ref();
            let _ = self.controls.set_metadata(MediaMetadata {
                title: t.map(|t| t.title.as_str()),
                album: t.map(|t| t.album.as_str()).filter(|s| !s.is_empty()),
                artist: t.map(|t| t.artist.as_str()).filter(|s| !s.is_empty()),
                cover_url: t.and_then(|t| t.artwork.as_deref()),
                duration: t
                    .map(|t| t.duration)
                    .filter(|d| *d > 0.0)
                    .map(Duration::from_secs_f64),
            });
        }
        let progress = Some(MediaPosition(Duration::from_secs_f64(state.position)));
        let _ = self
            .controls
            .set_playback(match (&state.track, state.playing) {
                (None, _) => MediaPlayback::Stopped,
                (Some(_), true) => MediaPlayback::Playing { progress },
                (Some(_), false) => MediaPlayback::Paused { progress },
            });
        self.last = Some(state.clone());
    }
}

fn signed(dir: SeekDirection, secs: f64) -> f64 {
    match dir {
        SeekDirection::Forward => secs,
        SeekDirection::Backward => -secs,
    }
}
