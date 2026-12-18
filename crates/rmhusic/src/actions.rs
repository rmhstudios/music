//! Things a menu item, tray item or shortcut can do.

use crate::player::{Command, ZoomDir};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Player(Command),
    ShowMain,
    ShowMini,
    ShowSettings,
    /// Pause after this many minutes; 0 turns the timer off.
    Sleep(u32),
    Quit,
    /// Run a navigation script in Apple's page (back, forward, reload…).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Script(&'static str),
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Zoom(ZoomDir),
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    CheckUpdates,
}
