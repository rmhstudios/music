//! Custom-drawn widgets: vector icons, artwork, tiles, seek bar, sidebar items.

use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, Rect, Response, Sense, Shape, Stroke, Ui,
};

use super::theme::{self, ACCENT};
use crate::util::artwork_url;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Shuffle,
    Repeat,
    RepeatOne,
    Heart,
    HeartFilled,
    Volume,
    Queue,
    Search,
    Home,
    Clock,
    Note,
    Album,
    Person,
    List,
    Plus,
    Sync,
    Gear,
    Disc,
    Back,
}

/// Paint an icon centered in `rect`.
pub fn paint_icon(p: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) / 2.0;
    let stroke = Stroke::new((s * 0.16).max(1.4), color);
    let tri = |p: &egui::Painter, cx: f32, w: f32, h: f32, right: bool| {
        let (a, b) = if right {
            (cx - w / 2.0, cx + w / 2.0)
        } else {
            (cx + w / 2.0, cx - w / 2.0)
        };
        p.add(Shape::convex_polygon(
            vec![pos2(a, c.y - h), pos2(b, c.y), pos2(a, c.y + h)],
            color,
            Stroke::NONE,
        ));
    };
    match icon {
        Icon::Play => tri(p, c.x + s * 0.12, s * 1.3, s * 0.78, true),
        Icon::Pause => {
            for dx in [-0.38, 0.38] {
                let r = Rect::from_center_size(pos2(c.x + dx * s, c.y), vec2(s * 0.34, s * 1.4));
                p.rect_filled(r, CornerRadius::same(2), color);
            }
        }
        Icon::Next | Icon::Prev => {
            let right = icon == Icon::Next;
            let dir = if right { 1.0 } else { -1.0 };
            tri(p, c.x - dir * s * 0.32, s * 0.7, s * 0.62, right);
            tri(p, c.x + dir * s * 0.32, s * 0.7, s * 0.62, right);
            let bar =
                Rect::from_center_size(pos2(c.x + dir * s * 0.78, c.y), vec2(s * 0.16, s * 1.24));
            p.rect_filled(bar, CornerRadius::ZERO, color);
        }
        Icon::Shuffle => {
            let (l, r, t, b) = (c.x - s * 0.85, c.x + s * 0.7, c.y - s * 0.5, c.y + s * 0.5);
            p.line_segment([pos2(l, b), pos2(r, t)], stroke);
            p.line_segment([pos2(l, t), pos2(c.x - s * 0.15, c.y - s * 0.05)], stroke);
            p.line_segment([pos2(c.x + s * 0.15, c.y + s * 0.2), pos2(r, b)], stroke);
            for y in [t, b] {
                let k = if y == t { 1.0 } else { -1.0 };
                p.line_segment([pos2(r, y), pos2(r - s * 0.35, y)], stroke);
                p.line_segment([pos2(r, y), pos2(r - s * 0.08, y + k * s * 0.32)], stroke);
            }
        }
        Icon::Repeat | Icon::RepeatOne => {
            let r = Rect::from_center_size(c, vec2(s * 1.6, s * 1.0));
            p.rect_stroke(
                r,
                CornerRadius::same((s * 0.35) as u8),
                stroke,
                egui::StrokeKind::Middle,
            );
            let a = pos2(r.right() - s * 0.25, r.top());
            p.line_segment([a, a + vec2(-s * 0.28, -s * 0.24)], stroke);
            p.line_segment([a, a + vec2(-s * 0.28, s * 0.24)], stroke);
            if icon == Icon::RepeatOne {
                p.circle_filled(pos2(r.right(), r.bottom()), s * 0.32, color);
            }
        }
        Icon::Heart | Icon::HeartFilled => {
            let pts: Vec<_> = (0..=40)
                .map(|i| {
                    let t = i as f32 / 40.0 * std::f32::consts::TAU;
                    let x = 16.0 * t.sin().powi(3);
                    let y = 13.0 * t.cos()
                        - 5.0 * (2.0 * t).cos()
                        - 2.0 * (3.0 * t).cos()
                        - (4.0 * t).cos();
                    pos2(
                        c.x + x / 17.0 * s * 0.9,
                        c.y - y / 17.0 * s * 0.9 - s * 0.05,
                    )
                })
                .collect();
            if icon == Icon::HeartFilled {
                // Two lobes and a point: clean at any size, unlike a fan of
                // thin triangles whose edges spike at small sizes.
                let r = s * 0.48;
                let (a, top) = (s * 0.43, c.y - s * 0.22);
                p.circle_filled(pos2(c.x - a, top), r, color);
                p.circle_filled(pos2(c.x + a, top), r, color);
                let k = std::f32::consts::FRAC_1_SQRT_2;
                p.add(Shape::convex_polygon(
                    vec![
                        pos2(c.x - a - r * k, top + r * k),
                        pos2(c.x, top - r * 0.2),
                        pos2(c.x + a + r * k, top + r * k),
                        pos2(c.x, c.y + s * 0.82),
                    ],
                    color,
                    Stroke::NONE,
                ));
            } else {
                p.add(Shape::line(pts, stroke));
            }
        }
        Icon::Volume => {
            let body = vec![
                pos2(c.x - s * 0.8, c.y - s * 0.3),
                pos2(c.x - s * 0.4, c.y - s * 0.3),
                pos2(c.x + s * 0.05, c.y - s * 0.75),
                pos2(c.x + s * 0.05, c.y + s * 0.75),
                pos2(c.x - s * 0.4, c.y + s * 0.3),
                pos2(c.x - s * 0.8, c.y + s * 0.3),
            ];
            p.add(Shape::convex_polygon(body, color, Stroke::NONE));
            for k in [0.45, 0.8] {
                let pts: Vec<_> = (-6..=6)
                    .map(|i| {
                        let a = i as f32 / 6.0 * 0.9;
                        pos2(c.x + s * 0.1 + a.cos() * s * k, c.y + a.sin() * s * k)
                    })
                    .collect();
                p.add(Shape::line(pts, stroke));
            }
        }
        Icon::Queue | Icon::List => {
            for (i, dy) in [-0.55f32, 0.0, 0.55].iter().enumerate() {
                let y = c.y + dy * s;
                let left = if icon == Icon::Queue && i == 0 {
                    c.x - s * 0.35
                } else {
                    c.x - s * 0.5
                };
                p.line_segment([pos2(left, y), pos2(c.x + s * 0.85, y)], stroke);
                p.circle_filled(pos2(c.x - s * 0.85, y), stroke.width * 0.8, color);
            }
        }
        Icon::Search => {
            p.circle_stroke(c - vec2(s * 0.18, s * 0.18), s * 0.55, stroke);
            p.line_segment(
                [c + vec2(s * 0.22, s * 0.22), c + vec2(s * 0.8, s * 0.8)],
                stroke,
            );
        }
        Icon::Home => {
            let roof = vec![
                pos2(c.x - s * 0.85, c.y - s * 0.05),
                pos2(c.x, c.y - s * 0.8),
                pos2(c.x + s * 0.85, c.y - s * 0.05),
            ];
            p.add(Shape::line(roof, stroke));
            let body = Rect::from_min_max(
                pos2(c.x - s * 0.6, c.y - s * 0.2),
                pos2(c.x + s * 0.6, c.y + s * 0.75),
            );
            p.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        Icon::Clock => {
            p.circle_stroke(c, s * 0.8, stroke);
            p.line_segment([c, c + vec2(0.0, -s * 0.5)], stroke);
            p.line_segment([c, c + vec2(s * 0.35, s * 0.2)], stroke);
        }
        Icon::Note => {
            p.circle_filled(pos2(c.x - s * 0.3, c.y + s * 0.5), s * 0.3, color);
            p.line_segment(
                [
                    pos2(c.x - s * 0.02, c.y + s * 0.5),
                    pos2(c.x - s * 0.02, c.y - s * 0.75),
                ],
                stroke,
            );
            p.line_segment(
                [
                    pos2(c.x - s * 0.02, c.y - s * 0.75),
                    pos2(c.x + s * 0.55, c.y - s * 0.45),
                ],
                stroke,
            );
        }
        Icon::Album | Icon::Disc => {
            let r = Rect::from_center_size(c, vec2(s * 1.6, s * 1.6));
            if icon == Icon::Album {
                p.rect_stroke(r, CornerRadius::same(3), stroke, egui::StrokeKind::Middle);
            }
            p.circle_stroke(c, s * 0.5, stroke);
            p.circle_filled(c, s * 0.12, color);
        }
        Icon::Person => {
            p.circle_stroke(c - vec2(0.0, s * 0.35), s * 0.38, stroke);
            let pts: Vec<_> = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0);
                    pos2(c.x + a.cos() * s * 0.7, c.y + s * 0.85 + a.sin() * s * 0.6)
                })
                .collect();
            p.add(Shape::line(pts, stroke));
        }
        Icon::Plus => {
            p.line_segment([c - vec2(s * 0.7, 0.0), c + vec2(s * 0.7, 0.0)], stroke);
            p.line_segment([c - vec2(0.0, s * 0.7), c + vec2(0.0, s * 0.7)], stroke);
        }
        Icon::Sync => {
            for half in [0.0f32, std::f32::consts::PI] {
                let pts: Vec<_> = (0..=10)
                    .map(|i| {
                        let a = half + 0.3 + i as f32 / 10.0 * 2.4;
                        pos2(c.x + a.cos() * s * 0.7, c.y + a.sin() * s * 0.7)
                    })
                    .collect();
                let end = *pts.last().unwrap();
                p.add(Shape::line(pts, stroke));
                let a = half + 2.7;
                let tip = vec2(-a.sin(), a.cos()) * s * 0.3;
                p.line_segment([end, end - tip + vec2(a.cos(), a.sin()) * s * 0.2], stroke);
            }
        }
        Icon::Gear => {
            p.circle_stroke(c, s * 0.32, stroke);
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let d = vec2(a.cos(), a.sin());
                p.line_segment(
                    [c + d * s * 0.55, c + d * s * 0.85],
                    Stroke::new(stroke.width * 1.6, color),
                );
            }
            p.circle_stroke(c, s * 0.6, stroke);
        }
        Icon::Back => {
            let pts = vec![
                pos2(c.x + s * 0.25, c.y - s * 0.7),
                pos2(c.x - s * 0.35, c.y),
                pos2(c.x + s * 0.25, c.y + s * 0.7),
            ];
            p.add(Shape::line(pts, stroke));
        }
    }
}

/// A round, borderless icon button.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, color: Color32, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size + 10.0, size + 10.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let h = ui
            .ctx()
            .animate_bool_with_time(resp.id, resp.hovered(), theme::QUICK);
        if h > 0.0 {
            ui.painter().circle_filled(
                rect.center(),
                rect.width() / 2.0 * (0.8 + 0.2 * h),
                theme::palette(ui).hover.gamma_multiply(h),
            );
        }
        let c = if resp.is_pointer_button_down_on() {
            color.gamma_multiply(0.7)
        } else {
            color
        };
        paint_icon(
            ui.painter(),
            Rect::from_center_size(rect.center(), vec2(size, size)),
            icon,
            c,
        );
    }
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

/// The big round play/pause button.
pub fn play_button(ui: &mut Ui, playing: bool, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let ctx = ui.ctx();
    let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), theme::QUICK);
    let d = ctx.animate_bool_with_time(
        resp.id.with("down"),
        resp.is_pointer_button_down_on(),
        theme::QUICK,
    );
    let scale = 1.0 + 0.06 * h - 0.1 * d;
    let fill = ACCENT.lerp_to_gamma(ACCENT_HOVER, h);
    ui.painter()
        .circle_filled(rect.center(), size / 2.0 * scale, fill);
    let inner = Rect::from_center_size(
        rect.center(),
        vec2(size * 0.42 * scale, size * 0.42 * scale),
    );
    paint_icon(
        ui.painter(),
        inner,
        if playing { Icon::Pause } else { Icon::Play },
        Color32::WHITE,
    );
    resp.on_hover_text(if playing {
        "Pause (Space)"
    } else {
        "Play (Space)"
    })
}

const ACCENT_HOVER: Color32 = Color32::from_rgb(255, 118, 126);

/// A filled pill button ("Play", "Shuffle").
pub fn pill_button(ui: &mut Ui, icon: Option<Icon>, label: &str, primary: bool) -> Response {
    let font = egui::FontId::new(14.0, theme::medium());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let icon_w = if icon.is_some() { 18.0 } else { 0.0 };
    let size = vec2(galley.size().x + icon_w + 36.0, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), theme::QUICK);
    let d = ui.ctx().animate_bool_with_time(
        resp.id.with("down"),
        resp.is_pointer_button_down_on(),
        theme::QUICK,
    );
    let (fill, fg) = if primary {
        (ACCENT.lerp_to_gamma(ACCENT_HOVER, h), Color32::WHITE)
    } else {
        let rest = ui.visuals().widgets.inactive.weak_bg_fill;
        (
            rest.lerp_to_gamma(ui.visuals().widgets.hovered.weak_bg_fill, h),
            ACCENT,
        )
    };
    let rect = rect.shrink(1.5 * d);
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    let mut x = rect.left() + 18.0;
    if let Some(i) = icon {
        paint_icon(
            ui.painter(),
            Rect::from_center_size(pos2(x + 6.0, rect.center().y), vec2(12.0, 12.0)),
            i,
            fg,
        );
        x += icon_w;
    }
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::new(14.0, theme::medium()),
        fg,
    );
    ui.painter()
        .galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, fg);
    resp
}

/// Album/playlist artwork, or a soft placeholder with an icon.
pub fn artwork(ui: &mut Ui, url: Option<&str>, size: f32, radius: u8, fallback: Icon) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    paint_artwork(ui, rect, url, radius, fallback);
    resp
}

pub fn paint_artwork(ui: &Ui, rect: Rect, url: Option<&str>, radius: u8, fallback: Icon) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let pal = theme::palette(ui);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius), pal.placeholder);
    match url {
        Some(u) if !u.is_empty() => {
            let px = ((rect.width() * ui.ctx().pixels_per_point()).ceil() as u32)
                .next_power_of_two()
                .clamp(64, 1200);
            egui::Image::new(artwork_url(u, px))
                .corner_radius(CornerRadius::same(radius))
                .show_loading_spinner(false)
                .paint_at(ui, rect);
        }
        _ => {
            let s = rect.width() * 0.34;
            paint_icon(
                ui.painter(),
                Rect::from_center_size(rect.center(), vec2(s, s)),
                fallback,
                pal.faint,
            );
        }
    }
}

/// An artwork tile with two lines of text underneath. Returns the tile response.
pub fn tile(
    ui: &mut Ui,
    url: Option<&str>,
    width: f32,
    title: &str,
    subtitle: &str,
    fallback: Icon,
) -> Response {
    let pal = theme::palette(ui);
    let height = width + 44.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let h = theme::ease_out(ui.ctx().animate_bool_with_time(
        resp.id,
        resp.hovered(),
        theme::SMOOTH,
    ));
    // Lift the artwork a touch on hover.
    let art = Rect::from_min_size(rect.min - vec2(0.0, 3.0 * h), vec2(width, width));
    paint_artwork(ui, art, url, 10, fallback);
    if h > 0.0 {
        ui.painter().rect_filled(
            art,
            CornerRadius::same(10),
            Color32::from_black_alpha((50.0 * h) as u8),
        );
        let r = 17.0 * (0.7 + 0.3 * h);
        let c = art.left_bottom() + vec2(26.0, -26.0);
        ui.painter().circle_filled(c, r, ACCENT.gamma_multiply(h));
        paint_icon(
            ui.painter(),
            Rect::from_center_size(c, vec2(r * 0.82, r * 0.82)),
            Icon::Play,
            Color32::WHITE.gamma_multiply(h),
        );
    }
    let text = |s: &str, y: f32, color: Color32, font: egui::FontId| {
        let g = ui
            .painter()
            .layout(s.to_string(), font.clone(), color, width);
        let g = if g.rows.len() > 1 {
            // keep to one line with an ellipsis
            let mut job = egui::text::LayoutJob::simple_singleline(s.to_string(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(width);
            ui.painter().layout_job(job)
        } else {
            g
        };
        ui.painter().galley(pos2(rect.left(), y), g, color);
    };
    text(
        title,
        art.bottom() + 6.0,
        pal.strong,
        egui::FontId::new(13.5, theme::medium()),
    );
    text(
        subtitle,
        art.bottom() + 24.0,
        pal.muted,
        egui::FontId::proportional(12.5),
    );
    resp
}

/// Was the play badge in the corner of a hovered tile clicked?
pub fn tile_play_clicked(resp: &Response, width: f32) -> bool {
    if !resp.clicked() {
        return false;
    }
    let btn = Rect::from_center_size(resp.rect.min + vec2(26.0, width - 26.0), vec2(34.0, 34.0));
    resp.interact_pointer_pos().is_some_and(|p| btn.contains(p))
}

/// A sidebar row with an icon. Returns the response.
pub fn nav_item(ui: &mut Ui, icon: Icon, label: &str, selected: bool) -> Response {
    let pal = theme::palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    paint_row_highlight(ui, rect, &resp, selected);
    let icon_rect =
        Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(15.0, 15.0));
    paint_icon(
        ui.painter(),
        icon_rect,
        icon,
        if selected { ACCENT } else { pal.muted },
    );
    let family = if selected {
        theme::medium()
    } else {
        egui::FontFamily::Proportional
    };
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_string(),
        egui::FontId::new(14.0, family),
        pal.strong,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 44.0);
    let g = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(rect.left() + 36.0, rect.center().y - g.size().y / 2.0),
        g,
        pal.strong,
    );
    resp
}

/// Background of a sidebar row: fades in on hover, settles when selected.
fn paint_row_highlight(ui: &Ui, rect: Rect, resp: &Response, selected: bool) {
    let pal = theme::palette(ui);
    let ctx = ui.ctx();
    let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), theme::QUICK);
    let sel = ctx.animate_bool_with_time(resp.id.with("sel"), selected, theme::SMOOTH);
    let fill = pal
        .hover
        .gamma_multiply(h * (1.0 - sel))
        .lerp_to_gamma(pal.selected, sel);
    if fill.a() > 0 {
        ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    }
}

/// A small playlist thumbnail row in the sidebar.
pub fn playlist_item(ui: &mut Ui, url: Option<&str>, label: &str, selected: bool) -> Response {
    let pal = theme::palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    paint_row_highlight(ui, rect, &resp, selected);
    let art = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(22.0, 22.0));
    paint_artwork(ui, art, url, 4, Icon::List);
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_string(),
        egui::FontId::proportional(13.5),
        pal.strong,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 44.0);
    let g = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(rect.left() + 36.0, rect.center().y - g.size().y / 2.0),
        g,
        pal.strong,
    );
    resp
}

/// A thin progress bar you can click or drag. Returns a new fraction when the user seeks.
pub fn seek_bar(ui: &mut Ui, fraction: f32, width: f32) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 14.0), Sense::click_and_drag());
    let pal = theme::palette(ui);
    let active = resp.hovered() || resp.dragged();
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id, active, theme::QUICK);
    let h = 4.0 + 2.0 * a;
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), h));
    let drag_frac = resp
        .interact_pointer_pos()
        .filter(|_| resp.dragged() || resp.clicked())
        .map(|p| ((p.x - track.left()) / track.width()).clamp(0.0, 1.0));
    let shown = drag_frac.unwrap_or(fraction).clamp(0.0, 1.0);
    ui.painter()
        .rect_filled(track, CornerRadius::same(3), pal.placeholder);
    let mut filled = track;
    filled.set_right(track.left() + track.width() * shown);
    ui.painter().rect_filled(
        filled,
        CornerRadius::same(3),
        pal.muted.lerp_to_gamma(ACCENT, a),
    );
    if a > 0.0 {
        ui.painter()
            .circle_filled(pos2(filled.right(), track.center().y), 6.0 * a, pal.strong);
    }
    if resp.drag_stopped() || resp.clicked() {
        drag_frac
    } else {
        None
    }
}

/// A rounded quality badge, e.g. `Lossless` or `FLAC 24/96`.
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let g = ui.painter().layout_no_wrap(
        text.to_string(),
        egui::FontId::new(10.5, theme::medium()),
        color,
    );
    let (rect, _) = ui.allocate_exact_size(g.size() + vec2(10.0, 4.0), Sense::hover());
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, color.gamma_multiply(0.8)),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(rect.min + vec2(5.0, 2.0), g, color);
}

pub fn section_title(ui: &mut Ui, text: &str) {
    ui.add_space(theme::space::L);
    ui.label(
        egui::RichText::new(text)
            .size(20.0)
            .family(theme::semibold())
            .color(theme::palette(ui).strong),
    );
    ui.add_space(theme::space::S);
}

pub fn sidebar_heading(ui: &mut Ui, text: &str) {
    ui.add_space(theme::space::L);
    ui.horizontal(|ui| {
        ui.add_space(theme::space::S);
        ui.label(
            egui::RichText::new(text)
                .size(11.5)
                .family(theme::medium())
                .color(theme::palette(ui).faint),
        );
    });
    ui.add_space(theme::space::XS);
}
