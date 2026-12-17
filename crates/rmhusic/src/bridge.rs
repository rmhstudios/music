//! Local MusicKit bridge: handles sign-in and full-track streaming.
//!
//! Apple's own sign-in (Apple ID with two-factor, passkeys, Sign in with
//! Apple) and DRM-protected full-length playback are only offered to
//! third-party apps through **MusicKit**. On Linux and Windows that means
//! MusicKit JS running in a real browser. rmhusic serves one small page on
//! `localhost` that:
//!
//! 1. runs Apple's sign-in, then hands the Music User Token back to rmhusic, and
//! 2. stays open as the playback engine, controlled over a WebSocket. Its plays
//!    are reported to Apple like any official player's, so they appear in
//!    Recently Played and count toward recommendations on your other devices.
//!
//! Every route needs a random per-session key in the URL, and the WebSocket
//! checks `Origin`, so other websites can neither read the developer token nor
//! control playback.

use anyhow::{Context, Result};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::{broadcast, watch};

const PAGE: &str = include_str!("bridge.html");

/// Commands sent to the browser player.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeCommand {
    PlaySong {
        id: String,
        seq: u64,
        start_time: f64,
    },
    Play,
    Pause,
    Stop,
    Seek {
        time: f64,
    },
    Volume {
        value: f32,
    },
    /// Sent to a tab when a newer tab takes over as the player.
    Superseded,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct NowPlaying {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
}

/// What the browser player reports.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct BridgeStatus {
    #[serde(default)]
    pub connected: bool,
    #[serde(default)]
    pub authorized: bool,
    /// MusicKit playback state name: `playing`, `paused`, `ended`, `completed`…
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub time: f64,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub volume: f32,
    /// `seq` of the last `play_song` the page started.
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub item: Option<NowPlaying>,
    #[serde(default)]
    pub storefront: Option<String>,
    /// Last playback error, with the `seq` it belongs to.
    #[serde(default)]
    pub error: Option<(u64, String)>,
}

impl BridgeStatus {
    pub fn is_ready(&self) -> bool {
        self.connected && self.authorized
    }

    pub fn track_finished(&self) -> bool {
        matches!(self.state.as_str(), "ended" | "completed")
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Incoming {
    Status(BridgeStatus),
    Error { seq: u64, message: String },
}

#[derive(Debug, Clone, Deserialize)]
struct TokenPayload {
    #[serde(rename = "musicUserToken")]
    music_user_token: String,
    #[serde(default)]
    storefront: Option<String>,
}

#[derive(Debug, Deserialize)]
struct KeyQuery {
    #[serde(default)]
    k: String,
}

struct Shared {
    secret: String,
    port: u16,
    app_name: String,
    developer_token: RwLock<String>,
    commands: broadcast::Sender<(u64, BridgeCommand)>,
    status: watch::Sender<BridgeStatus>,
    token: watch::Sender<Option<(String, Option<String>)>>,
    next_conn: AtomicU64,
    active_conn: AtomicU64,
}

/// Handle to the running bridge server. Cheap to clone.
#[derive(Clone)]
pub struct Bridge {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Bridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bridge")
            .field("port", &self.shared.port)
            .finish()
    }
}

impl Bridge {
    /// Start the server on `127.0.0.1:port`. If the port is taken, a free port
    /// is used instead (a developer token restricted to an origin then won't work).
    pub async fn start(port: u16, developer_token: String) -> Result<Self> {
        let listener = match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("port {port} unavailable ({e}); using a random port");
                tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?
            }
        };
        let port = listener.local_addr()?.port();
        let secret: String = {
            use rand::Rng;
            let mut rng = rand::thread_rng();
            (0..32)
                .map(|_| format!("{:x}", rng.gen::<u8>() & 0xf))
                .collect()
        };
        let (commands, _) = broadcast::channel(64);
        let shared = Arc::new(Shared {
            secret,
            port,
            app_name: "rMhusic".into(),
            developer_token: RwLock::new(developer_token),
            commands,
            status: watch::channel(BridgeStatus::default()).0,
            token: watch::channel(None).0,
            next_conn: AtomicU64::new(1),
            active_conn: AtomicU64::new(0),
        });

        let app = Router::new()
            .route("/", get(page))
            .route("/config", get(config))
            .route("/token", post(token))
            .route("/ws", get(ws))
            .with_state(shared.clone());
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                tracing::error!("bridge server stopped: {e}");
            }
        });
        Ok(Self { shared })
    }

    /// The page to open in a browser (contains the session key).
    pub fn url(&self) -> String {
        format!(
            "http://localhost:{}/?k={}",
            self.shared.port, self.shared.secret
        )
    }

    #[cfg(test)]
    pub fn port(&self) -> u16 {
        self.shared.port
    }

    pub fn open_in_browser(&self) -> Result<()> {
        open::that_detached(self.url()).context("could not open a browser")
    }

    pub fn status(&self) -> BridgeStatus {
        self.shared.status.borrow().clone()
    }

    pub fn subscribe_status(&self) -> watch::Receiver<BridgeStatus> {
        self.shared.status.subscribe()
    }

    /// Music User Token and storefront, as delivered by the page after sign-in.
    pub fn subscribe_token(&self) -> watch::Receiver<Option<(String, Option<String>)>> {
        self.shared.token.subscribe()
    }

    /// Send a command to the active browser tab. Returns false if none is connected.
    pub fn send(&self, cmd: BridgeCommand) -> bool {
        let target = self.shared.active_conn.load(Ordering::SeqCst);
        target != 0 && self.shared.commands.send((target, cmd)).is_ok()
    }

    /// Wait until the page delivers a Music User Token.
    pub async fn wait_for_token(&self, timeout: Duration) -> Result<(String, Option<String>)> {
        let mut rx = self.subscribe_token();
        let fut = async {
            loop {
                if let Some(t) = rx.borrow_and_update().clone() {
                    return Ok(t);
                }
                rx.changed().await.context("bridge stopped")?;
            }
        };
        tokio::time::timeout(timeout, fut)
            .await
            .context("timed out waiting for Apple Music sign-in")?
    }
}

fn check_key(shared: &Shared, k: &str) -> Result<(), Response> {
    // Constant-time compare.
    let a = shared.secret.as_bytes();
    let b = k.as_bytes();
    let same = a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0;
    if same {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            "missing or wrong session key; open the link rMhusic printed",
        )
            .into_response())
    }
}

fn origin_allowed(shared: &Shared, headers: &HeaderMap) -> bool {
    match headers.get("origin").and_then(|o| o.to_str().ok()) {
        None => true, // non-browser client; it still needs the key
        Some(o) => {
            o == format!("http://localhost:{}", shared.port)
                || o == format!("http://127.0.0.1:{}", shared.port)
        }
    }
}

fn no_store<T: IntoResponse>(body: T) -> Response {
    let mut r = body.into_response();
    r.headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    r.headers_mut()
        .insert("referrer-policy", "no-referrer".parse().unwrap());
    r
}

async fn page(State(s): State<Arc<Shared>>, Query(q): Query<KeyQuery>) -> Response {
    if let Err(r) = check_key(&s, &q.k) {
        return r;
    }
    no_store(Html(PAGE))
}

async fn config(
    State(s): State<Arc<Shared>>,
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(r) = check_key(&s, &q.k) {
        return r;
    }
    if !origin_allowed(&s, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    no_store(Json(serde_json::json!({
        "developerToken": *s.developer_token.read().unwrap(),
        "appName": s.app_name,
        "build": env!("CARGO_PKG_VERSION"),
    })))
}

async fn token(
    State(s): State<Arc<Shared>>,
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
    Json(body): Json<TokenPayload>,
) -> Response {
    if let Err(r) = check_key(&s, &q.k) {
        return r;
    }
    if !origin_allowed(&s, &headers) || body.music_user_token.trim().is_empty() {
        return StatusCode::FORBIDDEN.into_response();
    }
    s.token.send_replace(Some((
        body.music_user_token.trim().to_string(),
        body.storefront,
    )));
    StatusCode::NO_CONTENT.into_response()
}

async fn ws(
    State(s): State<Arc<Shared>>,
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if let Err(r) = check_key(&s, &q.k) {
        return r;
    }
    if !origin_allowed(&s, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade.on_upgrade(move |socket| player_socket(s, socket))
}

async fn player_socket(s: Arc<Shared>, socket: WebSocket) {
    let id = s.next_conn.fetch_add(1, Ordering::SeqCst);
    let previous = s.active_conn.swap(id, Ordering::SeqCst);
    if previous != 0 {
        let _ = s.commands.send((previous, BridgeCommand::Superseded));
    }
    s.status.send_modify(|st| st.connected = true);

    let (mut tx, mut rx) = socket.split();
    let mut commands = s.commands.subscribe();
    let writer = tokio::spawn(async move {
        loop {
            match commands.recv().await {
                Ok((target, cmd)) if target == id => {
                    let text = serde_json::to_string(&cmd).unwrap_or_default();
                    if tx.send(Message::Text(text)).await.is_err()
                        || cmd == BridgeCommand::Superseded
                    {
                        break;
                    }
                }
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    while let Some(Ok(msg)) = rx.next().await {
        let Message::Text(text) = msg else { continue };
        if s.active_conn.load(Ordering::SeqCst) != id {
            continue; // a newer tab owns playback
        }
        match serde_json::from_str::<Incoming>(&text) {
            Ok(Incoming::Status(mut st)) => {
                st.connected = true;
                s.status.send_modify(|cur| {
                    let error = cur.error.clone();
                    *cur = st;
                    cur.error = error;
                });
            }
            Ok(Incoming::Error { seq, message }) => {
                s.status.send_modify(|cur| cur.error = Some((seq, message)));
            }
            Err(e) => tracing::debug!("bad bridge message: {e}"),
        }
    }

    writer.abort();
    if s.active_conn
        .compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        s.status.send_modify(|st| {
            st.connected = false;
            st.state = "stopped".into();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn requires_session_key_and_delivers_token() {
        let bridge = Bridge::start(0, "DEVTOKEN".into()).await.unwrap();
        let base = format!("http://127.0.0.1:{}", bridge.port());
        let http = reqwest::Client::new();

        let r = http
            .get(format!("{base}/config?k=wrong"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403);

        let k = bridge.url().split("k=").nth(1).unwrap().to_string();
        let cfg: serde_json::Value = http
            .get(format!("{base}/config?k={k}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(cfg["developerToken"], "DEVTOKEN");

        let r = http
            .get(format!("{base}/config?k={k}"))
            .header("origin", "https://evil.example")
            .send()
            .await
            .unwrap();
        assert_eq!(
            r.status(),
            403,
            "foreign origins can't read the developer token"
        );

        let page = http
            .get(format!("{base}/?k={k}"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(page.contains("musickit"));

        let waiter = {
            let b = bridge.clone();
            tokio::spawn(async move { b.wait_for_token(Duration::from_secs(5)).await })
        };
        let r = http
            .post(format!("{base}/token?k={k}"))
            .json(&serde_json::json!({"musicUserToken": "MUT", "storefront": "gb"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 204);
        let (tok, sf) = waiter.await.unwrap().unwrap();
        assert_eq!(tok, "MUT");
        assert_eq!(sf.as_deref(), Some("gb"));
        assert!(!bridge.send(BridgeCommand::Play), "no tab connected yet");
    }

    #[test]
    fn status_parsing() {
        let msg = r#"{"type":"status","authorized":true,"state":"completed","time":200.5,"duration":201,"volume":0.8,"seq":3,
                      "item":{"id":"1","title":"T","artist":"A","album":"B"}}"#;
        match serde_json::from_str::<Incoming>(msg).unwrap() {
            Incoming::Status(s) => {
                assert!(s.track_finished());
                assert_eq!(s.seq, 3);
                assert_eq!(s.item.unwrap().title.as_deref(), Some("T"));
            }
            _ => panic!(),
        }
        let cmd = serde_json::to_string(&BridgeCommand::PlaySong {
            id: "1".into(),
            seq: 2,
            start_time: 0.0,
        })
        .unwrap();
        assert_eq!(
            cmd,
            r#"{"type":"play_song","id":"1","seq":2,"start_time":0.0}"#
        );
    }
}
