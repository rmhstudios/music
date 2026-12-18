//! Discord Rich Presence: "Listening to …" on your Discord profile while
//! something plays. Off until turned on, and it needs a Discord application
//! id (its name is what Discord shows), set in Settings.
//!
//! Discord runs locally; this talks to it over its IPC socket from a
//! background thread, reconnecting when Discord starts or restarts.

use crate::player::NowPlaying;
use discord_rich_presence::activity::{
    Activity, ActivityType, Assets, StatusDisplayType, Timestamps,
};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

enum Msg {
    /// Show this (or clear the status when nothing plays), as this app id.
    Show(String, NowPlaying),
    /// Clear the status and disconnect.
    Off,
}

pub struct Presence {
    tx: Sender<Msg>,
}

impl Presence {
    pub fn start() -> Self {
        let (tx, rx) = channel::<Msg>();
        std::thread::Builder::new()
            .name("discord".into())
            .spawn(move || {
                let mut client: Option<(String, DiscordIpcClient)> = None;
                let mut pending: Option<(String, NowPlaying)> = None;
                loop {
                    // Wait for news; while Discord isn't reachable, retry
                    // the last state every 20 seconds.
                    let msg = if pending.is_some() {
                        rx.recv_timeout(Duration::from_secs(20))
                    } else {
                        rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                    };
                    match msg {
                        Ok(Msg::Show(id, state)) => pending = Some((id, state)),
                        Ok(Msg::Off) => {
                            pending = None;
                            if let Some((_, mut c)) = client.take() {
                                let _ = c.clear_activity();
                                let _ = c.close();
                            }
                            continue;
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    let Some((id, state)) = pending.clone() else {
                        continue;
                    };
                    // A different app id means a new connection.
                    if client.as_ref().is_some_and(|(cid, _)| *cid != id) {
                        if let Some((_, mut c)) = client.take() {
                            let _ = c.close();
                        }
                    }
                    if client.is_none() {
                        let mut c = DiscordIpcClient::new(&id);
                        match c.connect() {
                            Ok(()) => client = Some((id.clone(), c)),
                            Err(e) => {
                                tracing::debug!("Discord isn't reachable: {e}");
                                continue;
                            }
                        }
                    }
                    let (_, c) = client.as_mut().expect("connected above");
                    if let Err(e) = show(c, &state) {
                        tracing::debug!("Discord update failed, will reconnect: {e}");
                        client = None;
                        continue;
                    }
                    pending = None;
                }
            })
            .expect("couldn't start the Discord thread");
        Self { tx }
    }

    pub fn update(&self, client_id: &str, state: &NowPlaying) {
        let _ = self
            .tx
            .send(Msg::Show(client_id.to_string(), state.clone()));
    }

    pub fn off(&self) {
        let _ = self.tx.send(Msg::Off);
    }
}

fn show(
    c: &mut DiscordIpcClient,
    state: &NowPlaying,
) -> Result<(), discord_rich_presence::error::Error> {
    let Some(t) = state.track.as_ref().filter(|_| state.playing) else {
        return c.clear_activity();
    };
    // Discord refuses fields shorter than two characters or longer than 128.
    let field = |s: &str| -> Option<String> {
        match s.chars().count() {
            0 => None,
            1 => Some(format!("{s}\u{2800}")),
            _ => Some(s.chars().take(128).collect()),
        }
    };
    let mut activity = Activity::new()
        .activity_type(ActivityType::Listening)
        .status_display_type(StatusDisplayType::Details);
    if let Some(title) = field(&t.title) {
        activity = activity.details(title);
    }
    if let Some(artist) = field(&t.artist) {
        activity = activity.state(artist);
    }
    let mut assets = Assets::new();
    if let Some(album) = field(&t.album) {
        assets = assets.large_text(album);
    }
    if let Some(art) = &t.artwork {
        assets = assets.large_image(art.as_str());
    }
    activity = activity.assets(assets);
    if t.duration > 0.0 {
        let now_ms = crate::scrobble::unix_now() as i64 * 1000;
        let start = now_ms - (state.position * 1000.0) as i64;
        let end = start + (t.duration * 1000.0) as i64;
        activity = activity.timestamps(Timestamps::new().start(start).end(end));
    }
    c.set_activity(activity)
}
