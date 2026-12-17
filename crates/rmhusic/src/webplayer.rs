//! The built-in player window (macOS and Windows).
//!
//! Instead of a browser tab, rMhusic opens the bridge page in the operating
//! system's own web view: WKWebView on macOS, WebView2 on Windows. Apple's
//! MusicKit JS runs there unchanged and uses the DRM the OS already ships
//! (FairPlay on macOS, PlayReady on Windows). Nothing extra is bundled, and
//! rMhusic never touches decrypted audio: it only sends play/pause/seek
//! commands to the page, as it does with a browser tab.
//!
//! The window runs in a child process (`rmhusic webplayer <url>`), because a
//! process can own only one GUI event loop and the main window has one.
//! Linux has no DRM in its system web view, so it keeps using the browser.

use anyhow::Result;
use std::process::{Child, Command};

/// Whether this platform has a built-in player window.
pub fn supported() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

/// The running player window. Dropping it closes the window.
pub struct PlayerWindow {
    child: Child,
}

impl PlayerWindow {
    /// Open the player window on `url` (the bridge page), optionally minimized.
    pub fn spawn(url: &str, minimized: bool) -> Result<Self> {
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.arg("webplayer").arg(url);
        if minimized {
            cmd.arg("--minimized");
        }
        Ok(Self {
            child: cmd.spawn()?,
        })
    }

    /// Is the window still open?
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for PlayerWindow {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// May the player window show this page? Only rMhusic's own local page and
/// Apple's sites (sign-in pops up on `*.apple.com`).
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn allowed(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:") || is_apple(url)
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn is_apple(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    host == "apple.com" || host.ends_with(".apple.com")
}

/// The local bridge address in `url`, e.g. `127.0.0.1:47823`.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn bridge_addr(url: &str) -> Option<std::net::SocketAddr> {
    let rest = url.strip_prefix("http://")?;
    rest.split(['/', '?', '#']).next()?.parse().ok()
}

/// Run the player window until it is closed (the `webplayer` subcommand).
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn run(url: &str, minimized: bool) -> Result<()> {
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoop};
    use tao::window::WindowBuilder;
    use wry::{NewWindowResponse, WebViewBuilder};

    // Close with the app: if rMhusic's bridge stops answering, it has quit.
    if let Some(addr) = bridge_addr(url) {
        std::thread::spawn(move || {
            let mut misses = 0;
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3));
                let up =
                    std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(1))
                        .is_ok();
                misses = if up { 0 } else { misses + 1 };
                if misses >= 2 {
                    std::process::exit(0);
                }
            }
        });
    }

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("rMhusic Player")
        .with_inner_size(LogicalSize::new(440.0, 600.0))
        .with_min_inner_size(LogicalSize::new(360.0, 420.0))
        .build(&event_loop)?;
    if minimized {
        window.set_minimized(true);
    }

    let _webview = WebViewBuilder::new()
        .with_url(url)
        .with_autoplay(true)
        .with_navigation_handler(|u| {
            if allowed(&u) {
                true
            } else {
                let _ = open::that(&u);
                false
            }
        })
        .with_new_window_req_handler(|u, _features| {
            if is_apple(&u) {
                // Apple's sign-in popup: a real window linked to the page.
                NewWindowResponse::Allow
            } else {
                let _ = open::that(&u);
                NewWindowResponse::Deny
            }
        })
        .build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    })
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn run(_url: &str, _minimized: bool) -> Result<()> {
    anyhow::bail!("the built-in player window is available on macOS and Windows; on Linux, playback uses your browser")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_page_and_apple_sites_are_allowed() {
        assert!(allowed("http://127.0.0.1:47823/?k=abc"));
        assert!(allowed("https://authorize.music.apple.com/woa"));
        assert!(allowed("https://idmsa.apple.com/appleauth"));
        assert!(allowed("https://apple.com/"));
        assert!(!allowed("https://example.com/"));
        assert!(!allowed("https://apple.com.evil.example/"));
        assert!(!allowed("https://evilapple.com/"));
        assert!(!allowed("https://user@evil.example/?x=.apple.com"));
        assert!(!allowed("http://music.apple.com/"));
        assert!(!allowed("http://localhost:47823/"));
    }

    #[test]
    fn bridge_address_comes_from_the_url() {
        assert_eq!(
            bridge_addr("http://127.0.0.1:47823/?k=abc"),
            Some("127.0.0.1:47823".parse().unwrap())
        );
        assert_eq!(bridge_addr("https://music.apple.com/"), None);
    }
}
