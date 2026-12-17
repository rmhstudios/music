//! rMhusic's look: minimal and quiet. Its own coral accent used sparingly,
//! soft translucent surfaces, generous spacing, rounded artwork.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme};
use std::sync::Arc;

pub const ACCENT: Color32 = Color32::from_rgb(255, 92, 102);
pub const LOSSLESS: Color32 = Color32::from_rgb(64, 190, 120);

/// One spacing scale for the whole app, on a 4-point grid. Use these
/// instead of ad hoc numbers so gaps line up from page to page.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const M: f32 = 12.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
    pub const XXXL: f32 = 48.0;
}

/// Motion: short for hover and press, a little longer for things that move.
pub const QUICK: f32 = 0.12;
pub const SMOOTH: f32 = 0.24;

/// Fast start, gentle stop.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Colors that differ between light and dark mode.
#[derive(Clone, Copy)]
pub struct Palette {
    pub muted: Color32,
    pub faint: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub placeholder: Color32,
    pub strong: Color32,
    /// Translucent fill of floating glass panels.
    pub glass: Color32,
    /// Light rim along the edge of glass panels.
    pub glass_stroke: Color32,
    /// Fill of the main content surface, laid over the backdrop.
    pub wash: Color32,
    /// Drop shadow under floating panels.
    pub shadow: Color32,
}

pub fn palette(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode {
        Palette {
            muted: Color32::from_gray(160),
            faint: Color32::from_gray(105),
            hover: Color32::from_white_alpha(10),
            selected: Color32::from_white_alpha(20),
            placeholder: Color32::from_rgb(52, 52, 60),
            strong: Color32::from_gray(240),
            glass: Color32::from_rgba_unmultiplied(30, 30, 36, 170),
            glass_stroke: Color32::from_white_alpha(16),
            wash: Color32::from_rgba_unmultiplied(20, 20, 24, 215),
            shadow: Color32::from_black_alpha(50),
        }
    } else {
        Palette {
            muted: Color32::from_gray(105),
            faint: Color32::from_gray(150),
            hover: Color32::from_black_alpha(7),
            selected: Color32::from_black_alpha(14),
            placeholder: Color32::from_rgb(226, 226, 232),
            strong: Color32::from_gray(20),
            glass: Color32::from_rgba_unmultiplied(250, 250, 252, 185),
            glass_stroke: Color32::from_black_alpha(10),
            wash: Color32::from_rgba_unmultiplied(255, 255, 255, 232),
            shadow: Color32::from_black_alpha(18),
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
                (TextStyle::Heading, FontId::new(30.0, display())),
                (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
                (TextStyle::Button, FontId::new(14.0, medium())),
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
            style.spacing.item_spacing = egui::vec2(space::S, space::S);
            style.spacing.button_padding = egui::vec2(space::M, 6.0);
            style.spacing.interact_size.y = 28.0;
            style.spacing.scroll.floating = true;
            style.animation_time = SMOOTH;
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
                // Quiet row highlights in tables and lists.
                v.widgets.hovered.bg_fill = Color32::from_white_alpha(12);
                v.faint_bg_color = Color32::from_white_alpha(4);
            } else {
                v.panel_fill = Color32::WHITE;
                v.window_fill = Color32::from_rgb(252, 252, 253);
                v.extreme_bg_color = Color32::from_rgb(236, 236, 240);
                v.widgets.inactive.weak_bg_fill = Color32::from_rgb(234, 234, 238);
                v.widgets.hovered.weak_bg_fill = Color32::from_rgb(222, 222, 228);
                v.widgets.hovered.bg_fill = Color32::from_black_alpha(10);
                v.faint_bg_color = Color32::from_black_alpha(4);
            }
        });
    }
}

/// A floating, translucent, rounded panel with a light rim and soft shadow.
pub fn glass_frame(
    pal: &Palette,
    radius: u8,
    outer: egui::Margin,
    inner: egui::Margin,
) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.glass)
        .corner_radius(egui::CornerRadius::same(radius))
        .stroke(egui::Stroke::new(1.0, pal.glass_stroke))
        .outer_margin(outer)
        .inner_margin(inner)
        .shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 36,
            spread: 0,
            color: pal.shadow,
        })
}

// ----------------------------------------------------------------------
// Type: Inter (SIL Open Font License, see assets/fonts/Inter-LICENSE.txt)
// ----------------------------------------------------------------------

const FONTS: [(&str, &[u8]); 5] = [
    (
        "Inter-Light",
        include_bytes!("../../assets/fonts/Inter-Light.ttf"),
    ),
    (
        "Inter-Regular",
        include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    ),
    (
        "Inter-Medium",
        include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
    ),
    (
        "Inter-SemiBold",
        include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    ),
    (
        "InterDisplay-Bold",
        include_bytes!("../../assets/fonts/InterDisplay-Bold.ttf"),
    ),
];

/// Thin weight for quiet, secondary details.
pub fn light() -> FontFamily {
    FontFamily::Name("light".into())
}
/// Slightly heavier than body text: labels, buttons, titles in lists.
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}
/// Section titles and anything that needs emphasis.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}
/// Bold display cut for large page titles.
pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}

/// Use Inter everywhere, keeping egui's own fonts as fallbacks for symbols
/// and emoji.
pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    for (name, bytes) in FONTS {
        defs.font_data
            .insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let family = |first: &str| {
        let mut v = vec![first.to_string()];
        v.extend(fallbacks.iter().cloned());
        v
    };
    defs.families
        .insert(FontFamily::Proportional, family("Inter-Regular"));
    defs.families.insert(light(), family("Inter-Light"));
    defs.families.insert(medium(), family("Inter-Medium"));
    defs.families.insert(semibold(), family("Inter-SemiBold"));
    defs.families.insert(display(), family("InterDisplay-Bold"));
    ctx.set_fonts(defs);
}
