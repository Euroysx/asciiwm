use smithay::backend::renderer::element::{
    Kind,
    surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
};
use smithay::desktop::PopupManager;
use smithay::output::Output;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;

use super::blur::{BlurLayer, BlurRequestData};
use super::elements::{OutputRenderElements, painted_rect};
use super::renderer::AsciiRenderer;

#[allow(clippy::too_many_arguments)]
fn push_layer_chrome<R: AsciiRenderer>(
    target: &mut Vec<OutputRenderElements<R>>,
    state: &mut crate::state::AsciiWm,
    applied: Option<&asciiwm::config::AppliedWindowRule>,
    surface_id: ObjectId,
    surface_elements: Vec<WaylandSurfaceRenderElement<R>>,
    popup_elements: Vec<WaylandSurfaceRenderElement<R>>,
    inner_logical: Rectangle<f64, Logical>,
    opacity: f64,
    scale: Scale<f64>,
    output_scale: f64,
    zoom: f64,
    mut push_plain: impl FnMut(&mut Vec<OutputRenderElements<R>>, Vec<WaylandSurfaceRenderElement<R>>),
) -> (usize, usize) {
    let border_width = applied.and_then(|r| r.border_width).unwrap_or(0);
    let corner_radius = applied.and_then(|r| r.corner_radius).unwrap_or(0);
    let shadow_enabled = applied.and_then(|r| r.shadow).unwrap_or(false);
    let border_color = applied
        .and_then(|r| r.border_color)
        .unwrap_or(state.config.decorations.border_color);

    let has_content = !surface_elements.is_empty();
    let chrome_start = target.len();
    push_plain(target, popup_elements);

    if (border_width > 0 || corner_radius > 0)
        && let Some(ccs) = state.render.corner_clip_shader.as_ref()
    {
        let r = corner_radius as f32;
        super::push_corner_clipped_elements(
            target,
            surface_elements,
            &super::ClipProgram::plain(ccs),
            inner_logical,
            [r, r, r, r],
            zoom,
            output_scale,
            None,
        );
    } else {
        push_plain(target, surface_elements);
    }
    let chrome_count = target.len() - chrome_start;

    if has_content {
        super::chrome::push_border_and_shadow(
            target,
            &mut state.render,
            crate::decorations::DecorationKey::Surface(surface_id),
            inner_logical,
            &super::chrome::BorderAndShadow {
                border_width,
                corner_radius,
                shadow: shadow_enabled,
                border_color,
                focused: false,
            },
            opacity,
            scale,
            zoom,
            None,
        );
    }

    (chrome_count, target.len() - chrome_start - chrome_count)
}

fn collect_layer_popup_elements<R: AsciiRenderer>(
    renderer: &mut R,
    parent: &WlSurface,
    parent_loc: Point<i32, Physical>,
    scale: Scale<f64>,
    opacity: f32,
) -> Vec<WaylandSurfaceRenderElement<R>> {
    let mut popups = Vec::new();
    for (popup, popup_offset) in PopupManager::popups_for_surface(parent) {
        let offset: Point<i32, Physical> =
            (popup_offset - popup.geometry().loc).to_physical_precise_round(scale);
        popups.extend(render_elements_from_surface_tree::<
            _,
            WaylandSurfaceRenderElement<R>,
        >(
            renderer,
            popup.wl_surface(),
            parent_loc + offset,
            scale,
            opacity,
            Kind::Unspecified,
        ));
    }
    popups
}

pub(super) fn build_canvas_layer_elements<R: AsciiRenderer>(
    state: &mut crate::state::AsciiWm,
    renderer: &mut R,
    output_scale: f64,
    camera: Point<f64, Logical>,
    zoom: f64,
    visible_rect: Rectangle<f64, Logical>,
) -> Vec<OutputRenderElements<R>> {
    let scale: Scale<f64> = output_scale.into();
    let mut elements = Vec::new();

    for idx in state.canvas_layer_indices_sorted() {
        let (surface_id, inner_logical, physical_loc, nudge) = {
            let cl = &state.canvas_layers[idx];
            let Some(pos) = cl.position else {
                continue;
            };
            let bbox = cl.surface.bbox();
            if bbox.size.w <= 0 || bbox.size.h <= 0 {
                continue;
            }
            let mut canvas_bbox = cl.surface.bbox_with_popups().to_f64();
            canvas_bbox.loc += pos.to_f64();
            if !visible_rect.overlaps(canvas_bbox) {
                continue;
            }
            let rel_x = pos.x() - camera.x;
            let rel_y = pos.y() - camera.y;
            let render_loc = Point::<f64, Logical>::from((rel_x, rel_y));
            let physical_loc = render_loc.to_physical_precise_round(output_scale);
            let nudge = super::zoom_pixel_offset(render_loc, scale, zoom);
            let inner_logical: Rectangle<f64, Logical> = Rectangle::new(
                (rel_x + bbox.loc.x as f64, rel_y + bbox.loc.y as f64).into(),
                (bbox.size.w as f64, bbox.size.h as f64).into(),
            );
            (
                cl.surface.wl_surface().id(),
                inner_logical,
                physical_loc,
                nudge,
            )
        };

        let applied = state.canvas_layer_applied_rule(idx);
        let opacity = applied.as_ref().and_then(|r| r.opacity).unwrap_or(1.0);

        let wl_surface = state.canvas_layers[idx].surface.wl_surface().clone();
        let surface_elements = render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(
            renderer,
            &wl_surface,
            physical_loc,
            scale,
            opacity as f32,
            Kind::Unspecified,
        );
        let popup_elements = collect_layer_popup_elements(
            renderer,
            &wl_surface,
            physical_loc,
            scale,
            opacity as f32,
        );

        let start = elements.len();
        let _ = push_layer_chrome(
            &mut elements,
            state,
            applied.as_ref(),
            surface_id,
            surface_elements,
            popup_elements,
            inner_logical,
            opacity,
            scale,
            output_scale,
            zoom,
            |target, elems| super::push_plain_elements(target, elems, zoom, None),
        );
        super::nudge_run(&mut elements[start..], nudge);
    }

    elements
}

pub(super) fn build_layer_elements<R: AsciiRenderer>(
    state: &mut crate::state::AsciiWm,
    output: &Output,
    renderer: &mut R,
    layer: WlrLayer,
    blur_layer_tag: Option<BlurLayer>,
) -> (Vec<OutputRenderElements<R>>, Vec<BlurRequestData>) {
    let output_scale = output.current_scale().fractional_scale();
    let scale: Scale<f64> = output_scale.into();
    let mut elements = Vec::new();
    let mut blur_requests = Vec::new();

    let blur_enabled = blur_layer_tag.is_some()
        && state.render.blur_down_shader.is_some()
        && state.render.blur_up_shader.is_some()
        && state.render.blur_mask_shader.is_some();

    let layer_surfaces = state.layers_on_sorted(output, layer);

    for (surface, geo) in layer_surfaces {
        let loc = geo.loc.to_physical_precise_round(output_scale);

        let applied = state.config.resolve_window_rules(surface.namespace(), "");
        let opacity = applied.as_ref().and_then(|r| r.opacity).unwrap_or(1.0);

        let wl_surface = surface.wl_surface();
        let surface_elements = render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(
            renderer,
            wl_surface,
            loc,
            scale,
            opacity as f32,
            Kind::Unspecified,
        );
        let surface_has_buffer = !surface_elements.is_empty();
        let popup_elements =
            collect_layer_popup_elements(renderer, wl_surface, loc, scale, opacity as f32);

        let surface_id = wl_surface.id();
        let inner_logical: Rectangle<f64, Logical> = Rectangle::new(
            (geo.loc.x as f64, geo.loc.y as f64).into(),
            (geo.size.w as f64, geo.size.h as f64).into(),
        );

        let elem_start = elements.len();
        let (chrome_count, trailing_chrome) = push_layer_chrome(
            &mut elements,
            state,
            applied.as_ref(),
            surface_id,
            surface_elements,
            popup_elements,
            inner_logical,
            opacity,
            scale,
            output_scale,
            1.0,
            |target, elems| target.extend(elems.into_iter().map(OutputRenderElements::Layer)),
        );

        if blur_enabled
            && let Some(layer_tag) = blur_layer_tag
            && surface_has_buffer
        {
            let rule_blur = applied.as_ref().is_some_and(|r| r.blur);
            let client_blur_rects = with_states(surface.wl_surface(), |s| {
                crate::handlers::background_effect::get_cached_blur_region(s)
            });
            let client_blur = client_blur_rects.as_ref().is_some_and(|r| !r.is_empty());

            if rule_blur || client_blur {
                let screen_rect = painted_rect(geo.to_f64(), scale);

                let region_rects = if client_blur {
                    let rects = client_blur_rects.as_ref().unwrap();
                    let win_bounds: Rectangle<i32, Physical> =
                        Rectangle::from_size(screen_rect.size);
                    let mut out: Vec<Rectangle<i32, Physical>> = Vec::with_capacity(rects.len());
                    for r in rects.iter() {
                        let x1 = (r.loc.x as f64 * output_scale).round() as i32;
                        let y1 = (r.loc.y as f64 * output_scale).round() as i32;
                        let x2 = ((r.loc.x + r.size.w) as f64 * output_scale).round() as i32;
                        let y2 = ((r.loc.y + r.size.h) as f64 * output_scale).round() as i32;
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

                let skip_clipped_out = client_blur && region_rects.is_none() && !rule_blur;

                if !skip_clipped_out {
                    blur_requests.push(BlurRequestData {
                        surface_id: surface.wl_surface().id(),
                        screen_rect,
                        elem_start,
                        elem_count: chrome_count,
                        trailing_chrome,
                        layer: layer_tag,
                        region_rects,
                        full_size: screen_rect.size,
                        clip_offset: Point::default(),
                    });
                }
            }
        }
    }

    (elements, blur_requests)
}
