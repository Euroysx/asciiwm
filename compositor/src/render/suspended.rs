use std::collections::HashMap;
use std::rc::Rc;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale, Size, Transform};

use asciiwm::canvas::{CanvasLoc, CanvasRect};
use asciiwm::config::DecorationConfig;

use crate::decorations::{DecorationKey, WindowDecoration, bounded_scale};
use crate::render::PixelSnapRescaleElement;
use crate::render::chrome::{
    DrawnChrome, WindowChrome, barred_inner, push_border_and_shadow, push_chrome, push_fill,
    push_title_bar,
};
use crate::render::elements::OutputRenderElements;
use crate::render::renderer::AsciiRenderer;
use crate::state::{RenderCache, SuspendedWindow};

const PT_TO_PX: f32 = 4.0 / 3.0;
const LABEL_SIDE_PAD: i32 = 24;
const RELAUNCH_LINE_SIZE: f32 = 0.75;
const RELAUNCH_LINE_ALPHA: f32 = 0.6;

pub(crate) fn launching_label(name: &str) -> String {
    format!("{name} launching…")
}

fn relaunch_line_text(s: &SuspendedWindow) -> Option<String> {
    let command = s.relaunch_command.borrow();
    let command = command.as_ref()?;
    Some(
        command
            .label()
            .map_or_else(|| command.argv().join(" "), String::from),
    )
}

fn buffer_h(font_px: f32) -> i32 {
    (font_px * 1.5).ceil() as i32
}

fn text_line(
    text: &str,
    text_w: i32,
    font_px: f32,
    color: [u8; 4],
    scale: i32,
    config: &DecorationConfig,
) -> (MemoryRenderBuffer, Size<i32, Logical>) {
    let buf_w = text_w;
    let buf_h = buffer_h(font_px);
    let mut pixels = vec![0u8; (buf_w * buf_h * 4) as usize];
    asciiwm::text::rasterize_into(
        &mut pixels,
        buf_w,
        buf_h,
        text,
        &config.font,
        font_px,
        config.font_weight,
        color,
        0,
    );
    let buffer = MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Abgr8888,
        (buf_w, buf_h),
        scale,
        Transform::Normal,
        None,
    );
    let size = Size::from(((buf_w / scale).max(1), (buf_h / scale).max(1)));
    (buffer, size)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn ensure_label(
    s: &SuspendedWindow,
    body: Size<i32, Logical>,
    scale: i32,
    floor: i32,
    texture_limit: i32,
    launching: bool,
    fonts_ready: bool,
    config: &DecorationConfig,
) {
    let scale = bounded_scale(
        (body.w - 2 * LABEL_SIDE_PAD).max(1),
        scale,
        floor,
        texture_limit,
    );
    let key = (body.w, body.h, scale, launching, fonts_ready);
    let line_text = relaunch_line_text(s);
    {
        let chrome = s.chrome.borrow();
        if chrome.label_key == Some(key) && chrome.relaunch_line_key == line_text {
            return;
        }
    }

    let text = if launching {
        launching_label(&s.identity.display_name)
    } else {
        s.identity.display_name.clone()
    };
    let font_px = (config.font_size as f32 * PT_TO_PX * scale as f32).max(1.0);
    let avail = (body.w - 2 * LABEL_SIDE_PAD).max(1) * scale;
    let (fitted, text_w) =
        asciiwm::text::fit_text(&text, &config.font, font_px, config.font_weight, avail);

    let mut chrome = s.chrome.borrow_mut();
    chrome.relaunch_line = None;
    chrome.relaunch_line_rect = None;
    chrome.relaunch_line_key = line_text.clone();
    if fitted.is_empty() || text_w <= 0 {
        chrome.label = None;
        chrome.label_rect = None;
        chrome.label_key = Some(key);
        return;
    }

    let (label, name) = text_line(&fitted, text_w, font_px, config.fg_color, scale, config);
    chrome.label = Some(label);
    let free_h = body.h - config.title_bar_height - name.h;
    let mut name_y = free_h / 2;

    let line_px = font_px * RELAUNCH_LINE_SIZE;
    let line_h = (buffer_h(line_px) / scale).max(1);
    let line = line_text
        .filter(|_| free_h - line_h >= 0)
        .map(|text| {
            let text: String = text
                .chars()
                .take(avail as usize)
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            asciiwm::text::fit_text(&text, &config.font, line_px, config.font_weight, avail)
        })
        .filter(|(fitted, w)| !fitted.is_empty() && *w > 0);
    if let Some((fitted, w)) = line {
        let [r, g, b, a] = config.fg_color;
        let color = [r, g, b, (a as f32 * RELAUNCH_LINE_ALPHA).round() as u8];
        let (buffer, size) = text_line(&fitted, w, line_px, color, scale, config);
        name_y = (free_h - size.h) / 2;
        chrome.relaunch_line = Some(buffer);
        chrome.relaunch_line_rect = Some(Rectangle::new(
            Point::from(((body.w - size.w) / 2, name_y + name.h)),
            size,
        ));
    }

    chrome.label_rect = Some(Rectangle::new(
        Point::from(((body.w - name.w) / 2, name_y)),
        name,
    ));
    chrome.label_key = Some(key);
}

pub(super) fn cull_rect(
    config: &DecorationConfig,
    s: &SuspendedWindow,
    loc: CanvasLoc,
) -> Rectangle<f64, Logical> {
    let reach = DrawnChrome {
        shadow: true,
        ..WindowChrome::stand_in(config, s.id).frame()
    };
    reach.reach_around(
        CanvasRect::new(loc, s.size.get()).to_f64(),
        config.title_bar_height,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_suspended_element<R: AsciiRenderer>(
    renderer: &mut R,
    s: &Rc<SuspendedWindow>,
    render_loc: Point<f64, Logical>,
    focused: bool,
    launching: bool,
    alpha: f32,
    animation: Option<super::WindowRenderAnimation>,
    config: &DecorationConfig,
    canvas_scale: i32,
    plain_scale: i32,
    texture_limit: i32,
    decorations: &mut HashMap<DecorationKey, WindowDecoration>,
    render: &mut RenderCache,
    zoom: f64,
    scale: Scale<f64>,
    target: &mut Vec<OutputRenderElements<R>>,
) {
    let start = target.len();
    let size = s.size.get();
    let stand_in = WindowChrome::stand_in(config, s.id);

    let loc_phys: Point<i32, Physical> = render_loc.to_physical_precise_round(scale);
    let elem_alpha = (alpha < 1.0).then_some(alpha);

    ensure_label(
        s,
        size,
        canvas_scale,
        plain_scale,
        texture_limit,
        launching,
        asciiwm::text::fonts_ready(),
        config,
    );
    {
        let chrome = s.chrome.borrow();
        let lines = [
            (chrome.label.as_ref(), chrome.label_rect),
            (chrome.relaunch_line.as_ref(), chrome.relaunch_line_rect),
        ];
        for (buf, rect) in lines {
            let (Some(buf), Some(rect)) = (buf, rect) else {
                continue;
            };
            let label_x = render_loc.x + rect.loc.x as f64;
            let label_y = render_loc.y + rect.loc.y as f64;
            let label_phys: Point<f64, Physical> =
                Point::from((label_x * scale.x, label_y * scale.y));
            if let Ok(elem) = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                label_phys,
                buf,
                elem_alpha,
                None,
                None,
                Kind::Unspecified,
            ) {
                push_chrome(
                    target,
                    PixelSnapRescaleElement::from_element(
                        elem,
                        Point::<i32, Physical>::from((0, 0)),
                        zoom,
                    ),
                    animation,
                );
            }
        }
    }

    if let Some(shader) = render.fill_shader.as_ref() {
        push_fill(
            target,
            &mut s.chrome.borrow_mut().body,
            shader,
            render_loc,
            size,
            stand_in.content_clip().unwrap_or_default(),
            config.bg_color,
            alpha as f64,
            scale,
            zoom,
            animation,
        );
    }

    let deco = decorations
        .entry(stand_in.key().clone())
        .or_insert_with(|| WindowDecoration::new(size.w, focused, config));
    deco.update(
        size.w,
        focused,
        false,
        canvas_scale,
        plain_scale,
        texture_limit,
        "",
        stand_in.drawn().corner_radius,
        config,
    );
    push_title_bar(
        target,
        renderer,
        &deco.title_bar,
        loc_phys,
        size.w,
        stand_in.bar(),
        alpha as f64,
        scale,
        zoom,
        animation,
    );

    push_border_and_shadow(
        target,
        render,
        stand_in.key().clone(),
        barred_inner(render_loc, size, stand_in.bar(), scale),
        &stand_in.border_and_shadow(focused),
        alpha as f64,
        scale,
        zoom,
        animation,
    );
    super::nudge_run(
        &mut target[start..],
        super::zoom_pixel_offset(render_loc, scale, zoom),
    );
}
