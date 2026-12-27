use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::{AsRenderElements, Kind};
use smithay::desktop::{PopupManager, Window};
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale};

use super::chrome::{WindowChrome, barred_inner, push_border_and_shadow, push_title_bar};
use super::elements::corner_round_rect;
use super::renderer::AsciiRenderer;
use super::{
    OutputRenderElements, WindowRenderAnimation, nudge_run, painted_rect,
    push_corner_clipped_elements, push_plain_elements, zoom_pixel_offset,
};
use crate::state::RenderCache;

pub(super) struct WindowPlacement {
    pub render_loc: Point<f64, Logical>,
    pub scale: Scale<f64>,
    pub zoom: f64,
    pub animation: Option<WindowRenderAnimation>,
    pub opacity: f64,
    pub chrome_opacity: f64,
    pub focused: bool,
}

pub(super) struct WindowRun {
    pub start: usize,
    pub head: usize,
    pub trailing: usize,
    pub shown: Rectangle<i32, Physical>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_window<R: AsciiRenderer>(
    target: &mut Vec<OutputRenderElements<R>>,
    renderer: &mut R,
    render: &mut RenderCache,
    title_bar: Option<&MemoryRenderBuffer>,
    window: &Window,
    chrome: &WindowChrome,
    place: &WindowPlacement,
    overlay: Option<OutputRenderElements<R>>,
) -> WindowRun {
    let start = target.len();
    let loc_phys: Point<i32, Physical> = place.render_loc.to_physical_precise_round(place.scale);
    let (elems, popups) = surface_elements(
        renderer,
        window,
        loc_phys,
        place.scale,
        place.opacity as f32,
    );
    let geo = window.geometry();

    push_plain_elements(target, popups, place.zoom, place.animation);
    if chrome.drawn().ssd_bar
        && let Some(buffer) = title_bar
    {
        push_title_bar(
            target,
            renderer,
            buffer,
            loc_phys,
            geo.size.w,
            chrome.bar(),
            place.chrome_opacity,
            place.scale,
            place.zoom,
            place.animation,
        );
    }
    let overlay_at = target.len();

    let geometry = Rectangle::new(
        Point::<f64, Logical>::from((
            place.render_loc.x + geo.loc.x as f64,
            place.render_loc.y + geo.loc.y as f64,
        )),
        (geo.size.w as f64, geo.size.h as f64).into(),
    );
    let clipped = match (chrome.content_clip(), render.clip_program(chrome.ink())) {
        (Some(radii), Some(shader)) => {
            push_corner_clipped_elements(
                target,
                elems,
                &shader,
                geometry,
                radii,
                place.zoom,
                place.scale.x,
                place.animation,
            );
            true
        }
        _ => {
            push_plain_elements(target, elems, place.zoom, place.animation);
            false
        }
    };

    let framed = chrome.drawn().ssd_bar || clipped;
    let inner = if chrome.drawn().ssd_bar {
        barred_inner(place.render_loc, geo.size, chrome.bar(), place.scale)
    } else {
        geometry
    };
    let trailing = if framed {
        push_border_and_shadow(
            target,
            render,
            chrome.key().clone(),
            inner,
            &chrome.border_and_shadow(place.focused),
            place.chrome_opacity,
            place.scale,
            place.zoom,
            place.animation,
        )
    } else {
        0
    };

    if let Some(overlay) = overlay {
        target.insert(overlay_at, overlay);
    }
    let nudge = zoom_pixel_offset(place.render_loc, place.scale, place.zoom);
    nudge_run(&mut target[start..], nudge);
    let shown = if framed {
        painted_rect(inner, place.scale).to_f64()
    } else {
        Rectangle::new(
            loc_phys.to_f64() + geo.loc.to_f64().to_physical(place.scale),
            geo.size.to_f64().to_physical(place.scale),
        )
    };
    let mut shown = corner_round_rect(shown, Scale::from(place.zoom));
    shown.loc += nudge;
    WindowRun {
        start,
        head: target.len() - start - trailing,
        trailing,
        shown,
    }
}

fn surface_elements<R: AsciiRenderer>(
    renderer: &mut R,
    window: &Window,
    loc_phys: Point<i32, Physical>,
    scale: Scale<f64>,
    alpha: f32,
) -> (
    Vec<WaylandSurfaceRenderElement<R>>,
    Vec<WaylandSurfaceRenderElement<R>>,
) {
    let Some(toplevel) = window.toplevel() else {
        let elems = window
            .render_elements::<WaylandSurfaceRenderElement<R>>(renderer, loc_phys, scale, alpha);
        return (elems, Vec::new());
    };
    let root = toplevel.wl_surface();
    let top = render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(
        renderer,
        root,
        loc_phys,
        scale,
        alpha,
        Kind::Unspecified,
    );
    let mut popups: Vec<WaylandSurfaceRenderElement<R>> = Vec::new();
    for (popup, popup_offset) in PopupManager::popups_for_surface(root) {
        let offset: Point<i32, Physical> = (window.geometry().loc + popup_offset
            - popup.geometry().loc)
            .to_physical_precise_round(scale);
        popups.extend(render_elements_from_surface_tree::<
            _,
            WaylandSurfaceRenderElement<R>,
        >(
            renderer,
            popup.wl_surface(),
            loc_phys + offset,
            scale,
            alpha,
            Kind::Unspecified,
        ));
    }
    (top, popups)
}
