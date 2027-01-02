use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::utils::{Logical, Point, Rectangle, Size, Transform};

use asciiwm::config::{DecorationConfig, TitleAlign, TitleBarStyle};

use crate::beat::TitleBeat;
use crate::title_glow::TitleGlow;
use crate::title_letters::{self, Letters};

pub struct WindowDecoration {
    pub title_bar: MemoryRenderBuffer,
    pub width: i32,
    pub focused: bool,
    pub close_hovered: bool,
    pub scale: i32,
    pub title: String,
    pub pinned: bool,
    pub corner_radius: i32,
    glow: Option<TitleGlow>,
    fonts_ready: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum DecorationHit {
    TitleBar,
    CloseButton,
    ResizeBorder(xdg_toplevel::ResizeEdge),
    Border(Option<xdg_toplevel::ResizeEdge>),
    Body,
    Label,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DecorationKey {
    Surface(smithay::reexports::wayland_server::backend::ObjectId),
    Suspended(crate::state::SuspendedId),
}

impl From<smithay::reexports::wayland_server::backend::ObjectId> for DecorationKey {
    fn from(id: smithay::reexports::wayland_server::backend::ObjectId) -> Self {
        DecorationKey::Surface(id)
    }
}

impl From<crate::state::SuspendedId> for DecorationKey {
    fn from(id: crate::state::SuspendedId) -> Self {
        DecorationKey::Suspended(id)
    }
}

impl WindowDecoration {
    pub fn new(width: i32, focused: bool, config: &DecorationConfig) -> Self {
        let scale = 1;
        let corner_radius = config.corner_radius;
        let (title_bar, glow) = draw_title_bar(
            width,
            focused,
            scale,
            "",
            false,
            corner_radius,
            config,
            None,
        );
        Self {
            title_bar,
            glow,
            width,
            focused,
            close_hovered: false,
            scale,
            title: String::new(),
            pinned: false,
            corner_radius,
            fonts_ready: asciiwm::text::fonts_ready(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        width: i32,
        focused: bool,
        pinned: bool,
        scale: i32,
        floor: i32,
        texture_limit: i32,
        title: &str,
        corner_radius: i32,
        config: &DecorationConfig,
    ) -> bool {
        let scale = bounded_scale(width, scale, floor, texture_limit);
        let fonts_ready = asciiwm::text::fonts_ready();
        if width == self.width
            && focused == self.focused
            && pinned == self.pinned
            && scale == self.scale
            && title == self.title
            && corner_radius == self.corner_radius
            && fonts_ready == self.fonts_ready
        {
            return false;
        }
        self.width = width;
        self.focused = focused;
        self.pinned = pinned;
        self.scale = scale;
        self.corner_radius = corner_radius;
        self.fonts_ready = fonts_ready;
        self.title.clear();
        self.title.push_str(title);
        self.redraw(config);
        true
    }

    pub fn redraw(&mut self, config: &DecorationConfig) {
        (self.title_bar, self.glow) = draw_title_bar(
            self.width,
            self.focused,
            self.scale,
            &self.title,
            self.pinned,
            self.corner_radius,
            config,
            self.glow.as_ref(),
        );
    }

    pub fn follow(
        &mut self,
        at: Point<f64, Logical>,
        zoom: f64,
        stir: f32,
        dt: f32,
        beat: Option<&TitleBeat>,
    ) -> bool {
        let Some(glow) = self.glow.as_mut() else {
            return false;
        };
        let Some(columns) = glow.follow(at, zoom, stir, dt, beat) else {
            return false;
        };
        let glow = &*glow;
        let _ = (self.title_bar.render())
            .draw(|pixels| Ok::<_, std::convert::Infallible>(vec![glow.paint(pixels, columns)]));
        true
    }

    pub fn cool(&mut self, dt: f32) -> bool {
        match self.glow.as_mut() {
            Some(glow) if !glow.is_dark() => glow.leave(),
            _ => return false,
        }
        self.follow(TitleGlow::AWAY.into(), 1.0, 0.0, dt, None)
    }

    pub fn glows_on(&self) -> bool {
        self.glow.as_ref().is_some_and(TitleGlow::is_alive)
    }
}

const CLOSE_BTN_RIGHT_PAD: i32 = 8;
const TITLE_TEXT_GAP: i32 = 6;
const PT_TO_PX: f32 = 4.0 / 3.0;
const CLOSE_BTN_STROKE: f64 = 0.05;
pub const MAX_BUFFER_EXTENT: i32 = 16384;

fn buffer_extent(logical: i32, s: i32) -> i32 {
    logical.max(1).saturating_mul(s).min(MAX_BUFFER_EXTENT)
}

pub fn bounded_scale(extent: i32, scale: i32, floor: i32, limit: i32) -> i32 {
    scale.min(limit / extent.max(1)).max(floor)
}

fn rgba_len(w: i32, h: i32) -> usize {
    usize::try_from(w)
        .ok()
        .zip(usize::try_from(h).ok())
        .and_then(|(w, h)| w.checked_mul(h)?.checked_mul(4))
        .expect("buffer sides are clamped")
}

pub fn close_button_rect(
    window_loc: Point<f64, Logical>,
    width: i32,
    bar_height: i32,
) -> Rectangle<f64, Logical> {
    let btn_size = f64::from(bar_height);
    Rectangle::new(
        Point::from((
            window_loc.x + f64::from(width) - btn_size - f64::from(CLOSE_BTN_RIGHT_PAD),
            window_loc.y - f64::from(bar_height),
        )),
        Size::from((btn_size, btn_size)),
    )
}

pub fn title_bar_contains(
    pos: Point<f64, Logical>,
    window_loc: Point<f64, Logical>,
    width: i32,
    bar_height: i32,
) -> bool {
    let x = pos.x;
    let y = pos.y;
    let bar_top = window_loc.y - bar_height as f64;
    let bar_bottom = window_loc.y;
    let bar_left = window_loc.x;
    let bar_right = bar_left + width as f64;
    x >= bar_left
        && x < bar_right
        && y >= bar_top
        && y < bar_bottom
        && !close_button_contains(pos, window_loc, width, bar_height)
}

pub fn close_button_contains(
    pos: Point<f64, Logical>,
    window_loc: Point<f64, Logical>,
    width: i32,
    bar_height: i32,
) -> bool {
    let rect = close_button_rect(window_loc, width, bar_height);
    pos.x >= rect.loc.x
        && pos.x < rect.loc.x + rect.size.w
        && pos.y >= rect.loc.y
        && pos.y < rect.loc.y + rect.size.h
}

pub fn resize_edge_at(
    pos: Point<f64, Logical>,
    window_loc: Point<f64, Logical>,
    window_size: Size<i32, Logical>,
    bar_height: i32,
    border_width: f64,
) -> Option<xdg_toplevel::ResizeEdge> {
    let left = window_loc.x - border_width;
    let right = window_loc.x + f64::from(window_size.w) + border_width;
    let top = window_loc.y - f64::from(bar_height) - border_width;
    let bottom = window_loc.y + f64::from(window_size.h) + border_width;

    if pos.x < left || pos.x >= right || pos.y < top || pos.y >= bottom {
        return None;
    }

    let inner_left = window_loc.x;
    let inner_right = window_loc.x + f64::from(window_size.w);
    let inner_top = window_loc.y - f64::from(bar_height);
    let inner_bottom = window_loc.y + f64::from(window_size.h);

    if pos.x >= inner_left && pos.x < inner_right && pos.y >= inner_top && pos.y < inner_bottom {
        return None;
    }

    let in_left = pos.x < inner_left;
    let in_right = pos.x >= inner_right;
    let in_top = pos.y < inner_top;
    let in_bottom = pos.y >= inner_bottom;
    edge_from_sides(in_left, in_right, in_top, in_bottom)
}

pub fn inner_resize_edge_at(
    pos: Point<f64, Logical>,
    window_loc: Point<f64, Logical>,
    window_size: Size<i32, Logical>,
    bar_height: i32,
    border_width: f64,
) -> Option<xdg_toplevel::ResizeEdge> {
    let frame = frame_rect(window_loc, window_size, bar_height);
    if !frame.contains(pos) {
        return None;
    }
    let bw_x = border_width.min(frame.size.w / 5.0);
    let bw_y = border_width.min(frame.size.h / 5.0);
    edge_from_sides(
        pos.x < frame.loc.x + bw_x,
        pos.x >= frame.loc.x + frame.size.w - bw_x,
        pos.y < frame.loc.y + bw_y,
        pos.y >= frame.loc.y + frame.size.h - bw_y,
    )
}

pub fn frame_rect(
    window_loc: Point<f64, Logical>,
    window_size: Size<i32, Logical>,
    bar_height: i32,
) -> Rectangle<f64, Logical> {
    Rectangle::new(
        Point::from((window_loc.x, window_loc.y - f64::from(bar_height))),
        Size::from((
            f64::from(window_size.w),
            f64::from(window_size.h + bar_height),
        )),
    )
}

pub fn frame_distance(frame: Rectangle<f64, Logical>, pos: Point<f64, Logical>) -> f64 {
    let dx = (frame.loc.x - pos.x).max(pos.x - (frame.loc.x + frame.size.w));
    let dy = (frame.loc.y - pos.y).max(pos.y - (frame.loc.y + frame.size.h));
    dx.max(dy).max(0.0)
}

fn edge_from_sides(
    in_left: bool,
    in_right: bool,
    in_top: bool,
    in_bottom: bool,
) -> Option<xdg_toplevel::ResizeEdge> {
    Some(match (in_left, in_right, in_top, in_bottom) {
        (true, _, true, _) => xdg_toplevel::ResizeEdge::TopLeft,
        (_, true, true, _) => xdg_toplevel::ResizeEdge::TopRight,
        (true, _, _, true) => xdg_toplevel::ResizeEdge::BottomLeft,
        (_, true, _, true) => xdg_toplevel::ResizeEdge::BottomRight,
        (true, _, _, _) => xdg_toplevel::ResizeEdge::Left,
        (_, true, _, _) => xdg_toplevel::ResizeEdge::Right,
        (_, _, true, _) => xdg_toplevel::ResizeEdge::Top,
        (_, _, _, true) => xdg_toplevel::ResizeEdge::Bottom,
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
fn draw_title_bar(
    width: i32,
    focused: bool,
    scale: i32,
    title: &str,
    pinned: bool,
    corner_radius: i32,
    config: &DecorationConfig,
    before: Option<&TitleGlow>,
) -> (MemoryRenderBuffer, Option<TitleGlow>) {
    let s = scale.max(1);
    let h = buffer_extent(config.title_bar_height, s);
    let w = buffer_extent(width, s);
    let bg = config.bg_color;
    let fg = config.fg_color;

    let mut pixels = vec![0u8; rgba_len(w, h)];

    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            pixels[idx..][..4].copy_from_slice(&bar_fill(x, y, w, corner_radius * s, h, bg));
        }
    }

    if config.title_bar_style == TitleBarStyle::Ascii && asciiwm::text::fonts_ready() {
        let parts = ascii_line(w, h, s, focused, title, pinned, config);
        let mut glow = TitleGlow::new((w, h), s, corner_radius, &parts, config);
        if let Some(glow) = &mut glow {
            if let Some(before) = before {
                glow.take_over(before);
            }
            glow.paint_all(&mut pixels);
        } else {
            for part in &parts {
                if let Some(letters) = &part.letters {
                    letters.paint(&mut pixels, w, part.x, part.color);
                    continue;
                }
                asciiwm::text::rasterize_into(
                    &mut pixels,
                    w,
                    h,
                    &part.text,
                    &config.font,
                    title_font_px(config, s),
                    config.font_weight,
                    part.color,
                    part.x,
                );
            }
        }
        let bar = MemoryRenderBuffer::from_slice(
            &pixels,
            Fourcc::Abgr8888,
            (w, h),
            s,
            Transform::Normal,
            None,
        );
        return (bar, glow);
    }

    let btn_size = h;
    let btn_x = w - btn_size - CLOSE_BTN_RIGHT_PAD * s;
    let margin = (btn_size as f64 * 0.37).round() as i32;
    let x0 = btn_x + margin;
    let y0 = margin;
    let x1 = btn_x + btn_size - margin;
    let y1 = h - margin;

    let line_w = btn_size as f64 * CLOSE_BTN_STROKE;
    draw_line(&mut pixels, w, x0, y0, x1, y1, fg, line_w);
    draw_line(&mut pixels, w, x0, y1, x1, y0, fg, line_w);

    let base_left_pad = CLOSE_BTN_RIGHT_PAD * s + margin;
    let left_pad = if pinned {
        let r = (h as f64 * 0.16).round().max(2.0);
        let cx = base_left_pad as f64 + r;
        let cy = h as f64 / 2.0;
        draw_filled_circle(&mut pixels, w, cx, cy, r, fg);
        base_left_pad + (2.0 * r).round() as i32 + TITLE_TEXT_GAP * s
    } else {
        base_left_pad
    };
    let right_limit = btn_x - TITLE_TEXT_GAP * s;
    let available = right_limit - left_pad;
    if available > 0 && !title.is_empty() {
        let font_px = (config.font_size as f32 * PT_TO_PX * s as f32).max(1.0);
        let (text, text_w) =
            asciiwm::text::fit_text(title, &config.font, font_px, config.font_weight, available);
        let origin_x = match config.title_align {
            TitleAlign::Left => left_pad,
            TitleAlign::Center => ((w - text_w) / 2).min(right_limit - text_w).max(left_pad),
        };
        asciiwm::text::rasterize_into(
            &mut pixels,
            w,
            h,
            &text,
            &config.font,
            font_px,
            config.font_weight,
            fg,
            origin_x,
        );
    }

    let bar = MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Abgr8888,
        (w, h),
        s,
        Transform::Normal,
        None,
    );
    (bar, None)
}

pub(crate) fn bar_fill(x: i32, y: i32, w: i32, radius: i32, h: i32, bg: [u8; 4]) -> [u8; 4] {
    let radius = f64::from(radius).min(f64::from(w) / 2.0).min(f64::from(h));
    let alpha = corner_alpha_at(x, y, w, radius);
    bg.map(|v| (f64::from(v) * alpha) as u8)
}

pub(crate) fn blend(pixel: &mut [u8], color: [u8; 4], ink: u8) {
    if ink == 0 {
        return;
    }
    let a = f32::from(ink) * f32::from(color[3]) / (255.0 * 255.0);
    for (v, c) in pixel.iter_mut().zip([color[0], color[1], color[2], 255]) {
        *v = (f32::from(c) * a + f32::from(*v) * (1.0 - a)) as u8;
    }
}

pub(crate) fn title_font_px(config: &DecorationConfig, s: i32) -> f32 {
    (config.font_size as f32 * PT_TO_PX * s as f32).max(1.0)
}

pub(crate) struct TitlePart {
    pub text: String,
    pub x: i32,
    pub color: [u8; 4],
    pub rule: bool,
    pub letters: Option<Letters>,
}

fn ascii_line(
    w: i32,
    h: i32,
    s: i32,
    focused: bool,
    title: &str,
    pinned: bool,
    config: &DecorationConfig,
) -> Vec<TitlePart> {
    let font_px = title_font_px(config, s);
    let measure =
        |text: &str| asciiwm::text::measure(text, &config.font, font_px, config.font_weight);
    let mut parts = Vec::new();
    let mut put = |text: &str, x: i32, color: [u8; 4], rule: bool| {
        parts.push(TitlePart {
            text: text.to_owned(),
            x,
            color,
            rule,
            letters: None,
        });
    };
    let fg = config.fg_color;
    let share = if focused { 0.75 } else { 0.4 };
    let faint = [fg[0], fg[1], fg[2], (f64::from(fg[3]) * share) as u8];

    let btn_x = w - h - CLOSE_BTN_RIGHT_PAD * s;
    put("[x]", btn_x + (h - measure("[x]")) / 2, fg, false);

    let dash = if focused { "=" } else { "-" };
    let step = (f64::from(measure(&dash.repeat(32))) / 32.0).max(1.0);
    let rule = |from: i32, to: i32| dash.repeat((f64::from(to - from) / step).max(0.0) as usize);
    let left = 2 * CLOSE_BTN_RIGHT_PAD * s;
    let right = btn_x;
    if right <= left {
        return parts;
    }
    let lead = format!("+{}{}", dash.repeat(2), if pinned { "[*]" } else { "" });
    let start = left + measure(&lead);
    let room = right - start - measure("[  ]") - measure(dash);
    if let Some(letters) = title_letters::write(title, room, h, s, config) {
        let side = measure("[") + measure("[  ]") / 4;
        let label_w = letters.w + 2 * side;
        let at = match config.title_align {
            TitleAlign::Left => start,
            TitleAlign::Center => ((w - label_w) / 2).min(right - label_w).max(start),
        };
        put(&(lead + &rule(start, at)), left, faint, true);
        put("[", at, fg, false);
        put("]", at + label_w - measure("]"), fg, false);
        put(&rule(at + label_w, right), at + label_w, faint, true);
        parts.push(TitlePart {
            text: String::new(),
            x: at + side,
            color: fg,
            rule: false,
            letters: Some(letters),
        });
        return parts;
    }
    let (text, text_w) = asciiwm::text::fit_text(
        title,
        &config.font,
        font_px,
        config.font_weight,
        room,
    );
    if text.is_empty() {
        put(&(lead + &rule(start, right)), left, faint, true);
        return parts;
    }
    let label_w = text_w + measure("[  ]");
    let at = match config.title_align {
        TitleAlign::Left => start,
        TitleAlign::Center => ((w - label_w) / 2).min(right - label_w).max(start),
    };
    put(&(lead + &rule(start, at)), left, faint, true);
    put(&format!("[ {text} ]"), at, fg, false);
    put(&rule(at + label_w, right), at + label_w, faint, true);
    parts
}

fn corner_alpha_at(x: i32, y: i32, w: i32, r: f64) -> f64 {
    if r <= 0.0 {
        return 1.0;
    }
    let px = x as f64 + 0.5;
    let py = y as f64 + 0.5;

    if px < r && py < r {
        let dx = r - px;
        let dy = r - py;
        let dist = (dx * dx + dy * dy).sqrt();
        let t = (dist - r + 0.5).clamp(0.0, 1.0);
        return 1.0 - t * t * (3.0 - 2.0 * t);
    }
    let right_edge = w as f64;
    if px > right_edge - r && py < r {
        let dx = px - (right_edge - r);
        let dy = r - py;
        let dist = (dx * dx + dy * dy).sqrt();
        let t = (dist - r + 0.5).clamp(0.0, 1.0);
        return 1.0 - t * t * (3.0 - 2.0 * t);
    }
    1.0
}

fn draw_filled_circle(pixels: &mut [u8], stride: i32, cx: f64, cy: f64, r: f64, color: [u8; 4]) {
    let height = pixels.len() as i32 / (stride * 4);
    let x_min = (cx - r - 1.0).floor().max(0.0) as i32;
    let x_max = (cx + r + 1.0).ceil().min(stride as f64) as i32;
    let y_min = (cy - r - 1.0).floor().max(0.0) as i32;
    let y_max = (cy + r + 1.0).ceil().min(height as f64) as i32;
    for py in y_min..y_max {
        for px in x_min..x_max {
            let dx = px as f64 + 0.5 - cx;
            let dy = py as f64 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let cov = (r + 0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let idx = ((py * stride + px) * 4) as usize;
            if idx + 3 >= pixels.len() {
                continue;
            }
            let a = (color[3] as f64 / 255.0 * cov).min(1.0);
            let inv_a = 1.0 - a;
            pixels[idx] = (color[0] as f64 * a + pixels[idx] as f64 * inv_a) as u8;
            pixels[idx + 1] = (color[1] as f64 * a + pixels[idx + 1] as f64 * inv_a) as u8;
            pixels[idx + 2] = (color[2] as f64 * a + pixels[idx + 2] as f64 * inv_a) as u8;
            pixels[idx + 3] =
                (pixels[idx + 3] as f64 + a * 255.0 * (1.0 - pixels[idx + 3] as f64 / 255.0)) as u8;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    pixels: &mut [u8],
    stride: i32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
    line_width: f64,
) {
    let pad = (line_width * 0.5 + 1.0).ceil() as i32;
    let min_x = x0.min(x1) - pad;
    let max_x = x0.max(x1) + pad;
    let min_y = y0.min(y1) - pad;
    let max_y = y0.max(y1) + pad;

    let dx = (x1 - x0) as f64;
    let dy = (y1 - y0) as f64;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.001 {
        return;
    }

    for py in min_y..=max_y {
        for px in min_x..=max_x {
            let t = ((px as f64 - x0 as f64) * dx + (py as f64 - y0 as f64) * dy) / (len * len);
            let t = t.clamp(0.0, 1.0);
            let proj_x = x0 as f64 + t * dx;
            let proj_y = y0 as f64 + t * dy;
            let dist = ((px as f64 - proj_x).powi(2) + (py as f64 - proj_y).powi(2)).sqrt();
            let aa = (1.0 - (dist - line_width * 0.5).max(0.0) / 0.8).clamp(0.0, 1.0);
            if aa > 0.0 {
                let idx = ((py * stride + px) * 4) as usize;
                if idx + 3 < pixels.len() {
                    let a = (color[3] as f64 / 255.0 * aa).min(1.0);
                    let inv_a = 1.0 - a;
                    pixels[idx] = (color[0] as f64 * a + pixels[idx] as f64 * inv_a) as u8;
                    pixels[idx + 1] = (color[1] as f64 * a + pixels[idx + 1] as f64 * inv_a) as u8;
                    pixels[idx + 2] = (color[2] as f64 * a + pixels[idx + 2] as f64 * inv_a) as u8;
                    pixels[idx + 3] = (pixels[idx + 3] as f64
                        + a * 255.0 * (1.0 - pixels[idx + 3] as f64 / 255.0))
                        as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xdg_toplevel::ResizeEdge;

    fn loc(x: i32, y: i32) -> Point<f64, Logical> {
        Point::from((f64::from(x), f64::from(y)))
    }
    fn pt(x: f64, y: f64) -> Point<f64, Logical> {
        Point::from((x, y))
    }
    fn sz(w: i32, h: i32) -> Size<i32, Logical> {
        Size::from((w, h))
    }

    const PAD: i32 = CLOSE_BTN_RIGHT_PAD;

    fn pixel_at(buf: &mut MemoryRenderBuffer, x: i32, y: i32, stride_px: i32) -> [u8; 4] {
        let mut out = [0u8; 4];
        buf.render()
            .draw(|pixels| {
                let idx = ((y * stride_px + x) * 4) as usize;
                out.copy_from_slice(&pixels[idx..idx + 4]);
                Ok::<_, std::convert::Infallible>(Vec::new())
            })
            .unwrap();
        out
    }

    fn byte_len(buf: &mut MemoryRenderBuffer) -> usize {
        let mut len = 0;
        buf.render()
            .draw(|pixels| {
                len = pixels.len();
                Ok::<_, std::convert::Infallible>(Vec::new())
            })
            .unwrap();
        len
    }

    #[test]
    fn title_bar_for_a_window_past_the_buffer_cap_stays_within_it() {
        let config = DecorationConfig::default();
        let s = 2;
        let mut bar = draw_title_bar(30_000_000, true, s, "title", false, 8, &config, None).0;
        let h = (config.title_bar_height * s) as usize;
        assert_eq!(byte_len(&mut bar), MAX_BUFFER_EXTENT as usize * h * 4);
    }

    #[test]
    fn title_bar_with_zero_corner_radius_has_opaque_top_left_pixel() {
        let config = DecorationConfig::default();
        let mut bar = draw_title_bar(200, true, 1, "", false, 0, &config, None).0;
        assert_eq!(pixel_at(&mut bar, 0, 0, 200)[3], config.bg_color[3]);
    }

    #[test]
    fn title_bar_with_rounded_corners_has_transparent_top_left_pixel() {
        let config = DecorationConfig::default();
        let mut bar = draw_title_bar(200, true, 1, "", false, 16, &config, None).0;
        assert_eq!(pixel_at(&mut bar, 0, 0, 200)[3], 0);
    }

    #[test]
    fn decoration_update_rebuilds_when_only_corner_radius_changes() {
        let config = DecorationConfig::default();
        let mut deco = WindowDecoration::new(200, true, &config);
        deco.update(
            200,
            true,
            false,
            1,
            1,
            MAX_BUFFER_EXTENT,
            "",
            config.corner_radius,
            &config,
        );
        assert!(!deco.update(
            200,
            true,
            false,
            1,
            1,
            MAX_BUFFER_EXTENT,
            "",
            config.corner_radius,
            &config
        ));
        assert!(deco.update(200, true, false, 1, 1, MAX_BUFFER_EXTENT, "", 0, &config));
        assert_eq!(deco.corner_radius, 0);
    }

    #[test]
    fn a_title_bar_too_wide_for_its_scale_is_drawn_at_the_largest_that_fits() {
        let (loaded, scanned) = std::sync::mpsc::channel();
        asciiwm::text::warm_fonts(move || {
            let _ = loaded.send(());
        });
        scanned
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the font scan finishes");
        let config = DecorationConfig::default();
        let mut deco = WindowDecoration::new(5000, true, &config);
        deco.update(5000, true, false, 4, 1, MAX_BUFFER_EXTENT, "", 8, &config);
        let redrawn = deco.update(5000, true, false, 4, 1, MAX_BUFFER_EXTENT, "", 8, &config);

        let h = (config.title_bar_height * 3) as usize;
        assert_eq!(
            (deco.scale, byte_len(&mut deco.title_bar), redrawn),
            (3, 5000 * 3 * h * 4, false)
        );
    }

    #[test]
    fn a_bar_is_bounded_to_the_largest_scale_that_fits_the_limit_and_never_below_the_floor() {
        let at = |width, floor, limit| bounded_scale(width, 4, floor, limit);
        assert_eq!(
            [
                at(2000, 1, 8192),
                at(3000, 1, 8192),
                at(5000, 1, 8192),
                at(5000, 2, 8192),
                at(2000, 1, 16384),
            ],
            [4, 2, 1, 2, 4]
        );
    }

    #[test]
    fn a_title_bar_too_wide_at_its_floor_is_drawn_clamped_at_the_floor() {
        let config = DecorationConfig::default();
        let mut deco = WindowDecoration::new(20_000, true, &config);
        deco.update(20_000, true, false, 4, 2, MAX_BUFFER_EXTENT, "", 8, &config);

        let h = (config.title_bar_height * 2) as usize;
        assert_eq!(
            (deco.scale, byte_len(&mut deco.title_bar)),
            (2, MAX_BUFFER_EXTENT as usize * h * 4)
        );
    }

    #[test]
    fn close_button_rect_dimensions_are_bar_height_by_bar_height() {
        let r = close_button_rect(loc(0, 100), 400, 25);
        assert_eq!(r.size.w, 25.0);
        assert_eq!(r.size.h, 25.0);
    }

    #[test]
    fn close_button_rect_top_is_bar_height_above_window_loc() {
        let r = close_button_rect(loc(0, 100), 400, 25);
        assert_eq!(r.loc.y, f64::from(100 - 25));
    }

    #[test]
    fn close_button_rect_right_edge_is_width_minus_pad_from_window_left() {
        let r = close_button_rect(loc(50, 200), 400, 25);
        assert_eq!(r.loc.x + r.size.w, f64::from(50 + 400 - PAD));
    }

    #[test]
    fn close_button_rect_works_with_negative_canvas_coords() {
        let r = close_button_rect(loc(-300, -100), 200, 25);
        assert_eq!(r.size.w, 25.0);
        assert_eq!(r.size.h, 25.0);
        assert_eq!(r.loc.y, f64::from(-100 - 25));
        assert_eq!(r.loc.x + r.size.w, f64::from(-300 + 200 - PAD));
    }

    #[test]
    fn title_bar_contains_point_in_bar_body_returns_true() {
        assert!(title_bar_contains(pt(100.0, 80.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn title_bar_contains_point_in_close_button_area_returns_false() {
        assert!(!title_bar_contains(pt(370.0, 80.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn title_bar_contains_point_above_bar_returns_false() {
        assert!(!title_bar_contains(pt(100.0, 74.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn title_bar_contains_point_at_bar_top_boundary_returns_true() {
        assert!(title_bar_contains(pt(100.0, 75.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn title_bar_contains_point_at_bar_bottom_boundary_returns_false() {
        assert!(!title_bar_contains(pt(100.0, 100.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn title_bar_contains_point_left_of_window_returns_false() {
        assert!(!title_bar_contains(pt(-1.0, 80.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn title_bar_contains_at_left_boundary_returns_true() {
        assert!(title_bar_contains(pt(0.0, 80.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn title_bar_contains_point_at_bar_right_edge_returns_false() {
        assert!(!title_bar_contains(pt(400.0, 80.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn title_bar_contains_point_in_right_pad_strip_returns_true() {
        let strip = 400.0 - PAD as f64 / 2.0;
        assert!(title_bar_contains(pt(strip, 80.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn close_button_contains_point_inside_returns_true() {
        assert!(close_button_contains(pt(370.0, 80.0), loc(0, 100), 400, 25));
    }

    #[test]
    fn close_button_contains_point_in_bar_body_returns_false() {
        assert!(!close_button_contains(
            pt(100.0, 80.0),
            loc(0, 100),
            400,
            25
        ));
    }

    #[test]
    fn close_button_contains_point_above_bar_returns_false() {
        assert!(!close_button_contains(
            pt(370.0, 74.0),
            loc(0, 100),
            400,
            25
        ));
    }

    #[test]
    fn close_button_contains_point_below_bar_returns_false() {
        assert!(!close_button_contains(
            pt(370.0, 100.0),
            loc(0, 100),
            400,
            25
        ));
    }

    #[test]
    fn title_bar_and_close_button_cover_disjoint_regions() {
        let in_close = pt(370.0, 80.0);
        assert!(close_button_contains(in_close, loc(0, 100), 400, 25));
        assert!(!title_bar_contains(in_close, loc(0, 100), 400, 25));

        let in_body = pt(100.0, 80.0);
        assert!(title_bar_contains(in_body, loc(0, 100), 400, 25));
        assert!(!close_button_contains(in_body, loc(0, 100), 400, 25));
    }

    fn edge_at(px: f64, py: f64) -> Option<ResizeEdge> {
        resize_edge_at(pt(px, py), loc(100, 200), sz(300, 400), 25, 8.0)
    }

    #[test]
    fn resize_edge_inside_window_body_returns_none() {
        assert_eq!(edge_at(200.0, 300.0), None);
    }

    #[test]
    fn resize_edge_inside_title_bar_returns_none() {
        assert_eq!(edge_at(200.0, 185.0), None);
    }

    #[test]
    fn resize_edge_outside_outer_bbox_returns_none() {
        assert_eq!(edge_at(200.0, 100.0), None);
        assert_eq!(edge_at(500.0, 300.0), None);
    }

    #[test]
    fn resize_edge_top_border_above_title_bar_returns_top() {
        assert_eq!(edge_at(200.0, 170.0), Some(ResizeEdge::Top));
    }

    #[test]
    fn resize_edge_bottom_border_returns_bottom() {
        assert_eq!(edge_at(200.0, 603.0), Some(ResizeEdge::Bottom));
    }

    #[test]
    fn resize_edge_left_border_returns_left() {
        assert_eq!(edge_at(95.0, 300.0), Some(ResizeEdge::Left));
    }

    #[test]
    fn resize_edge_right_border_returns_right() {
        assert_eq!(edge_at(403.0, 300.0), Some(ResizeEdge::Right));
    }

    #[test]
    fn resize_edge_top_left_corner_returns_top_left() {
        assert_eq!(edge_at(95.0, 170.0), Some(ResizeEdge::TopLeft));
    }

    #[test]
    fn resize_edge_top_right_corner_returns_top_right() {
        assert_eq!(edge_at(403.0, 170.0), Some(ResizeEdge::TopRight));
    }

    #[test]
    fn resize_edge_bottom_left_corner_returns_bottom_left() {
        assert_eq!(edge_at(95.0, 603.0), Some(ResizeEdge::BottomLeft));
    }

    #[test]
    fn resize_edge_bottom_right_corner_returns_bottom_right() {
        assert_eq!(edge_at(403.0, 603.0), Some(ResizeEdge::BottomRight));
    }
}
