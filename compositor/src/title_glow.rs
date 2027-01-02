use std::collections::HashMap;

use smithay::utils::{Buffer, Logical, Point, Rectangle};

use asciiwm::config::DecorationConfig;

use crate::beat::TitleBeat;
use crate::decorations::{TitlePart, bar_fill, blend};

const RAMP: [char; 7] = ['=', '+', '*', 'x', '%', '#', '@'];
const SHADES: f32 = 32.0;

struct Cell {
    x: i32,
    rest: char,
    swells: bool,
    color: [u8; 4],
}

struct Patch {
    x: i32,
    w: i32,
    mask: Vec<u8>,
    color: [u8; 4],
}

pub struct TitleGlow {
    w: i32,
    h: i32,
    scale: i32,
    radius: i32,
    bg: [u8; 4],
    glow: [u8; 4],
    step: f64,
    cells: Vec<Cell>,
    patches: Vec<Patch>,
    glyphs: HashMap<char, Vec<u8>>,
    glyph_w: i32,
    heat: Vec<f32>,
    shade: Vec<u8>,
    at: Option<Point<f64, Logical>>,
    zoom: f64,
    alive: bool,
}

fn grain(n: usize) -> f32 {
    let mut a = n as u32;
    for k in [0x7feb_352d_u32, 0x846c_a68b] {
        a ^= a >> 16;
        a = a.wrapping_mul(k);
    }
    ((a ^ (a >> 16)) & 0xffff) as f32 / 65535.0
}

fn mix(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t) as u8)
}

impl TitleGlow {
    pub fn new(
        (w, h): (i32, i32),
        scale: i32,
        radius: i32,
        parts: &[TitlePart],
        config: &DecorationConfig,
    ) -> Option<Self> {
        let glow = config.title_bar_glow.or(config.beat_glow)?;
        let font_px = crate::decorations::title_font_px(config, scale);
        let measure =
            |text: &str| asciiwm::text::measure(text, &config.font, font_px, config.font_weight);
        let step = f64::from(measure(&"=".repeat(32))) / 32.0;
        if step < 1.0 {
            return None;
        }
        let mask = |text: &str, w: i32, x: i32| {
            let mut ink = vec![0u8; (w * h * 4) as usize];
            asciiwm::text::rasterize_into(
                &mut ink,
                w,
                h,
                text,
                &config.font,
                font_px,
                config.font_weight,
                [255; 4],
                x,
            );
            ink.chunks_exact(4).map(|p| p[3]).collect::<Vec<u8>>()
        };

        let (mut cells, mut patches) = (Vec::new(), Vec::new());
        for part in parts {
            if part.rule {
                cells.extend(part.text.chars().enumerate().map(|(n, rest)| Cell {
                    x: part.x + (n as f64 * step).round() as i32,
                    rest,
                    swells: matches!(rest, '=' | '-'),
                    color: part.color,
                }));
            } else if let Some(letters) = &part.letters {
                patches.push(Patch {
                    x: part.x,
                    w: letters.w,
                    mask: letters.ink.clone(),
                    color: part.color,
                });
            } else {
                let w = measure(&part.text) + 4;
                patches.push(Patch {
                    x: part.x - 2,
                    w,
                    mask: mask(&part.text, w, 2),
                    color: part.color,
                });
            }
        }
        let glyph_w = step.ceil() as i32 + 4;
        let glyphs = (cells.iter().map(|c| c.rest))
            .chain(RAMP)
            .collect::<std::collections::HashSet<char>>()
            .into_iter()
            .map(|c| (c, mask(c.encode_utf8(&mut [0; 4]), glyph_w, 2)))
            .collect();
        let columns = (f64::from(w) / step).ceil() as usize;
        Some(Self {
            w,
            h,
            scale,
            radius,
            bg: config.bg_color,
            glow,
            step,
            cells,
            patches,
            glyphs,
            glyph_w,
            heat: vec![0.0; columns],
            shade: vec![0; columns],
            at: None,
            zoom: 1.0,
            alive: false,
        })
    }

    pub fn take_over(&mut self, old: &TitleGlow) {
        for (c, heat) in self.heat.iter_mut().enumerate() {
            let x = (c as f64 + 0.5) * self.step / f64::from(self.scale);
            let from = (x * f64::from(old.scale) / old.step) as usize;
            *heat = old.heat.get(from).copied().unwrap_or(0.0);
        }
        (self.at, self.zoom, self.alive) = (old.at, old.zoom, true);
        for (shade, heat) in self.shade.iter_mut().zip(&self.heat) {
            *shade = (heat * SHADES) as u8;
        }
    }

    pub const AWAY: (f64, f64) = (-1.0e6, -1.0e6);

    pub fn leave(&mut self) {
        self.at = Some(Self::AWAY.into());
        self.alive = true;
    }

    pub fn is_dark(&self) -> bool {
        !self.alive && self.shade.iter().all(|&s| s == 0)
    }

    pub fn is_alive(&self) -> bool {
        self.alive
    }

    pub fn follow(
        &mut self,
        at: Point<f64, Logical>,
        zoom: f64,
        stir: f32,
        dt: f32,
        beat: Option<&TitleBeat>,
    ) -> Option<(usize, usize)> {
        let beat = beat.filter(|b| b.alive());
        if beat.is_none() && !self.alive && self.at == Some(at) && self.zoom == zoom {
            return None;
        }
        let from = self.at.replace(at).unwrap_or(at);
        self.zoom = zoom;
        let k = 1.0 / (zoom as f32).clamp(0.25, 1.0);
        let h = self.h as f32 / self.scale as f32;
        let y = at.y as f32;
        let away = (y - h).max(-y).max(0.0) / k;
        let near = 0.34 + 0.66 / (1.0 + (away / 130.0).powi(2));
        let reach = (44.0 + (away * 0.42).min(210.0)) * k;
        let (lo, hi) = (from.x.min(at.x) as f32, from.x.max(at.x) as f32);
        let fade = (-dt / 0.38).exp();
        self.alive = false;
        let columns = self.heat.len().max(1) as f32;
        let mut dirty: Option<(usize, usize)> = None;
        for c in 0..self.heat.len() {
            let x = ((c as f64 + 0.5) * self.step / f64::from(self.scale)) as f32;
            let bell = |to: f32| (-((x - to) / reach).powi(2)).exp();
            let still = near * 0.62 * bell(at.x as f32);
            let now = near * bell(x.clamp(lo, hi)) * (0.62 + 0.38 * stir);
            let mut heat = now.max(still + (self.heat[c] - still) * fade);
            if (heat - still).abs() < 0.012 {
                heat = still;
            } else {
                self.alive = true;
            }
            self.heat[c] = heat;
            let pulse = beat.map_or(0.0, |b| {
                b.heat((2.0 * (c as f32 + 0.5) / columns - 1.0).abs())
            });
            self.alive |= beat.is_some();
            let shade = (heat.max(pulse) * SHADES) as u8;
            if shade != self.shade[c] {
                self.shade[c] = shade;
                dirty = Some(dirty.map_or((c, c), |(a, _)| (a, c)));
            }
        }
        dirty
    }

    pub fn paint(
        &self,
        pixels: &mut [u8],
        (first, last): (usize, usize),
    ) -> Rectangle<i32, Buffer> {
        let edge = |c: usize| (c as f64 * self.step) as i32;
        let x0 = edge(first.saturating_sub(1)) - 2;
        let (x0, x1) = (x0.max(0), (edge(last + 2) + 2).min(self.w));
        let warmth = |x: f64| {
            let c = (x / self.step).max(0.0) as usize;
            let c = c.min(self.shade.len().saturating_sub(1));
            (c, self.shade.get(c).map_or(0.0, |&s| f32::from(s) / SHADES))
        };
        let lit = |color: [u8; 4], heat: f32| {
            let hot = mix(self.glow, [255; 4], 0.3 * (heat - 0.5).clamp(0.0, 1.0));
            mix(color, hot, (1.3 * heat).min(1.0))
        };
        let index = |x: i32, y: i32| ((y * self.w + x) * 4) as usize;
        for y in 0..self.h {
            for x in x0..x1 {
                let fill = bar_fill(x, y, self.w, self.radius * self.scale, self.h, self.bg);
                pixels[index(x, y)..][..4].copy_from_slice(&fill);
            }
        }
        for cell in &self.cells {
            let left = cell.x - 2;
            if left >= x1 || left + self.glyph_w <= x0 {
                continue;
            }
            let (c, heat) = warmth(f64::from(cell.x) + self.step / 2.0);
            let level = heat.min(1.0) * (0.75 + 0.35 * grain(c));
            let k = ((level * RAMP.len() as f32) as usize).min(RAMP.len() - 1);
            let shown = if cell.swells && k > 0 {
                RAMP[k]
            } else {
                cell.rest
            };
            let Some(mask) = self.glyphs.get(&shown) else {
                continue;
            };
            let color = lit(cell.color, heat);
            for x in left.max(x0)..(left + self.glyph_w).min(x1) {
                for y in 0..self.h {
                    let ink = mask[(y * self.glyph_w + x - left) as usize];
                    blend(&mut pixels[index(x, y)..][..4], color, ink);
                }
            }
        }
        for patch in &self.patches {
            for x in patch.x.max(x0)..(patch.x + patch.w).min(x1) {
                let color = lit(patch.color, warmth(f64::from(x)).1);
                for y in 0..self.h {
                    let ink = patch.mask[(y * patch.w + x - patch.x) as usize];
                    blend(&mut pixels[index(x, y)..][..4], color, ink);
                }
            }
        }
        Rectangle::new((x0, 0).into(), ((x1 - x0).max(0), self.h).into())
    }

    pub fn paint_all(&self, pixels: &mut [u8]) {
        if let Some(last) = self.shade.len().checked_sub(1) {
            self.paint(pixels, (0, last));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (i32, i32) = (600, 30);

    fn config() -> DecorationConfig {
        DecorationConfig {
            bg_color: [0, 0, 0, 255],
            fg_color: [200, 200, 200, 255],
            title_bar_height: SIZE.1,
            title_bar_glow: Some([255, 128, 0, 255]),
            ..DecorationConfig::default()
        }
    }

    fn bar() -> Option<TitleGlow> {
        let (loaded, scanned) = std::sync::mpsc::channel();
        asciiwm::text::warm_fonts(move || {
            let _ = loaded.send(());
        });
        scanned
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the font scan finishes");
        let config = config();
        let part = |text: String, x, rule| TitlePart {
            text,
            x,
            color: config.fg_color,
            rule,
            letters: None,
        };
        let parts = [
            part("=".repeat(24), 16, true),
            part("[ title ]".into(), 400, false),
        ];
        TitleGlow::new(SIZE, 1, 0, &parts, &config)
    }

    fn settle(glow: &mut TitleGlow, at: (f64, f64)) {
        for _ in 0..400 {
            glow.follow(at.into(), 1.0, 0.0, 0.015, None);
        }
    }

    #[test]
    fn the_glow_is_where_the_pointer_is_and_rests_with_it() {
        let Some(mut glow) = bar() else { return };
        settle(&mut glow, (100.0, 15.0));
        assert!(!glow.is_alive());
        assert_eq!(glow.follow((100.0, 15.0).into(), 1.0, 0.0, 0.015, None), None);
        let hottest = |g: &TitleGlow| {
            let top = (0..g.heat.len()).max_by(|&a, &b| g.heat[a].total_cmp(&g.heat[b]));
            (top.unwrap() as f64 + 0.5) * g.step
        };
        assert!((hottest(&glow) - 100.0).abs() <= glow.step);
        let near = glow.heat.iter().copied().fold(0.0, f32::max);
        settle(&mut glow, (400.0, 700.0));
        assert!((hottest(&glow) - 400.0).abs() <= glow.step);
        let far = glow.heat.iter().copied().fold(0.0, f32::max);
        assert!(0.0 < far && far < near, "{far} {near}");
    }

    #[test]
    fn painting_the_changed_columns_is_painting_the_bar() {
        let Some(mut glow) = bar() else { return };
        let mut pixels = vec![0u8; (SIZE.0 * SIZE.1 * 4) as usize];
        glow.paint_all(&mut pixels);
        for step in 0..90 {
            let at = (f64::from(step) * 7.0 - 20.0, 15.0).into();
            if let Some(columns) = glow.follow(at, 1.0, 0.8, 0.015, None) {
                glow.paint(&mut pixels, columns);
            }
            let mut whole = vec![0u8; pixels.len()];
            glow.paint_all(&mut whole);
            assert!(whole == pixels, "step {step}");
        }
    }

    #[test]
    fn a_pointer_on_another_screen_leaves_the_bar_dark() {
        let Some(mut glow) = bar() else { return };
        settle(&mut glow, (300.0, 15.0));
        assert!(!glow.is_alive() && !glow.is_dark());
        let before = glow.heat.clone();
        let mut steps = 0;
        while !glow.is_dark() {
            glow.leave();
            glow.follow(TitleGlow::AWAY.into(), 1.0, 0.0, 0.015, None);
            assert!(glow.heat.iter().zip(&before).all(|(now, was)| now <= was));
            steps += 1;
            assert!(steps < 200);
        }
    }

    #[test]
    fn a_beat_starts_in_the_middle_and_leaves_no_trace() {
        let Some(mut glow) = bar() else { return };
        let away: Point<f64, Logical> = TitleGlow::AWAY.into();
        settle(&mut glow, TitleGlow::AWAY);
        let mut pixels = vec![0u8; (SIZE.0 * SIZE.1 * 4) as usize];
        glow.paint_all(&mut pixels);
        let still = pixels.clone();
        let mut beat = TitleBeat::default();
        beat.hear(&[], 1.0);
        let (middle, edge) = (glow.shade.len() / 2, 0);
        let mut first = [None; 2];
        for step in 0..80 {
            beat.step(0.015);
            if let Some(columns) = glow.follow(away, 1.0, 0.0, 0.015, Some(&beat)) {
                glow.paint(&mut pixels, columns);
            }
            let mut whole = vec![0u8; pixels.len()];
            glow.paint_all(&mut whole);
            assert!(whole == pixels, "step {step}");
            for (seen, column) in first.iter_mut().zip([middle, edge]) {
                if seen.is_none() && glow.shade[column] > 4 {
                    *seen = Some(step);
                }
            }
        }
        assert!(first[0].is_some() && first[0] < first[1], "{first:?}");
        assert!(!glow.is_alive() && still == pixels);
    }

    #[test]
    fn a_bar_drawn_again_keeps_its_glow() {
        let (Some(mut old), Some(mut new)) = (bar(), bar()) else {
            return;
        };
        settle(&mut old, (200.0, 15.0));
        new.take_over(&old);
        assert_eq!(old.shade, new.shade);
    }
}
