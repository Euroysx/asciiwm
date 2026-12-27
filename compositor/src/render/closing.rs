use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::element::texture::{TextureBuffer, TextureRenderElement};
use smithay::backend::renderer::element::{Element as _, Kind, RenderElement};
use smithay::backend::renderer::gles::{
    GlesPixelProgram, GlesRenderer, GlesTexture, Uniform, UniformValue,
};
use smithay::backend::renderer::utils::{RendererSurfaceStateUserData, import_surface};
use smithay::backend::renderer::{Bind as _, Color32F, Frame as _, Offscreen, Renderer as _};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale, Size, Transform};
use smithay::wayland::compositor::{TraversalAction, with_surface_tree_downward};

use asciiwm::canvas::{CanvasLoc, round_loc_and_size};
use asciiwm::config::AsciiInk;
use asciiwm::stage::ElementId;

use crate::state::SuspendedWindow;

use super::bridge::GlesBridge;
use super::renderer::AsciiRenderer;
use super::shaders::ClipProgram;
use super::{
    OutputRenderElements, TrimmedElement, WindowRenderAnimation, WindowTransformElement,
    painted_rect, shaders,
};

const DONE_EPSILON: f64 = 0.01;

fn fade_out_alpha(progress: f64) -> f32 {
    let p = progress.clamp(0.0, 1.0);
    (1.0 - p * p) as f32
}

fn crossfade_out_alpha(progress: f64, grew: bool) -> f32 {
    if !grew {
        return fade_out_alpha(progress);
    }
    let remaining = 1.0 - progress.clamp(0.0, 1.0);
    (remaining * remaining) as f32
}

fn leg_grew(old: Size<i32, Logical>, new: Size<i32, Logical>) -> bool {
    let area = |s: Size<i32, Logical>| s.w as i64 * s.h as i64;
    area(new) > area(old)
}

struct BakedSurface {
    buffer: TextureBuffer<GlesTexture>,
    location: Point<f64, Logical>,
    src: Rectangle<f64, Logical>,
    dst: Size<i32, Logical>,
}

pub(crate) struct ClosePixels {
    surfaces: Vec<BakedSurface>,
    bounds: Rectangle<f64, Logical>,
    pub geometry: Rectangle<i32, Logical>,
    pub captured_at: Instant,
}

pub(crate) const MAX_CLOSE_PIXEL_AGE: Duration = Duration::from_secs(1);

pub(crate) fn close_pixels_fresh(captured_at: Instant, now: Instant) -> bool {
    now.saturating_duration_since(captured_at) <= MAX_CLOSE_PIXEL_AGE
}

pub(crate) fn capture_close_pixels(
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    geometry: Rectangle<i32, Logical>,
    now: Instant,
) -> Option<ClosePixels> {
    let mut surfaces: Vec<BakedSurface> = Vec::new();
    with_surface_tree_downward(
        surface,
        Point::<f64, Logical>::from((0.0, 0.0)),
        |_, states, location| {
            let mut location = *location;
            let Some(data) = states.data_map.get::<RendererSurfaceStateUserData>() else {
                return TraversalAction::SkipChildren;
            };
            let view = data.lock().unwrap().view();
            match view {
                Some(view) => {
                    location += view.offset.to_f64();
                    TraversalAction::DoChildren(location)
                }
                None => TraversalAction::SkipChildren,
            }
        },
        |_, states, location| {
            let mut location = *location;
            let Some(data) = states.data_map.get::<RendererSurfaceStateUserData>() else {
                return;
            };
            let Some(view) = data.lock().unwrap().view() else {
                return;
            };
            location += view.offset.to_f64();
            if import_surface(renderer, states).is_err() {
                return;
            }
            let data = data.lock().unwrap();
            let Some(texture) = data.texture(renderer.context_id()) else {
                return;
            };
            let buffer = TextureBuffer::from_texture(
                renderer,
                texture.clone(),
                data.buffer_scale(),
                data.buffer_transform(),
                None,
            );
            surfaces.push(BakedSurface {
                buffer,
                location,
                src: view.src,
                dst: view.dst,
            });
        },
        |_, _, _| true,
    );
    if surfaces.is_empty() {
        return None;
    }
    let bounds = surfaces
        .iter()
        .map(|s| Rectangle::new(s.location, s.dst.to_f64()))
        .reduce(|a, b| a.merge(b))
        .filter(|b| b.size.w > 0.0 && b.size.h > 0.0)?;
    Some(ClosePixels {
        surfaces,
        bounds,
        geometry,
        captured_at: now,
    })
}

#[cfg(test)]
impl ClosePixels {
    pub(crate) fn empty(geometry: Rectangle<i32, Logical>) -> Self {
        ClosePixels {
            surfaces: Vec::new(),
            bounds: Rectangle::from_size(geometry.size.to_f64()),
            geometry,
            captured_at: Instant::now(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BakeChrome {
    pub bare: bool,
    pub corner_radius: [f32; 4],
    pub ink: Option<AsciiInk>,
}

pub(crate) struct ResizeCapture {
    pub pixels: ClosePixels,
    pub chrome: BakeChrome,
    generation: u64,
}

#[derive(Default)]
pub(crate) struct ResizeCaptures(HashMap<ElementId, ResizeCapture>);

impl ResizeCaptures {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn stash(
        &mut self,
        id: ElementId,
        pixels: ClosePixels,
        chrome: BakeChrome,
        generation: u64,
    ) {
        self.0.insert(
            id,
            ResizeCapture {
                pixels,
                chrome,
                generation,
            },
        );
    }

    pub fn drop_for(&mut self, id: ElementId) {
        self.0.remove(&id);
    }

    pub fn retain_ids(&mut self, mut resolves: impl FnMut(ElementId) -> bool) {
        self.0.retain(|id, _| resolves(*id));
    }

    pub fn take_for(&mut self, id: ElementId, generation: u64) -> Option<ResizeCapture> {
        self.0.remove(&id).filter(|c| c.generation == generation)
    }
}

pub(crate) struct ResizeCrossfade {
    buffer: TextureBuffer<GlesTexture>,
    texels: Size<i32, Physical>,
    grew: bool,
    progress: f64,
}

#[cfg(test)]
impl ResizeCrossfade {
    pub(crate) fn texels(&self) -> Size<i32, Physical> {
        self.texels
    }
}

impl ResizeCrossfade {
    pub fn tick(&mut self, frame_factor: f64) {
        self.progress += (1.0 - self.progress) * frame_factor;
    }

    pub fn is_done(&self) -> bool {
        1.0 - self.progress <= DONE_EPSILON
    }

    pub fn render_element<R: AsciiRenderer>(
        &self,
        loc: Point<f64, Physical>,
        size: Size<i32, Logical>,
        animation: Option<WindowRenderAnimation>,
        opacity: f64,
    ) -> OutputRenderElements<R> {
        let texture = TextureRenderElement::from_texture_buffer(
            loc,
            &self.buffer,
            Some(crossfade_out_alpha(self.progress, self.grew) * opacity as f32),
            Some(super::texel_src(self.texels)),
            Some(size),
            Kind::Unspecified,
        );
        let (origin, offset, scale) = match animation {
            Some(a) => (a.origin, a.offset, a.scale),
            None => (Point::default(), Point::default(), Scale::from(1.0)),
        };
        OutputRenderElements::ClosingWindow(WindowTransformElement::new(
            GlesBridge(texture),
            origin,
            offset,
            scale,
        ))
    }
}

pub(crate) fn resize_crossfade(
    renderer: &mut GlesRenderer,
    pixels: &ClosePixels,
    new_size: Size<i32, Logical>,
    flatten_scale: f64,
    corner_clip: Option<&ClipProgram>,
    chrome: BakeChrome,
) -> Option<ResizeCrossfade> {
    let flatten_scale = flatten_scale.max(1.0);
    let geometry = pixels.geometry.to_f64();
    let clip = (!chrome.bare).then_some(corner_clip).flatten();
    let (buffer, texels) = match clip {
        None => {
            let max = max_texture_size(renderer).unwrap_or(i32::MAX);
            bake_content(renderer, pixels, geometry, flatten_scale, max)?
        }
        Some(clip) => {
            let chrome = CloseChrome {
                geometry,
                corner_radius: chrome.corner_radius,
                corner_clip: Some(clip),
                border_shader: None,
                border_width: 0,
                border_color: [0; 4],
                focused: false,
                shadow_shader: None,
                bar: None,
            };
            let (buffer, _bounds, texels) = flatten(
                renderer,
                pixels,
                Point::default() - geometry.loc,
                flatten_scale,
                Some(&chrome),
            )?;
            (buffer, texels)
        }
    };
    Some(ResizeCrossfade {
        buffer,
        texels,
        grew: leg_grew(pixels.geometry.size, new_size),
        progress: 0.0,
    })
}

pub(crate) struct ClosingSnapshot {
    buffer: TextureBuffer<GlesTexture>,
    texels: Size<i32, Physical>,
    canvas_rect: Rectangle<f64, Logical>,
    pinned: Option<(String, Rectangle<f64, Logical>)>,
    alpha_only: bool,
    scale_amplitude: f64,
    progress: f64,
}

impl ClosingSnapshot {
    pub fn tick(&mut self, frame_factor: f64) {
        self.progress += (1.0 - self.progress) * frame_factor;
    }

    pub fn is_done(&self) -> bool {
        1.0 - self.progress <= DONE_EPSILON
    }

    pub fn canvas_rect(&self) -> Rectangle<f64, Logical> {
        self.canvas_rect
    }

    pub fn pinned_output(&self) -> Option<&str> {
        self.pinned.as_ref().map(|(o, _)| o.as_str())
    }
}

pub(crate) struct CloseChrome<'a> {
    pub geometry: Rectangle<f64, Logical>,
    pub corner_radius: [f32; 4],
    pub corner_clip: Option<&'a ClipProgram>,
    pub border_shader: Option<&'a GlesPixelProgram>,
    pub border_width: i32,
    pub border_color: [u8; 4],
    pub focused: bool,
    pub shadow_shader: Option<&'a GlesPixelProgram>,
    pub bar: Option<(&'a MemoryRenderBuffer, i32)>,
}

fn bake_draw(
    frame: &mut smithay::backend::renderer::gles::GlesFrame<'_, '_>,
    element: &dyn RenderElement<GlesRenderer>,
    scale: Scale<f64>,
    target: Rectangle<i32, Physical>,
) {
    let src = element.src();
    let mut dst = element.geometry(scale);
    dst.loc -= target.loc;
    let Some(mut local) = Rectangle::from_size(target.size).intersection(dst) else {
        return;
    };
    local.loc -= dst.loc;
    let cache = UserDataMap::new();
    let _ = element.draw(frame, src, dst, &[local], &[], Some(&cache));
}

type Baked = (
    TextureBuffer<GlesTexture>,
    Rectangle<f64, Logical>,
    Size<i32, Physical>,
);

fn phys_size_of(bounds: Rectangle<f64, Logical>, flatten_scale: f64) -> Size<i32, Physical> {
    Size::from((
        (bounds.size.w * flatten_scale).ceil() as i32,
        (bounds.size.h * flatten_scale).ceil() as i32,
    ))
}

pub(crate) fn max_texture_size(renderer: &mut GlesRenderer) -> Option<i32> {
    use smithay::backend::renderer::gles::ffi;
    renderer
        .with_context(|gl| unsafe {
            let mut size = 0;
            gl.GetIntegerv(ffi::MAX_TEXTURE_SIZE, &mut size);
            size
        })
        .ok()
        .filter(|&size| size > 0)
}

fn fitting_scale(size: Size<f64, Logical>, flatten_scale: f64, max: i32) -> f64 {
    let side = size.w.max(size.h);
    let max = f64::from(max);
    if (side * flatten_scale).ceil() <= max {
        return flatten_scale;
    }
    let mut fitted = max / side;
    while (side * fitted).ceil() > max {
        fitted = fitted.next_down();
    }
    fitted
}

fn bake_content(
    renderer: &mut GlesRenderer,
    pixels: &ClosePixels,
    bounds: Rectangle<f64, Logical>,
    flatten_scale: f64,
    max_texture: i32,
) -> Option<(TextureBuffer<GlesTexture>, Size<i32, Physical>)> {
    let flatten_scale = fitting_scale(bounds.size, flatten_scale, max_texture);
    let scale = Scale::from(flatten_scale);
    let phys_size = phys_size_of(bounds, flatten_scale);
    if phys_size.w <= 0 || phys_size.h <= 0 {
        return None;
    }
    let buffer_size = phys_size.to_logical(1).to_buffer(1, Transform::Normal);
    let mut texture =
        Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buffer_size).ok()?;
    {
        let mut target = renderer.bind(&mut texture).ok()?;
        let mut frame = renderer
            .render(&mut target, phys_size, Transform::Normal)
            .ok()?;
        let _ = frame.clear(Color32F::TRANSPARENT, &[Rectangle::from_size(phys_size)]);
        for surface in pixels.surfaces.iter().rev() {
            let loc = surface.location - bounds.loc;
            let element = TextureRenderElement::from_texture_buffer(
                Point::<f64, Physical>::from((loc.x * flatten_scale, loc.y * flatten_scale)),
                &surface.buffer,
                None,
                Some(surface.src),
                Some(surface.dst),
                Kind::Unspecified,
            );
            bake_draw(&mut frame, &element, scale, Rectangle::from_size(phys_size));
        }
        if let Err(e) = frame.finish() {
            tracing::debug!("close snapshot dropped: baking its content failed: {e:?}");
            return None;
        }
    }
    let buffer = TextureBuffer::from_texture(renderer, texture, 1, Transform::Normal, None);
    Some((buffer, phys_size))
}

fn flatten(
    renderer: &mut GlesRenderer,
    pixels: &ClosePixels,
    origin: Point<f64, Logical>,
    flatten_scale: f64,
    chrome: Option<&CloseChrome<'_>>,
) -> Option<Baked> {
    let max = max_texture_size(renderer).unwrap_or(i32::MAX);
    let Some(chrome) = chrome else {
        let (buffer, texels) = bake_content(renderer, pixels, pixels.bounds, flatten_scale, max)?;
        return Some((buffer, pixels.bounds, texels));
    };

    let content_rect = Rectangle::new(origin + chrome.geometry.loc, chrome.geometry.size);
    let content_size = content_rect.size.to_i32_round();
    let chrome_at = |scale: Scale<f64>| {
        let body = match chrome.bar {
            Some((_, bar_height)) => {
                super::chrome::barred_inner(content_rect.loc, content_size, bar_height, scale)
            }
            None => content_rect,
        };
        let shadow_element = chrome.shadow_shader.map(|shader| {
            shaders::bake_shadow_element(
                shader,
                body,
                chrome.border_width,
                chrome.corner_radius[2],
                scale,
            )
        });
        let border_element = chrome.border_shader.and_then(|shader| {
            shaders::bake_border_element(
                shader,
                body,
                chrome.corner_radius[2],
                chrome.border_width,
                chrome.border_color,
                chrome.focused,
                scale,
            )
        });
        let mut bounds = body;
        if let Some((_, area)) = shadow_element {
            bounds = bounds.merge(area.to_f64());
        }
        if let Some((_, area)) = border_element {
            bounds = bounds.merge(area.to_f64());
        }
        (
            shadow_element,
            border_element,
            bounds.to_i32_up::<i32>().to_f64(),
        )
    };
    let mut flatten_scale = flatten_scale;
    let (shadow_element, border_element, bounds) = loop {
        let parts = chrome_at(Scale::from(flatten_scale));
        let fitted = fitting_scale(parts.2.size, flatten_scale, max);
        if fitted == flatten_scale {
            break parts;
        }
        flatten_scale = fitted;
    };
    let scale = Scale::from(flatten_scale);

    let (content_buffer, content_phys) =
        bake_content(renderer, pixels, chrome.geometry, flatten_scale, max)?;

    let bake_rect = super::elements::corner_round_rect(bounds.to_physical(scale), Scale::from(1.0));
    let phys_size = bake_rect.size;
    if phys_size.w <= 0 || phys_size.h <= 0 {
        return None;
    }
    let buffer_size = phys_size.to_logical(1).to_buffer(1, Transform::Normal);
    let mut texture =
        Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buffer_size).ok()?;

    let content_dst = Rectangle::new(
        content_rect.loc.to_physical_precise_round(scale),
        content_phys,
    );
    let content_element = TrimmedElement::from_element(
        TextureRenderElement::from_texture_buffer(
            content_dst.loc.to_f64(),
            &content_buffer,
            None,
            Some(super::texel_src(content_phys)),
            None,
            Kind::Unspecified,
        ),
        content_dst,
    );
    let bar_element = chrome.bar.and_then(|(buf, bar_height)| {
        let dst = super::chrome::title_bar_dst(
            content_rect.loc.to_physical_precise_round(scale),
            content_size.w,
            bar_height,
            scale,
        );
        let elem = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            dst.loc.to_f64(),
            buf,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .ok()?;
        Some(TrimmedElement::from_element(elem, dst))
    });
    let max_r = ((content_rect.size.w.min(content_rect.size.h) as f32) * 0.5).max(0.0);
    let clamped = chrome.corner_radius.map(|r| r.clamp(0.0, max_r));
    let texels = content_phys.to_logical(1).to_buffer(1, Transform::Normal);
    let clip = super::elements::clip_uniforms(
        Rectangle::from_size(content_phys),
        painted_rect(Rectangle::from_size(content_rect.size), scale),
        1.0,
        content_element.src(),
        texels,
        texels,
        false,
    );
    let clip_uniforms = vec![
        Uniform::new("aa_scale", flatten_scale as f32),
        Uniform::new(
            "geo_size",
            (
                clip.clip.size.w as f32 / flatten_scale as f32,
                clip.clip.size.h as f32 / flatten_scale as f32,
            ),
        ),
        Uniform::new(
            "corner_radius",
            (clamped[0], clamped[1], clamped[2], clamped[3]),
        ),
        Uniform::new(
            "input_to_geo",
            UniformValue::Matrix3x3 {
                matrices: vec![clip.input_to_geo],
                transpose: false,
            },
        ),
        Uniform::new("sample_bounds", clip.sample_bounds),
    ];
    {
        let mut target = renderer.bind(&mut texture).ok()?;
        let mut frame = renderer
            .render(&mut target, phys_size, Transform::Normal)
            .ok()?;
        let _ = frame.clear(Color32F::TRANSPARENT, &[Rectangle::from_size(phys_size)]);
        if let Some((ref element, _)) = shadow_element {
            bake_draw(&mut frame, element, scale, bake_rect);
        }
        if let Some((ref element, _)) = border_element {
            bake_draw(&mut frame, element, scale, bake_rect);
        }
        match chrome.corner_clip {
            Some(clip) => {
                frame.override_default_tex_program(
                    clip.program.clone(),
                    clip.uniforms(clip_uniforms),
                );
                bake_draw(&mut frame, &content_element, scale, bake_rect);
                frame.clear_tex_program_override();
            }
            None => bake_draw(&mut frame, &content_element, scale, bake_rect),
        }
        if let Some(ref element) = bar_element {
            bake_draw(&mut frame, element, scale, bake_rect);
        }
        if let Err(e) = frame.finish() {
            tracing::debug!("close snapshot dropped: flattening it failed: {e:?}");
            return None;
        }
    }
    let buffer = TextureBuffer::from_texture(renderer, texture, 1, Transform::Normal, None);
    let baked = bake_rect.to_f64().to_logical(scale);
    Some((
        buffer,
        Rectangle::new(baked.loc - origin, baked.size),
        phys_size,
    ))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn snapshot_canvas(
    renderer: &mut GlesRenderer,
    pixels: &ClosePixels,
    window_origin: Point<f64, Logical>,
    camera: Point<f64, Logical>,
    flatten_scale: f64,
    scale_amplitude: f64,
    alpha_only: bool,
    chrome: Option<&CloseChrome<'_>>,
) -> Option<ClosingSnapshot> {
    let (buffer, bounds, texels) = flatten(
        renderer,
        pixels,
        window_origin - camera,
        flatten_scale.max(1.0),
        chrome,
    )?;
    let canvas_rect = Rectangle::new(window_origin + bounds.loc, bounds.size);
    Some(ClosingSnapshot {
        buffer,
        texels,
        canvas_rect,
        pinned: None,
        alpha_only,
        scale_amplitude,
        progress: 0.0,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn snapshot_screen(
    renderer: &mut GlesRenderer,
    pixels: &ClosePixels,
    output: String,
    screen_origin: Point<i32, Logical>,
    flatten_scale: f64,
    scale_amplitude: f64,
    alpha_only: bool,
    chrome: Option<&CloseChrome<'_>>,
) -> Option<ClosingSnapshot> {
    let (buffer, bounds, texels) = flatten(
        renderer,
        pixels,
        screen_origin.to_f64(),
        flatten_scale.max(1.0),
        chrome,
    )?;
    let screen_rect = Rectangle::new(screen_origin.to_f64() + bounds.loc, bounds.size);
    Some(ClosingSnapshot {
        buffer,
        texels,
        canvas_rect: Rectangle::default(),
        pinned: Some((output, screen_rect)),
        alpha_only,
        scale_amplitude,
        progress: 0.0,
    })
}

impl ClosingSnapshot {
    fn render_element<R: AsciiRenderer>(
        &self,
        output_name: &str,
        camera: Point<f64, Logical>,
        zoom: f64,
        output_scale: f64,
    ) -> Option<OutputRenderElements<R>> {
        let alpha = fade_out_alpha(self.progress);
        let close_scale = if self.alpha_only {
            1.0
        } else {
            1.0 - (1.0 - self.scale_amplitude) * self.progress
        };

        let (screen_loc, screen_size): (Point<f64, Logical>, Size<f64, Logical>) =
            if let Some((pin_output, screen_rect)) = &self.pinned {
                if pin_output != output_name {
                    return None;
                }
                (screen_rect.loc, screen_rect.size)
            } else {
                (
                    Point::from((
                        (self.canvas_rect.loc.x - camera.x) * zoom,
                        (self.canvas_rect.loc.y - camera.y) * zoom,
                    )),
                    Size::from((
                        self.canvas_rect.size.w * zoom,
                        self.canvas_rect.size.h * zoom,
                    )),
                )
            };

        let loc_phys: Point<f64, Physical> =
            Point::from((screen_loc.x * output_scale, screen_loc.y * output_scale));
        let size_phys: Size<f64, Physical> =
            Size::from((screen_size.w * output_scale, screen_size.h * output_scale));
        let center = Point::from((
            loc_phys.x + size_phys.w / 2.0,
            loc_phys.y + size_phys.h / 2.0,
        ));
        let texture = TextureRenderElement::from_texture_buffer(
            loc_phys,
            &self.buffer,
            Some(alpha),
            Some(super::texel_src(self.texels)),
            Some(screen_size.to_i32_round()),
            Kind::Unspecified,
        );
        let dst = super::elements::corner_round_rect(
            Rectangle::new(loc_phys, size_phys),
            Scale::from(1.0),
        );
        Some(OutputRenderElements::ClosingSnapshot(
            WindowTransformElement::new(
                TrimmedElement::from_element(GlesBridge(texture), dst),
                center,
                Point::default(),
                Scale::from(close_scale),
            ),
        ))
    }
}

pub(crate) fn render_snapshots_for_output<R: AsciiRenderer>(
    snapshots: &[ClosingSnapshot],
    output_name: &str,
    visible: Rectangle<f64, Logical>,
    camera: Point<f64, Logical>,
    zoom: f64,
    output_scale: f64,
) -> Vec<OutputRenderElements<R>> {
    snapshots
        .iter()
        .filter(|s| {
            s.pinned.as_ref().map_or_else(
                || visible.overlaps(round_loc_and_size(s.canvas_rect)),
                |(o, _)| o == output_name,
            )
        })
        .filter_map(|s| s.render_element(output_name, camera, zoom, output_scale))
        .collect()
}

pub(crate) struct StandInFade {
    pub suspended: Rc<SuspendedWindow>,
    pub loc: CanvasLoc,
    pub launching: bool,
    pub focused: bool,
    pub shrink: f64,
    pub progress: f64,
}

impl StandInFade {
    pub fn tick(&mut self, frame_factor: f64) {
        self.progress += (1.0 - self.progress) * frame_factor;
    }

    pub fn is_done(&self) -> bool {
        1.0 - self.progress <= DONE_EPSILON
    }

    pub fn alpha(&self) -> f32 {
        fade_out_alpha(self.progress)
    }

    pub fn shrink_scale(&self) -> f64 {
        1.0 - (1.0 - self.shrink) * self.progress.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod close_pixel_age_tests {
    use super::*;

    #[test]
    fn a_same_tick_capture_is_fresh() {
        let now = Instant::now();
        assert!(close_pixels_fresh(now, now));
        assert!(close_pixels_fresh(now, now + Duration::from_millis(16),));
    }

    #[test]
    fn a_capture_older_than_the_bound_is_stale() {
        let captured = Instant::now();
        assert!(!close_pixels_fresh(
            captured,
            captured + MAX_CLOSE_PIXEL_AGE + Duration::from_millis(1),
        ));
        assert!(!close_pixels_fresh(
            captured,
            captured + Duration::from_secs(300),
        ));
        assert!(close_pixels_fresh(captured, captured + MAX_CLOSE_PIXEL_AGE));
    }
}

#[cfg(test)]
mod resize_capture_tests {
    use super::*;

    fn capture() -> ClosePixels {
        ClosePixels::empty(Rectangle::from_size(Size::from((400, 300))))
    }

    fn chrome() -> BakeChrome {
        BakeChrome {
            bare: true,
            corner_radius: [0.0; 4],
            ink: None,
        }
    }

    #[test]
    fn a_matching_capture_is_consumed_exactly_once() {
        let mut captures = ResizeCaptures::default();
        let id = ElementId(1);
        captures.stash(id, capture(), chrome(), 7);
        assert!(captures.take_for(id, 7).is_some(), "the leg's own content");
        assert!(captures.take_for(id, 7).is_none(), "and it is consumed");
    }

    #[test]
    fn a_stale_generation_capture_is_dropped_not_consumed() {
        let mut captures = ResizeCaptures::default();
        let id = ElementId(1);
        captures.stash(id, capture(), chrome(), 7);
        assert!(
            captures.take_for(id, 8).is_none(),
            "a newer leg must not wear the superseded request's content"
        );
        assert_eq!(captures.len(), 0, "and the stale capture is gone");
    }

    #[test]
    fn a_refresh_replaces_the_previous_capture() {
        let mut captures = ResizeCaptures::default();
        let id = ElementId(1);
        captures.stash(id, capture(), chrome(), 7);
        captures.stash(id, capture(), chrome(), 7);
        assert_eq!(captures.len(), 1);
    }
}

#[cfg(test)]
mod resize_crossfade_direction_tests {
    use super::*;

    fn size(w: i32, h: i32) -> Size<i32, Logical> {
        Size::from((w, h))
    }

    #[test]
    fn a_grow_hands_the_old_picture_over_earlier_than_a_shrink() {
        for p in [0.25, 0.5, 0.75] {
            let grow = crossfade_out_alpha(p, true);
            let shrink = crossfade_out_alpha(p, false);
            assert!(grow < shrink, "progress {p}: grow {grow}, shrink {shrink}");
        }
        for grew in [true, false] {
            assert_eq!(crossfade_out_alpha(0.0, grew), 1.0);
            assert_eq!(crossfade_out_alpha(1.0, grew), 0.0);
        }
    }

    #[test]
    fn a_mixed_axis_leg_is_decided_by_area() {
        assert!(leg_grew(size(400, 300), size(800, 600)));
        assert!(!leg_grew(size(800, 600), size(400, 300)));
        assert!(leg_grew(size(400, 300), size(200, 700)), "140k > 120k");
        assert!(!leg_grew(size(400, 300), size(600, 150)), "90k < 120k");
        assert!(!leg_grew(size(400, 300), size(300, 400)), "a tie holds");
    }
}

#[cfg(test)]
mod standin_fade_tests {
    use super::*;

    fn fade(shrink: f64, progress: f64) -> StandInFade {
        StandInFade {
            suspended: Rc::new(crate::state::SuspendedWindow::new(
                crate::state::SuspendedId(1),
                Size::from((400, 300)),
                asciiwm::desktop_entry::AppIdentity {
                    app_id: "a".into(),
                    desktop_id: "a".into(),
                    display_name: "a".into(),
                },
                asciiwm::session::Origin::Explicit,
                false,
            )),
            loc: CanvasLoc::from((0, 0)),
            launching: false,
            focused: false,
            shrink,
            progress,
        }
    }

    #[test]
    fn an_unshrinking_fade_is_exactly_identity_throughout() {
        for p in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert_eq!(fade(1.0, p).shrink_scale(), 1.0, "progress {p}");
        }
    }

    #[test]
    fn a_dismiss_fade_shrinks_to_its_amplitude() {
        assert_eq!(fade(0.95, 0.0).shrink_scale(), 1.0);
        assert_eq!(fade(0.95, 1.0).shrink_scale(), 0.95);
        let mid = fade(0.95, 0.5).shrink_scale();
        assert!(mid < 1.0 && mid > 0.95, "monotonic between the two ({mid})");
    }

    #[test]
    fn a_dismiss_fade_uses_the_close_alpha_curve() {
        assert_eq!(fade(0.95, 0.0).alpha(), 1.0);
        assert_eq!(fade(0.95, 1.0).alpha(), 0.0);
        assert!((fade(0.95, 0.3).alpha() - 0.91).abs() < 1e-6);
    }
}

#[cfg(test)]
mod fitting_scale_tests {
    use super::*;

    const MAX: i32 = 16384;

    fn size(w: f64, h: f64) -> Size<f64, Logical> {
        Size::from((w, h))
    }

    #[test]
    fn a_bake_that_fits_keeps_its_scale() {
        assert_eq!(fitting_scale(size(1000.0, 500.0), 2.0, MAX), 2.0);
        assert_eq!(fitting_scale(size(500.0, 8192.0), 2.0, MAX), 2.0);
        assert_eq!(fitting_scale(size(0.0, 0.0), 2.0, MAX), 2.0);
    }

    #[test]
    fn a_bake_past_the_limit_drops_its_scale_just_enough_to_fit() {
        for side in [8193.0, 10_000.0, 12_345.678, 1e6] {
            for (w, h) in [(side, 100.0), (100.0, side)] {
                let scale = fitting_scale(size(w, h), 2.0, MAX);
                assert!(
                    (side * scale).ceil() <= f64::from(MAX),
                    "{w}x{h}: {scale} fits"
                );
                assert!(
                    side * scale > f64::from(MAX) * (1.0 - 1e-12),
                    "{w}x{h}: {scale} fills the limit"
                );
            }
        }
    }
}
