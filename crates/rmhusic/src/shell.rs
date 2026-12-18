//! rMhusic's main window: Apple Music's own web app (music.apple.com) in the
//! operating system's web view, inside a small native Rust shell.
//!
//! No developer token is involved. The page is Apple's site, unmodified, and
//! you sign in with your Apple ID exactly as you would in a browser. Playback
//! uses the DRM that ships with the OS web view: FairPlay in WKWebView on
//! macOS, the Edge engine's DRM in WebView2 on Windows. Linux's WebKitGTK has
//! no DRM, so full-length playback isn't available there.
//!
//! The shell adds what a browser tab lacks: its own window that remembers
//! its size and position, sign-in that persists between launches, links to
//! other sites opened in your default browser, and the standard macOS menus
//! (without them, copy and paste don't work in a WKWebView).
//!
//! Rendering is the OS engine's job; it is GPU-accelerated and already loaded
//! by the system, so there is no bundled browser to start or keep in memory.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::util::is_apple_url;
use crate::Paths;

/// Where the shell starts.
pub const HOME: &str = "https://music.apple.com/";

/// Safari's user agent. WKWebView's default omits the `Version/… Safari/…`
/// part, and some sites treat that as an unsupported browser.
#[cfg(target_os = "macos")]
const SAFARI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
    AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15";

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
fn start_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("RMHUSIC_START_URL") {
        return u;
    }
    HOME.to_string()
}

fn web_data_dir(paths: &Paths) -> PathBuf {
    paths.data_dir.join("web")
}

/// Open the window and run until it is closed.
pub fn run(paths: &Paths) -> Result<()> {
    use tao::dpi::{LogicalPosition, LogicalSize};
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::window::WindowBuilder;
    use wry::{NewWindowResponse, WebContext, WebViewBuilder};

    let state_file = paths.data_dir.join("window.json");
    let mut state = WindowState::load(&state_file);

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    let menu = macos::install_menu(event_loop.create_proxy());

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
    let window = builder
        .build(&event_loop)
        .context("couldn't open the window")?;

    let data_dir = web_data_dir(paths);
    std::fs::create_dir_all(&data_dir).ok();
    let mut context = WebContext::new(Some(data_dir));
    let open_external = |u: &str| {
        if let Err(e) = open::that_detached(u) {
            tracing::warn!("couldn't open {u}: {e}");
        }
    };

    #[allow(unused_mut)]
    let mut web = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(start_url())
        .with_autoplay(true)
        .with_clipboard(true)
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
    // On Linux the web view goes into tao's GTK container, as wry recommends;
    // elsewhere it attaches to the native window directly.
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .context("the window has no GTK container")?;
        web.build_gtk(vbox)
    };
    #[cfg(not(target_os = "linux"))]
    let webview = web.build(&window);
    let webview = webview.context("couldn't create the web view")?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        #[cfg(target_os = "macos")]
        let _ = &menu;
        match event {
            Event::UserEvent(UserEvent::Navigate(script)) => {
                let _ = webview.evaluate_script(script);
            }
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                    let scale = window.scale_factor();
                    state.maximized = window.is_maximized();
                    if !state.maximized {
                        let size = window.inner_size().to_logical::<f64>(scale);
                        state.width = size.width;
                        state.height = size.height;
                        if let Ok(pos) = window.outer_position() {
                            let pos = pos.to_logical::<f64>(scale);
                            state.x = Some(pos.x);
                            state.y = Some(pos.y);
                        }
                    }
                }
                WindowEvent::CloseRequested => {
                    state.save(&state_file);
                    *control_flow = ControlFlow::Exit;
                }
                _ => {}
            },
            _ => {}
        }
    })
}

/// Messages from the menu to the event loop.
#[derive(Debug)]
enum UserEvent {
    /// Run a navigation script in the page (`history.back()`, reload…).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Navigate(&'static str),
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
    use super::UserEvent;
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
    use tao::event_loop::EventLoopProxy;

    pub fn install_menu(proxy: EventLoopProxy<UserEvent>) -> Menu {
        let menu = Menu::new();
        let cmd = |code| Some(Accelerator::new(Modifiers::META, code));

        let app = Submenu::new("rMhusic", true);
        let _ = app.append_items(&[
            &PredefinedMenuItem::about(None, None),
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

        let back = MenuItem::new("Back", true, cmd(Code::BracketLeft));
        let forward = MenuItem::new("Forward", true, cmd(Code::BracketRight));
        let reload = MenuItem::new("Reload", true, cmd(Code::KeyR));
        let home = MenuItem::new(
            "Home",
            true,
            Some(Accelerator::new(
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyH,
            )),
        );
        let view = Submenu::new("View", true);
        let _ = view.append_items(&[
            &back,
            &forward,
            &reload,
            &PredefinedMenuItem::separator(),
            &home,
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::fullscreen(None),
        ]);

        let window = Submenu::new("Window", true);
        let _ = window.append_items(&[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::maximize(None),
            &PredefinedMenuItem::close_window(None),
        ]);

        let _ = menu.append_items(&[&app, &edit, &view, &window]);
        menu.init_for_nsapp();
        window.set_as_windows_menu_for_nsapp();

        let ids = (
            back.id().clone(),
            forward.id().clone(),
            reload.id().clone(),
            home.id().clone(),
        );
        // The handler must be Send + Sync; the proxy goes behind a mutex.
        let proxy = std::sync::Mutex::new(proxy);
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let script = if e.id == ids.0 {
                "history.back()"
            } else if e.id == ids.1 {
                "history.forward()"
            } else if e.id == ids.2 {
                "location.reload()"
            } else if e.id == ids.3 {
                "location.href = 'https://music.apple.com/'"
            } else {
                return;
            };
            if let Ok(p) = proxy.lock() {
                let _ = p.send_event(UserEvent::Navigate(script));
            }
        })));
        menu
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
}
