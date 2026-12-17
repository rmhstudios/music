//! Ambient backdrop: a heavily blurred wash of the current artwork behind the
//! translucent panels.
//!
//! egui has no backdrop blur, so the artwork is shrunk to a few pixels and
//! drawn back at full window size with linear filtering. That reads as a
//! very soft blur and costs almost nothing. A new image crossfades in.

use eframe::egui::{self, pos2, Color32, ColorImage, Rect, TextureHandle, TextureOptions};
use std::sync::mpsc;
use std::time::Instant;

use crate::util::artwork_url;

/// Side length of the shrunk artwork, in pixels.
const TINY: u32 = 7;
const FADE_SECS: f32 = 0.8;

pub struct Ambient {
    url: Option<String>,
    current: Option<TextureHandle>,
    previous: Option<TextureHandle>,
    changed_at: Instant,
    fallback: Option<TextureHandle>,
    rx: Option<mpsc::Receiver<(String, Option<ColorImage>)>>,
}

impl Default for Ambient {
    fn default() -> Self {
        Self {
            url: None,
            current: None,
            previous: None,
            changed_at: Instant::now(),
            fallback: None,
            rx: None,
        }
    }
}

impl Ambient {
    /// Point the backdrop at a new artwork URL template (or none).
    pub fn set_source(
        &mut self,
        ctx: &egui::Context,
        url: Option<&str>,
        rt: &tokio::runtime::Handle,
        http: &reqwest::Client,
    ) {
        if self.url.as_deref() == url {
            self.poll(ctx);
            return;
        }
        self.url = url.map(str::to_string);
        let Some(u) = url.map(str::to_string) else {
            self.swap(None);
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let (http, ctx2) = (http.clone(), ctx.clone());
        rt.spawn(async move {
            let img = fetch(&http, &u).await;
            let _ = tx.send((u, img));
            ctx2.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        if let Ok((url, img)) = rx.try_recv() {
            self.rx = None;
            if self.url.as_deref() == Some(url.as_str()) {
                let tex = img.map(|i| ctx.load_texture("ambient", i, TextureOptions::LINEAR));
                self.swap(tex);
            }
        }
    }

    fn swap(&mut self, tex: Option<TextureHandle>) {
        self.previous = self.current.take();
        self.current = tex;
        self.changed_at = Instant::now();
    }

    pub fn paint(&mut self, ui: &egui::Ui, rect: Rect) {
        let ctx = ui.ctx();
        let dark = ui.visuals().dark_mode;
        let fallback = self
            .fallback
            .get_or_insert_with(|| {
                ctx.load_texture("ambient-default", default_wash(), TextureOptions::LINEAR)
            })
            .clone();
        let p = ui.painter();
        let uv = Rect::from_min_max(pos2(0.08, 0.08), pos2(0.92, 0.92));
        let t = (self.changed_at.elapsed().as_secs_f32() / FADE_SECS).clamp(0.0, 1.0);
        let under = self.previous.as_ref().unwrap_or(&fallback);
        p.image(under.id(), rect, uv, Color32::WHITE);
        let over = self.current.as_ref().unwrap_or(&fallback);
        p.image(
            over.id(),
            rect,
            uv,
            Color32::from_white_alpha((t * 255.0) as u8),
        );
        if t < 1.0 {
            ctx.request_repaint();
        }
        // Tone the colors down so text on glass stays readable.
        let wash = if dark {
            Color32::from_rgba_unmultiplied(14, 14, 18, 150)
        } else {
            Color32::from_rgba_unmultiplied(246, 246, 250, 150)
        };
        p.rect_filled(rect, 0.0, wash);
    }
}

async fn fetch(http: &reqwest::Client, template: &str) -> Option<ColorImage> {
    let url = artwork_url(template, 64);
    let bytes = if let Some(path) = url.strip_prefix("file://") {
        tokio::fs::read(path).await.ok()?
    } else {
        http.get(&url)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .bytes()
            .await
            .ok()?
            .to_vec()
    };
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let small = image::imageops::resize(&img, TINY, TINY, image::imageops::FilterType::Triangle);
    Some(saturate(ColorImage::from_rgba_unmultiplied(
        [TINY as usize, TINY as usize],
        small.as_raw(),
    )))
}

/// Push colors a little more vivid so the wash has some life after toning down.
fn saturate(img: ColorImage) -> ColorImage {
    let pixels = img
        .pixels()
        .iter()
        .map(|px| {
            let [r, g, b, a] = px.to_array();
            let avg = (r as f32 + g as f32 + b as f32) / 3.0;
            let s = |c: u8| (avg + (c as f32 - avg) * 1.35).clamp(0.0, 255.0) as u8;
            Color32::from_rgba_unmultiplied(s(r), s(g), s(b), a)
        })
        .collect();
    ColorImage::new(img.resolution(), pixels)
}

/// rMhusic's own resting backdrop: coral, violet and deep blue corners.
fn default_wash() -> ColorImage {
    let corners = [
        Color32::from_rgb(255, 92, 102),
        Color32::from_rgb(120, 82, 220),
        Color32::from_rgb(40, 70, 160),
        Color32::from_rgb(30, 150, 160),
    ];
    let n = 4usize;
    let mut pixels = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 / (n - 1) as f32, y as f32 / (n - 1) as f32);
            let mix = |i: usize| {
                let c = |k: usize| corners[k].to_array()[i] as f32;
                let top = c(0) * (1.0 - fx) + c(1) * fx;
                let bottom = c(3) * (1.0 - fx) + c(2) * fx;
                (top * (1.0 - fy) + bottom * fy) as u8
            };
            pixels.push(Color32::from_rgb(mix(0), mix(1), mix(2)));
        }
    }
    ColorImage::new([n, n], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_wash_is_four_by_four_and_starts_coral() {
        let img = default_wash();
        assert_eq!(img.resolution(), [4, 4]);
        assert_eq!(img.pixels()[0], Color32::from_rgb(255, 92, 102));
    }

    #[test]
    fn saturate_keeps_grays_gray() {
        let img = ColorImage::new([1, 1], vec![Color32::from_rgb(100, 100, 100)]);
        assert_eq!(saturate(img).pixels()[0], Color32::from_rgb(100, 100, 100));
    }
}
