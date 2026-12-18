//! Scrobbling to Last.fm and ListenBrainz, each off until set up.
//!
//! A song counts once it has played for half its length or four minutes,
//! whichever comes first, and only if it is longer than 30 seconds: the rule
//! both services use. Time is counted while it actually plays, so skipping
//! around or pausing doesn't count toward it.

use crate::player::{NowPlaying, Track};
use crate::settings::{Lastfm, ListenBrainz};
use anyhow::{anyhow, bail, Context, Result};
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LASTFM_API: &str = "https://ws.audioscrobbler.com/2.0/";
const LISTENBRAINZ_API: &str = "https://api.listenbrainz.org/1/submit-listens";

/// What the tracker decides after each state update.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A new song started playing.
    NowPlaying(Track),
    /// The song has played long enough to count. `started` is Unix seconds.
    Scrobble(Track, u64),
}

/// Follows the player and decides when to send "now playing" and scrobbles.
#[derive(Debug, Default)]
pub struct Tracker {
    current: Option<Current>,
}

#[derive(Debug)]
struct Current {
    track: Track,
    started: u64,
    played: Duration,
    playing_since: Option<Instant>,
    announced: bool,
    scrobbled: bool,
}

impl Tracker {
    pub fn update(&mut self, state: &NowPlaying, now: Instant, unix_now: u64) -> Vec<Event> {
        let mut out = Vec::new();
        let Some(track) = &state.track else {
            self.pause(now);
            self.current = None;
            return out;
        };
        let new_song = match &self.current {
            Some(c) => !c.track.same_song(track),
            None => true,
        };
        if new_song {
            self.current = Some(Current {
                track: track.clone(),
                started: unix_now.saturating_sub(state.position as u64),
                // Only time rMhusic sees playing counts.
                played: Duration::ZERO,
                playing_since: None,
                announced: false,
                scrobbled: false,
            });
        }
        let c = self.current.as_mut().expect("set above");
        // Restarting the same song from the top counts as a new listen.
        if !new_song && c.scrobbled && state.position < 5.0 && state.playing {
            c.played = Duration::ZERO;
            c.scrobbled = false;
            c.started = unix_now;
        }
        if let Some(since) = c.playing_since.take() {
            c.played += now.saturating_duration_since(since);
        }
        if state.playing {
            c.playing_since = Some(now);
            if !c.announced {
                c.announced = true;
                out.push(Event::NowPlaying(c.track.clone()));
            }
        }
        let dur = c.track.duration;
        if !c.scrobbled && dur > 30.0 {
            let needed = Duration::from_secs_f64((dur / 2.0).min(240.0));
            if c.played >= needed {
                c.scrobbled = true;
                out.push(Event::Scrobble(c.track.clone(), c.started));
            }
        }
        out
    }

    fn pause(&mut self, now: Instant) {
        if let Some(c) = &mut self.current {
            if let Some(since) = c.playing_since.take() {
                c.played += now.saturating_duration_since(since);
            }
        }
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Which services to send to, as currently configured.
#[derive(Debug, Clone, Default)]
pub struct Targets {
    pub lastfm: Option<Lastfm>,
    pub listenbrainz: Option<ListenBrainz>,
}

impl Targets {
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        Self {
            lastfm: (s.lastfm.enabled
                && !s.lastfm.session_key.is_empty()
                && !s.lastfm.api_key.is_empty()
                && !s.lastfm.api_secret.is_empty())
            .then(|| s.lastfm.clone()),
            listenbrainz: (s.listenbrainz.enabled && !s.listenbrainz.token.is_empty())
                .then(|| s.listenbrainz.clone()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lastfm.is_none() && self.listenbrainz.is_none()
    }
}

/// Sends scrobbles from a background thread so the window never waits on
/// the network.
pub struct Scrobbler {
    tx: Sender<(Targets, Event)>,
}

impl Scrobbler {
    pub fn start() -> Self {
        let (tx, rx) = channel::<(Targets, Event)>();
        std::thread::Builder::new()
            .name("scrobble".into())
            .spawn(move || {
                for (targets, event) in rx {
                    if let Some(l) = &targets.lastfm {
                        if let Err(e) = lastfm_send(l, &event) {
                            tracing::warn!("Last.fm: {e:#}");
                        }
                    }
                    if let Some(l) = &targets.listenbrainz {
                        if let Err(e) = listenbrainz_send(l, &event) {
                            tracing::warn!("ListenBrainz: {e:#}");
                        }
                    }
                }
            })
            .expect("couldn't start the scrobble thread");
        Self { tx }
    }

    pub fn send(&self, targets: Targets, event: Event) {
        if !targets.is_empty() {
            let _ = self.tx.send((targets, event));
        }
    }
}

fn agent() -> ureq::Agent {
    crate::net::agent(Duration::from_secs(20))
}

// --- Last.fm ---------------------------------------------------------------

/// Last.fm's request signature: every parameter but `format`, sorted by
/// name, names and values run together, then the secret, as MD5 hex.
fn lastfm_sign(params: &[(&str, String)], secret: &str) -> String {
    use md5::{Digest, Md5};
    let mut sorted: Vec<_> = params.iter().filter(|(k, _)| *k != "format").collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let mut h = Md5::new();
    for (k, v) in sorted {
        h.update(k.as_bytes());
        h.update(v.as_bytes());
    }
    h.update(secret.as_bytes());
    h.finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

fn lastfm_call(
    api_key: &str,
    secret: &str,
    mut params: Vec<(&str, String)>,
) -> Result<serde_json::Value> {
    params.push(("api_key", api_key.to_string()));
    let sig = lastfm_sign(&params, secret);
    params.push(("api_sig", sig));
    params.push(("format", "json".into()));
    let res = agent()
        .post(LASTFM_API)
        .config()
        .http_status_as_error(false)
        .build()
        .send_form(params.iter().map(|(k, v)| (*k, v.as_str())))?;
    let status = res.status();
    let body: serde_json::Value = res
        .into_body()
        .read_json()
        .context("reading Last.fm's reply")?;
    if let Some(msg) = body.get("message").and_then(|m| m.as_str()) {
        if body.get("error").is_some() {
            bail!("{msg}");
        }
    }
    if !status.is_success() {
        bail!("HTTP {status}");
    }
    Ok(body)
}

fn lastfm_send(l: &Lastfm, event: &Event) -> Result<()> {
    let (method, track, ts) = match event {
        Event::NowPlaying(t) => ("track.updateNowPlaying", t, None),
        Event::Scrobble(t, ts) => ("track.scrobble", t, Some(*ts)),
    };
    let mut p = vec![
        ("method", method.to_string()),
        ("artist", track.artist.clone()),
        ("track", track.title.clone()),
        ("sk", l.session_key.clone()),
    ];
    if !track.album.is_empty() {
        p.push(("album", track.album.clone()));
    }
    if track.duration > 0.0 {
        p.push(("duration", (track.duration.round() as u64).to_string()));
    }
    if let Some(ts) = ts {
        p.push(("timestamp", ts.to_string()));
    }
    lastfm_call(&l.api_key, &l.api_secret, p).map(|_| ())
}

/// Step 1 of connecting: a token, and the page where the user approves it.
pub fn lastfm_begin_auth(api_key: &str, secret: &str) -> Result<(String, String)> {
    let body = lastfm_call(api_key, secret, vec![("method", "auth.getToken".into())])?;
    let token = body
        .get("token")
        .and_then(|t| t.as_str())
        .ok_or_else(|| anyhow!("Last.fm sent no token"))?
        .to_string();
    let url = format!("https://www.last.fm/api/auth/?api_key={api_key}&token={token}");
    Ok((token, url))
}

/// Step 2: once approved, the session key and user name. Polls for up to
/// three minutes while the user approves in their browser.
pub fn lastfm_finish_auth(api_key: &str, secret: &str, token: &str) -> Result<(String, String)> {
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        match lastfm_call(
            api_key,
            secret,
            vec![
                ("method", "auth.getSession".into()),
                ("token", token.into()),
            ],
        ) {
            Ok(body) => {
                let s = body.get("session").ok_or_else(|| anyhow!("no session"))?;
                let key = s.get("key").and_then(|k| k.as_str()).unwrap_or_default();
                let name = s.get("name").and_then(|k| k.as_str()).unwrap_or_default();
                if key.is_empty() {
                    bail!("Last.fm sent an empty session");
                }
                return Ok((key.to_string(), name.to_string()));
            }
            Err(e) if Instant::now() < deadline => {
                tracing::debug!("waiting for Last.fm approval: {e:#}");
                std::thread::sleep(Duration::from_secs(3));
            }
            Err(e) => return Err(e.context("Last.fm wasn't approved in time")),
        }
    }
}

// --- ListenBrainz ------------------------------------------------------------

fn listenbrainz_body(event: &Event) -> serde_json::Value {
    let (kind, track, ts) = match event {
        Event::NowPlaying(t) => ("playing_now", t, None),
        Event::Scrobble(t, ts) => ("single", t, Some(*ts)),
    };
    let mut info = serde_json::json!({
        "media_player": "rMhusic",
        "submission_client": "rMhusic",
        "submission_client_version": env!("CARGO_PKG_VERSION"),
        "music_service_name": "Apple Music",
    });
    if track.duration > 0.0 {
        info["duration_ms"] = ((track.duration * 1000.0).round() as u64).into();
    }
    let mut meta = serde_json::json!({
        "artist_name": track.artist,
        "track_name": track.title,
        "additional_info": info,
    });
    if !track.album.is_empty() {
        meta["release_name"] = track.album.clone().into();
    }
    let mut listen = serde_json::json!({ "track_metadata": meta });
    if let Some(ts) = ts {
        listen["listened_at"] = ts.into();
    }
    serde_json::json!({ "listen_type": kind, "payload": [listen] })
}

fn listenbrainz_send(l: &ListenBrainz, event: &Event) -> Result<()> {
    agent()
        .post(LISTENBRAINZ_API)
        .header("Authorization", &format!("Token {}", l.token))
        .send_json(listenbrainz_body(event))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, duration: f64) -> Track {
        Track {
            title: title.into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration,
            ..Default::default()
        }
    }

    fn state(t: &Track, playing: bool, position: f64) -> NowPlaying {
        NowPlaying {
            track: Some(t.clone()),
            playing,
            position,
        }
    }

    #[test]
    fn scrobbles_after_half_the_song_and_only_once() {
        let t0 = Instant::now();
        let song = track("A", 200.0);
        let mut tr = Tracker::default();
        let ev = tr.update(&state(&song, true, 0.0), t0, 1_000);
        assert_eq!(ev, vec![Event::NowPlaying(song.clone())]);
        assert!(tr
            .update(
                &state(&song, true, 60.0),
                t0 + Duration::from_secs(60),
                1_060
            )
            .is_empty());
        // Paused for a long time: doesn't count.
        tr.update(
            &state(&song, false, 61.0),
            t0 + Duration::from_secs(61),
            1_061,
        );
        assert!(tr
            .update(
                &state(&song, true, 61.0),
                t0 + Duration::from_secs(500),
                1_500
            )
            .is_empty());
        let ev = tr.update(
            &state(&song, true, 101.0),
            t0 + Duration::from_secs(540),
            1_540,
        );
        assert_eq!(ev, vec![Event::Scrobble(song.clone(), 1_000)]);
        assert!(tr
            .update(
                &state(&song, true, 150.0),
                t0 + Duration::from_secs(590),
                1_590
            )
            .is_empty());
    }

    #[test]
    fn short_songs_and_long_songs() {
        let t0 = Instant::now();
        let short = track("Short", 25.0);
        let mut tr = Tracker::default();
        tr.update(&state(&short, true, 0.0), t0, 0);
        assert!(tr
            .update(&state(&short, true, 25.0), t0 + Duration::from_secs(25), 25)
            .iter()
            .all(|e| !matches!(e, Event::Scrobble(..))));

        // A 20-minute song counts after four minutes.
        let long = track("Long", 1200.0);
        let mut tr = Tracker::default();
        tr.update(&state(&long, true, 0.0), t0, 0);
        let ev = tr.update(
            &state(&long, true, 240.0),
            t0 + Duration::from_secs(240),
            240,
        );
        assert!(matches!(ev.as_slice(), [Event::Scrobble(..)]));
    }

    #[test]
    fn last_fm_signature_matches_the_documented_scheme() {
        // md5("api_keyxxmethodauth.getTokenSECRET")
        let sig = lastfm_sign(
            &[
                ("method", "auth.getToken".into()),
                ("api_key", "xx".into()),
                ("format", "json".into()),
            ],
            "SECRET",
        );
        use md5::{Digest, Md5};
        let want = Md5::digest(b"api_keyxxmethodauth.getTokenSECRET")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        assert_eq!(sig, want);
    }

    #[test]
    fn listenbrainz_payloads() {
        let b = listenbrainz_body(&Event::Scrobble(track("A", 200.0), 42));
        assert_eq!(b["listen_type"], "single");
        assert_eq!(b["payload"][0]["listened_at"], 42);
        assert_eq!(b["payload"][0]["track_metadata"]["release_name"], "Album");
        let b = listenbrainz_body(&Event::NowPlaying(track("A", 0.0)));
        assert_eq!(b["listen_type"], "playing_now");
        assert!(b["payload"][0].get("listened_at").is_none());
    }
}
