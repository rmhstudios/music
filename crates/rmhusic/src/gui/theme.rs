//! rMhusic's look: its own coral accent, soft surfaces, rounded artwork.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme};

pub const ACCENT: Color32 = Color32::from_rgb(255, 92, 102);
pub const LOSSLESS: Color32 = Color32::from_rgb(64, 190, 120);

/// Colors that differ between light and dark mode.
#[derive(Clone, Copy)]
pub struct Palette {
    pub sidebar: Color32,
    pub content: Color32,
    pub bar: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub placeholder: Color32,
    pub strong: Color32,
}

pub fn palette(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode {
        Palette {
            sidebar: Color32::from_rgb(30, 30, 34),
            content: Color32::from_rgb(22, 22, 25),
            bar: Color32::from_rgb(36, 36, 41),
            muted: Color32::from_gray(160),
            faint: Color32::from_gray(105),
            hover: Color32::from_white_alpha(14),
            selected: Color32::from_white_alpha(26),
            placeholder: Color32::from_rgb(52, 52, 60),
            strong: Color32::from_gray(240),
        }
    } else {
        Palette {
            sidebar: Color32::from_rgb(244, 244, 247),
            content: Color32::from_rgb(255, 255, 255),
            bar: Color32::from_rgb(250, 250, 252),
            muted: Color32::from_gray(105),
            faint: Color32::from_gray(150),
            hover: Color32::from_black_alpha(10),
            selected: Color32::from_black_alpha(20),
            placeholder: Color32::from_rgb(226, 226, 232),
            strong: Color32::from_gray(20),
        }
    }
}

/// Follow the system, or force light or dark mode.
pub fn set_appearance(ctx: &egui::Context, a: crate::config::Appearance) {
    use crate::config::Appearance;
    ctx.set_theme(match a {
        Appearance::System => egui::ThemePreference::System,
        Appearance::Light => egui::ThemePreference::Light,
        Appearance::Dark => egui::ThemePreference::Dark,
    });
}

pub fn apply(ctx: &egui::Context) {
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            style.text_styles = [
                (
                    TextStyle::Heading,
                    FontId::new(26.0, FontFamily::Proportional),
                ),
                (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
                (
                    TextStyle::Button,
                    FontId::new(14.0, FontFamily::Proportional),
                ),
                (
                    TextStyle::Small,
                    FontId::new(11.5, FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(13.0, FontFamily::Monospace),
                ),
            ]
            .into();
            style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
            style.spacing.interact_size.y = 26.0;
            style.spacing.scroll.floating = true;
            let v = &mut style.visuals;
            v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
            v.selection.stroke = Stroke::new(1.0, ACCENT);
            v.hyperlink_color = ACCENT;
            v.slider_trailing_fill = true;
            let r = CornerRadius::same(8);
            for w in [
                &mut v.widgets.noninteractive,
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                w.corner_radius = r;
            }
            v.widgets.inactive.bg_stroke = Stroke::NONE;
            v.widgets.hovered.bg_stroke = Stroke::NONE;
            v.window_corner_radius = CornerRadius::same(14);
            v.menu_corner_radius = CornerRadius::same(10);
            if v.dark_mode {
                v.panel_fill = Color32::from_rgb(22, 22, 25);
                v.window_fill = Color32::from_rgb(38, 38, 44);
                v.extreme_bg_color = Color32::from_rgb(44, 44, 50);
                v.widgets.inactive.weak_bg_fill = Color32::from_rgb(48, 48, 55);
                v.widgets.hovered.weak_bg_fill = Color32::from_rgb(60, 60, 68);
            } else {
                v.panel_fill = Color32::WHITE;
                v.window_fill = Color32::from_rgb(252, 252, 253);
                v.extreme_bg_color = Color32::from_rgb(236, 236, 240);
                v.widgets.inactive.weak_bg_fill = Color32::from_rgb(234, 234, 238);
                v.widgets.hovered.weak_bg_fill = Color32::from_rgb(222, 222, 228);
            }
        });
    }
}
