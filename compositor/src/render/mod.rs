#[macro_use]
mod render_elements_macro;
mod background;
mod blur;
mod bridge;
mod canvas_edge;
mod capture;
mod capture_background;
mod chrome;
mod closing;
mod cursor;
mod elements;
mod error_bar;
mod layers;
mod lifecycle;
mod renderer;
mod screenshot;
mod shader_chunks;
mod shaders;
mod suspended;
mod tile_chunks;
mod tile_chunks_tiff;
mod tile_worker;
mod window;

pub use background::{
    BackgroundElement, init_background, prepare_background_frame, update_background_element,
};
#[cfg(test)]
pub(crate) use background::{SHADER_COMPILE_ERROR, references_uniform};
pub(crate) use blur::compile_blur_shaders;
pub use blur::{BlurCache, BlurScratchPool, SharedBlur};
pub(crate) use bridge::CROSS_GPU_FRAME;
pub use capture::{
    capture_work_pending, promote_output_captures, render_capture_frames, render_screencopy,
    render_toplevel_captures,
};
pub(crate) use chrome::WindowChrome;
pub(crate) use closing::{
    BakeChrome, CloseChrome, ClosePixels, ClosingSnapshot, ResizeCaptures, ResizeCrossfade,
    StandInFade, capture_close_pixels, close_pixels_fresh, resize_crossfade, snapshot_canvas,
    snapshot_screen,
};
pub use cursor::build_cursor_elements;
pub use elements::{
    Nudged, OutputRenderElements, PixelSnapRescaleElement, RoundedCornerElement, TileShaderElement,
    TrimmedElement, WindowTransformElement, painted_rect, painted_size, zoom_pixel_offset,
};
pub use error_bar::ErrorBarCache;
pub use lifecycle::{
    post_render, refresh_ext_workspaces, refresh_foreign_toplevels, send_dmabuf_feedbacks,
    send_frame_callbacks_fallback, take_presentation_feedback, update_primary_scanout_output,
};
pub use renderer::{AsGlesRenderer, AsciiRenderer};
pub use screenshot::capture_region_to_png;
#[cfg(test)]
pub(crate) use screenshot::{MAX_DIM, MAX_TILE, PngStream, render_bands, render_region};
pub use shader_chunks::ShaderChunkCache;
pub(crate) use shaders::ClipProgram;
#[cfg(test)]
pub(crate) use shaders::{BG_TEX_UNIFORMS, BG_UNIFORMS};
pub use shaders::{
    BorderPhysKey, FillCacheEntry, ShadowPhysKey, compile_ascii_clip_shader, compile_border_shader,
    compile_corner_clip_shader, compile_fill_shader, compile_shadow_shader,
};
#[cfg(test)]
pub(crate) use suspended::launching_label;
pub use tile_chunks::BgChunkCache;
#[cfg(test)]
pub(crate) use tile_chunks_tiff::MAX_WHOLE_LOD_DIM;

#[cfg(test)]
pub(crate) use capture::render_elements_to_rgba;
pub(crate) use closing::max_texture_size;
#[cfg(test)]
pub(crate) use suspended::ensure_label;

use blur::{BlurLayer, BlurRequestData, process_blur_requests};
use canvas_edge::build_canvas_edge_elements;
use layers::{build_canvas_layer_elements, build_layer_elements};
use window::{WindowPlacement, push_window};

#[derive(Clone, Copy)]
pub(super) struct WindowRenderAnimation {
    origin: Point<f64, Physical>,
    offset: Point<f64, Physical>,
    scale: Scale<f64>,
}

pub(super) fn texel_src(texels: Size<i32, Physical>) -> Rectangle<f64, Logical> {
    Rectangle::from_size(Size::from((texels.w as f64, texels.h as f64)))
}

struct FadeRender {
    suspended: std::rc::Rc<crate::state::SuspendedWindow>,
    loc: canvas::CanvasLoc,
    focused: bool,
    launching: bool,
    alpha: f32,
    animation: Option<WindowRenderAnimation>,
}

impl WindowRenderAnimation {
    fn transform_phys_rect(&self, rect: Rectangle<i32, Physical>) -> Rectangle<i32, Physical> {
        let x0 = self.origin.x + (rect.loc.x as f64 - self.origin.x) * self.scale.x + self.offset.x;
        let y0 = self.origin.y + (rect.loc.y as f64 - self.origin.y) * self.scale.y + self.offset.y;
        let x1 = self.origin.x
            + ((rect.loc.x + rect.size.w) as f64 - self.origin.x) * self.scale.x
            + self.offset.x;
        let y1 = self.origin.y
            + ((rect.loc.y + rect.size.h) as f64 - self.origin.y) * self.scale.y
            + self.offset.y;
        Rectangle::new(
            Point::from((x0.round() as i32, y0.round() as i32)),
            Size::from((
                (x1.round() as i32 - x0.round() as i32).max(0),
                (y1.round() as i32 - y0.round() as i32).max(0),
            )),
        )
    }
}

struct Picture {
    view_origin: Point<f64, Logical>,
    target: Point<f64, Logical>,
    visual: Point<f64, Logical>,
    scale: Scale<f64>,
}

fn drawn_placement(
    render_loc: Point<f64, Logical>,
    geom_loc: Point<i32, Logical>,
    picture: Option<Picture>,
    output_scale: f64,
    zoom: f64,
) -> Option<(Point<f64, Logical>, Option<WindowRenderAnimation>)> {
    let geom = geom_loc.to_f64();
    let bound = canvas::REL_I32_BOUND / (output_scale.max(1.0) * zoom.max(1.0));
    let fits = |surface: Point<f64, Logical>| {
        [surface, surface + geom]
            .iter()
            .all(|p| p.x.abs() <= bound && p.y.abs() <= bound)
    };
    let Some(picture) = picture else {
        return fits(render_loc).then_some((render_loc, None));
    };
    let anchor: Point<f64, Logical> =
        Point::from((picture.visual.x.round(), picture.visual.y.round()));
    let at_picture = Point::from((
        anchor.x - geom.x - picture.view_origin.x,
        anchor.y - geom.y - picture.view_origin.y,
    ));
    if !fits(at_picture) {
        return None;
    }
    let (surface, target) = if fits(render_loc) {
        (render_loc, picture.target)
    } else {
        (at_picture, anchor)
    };
    let physical_zoom = output_scale * zoom;
    let animation = WindowRenderAnimation {
        origin: Point::from((
            (surface.x + geom_loc.x as f64) * physical_zoom,
            (surface.y + geom_loc.y as f64) * physical_zoom,
        )),
        offset: Point::from((
            (picture.visual.x - target.x) * physical_zoom,
            (picture.visual.y - target.y) * physical_zoom,
        )),
        scale: picture.scale,
    };
    Some((surface, Some(animation)))
}

use std::collections::HashMap;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::{
    element::{
        Kind,
        memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
        surface::WaylandSurfaceRenderElement,
    },
    gles::GlesRenderer,
};
use smithay::output::Output;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{IsAlive, Logical, Physical, Point, Rectangle, Scale, Size, Transform};
use smithay::wayland::compositor::with_states;
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;

use crate::state::StageWindow;
use asciiwm::canvas;
use asciiwm::window_ext::WindowExt;

fn compose_lock_frame<R: AsciiRenderer>(
    state: &crate::state::AsciiWm,
    renderer: &mut R,
    output: &Output,
    cursor_elements: Vec<OutputRenderElements<R>>,
) -> Vec<OutputRenderElements<R>> {
    let mut elements = cursor_elements;

    if let Some(lock_surface) = state.lock_surfaces.get(output) {
        let output_scale = output.current_scale().fractional_scale();
        let lock_elements =
            smithay::backend::renderer::element::surface::render_elements_from_surface_tree(
                renderer,
                lock_surface.wl_surface(),
                (0, 0),
                Scale::from(output_scale),
                1.0,
                Kind::Unspecified,
            );
        elements.extend(lock_elements.into_iter().map(OutputRenderElements::Layer));
    }

    elements
}

#[allow(clippy::too_many_arguments)]
fn push_corner_clipped_elements<R: AsciiRenderer>(
    target: &mut Vec<OutputRenderElements<R>>,
    elems: Vec<WaylandSurfaceRenderElement<R>>,
    shader: &ClipProgram,
    geometry: Rectangle<f64, Logical>,
    corner_radius: [f32; 4],
    zoom: f64,
    output_scale: f64,
    animation: Option<WindowRenderAnimation>,
) {
    let max_r = ((geometry.size.w.min(geometry.size.h) as f32) * 0.5).max(0.0);
    let clamped = [
        corner_radius[0].clamp(0.0, max_r),
        corner_radius[1].clamp(0.0, max_r),
        corner_radius[2].clamp(0.0, max_r),
        corner_radius[3].clamp(0.0, max_r),
    ];
    for elem in elems {
        let elem = PixelSnapRescaleElement::from_element(
            RoundedCornerElement::new(elem, shader.clone(), geometry, clamped, output_scale, zoom),
            Point::<i32, Physical>::from((0, 0)),
            zoom,
        );
        if let Some(animation) = animation {
            target.push(OutputRenderElements::AnimatedCsdWindow(
                WindowTransformElement::new(
                    elem,
                    animation.origin,
                    animation.offset,
                    animation.scale,
                ),
            ));
        } else {
            target.push(OutputRenderElements::CsdWindow(elem));
        }
    }
}

fn push_plain_elements<R: AsciiRenderer>(
    target: &mut Vec<OutputRenderElements<R>>,
    elems: Vec<WaylandSurfaceRenderElement<R>>,
    zoom: f64,
    animation: Option<WindowRenderAnimation>,
) {
    target.extend(elems.into_iter().map(|elem| {
        let elem =
            PixelSnapRescaleElement::from_element(elem, Point::<i32, Physical>::from((0, 0)), zoom);
        if let Some(animation) = animation {
            OutputRenderElements::AnimatedWindow(WindowTransformElement::new(
                elem,
                animation.origin,
                animation.offset,
                animation.scale,
            ))
        } else {
            OutputRenderElements::Window(elem)
        }
    }));
}

fn nudge_run<R: AsciiRenderer>(run: &mut [OutputRenderElements<R>], by: Point<i32, Physical>) {
    if by == Point::default() {
        return;
    }
    for elem in run {
        elem.nudge(by);
    }
}

pub(crate) fn compose_capture_elements(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    camera: Point<f64, Logical>,
    dpi_scale: f64,
    viewport_logical: Size<i32, Logical>,
    isolate: Option<&crate::state::StageWindow>,
) -> Vec<OutputRenderElements> {
    let zoom = 1.0;
    let output_scale = dpi_scale;
    let scale = Scale::from(dpi_scale);
    let visible_rect = canvas::visible_canvas_rect(camera, viewport_logical, zoom);

    let focused_window = state.focus_root_window();

    let mut normal: Vec<OutputRenderElements> = Vec::new();
    let mut widgets: Vec<OutputRenderElements> = Vec::new();

    let elements: Vec<StageWindow> = state.stage.windows().rev().cloned().collect();
    for element in &elements {
        if isolate.is_some_and(|target| target != element) {
            continue;
        }
        let window = match element {
            StageWindow::Client(w) => w,
            StageWindow::Suspended(s) => {
                let Some(loc) = state.stage.position_of(element) else {
                    continue;
                };
                let Some((render_loc, _)) = drawn_placement(
                    loc.to_f64() - camera,
                    Point::default(),
                    None,
                    output_scale,
                    zoom,
                ) else {
                    continue;
                };
                let focused = state.gated_suspended_focus() == Some(s.id);
                let launching = state.is_suspended_launching(s.id);
                suspended::push_suspended_element(
                    renderer,
                    s,
                    render_loc,
                    focused,
                    launching,
                    1.0,
                    None,
                    &state.config.decorations,
                    state.canvas_decoration_scale,
                    state.decoration_scale,
                    state.texture_limit,
                    &mut state.decorations,
                    &mut state.render,
                    zoom,
                    scale,
                    &mut normal,
                );
                continue;
            }
        };
        let Some(loc) = state.stage.position_of(window) else {
            continue;
        };
        let geom_loc = window.geometry().loc;
        let Some(wl_surface) = window.wl_surface() else {
            continue;
        };
        let is_fullscreen = state.stage.is_fullscreen(window);
        let chrome = WindowChrome::resolve(state, &wl_surface, is_fullscreen);
        let applied = chrome.applied();
        let is_widget = applied.is_some_and(|r| r.is_widget());
        let is_focused = focused_window.as_ref() == Some(window);
        let opacity = if isolate.is_some() {
            applied.and_then(|r| r.opacity).unwrap_or(1.0)
        } else {
            asciiwm::config::effective_opacity(
                applied,
                &state.config.decorations,
                is_focused,
                is_fullscreen,
            )
        };

        let mut bbox = window.bbox_with_popups().to_f64();
        bbox.loc += (loc - geom_loc).to_f64();
        let bbox = chrome.reach_around(bbox);
        if !visible_rect.overlaps(bbox) {
            continue;
        }

        let render_loc = if isolate.is_some() {
            crate::state::canvas_render_loc(loc, geom_loc, camera)
        } else {
            let Some((render_loc, _)) = state.window_render_transform(window, None, camera, zoom)
            else {
                continue;
            };
            render_loc
        };
        let Some((render_loc, _)) = drawn_placement(render_loc, geom_loc, None, output_scale, zoom)
        else {
            continue;
        };
        let target = if is_widget { &mut widgets } else { &mut normal };
        push_window(
            target,
            renderer,
            &mut state.render,
            state.decorations.get(chrome.key()).map(|d| &d.title_bar),
            window,
            &chrome,
            &WindowPlacement {
                render_loc,
                scale,
                zoom,
                animation: None,
                opacity,
                chrome_opacity: opacity,
                focused: is_focused,
            },
            None,
        );
    }

    let canvas_layers = if isolate.is_some() {
        Vec::new()
    } else {
        build_canvas_layer_elements(state, renderer, output_scale, camera, zoom, visible_rect)
    };
    let mut all = Vec::with_capacity(normal.len() + canvas_layers.len() + widgets.len());
    all.extend(normal);
    all.extend(canvas_layers);
    all.extend(widgets);
    all
}

pub fn compose_frame<R: AsciiRenderer>(
    state: &mut crate::state::AsciiWm,
    renderer: &mut R,
    output: &Output,
    cursor_elements: Vec<OutputRenderElements<R>>,
) -> Vec<OutputRenderElements<R>>
where
    OutputRenderElements<R>: smithay::backend::renderer::element::RenderElement<R>,
{
    #[cfg(feature = "profile-with-tracy")]
    let _span = tracy_client::span!("compose_frame");

    if state.dnd_icon.as_ref().is_some_and(|i| !i.surface.alive()) {
        state.dnd_icon = None;
    }

    if state.session_lock.renders_lock_frame() {
        state.render.remove_blur_caches(&output.name());
        return compose_lock_frame(state, renderer, output, cursor_elements);
    }

    let name = output.name();
    let output_fullscreen = state.is_output_visually_fullscreen(output);
    let fullscreen_windows = if output_fullscreen {
        state.visually_fullscreen_windows_on(output)
    } else {
        Vec::new()
    };
    let fullscreen_conceals = state.fullscreen_conceals_canvas(output);
    let mut did_init_bg = false;
    if fullscreen_conceals {
        state.render.shrink_background_for_fullscreen(&name);
    } else if !state.render.cached_bg.contains_key(&name)
        && !state.render.cached_tile_chunks.contains_key(&name)
        && !state.render.cached_shader_chunks.contains_key(&name)
    {
        let output_size = crate::state::output_logical_size(output);
        init_background(state, renderer.as_gles_renderer(), output_size, &name);
        did_init_bg = true;
    }

    let (live_camera, live_zoom) = {
        let os = crate::state::output_state(output);
        (os.camera, os.zoom)
    };
    let entering_fullscreen = state.fullscreen_entry_on(output);
    let (camera, zoom) = state.world_view(output);
    let usable = state.usable_area_on(output);

    if did_init_bg {
        update_background_element(
            state,
            output,
            camera,
            zoom,
            Point::from((f64::NAN, f64::NAN)),
            f64::NAN,
        );
    }

    let viewport_size = crate::state::output_logical_size(output);
    let visible_rect = canvas::visible_canvas_rect(camera, viewport_size, zoom);
    let output_scale = output.current_scale().fractional_scale();
    let scale = Scale::from(output_scale);

    let mut zoomed_normal: Vec<OutputRenderElements<R>> = Vec::new();
    let mut zoomed_widgets: Vec<OutputRenderElements<R>> = Vec::new();
    let mut zoomed_pinned: Vec<OutputRenderElements<R>> = Vec::new();
    let mut zoomed_closing: Vec<OutputRenderElements<R>> = Vec::new();

    let blur_enabled = state.render.blur_down_shader.is_some()
        && state.render.blur_up_shader.is_some()
        && state.render.blur_mask_shader.is_some();
    let mut blur_requests: Vec<BlurRequestData> = Vec::new();

    let focused_window = state.focus_root_window();

    #[cfg(feature = "profile-with-tracy")]
    let _windows_span = tracy_client::span!("compose::windows");
    #[cfg(feature = "profile-with-tracy")]
    let (mut visible_windows, mut shadow_elems) = (0u32, 0u32);
    for element in state.stage.windows().rev() {
        let window = match element {
            StageWindow::Client(w) => w,
            StageWindow::Suspended(s) => {
                if output_fullscreen {
                    continue;
                }
                let Some(loc) = state.stage.position_of(element) else {
                    continue;
                };
                let size = s.size.get();
                let bbox = suspended::cull_rect(&state.config.decorations, s, loc);
                let element_id = state.stage.id_of(element);
                let cull = state.window_cull_rect(element_id, bbox);
                if !visible_rect.overlaps(cull) {
                    continue;
                }
                let picture = element_id.and_then(|id| {
                    let v = state.animated_visual(id, loc.to_f64(), size.to_f64());
                    (v.loc != loc.to_f64()).then_some(Picture {
                        view_origin: camera,
                        target: loc.to_f64(),
                        visual: v.loc,
                        scale: Scale::from(1.0),
                    })
                });
                let Some((render_loc, animation)) = drawn_placement(
                    loc.to_f64() - camera,
                    Point::default(),
                    picture,
                    output_scale,
                    zoom,
                ) else {
                    continue;
                };
                let focused = state.gated_suspended_focus() == Some(s.id);
                let launching = state.is_suspended_launching(s.id);
                suspended::push_suspended_element(
                    renderer,
                    s,
                    render_loc,
                    focused,
                    launching,
                    1.0,
                    animation,
                    &state.config.decorations,
                    state.canvas_decoration_scale,
                    state.decoration_scale,
                    state.texture_limit,
                    &mut state.decorations,
                    &mut state.render,
                    zoom,
                    scale,
                    &mut zoomed_normal,
                );
                continue;
            }
        };
        if state.hidden_by_deferred_adopt(window) {
            continue;
        }
        let Some(loc) = state.stage.position_of(window) else {
            continue;
        };
        if output_fullscreen && !fullscreen_windows.contains(window) {
            continue;
        }
        let geom_loc = window.geometry().loc;
        let geom_size = window.geometry().size;
        let Some(wl_surface) = window.wl_surface() else {
            continue;
        };
        let element_id = state.stage.id_of(window);
        let chrome_alpha = state.chrome_alpha_of(element_id, window);
        let is_fullscreen = chrome_alpha <= 0.0;

        let mut chrome = WindowChrome::resolve(state, &wl_surface, is_fullscreen);
        let is_widget = chrome.applied().is_some_and(|r| r.is_widget());
        let is_pinned = state.is_pinned(window);
        let shows_pinned = state.pinned_picture_of(element_id, window);
        let bucket_pinned = state.draws_pinned_on(element_id, window, output_fullscreen);
        let is_focused = focused_window.as_ref() == Some(window);
        let has_ssd = chrome.frame().ssd_bar;

        let mut bbox = window.bbox_with_popups().to_f64();
        bbox.loc += (loc - geom_loc).to_f64();
        let bbox = chrome.reach_around(bbox);
        let cull = state.window_cull_rect(element_id, bbox);
        if !visible_rect.overlaps(cull) {
            continue;
        }

        let (world_camera, world_zoom) = (camera, zoom);
        let (view_camera, view_zoom) = if entering_fullscreen.as_ref() == Some(window) {
            (live_camera, live_zoom)
        } else {
            (camera, zoom)
        };
        let Some((render_loc, zoom)) =
            state.window_render_transform(window, Some(output), view_camera, view_zoom)
        else {
            continue;
        };

        let frame_chrome = chrome.frame();
        let coverage = if frame_chrome.corner_radius > 0
            || frame_chrome.shadow
            || frame_chrome.border_width > 0
        {
            let leaving = (entering_fullscreen.as_ref() == Some(window))
                .then(|| state.stage.fullscreen_on(&name))
                .flatten();
            let (origin, content, scale, frame_camera) = match leaving {
                Some(fs) => (
                    Point::from((
                        fs.saved_location.x() - world_camera.x,
                        fs.saved_location.y() - world_camera.y,
                    )),
                    fs.saved_size,
                    world_zoom,
                    Some(world_camera),
                ),
                None => (
                    render_loc + geom_loc.to_f64(),
                    crate::state::configured_window_size(window),
                    zoom,
                    (!is_pinned).then_some(view_camera),
                ),
            };
            chrome.coverage(origin, content, scale, frame_camera, usable)
        } else {
            canvas::Coverage::None
        };
        chrome.cover(coverage);

        let anim_ref = if is_pinned {
            render_loc + geom_loc.to_f64()
        } else {
            loc.to_f64()
        };
        let target_size = geom_size.to_f64();
        let visual = element_id.map(|id| state.animated_visual(id, anim_ref, target_size));
        let (visual_alpha, picture) = match visual {
            Some(v) if v.loc != anim_ref || v.size != target_size || v.alpha != 1.0 => (
                v.alpha,
                Some(Picture {
                    view_origin: if is_pinned {
                        Point::default()
                    } else {
                        view_camera
                    },
                    target: anim_ref,
                    visual: v.loc,
                    scale: Scale::from(crate::state::window_animation::content_scale(
                        v.size,
                        target_size,
                        v.cap_content,
                    )),
                }),
            ),
            _ => (1.0, None),
        };
        let Some((render_loc, window_animation)) =
            drawn_placement(render_loc, geom_loc, picture, output_scale, zoom)
        else {
            continue;
        };

        #[cfg(feature = "profile-with-tracy")]
        {
            visible_windows += 1;
            if chrome.drawn().shadow {
                shadow_elems += 1;
            }
        }
        let client_blur_rects = blur_enabled
            .then(|| {
                with_states(&wl_surface, |s| {
                    crate::handlers::background_effect::get_cached_blur_region(s)
                })
            })
            .flatten();
        let client_blur = client_blur_rects.as_ref().is_some_and(|r| !r.is_empty());
        let fullscreen_exempt = is_fullscreen || state.stage.is_fullscreen(window);
        let window_blur = asciiwm::config::effective_blur(
            chrome.applied(),
            &state.config.decorations,
            fullscreen_exempt,
        );
        let wants_blur = blur_enabled && (window_blur || client_blur);
        let opacity = asciiwm::config::effective_opacity(
            chrome.applied(),
            &state.config.decorations,
            is_focused,
            fullscreen_exempt,
        ) * visual_alpha as f64;
        let chrome_opacity = opacity * chrome_alpha as f64;

        let resize_overlay = element_id
            .and_then(|id| state.resize_crossfades.get(&id))
            .map(|crossfade| {
                let geometry_phys: Point<f64, Physical> = Point::from((
                    (render_loc.x + geom_loc.x as f64) * zoom * output_scale,
                    (render_loc.y + geom_loc.y as f64) * zoom * output_scale,
                ));
                let geometry_size: Size<i32, Logical> = Size::from((
                    (geom_size.w as f64 * zoom).round() as i32,
                    (geom_size.h as f64 * zoom).round() as i32,
                ));
                crossfade.render_element(geometry_phys, geometry_size, window_animation, opacity)
            });

        let target = if bucket_pinned {
            &mut zoomed_pinned
        } else if is_widget {
            &mut zoomed_widgets
        } else {
            &mut zoomed_normal
        };

        if has_ssd {
            let deco_title = window
                .window_title()
                .or_else(|| window.app_id_or_class())
                .unwrap_or_default();
            let bar_scale = if shows_pinned {
                state.decoration_scale
            } else {
                state.canvas_decoration_scale
            };
            if let Some(deco) = state.decorations.get_mut(chrome.key()) {
                deco.update(
                    geom_size.w,
                    is_focused,
                    shows_pinned,
                    bar_scale,
                    state.decoration_scale,
                    state.texture_limit,
                    &deco_title,
                    chrome.drawn().corner_radius,
                    &state.config.decorations,
                );
            }
        }
        let run = push_window(
            target,
            renderer,
            &mut state.render,
            state.decorations.get(chrome.key()).map(|d| &d.title_bar),
            window,
            &chrome,
            &WindowPlacement {
                render_loc,
                scale,
                zoom,
                animation: window_animation,
                opacity,
                chrome_opacity,
                focused: is_focused,
            },
            resize_overlay,
        );

        if wants_blur && run.head > 0 {
            let screen_rect = if zoom > 1.0 {
                run.shown
            } else {
                let screen_loc: Point<i32, Logical> =
                    Point::from(((render_loc.x * zoom) as i32, (render_loc.y * zoom) as i32));
                let screen_size: Size<i32, Logical> = (
                    (geom_size.w as f64 * zoom).ceil() as i32,
                    ((geom_size.h + chrome.bar()) as f64 * zoom).ceil() as i32,
                )
                    .into();
                painted_rect(
                    Rectangle::new(
                        if has_ssd {
                            Point::from((
                                screen_loc.x,
                                screen_loc.y - (chrome.bar() as f64 * zoom) as i32,
                            ))
                        } else {
                            let geo = window.geometry();
                            Point::from((
                                ((render_loc.x + geo.loc.x as f64) * zoom) as i32,
                                ((render_loc.y + geo.loc.y as f64) * zoom) as i32,
                            ))
                        },
                        screen_size,
                    )
                    .to_f64(),
                    Scale::from(output_scale),
                )
            };
            let screen_rect =
                window_animation.map_or(screen_rect, |anim| anim.transform_phys_rect(screen_rect));

            let region_rects = if client_blur {
                let rects = client_blur_rects.as_ref().unwrap();
                let composite_scale = zoom * output_scale;
                let (offset_x, offset_y): (f64, f64) = if has_ssd {
                    (0.0, chrome.bar() as f64)
                } else {
                    let geo = window.geometry();
                    (-geo.loc.x as f64, -geo.loc.y as f64)
                };
                let win_bounds: Rectangle<i32, Physical> = Rectangle::from_size(screen_rect.size);
                let mut out: Vec<Rectangle<i32, Physical>> = Vec::with_capacity(rects.len());
                for r in rects.iter() {
                    let x1 = ((r.loc.x as f64 + offset_x) * composite_scale).round() as i32;
                    let y1 = ((r.loc.y as f64 + offset_y) * composite_scale).round() as i32;
                    let x2 =
                        (((r.loc.x + r.size.w) as f64 + offset_x) * composite_scale).round() as i32;
                    let y2 =
                        (((r.loc.y + r.size.h) as f64 + offset_y) * composite_scale).round() as i32;
                    let phys: Rectangle<i32, Physical> =
                        Rectangle::from_extremities((x1, y1), (x2, y2));
                    if let Some(clipped) = phys.intersection(win_bounds) {
                        out.push(clipped);
                    }
                }
                if out.is_empty() {
                    None
                } else {
                    Some(std::sync::Arc::new(out))
                }
            } else {
                None
            };

            let skip_clipped_out = client_blur && region_rects.is_none() && !window_blur;

            if !skip_clipped_out {
                let request = BlurRequestData {
                    surface_id: wl_surface.id(),
                    screen_rect,
                    elem_start: run.start,
                    elem_count: run.head,
                    trailing_chrome: run.trailing,
                    layer: if bucket_pinned {
                        BlurLayer::Pinned
                    } else if is_widget {
                        BlurLayer::Widget
                    } else {
                        BlurLayer::Normal
                    },
                    region_rects,
                    full_size: screen_rect.size,
                    clip_offset: Point::default(),
                };
                if zoom > 1.0 {
                    let output_size = crate::state::output_logical_size(output)
                        .to_physical_precise_round(output_scale);
                    blur_requests.extend(request.clipped_to_output(output_size));
                } else {
                    blur_requests.push(request);
                }
            }
        }
    }

    if !output_fullscreen {
        zoomed_closing = closing::render_snapshots_for_output(
            &state.closing_snapshots,
            &name,
            visible_rect,
            camera,
            zoom,
            output_scale,
        );
        let fades: Vec<FadeRender> = state
            .standin_fades
            .iter()
            .filter(|f| {
                visible_rect
                    .overlaps(canvas::CanvasRect::new(f.loc, f.suspended.size.get()).to_f64())
            })
            .map(|f| {
                let shrink = f.shrink_scale();
                let size = f.suspended.size.get();
                let bar = state.config.decorations.title_bar_height;
                let centre = Point::<f64, Physical>::from((
                    (f.loc.x() - camera.x + size.w as f64 / 2.0) * zoom * output_scale,
                    (f.loc.y() - camera.y - bar as f64 / 2.0 + size.h as f64 / 2.0)
                        * zoom
                        * output_scale,
                ));
                FadeRender {
                    suspended: f.suspended.clone(),
                    loc: f.loc,
                    focused: f.focused,
                    launching: f.launching,
                    alpha: f.alpha(),
                    animation: (shrink < 1.0).then(|| WindowRenderAnimation {
                        origin: centre,
                        offset: Point::default(),
                        scale: Scale::from(shrink),
                    }),
                }
            })
            .collect();
        for fade in fades {
            suspended::push_suspended_element(
                renderer,
                &fade.suspended,
                fade.loc.to_f64() - camera,
                fade.focused,
                fade.launching,
                fade.alpha,
                fade.animation,
                &state.config.decorations,
                state.canvas_decoration_scale,
                state.decoration_scale,
                state.texture_limit,
                &mut state.decorations,
                &mut state.render,
                zoom,
                scale,
                &mut zoomed_closing,
            );
        }
    }

    #[cfg(feature = "profile-with-tracy")]
    {
        static VISIBLE_PLOT: std::sync::OnceLock<tracy_client::PlotName> =
            std::sync::OnceLock::new();
        static SHADOW_PLOT: std::sync::OnceLock<tracy_client::PlotName> =
            std::sync::OnceLock::new();
        static CAMERA_X_PLOT: std::sync::OnceLock<tracy_client::PlotName> =
            std::sync::OnceLock::new();
        static CAMERA_Y_PLOT: std::sync::OnceLock<tracy_client::PlotName> =
            std::sync::OnceLock::new();
        let visible = VISIBLE_PLOT
            .get_or_init(|| tracy_client::PlotName::new_leak("frame.visible_windows".to_string()));
        let shadows = SHADOW_PLOT
            .get_or_init(|| tracy_client::PlotName::new_leak("frame.shadow_elems".to_string()));
        let cam_x = CAMERA_X_PLOT
            .get_or_init(|| tracy_client::PlotName::new_leak("frame.camera_x".to_string()));
        let cam_y = CAMERA_Y_PLOT
            .get_or_init(|| tracy_client::PlotName::new_leak("frame.camera_y".to_string()));
        if let Some(client) = tracy_client::Client::running() {
            client.plot(*visible, visible_windows as f64);
            client.plot(*shadows, shadow_elems as f64);
            client.plot(*cam_x, camera.x);
            client.plot(*cam_y, camera.y);
        }
    }

    #[cfg(feature = "profile-with-tracy")]
    drop(_windows_span);

    let canvas_layer_elements = if fullscreen_conceals {
        Vec::new()
    } else {
        build_canvas_layer_elements(state, renderer, output_scale, camera, zoom, visible_rect)
    };

    let outline_elements = if fullscreen_conceals {
        Vec::new()
    } else {
        build_output_outline_elements(state, renderer, output, camera, zoom, viewport_size)
    };

    let (canvas_line_elements, canvas_void_elements) = if fullscreen_conceals {
        (Vec::new(), Vec::new())
    } else {
        build_canvas_edge_elements(state, output, camera, zoom)
    };

    let bg_elements: Vec<OutputRenderElements<R>> = if fullscreen_conceals {
        vec![]
    } else if let Some(cache) = state.render.cached_shader_chunks.get_mut(&output.name()) {
        cache.render_elements(
            visible_rect,
            renderer.as_gles_renderer(),
            camera,
            zoom,
            scale,
        )
    } else if let Some(cache) = state.render.cached_tile_chunks.get_mut(&output.name()) {
        cache.ensure_visible_loaded(visible_rect, renderer.as_gles_renderer(), zoom, 8);
        tile_chunks::chunk_render_elements(cache, visible_rect, camera, zoom, scale)
            .into_iter()
            .map(OutputRenderElements::TileBgChunk)
            .collect()
    } else if let Some(bg) = state.render.cached_bg.get(&output.name()) {
        bg.render_element(zoom).into_iter().collect()
    } else {
        vec![]
    };

    #[cfg(feature = "profile-with-tracy")]
    let _layers_span = tracy_client::span!("compose::layers");
    let (overlay_elements, overlay_blur) = build_layer_elements(
        state,
        output,
        renderer,
        WlrLayer::Overlay,
        Some(BlurLayer::Overlay),
    );
    let (top_elements, top_blur) = if !output_fullscreen {
        build_layer_elements(state, output, renderer, WlrLayer::Top, Some(BlurLayer::Top))
    } else {
        (vec![], vec![])
    };
    let (bottom_elements, _) = if !output_fullscreen {
        build_layer_elements(state, output, renderer, WlrLayer::Bottom, None)
    } else {
        (vec![], vec![])
    };
    let (background_layer_elements, _) = if !output_fullscreen {
        build_layer_elements(state, output, renderer, WlrLayer::Background, None)
    } else {
        (vec![], vec![])
    };
    #[cfg(feature = "profile-with-tracy")]
    drop(_layers_span);

    let overlay_prefix = cursor_elements.len();
    let top_prefix = overlay_prefix + overlay_elements.len();
    let pinned_prefix = top_prefix + top_elements.len();
    let normal_prefix = pinned_prefix + zoomed_pinned.len() + zoomed_closing.len();
    let widget_prefix = normal_prefix + zoomed_normal.len() + canvas_layer_elements.len();

    let mut all_blur_requests: Vec<BlurRequestData> = Vec::new();
    all_blur_requests.extend(overlay_blur);
    all_blur_requests.extend(top_blur);
    all_blur_requests.extend(blur_requests);

    let mut all_elements: Vec<OutputRenderElements<R>> = Vec::with_capacity(
        cursor_elements.len()
            + overlay_elements.len()
            + top_elements.len()
            + zoomed_pinned.len()
            + zoomed_closing.len()
            + zoomed_normal.len()
            + canvas_layer_elements.len()
            + zoomed_widgets.len()
            + bottom_elements.len()
            + canvas_line_elements.len()
            + outline_elements.len()
            + canvas_void_elements.len()
            + bg_elements.len()
            + background_layer_elements.len(),
    );
    let cursor_count = cursor_elements.len();
    let background_suffix = bottom_elements.len()
        + canvas_line_elements.len()
        + outline_elements.len()
        + canvas_void_elements.len()
        + bg_elements.len()
        + background_layer_elements.len();
    all_elements.extend(cursor_elements);
    all_elements.extend(overlay_elements);
    all_elements.extend(top_elements);
    all_elements.extend(zoomed_pinned);
    all_elements.extend(zoomed_closing);
    all_elements.extend(zoomed_normal);
    all_elements.extend(canvas_layer_elements);
    all_elements.extend(zoomed_widgets);
    all_elements.extend(bottom_elements);
    all_elements.extend(canvas_line_elements);
    all_elements.extend(outline_elements);
    all_elements.extend(canvas_void_elements);
    all_elements.extend(bg_elements);
    all_elements.extend(background_layer_elements);
    let background_start = all_elements.len() - background_suffix;

    if !all_blur_requests.is_empty() {
        #[cfg(feature = "profile-with-tracy")]
        let _blur_span = tracy_client::span!("compose::blur");
        process_blur_requests(
            state,
            renderer,
            output,
            output_scale,
            camera,
            zoom,
            &mut all_elements,
            &all_blur_requests,
            overlay_prefix,
            top_prefix,
            pinned_prefix,
            normal_prefix,
            widget_prefix,
            background_start,
        );
    }

    if blur_enabled {
        let active_ids: std::collections::HashSet<_> = all_blur_requests
            .iter()
            .map(|r| r.surface_id.clone())
            .collect();
        let name = output.name();
        state
            .render
            .blur_cache
            .retain(|(out, id), _| out != &name || active_ids.contains(id));
        if active_ids.is_empty() {
            state.render.remove_blur_caches(&name);
        }
    }

    let error_bar = error_bar::build_error_bar_elements(state, renderer, output);
    if !error_bar.is_empty() {
        all_elements.splice(cursor_count..cursor_count, error_bar);
    }

    all_elements
}

pub type OutlineBufferKey = ([u8; 4], i32, i32);

fn outline_edge_strips(
    outline: Rectangle<i32, Logical>,
    viewport_size: Size<i32, Logical>,
    thickness: i32,
) -> impl Iterator<Item = Rectangle<i32, Logical>> {
    let (loc, size) = (outline.loc, outline.size);
    let edges = [
        Rectangle::new(loc, Size::from((size.w, thickness))),
        Rectangle::new(
            Point::from((loc.x, loc.y + size.h - thickness)),
            Size::from((size.w, thickness)),
        ),
        Rectangle::new(loc, Size::from((thickness, size.h))),
        Rectangle::new(
            Point::from((loc.x + size.w - thickness, loc.y)),
            Size::from((thickness, size.h)),
        ),
    ];
    let viewport = Rectangle::from_size(viewport_size);
    edges
        .into_iter()
        .filter_map(move |e| e.intersection(viewport))
}

fn outline_buffer(
    cache: &mut HashMap<OutlineBufferKey, MemoryRenderBuffer>,
    color: [u8; 4],
    strip: Rectangle<i32, Logical>,
) -> &MemoryRenderBuffer {
    let (w, h) = (strip.size.w, strip.size.h);
    cache.entry((color, w, h)).or_insert_with(|| {
        let pixels: Vec<u8> = vec![color[0], color[1], color[2], color[3]]
            .into_iter()
            .cycle()
            .take((w * h) as usize * 4)
            .collect();

        MemoryRenderBuffer::from_slice(
            &pixels,
            Fourcc::Abgr8888,
            (w, h),
            1,
            Transform::Normal,
            None,
        )
    })
}

fn build_output_outline_elements<R: AsciiRenderer>(
    state: &mut crate::state::AsciiWm,
    renderer: &mut R,
    output: &Output,
    camera: Point<f64, Logical>,
    zoom: f64,
    viewport_size: Size<i32, Logical>,
) -> Vec<OutputRenderElements<R>> {
    let thickness = state.config.output_outline.thickness;
    let opacity = state.config.output_outline.opacity as f32;
    if thickness <= 0 || opacity <= 0.0 {
        state.render.cached_outlines.remove(&output.name());
        return vec![];
    }

    let color = state.config.output_outline.color;
    let scale = output.current_scale().fractional_scale();

    let mut strips: Vec<Rectangle<i32, Logical>> = Vec::new();

    for other in state.space.outputs() {
        if *other == *output {
            continue;
        }
        if state.is_output_visually_fullscreen(other) {
            continue;
        }

        let (other_camera, other_zoom) = state.world_view(other);
        let other_size = crate::state::output_logical_size(other);

        let other_canvas = canvas::visible_canvas_rect(other_camera, other_size, other_zoom);

        let screen = Rectangle::<f64, Logical>::new(
            Point::from((
                (other_canvas.loc.x - camera.x) * zoom,
                (other_canvas.loc.y - camera.y) * zoom,
            )),
            Size::from((other_canvas.size.w * zoom, other_canvas.size.h * zoom)),
        );
        let vp = Rectangle::from_size(viewport_size);
        if !vp.to_f64().overlaps(screen) {
            continue;
        }
        let outline_rect = Rectangle::new(
            (screen.loc.x as i32, screen.loc.y as i32).into(),
            (screen.size.w as i32, screen.size.h as i32).into(),
        );
        if !vp.overlaps(outline_rect) {
            continue;
        }

        strips.extend(outline_edge_strips(outline_rect, viewport_size, thickness));
    }

    let cache = state
        .render
        .cached_outlines
        .entry(output.name())
        .or_default();
    let mut elements = Vec::with_capacity(strips.len());
    let mut live: Vec<OutlineBufferKey> = Vec::with_capacity(strips.len());

    for strip in strips {
        live.push((color, strip.size.w, strip.size.h));
        let buf = outline_buffer(cache, color, strip);

        let loc: Point<f64, Physical> = strip.loc.to_f64().to_physical(scale);
        if let Ok(elem) = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            loc,
            buf,
            Some(opacity),
            None,
            None,
            Kind::Unspecified,
        ) {
            elements.push(OutputRenderElements::Decoration(
                PixelSnapRescaleElement::from_element(
                    elem,
                    Point::<i32, Physical>::from((0, 0)),
                    1.0,
                ),
            ));
        }
    }

    cache.retain(|key, _| live.contains(key));

    elements
}

#[cfg(test)]
mod texel_src_tests {
    use super::*;

    #[test]
    fn texel_src_spans_the_whole_texture_not_the_destination() {
        let logical: Size<i32, Logical> = Size::from((800, 600));
        let scale = 2.0;
        let texels: Size<i32, Physical> = Size::from((
            (logical.w as f64 * scale) as i32,
            (logical.h as f64 * scale) as i32,
        ));

        let src = texel_src(texels);
        assert_eq!(src.loc, Point::from((0.0, 0.0)));
        assert_eq!(src.size.w, texels.w as f64, "src covers every texel across");
        assert_eq!(src.size.h, texels.h as f64, "src covers every texel down");
        assert_ne!(
            src.size.w, logical.w as f64,
            "src must not collapse to the destination extent — that is the bug"
        );
    }

    #[test]
    fn texel_src_handles_a_fractional_scale() {
        let texels: Size<i32, Physical> = Size::from((1200, 900));
        let src = texel_src(texels);
        assert_eq!(src.size.w, 1200.0);
        assert_eq!(src.size.h, 900.0);
    }
}

#[cfg(test)]
mod outline_cache_tests {
    use super::*;

    const WHITE: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];

    fn strips(
        outline: Rectangle<i32, Logical>,
        viewport: Size<i32, Logical>,
    ) -> Vec<Rectangle<i32, Logical>> {
        outline_edge_strips(outline, viewport, 1).collect()
    }

    #[test]
    fn a_fully_visible_outline_yields_four_edges() {
        let viewport = Size::from((1920, 1080));
        let outline = Rectangle::new(Point::from((100, 200)), Size::from((400, 300)));

        let edges = strips(outline, viewport);
        assert_eq!(edges.len(), 4);
        assert_eq!(
            edges[0],
            Rectangle::new(Point::from((100, 200)), Size::from((400, 1)))
        );
        assert_eq!(
            edges[1],
            Rectangle::new(Point::from((100, 499)), Size::from((400, 1)))
        );
        assert_eq!(
            edges[2],
            Rectangle::new(Point::from((100, 200)), Size::from((1, 300)))
        );
        assert_eq!(
            edges[3],
            Rectangle::new(Point::from((499, 200)), Size::from((1, 300)))
        );
    }

    #[test]
    fn edges_are_clipped_to_the_viewport_and_offscreen_ones_dropped() {
        let viewport = Size::from((1920, 1080));
        let outline = Rectangle::new(Point::from((-50, 200)), Size::from((400, 300)));

        let edges = strips(outline, viewport);
        assert_eq!(edges.len(), 3);
        assert_eq!(
            edges[0],
            Rectangle::new(Point::from((0, 200)), Size::from((350, 1)))
        );
        assert_eq!(
            edges[1],
            Rectangle::new(Point::from((0, 499)), Size::from((350, 1)))
        );
        assert_eq!(
            edges[2],
            Rectangle::new(Point::from((349, 200)), Size::from((1, 300)))
        );
    }

    #[test]
    fn panning_a_visible_outline_reuses_every_buffer() {
        let viewport = Size::from((1920, 1080));
        let mut cache = HashMap::new();

        for offset in 0..20 {
            let outline = Rectangle::new(
                Point::from((100 + offset, 200 + offset)),
                Size::from((400, 300)),
            );
            for strip in strips(outline, viewport) {
                outline_buffer(&mut cache, WHITE, strip);
            }
        }

        assert_eq!(
            cache.len(),
            2,
            "one buffer per distinct extent: the horizontal pair and the vertical pair"
        );
    }

    #[test]
    fn a_different_extent_or_colour_gets_its_own_buffer() {
        let mut cache = HashMap::new();
        let strip = Rectangle::new(Point::from((0, 0)), Size::from((400, 1)));

        outline_buffer(&mut cache, WHITE, strip);
        outline_buffer(
            &mut cache,
            WHITE,
            Rectangle::new(Point::from((0, 0)), Size::from((399, 1))),
        );
        assert_eq!(cache.len(), 2, "a clipped strip is a different buffer");

        outline_buffer(&mut cache, [0, 0, 0, 0xFF], strip);
        assert_eq!(
            cache.len(),
            3,
            "colour is baked into the pixels, so it keys"
        );
    }
}
