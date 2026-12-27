use std::cell::RefCell;
use std::sync::{Mutex, OnceLock};

use cosmic_text::{
    Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap,
};

use crate::config::FontWeight;

static FONT_SYSTEM: OnceLock<Mutex<FontSystem>> = OnceLock::new();

thread_local! {
    static SWASH_CACHE: RefCell<SwashCache> = RefCell::new(SwashCache::new());
}

const ELLIPSIS: char = '…';

static PENDING_ON_LOADED: Mutex<Vec<Box<dyn FnOnce() + Send>>> = Mutex::new(Vec::new());

pub fn warm_fonts(on_loaded: impl FnOnce() + Send + 'static) {
    {
        let mut pending = PENDING_ON_LOADED.lock().unwrap();
        if FONT_SYSTEM.get().is_some() {
            drop(pending);
            on_loaded();
            return;
        }
        pending.push(Box::new(on_loaded));
        if pending.len() > 1 {
            return;
        }
    }

    let spawned = std::thread::Builder::new()
        .name("asciiwm-font-warm".into())
        .spawn(|| {
            let _ = FONT_SYSTEM.set(Mutex::new(FontSystem::new()));
            let callbacks = std::mem::take(&mut *PENDING_ON_LOADED.lock().unwrap());
            for callback in callbacks {
                callback();
            }
        });
    if let Err(err) = spawned {
        tracing::warn!("failed to spawn font-warm thread: {err}");
        let callbacks = std::mem::take(&mut *PENDING_ON_LOADED.lock().unwrap());
        for callback in callbacks {
            callback();
        }
    }
}

pub fn fonts_ready() -> bool {
    FONT_SYSTEM.get().is_some()
}

fn with_font_system<R>(f: impl FnOnce(&mut FontSystem) -> R) -> Option<R> {
    let mut fs = FONT_SYSTEM
        .get()?
        .lock()
        .expect("font system mutex poisoned");
    Some(f(&mut fs))
}

fn fonts_available() -> bool {
    with_font_system(|fs| fs.db().faces().next().is_some()).unwrap_or(false)
}

fn family_of(name: &str) -> Family<'_> {
    match name {
        "monospace" => Family::Monospace,
        "sans-serif" => Family::SansSerif,
        "serif" => Family::Serif,
        "cursive" => Family::Cursive,
        "fantasy" => Family::Fantasy,
        _ => Family::Name(name),
    }
}

fn weight_of(weight: FontWeight) -> Weight {
    match weight {
        FontWeight::Thin => Weight::THIN,
        FontWeight::ExtraLight => Weight::EXTRA_LIGHT,
        FontWeight::Light => Weight::LIGHT,
        FontWeight::Normal => Weight::NORMAL,
        FontWeight::Medium => Weight::MEDIUM,
        FontWeight::SemiBold => Weight::SEMIBOLD,
        FontWeight::Bold => Weight::BOLD,
        FontWeight::ExtraBold => Weight::EXTRA_BOLD,
        FontWeight::Black => Weight::BLACK,
    }
}

fn shape_line(
    fs: &mut FontSystem,
    text: &str,
    font: &str,
    size: f32,
    weight: FontWeight,
) -> Buffer {
    let mut buffer = Buffer::new(fs, Metrics::new(size, size * 1.25));
    buffer.set_wrap(fs, Wrap::None);
    buffer.set_size(fs, None, Some(size * 4.0));
    let attrs = Attrs::new()
        .family(family_of(font))
        .weight(weight_of(weight));
    buffer.set_text(fs, text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(fs, false);
    buffer
}

pub fn measure(text: &str, font: &str, size: f32, weight: FontWeight) -> i32 {
    if text.is_empty() || !fonts_available() {
        return 0;
    }
    with_font_system(|fs| {
        shape_line(fs, text, font, size, weight)
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0_f32, f32::max)
            .ceil() as i32
    })
    .unwrap_or(0)
}

pub fn fit_text(
    text: &str,
    font: &str,
    size: f32,
    weight: FontWeight,
    max_width: i32,
) -> (String, i32) {
    if !fonts_available() {
        return (String::new(), 0);
    }
    let full = measure(text, font, size, weight);
    if full <= max_width {
        return (text.to_string(), full);
    }

    let ellipsis = ELLIPSIS.to_string();
    if measure(&ellipsis, font, size, weight) > max_width {
        return (String::new(), 0);
    }

    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        let candidate: String = chars[..mid].iter().collect::<String>() + &ellipsis;
        if measure(&candidate, font, size, weight) <= max_width {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let result: String = chars[..lo].iter().collect::<String>() + &ellipsis;
    let width = measure(&result, font, size, weight);
    (result, width)
}

#[allow(clippy::too_many_arguments)]
pub fn rasterize_into(
    pixels: &mut [u8],
    buf_w: i32,
    buf_h: i32,
    text: &str,
    font: &str,
    size: f32,
    weight: FontWeight,
    color: [u8; 4],
    origin_x: i32,
) {
    if text.is_empty() || !fonts_available() {
        return;
    }
    let base = Color::rgba(color[0], color[1], color[2], color[3]);
    let color_alpha = color[3] as f64 / 255.0;

    with_font_system(|fs| {
        SWASH_CACHE.with_borrow_mut(|cache| {
            let mut buffer = shape_line(fs, text, font, size, weight);
            let (ascent, descent) = buffer
                .line_layout(fs, 0)
                .and_then(|lines| lines.first())
                .map(|line| (line.max_ascent, line.max_descent))
                .unwrap_or((size * 0.8, size * 0.2));
            let baseline = ((buf_h as f32 - (ascent + descent)) / 2.0 + ascent).round() as i32;
            for run in buffer.layout_runs() {
                for glyph in run.glyphs {
                    let pg = glyph.physical((origin_x as f32, baseline as f32), 1.0);
                    cache.with_pixels(fs, pg.cache_key, base, |cx, cy, gcolor| {
                        let x = pg.x + cx;
                        let y = pg.y + cy;
                        if x < 0 || y < 0 || x >= buf_w || y >= buf_h {
                            return;
                        }
                        let a = gcolor.a() as f64 / 255.0 * color_alpha;
                        if a <= 0.0 {
                            return;
                        }
                        let idx = ((y * buf_w + x) * 4) as usize;
                        let inv = 1.0 - a;
                        pixels[idx] = (gcolor.r() as f64 * a + pixels[idx] as f64 * inv) as u8;
                        pixels[idx + 1] =
                            (gcolor.g() as f64 * a + pixels[idx + 1] as f64 * inv) as u8;
                        pixels[idx + 2] =
                            (gcolor.b() as f64 * a + pixels[idx + 2] as f64 * inv) as u8;
                        pixels[idx + 3] = (pixels[idx + 3] as f64
                            + a * 255.0 * (1.0 - pixels[idx + 3] as f64 / 255.0))
                            as u8;
                    });
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT: &str = "sans-serif";

    fn ensure_fonts() {
        let _ = FONT_SYSTEM.set(Mutex::new(FontSystem::new()));
    }

    #[test]
    fn measure_nonempty_is_positive() {
        ensure_fonts();
        if !fonts_available() {
            return;
        }
        assert!(measure("Hello", FONT, 13.0, FontWeight::Normal) > 0);
    }

    #[test]
    fn measure_empty_is_zero() {
        assert_eq!(measure("", FONT, 13.0, FontWeight::Normal), 0);
    }

    #[test]
    fn fit_text_returns_full_when_it_fits() {
        ensure_fonts();
        if !fonts_available() {
            return;
        }
        let (s, w) = fit_text("Hi", FONT, 13.0, FontWeight::Normal, 100_000);
        assert_eq!(s, "Hi");
        assert!(w > 0);
    }

    #[test]
    fn fit_text_ellipsizes_when_too_wide() {
        ensure_fonts();
        if !fonts_available() {
            return;
        }
        let long = "A very long window title that will never fit in here";
        let full = measure(long, FONT, 13.0, FontWeight::Normal);
        let max = full / 2;
        let (s, w) = fit_text(long, FONT, 13.0, FontWeight::Normal, max);
        assert!(s.ends_with('…'));
        assert!(s.chars().count() < long.chars().count());
        assert!(w <= max);
    }

    #[test]
    fn fit_text_empty_when_ellipsis_does_not_fit() {
        ensure_fonts();
        if !fonts_available() {
            return;
        }
        let (s, w) = fit_text("Title", FONT, 13.0, FontWeight::Normal, 1);
        assert_eq!(s, "");
        assert_eq!(w, 0);
    }
}
