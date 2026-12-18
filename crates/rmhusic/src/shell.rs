//! rMhusic's windows and everything around them.
//!
//! The main window shows Apple Music's own web app (music.apple.com) in the
//! operating system's web view. No developer token is involved: you sign in
//! with your Apple ID as in a browser, and playback uses the DRM that ships
//! with the OS web view (FairPlay in WKWebView on macOS, the Edge engine's
//! DRM in WebView2 on Windows; Linux's WebKitGTK has none).
//!
//! On top of the page rMhusic draws its own interface (`overlay.js`) and
//! reads what's playing through a small bridge (`bridge.js`). That state
//! feeds the optional extras: the mini player, media keys, Discord, Last.fm,
//! ListenBrainz and the tray. Each is off until turned on in Settings.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Window, WindowBuilder, WindowId};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

use crate::actions::Action;
use crate::instance;
use crate::player::{Command, NowPlaying, OpenWhat, PageMsg, ZoomDir};
use crate::scrobble::{self, Scrobbler, Targets, Tracker};
use crate::settings::{HotkeyAction, Settings, ZOOM_MAX, ZOOM_MIN};
use crate::update::{self, Release, Status};
use crate::util::{is_apple_url, is_music_page};
use crate::{discord, media, tray, Paths};

/// Where the shell starts.
pub const HOME: &str = "https://music.apple.com/";

/// Safari's user agent. WKWebView's default omits the `Version/… Safari/…`
/// part, and some sites treat that as an unsupported browser.
#[cfg(target_os = "macos")]
const SAFARI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
    AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15";

const SETTINGS_HTML: &str = include_str!("ui/settings.html");
const MINI_HTML: &str = include_str!("ui/mini.html");

/// How often to look for updates while open.
const UPDATE_EVERY: Duration = Duration::from_secs(6 * 3600);

/// Window size and position, kept between launches (logical pixels).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct WindowState {
    width: f64,
    height: f64,
    x: Option<f64>,
    y: Option<f64>,
    maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1240.0,
            height: 820.0,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

impl WindowState {
    fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .filter(|s| s.width >= 400.0 && s.height >= 300.0)
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    fn track(&mut self, window: &Window) {
        let scale = window.scale_factor();
        self.maximized = window.is_maximized();
        if !self.maximized {
            let size = window.inner_size().to_logical::<f64>(scale);
            self.width = size.width;
            self.height = size.height;
            if let Ok(pos) = window.outer_position() {
                let pos = pos.to_logical::<f64>(scale);
                self.x = Some(pos.x);
                self.y = Some(pos.y);
            }
        }
    }
}

/// What the shell does with a navigation inside its window.
#[derive(Debug, PartialEq, Eq)]
enum Route {
    /// Show it in the window: Apple's sites, including sign-in.
    Stay,
    /// Hand it to the default browser or app (other sites, `mailto:`, `music:`…).
    External,
    /// Internal page states such as `about:blank`.
    Ignore,
}

fn route(url: &str) -> Route {
    if is_apple_url(url) {
        Route::Stay
    } else if url.starts_with("about:") || url.starts_with("blob:") || url.starts_with("data:") {
        Route::Ignore
    } else {
        Route::External
    }
}

/// The first page. Debug builds can override it with `RMHUSIC_START_URL`
/// (handy for testing the shell without network access).
fn start_url(open: Option<String>) -> String {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("RMHUSIC_START_URL") {
        return u;
    }
    open.unwrap_or_else(|| HOME.to_string())
}

fn web_data_dir(paths: &Paths) -> PathBuf {
    paths.data_dir.join("web")
}

fn open_external(u: &str) {
    if let Err(e) = open::that_detached(u) {
        tracing::warn!("couldn't open {u}: {e}");
    }
}

/// rMhusic's own small windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pane {
    Mini,
    Settings,
}

/// Everything the event loop hears about.
#[derive(Debug)]
enum UserEvent {
    /// From the bridge in Apple's page.
    Page(PageMsg),
    /// From the mini player or Settings window (raw JSON).
    Pane(Pane, String),
    Media(media::Request),
    Menu(tray_icon::menu::MenuId),
    TrayClick,
    HotKey(u32),
    Instance(instance::Request),
    Update(Status, Option<Release>),
    Lastfm(Result<(String, String), String>),
}

/// Sends events to the loop from any thread.
#[derive(Clone)]
struct Sender(Arc<Mutex<EventLoopProxy<UserEvent>>>);

impl Sender {
    fn send(&self, e: UserEvent) {
        if let Ok(p) = self.0.lock() {
            let _ = p.send_event(e);
        }
    }
}

/// A window of rMhusic's own, with its web view.
struct PaneWindow {
    window: Window,
    web: WebView,
}

/// Messages from the mini player and Settings windows.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum PaneMsg {
    Ready,
    Cmd { cmd: String },
    Seek { to: f64 },
    Pin { on: bool },
    Drag,
    Close,
    Expand,
    Save { settings: Box<Settings> },
    LastfmConnect,
    LastfmDisconnect,
    UpdateCheck,
    UpdateInstall,
    Restart,
    OpenUrl { url: String },
}

fn command_named(name: &str) -> Option<Command> {
    Some(match name {
        "play" => Command::Play,
        "pause" => Command::Pause,
        "toggle" => Command::Toggle,
        "next" => Command::Next,
        "previous" => Command::Previous,
        _ => return None,
    })
}

struct App {
    paths: Paths,
    send: Sender,
    settings: Settings,
    window_file: PathBuf,
    window_state: WindowState,

    window: Window,
    web: WebView,
    mini: Option<PaneWindow>,
    prefs: Option<PaneWindow>,

    now: NowPlaying,
    media: Option<media::Media>,
    presence: discord::Presence,
    discord_on: bool,
    scrobbler: Scrobbler,
    tracker: Tracker,
    tray: Option<tray::Tray>,
    hotkeys: Option<global_hotkey::GlobalHotKeyManager>,
    hotkey_actions: HashMap<u32, (global_hotkey::hotkey::HotKey, HotkeyAction)>,
    hotkey_errors: HashMap<&'static str, String>,
    window_error: String,
    menu_actions: HashMap<tray_icon::menu::MenuId, Action>,

    sleep_at: Option<Instant>,
    update_status: Status,
    update_release: Option<Release>,
    update_busy: bool,
    next_update_check: Option<Instant>,
    lastfm_pending: bool,
    lastfm_error: String,
    quitting: bool,
}

/// Open the window and run until rMhusic quits.
pub fn run(paths: &Paths, open: Option<String>) -> Result<()> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let send = Sender(Arc::new(Mutex::new(event_loop.create_proxy())));

    // One rMhusic at a time: hand this launch to a running one.
    let request = match &open {
        Some(u) => instance::Request::Open(u.clone()),
        None => instance::Request::Show,
    };
    let restarted = std::env::var_os("RMHUSIC_RESTARTED").is_some();
    let s = send.clone();
    let guard = match instance::acquire(&paths.data_dir, request, restarted, move |r| {
        s.send(UserEvent::Instance(r))
    })? {
        instance::Outcome::First(g) => g,
        instance::Outcome::Handed => return Ok(()),
    };

    let settings = Settings::load(&paths.data_dir.join("settings.json"));

    // Menu, tray and hotkey events arrive on other threads: forward them.
    {
        let s = send.clone();
        tray_icon::menu::MenuEvent::set_event_handler(Some(Arc::new(
            move |e: tray_icon::menu::MenuEvent| s.send(UserEvent::Menu(e.id)),
        )));
        let s = send.clone();
        tray_icon::TrayIconEvent::set_event_handler(Some(move |e: tray_icon::TrayIconEvent| {
            if let tray_icon::TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = e
            {
                s.send(UserEvent::TrayClick)
            }
        }));
        let s = send.clone();
        global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(
            move |e: global_hotkey::GlobalHotKeyEvent| {
                if e.state() == global_hotkey::HotKeyState::Pressed {
                    s.send(UserEvent::HotKey(e.id()))
                }
            },
        ));
    }

    #[allow(unused_mut)]
    let mut menu_actions = HashMap::new();
    #[cfg(target_os = "macos")]
    let _menu = {
        let (menu, actions) = macos::install_menu();
        menu_actions.extend(actions);
        menu
    };

    let window_file = paths.data_dir.join("window.json");
    let window_state = WindowState::load(&window_file);
    let window = main_window(&event_loop, &window_state)?;

    let data_dir = web_data_dir(paths);
    std::fs::create_dir_all(&data_dir).ok();
    let mut context = WebContext::new(Some(data_dir));
    let web = apple_view(
        &window,
        &mut context,
        &settings,
        start_url(open),
        send.clone(),
    )?;
    if (settings.zoom - 1.0).abs() > f64::EPSILON {
        let _ = web.zoom(settings.zoom);
    }

    let mut app = App {
        paths: paths.clone(),
        send,
        settings,
        window_file,
        window_state,
        window,
        web,
        mini: None,
        prefs: None,
        now: NowPlaying::default(),
        media: None,
        presence: discord::Presence::start(),
        discord_on: false,
        scrobbler: Scrobbler::start(),
        tracker: Tracker::default(),
        tray: None,
        hotkeys: None,
        hotkey_actions: HashMap::new(),
        hotkey_errors: HashMap::new(),
        window_error: String::new(),
        menu_actions,
        sleep_at: None,
        update_status: Status::Idle,
        update_release: None,
        update_busy: false,
        next_update_check: None,
        lastfm_pending: false,
        lastfm_error: String::new(),
        quitting: false,
    };
    app.apply(&Settings::default(), true);
    if app.settings.updates.check {
        // A little after launch, so it doesn't compete with the page loading.
        app.next_update_check = Some(Instant::now() + Duration::from_secs(20));
    }

    event_loop.run(move |event, target, control_flow| {
        let _ = &guard;
        let _ = &context;
        #[cfg(target_os = "macos")]
        let _ = &_menu;
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => app.on_timer(),
            Event::UserEvent(e) => app.on_event(e, target),
            Event::WindowEvent {
                window_id, event, ..
            } => app.on_window(window_id, event),
            _ => {}
        }
        *control_flow = if app.quitting {
            ControlFlow::Exit
        } else {
            match [app.sleep_at, app.next_update_check]
                .into_iter()
                .flatten()
                .min()
            {
                Some(t) => ControlFlow::WaitUntil(t),
                None => ControlFlow::Wait,
            }
        };
    })
}

fn main_window(
    event_loop: &tao::event_loop::EventLoop<UserEvent>,
    state: &WindowState,
) -> Result<Window> {
    let mut builder = WindowBuilder::new()
        .with_title("rMhusic")
        .with_inner_size(LogicalSize::new(state.width, state.height))
        .with_min_inner_size(LogicalSize::new(720.0, 480.0))
        .with_maximized(state.maximized);
    // Restore the position only if it is still on a connected screen.
    if let (Some(x), Some(y)) = (state.x, state.y) {
        let on_screen = event_loop.available_monitors().any(|m| {
            let scale = m.scale_factor();
            let pos = m.position().to_logical::<f64>(scale);
            let size = m.size().to_logical::<f64>(scale);
            x >= pos.x
                && y >= pos.y
                && x < pos.x + size.width - 80.0
                && y < pos.y + size.height - 80.0
        });
        if on_screen {
            builder = builder.with_position(LogicalPosition::new(x, y));
        }
    }
    builder
        .build(event_loop)
        .context("couldn't open the window")
}

/// What the page script starts with, and what `configure` sends later.
fn page_config(s: &Settings) -> serde_json::Value {
    serde_json::json!({ "ui": s.ui.enabled, "theme": s.ui.theme })
}

/// Apple's page, with the bridge and rMhusic's interface.
fn apple_view(
    window: &Window,
    context: &mut WebContext,
    settings: &Settings,
    url: String,
    send: Sender,
) -> Result<WebView> {
    #[allow(unused_mut)]
    let mut web = WebViewBuilder::new_with_web_context(context)
        .with_url(url)
        .with_autoplay(true)
        .with_clipboard(true)
        .with_initialization_script(crate::player::page_script(&page_config(settings)))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            // Only Apple Music's own page may talk to rMhusic.
            if !is_music_page(&req.uri().to_string()) || req.body().len() > 64 * 1024 {
                return;
            }
            match serde_json::from_str::<PageMsg>(req.body()) {
                Ok(m) => send.send(UserEvent::Page(m)),
                Err(e) => tracing::debug!("ignored a page message: {e}"),
            }
        })
        .with_navigation_handler(move |u| match route(&u) {
            Route::Stay | Route::Ignore => true,
            Route::External => {
                open_external(&u);
                false
            }
        })
        .with_new_window_req_handler(move |u, _features| match route(&u) {
            // Apple's sign-in opens as a popup linked to the page.
            Route::Stay => NewWindowResponse::Allow,
            Route::Ignore => NewWindowResponse::Deny,
            Route::External => {
                open_external(&u);
                NewWindowResponse::Deny
            }
        });
    #[cfg(target_os = "macos")]
    {
        web = web.with_user_agent(SAFARI_UA);
    }
    attach(web, window).context("couldn't create the web view")
}

/// On Linux the web view goes into tao's GTK container, as wry recommends;
/// elsewhere it attaches to the native window directly.
fn attach(web: WebViewBuilder, window: &Window) -> Result<WebView> {
    #[cfg(target_os = "linux")]
    {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .context("the window has no GTK container")?;
        Ok(web.build_gtk(vbox)?)
    }
    #[cfg(not(target_os = "linux"))]
    Ok(web.build(window)?)
}

fn pane_window(
    target: &EventLoopWindowTarget<UserEvent>,
    pane: Pane,
    send: Sender,
    on_top: bool,
) -> Result<PaneWindow> {
    let (title, size, html, decorated) = match pane {
        Pane::Mini => ("rMhusic mini player", (400.0, 136.0), MINI_HTML, false),
        Pane::Settings => ("rMhusic settings", (900.0, 720.0), SETTINGS_HTML, true),
    };
    let mut builder = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(size.0, size.1))
        .with_decorations(decorated)
        .with_resizable(pane == Pane::Settings)
        .with_always_on_top(on_top);
    if pane == Pane::Settings {
        builder = builder.with_min_inner_size(LogicalSize::new(640.0, 480.0));
    }
    let window = builder.build(target).context("couldn't open the window")?;
    let web = WebViewBuilder::new()
        .with_html(html)
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            if req.body().len() <= 256 * 1024 {
                send.send(UserEvent::Pane(pane, req.body().clone()));
            }
        })
        .with_navigation_handler(|u| {
            // In-page anchors only; web links go to the browser.
            if u.starts_with("http://") || u.starts_with("https://") {
                open_external(&u);
                false
            } else {
                true
            }
        })
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny);
    let web = attach(web, &window)?;
    Ok(PaneWindow { window, web })
}

fn set_launch_at_login(on: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    let launcher = auto_launch::AutoLaunchBuilder::new()
        .set_app_name("rMhusic")
        .set_app_path(&exe.to_string_lossy())
        .build()?;
    let enabled = launcher.is_enabled().unwrap_or(false);
    if on && !enabled {
        launcher.enable()?;
    } else if !on && enabled {
        launcher.disable()?;
    }
    Ok(())
}

impl App {
    // --- Settings ----------------------------------------------------------

    /// Bring everything in line with the settings. `first` applies all of
    /// them, as at launch.
    fn apply(&mut self, old: &Settings, first: bool) {
        let new = self.settings.clone();

        if first || new.media_controls != old.media_controls {
            self.media = None;
            if new.media_controls {
                let s = self.send.clone();
                #[cfg(target_os = "windows")]
                let hwnd = {
                    use tao::platform::windows::WindowExtWindows;
                    Some(self.window.hwnd() as *mut std::ffi::c_void)
                };
                #[cfg(not(target_os = "windows"))]
                let hwnd = None;
                match media::Media::start(hwnd, move |r| s.send(UserEvent::Media(r))) {
                    Ok(mut m) => {
                        m.update(&self.now);
                        self.media = Some(m);
                    }
                    Err(e) => tracing::warn!("media controls: {e}"),
                }
            }
        }

        let discord_on = new.discord.enabled && !new.discord.client_id.is_empty();
        if discord_on {
            if first || new.discord != old.discord || !self.discord_on {
                self.presence.update(&new.discord.client_id, &self.now);
            }
        } else if self.discord_on {
            self.presence.off();
        }
        self.discord_on = discord_on;

        if first || new.tray != old.tray {
            if let Some(t) = self.tray.take() {
                for (id, _) in &t.actions {
                    self.menu_actions.remove(id);
                }
            }
            self.window_error.clear();
            if new.tray {
                // The Linux tray needs libayatana-appindicator; without it
                // the tray crate panics rather than returning an error.
                match std::panic::catch_unwind(tray::Tray::new) {
                    Ok(Ok(t)) => {
                        t.update(&self.now);
                        self.menu_actions.extend(t.actions.iter().cloned());
                        self.tray = Some(t);
                    }
                    Ok(Err(e)) => self.window_error = format!("Couldn't add the tray icon: {e}"),
                    Err(_) => {
                        self.window_error = "Couldn't add the tray icon. On Linux it needs \
                            libayatana-appindicator3."
                            .into()
                    }
                }
            }
        }

        if first || new.hotkeys != old.hotkeys {
            self.register_hotkeys();
        }

        if (first && new.launch_at_login) || (!first && new.launch_at_login != old.launch_at_login)
        {
            if let Err(e) = set_launch_at_login(new.launch_at_login) {
                self.window_error = format!("Couldn't change opening at login: {e:#}");
            }
        }

        if new.mini_on_top != old.mini_on_top || new.ui != old.ui {
            if let Some(m) = &self.mini {
                m.window.set_always_on_top(new.mini_on_top);
            }
            self.push_mini_config();
        }
        if !first && new.ui != old.ui {
            let js = format!(
                "window.__rmhusic && window.__rmhusic.configure({})",
                page_config(&new)
            );
            let _ = self.web.evaluate_script(&js);
        }
        if !first && new.updates.check && !old.updates.check {
            self.next_update_check = Some(Instant::now());
        }
        if !new.updates.check {
            self.next_update_check = None;
        }
        if !first && new.updates.channel != old.updates.channel {
            self.update_release = None;
            self.update_status = Status::Idle;
            if new.updates.check {
                self.next_update_check = Some(Instant::now());
            }
        }
    }

    fn register_hotkeys(&mut self) {
        use global_hotkey::hotkey::HotKey;
        if let Some(m) = &self.hotkeys {
            let keys: Vec<HotKey> = self.hotkey_actions.values().map(|(k, _)| *k).collect();
            let _ = m.unregister_all(&keys);
        }
        self.hotkey_actions.clear();
        self.hotkey_errors.clear();
        let bound = self.settings.hotkeys.bound();
        if bound.is_empty() {
            return;
        }
        if self.hotkeys.is_none() {
            match global_hotkey::GlobalHotKeyManager::new() {
                Ok(m) => self.hotkeys = Some(m),
                Err(e) => {
                    for (name, _, _) in bound {
                        self.hotkey_errors
                            .insert(name, format!("Global shortcuts aren't available here: {e}"));
                    }
                    return;
                }
            }
        }
        let manager = self.hotkeys.as_ref().expect("created above");
        for (name, keys, action) in bound {
            let hotkey: HotKey = match keys.parse() {
                Ok(h) => h,
                Err(_) => {
                    self.hotkey_errors.insert(
                        name,
                        format!("“{keys}” isn't a shortcut rMhusic understands."),
                    );
                    continue;
                }
            };
            if self.hotkey_actions.contains_key(&hotkey.id()) {
                self.hotkey_errors
                    .insert(name, "Already used for another action.".into());
                continue;
            }
            match manager.register(hotkey) {
                Ok(()) => {
                    self.hotkey_actions.insert(hotkey.id(), (hotkey, action));
                }
                Err(e) => {
                    self.hotkey_errors.insert(
                        name,
                        format!("Couldn't use it; another app may have it ({e})."),
                    );
                }
            }
        }
    }

    fn save_settings(&mut self) {
        let file = self.paths.data_dir.join("settings.json");
        if let Err(e) = self.settings.save(&file) {
            tracing::warn!("couldn't save settings: {e}");
        }
    }

    fn change_settings(&mut self, mut new: Settings) {
        // What the window can't set: the Last.fm session and the zoom.
        new.lastfm.session_key = self.settings.lastfm.session_key.clone();
        new.lastfm.username = self.settings.lastfm.username.clone();
        if new.lastfm.api_key.trim() != self.settings.lastfm.api_key {
            new.lastfm.session_key.clear();
            new.lastfm.username.clear();
        }
        new.zoom = self.settings.zoom;
        new.sanitize();
        if new != self.settings {
            let old = std::mem::replace(&mut self.settings, new);
            self.apply(&old, false);
            self.save_settings();
        }
        self.push_settings();
    }

    // --- Pushing state to windows -------------------------------------------

    fn push_settings(&self) {
        let Some(p) = &self.prefs else { return };
        let user = &self.settings.lastfm.username;
        let data = serde_json::json!({
            "settings": self.settings,
            "version": update::version_label(),
            "update": self.update_status,
            "lastfm": {
                "user": (!user.is_empty()).then_some(user),
                "pending": self.lastfm_pending,
                "error": self.lastfm_error,
            },
            "hotkey_errors": self.hotkey_errors,
            "window_error": self.window_error,
        });
        let _ = p
            .web
            .evaluate_script(&format!("window.rmhusic && window.rmhusic.load({data})"));
    }

    fn push_mini(&self) {
        if let Some(m) = &self.mini {
            let js = format!(
                "window.rmhusic && window.rmhusic.update({})",
                serde_json::to_string(&self.now).unwrap_or_else(|_| "null".into())
            );
            let _ = m.web.evaluate_script(&js);
        }
    }

    fn push_mini_config(&self) {
        if let Some(m) = &self.mini {
            let c = serde_json::json!({
                "theme": self.settings.ui.theme,
                "on_top": self.settings.mini_on_top,
            });
            let _ = m
                .web
                .evaluate_script(&format!("window.rmhusic && window.rmhusic.config({c})"));
        }
    }

    // --- Actions ------------------------------------------------------------

    fn player(&self, c: Command) {
        let _ = self.web.evaluate_script(&c.script());
    }

    fn show_main(&self) {
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.window.set_focus();
    }

    fn show_pane(&mut self, pane: Pane, target: &EventLoopWindowTarget<UserEvent>) {
        let on_top = pane == Pane::Mini && self.settings.mini_on_top;
        let slot = match pane {
            Pane::Mini => &mut self.mini,
            Pane::Settings => &mut self.prefs,
        };
        if let Some(p) = slot {
            p.window.set_visible(true);
            p.window.set_minimized(false);
            p.window.set_focus();
            return;
        }
        match pane_window(target, pane, self.send.clone(), on_top) {
            Ok(p) => *slot = Some(p),
            Err(e) => tracing::warn!("couldn't open {pane:?}: {e:#}"),
        }
    }

    fn set_sleep(&mut self, minutes: u32) {
        self.sleep_at =
            (minutes > 0).then(|| Instant::now() + Duration::from_secs(minutes as u64 * 60));
        let until_ms = if minutes > 0 {
            scrobble::unix_now() * 1000 + minutes as u64 * 60_000
        } else {
            0
        };
        let _ = self.web.evaluate_script(&format!(
            "window.__rmhusic && window.__rmhusic.sleep({until_ms})"
        ));
    }

    fn zoom(&mut self, dir: ZoomDir) {
        let z = match dir {
            ZoomDir::In => self.settings.zoom + 0.1,
            ZoomDir::Out => self.settings.zoom - 0.1,
            ZoomDir::Reset => 1.0,
        };
        self.settings.zoom = ((z * 10.0).round() / 10.0).clamp(ZOOM_MIN, ZOOM_MAX);
        let _ = self.web.zoom(self.settings.zoom);
        self.save_settings();
    }

    fn quit(&mut self) {
        self.window_state.track(&self.window);
        self.window_state.save(&self.window_file);
        self.presence.off();
        self.quitting = true;
    }

    fn restart(&mut self) {
        match std::env::current_exe() {
            Ok(exe) => {
                let spawned = std::process::Command::new(exe)
                    .env("RMHUSIC_RESTARTED", "1")
                    .spawn();
                match spawned {
                    Ok(_) => self.quit(),
                    Err(e) => tracing::warn!("couldn't restart: {e}"),
                }
            }
            Err(e) => tracing::warn!("couldn't find rMhusic's binary: {e}"),
        }
    }

    fn act(&mut self, action: Action, target: &EventLoopWindowTarget<UserEvent>) {
        match action {
            Action::Player(c) => self.player(c),
            Action::ShowMain => self.show_main(),
            Action::ShowMini => self.show_pane(Pane::Mini, target),
            Action::ShowSettings => self.show_pane(Pane::Settings, target),
            Action::Sleep(m) => self.set_sleep(m),
            Action::Quit => self.quit(),
            Action::Script(js) => {
                let _ = self.web.evaluate_script(js);
            }
            Action::Zoom(d) => self.zoom(d),
            Action::CheckUpdates => {
                self.show_pane(Pane::Settings, target);
                self.check_updates(true);
            }
        }
    }

    // --- Updates ------------------------------------------------------------

    fn check_updates(&mut self, manual: bool) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.update_status = Status::Checking;
        self.push_settings();
        let channel = self.settings.updates.channel;
        let auto = self.settings.updates.auto_install && !manual;
        let data_dir = self.paths.data_dir.clone();
        let s = self.send.clone();
        std::thread::spawn(move || match update::check(channel) {
            Ok(None) => s.send(UserEvent::Update(Status::UpToDate, None)),
            Ok(Some(rel)) if auto => {
                let version = rel.label.clone();
                s.send(UserEvent::Update(
                    Status::Installing {
                        version: version.clone(),
                    },
                    None,
                ));
                let status = match update::install(&rel, &data_dir) {
                    Ok(()) => Status::Installed { version },
                    Err(e) => Status::Failed {
                        error: format!("{e:#}"),
                    },
                };
                s.send(UserEvent::Update(status, None));
            }
            Ok(Some(rel)) => s.send(UserEvent::Update(
                Status::Available {
                    version: rel.label.clone(),
                },
                Some(rel),
            )),
            Err(status) => s.send(UserEvent::Update(status, None)),
        });
    }

    fn install_update(&mut self) {
        let Some(rel) = self.update_release.clone() else {
            return;
        };
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.update_status = Status::Installing {
            version: rel.label.clone(),
        };
        self.push_settings();
        let data_dir = self.paths.data_dir.clone();
        let s = self.send.clone();
        std::thread::spawn(move || {
            let status = match update::install(&rel, &data_dir) {
                Ok(()) => Status::Installed {
                    version: rel.label.clone(),
                },
                Err(e) => Status::Failed {
                    error: format!("{e:#}"),
                },
            };
            s.send(UserEvent::Update(status, None));
        });
    }

    // --- Events -------------------------------------------------------------

    fn on_timer(&mut self) {
        let now = Instant::now();
        if self.sleep_at.is_some_and(|t| t <= now) {
            self.player(Command::Pause);
            self.set_sleep(0);
        }
        if self.next_update_check.is_some_and(|t| t <= now) {
            self.next_update_check = Some(now + UPDATE_EVERY);
            self.check_updates(false);
        }
    }

    fn on_now_playing(&mut self, state: NowPlaying) {
        self.now = state;
        if let Some(m) = &mut self.media {
            m.update(&self.now);
        }
        if self.discord_on {
            self.presence
                .update(&self.settings.discord.client_id, &self.now);
        }
        let targets = Targets::from_settings(&self.settings);
        if !targets.is_empty() {
            for e in self
                .tracker
                .update(&self.now, Instant::now(), scrobble::unix_now())
            {
                self.scrobbler.send(targets.clone(), e);
            }
        }
        if let Some(t) = &self.tray {
            t.update(&self.now);
        }
        self.push_mini();
    }

    fn on_event(&mut self, e: UserEvent, target: &EventLoopWindowTarget<UserEvent>) {
        match e {
            UserEvent::Page(m) => match m {
                PageMsg::State { track } => {
                    let state = track.map(|t| t.into_state()).unwrap_or_default();
                    self.on_now_playing(state);
                }
                PageMsg::Zoom { dir } => self.zoom(dir),
                PageMsg::Open { what } => match what {
                    OpenWhat::Settings => self.show_pane(Pane::Settings, target),
                    OpenWhat::Mini => self.show_pane(Pane::Mini, target),
                },
                PageMsg::Sleep { minutes } => self.set_sleep(minutes.min(24 * 60)),
            },
            UserEvent::Pane(pane, body) => match serde_json::from_str::<PaneMsg>(&body) {
                Ok(m) => self.on_pane(pane, m),
                Err(e) => tracing::debug!("ignored a {pane:?} message: {e}"),
            },
            UserEvent::Media(r) => match r {
                media::Request::Player(c) => self.player(c),
                media::Request::SeekBy(d) => self.player(Command::Seek(self.now.position + d)),
                media::Request::Raise => self.show_main(),
                media::Request::Quit => self.quit(),
            },
            UserEvent::Menu(id) => {
                if let Some(a) = self.menu_actions.get(&id).copied() {
                    self.act(a, target);
                }
            }
            UserEvent::TrayClick => self.show_main(),
            UserEvent::HotKey(id) => {
                if let Some((_, a)) = self.hotkey_actions.get(&id).copied() {
                    let action = match a {
                        HotkeyAction::PlayPause => Action::Player(Command::Toggle),
                        HotkeyAction::Next => Action::Player(Command::Next),
                        HotkeyAction::Previous => Action::Player(Command::Previous),
                        HotkeyAction::MiniPlayer => Action::ShowMini,
                        HotkeyAction::ShowWindow => Action::ShowMain,
                    };
                    self.act(action, target);
                }
            }
            UserEvent::Instance(r) => {
                if let instance::Request::Open(u) = &r {
                    if let Some(url) = crate::util::music_link(u) {
                        let _ = self.web.load_url(&url);
                    }
                }
                self.show_main();
            }
            UserEvent::Update(status, rel) => {
                if !matches!(status, Status::Checking | Status::Installing { .. }) {
                    self.update_busy = false;
                }
                if rel.is_some() {
                    self.update_release = rel;
                }
                if matches!(status, Status::Installed { .. }) {
                    self.update_release = None;
                    // Nothing more to fetch until the restart.
                    self.next_update_check = None;
                }
                self.update_status = status;
                self.push_settings();
            }
            UserEvent::Lastfm(result) => {
                self.lastfm_pending = false;
                match result {
                    Ok((key, user)) => {
                        self.settings.lastfm.session_key = key;
                        self.settings.lastfm.username = user;
                        self.lastfm_error.clear();
                        self.save_settings();
                    }
                    Err(e) => self.lastfm_error = e,
                }
                self.push_settings();
            }
        }
    }

    fn on_pane(&mut self, pane: Pane, m: PaneMsg) {
        let settings = pane == Pane::Settings;
        match m {
            PaneMsg::Ready => match pane {
                Pane::Mini => {
                    self.push_mini_config();
                    self.push_mini();
                }
                Pane::Settings => self.push_settings(),
            },
            PaneMsg::Cmd { cmd } => {
                if let Some(c) = command_named(&cmd) {
                    self.player(c);
                }
            }
            PaneMsg::Seek { to } => self.player(Command::Seek(to)),
            PaneMsg::Pin { on } => {
                let mut s = self.settings.clone();
                s.mini_on_top = on;
                self.change_settings(s);
            }
            PaneMsg::Drag => {
                if let Some(m) = &self.mini {
                    let _ = m.window.drag_window();
                }
            }
            PaneMsg::Close => match pane {
                Pane::Mini => self.mini = None,
                Pane::Settings => self.prefs = None,
            },
            PaneMsg::Expand => self.show_main(),
            PaneMsg::Save { settings: s } if settings => self.change_settings(*s),
            PaneMsg::LastfmConnect if settings => self.lastfm_connect(),
            PaneMsg::LastfmDisconnect if settings => {
                self.settings.lastfm.session_key.clear();
                self.settings.lastfm.username.clear();
                self.save_settings();
                self.push_settings();
            }
            PaneMsg::UpdateCheck if settings => self.check_updates(true),
            PaneMsg::UpdateInstall if settings => self.install_update(),
            PaneMsg::Restart if settings => self.restart(),
            PaneMsg::OpenUrl { url } if settings => {
                const ALLOWED: [&str; 5] = [
                    "discord.com",
                    "www.last.fm",
                    "listenbrainz.org",
                    "github.com",
                    "music.apple.com",
                ];
                if crate::util::https_host(&url).is_some_and(|h| ALLOWED.contains(&h.as_str())) {
                    open_external(&url);
                }
            }
            _ => {}
        }
    }

    fn lastfm_connect(&mut self) {
        let l = &self.settings.lastfm;
        if l.api_key.is_empty() || l.api_secret.is_empty() {
            self.lastfm_error = "Add your API key and shared secret first.".into();
            self.push_settings();
            return;
        }
        if self.lastfm_pending {
            return;
        }
        let (key, secret) = (l.api_key.clone(), l.api_secret.clone());
        self.lastfm_pending = true;
        self.lastfm_error.clear();
        self.push_settings();
        let s = self.send.clone();
        std::thread::spawn(move || {
            let result = scrobble::lastfm_begin_auth(&key, &secret).and_then(|(token, url)| {
                open_external(&url);
                scrobble::lastfm_finish_auth(&key, &secret, &token)
            });
            s.send(UserEvent::Lastfm(result.map_err(|e| format!("{e:#}"))));
        });
    }

    fn on_window(&mut self, id: WindowId, event: WindowEvent) {
        if id == self.window.id() {
            match event {
                WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                    self.window_state.track(&self.window)
                }
                WindowEvent::CloseRequested => {
                    if self.settings.close_to_tray && self.tray.is_some() {
                        self.window_state.track(&self.window);
                        self.window_state.save(&self.window_file);
                        self.window.set_visible(false);
                    } else {
                        self.quit();
                    }
                }
                _ => {}
            }
        } else if let WindowEvent::CloseRequested = event {
            if self.mini.as_ref().is_some_and(|m| m.window.id() == id) {
                self.mini = None;
            } else if self.prefs.as_ref().is_some_and(|p| p.window.id() == id) {
                self.prefs = None;
            }
        }
    }
}

/// Forget the web sign-in and site data (`rmhusic reset`).
pub fn reset(paths: &Paths) -> Result<()> {
    let dir = web_data_dir(paths);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .with_context(|| format!("couldn't remove {}", dir.display()))?;
    }
    let _ = std::fs::remove_file(paths.data_dir.join("window.json"));
    Ok(())
}

#[cfg(target_os = "macos")]
mod macos {
    //! The standard menu bar. WKWebView only gets copy, paste, undo and
    //! select-all through menu items with those shortcuts.
    use crate::actions::Action;
    use crate::player::{Command, ZoomDir};
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};

    pub fn install_menu() -> (Menu, Vec<(MenuId, Action)>) {
        let menu = Menu::new();
        let mut actions: Vec<(MenuId, Action)> = Vec::new();
        let mut item = |label: &str, accel: Option<Accelerator>, action: Action| {
            let i = MenuItem::new(label, true, accel);
            actions.push((i.id().clone(), action));
            i
        };
        let cmd = |code| Some(Accelerator::new(Modifiers::META, code));
        let cmd_shift = |code| Some(Accelerator::new(Modifiers::META | Modifiers::SHIFT, code));

        let settings = item("Settings…", cmd(Code::Comma), Action::ShowSettings);
        let updates = item("Check for Updates…", None, Action::CheckUpdates);
        let back = item(
            "Back",
            cmd(Code::BracketLeft),
            Action::Script("history.back()"),
        );
        let forward = item(
            "Forward",
            cmd(Code::BracketRight),
            Action::Script("history.forward()"),
        );
        let reload = item(
            "Reload",
            cmd(Code::KeyR),
            Action::Script("location.reload()"),
        );
        let home = item(
            "Home",
            cmd_shift(Code::KeyH),
            Action::Script("location.href = 'https://music.apple.com/'"),
        );
        let zoom_in = item("Zoom In", cmd(Code::Equal), Action::Zoom(ZoomDir::In));
        let zoom_out = item("Zoom Out", cmd(Code::Minus), Action::Zoom(ZoomDir::Out));
        let zoom_reset = item(
            "Actual Size",
            cmd(Code::Digit0),
            Action::Zoom(ZoomDir::Reset),
        );
        let toggle = item("Play / Pause", None, Action::Player(Command::Toggle));
        let next = item("Next", cmd(Code::ArrowRight), Action::Player(Command::Next));
        let previous = item(
            "Previous",
            cmd(Code::ArrowLeft),
            Action::Player(Command::Previous),
        );
        let sleep_items: Vec<MenuItem> = [
            ("15 Minutes", 15),
            ("30 Minutes", 30),
            ("1 Hour", 60),
            ("Off", 0),
        ]
        .into_iter()
        .map(|(label, m)| item(label, None, Action::Sleep(m)))
        .collect();
        let mini = item("Mini Player", cmd_shift(Code::KeyM), Action::ShowMini);
        let main = item("rMhusic", None, Action::ShowMain);

        let app = Submenu::new("rMhusic", true);
        let _ = app.append_items(&[
            &PredefinedMenuItem::about(None, None),
            &updates,
            &PredefinedMenuItem::separator(),
            &settings,
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(None),
        ]);

        let edit = Submenu::new("Edit", true);
        let _ = edit.append_items(&[
            &PredefinedMenuItem::undo(None),
            &PredefinedMenuItem::redo(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::select_all(None),
        ]);

        let view = Submenu::new("View", true);
        let _ = view.append_items(&[
            &back,
            &forward,
            &reload,
            &PredefinedMenuItem::separator(),
            &home,
            &PredefinedMenuItem::separator(),
            &zoom_in,
            &zoom_out,
            &zoom_reset,
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::fullscreen(None),
        ]);

        let sleep = Submenu::new("Sleep Timer", true);
        for i in &sleep_items {
            let _ = sleep.append(i);
        }
        let controls = Submenu::new("Controls", true);
        let _ = controls.append_items(&[
            &toggle,
            &next,
            &previous,
            &PredefinedMenuItem::separator(),
            &sleep,
        ]);

        let window = Submenu::new("Window", true);
        let _ = window.append_items(&[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::maximize(None),
            &PredefinedMenuItem::close_window(None),
            &PredefinedMenuItem::separator(),
            &main,
            &mini,
        ]);

        let _ = menu.append_items(&[&app, &edit, &view, &controls, &window]);
        menu.init_for_nsapp();
        window.set_as_windows_menu_for_nsapp();
        (menu, actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_pages_stay_and_others_go_to_the_browser() {
        assert_eq!(route("https://music.apple.com/us/browse"), Route::Stay);
        assert_eq!(route("https://idmsa.apple.com/appleauth/auth"), Route::Stay);
        assert_eq!(route("https://example.com/"), Route::External);
        assert_eq!(
            route("https://music.apple.com.example.net/"),
            Route::External
        );
        assert_eq!(route("mailto:someone@example.com"), Route::External);
        assert_eq!(route("about:blank"), Route::Ignore);
    }

    #[test]
    fn window_state_round_trips_and_rejects_nonsense() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("window.json");
        assert_eq!(WindowState::load(&f), WindowState::default());
        let s = WindowState {
            width: 1000.0,
            height: 700.0,
            x: Some(40.0),
            y: Some(60.0),
            maximized: true,
        };
        s.save(&f);
        assert_eq!(WindowState::load(&f), s);
        std::fs::write(
            &f,
            r#"{"width":10,"height":10,"x":null,"y":null,"maximized":false}"#,
        )
        .unwrap();
        assert_eq!(WindowState::load(&f), WindowState::default());
    }

    #[test]
    fn pane_messages_parse() {
        let m: PaneMsg = serde_json::from_str(r#"{"type":"cmd","cmd":"toggle"}"#).unwrap();
        assert!(matches!(m, PaneMsg::Cmd { .. }));
        let s = serde_json::json!({ "type": "save", "settings": Settings::default() });
        assert!(matches!(
            serde_json::from_value::<PaneMsg>(s).unwrap(),
            PaneMsg::Save { .. }
        ));
        assert!(serde_json::from_str::<PaneMsg>(r#"{"type":"lastfm-connect"}"#).is_ok());
        assert_eq!(command_named("next"), Some(Command::Next));
        assert_eq!(command_named("rm -rf"), None);
    }
}
