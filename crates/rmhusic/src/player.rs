//! Playback: one queue that can mix three backends.
//!
//! * **Local**: your own lossless (or lossy) files, decoded in-process with
//!   Symphonia at their native sample rate and bit depth.
//! * **MusicKit**: full catalog tracks streamed by the browser bridge.
//! * **Preview**: Apple's 30-second AAC preview clips, decoded locally, used
//!   when the bridge isn't connected.
//!
//! The actor owns the queue. It picks a backend for each track and moves to
//! the next track when the current one ends, whatever backend is playing it.

use anyhow::{anyhow, Result};
use std::io::{BufReader, Cursor};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, watch};

use crate::bridge::{Bridge, BridgeCommand, BridgeStatus};
use crate::queue::{Queue, Repeat};
use crate::store::{LocalFile, SongRow};

#[derive(Debug, Clone, PartialEq)]
pub struct QueueItem {
    pub song: SongRow,
    pub local: Option<LocalFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Local,
    MusicKit,
    Preview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayState {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
}

#[derive(Debug, Clone, Default)]
pub struct PlayerStatus {
    pub current: Option<QueueItem>,
    pub backend: Option<Backend>,
    pub state: PlayState,
    pub position: f64,
    pub duration: f64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub queue: Vec<QueueItem>,
    pub queue_index: Option<usize>,
    pub message: Option<String>,
    pub bridge: BridgeStatus,
}

impl PlayerStatus {
    /// Short description of what the listener is hearing, e.g. `FLAC 24/96 · lossless`.
    pub fn quality_label(&self) -> String {
        match (self.backend, &self.current) {
            (Some(Backend::Local), Some(QueueItem { local: Some(f), .. })) => {
                if f.lossless {
                    format!("{} · lossless (local)", f.format_label())
                } else {
                    format!("{} (local)", f.format_label())
                }
            }
            (Some(Backend::MusicKit), _) => "Apple Music stream · AAC 256".to_string(),
            (Some(Backend::Preview), _) => "30 s preview · AAC".to_string(),
            _ => String::new(),
        }
    }
}

#[derive(Debug)]
pub enum PlayerCmd {
    PlayQueue {
        items: Vec<QueueItem>,
        start: usize,
    },
    Append(Vec<QueueItem>),
    PlayNext(Vec<QueueItem>),
    Jump(usize),
    Toggle,
    Next,
    Prev,
    SeekBy(f64),
    SeekTo(f64),
    VolumeBy(f32),
    SetVolume(f32),
    /// Attach the browser player (after first-run setup).
    SetBridge(Bridge),
    SetPreferLocal(bool),
    ToggleShuffle,
    CycleRepeat,
    Stop,
}

#[derive(Clone)]
pub struct PlayerHandle {
    tx: mpsc::UnboundedSender<PlayerCmd>,
    status: watch::Receiver<PlayerStatus>,
}

impl PlayerHandle {
    pub fn send(&self, cmd: PlayerCmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn status(&self) -> PlayerStatus {
        self.status.borrow().clone()
    }
}

pub struct PlayerOptions {
    pub prefer_local_lossless: bool,
}

/// Start the player actor on the current tokio runtime.
pub fn spawn(bridge: Option<Bridge>, http: reqwest::Client, opts: PlayerOptions) -> PlayerHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    let (status_tx, status_rx) = watch::channel(PlayerStatus {
        volume: 0.8,
        ..Default::default()
    });
    let actor = Actor {
        queue: Queue::default(),
        local: LocalAudio::spawn(),
        bridge,
        http,
        opts,
        status: status_tx,
        backend: None,
        state: PlayState::Stopped,
        volume: 0.8,
        seq: 0,
        message: None,
        consecutive_failures: 0,
        local_duration: 0.0,
        musickit_started: false,
    };
    tokio::spawn(actor.run(rx));
    PlayerHandle {
        tx,
        status: status_rx,
    }
}

struct Actor {
    queue: Queue<QueueItem>,
    local: LocalAudio,
    bridge: Option<Bridge>,
    http: reqwest::Client,
    opts: PlayerOptions,
    status: watch::Sender<PlayerStatus>,
    backend: Option<Backend>,
    state: PlayState,
    volume: f32,
    seq: u64,
    message: Option<String>,
    consecutive_failures: usize,
    local_duration: f64,
    /// MusicKit reported "playing" for the current `seq` at least once.
    musickit_started: bool,
}

impl Actor {
    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<PlayerCmd>) {
        let mut bridge_rx = self.bridge.as_ref().map(|b| b.subscribe_status());
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(PlayerCmd::SetBridge(b)) => {
                        bridge_rx = Some(b.subscribe_status());
                        self.bridge = Some(b);
                    }
                    Some(cmd) => self.handle(cmd).await,
                    None => break,
                },
                changed = async {
                    match bridge_rx.as_mut() {
                        Some(r) => r.changed().await,
                        None => std::future::pending().await,
                    }
                } => {
                    if changed.is_err() { bridge_rx = None; }
                    self.on_bridge_status().await;
                }
                _ = tick.tick() => self.on_tick().await,
            }
            self.publish();
        }
        self.local.send(LocalCmd::Stop);
    }

    fn bridge_status(&self) -> BridgeStatus {
        self.bridge.as_ref().map(|b| b.status()).unwrap_or_default()
    }

    fn publish(&self) {
        let bridge = self.bridge_status();
        let (position, duration) = match self.backend {
            Some(Backend::MusicKit) => (bridge.time, bridge.duration),
            Some(_) => {
                let st = self.local.state();
                (
                    st.position.as_secs_f64(),
                    st.duration
                        .map(|d| d.as_secs_f64())
                        .unwrap_or(self.local_duration),
                )
            }
            None => (0.0, 0.0),
        };
        let (queue, queue_index) = self.queue.in_order();
        self.status.send_replace(PlayerStatus {
            current: self.queue.current().cloned(),
            backend: self.backend,
            state: self.state,
            position,
            duration,
            volume: self.volume,
            shuffle: self.queue.shuffle,
            repeat: self.queue.repeat,
            queue,
            queue_index,
            message: self.message.clone(),
            bridge,
        });
    }

    async fn handle(&mut self, cmd: PlayerCmd) {
        match cmd {
            PlayerCmd::PlayQueue { items, start } => {
                self.queue.set(items, start);
                self.consecutive_failures = 0;
                self.start_current().await;
            }
            PlayerCmd::Append(items) => {
                let was_empty = self.queue.current().is_none();
                self.queue.append(items);
                if was_empty {
                    self.start_current().await;
                }
            }
            PlayerCmd::PlayNext(items) => {
                let was_empty = self.queue.current().is_none();
                self.queue.play_next(items);
                if was_empty {
                    self.start_current().await;
                }
            }
            PlayerCmd::Jump(i) => {
                self.queue.jump(i);
                self.start_current().await;
            }
            PlayerCmd::Toggle => self.toggle().await,
            PlayerCmd::Next => {
                self.stop_backend();
                if self.queue.advance(false).is_some() {
                    self.start_current().await;
                } else {
                    self.state = PlayState::Stopped;
                }
            }
            PlayerCmd::Prev => {
                if self.position() > 3.0 {
                    self.seek_to(0.0);
                } else {
                    self.stop_backend();
                    self.queue.back();
                    self.start_current().await;
                }
            }
            PlayerCmd::SeekBy(delta) => {
                let target = (self.position() + delta).max(0.0);
                self.seek_to(target);
            }
            PlayerCmd::SeekTo(t) => self.seek_to(t.max(0.0)),
            PlayerCmd::SetBridge(b) => self.bridge = Some(b),
            PlayerCmd::SetPreferLocal(on) => self.opts.prefer_local_lossless = on,
            PlayerCmd::VolumeBy(_) | PlayerCmd::SetVolume(_) => {
                self.volume = match cmd {
                    PlayerCmd::SetVolume(v) => v,
                    PlayerCmd::VolumeBy(d) => self.volume + d,
                    _ => unreachable!(),
                }
                .clamp(0.0, 1.0);
                self.local.send(LocalCmd::Volume(self.volume));
                if let Some(b) = &self.bridge {
                    b.send(BridgeCommand::Volume { value: self.volume });
                }
            }
            PlayerCmd::ToggleShuffle => {
                let on = !self.queue.shuffle;
                self.queue.set_shuffle(on);
            }
            PlayerCmd::CycleRepeat => self.queue.repeat = self.queue.repeat.cycle(),
            PlayerCmd::Stop => {
                if self.backend == Some(Backend::MusicKit) {
                    self.bridge.as_ref().map(|b| b.send(BridgeCommand::Stop));
                }
                self.stop_backend();
                self.queue.clear();
                self.state = PlayState::Stopped;
                self.backend = None;
            }
        }
    }

    fn position(&self) -> f64 {
        match self.backend {
            Some(Backend::MusicKit) => self.bridge_status().time,
            Some(_) => self.local.state().position.as_secs_f64(),
            None => 0.0,
        }
    }

    fn seek_to(&mut self, t: f64) {
        match self.backend {
            Some(Backend::MusicKit) => {
                if let Some(b) = &self.bridge {
                    b.send(BridgeCommand::Seek { time: t });
                }
            }
            Some(_) => self.local.send(LocalCmd::Seek(Duration::from_secs_f64(t))),
            None => {}
        }
    }

    async fn toggle(&mut self) {
        match (self.state, self.backend) {
            (PlayState::Playing, Some(Backend::MusicKit)) => {
                self.bridge.as_ref().map(|b| b.send(BridgeCommand::Pause));
                self.state = PlayState::Paused;
            }
            (PlayState::Paused, Some(Backend::MusicKit)) => {
                self.bridge.as_ref().map(|b| b.send(BridgeCommand::Play));
                self.state = PlayState::Playing;
            }
            (PlayState::Playing, Some(_)) => {
                self.local.send(LocalCmd::Pause);
                self.state = PlayState::Paused;
            }
            (PlayState::Paused, Some(_)) => {
                self.local.send(LocalCmd::Resume);
                self.state = PlayState::Playing;
            }
            _ if self.queue.current().is_some() => self.start_current().await,
            _ => {}
        }
    }

    fn stop_backend(&mut self) {
        match self.backend {
            Some(Backend::MusicKit) => {
                self.bridge.as_ref().map(|b| b.send(BridgeCommand::Pause));
            }
            Some(_) => self.local.send(LocalCmd::Stop),
            None => {}
        }
    }

    /// Start whatever the queue points at, choosing the best available source.
    async fn start_current(&mut self) {
        self.stop_backend();
        self.backend = None;
        self.message = None;
        let Some(item) = self.queue.current().cloned() else {
            self.state = PlayState::Stopped;
            return;
        };
        self.state = PlayState::Loading;
        self.publish();

        let bridge_ready = self.bridge_status().is_ready();
        let local = item.local.clone().filter(|f| f.path.exists());
        let use_local = local
            .as_ref()
            .is_some_and(|f| (f.lossless && self.opts.prefer_local_lossless) || !bridge_ready);

        let result: Result<Backend> = if use_local {
            let f = local.unwrap();
            self.local_duration = f.duration_ms.unwrap_or(0) as f64 / 1000.0;
            self.local
                .load(LocalSource::File(f.path.clone()), self.volume)
                .map(|_| Backend::Local)
        } else if bridge_ready {
            self.seq += 1;
            self.musickit_started = false;
            let b = self.bridge.as_ref().unwrap();
            b.send(BridgeCommand::Volume { value: self.volume });
            if b.send(BridgeCommand::PlaySong {
                id: item.song.play_id().to_string(),
                seq: self.seq,
                start_time: 0.0,
            }) {
                Ok(Backend::MusicKit)
            } else {
                Err(anyhow!("The player is not connected"))
            }
        } else if let Some(url) = item.song.preview_url.clone() {
            self.message = Some(
                "Playing a 30-second preview. Sign in and keep the player open for full tracks."
                    .into(),
            );
            match self.fetch(&url).await {
                Ok(bytes) => {
                    self.local_duration = 30.0;
                    self.local
                        .load(LocalSource::Bytes(bytes), self.volume)
                        .map(|_| Backend::Preview)
                }
                Err(e) => Err(e),
            }
        } else {
            Err(anyhow!(
                "Can't play “{}”: sign in and open the player, or add your own copy of it",
                item.song.name
            ))
        };

        match result {
            Ok(backend) => {
                self.backend = Some(backend);
                self.state = PlayState::Playing;
                self.consecutive_failures = 0;
            }
            Err(e) => {
                self.message = Some(e.to_string());
                self.consecutive_failures += 1;
                self.state = PlayState::Stopped;
                if self.consecutive_failures < self.queue.len().min(5)
                    && self.queue.advance(false).is_some()
                {
                    Box::pin(self.start_current()).await;
                }
            }
        }
    }

    async fn fetch(&self, url: &str) -> Result<Vec<u8>> {
        let resp = self
            .http
            .get(url)
            .timeout(Duration::from_secs(20))
            .send()
            .await?
            .error_for_status()?;
        Ok(resp.bytes().await?.to_vec())
    }

    async fn track_ended(&mut self) {
        self.backend = None;
        if self.queue.advance(true).is_some() {
            self.start_current().await;
        } else {
            self.state = PlayState::Stopped;
        }
    }

    async fn on_tick(&mut self) {
        if matches!(self.backend, Some(Backend::Local | Backend::Preview)) {
            let st = self.local.state();
            if let Some(err) = st.error {
                self.message = Some(err);
            }
            if st.finished && self.state == PlayState::Playing {
                self.track_ended().await;
            }
        }
    }

    async fn on_bridge_status(&mut self) {
        if self.backend != Some(Backend::MusicKit) {
            return;
        }
        let st = self.bridge_status();
        if !st.connected {
            self.state = PlayState::Paused;
            self.message = Some(
                "The player was closed. Reopen it from Home or Settings to keep streaming.".into(),
            );
            return;
        }
        if let Some((seq, err)) = &st.error {
            if *seq == self.seq && self.state != PlayState::Stopped {
                self.message = Some(format!("Apple Music: {err}"));
                self.consecutive_failures += 1;
                if self.consecutive_failures < 5 {
                    self.track_ended().await;
                } else {
                    self.state = PlayState::Stopped;
                }
                return;
            }
        }
        if st.seq != self.seq {
            return; // status for an older request
        }
        match st.state.as_str() {
            "playing" => {
                self.musickit_started = true;
                self.state = PlayState::Playing;
            }
            "paused" if self.musickit_started => self.state = PlayState::Paused,
            _ if st.track_finished()
                && self.musickit_started
                && self.state != PlayState::Stopped =>
            {
                self.musickit_started = false;
                self.track_ended().await;
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Local audio thread (rodio's output stream is not Send, so it lives on its own thread)
// ---------------------------------------------------------------------------

enum LocalSource {
    File(PathBuf),
    Bytes(Vec<u8>),
}

enum LocalCmd {
    Load(
        LocalSource,
        f32,
        std::sync::mpsc::Sender<Result<(), String>>,
    ),
    Pause,
    Resume,
    Stop,
    Seek(Duration),
    Volume(f32),
}

#[derive(Debug, Clone, Default)]
struct LocalState {
    position: Duration,
    duration: Option<Duration>,
    finished: bool,
    error: Option<String>,
}

struct LocalAudio {
    tx: std::sync::mpsc::Sender<LocalCmd>,
    state: Arc<Mutex<LocalState>>,
}

impl LocalAudio {
    fn spawn() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<LocalCmd>();
        let state = Arc::new(Mutex::new(LocalState::default()));
        let st = state.clone();
        std::thread::Builder::new()
            .name("rmhusic-audio".into())
            .spawn(move || audio_thread(rx, st))
            .expect("spawn audio thread");
        Self { tx, state }
    }

    fn send(&self, cmd: LocalCmd) {
        let _ = self.tx.send(cmd);
    }

    fn state(&self) -> LocalState {
        self.state.lock().unwrap().clone()
    }

    fn load(&self, src: LocalSource, volume: f32) -> Result<()> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(LocalCmd::Load(src, volume, tx));
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| anyhow!("audio thread did not respond"))?
            .map_err(|e| anyhow!(e))
    }
}

fn decoder_for(src: LocalSource) -> Result<rodio::Decoder<Box<dyn ReadSeek>>, String> {
    let reader: Box<dyn ReadSeek> = match src {
        LocalSource::File(p) => Box::new(BufReader::new(
            std::fs::File::open(&p).map_err(|e| format!("{}: {e}", p.display()))?,
        )),
        LocalSource::Bytes(b) => Box::new(Cursor::new(b)),
    };
    rodio::Decoder::new(reader).map_err(|e| format!("cannot decode: {e}"))
}

trait ReadSeek: std::io::Read + std::io::Seek + Send + Sync {}
impl<T: std::io::Read + std::io::Seek + Send + Sync> ReadSeek for T {}

fn audio_thread(rx: std::sync::mpsc::Receiver<LocalCmd>, state: Arc<Mutex<LocalState>>) {
    use rodio::Source;
    let mut output: Option<(rodio::OutputStream, rodio::OutputStreamHandle)> = None;
    let mut sink: Option<rodio::Sink> = None;

    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(LocalCmd::Load(src, volume, reply)) => {
                if let Some(s) = sink.take() {
                    s.stop();
                }
                if output.is_none() {
                    match rodio::OutputStream::try_default() {
                        Ok(o) => output = Some(o),
                        Err(e) => {
                            let _ = reply.send(Err(format!("no audio output device: {e}")));
                            continue;
                        }
                    }
                }
                let handle = &output.as_ref().unwrap().1;
                let result = decoder_for(src).and_then(|dec| {
                    let duration = dec.total_duration();
                    let s = rodio::Sink::try_new(handle).map_err(|e| e.to_string())?;
                    s.set_volume(volume);
                    s.append(dec);
                    Ok((s, duration))
                });
                match result {
                    Ok((s, duration)) => {
                        *state.lock().unwrap() = LocalState {
                            duration,
                            ..Default::default()
                        };
                        sink = Some(s);
                        let _ = reply.send(Ok(()));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
            }
            Ok(LocalCmd::Pause) => sink.as_ref().map(|s| s.pause()).unwrap_or(()),
            Ok(LocalCmd::Resume) => sink.as_ref().map(|s| s.play()).unwrap_or(()),
            Ok(LocalCmd::Stop) => {
                if let Some(s) = sink.take() {
                    s.stop();
                }
                *state.lock().unwrap() = LocalState::default();
            }
            Ok(LocalCmd::Seek(to)) => {
                if let Some(s) = &sink {
                    if let Err(e) = s.try_seek(to) {
                        state.lock().unwrap().error = Some(format!("seek failed: {e}"));
                    }
                }
            }
            Ok(LocalCmd::Volume(v)) => sink.as_ref().map(|s| s.set_volume(v)).unwrap_or(()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if let Some(s) = &sink {
            let mut st = state.lock().unwrap();
            st.position = s.get_pos();
            st.finished = s.empty();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_local_wav() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.wav");
        crate::local::tests::write_wav(&p, 44_100, 0.5);
        use rodio::Source;
        let dec = decoder_for(LocalSource::File(p)).unwrap();
        assert_eq!(dec.sample_rate(), 44_100);
        assert_eq!(dec.channels(), 1);
    }

    #[test]
    fn quality_labels() {
        let mut st = PlayerStatus {
            backend: Some(Backend::Local),
            current: Some(QueueItem {
                song: SongRow::default(),
                local: Some(LocalFile {
                    codec: "FLAC".into(),
                    bit_depth: Some(24),
                    sample_rate: Some(96_000),
                    lossless: true,
                    ..Default::default()
                }),
            }),
            ..Default::default()
        };
        assert_eq!(st.quality_label(), "FLAC 24/96 · lossless (local)");
        st.backend = Some(Backend::MusicKit);
        assert!(st.quality_label().contains("AAC"));
    }
}
