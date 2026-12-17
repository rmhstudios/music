//! Native desktop interface (egui/eframe).
//!
//! Layout: a sidebar (search, library sections, playlists, account), a page
//! area with navigation history, an optional Up Next panel on the right, and
//! the playback bar at the bottom.

mod ambient;
mod pages;
pub mod theme;
mod widgets;

use anyhow::{anyhow, Result};
use apple_music_api::{ApiError, AppleMusicClient, SearchType};
use eframe::egui;
use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::bridge::Bridge;
use crate::config::{self, Config, Paths};
use crate::player::{PlayerCmd, PlayerHandle, PlayerStatus, QueueItem};
use crate::store::{AlbumRow, ArtistRow, LocalFile, PlaylistRow, SongRow, Store};
use crate::sync::{self, SyncOptions};

pub struct Ctx {
    pub paths: Paths,
    pub config: Config,
    pub store: Store,
    pub client: AppleMusicClient,
    pub bridge: Option<Bridge>,
    pub player: PlayerHandle,
    pub rt: tokio::runtime::Handle,
}

pub fn run(ctx: Ctx) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("rMhusic")
            .with_app_id("rmhusic")
            .with_inner_size([1240.0, 800.0])
            .with_min_inner_size([860.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "rmhusic",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            theme::install_fonts(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx);
            theme::set_appearance(&cc.egui_ctx, ctx.config.appearance);
            Ok(Box::new(App::new(ctx, cc.egui_ctx.clone())))
        }),
    )
    .map_err(|e| anyhow!("could not open the window: {e}"))
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Page {
    Home,
    Search,
    Recent,
    RecentlyAdded,
    Songs,
    Albums,
    Artists,
    Local,
    Playlist(PlaylistRow),
    Album(AlbumRow),
    Artist(ArtistRow),
    /// Catalog content loaded on demand (search results, artist top songs).
    Catalog(CatalogPage),
}

#[derive(Debug, Clone, PartialEq)]
pub struct CatalogPage {
    pub key: String,
    pub kind: CatalogKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub artwork: Option<String>,
    pub year: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogKind {
    Album,
    Playlist,
    ArtistTop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    AppleMusic,
    Library,
}

#[derive(Default, Clone)]
pub struct SearchResults {
    pub term: String,
    pub songs: Arc<Vec<SongRow>>,
    pub albums: Vec<AlbumRow>,
    pub artists: Vec<ArtistRow>,
    pub playlists: Vec<PlaylistRow>,
}

#[derive(Default, Clone)]
pub struct Library {
    pub songs: Arc<Vec<SongRow>>,
    pub albums: Arc<Vec<AlbumRow>>,
    pub artists: Arc<Vec<ArtistRow>>,
    pub playlists: Arc<Vec<PlaylistRow>>,
    pub local: Arc<Vec<LocalFile>>,
}

pub enum Dialog {
    NewPlaylist { name: String, songs: Vec<SongRow> },
    Settings(SettingsDraft),
    SignOut,
}

#[derive(Clone)]
pub struct SettingsDraft {
    pub config: Config,
    pub new_dir: String,
}

#[derive(Default)]
pub struct SetupForm {
    pub team_id: String,
    pub key_id: String,
    pub key_path: String,
    pub token: String,
    pub use_token: bool,
    pub error: Option<String>,
}

/// Something the user asked for, applied after the frame is drawn.
pub enum Action {
    Navigate(Page),
    Back,
    Play {
        songs: Arc<Vec<SongRow>>,
        order: Vec<usize>,
        start: usize,
        shuffle: bool,
    },
    PlayLocal {
        files: Vec<LocalFile>,
        start: usize,
    },
    PlayNext(SongRow),
    Enqueue(SongRow),
    AddSongToLibrary(SongRow),
    AddAlbumToLibrary(AlbumRow),
    AddPlaylistToLibrary(PlaylistRow),
    AddToPlaylist(PlaylistRow, Vec<SongRow>),
    NewPlaylist(Vec<SongRow>),
    Rate(SongRow, i8),
    Search(String),
    Sync,
    SignIn,
    OpenSettings,
    Player(PlayerCmd),
    PlayCatalog(CatalogPage, bool),
    GoToAlbumOf(SongRow),
    GoToArtist(String),
}

enum AppEvent {
    Toast(String, bool),
    SyncProgress(String),
    SyncDone(Result<String, String>, Vec<String>),
    SearchDone(SearchResults),
    Tracks(String, Vec<SongRow>),
    Recent(Vec<SongRow>),
    SignedIn,
    BridgeReady(Bridge),
    ScanDone(Result<String, String>),
}

#[derive(Clone)]
struct Notifier {
    tx: mpsc::Sender<AppEvent>,
    ctx: egui::Context,
}

impl Notifier {
    fn send(&self, ev: AppEvent) {
        let _ = self.tx.send(ev);
        self.ctx.request_repaint();
    }
}

pub struct App {
    pub(crate) c: Ctx,
    notifier: Notifier,
    rx: mpsc::Receiver<AppEvent>,
    pub(crate) history: Vec<Page>,
    pub(crate) lib: Library,
    pub(crate) page_songs: Arc<Vec<SongRow>>,
    pub(crate) catalog: HashMap<String, Arc<Vec<SongRow>>>,
    pub(crate) recent: Option<Arc<Vec<SongRow>>>,
    pub(crate) matches: HashMap<String, LocalFile>,
    pub(crate) ratings: HashMap<String, i8>,
    pub(crate) in_library: std::collections::HashSet<String>,
    pub(crate) filter: String,
    pub(crate) search_text: String,
    pub(crate) search_scope: SearchScope,
    pub(crate) search: Option<SearchResults>,
    pub(crate) searching: bool,
    pub(crate) selected: Option<String>,
    pub(crate) show_queue: bool,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) setup: SetupForm,
    pub(crate) status: PlayerStatus,
    pub(crate) syncing: Option<String>,
    pub(crate) scanning: bool,
    pub(crate) pending_changes: usize,
    pub(crate) toasts: Vec<(String, bool, Instant)>,
    pub(crate) actions: Vec<Action>,
    pub(crate) focus_search: bool,
    pub(crate) dialog_next: bool,
    last_sync: Option<Instant>,
    last_title: String,
    last_player_message: Option<String>,
    pub(crate) ambient: ambient::Ambient,
    pub(crate) shown_page: Option<Page>,
    pub(crate) page_changed_at: Instant,
    pub(crate) content_rect: egui::Rect,
    /// rMhusic's own player window (macOS and Windows), when open.
    player_window: Option<crate::webplayer::PlayerWindow>,
}

impl App {
    fn new(c: Ctx, egui_ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            c,
            notifier: Notifier { tx, ctx: egui_ctx },
            rx,
            history: vec![Page::Home],
            lib: Library::default(),
            page_songs: Arc::default(),
            catalog: HashMap::new(),
            recent: None,
            matches: HashMap::new(),
            ratings: HashMap::new(),
            in_library: Default::default(),
            filter: String::new(),
            search_text: String::new(),
            search_scope: SearchScope::AppleMusic,
            search: None,
            searching: false,
            selected: None,
            show_queue: false,
            dialog: None,
            setup: SetupForm::default(),
            status: PlayerStatus::default(),
            syncing: None,
            scanning: false,
            pending_changes: 0,
            toasts: Vec::new(),
            actions: Vec::new(),
            focus_search: false,
            dialog_next: false,
            last_sync: None,
            last_title: String::new(),
            last_player_message: None,
            ambient: ambient::Ambient::default(),
            shown_page: None,
            page_changed_at: Instant::now(),
            content_rect: egui::Rect::NOTHING,
            player_window: None,
        };
        app.reload_library();
        if let Some(b) = app.c.bridge.clone() {
            app.watch_sign_in(b);
        }
        if app.signed_in() {
            let stale = app
                .c
                .store
                .meta("last_sync")
                .ok()
                .flatten()
                .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
                .map(|t| {
                    (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_minutes()
                        >= app.c.config.auto_sync_minutes.max(1) as i64
                })
                .unwrap_or(true);
            if stale {
                app.start_sync();
            } else {
                app.last_sync = Some(Instant::now());
            }
            app.fetch_recent();
        }
        app
    }

    pub(crate) fn signed_in(&self) -> bool {
        self.c.client.is_signed_in()
    }

    pub(crate) fn has_credentials(&self) -> bool {
        self.c.config.has_developer_credentials()
    }

    pub(crate) fn page(&self) -> &Page {
        self.history.last().unwrap_or(&Page::Home)
    }

    pub(crate) fn toast(&mut self, msg: impl Into<String>, error: bool) {
        self.toasts.push((msg.into(), error, Instant::now()));
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub(crate) fn reload_library(&mut self) {
        let s = &self.c.store;
        self.lib = Library {
            songs: Arc::new(s.songs().unwrap_or_default()),
            albums: Arc::new(s.albums().unwrap_or_default()),
            artists: Arc::new(s.artists().unwrap_or_default()),
            playlists: Arc::new(s.playlists().unwrap_or_default()),
            local: Arc::new(s.local_files().unwrap_or_default()),
        };
        self.in_library = self
            .lib
            .songs
            .iter()
            .flat_map(|s| [Some(s.id.clone()), s.catalog_id.clone()])
            .flatten()
            .collect();
        self.matches = s.local_matches().unwrap_or_default();
        self.ratings = s.ratings().unwrap_or_default();
        self.pending_changes = s.outbox(false).map(|o| o.len()).unwrap_or(0);
        // Re-load the songs of the page being shown.
        if let Some(p) = self.history.last().cloned() {
            self.load_page_songs(&p);
        }
    }

    fn load_page_songs(&mut self, page: &Page) {
        let s = &self.c.store;
        self.page_songs = Arc::new(match page {
            Page::Playlist(p) => s.playlist_tracks(&p.id).unwrap_or_default(),
            Page::Album(a) => s.album_songs(a).unwrap_or_default(),
            Page::Artist(a) => s.artist_songs(&a.name).unwrap_or_default(),
            _ => Vec::new(),
        });
    }

    pub(crate) fn queue_item(&self, song: &SongRow) -> QueueItem {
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

    pub(crate) fn local_for(&self, song: &SongRow) -> Option<&LocalFile> {
        self.matches
            .get(&song.id)
            .or_else(|| song.catalog_id.as_ref().and_then(|c| self.matches.get(c)))
    }

    pub(crate) fn editable_playlists(&self) -> Vec<PlaylistRow> {
        self.lib
            .playlists
            .iter()
            .filter(|p| p.can_edit && !p.id.starts_with("failed:"))
            .cloned()
            .collect()
    }

    // ------------------------------------------------------------------
    // Background work
    // ------------------------------------------------------------------

    fn spawn<F>(&self, fut: F)
    where
        F: std::future::Future<Output = Option<AppEvent>> + Send + 'static,
    {
        let n = self.notifier.clone();
        self.c.rt.spawn(async move {
            if let Some(ev) = fut.await {
                n.send(ev);
            }
        });
    }

    fn api_message(e: &ApiError) -> String {
        match e {
            ApiError::Unauthorized { .. } => {
                "Apple Music didn't accept the sign-in. Sign in again from the sidebar.".into()
            }
            ApiError::NotSignedIn => "Sign in to Apple Music first.".into(),
            e => e.to_string(),
        }
    }

    pub(crate) fn start_sync(&mut self) {
        if self.syncing.is_some() || !self.signed_in() {
            return;
        }
        self.syncing = Some("Starting…".into());
        self.last_sync = Some(Instant::now());
        let (client, store, n) = (
            self.c.client.clone(),
            self.c.store.clone(),
            self.notifier.clone(),
        );
        let opts = SyncOptions {
            ratings: self.c.config.sync_ratings,
        };
        self.spawn(async move {
            let pn = n.clone();
            let progress = move |m: &str| pn.send(AppEvent::SyncProgress(m.to_string()));
            let res = sync::sync(&client, &store, &opts, &progress).await;
            if res.is_ok() {
                let _ = crate::local::rematch(&store);
            }
            Some(match res {
                Ok(r) => AppEvent::SyncDone(Ok(r.to_string()), r.push_failures.clone()),
                Err(e) => AppEvent::SyncDone(
                    Err(match e.downcast_ref::<ApiError>() {
                        Some(api) => Self::api_message(api),
                        None => e.to_string(),
                    }),
                    vec![],
                ),
            })
        });
    }

    fn watch_sign_in(&self, bridge: Bridge) {
        let (client, paths, n) = (
            self.c.client.clone(),
            self.c.paths.clone(),
            self.notifier.clone(),
        );
        let mut status = bridge.subscribe_status();
        self.c.rt.spawn(async move {
            let mut rx = bridge.subscribe_token();
            loop {
                let token = rx.borrow_and_update().clone();
                if let Some((token, _)) = token {
                    let known = config::load_user_token(&paths).as_deref() == Some(token.as_str())
                        && client.is_signed_in();
                    if !known {
                        if let Err(e) = config::save_user_token(&paths, &token) {
                            n.send(AppEvent::Toast(
                                format!("Couldn't save the sign-in: {e}"),
                                true,
                            ));
                        }
                        client.set_music_user_token(Some(token));
                        n.send(AppEvent::SignedIn);
                    }
                }
                if rx.changed().await.is_err() {
                    break;
                }
            }
        });
        // Repaint when the browser player's state changes.
        let ctx = self.notifier.ctx.clone();
        self.c.rt.spawn(async move {
            while status.changed().await.is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn fetch_recent(&self) {
        if !self.signed_in() {
            return;
        }
        let client = self.c.client.clone();
        self.spawn(async move {
            Some(match client.recently_played_tracks(30).await {
                Ok(songs) => AppEvent::Recent(songs.iter().map(SongRow::from_resource).collect()),
                Err(e) => AppEvent::Toast(Self::api_message(&e), true),
            })
        });
    }

    fn run_search(&mut self, term: String) {
        self.search_text = term.clone();
        if self.page() != &Page::Search {
            self.navigate(Page::Search);
        }
        if term.trim().is_empty() {
            self.search = None;
            return;
        }
        if self.search_scope == SearchScope::Library {
            self.search = Some(self.library_search(&term));
            return;
        }
        if !self.has_credentials() {
            self.toast("Set up Apple Music access to search the catalog.", true);
            return;
        }
        self.searching = true;
        let client = self.c.client.clone();
        self.spawn(async move {
            let types = [
                SearchType::Songs,
                SearchType::Albums,
                SearchType::Artists,
                SearchType::Playlists,
            ];
            Some(match client.search(&term, &types, 25).await {
                Ok(r) => AppEvent::SearchDone(SearchResults {
                    term,
                    songs: Arc::new(
                        r.songs
                            .map(|p| p.data.iter().map(SongRow::from_resource).collect())
                            .unwrap_or_default(),
                    ),
                    albums: r
                        .albums
                        .map(|p| p.data.iter().map(AlbumRow::from_resource).collect())
                        .unwrap_or_default(),
                    artists: r
                        .artists
                        .map(|p| p.data.iter().map(ArtistRow::from_resource).collect())
                        .unwrap_or_default(),
                    playlists: r
                        .playlists
                        .map(|p| p.data.iter().map(PlaylistRow::from_resource).collect())
                        .unwrap_or_default(),
                }),
                Err(e) => AppEvent::Toast(Self::api_message(&e), true),
            })
        });
    }

    fn library_search(&self, term: &str) -> SearchResults {
        let t = term.to_lowercase();
        let hit = |s: &str| s.to_lowercase().contains(&t);
        SearchResults {
            term: term.to_string(),
            songs: Arc::new(
                self.lib
                    .songs
                    .iter()
                    .filter(|s| hit(&s.name) || hit(&s.artist) || hit(&s.album))
                    .take(200)
                    .cloned()
                    .collect(),
            ),
            albums: self
                .lib
                .albums
                .iter()
                .filter(|a| hit(&a.name) || hit(&a.artist))
                .take(50)
                .cloned()
                .collect(),
            artists: self
                .lib
                .artists
                .iter()
                .filter(|a| hit(&a.name))
                .take(50)
                .cloned()
                .collect(),
            playlists: self
                .lib
                .playlists
                .iter()
                .filter(|p| hit(&p.name))
                .take(50)
                .cloned()
                .collect(),
        }
    }

    fn load_catalog(&mut self, page: &CatalogPage) {
        if self.catalog.contains_key(&page.key) {
            return;
        }
        let (client, p) = (self.c.client.clone(), page.clone());
        self.spawn(async move {
            let res = match p.kind {
                CatalogKind::Album => client.catalog_album_tracks(&p.id).await,
                CatalogKind::Playlist => client.catalog_playlist_tracks(&p.id).await,
                CatalogKind::ArtistTop => client.catalog_artist_top_songs(&p.id).await,
            };
            Some(match res {
                Ok(songs) => {
                    AppEvent::Tracks(p.key, songs.iter().map(SongRow::from_resource).collect())
                }
                Err(e) => AppEvent::Toast(Self::api_message(&e), true),
            })
        });
    }

    fn ensure_bridge(&mut self) {
        if self.c.bridge.is_some() {
            return;
        }
        let Ok(token) = self.c.config.developer_token() else {
            return;
        };
        let port = self.c.config.bridge_port;
        self.spawn(async move {
            Some(match Bridge::start(port, token).await {
                Ok(b) => AppEvent::BridgeReady(b),
                Err(e) => AppEvent::Toast(format!("Couldn't start the player: {e}"), true),
            })
        });
    }

    /// Does this platform and configuration use the built-in player window?
    pub(crate) fn uses_player_window(&self) -> bool {
        crate::webplayer::supported() && self.c.config.builtin_player
    }

    /// Open the player: rMhusic's own window where available, else a browser tab.
    fn sign_in(&mut self) {
        let Some(b) = self.c.bridge.clone() else {
            self.ensure_bridge();
            self.toast("Starting the player…", false);
            return;
        };
        if self.uses_player_window() {
            if self.player_window.as_mut().is_some_and(|w| w.is_running()) {
                self.toast("The player window is already open.", false);
                return;
            }
            let minimized = self.signed_in();
            match crate::webplayer::PlayerWindow::spawn(&b.url(), minimized) {
                Ok(w) => {
                    self.player_window = Some(w);
                    if !minimized {
                        self.toast(
                            "Sign in with your Apple ID in the player window. Keep it open (minimized is fine) for full tracks.",
                            false,
                        );
                    }
                    return;
                }
                Err(e) => self.toast(
                    format!("Couldn't open the player window ({e}). Using your browser instead."),
                    true,
                ),
            }
        }
        if b.open_in_browser().is_err() {
            self.toast(
                format!("Open this link in your browser: {}", b.url()),
                false,
            );
        } else {
            self.toast(
                "Finish signing in in your browser, and keep that tab open for playback.",
                false,
            );
        }
    }

    pub(crate) fn save_setup(&mut self) {
        let f = &self.setup;
        let mut cfg = self.c.config.clone();
        if f.use_token {
            cfg.developer_token = Some(f.token.trim().to_string());
            cfg.team_id = None;
            cfg.key_id = None;
            cfg.key_path = None;
        } else {
            cfg.team_id = Some(f.team_id.trim().to_string());
            cfg.key_id = Some(f.key_id.trim().to_string());
            cfg.key_path = Some(f.key_path.trim().into());
            cfg.developer_token = None;
        }
        match cfg.developer_token() {
            Ok(token) => {
                if let Err(e) = cfg.save(&self.c.paths) {
                    self.setup.error = Some(e.to_string());
                    return;
                }
                self.c.client.set_developer_token(token);
                self.c.config = cfg;
                self.setup.error = None;
                self.ensure_bridge();
                self.toast(
                    "Apple Music access is set up. Now sign in with your Apple ID.",
                    false,
                );
            }
            Err(e) => self.setup.error = Some(format!("{e:#}")),
        }
    }

    pub(crate) fn sign_out(&mut self) {
        let _ = config::clear_user_token(&self.c.paths);
        let _ = self.c.store.wipe_library();
        self.c.client.set_music_user_token(None);
        self.recent = None;
        self.catalog.clear();
        self.reload_library();
        self.history = vec![Page::Home];
        self.toast("Signed out. Your local file index was kept.", false);
    }

    pub(crate) fn save_settings(&mut self, draft: SettingsDraft) {
        let rescan = draft.config.music_dirs != self.c.config.music_dirs;
        self.c.config = draft.config;
        match self.c.config.save(&self.c.paths) {
            Ok(()) => self.toast("Settings saved.", false),
            Err(e) => self.toast(format!("Couldn't save settings: {e}"), true),
        }
        self.c.player.send(PlayerCmd::SetPreferLocal(
            self.c.config.prefer_local_lossless,
        ));
        if rescan {
            self.scan();
        }
    }

    pub(crate) fn scan(&mut self) {
        if self.scanning {
            return;
        }
        if self.c.config.music_dirs.is_empty() {
            self.toast("Add a music folder in Settings first.", true);
            return;
        }
        self.scanning = true;
        let (store, dirs, n) = (
            self.c.store.clone(),
            self.c.config.music_dirs.clone(),
            self.notifier.clone(),
        );
        self.c.rt.spawn_blocking(move || {
            let res = crate::local::scan(&store, &dirs, &|_, _| {})
                .map(|r| r.to_string())
                .map_err(|e| e.to_string());
            n.send(AppEvent::ScanDone(res));
        });
    }

    // ------------------------------------------------------------------
    // Navigation & actions
    // ------------------------------------------------------------------

    pub(crate) fn navigate(&mut self, page: Page) {
        if self.page() == &page {
            return;
        }
        self.filter.clear();
        self.selected = None;
        self.load_page_songs(&page);
        match &page {
            Page::Catalog(c) => self.load_catalog(c),
            Page::Recent | Page::Home => self.fetch_recent(),
            _ => {}
        }
        self.history.push(page);
        if self.history.len() > 50 {
            self.history.remove(0);
        }
    }

    fn apply(&mut self, action: Action) {
        let player = self.c.player.clone();
        match action {
            Action::Navigate(p) => self.navigate(p),
            Action::Back => {
                if self.history.len() > 1 {
                    self.history.pop();
                    self.filter.clear();
                    if let Some(p) = self.history.last().cloned() {
                        self.load_page_songs(&p);
                    }
                }
            }
            Action::Play {
                songs,
                order,
                start,
                shuffle,
            } => {
                if order.is_empty() {
                    return;
                }
                let items: Vec<QueueItem> =
                    order.iter().map(|&i| self.queue_item(&songs[i])).collect();
                if shuffle != self.status.shuffle {
                    player.send(PlayerCmd::ToggleShuffle);
                }
                let start = if shuffle {
                    rand::random::<usize>() % items.len()
                } else {
                    start
                };
                player.send(PlayerCmd::PlayQueue { items, start });
            }
            Action::PlayLocal { files, start } => {
                let items = files
                    .into_iter()
                    .map(|f| QueueItem {
                        song: SongRow {
                            id: format!("file:{}", f.path.display()),
                            name: f.title.clone(),
                            artist: f.artist.clone(),
                            album: f.album.clone(),
                            duration_ms: f.duration_ms,
                            track_number: f.track_number,
                            ..Default::default()
                        },
                        local: Some(f),
                    })
                    .collect();
                player.send(PlayerCmd::PlayQueue { items, start });
            }
            Action::PlayNext(s) => {
                self.toast(format!("“{}” will play next", s.name), false);
                player.send(PlayerCmd::PlayNext(vec![self.queue_item(&s)]));
            }
            Action::Enqueue(s) => {
                self.toast(format!("Added “{}” to Up Next", s.name), false);
                player.send(PlayerCmd::Append(vec![self.queue_item(&s)]));
            }
            Action::AddSongToLibrary(s) => self.edit(
                sync::edit::add_to_library(&self.c.store, std::slice::from_ref(&s), &[], &[]),
                format!("Added “{}” to your library", s.name),
            ),
            Action::AddAlbumToLibrary(a) => self.edit(
                sync::edit::add_to_library(&self.c.store, &[], std::slice::from_ref(&a.id), &[]),
                format!("Added “{}” to your library", a.name),
            ),
            Action::AddPlaylistToLibrary(p) => self.edit(
                sync::edit::add_to_library(&self.c.store, &[], &[], std::slice::from_ref(&p.id)),
                format!("Added “{}” to your library", p.name),
            ),
            Action::AddToPlaylist(p, songs) => {
                let msg = format!(
                    "Added {} to “{}”",
                    if songs.len() == 1 {
                        format!("“{}”", songs[0].name)
                    } else {
                        format!("{} songs", songs.len())
                    },
                    p.name
                );
                self.edit(
                    sync::edit::add_to_playlist(&self.c.store, &p.id, &songs),
                    msg,
                );
            }
            Action::NewPlaylist(songs) => {
                self.dialog = Some(Dialog::NewPlaylist {
                    name: String::new(),
                    songs,
                })
            }
            Action::Rate(s, v) => {
                let current = self.ratings.get(&s.id).copied().unwrap_or(0);
                let new = if current == v { 0 } else { v };
                let msg = match new {
                    1 => format!("Loved “{}”", s.name),
                    -1 => format!("You'll hear less like “{}”", s.name),
                    _ => format!("Removed rating from “{}”", s.name),
                };
                self.edit(sync::edit::rate(&self.c.store, &s.id, new), msg);
            }
            Action::Search(t) => self.run_search(t),
            Action::Sync => self.start_sync(),
            Action::SignIn => self.sign_in(),
            Action::OpenSettings => {
                self.dialog = Some(Dialog::Settings(SettingsDraft {
                    config: self.c.config.clone(),
                    new_dir: String::new(),
                }))
            }
            Action::Player(cmd) => player.send(cmd),
            Action::PlayCatalog(page, shuffle) => {
                if let Some(songs) = self.catalog.get(&page.key).cloned() {
                    let order = (0..songs.len()).collect();
                    self.apply(Action::Play {
                        songs,
                        order,
                        start: 0,
                        shuffle,
                    });
                } else {
                    self.navigate(Page::Catalog(page));
                }
            }
            Action::GoToAlbumOf(s) => {
                let album = self
                    .lib
                    .albums
                    .iter()
                    .find(|a| {
                        a.name == s.album && (a.artist == s.artist || s.artist.contains(&a.artist))
                    })
                    .cloned();
                match album {
                    Some(a) => self.navigate(Page::Album(a)),
                    None => self.toast("That album isn't in your library.", false),
                }
            }
            Action::GoToArtist(name) => {
                let artist = self
                    .lib
                    .artists
                    .iter()
                    .find(|a| a.name == name)
                    .cloned()
                    .unwrap_or(ArtistRow {
                        id: String::new(),
                        name,
                    });
                self.navigate(Page::Artist(artist));
            }
        }
    }

    /// Apply a local library edit, then send it to Apple Music.
    fn edit(&mut self, res: Result<()>, ok: String) {
        match res {
            Ok(()) => {
                self.toast(ok, false);
                self.reload_library();
                self.start_sync();
            }
            Err(e) => self.toast(e.to_string(), true),
        }
    }

    fn on_event(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::Toast(m, err) => {
                self.searching = false;
                self.toast(m, err)
            }
            AppEvent::SyncProgress(m) => self.syncing = Some(m),
            AppEvent::SyncDone(res, failures) => {
                self.syncing = None;
                self.reload_library();
                match res {
                    Ok(summary) => {
                        tracing::info!("sync: {summary}");
                        if !failures.is_empty() {
                            self.toast(
                                format!("Apple Music rejected: {}", failures.join("; ")),
                                true,
                            );
                        }
                    }
                    Err(e) => self.toast(format!("Sync failed: {e}"), true),
                }
            }
            AppEvent::SearchDone(r) => {
                self.searching = false;
                if r.term == self.search_text {
                    self.search = Some(r);
                }
            }
            AppEvent::Tracks(key, rows) => {
                self.catalog.insert(key, Arc::new(rows));
            }
            AppEvent::Recent(rows) => self.recent = Some(Arc::new(rows)),
            AppEvent::SignedIn => {
                self.toast("Signed in to Apple Music. Syncing your library…", false);
                self.start_sync();
                self.fetch_recent();
            }
            AppEvent::BridgeReady(b) => {
                self.c.player.send(PlayerCmd::SetBridge(b.clone()));
                self.watch_sign_in(b.clone());
                self.c.bridge = Some(b);
                // The player window opens by itself (minimized once signed in);
                // a browser tab only opens on its own for sign-in.
                if !self.signed_in() || self.uses_player_window() {
                    self.sign_in();
                }
            }
            AppEvent::ScanDone(res) => {
                self.scanning = false;
                self.reload_library();
                match res {
                    Ok(m) => self.toast(format!("Scan complete: {m}"), false),
                    Err(e) => self.toast(format!("Scan failed: {e}"), true),
                }
            }
        }
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let player = self.c.player.clone();
        ctx.input_mut(|i| {
            use egui::{Key, Modifiers};
            if i.consume_key(Modifiers::NONE, Key::Space) {
                player.send(PlayerCmd::Toggle);
            }
            if i.consume_key(Modifiers::COMMAND, Key::ArrowRight) {
                player.send(PlayerCmd::Next);
            }
            if i.consume_key(Modifiers::COMMAND, Key::ArrowLeft) {
                player.send(PlayerCmd::Prev);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowRight) {
                player.send(PlayerCmd::SeekBy(10.0));
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                player.send(PlayerCmd::SeekBy(-10.0));
            }
            if i.consume_key(Modifiers::COMMAND, Key::ArrowUp) {
                player.send(PlayerCmd::VolumeBy(0.05));
            }
            if i.consume_key(Modifiers::COMMAND, Key::ArrowDown) {
                player.send(PlayerCmd::VolumeBy(-0.05));
            }
            if i.consume_key(Modifiers::COMMAND, Key::F) {
                self.focus_search = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::OpenBracket)
                || i.consume_key(Modifiers::NONE, Key::Escape)
            {
                self.actions.push(Action::Back);
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        while let Ok(ev) = self.rx.try_recv() {
            self.on_event(ev);
        }
        self.status = self.c.player.status();
        if self.status.message != self.last_player_message {
            self.last_player_message = self.status.message.clone();
            if let Some(m) = self.last_player_message.clone() {
                self.toast(m, false);
            }
        }
        self.keyboard(&ctx);

        // Window title follows the song.
        let title = match &self.status.current {
            Some(item) => format!("{} — {} · rMhusic", item.song.name, item.song.artist),
            None => "rMhusic".to_string(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }

        // Background sync.
        let every = self.c.config.auto_sync_minutes;
        if every > 0
            && self.signed_in()
            && self
                .last_sync
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(every * 60))
        {
            self.start_sync();
        }

        // The backdrop follows what's playing, else what's on screen.
        let art = self
            .status
            .current
            .as_ref()
            .and_then(|i| i.song.artwork_url.clone())
            .or_else(|| match self.history.last() {
                Some(Page::Album(a)) => a.artwork_url.clone(),
                Some(Page::Playlist(p)) => p.artwork_url.clone(),
                Some(Page::Catalog(c)) => c.artwork.clone(),
                _ => None,
            });
        let rt = self.c.rt.clone();
        self.ambient
            .set_source(&ctx, art.as_deref(), &rt, self.c.client.http());

        self.draw(ui);

        for a in std::mem::take(&mut self.actions) {
            self.apply(a);
        }
        self.toasts
            .retain(|t| t.2.elapsed() < Duration::from_secs_f32(pages::TOAST_SECS));
        let busy = self.status.state == crate::player::PlayState::Playing
            || self.syncing.is_some()
            || !self.toasts.is_empty()
            || self.searching;
        ctx.request_repaint_after(if busy {
            Duration::from_millis(250)
        } else {
            Duration::from_secs(1)
        });
    }
}
