//! Terminal UI.

use anyhow::Result;
use apple_music_api::{ApiError, AppleMusicClient, SearchType};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Cell, Clear, LineGauge, List, ListItem, ListState, Paragraph, Row, Table,
    TableState, Wrap,
};
use ratatui::Frame;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

use crate::bridge::Bridge;
use crate::config::{self, Config, Paths};
use crate::player::{Backend, PlayState, PlayerCmd, PlayerHandle, PlayerStatus, QueueItem};
use crate::store::{AlbumRow, ArtistRow, LocalFile, PlaylistRow, SongRow, Store};
use crate::sync::{self, SyncOptions, SyncReport};

const ACCENT: Color = Color::Rgb(250, 88, 135);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Songs,
    Albums,
    Artists,
    Playlists,
    Search,
    Recent,
    Local,
    Queue,
}

const VIEWS: [View; 8] = [
    View::Songs,
    View::Albums,
    View::Artists,
    View::Playlists,
    View::Search,
    View::Recent,
    View::Local,
    View::Queue,
];

impl View {
    fn label(self) -> &'static str {
        match self {
            View::Songs => "Songs",
            View::Albums => "Albums",
            View::Artists => "Artists",
            View::Playlists => "Playlists",
            View::Search => "Search",
            View::Recent => "Recently Played",
            View::Local => "Local Lossless",
            View::Queue => "Up Next",
        }
    }
}

#[derive(Debug, Clone)]
enum SearchItem {
    Song(SongRow),
    Album(AlbumRow),
    Artist(ArtistRow),
    Playlist(PlaylistRow),
}

#[derive(Debug, Clone, PartialEq)]
enum SongSource {
    Library,
    Playlist(String),
    Catalog,
}

#[derive(Debug, Clone)]
enum Screen {
    Songs {
        title: String,
        rows: Vec<SongRow>,
        source: SongSource,
    },
    Albums(Vec<AlbumRow>),
    Artists(Vec<ArtistRow>),
    Playlists(Vec<PlaylistRow>),
    Search {
        term: String,
        items: Vec<SearchItem>,
    },
    Local(Vec<LocalFile>),
    Queue,
    Message(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputKind {
    Filter,
    Search,
    NewPlaylist,
}

enum Mode {
    Normal,
    Input(InputKind),
    Picker {
        playlists: Vec<PlaylistRow>,
        state: ListState,
        songs: Vec<SongRow>,
    },
}

enum AppEvent {
    Info(String),
    Error(String),
    SyncProgress(String),
    SyncDone(Result<SyncReport, String>),
    SearchDone(String, Vec<SearchItem>),
    Tracks { title: String, rows: Vec<SongRow> },
    SignedIn,
}

pub struct Ctx {
    pub paths: Paths,
    pub config: Config,
    pub store: Store,
    pub client: AppleMusicClient,
    pub bridge: Option<Bridge>,
    pub player: PlayerHandle,
}

struct App {
    ctx: Ctx,
    view: View,
    stack: Vec<Screen>,
    table: TableState,
    filter: String,
    input: String,
    mode: Mode,
    status: Option<(String, bool, Instant)>,
    syncing: Option<String>,
    matches: HashMap<String, LocalFile>,
    ratings: HashMap<String, i8>,
    show_help: bool,
    quit: bool,
    tx: mpsc::UnboundedSender<AppEvent>,
    player_status: PlayerStatus,
}

pub async fn run(ctx: Ctx) -> Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut app = App {
        ctx,
        view: View::Songs,
        stack: Vec::new(),
        table: TableState::default(),
        filter: String::new(),
        input: String::new(),
        mode: Mode::Normal,
        status: None,
        syncing: None,
        matches: HashMap::new(),
        ratings: HashMap::new(),
        show_help: false,
        quit: false,
        tx,
        player_status: PlayerStatus::default(),
    };
    app.reload_caches();
    app.open_view(View::Songs);
    app.watch_sign_in();
    app.start_auto_sync();

    // Keyboard input comes from a blocking thread.
    let (key_tx, mut key_rx) = mpsc::unbounded_channel::<Event>();
    std::thread::spawn(move || loop {
        if event::poll(Duration::from_millis(200)).unwrap_or(false) {
            match event::read() {
                Ok(ev) => {
                    if key_tx.send(ev).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        } else if key_tx.is_closed() {
            break;
        }
    });

    // Audio libraries (ALSA in particular) print to stderr, which would draw
    // over the UI. Send stderr to the log file while the UI is up.
    let _stderr = StderrRedirect::to(&app.ctx.paths.log_file());
    let mut terminal = ratatui::init();
    let result = async {
        while !app.quit {
            app.player_status = app.ctx.player.status();
            terminal.draw(|f| app.draw(f))?;
            tokio::select! {
                Some(ev) = key_rx.recv() => {
                    if let Event::Key(k) = ev {
                        if k.kind == KeyEventKind::Press {
                            app.on_key(k);
                        }
                    }
                }
                Some(ev) = rx.recv() => app.on_event(ev),
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
            }
        }
        anyhow::Ok(())
    }
    .await;
    ratatui::restore();
    app.ctx.player.send(PlayerCmd::Stop);
    result
}

impl App {
    // ------------------------------------------------------------------
    // State helpers
    // ------------------------------------------------------------------

    fn info(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), false, Instant::now()));
    }

    fn error(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), true, Instant::now()));
    }

    fn signed_in(&self) -> bool {
        self.ctx.client.is_signed_in()
    }

    fn reload_caches(&mut self) {
        self.matches = self.ctx.store.local_matches().unwrap_or_default();
        self.ratings = self.ctx.store.ratings().unwrap_or_default();
    }

    fn screen(&self) -> &Screen {
        self.stack.last().unwrap_or(&Screen::Queue)
    }

    fn push(&mut self, screen: Screen) {
        self.stack.push(screen);
        self.table.select(Some(0));
        self.filter.clear();
    }

    fn open_view(&mut self, view: View) {
        self.view = view;
        self.stack.clear();
        let store = &self.ctx.store;
        let screen = match view {
            View::Songs => Screen::Songs {
                title: "Songs".into(),
                rows: store.songs().unwrap_or_default(),
                source: SongSource::Library,
            },
            View::Albums => Screen::Albums(store.albums().unwrap_or_default()),
            View::Artists => Screen::Artists(store.artists().unwrap_or_default()),
            View::Playlists => Screen::Playlists(store.playlists().unwrap_or_default()),
            View::Search => Screen::Search {
                term: String::new(),
                items: Vec::new(),
            },
            View::Local => Screen::Local(store.local_files().unwrap_or_default()),
            View::Queue => Screen::Queue,
            View::Recent => {
                self.fetch_recent();
                Screen::Message("Loading recently played…".into())
            }
        };
        let empty_library = matches!(&screen, Screen::Songs { rows, .. } if rows.is_empty());
        self.push(screen);
        if empty_library {
            let msg = if self.signed_in() {
                "Library is empty here. Press S to sync with Apple Music."
            } else {
                "Not signed in. Press o to open the sign-in page in your browser."
            };
            self.info(msg);
        }
    }

    fn refresh_current(&mut self) {
        let sel = self.table.selected();
        let depth = self.stack.len();
        if depth <= 1 {
            if self.view != View::Recent && self.view != View::Search {
                self.open_view(self.view);
            }
        } else if let Some(Screen::Songs {
            source: SongSource::Playlist(id),
            title,
            ..
        }) = self.stack.last().cloned()
        {
            let rows = self.ctx.store.playlist_tracks(&id).unwrap_or_default();
            *self.stack.last_mut().unwrap() = Screen::Songs {
                title,
                rows,
                source: SongSource::Playlist(id),
            };
        }
        self.table.select(sel);
    }

    /// Indices of rows in the current screen that pass the filter.
    fn visible(&self) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        let hit =
            |parts: &[&str]| f.is_empty() || parts.iter().any(|p| p.to_lowercase().contains(&f));
        match self.screen() {
            Screen::Songs { rows, .. } => rows
                .iter()
                .enumerate()
                .filter(|(_, s)| hit(&[&s.name, &s.artist, &s.album]))
                .map(|(i, _)| i)
                .collect(),
            Screen::Albums(rows) => rows
                .iter()
                .enumerate()
                .filter(|(_, a)| hit(&[&a.name, &a.artist]))
                .map(|(i, _)| i)
                .collect(),
            Screen::Artists(rows) => rows
                .iter()
                .enumerate()
                .filter(|(_, a)| hit(&[&a.name]))
                .map(|(i, _)| i)
                .collect(),
            Screen::Playlists(rows) => rows
                .iter()
                .enumerate()
                .filter(|(_, p)| hit(&[&p.name]))
                .map(|(i, _)| i)
                .collect(),
            Screen::Search { items, .. } => (0..items.len()).collect(),
            Screen::Local(rows) => rows
                .iter()
                .enumerate()
                .filter(|(_, l)| hit(&[&l.title, &l.artist, &l.album]))
                .map(|(i, _)| i)
                .collect(),
            Screen::Queue => (0..self.player_status.queue.len()).collect(),
            Screen::Message(_) => vec![],
        }
    }

    fn selected_index(&self) -> Option<usize> {
        let vis = self.visible();
        self.table.selected().and_then(|i| vis.get(i).copied())
    }

    fn queue_item(&self, song: &SongRow) -> QueueItem {
        let local = self
            .matches
            .get(&song.id)
            .or_else(|| song.catalog_id.as_ref().and_then(|c| self.matches.get(c)))
            .cloned();
        QueueItem {
            song: song.clone(),
            local,
        }
    }

    fn selected_song(&self) -> Option<SongRow> {
        let i = self.selected_index()?;
        match self.screen() {
            Screen::Songs { rows, .. } => rows.get(i).cloned(),
            Screen::Search { items, .. } => match items.get(i)? {
                SearchItem::Song(s) => Some(s.clone()),
                _ => None,
            },
            Screen::Queue => self.player_status.queue.get(i).map(|q| q.song.clone()),
            _ => None,
        }
    }

    // ------------------------------------------------------------------
    // Background work
    // ------------------------------------------------------------------

    fn spawn<F>(&self, fut: F)
    where
        F: std::future::Future<Output = Option<AppEvent>> + Send + 'static,
    {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            if let Some(ev) = fut.await {
                let _ = tx.send(ev);
            }
        });
    }

    fn api_error(e: ApiError) -> AppEvent {
        match e {
            ApiError::Unauthorized { .. } => AppEvent::Error(
                "Apple Music rejected the session. Press o to sign in again.".into(),
            ),
            ApiError::NotSignedIn => AppEvent::Error("Not signed in. Press o to sign in.".into()),
            e => AppEvent::Error(e.to_string()),
        }
    }

    fn start_sync(&mut self) {
        if self.syncing.is_some() {
            return;
        }
        if !self.signed_in() {
            self.error("Not signed in. Press o to sign in.");
            return;
        }
        self.syncing = Some("starting…".into());
        let (client, store, tx) = (
            self.ctx.client.clone(),
            self.ctx.store.clone(),
            self.tx.clone(),
        );
        let opts = SyncOptions {
            ratings: self.ctx.config.sync_ratings,
        };
        self.spawn(async move {
            let progress_tx = tx.clone();
            let progress = move |m: &str| {
                let _ = progress_tx.send(AppEvent::SyncProgress(m.to_string()));
            };
            let res = sync::sync(&client, &store, &opts, &progress).await;
            if res.is_ok() {
                let _ = crate::local::rematch(&store);
            }
            Some(AppEvent::SyncDone(res.map_err(
                |e| match e.downcast::<ApiError>() {
                    Ok(ApiError::Unauthorized { .. }) => {
                        "Apple Music rejected the session. Press o to sign in again.".to_string()
                    }
                    Ok(e) => e.to_string(),
                    Err(e) => e.to_string(),
                },
            )))
        });
    }

    fn start_auto_sync(&self) {
        let minutes = self.ctx.config.auto_sync_minutes;
        let stale = self
            .ctx
            .store
            .meta("last_sync")
            .ok()
            .flatten()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
            .map(|t| {
                (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_minutes()
                    >= minutes.max(1) as i64
            })
            .unwrap_or(true);
        if stale && self.signed_in() {
            let _ = self.tx.send(AppEvent::Info("__sync__".into()));
        }
        if minutes == 0 {
            return;
        }
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(minutes * 60));
            every.tick().await;
            loop {
                every.tick().await;
                if tx.send(AppEvent::Info("__sync__".into())).is_err() {
                    break;
                }
            }
        });
    }

    /// Save the Music User Token whenever the browser page delivers a new one.
    fn watch_sign_in(&self) {
        let Some(bridge) = self.ctx.bridge.clone() else {
            return;
        };
        let (client, paths, tx) = (
            self.ctx.client.clone(),
            self.ctx.paths.clone(),
            self.tx.clone(),
        );
        tokio::spawn(async move {
            let mut rx = bridge.subscribe_token();
            while rx.changed().await.is_ok() {
                let Some((token, _sf)) = rx.borrow_and_update().clone() else {
                    continue;
                };
                if config::load_user_token(&paths).as_deref() == Some(token.as_str())
                    && client.is_signed_in()
                {
                    continue;
                }
                if let Err(e) = config::save_user_token(&paths, &token) {
                    let _ = tx.send(AppEvent::Error(format!("could not save sign-in: {e}")));
                }
                client.set_music_user_token(Some(token));
                let _ = tx.send(AppEvent::SignedIn);
            }
        });
    }

    fn fetch_recent(&self) {
        let client = self.ctx.client.clone();
        self.spawn(async move {
            Some(match client.recently_played_tracks(30).await {
                Ok(songs) => AppEvent::Tracks {
                    title: "Recently Played".into(),
                    rows: songs.iter().map(SongRow::from_resource).collect(),
                },
                Err(e) => Self::api_error(e),
            })
        });
    }

    fn search(&mut self, term: String) {
        self.info(format!("Searching Apple Music for \"{term}\"…"));
        let client = self.ctx.client.clone();
        self.spawn(async move {
            let types = [
                SearchType::Songs,
                SearchType::Albums,
                SearchType::Artists,
                SearchType::Playlists,
            ];
            Some(match client.search(&term, &types, 25).await {
                Ok(r) => {
                    let mut items = Vec::new();
                    if let Some(p) = r.songs {
                        items.extend(
                            p.data
                                .iter()
                                .map(|s| SearchItem::Song(SongRow::from_resource(s))),
                        );
                    }
                    if let Some(p) = r.albums {
                        items.extend(
                            p.data
                                .iter()
                                .map(|a| SearchItem::Album(AlbumRow::from_resource(a))),
                        );
                    }
                    if let Some(p) = r.artists {
                        items.extend(
                            p.data
                                .iter()
                                .map(|a| SearchItem::Artist(ArtistRow::from_resource(a))),
                        );
                    }
                    if let Some(p) = r.playlists {
                        items.extend(
                            p.data
                                .iter()
                                .map(|pl| SearchItem::Playlist(PlaylistRow::from_resource(pl))),
                        );
                    }
                    AppEvent::SearchDone(term, items)
                }
                Err(e) => Self::api_error(e),
            })
        });
    }

    fn fetch_tracks(&mut self, title: String, kind: &'static str, id: String) {
        self.info(format!("Loading {title}…"));
        let client = self.ctx.client.clone();
        self.spawn(async move {
            let res = match kind {
                "album" => client.catalog_album_tracks(&id).await,
                "playlist" => client.catalog_playlist_tracks(&id).await,
                "library-album" => client.library_album_tracks(&id).await,
                _ => client.catalog_artist_top_songs(&id).await,
            };
            Some(match res {
                Ok(songs) => AppEvent::Tracks {
                    title,
                    rows: songs.iter().map(SongRow::from_resource).collect(),
                },
                Err(e) => Self::api_error(e),
            })
        });
    }

    fn on_event(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::Info(m) if m == "__sync__" => self.start_sync(),
            AppEvent::Info(m) => self.info(m),
            AppEvent::Error(m) => {
                if let Some(Screen::Message(_)) = self.stack.last() {
                    *self.stack.last_mut().unwrap() = Screen::Message(m.clone());
                }
                self.error(m)
            }
            AppEvent::SyncProgress(m) => self.syncing = Some(m),
            AppEvent::SyncDone(res) => {
                self.syncing = None;
                self.reload_caches();
                match res {
                    Ok(r) => {
                        let msg = format!("Synced: {r}");
                        if r.push_failures.is_empty() {
                            self.info(msg)
                        } else {
                            self.error(format!("{msg}: {}", r.push_failures.join("; ")))
                        }
                        self.refresh_current();
                    }
                    Err(e) => self.error(format!("Sync failed: {e}")),
                }
            }
            AppEvent::SearchDone(term, items) => {
                let n = items.len();
                if self.view == View::Search {
                    self.stack.clear();
                    self.push(Screen::Search {
                        term: term.clone(),
                        items,
                    });
                }
                self.info(format!("{n} results for \"{term}\""));
            }
            AppEvent::Tracks { title, rows } => {
                if matches!(self.stack.last(), Some(Screen::Message(_))) {
                    self.stack.pop();
                }
                let source = SongSource::Catalog;
                self.push(Screen::Songs {
                    title,
                    rows,
                    source,
                });
                self.status = None;
            }
            AppEvent::SignedIn => {
                self.info("Signed in to Apple Music. Syncing your library…");
                self.start_sync();
            }
        }
    }

    // ------------------------------------------------------------------
    // Input
    // ------------------------------------------------------------------

    fn on_key(&mut self, k: KeyEvent) {
        match &mut self.mode {
            Mode::Input(kind) => {
                let kind = *kind;
                self.on_input_key(kind, k);
                return;
            }
            Mode::Picker { .. } => {
                self.on_picker_key(k);
                return;
            }
            Mode::Normal => {}
        }
        if self.show_help {
            self.show_help = false;
            return;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let len = self.visible().len();
        let player = self.ctx.player.clone();
        match k.code {
            KeyCode::Char('c') if ctrl => self.quit = true,
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Tab | KeyCode::BackTab => {
                let i = VIEWS.iter().position(|v| *v == self.view).unwrap_or(0);
                let next = if k.code == KeyCode::Tab {
                    (i + 1) % VIEWS.len()
                } else {
                    (i + VIEWS.len() - 1) % VIEWS.len()
                };
                self.open_view(VIEWS[next]);
            }
            KeyCode::Char(c @ '1'..='8') => self.open_view(VIEWS[c as usize - '1' as usize]),
            KeyCode::Down | KeyCode::Char('j') => self.move_sel(1, len),
            KeyCode::Up | KeyCode::Char('k') => self.move_sel(-1, len),
            KeyCode::PageDown => self.move_sel(20, len),
            KeyCode::PageUp => self.move_sel(-20, len),
            KeyCode::Char('d') if ctrl => self.move_sel(20, len),
            KeyCode::Char('u') if ctrl => self.move_sel(-20, len),
            KeyCode::Home | KeyCode::Char('g') => self.table.select(Some(0)),
            KeyCode::End | KeyCode::Char('G') => self.table.select(Some(len.saturating_sub(1))),
            KeyCode::Enter => self.activate(),
            KeyCode::Esc | KeyCode::Backspace => {
                if !self.filter.is_empty() {
                    self.filter.clear();
                } else if self.stack.len() > 1 {
                    self.stack.pop();
                    self.table.select(Some(0));
                }
            }
            KeyCode::Char('/') => {
                self.input.clear();
                self.mode = Mode::Input(if self.view == View::Search {
                    InputKind::Search
                } else {
                    InputKind::Filter
                });
            }
            KeyCode::Char(' ') => player.send(PlayerCmd::Toggle),
            KeyCode::Char('n') => player.send(PlayerCmd::Next),
            KeyCode::Char('b') => player.send(PlayerCmd::Prev),
            KeyCode::Char(']') | KeyCode::Right => player.send(PlayerCmd::SeekBy(10.0)),
            KeyCode::Char('[') | KeyCode::Left => player.send(PlayerCmd::SeekBy(-10.0)),
            KeyCode::Char('=') | KeyCode::Char('+') => player.send(PlayerCmd::VolumeBy(0.05)),
            KeyCode::Char('-') => player.send(PlayerCmd::VolumeBy(-0.05)),
            KeyCode::Char('z') => player.send(PlayerCmd::ToggleShuffle),
            KeyCode::Char('r') => player.send(PlayerCmd::CycleRepeat),
            KeyCode::Char('x') => player.send(PlayerCmd::Stop),
            KeyCode::Char('e') => self.enqueue(false),
            KeyCode::Char('E') => self.enqueue(true),
            KeyCode::Char('a') => self.add_to_library(),
            KeyCode::Char('p') => self.open_picker(),
            KeyCode::Char('N') => {
                self.input.clear();
                self.mode = Mode::Input(InputKind::NewPlaylist);
            }
            KeyCode::Char('l') => self.rate(1),
            KeyCode::Char('D') => self.rate(-1),
            KeyCode::Char('S') => self.start_sync(),
            KeyCode::Char('R') => {
                self.reload_caches();
                self.refresh_current();
            }
            KeyCode::Char('o') => self.open_bridge(),
            _ => {}
        }
    }

    fn move_sel(&mut self, delta: i64, len: usize) {
        if len == 0 {
            self.table.select(None);
            return;
        }
        let cur = self.table.selected().unwrap_or(0) as i64;
        self.table
            .select(Some((cur + delta).clamp(0, len as i64 - 1) as usize));
    }

    fn on_input_key(&mut self, kind: InputKind, k: KeyEvent) {
        match k.code {
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                if kind == InputKind::Filter {
                    self.filter.clear();
                }
            }
            KeyCode::Enter => {
                self.mode = Mode::Normal;
                let text = self.input.trim().to_string();
                match kind {
                    InputKind::Filter => self.table.select(Some(0)),
                    InputKind::Search if !text.is_empty() => self.search(text),
                    InputKind::NewPlaylist if !text.is_empty() => self.create_playlist(text),
                    _ => {}
                }
            }
            KeyCode::Backspace => {
                self.input.pop();
            }
            KeyCode::Char(c) => self.input.push(c),
            _ => {}
        }
        if kind == InputKind::Filter && matches!(self.mode, Mode::Input(_)) {
            self.filter = self.input.clone();
            self.table.select(Some(0));
        }
    }

    fn on_picker_key(&mut self, k: KeyEvent) {
        let Mode::Picker {
            playlists,
            state,
            songs,
        } = &mut self.mode
        else {
            return;
        };
        match k.code {
            KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Normal,
            KeyCode::Down | KeyCode::Char('j') => {
                let i = state.selected().unwrap_or(0);
                state.select(Some((i + 1).min(playlists.len().saturating_sub(1))));
            }
            KeyCode::Up | KeyCode::Char('k') => {
                let i = state.selected().unwrap_or(0);
                state.select(Some(i.saturating_sub(1)));
            }
            KeyCode::Enter => {
                let Some(p) = state.selected().and_then(|i| playlists.get(i)).cloned() else {
                    return;
                };
                let songs = std::mem::take(songs);
                self.mode = Mode::Normal;
                match sync::edit::add_to_playlist(&self.ctx.store, &p.id, &songs) {
                    Ok(()) => {
                        self.info(format!(
                            "Added {} to \"{}\"; sending to Apple Music…",
                            songs.len(),
                            p.name
                        ));
                        self.start_sync();
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // Actions
    // ------------------------------------------------------------------

    fn activate(&mut self) {
        let Some(i) = self.selected_index() else {
            return;
        };
        let vis = self.visible();
        let pos = self.table.selected().unwrap_or(0);
        match self.screen().clone() {
            Screen::Songs { rows, .. } => {
                let items: Vec<QueueItem> =
                    vis.iter().map(|&j| self.queue_item(&rows[j])).collect();
                self.ctx
                    .player
                    .send(PlayerCmd::PlayQueue { items, start: pos });
            }
            Screen::Albums(rows) => {
                let album = rows[i].clone();
                let songs = self.ctx.store.album_songs(&album).unwrap_or_default();
                if songs.is_empty() {
                    self.fetch_tracks(album.name.clone(), "library-album", album.id.clone());
                } else {
                    self.push(Screen::Songs {
                        title: format!("{} — {}", album.name, album.artist),
                        rows: songs,
                        source: SongSource::Library,
                    });
                }
            }
            Screen::Artists(rows) => {
                let a = rows[i].clone();
                let songs = self.ctx.store.artist_songs(&a.name).unwrap_or_default();
                self.push(Screen::Songs {
                    title: a.name,
                    rows: songs,
                    source: SongSource::Library,
                });
            }
            Screen::Playlists(rows) => {
                let p = rows[i].clone();
                let songs = self.ctx.store.playlist_tracks(&p.id).unwrap_or_default();
                self.push(Screen::Songs {
                    title: p.name,
                    rows: songs,
                    source: SongSource::Playlist(p.id),
                });
            }
            Screen::Search { items, .. } => match &items[i] {
                SearchItem::Song(_) => {
                    let songs: Vec<QueueItem> = items
                        .iter()
                        .filter_map(|it| {
                            if let SearchItem::Song(s) = it {
                                Some(self.queue_item(s))
                            } else {
                                None
                            }
                        })
                        .collect();
                    let start = items[..i]
                        .iter()
                        .filter(|it| matches!(it, SearchItem::Song(_)))
                        .count();
                    self.ctx.player.send(PlayerCmd::PlayQueue {
                        items: songs,
                        start,
                    });
                }
                SearchItem::Album(a) => {
                    self.fetch_tracks(format!("{} — {}", a.name, a.artist), "album", a.id.clone())
                }
                SearchItem::Playlist(p) => {
                    self.fetch_tracks(p.name.clone(), "playlist", p.id.clone())
                }
                SearchItem::Artist(a) => {
                    self.fetch_tracks(format!("{} · Top Songs", a.name), "artist", a.id.clone())
                }
            },
            Screen::Local(rows) => {
                let items: Vec<QueueItem> = vis
                    .iter()
                    .map(|&j| {
                        let f = &rows[j];
                        QueueItem {
                            song: SongRow {
                                id: format!("file:{}", f.path.display()),
                                name: f.title.clone(),
                                artist: f.artist.clone(),
                                album: f.album.clone(),
                                duration_ms: f.duration_ms,
                                ..Default::default()
                            },
                            local: Some(f.clone()),
                        }
                    })
                    .collect();
                self.ctx
                    .player
                    .send(PlayerCmd::PlayQueue { items, start: pos });
            }
            Screen::Queue => self.ctx.player.send(PlayerCmd::Jump(i)),
            Screen::Message(_) => {}
        }
    }

    fn enqueue(&mut self, next: bool) {
        let Some(song) = self.selected_song() else {
            return;
        };
        let item = self.queue_item(&song);
        self.info(format!(
            "{} \"{}\"",
            if next { "Playing next:" } else { "Queued" },
            song.name
        ));
        self.ctx.player.send(if next {
            PlayerCmd::PlayNext(vec![item])
        } else {
            PlayerCmd::Append(vec![item])
        });
    }

    fn add_to_library(&mut self) {
        let Some(i) = self.selected_index() else {
            return;
        };
        let res = match self.screen().clone() {
            Screen::Search { items, .. } => match &items[i] {
                SearchItem::Song(s) => {
                    sync::edit::add_to_library(&self.ctx.store, std::slice::from_ref(s), &[], &[])
                        .map(|_| s.name.clone())
                }
                SearchItem::Album(a) => sync::edit::add_to_library(
                    &self.ctx.store,
                    &[],
                    std::slice::from_ref(&a.id),
                    &[],
                )
                .map(|_| a.name.clone()),
                SearchItem::Playlist(p) => sync::edit::add_to_library(
                    &self.ctx.store,
                    &[],
                    &[],
                    std::slice::from_ref(&p.id),
                )
                .map(|_| p.name.clone()),
                SearchItem::Artist(_) => {
                    return self.error("Artists can't be added; add their albums or songs.")
                }
            },
            Screen::Songs {
                rows,
                source: SongSource::Catalog,
                ..
            } => {
                let s = rows[i].clone();
                sync::edit::add_to_library(&self.ctx.store, std::slice::from_ref(&s), &[], &[])
                    .map(|_| s.name)
            }
            _ => return self.info("Already in your library."),
        };
        match res {
            Ok(name) => {
                self.info(format!("Adding \"{name}\" to your library…"));
                self.start_sync();
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    fn rate(&mut self, value: i8) {
        let Some(song) = self
            .selected_song()
            .or_else(|| self.player_status.current.as_ref().map(|c| c.song.clone()))
        else {
            return;
        };
        if song.id.starts_with("file:") {
            return self.error("Local files aren't in Apple Music, so they can't be rated there.");
        }
        let current = self.ratings.get(&song.id).copied().unwrap_or(0);
        let new = if current == value { 0 } else { value };
        match sync::edit::rate(&self.ctx.store, &song.id, new) {
            Ok(()) => {
                self.ratings.insert(song.id.clone(), new);
                let verb = match new {
                    1 => "Loved",
                    -1 => "Suggest less:",
                    _ => "Cleared rating for",
                };
                self.info(format!("{verb} \"{}\"", song.name));
                self.start_sync();
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    fn open_picker(&mut self) {
        let Some(song) = self.selected_song() else {
            return self.error("Select a song first.");
        };
        if song.id.starts_with("file:") {
            return self.error("Local files can't be added to Apple Music playlists.");
        }
        let playlists: Vec<PlaylistRow> = self
            .ctx
            .store
            .playlists()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p.can_edit)
            .collect();
        if playlists.is_empty() {
            return self.error("No editable playlists. Press N to create one.");
        }
        let mut state = ListState::default();
        state.select(Some(0));
        self.mode = Mode::Picker {
            playlists,
            state,
            songs: vec![song],
        };
    }

    fn create_playlist(&mut self, name: String) {
        let songs: Vec<SongRow> = self
            .selected_song()
            .filter(|s| !s.id.starts_with("file:"))
            .into_iter()
            .collect();
        match sync::edit::create_playlist(&self.ctx.store, &name, None, &songs) {
            Ok(_) => {
                self.info(format!(
                    "Creating playlist \"{name}\"{}…",
                    if songs.is_empty() {
                        String::new()
                    } else {
                        format!(" with \"{}\"", songs[0].name)
                    }
                ));
                self.start_sync();
                if self.view == View::Playlists {
                    self.refresh_current();
                }
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    fn open_bridge(&mut self) {
        match &self.ctx.bridge {
            Some(b) => {
                let url = b.url();
                match b.open_in_browser() {
                    Ok(()) => self.info(format!("Opened the player bridge in your browser: {url}")),
                    Err(_) => self.info(format!("Open this in a browser: {url}")),
                }
            }
            None => self.error("The player bridge isn't running (no developer credentials?)."),
        }
    }

    // ------------------------------------------------------------------
    // Drawing
    // ------------------------------------------------------------------

    fn draw(&mut self, f: &mut Frame) {
        let [header, body, now, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(4),
            Constraint::Length(1),
        ])
        .areas(f.area());
        let [side, main] =
            Layout::horizontal([Constraint::Length(20), Constraint::Min(20)]).areas(body);

        self.draw_header(f, header);
        self.draw_sidebar(f, side);
        self.draw_main(f, main);
        self.draw_now_playing(f, now);
        self.draw_footer(f, footer);

        if let Mode::Picker {
            playlists, state, ..
        } = &mut self.mode
        {
            let area = centered(f.area(), 50, 60);
            f.render_widget(Clear, area);
            let items: Vec<ListItem> = playlists
                .iter()
                .map(|p| ListItem::new(p.name.clone()))
                .collect();
            let list = List::new(items)
                .block(
                    Block::bordered()
                        .title(" Add to playlist ")
                        .border_style(Style::new().fg(ACCENT)),
                )
                .highlight_style(Style::new().bg(ACCENT).fg(Color::Black))
                .highlight_symbol("› ");
            f.render_stateful_widget(list, area, state);
        }
        if self.show_help {
            let area = centered(f.area(), 64, 80);
            f.render_widget(Clear, area);
            f.render_widget(
                Paragraph::new(HELP).wrap(Wrap { trim: false }).block(
                    Block::bordered()
                        .title(" Keys ")
                        .border_style(Style::new().fg(ACCENT)),
                ),
                area,
            );
        }
    }

    fn draw_header(&self, f: &mut Frame, area: Rect) {
        let b = &self.player_status.bridge;
        let account = if self.signed_in() {
            Span::raw("signed in").green()
        } else {
            Span::raw("signed out").red()
        };
        let bridge = match (b.connected, b.authorized) {
            (true, true) => Span::raw("streaming ready").green(),
            (true, false) => Span::raw("bridge: sign in in browser").yellow(),
            _ => Span::raw("bridge: closed (o)").dark_gray(),
        };
        let pending = self.ctx.store.outbox(false).map(|o| o.len()).unwrap_or(0);
        let mut spans = vec![
            Span::styled(" amusic ", Style::new().bg(ACCENT).fg(Color::Black).bold()),
            Span::raw("  "),
            account,
            Span::raw(" · ").dark_gray(),
            bridge,
        ];
        if let Some(p) = &self.syncing {
            spans.push(Span::raw(" · ").dark_gray());
            spans.push(Span::raw(format!("⟳ {p}")).cyan());
        }
        if pending > 0 {
            spans.push(Span::raw(" · ").dark_gray());
            spans.push(Span::raw(format!("{pending} change(s) to send")).yellow());
        }
        spans.push(Span::raw("   ? help").dark_gray());
        f.render_widget(Line::from(spans), area);
    }

    fn draw_sidebar(&self, f: &mut Frame, area: Rect) {
        let counts = self.ctx.store.counts().unwrap_or_default();
        let items: Vec<ListItem> = VIEWS
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let n = match v {
                    View::Songs => format!(" {}", counts.0),
                    View::Albums => format!(" {}", counts.1),
                    View::Artists => format!(" {}", counts.2),
                    View::Playlists => format!(" {}", counts.3),
                    _ => String::new(),
                };
                let style = if *v == self.view {
                    Style::new().fg(ACCENT).bold()
                } else {
                    Style::new()
                };
                ListItem::new(Line::from(vec![
                    Span::raw(format!("{} ", i + 1)).dark_gray(),
                    Span::styled(v.label(), style),
                    Span::raw(n).dark_gray(),
                ]))
            })
            .collect();
        f.render_widget(
            List::new(items).block(
                Block::new()
                    .borders(Borders::RIGHT)
                    .border_style(Style::new().dark_gray()),
            ),
            area,
        );
    }

    fn draw_main(&mut self, f: &mut Frame, area: Rect) {
        let vis = self.visible();
        if let Some(sel) = self.table.selected() {
            if sel >= vis.len() {
                self.table.select(if vis.is_empty() {
                    None
                } else {
                    Some(vis.len() - 1)
                });
            }
        } else if !vis.is_empty() {
            self.table.select(Some(0));
        }
        let title = match self.screen() {
            Screen::Songs { title, .. } => title.clone(),
            Screen::Search { term, .. } if term.is_empty() => "Search Apple Music (press /)".into(),
            Screen::Search { term, .. } => format!("Search: {term}"),
            _ => self.view.label().to_string(),
        };
        let mut title = format!(" {title} · {} ", vis.len());
        if !self.filter.is_empty() {
            title.push_str(&format!("· filter: {} ", self.filter));
        }
        let block = Block::new()
            .title(Line::from(title).bold())
            .padding(ratatui::widgets::Padding::horizontal(1));
        let hl = Style::new()
            .bg(Color::Rgb(60, 30, 45))
            .add_modifier(Modifier::BOLD);
        let current_id = self
            .player_status
            .current
            .as_ref()
            .map(|c| c.song.id.clone());

        let (header, rows, widths): (Vec<&str>, Vec<Row>, Vec<Constraint>) = match self.screen() {
            Screen::Message(m) => {
                f.render_widget(
                    Paragraph::new(m.as_str())
                        .wrap(Wrap { trim: true })
                        .block(block),
                    area,
                );
                return;
            }
            Screen::Songs { rows, .. } => (
                vec!["", "Title", "Artist", "Album", "Time", ""],
                vis.iter()
                    .map(|&i| self.song_row(&rows[i], current_id.as_deref()))
                    .collect(),
                song_widths(),
            ),
            Screen::Queue => {
                let q = &self.player_status.queue;
                let cur = self.player_status.queue_index;
                (
                    vec!["", "Title", "Artist", "Album", "Time", ""],
                    q.iter()
                        .enumerate()
                        .map(|(i, it)| {
                            let mut r = self.song_row(&it.song, None);
                            if Some(i) == cur {
                                r = r.style(Style::new().fg(ACCENT).bold());
                            } else if cur.is_some_and(|c| i < c) {
                                r = r.style(Style::new().dark_gray());
                            }
                            r
                        })
                        .collect(),
                    song_widths(),
                )
            }
            Screen::Albums(rows) => (
                vec!["Album", "Artist", "Tracks", "Year"],
                vis.iter()
                    .map(|&i| {
                        let a = &rows[i];
                        Row::new(vec![
                            Cell::from(a.name.clone()),
                            Cell::from(a.artist.clone()),
                            Cell::from(a.track_count.map(|n| n.to_string()).unwrap_or_default()),
                            Cell::from(year(&a.release_date)),
                        ])
                    })
                    .collect(),
                vec![
                    Constraint::Percentage(50),
                    Constraint::Percentage(35),
                    Constraint::Length(7),
                    Constraint::Length(5),
                ],
            ),
            Screen::Artists(rows) => (
                vec!["Artist"],
                vis.iter()
                    .map(|&i| Row::new(vec![rows[i].name.clone()]))
                    .collect(),
                vec![Constraint::Percentage(100)],
            ),
            Screen::Playlists(rows) => (
                vec!["Playlist", "Description", ""],
                vis.iter()
                    .map(|&i| {
                        let p = &rows[i];
                        let flag = if p.is_pending() {
                            "sending…"
                        } else if p.id.starts_with("failed:") {
                            "rejected"
                        } else if p.can_edit {
                            ""
                        } else {
                            "read-only"
                        };
                        Row::new(vec![
                            Cell::from(p.name.clone()),
                            Cell::from(
                                p.description
                                    .clone()
                                    .unwrap_or_default()
                                    .lines()
                                    .next()
                                    .unwrap_or("")
                                    .to_string(),
                            )
                            .dark_gray(),
                            Cell::from(flag).dark_gray(),
                        ])
                    })
                    .collect(),
                vec![
                    Constraint::Percentage(45),
                    Constraint::Percentage(45),
                    Constraint::Length(10),
                ],
            ),
            Screen::Search { items, .. } => (
                vec!["", "Name", "By", "Info"],
                items
                    .iter()
                    .map(|it| match it {
                        SearchItem::Song(s) => Row::new(vec![
                            Cell::from("♪").fg(ACCENT),
                            Cell::from(s.name.clone()),
                            Cell::from(s.artist.clone()),
                            Cell::from(format!("{} {}", fmt_ms(s.duration_ms), s.quality_badge())),
                        ]),
                        SearchItem::Album(a) => Row::new(vec![
                            Cell::from("◉").cyan(),
                            Cell::from(a.name.clone()),
                            Cell::from(a.artist.clone()),
                            Cell::from(format!("album · {}", year(&a.release_date))),
                        ]),
                        SearchItem::Artist(a) => Row::new(vec![
                            Cell::from("☺").yellow(),
                            Cell::from(a.name.clone()),
                            Cell::from(""),
                            Cell::from("artist"),
                        ]),
                        SearchItem::Playlist(p) => Row::new(vec![
                            Cell::from("≡").green(),
                            Cell::from(p.name.clone()),
                            Cell::from(""),
                            Cell::from("playlist"),
                        ]),
                    })
                    .collect(),
                vec![
                    Constraint::Length(2),
                    Constraint::Percentage(45),
                    Constraint::Percentage(30),
                    Constraint::Percentage(25),
                ],
            ),
            Screen::Local(rows) => (
                vec!["Title", "Artist", "Album", "Format"],
                vis.iter()
                    .map(|&i| {
                        let l = &rows[i];
                        let fmt = Cell::from(l.format_label());
                        Row::new(vec![
                            Cell::from(l.title.clone()),
                            Cell::from(l.artist.clone()),
                            Cell::from(l.album.clone()),
                            if l.lossless {
                                fmt.green()
                            } else {
                                fmt.dark_gray()
                            },
                        ])
                    })
                    .collect(),
                vec![
                    Constraint::Percentage(35),
                    Constraint::Percentage(25),
                    Constraint::Percentage(25),
                    Constraint::Length(14),
                ],
            ),
        };

        if rows.is_empty() {
            let msg = match self.screen() {
                Screen::Search { .. } => "Press / and type to search the Apple Music catalog.",
                Screen::Local(_) => "No local files indexed. Run `amusic scan ~/Music` to index your FLAC/ALAC files.",
                Screen::Queue => "Nothing queued.",
                _ if !self.filter.is_empty() => "Nothing matches the filter.",
                _ if !self.signed_in() => "Not signed in. Press o to sign in with your Apple ID in the browser.",
                _ => "Nothing here yet. Press S to sync.",
            };
            f.render_widget(Paragraph::new(msg).dark_gray().block(block), area);
            return;
        }

        let table = Table::new(rows, widths)
            .header(Row::new(header).style(Style::new().dark_gray()))
            .block(block)
            .row_highlight_style(hl)
            .column_spacing(2);
        f.render_stateful_widget(table, area, &mut self.table);
    }

    fn song_row(&self, s: &SongRow, current: Option<&str>) -> Row<'static> {
        let rating = match self.ratings.get(&s.id) {
            Some(1) => "♥",
            Some(-1) => "↓",
            _ => "",
        };
        let local = self
            .matches
            .get(&s.id)
            .or_else(|| s.catalog_id.as_ref().and_then(|c| self.matches.get(c)));
        let quality = match local {
            Some(l) if l.lossless => Cell::from(l.format_label()).green(),
            _ => Cell::from(s.quality_badge()).dark_gray(),
        };
        let playing = current == Some(s.id.as_str());
        let row = Row::new(vec![
            Cell::from(if playing { "▶" } else { rating }).fg(ACCENT),
            Cell::from(s.name.clone()),
            Cell::from(s.artist.clone()),
            Cell::from(s.album.clone()).dark_gray(),
            Cell::from(fmt_ms(s.duration_ms)).dark_gray(),
            quality,
        ]);
        if playing {
            row.style(Style::new().fg(ACCENT))
        } else {
            row
        }
    }

    fn draw_now_playing(&self, f: &mut Frame, area: Rect) {
        let st = &self.player_status;
        let block = Block::new()
            .borders(Borders::TOP)
            .border_style(Style::new().dark_gray());
        let inner = block.inner(area);
        f.render_widget(block, area);
        let [l1, l2, l3] = Layout::vertical([Constraint::Length(1); 3]).areas(inner);

        let Some(item) = &st.current else {
            f.render_widget(Line::from(" Nothing playing").dark_gray(), l1);
            return;
        };
        let icon = match st.state {
            PlayState::Playing => "▶",
            PlayState::Paused => "⏸",
            PlayState::Loading => "…",
            PlayState::Stopped => "■",
        };
        let mut flags = Vec::new();
        if st.shuffle {
            flags.push("shuffle");
        }
        if !st.repeat.label().is_empty() {
            flags.push(st.repeat.label());
        }
        let rating = match self.ratings.get(&item.song.id) {
            Some(1) => " ♥",
            Some(-1) => " ↓",
            _ => "",
        };
        f.render_widget(
            Line::from(vec![
                Span::styled(format!(" {icon} "), Style::new().fg(ACCENT).bold()),
                Span::raw(item.song.name.clone()).bold(),
                Span::raw(rating).fg(ACCENT),
                Span::raw(format!("  {} · {}", item.song.artist, item.song.album)).dark_gray(),
            ]),
            l1,
        );
        let quality = st.quality_label();
        let quality_style = if st.backend == Some(Backend::Local) && quality.contains("lossless") {
            Style::new().green()
        } else if st.backend == Some(Backend::Preview) {
            Style::new().yellow()
        } else {
            Style::new().cyan()
        };
        f.render_widget(
            Line::from(vec![
                Span::raw("   "),
                Span::styled(quality, quality_style),
                Span::raw(format!(
                    "   vol {:>3}%   {}",
                    (st.volume * 100.0).round(),
                    flags.join(" · ")
                ))
                .dark_gray(),
            ]),
            l2,
        );
        let ratio = if st.duration > 0.0 {
            (st.position / st.duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let label = format!(" {} / {} ", fmt_secs(st.position), fmt_secs(st.duration));
        f.render_widget(
            LineGauge::default()
                .ratio(ratio)
                .label(label)
                .filled_style(Style::new().fg(ACCENT))
                .unfilled_style(Style::new().dark_gray()),
            l3,
        );
    }

    fn draw_footer(&self, f: &mut Frame, area: Rect) {
        let line = match &self.mode {
            Mode::Input(kind) => {
                let prompt = match kind {
                    InputKind::Filter => "filter: ",
                    InputKind::Search => "search Apple Music: ",
                    InputKind::NewPlaylist => "new playlist name: ",
                };
                Line::from(vec![Span::raw(prompt).fg(ACCENT), Span::raw(self.input.clone()), Span::raw("▏").fg(ACCENT)])
            }
            _ => match (&self.status, &self.player_status.message) {
                (Some((m, err, at)), _) if at.elapsed() < Duration::from_secs(8) => {
                    if *err {
                        Line::from(format!(" {m}")).red()
                    } else {
                        Line::from(format!(" {m}"))
                    }
                }
                (_, Some(m)) => Line::from(format!(" {m}")).yellow(),
                _ => Line::from(" enter play · space pause · n/b next/prev · / filter/search · a add · p playlist · l love · S sync · o browser player")
                    .dark_gray(),
            },
        };
        f.render_widget(line, area);
    }
}

/// Points fd 2 at a file until dropped (Unix only; a no-op elsewhere).
struct StderrRedirect {
    #[cfg(unix)]
    saved: Option<i32>,
}

impl StderrRedirect {
    fn to(path: &std::path::Path) -> Self {
        #[cfg(unix)]
        {
            use std::os::fd::IntoRawFd;
            let saved = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()
                .and_then(|f| {
                    let fd = f.into_raw_fd();
                    // SAFETY: plain fd duplication; both fds are valid and owned here.
                    unsafe {
                        let saved = libc::dup(2);
                        let ok = saved >= 0 && libc::dup2(fd, 2) >= 0;
                        libc::close(fd);
                        ok.then_some(saved)
                    }
                });
            Self { saved }
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            Self {}
        }
    }
}

impl Drop for StderrRedirect {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(fd) = self.saved.take() {
            // SAFETY: restores the descriptor saved in `to`.
            unsafe {
                libc::dup2(fd, 2);
                libc::close(fd);
            }
        }
    }
}

const HELP: &str = "\
Navigation
  1-8 / Tab       switch section          j/k ↑/↓      move
  Enter           play / open             Esc          back / clear filter
  /               filter (Search: query the Apple Music catalog)

Playback
  space  play/pause     n  next     b  previous     [ ]  or ← →  seek 10 s
  - =    volume         z  shuffle  r  repeat       x    stop and clear queue
  e      add to Up Next  E  play next

Library (kept in sync with your Apple Music account)
  a      add to library (search results, catalog albums/playlists)
  p      add song to a playlist         N  new playlist (with selected song)
  l      love / unlove                  D  dislike / undo
  S      sync now                       R  reload from local cache

Account
  o      open the browser player: sign in with your Apple ID there; it also
         streams full tracks while it stays open

Quality: green FLAC/ALAC labels mean a matching lossless file of your own will
be played bit-for-bit. Streams from Apple through MusicKit are AAC 256 kbps.

Press any key to close.";

fn song_widths() -> Vec<Constraint> {
    vec![
        Constraint::Length(1),
        Constraint::Percentage(38),
        Constraint::Percentage(24),
        Constraint::Percentage(24),
        Constraint::Length(5),
        Constraint::Length(12),
    ]
}

fn centered(area: Rect, pct_x: u16, pct_y: u16) -> Rect {
    let [_, v, _] = Layout::vertical([
        Constraint::Percentage((100 - pct_y) / 2),
        Constraint::Percentage(pct_y),
        Constraint::Percentage((100 - pct_y) / 2),
    ])
    .areas(area);
    let [_, h, _] = Layout::horizontal([
        Constraint::Percentage((100 - pct_x) / 2),
        Constraint::Percentage(pct_x),
        Constraint::Percentage((100 - pct_x) / 2),
    ])
    .areas(v);
    h
}

fn year(date: &Option<String>) -> String {
    date.as_deref()
        .map(|d| d.chars().take(4).collect())
        .unwrap_or_default()
}

pub fn fmt_ms(ms: Option<u64>) -> String {
    ms.map(|m| fmt_secs(m as f64 / 1000.0)).unwrap_or_default()
}

pub fn fmt_secs(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_times() {
        assert_eq!(fmt_secs(0.0), "0:00");
        assert_eq!(fmt_secs(201.7), "3:21");
        assert_eq!(fmt_secs(3725.0), "1:02:05");
        assert_eq!(fmt_ms(None), "");
    }
}
