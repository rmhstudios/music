//! The tray (Windows, Linux) or menu bar (macOS) icon, off until turned on.

use crate::actions::Action;
use crate::player::{Command, NowPlaying};
use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct Tray {
    _icon: TrayIcon,
    now: MenuItem,
    toggle: MenuItem,
    pub actions: Vec<(MenuId, Action)>,
}

/// A 32 px round mark drawn in code, so there's no image file to ship.
/// macOS gets a black template image that the menu bar recolours.
fn icon() -> Option<Icon> {
    const N: u32 = 32;
    let (r, g, b) = if cfg!(target_os = "macos") {
        (0, 0, 0)
    } else {
        (0xFF, 0x5C, 0x66)
    };
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    let c = (N as f32 - 1.0) / 2.0;
    for y in 0..N {
        for x in 0..N {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            // Antialiased disc with a small hole: a record, minimal.
            let outer = (c - 1.0 - d + 0.5).clamp(0.0, 1.0);
            let inner = (d - 3.0 + 0.5).clamp(0.0, 1.0);
            let a = (outer * inner * 255.0) as u8;
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }
    Icon::from_rgba(rgba, N, N).ok()
}

impl Tray {
    pub fn new() -> Result<Self, String> {
        let menu = Menu::new();
        let now = MenuItem::new("Nothing playing", false, None);
        let toggle = MenuItem::new("Play", true, None);
        let next = MenuItem::new("Next", true, None);
        let previous = MenuItem::new("Previous", true, None);
        let show = MenuItem::new("Show rMhusic", true, None);
        let mini = MenuItem::new("Mini player", true, None);
        let settings = MenuItem::new("Settings…", true, None);
        let sleep = Submenu::new("Sleep timer", true);
        let sleep_items: Vec<(MenuItem, u32)> = [
            (15, "15 minutes"),
            (30, "30 minutes"),
            (60, "1 hour"),
            (0, "Off"),
        ]
        .into_iter()
        .map(|(m, label)| (MenuItem::new(label, true, None), m))
        .collect();
        for (item, _) in &sleep_items {
            sleep.append(item).map_err(|e| e.to_string())?;
        }
        let quit = MenuItem::new("Quit rMhusic", true, None);
        menu.append_items(&[
            &now,
            &PredefinedMenuItem::separator(),
            &toggle,
            &next,
            &previous,
            &PredefinedMenuItem::separator(),
            &show,
            &mini,
            &settings,
            &sleep,
            &PredefinedMenuItem::separator(),
            &quit,
        ])
        .map_err(|e| e.to_string())?;

        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("rMhusic");
        if let Some(i) = icon() {
            // On macOS the icon is a template, so it follows the menu bar's colour.
            #[cfg(target_os = "macos")]
            {
                builder = builder.with_icon_templated(i);
            }
            #[cfg(not(target_os = "macos"))]
            {
                builder = builder.with_icon(i);
            }
        }
        #[cfg(target_os = "windows")]
        {
            // Left click shows the window; the menu is on right click.
            builder = builder.with_menu_on_left_click(false);
        }
        let icon = builder.build().map_err(|e| e.to_string())?;

        let mut actions = vec![
            (toggle.id().clone(), Action::Player(Command::Toggle)),
            (next.id().clone(), Action::Player(Command::Next)),
            (previous.id().clone(), Action::Player(Command::Previous)),
            (show.id().clone(), Action::ShowMain),
            (mini.id().clone(), Action::ShowMini),
            (settings.id().clone(), Action::ShowSettings),
            (quit.id().clone(), Action::Quit),
        ];
        for (item, m) in &sleep_items {
            actions.push((item.id().clone(), Action::Sleep(*m)));
        }
        Ok(Self {
            _icon: icon,
            now,
            toggle,
            actions,
        })
    }

    pub fn update(&self, state: &NowPlaying) {
        let label = match &state.track {
            Some(t) if t.artist.is_empty() => t.title.clone(),
            Some(t) => format!("{} — {}", t.title, t.artist),
            None => "Nothing playing".into(),
        };
        let label: String = label.chars().take(60).collect();
        self.now.set_text(&label);
        self.toggle
            .set_text(if state.playing { "Pause" } else { "Play" });
        let _ = self._icon.set_tooltip(Some(if state.track.is_some() {
            format!("rMhusic · {label}")
        } else {
            "rMhusic".into()
        }));
    }
}
