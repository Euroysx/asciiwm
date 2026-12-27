use smithay::desktop::space::SpaceElement;
use smithay::desktop::{Window, WindowSurfaceType};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Logical, Point, Size};
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;

use std::rc::Rc;

use crate::decorations::{DecorationHit, DecorationKey};
use crate::state::{AsciiWm, FocusTarget, PickTarget, StageWindow, SuspendedWindow};
use asciiwm::canvas::{CanvasLoc, CanvasPos, ScreenPos, screen_space_focus_loc};
use asciiwm::window_ext::WindowExt;

#[derive(Clone)]
pub(crate) enum DecoTarget {
    Client(Window),
    Suspended(Rc<SuspendedWindow>),
}

#[derive(Clone, Copy)]
pub(crate) enum HitKind {
    Content,
    Decoration(DecorationHit),
}

#[derive(Debug)]
pub(crate) enum PinnedChrome {
    Hit(Window, DecorationHit),
    Covered,
    Miss,
}

impl AsciiWm {
    fn any_suspended(&self) -> bool {
        self.stage.windows().any(|w| w.suspended().is_some())
    }

    pub(crate) fn suspended_occludes(
        &self,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> bool {
        self.any_suspended()
            && matches!(
                self.decoration_under(canvas_pos),
                Some((DecoTarget::Suspended(_), _))
            )
    }

    fn fullscreen_on_other_output(
        &self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
        active: &Option<smithay::output::Output>,
    ) -> bool {
        self.find_fullscreen_output_for_surface(surface)
            .is_some_and(|fs| active.as_ref() != Some(&fs))
    }

    fn element_under_skipping(
        &self,
        point: Point<f64, Logical>,
        mut skip: impl FnMut(&Window) -> bool,
    ) -> Option<(&Window, Point<f64, Logical>)> {
        let zoom = self.zoom();
        for entry in self.stage.entries().rev() {
            match entry.window {
                StageWindow::Suspended(_) => {
                    if self
                        .suspended_decoration_hit(entry.window, entry.position, point, zoom)
                        .is_some()
                    {
                        return None;
                    }
                }
                StageWindow::Client(w) => {
                    if skip(w) {
                        continue;
                    }
                    if entry.pinned || self.hidden_by_deferred_adopt(w) {
                        continue;
                    }
                    let render_location = entry.position.to_f64() - w.geometry().loc.to_f64();
                    let mut bbox = w.bbox_with_popups().to_f64();
                    bbox.loc += render_location;
                    if bbox.contains(point) && w.is_in_input_region(&(point - render_location)) {
                        return Some((w, render_location));
                    }
                }
            }
        }
        None
    }

    pub(crate) fn element_under(
        &self,
        point: Point<f64, Logical>,
    ) -> Option<(&Window, Point<f64, Logical>)> {
        let active = self.active_output();
        self.element_under_skipping(point, |w| {
            w.wl_surface()
                .is_some_and(|s| self.fullscreen_on_other_output(&s, &active))
        })
    }

    pub(crate) fn element_under_raw(
        &self,
        point: Point<f64, Logical>,
    ) -> Option<(&Window, Point<f64, Logical>)> {
        self.element_under_skipping(point, |_| false)
    }

    pub(crate) fn topmost_under(
        &self,
        pos: Point<f64, Logical>,
        mut accept: impl FnMut(&StageWindow, HitKind) -> bool,
    ) -> Option<(StageWindow, HitKind)> {
        let active = self.active_output();
        let zoom = self.zoom();

        for entry in self.stage.entries().rev() {
            let element = entry.window;
            match element {
                StageWindow::Suspended(_) => {
                    let Some(hit) = self
                        .pick_band_hit(element, entry.position.to_f64(), pos, zoom)
                        .or_else(|| {
                            self.suspended_decoration_hit(element, entry.position, pos, zoom)
                                .map(HitKind::Decoration)
                        })
                    else {
                        continue;
                    };
                    if accept(element, hit) {
                        return Some((element.clone(), hit));
                    }
                    return None;
                }
                StageWindow::Client(w) => {
                    let Some(wl_surface) = w.wl_surface() else {
                        continue;
                    };
                    let loc = entry.position.to_f64();
                    if entry.pinned
                        || self.fullscreen_on_other_output(&wl_surface, &active)
                        || self.root_hidden_by_deferred_adopt(&wl_surface)
                    {
                        continue;
                    }
                    let render_location = loc - w.geometry().loc.to_f64();

                    if let Some(hit) = self.pick_band_hit(element, loc, pos, zoom)
                        && accept(element, hit)
                    {
                        return Some((element.clone(), hit));
                    }

                    let mut bbox = w.bbox_with_popups().to_f64();
                    bbox.loc += render_location;
                    if bbox.contains(pos)
                        && w.is_in_input_region(&(pos - render_location))
                        && accept(element, HitKind::Content)
                    {
                        return Some((element.clone(), HitKind::Content));
                    }

                    if let Some(hit) = self.decoration_hit_for(element, loc, pos, zoom) {
                        let hit = HitKind::Decoration(hit);
                        if accept(element, hit) {
                            return Some((element.clone(), hit));
                        }
                    }
                }
            }
        }
        None
    }

    pub(crate) fn topmost_client_under(&self, pos: Point<f64, Logical>) -> Option<Window> {
        match self.topmost_under(pos, |_, _| true)? {
            (StageWindow::Client(w), _) => Some(w),
            (StageWindow::Suspended(_), _) => None,
        }
    }

    pub(crate) fn pick_target_under(
        &self,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<(PickTarget, Option<ResizeEdge>)> {
        let (element, hit) = self.topmost_under(canvas_pos, |_, _| true)?;
        if !self.is_canvas_window(&element) {
            return None;
        }
        let edge = match hit {
            HitKind::Decoration(DecorationHit::ResizeBorder(edge)) => Some(edge),
            _ => None,
        };
        let target = match element {
            StageWindow::Suspended(s) => PickTarget::Suspended(s.id),
            StageWindow::Client(w) => PickTarget::Client(w),
        };
        Some((target, edge))
    }

    pub(crate) fn draggable_element_under(
        &self,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<StageWindow> {
        let (element, _) = self.topmost_under(canvas_pos, |_, _| true)?;
        self.is_movable_window(&element).then_some(element)
    }

    pub(crate) fn pinned_element_under(&self, screen_pos: Point<f64, Logical>) -> Option<Window> {
        let (target, _) = self.pinned_window_under(screen_pos, screen_pos)?;
        self.window_for_surface_root(&target.0)
    }

    pub(crate) fn pinned_owner_under(&self, screen_pos: Point<f64, Logical>) -> Option<Window> {
        self.pinned_topmost_under(screen_pos, |_| true)
    }

    pub(super) fn pinned_topmost_under(
        &self,
        screen_pos: Point<f64, Logical>,
        mut accept: impl FnMut(HitKind) -> bool,
    ) -> Option<Window> {
        let output_name = self.pinned_hit_output()?;
        for element in self.stage.windows().rev() {
            let Some(window) = element.client() else {
                continue;
            };
            let Some(p) = self.stage.pin_of(window) else {
                continue;
            };
            if p.output != output_name {
                continue;
            }
            let surface_origin = p.screen_pos - window.geometry().loc;
            let hit = if window
                .surface_under(screen_pos - surface_origin.to_f64(), WindowSurfaceType::ALL)
                .is_some()
            {
                Some(HitKind::Content)
            } else {
                self.decoration_hit_for(element, p.screen_pos.to_f64(), screen_pos, 1.0)
                    .map(HitKind::Decoration)
            };
            if let Some(hit) = hit
                && accept(hit)
            {
                return Some(window.clone());
            }
        }
        None
    }

    pub fn surface_under(
        &self,
        pos: Point<f64, smithay::utils::Logical>,
        widget_filter: Option<bool>,
    ) -> Option<(FocusTarget, Point<f64, smithay::utils::Logical>)> {
        let bar_height = self.config.decorations.title_bar_height;
        let active_output = self.active_output();
        let zoom = self.zoom();

        for entry in self.stage.entries().rev() {
            let Some(window) = entry.window.client() else {
                continue;
            };
            let Some(wl_surface) = window.wl_surface() else {
                continue;
            };
            if entry.pinned {
                continue;
            }
            if self.fullscreen_on_other_output(&wl_surface, &active_output) {
                continue;
            }
            if self.root_hidden_by_deferred_adopt(&wl_surface) {
                continue;
            }
            let rule = asciiwm::config::applied_rule(&wl_surface);
            if let Some(want_widget) = widget_filter {
                let is_widget = rule.as_ref().is_some_and(|r| r.is_widget());
                if is_widget != want_widget {
                    continue;
                }
            }

            let loc = entry.position.to_f64();

            let geom_offset = window.geometry().loc;
            let surface_origin = loc - geom_offset.to_f64();

            if let Some((surface, surface_loc)) =
                window.surface_under(pos - surface_origin, WindowSurfaceType::ALL)
            {
                return Some((FocusTarget(surface), surface_loc.to_f64() + surface_origin));
            }

            let width = window.geometry().size.w;
            if self
                .decorations
                .contains_key(&DecorationKey::Surface(wl_surface.id()))
                && (crate::decorations::close_button_contains(pos, loc, width, bar_height)
                    || crate::decorations::title_bar_contains(pos, loc, width, bar_height))
            {
                return None;
            }
            if self.resize_band_at(entry.window, loc, pos, zoom).is_some() {
                return None;
            }
        }
        None
    }

    fn pinned_hit_output(&self) -> Option<String> {
        self.pinned_hit_output_on(&self.active_output()?)
    }

    fn pinned_hit_output_on(&self, output: &smithay::output::Output) -> Option<String> {
        if !self.stage.has_pinned() || self.is_output_fullscreen(output) {
            return None;
        }
        Some(output.name())
    }

    pub(crate) fn pinned_window_under(
        &self,
        screen_pos: Point<f64, smithay::utils::Logical>,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<(FocusTarget, Point<f64, smithay::utils::Logical>)> {
        let output_name = self.pinned_hit_output()?;
        let bar_height = self.config.decorations.title_bar_height;

        for element in self.stage.windows().rev() {
            let Some(window) = element.client() else {
                continue;
            };
            let Some(wl_surface) = window.wl_surface() else {
                continue;
            };
            let Some(p) = self.stage.pin_of(window) else {
                continue;
            };
            if p.output != output_name {
                continue;
            }
            let surface_origin = p.screen_pos - window.geometry().loc;

            if let Some((surface, surface_loc)) =
                window.surface_under(screen_pos - surface_origin.to_f64(), WindowSurfaceType::ALL)
            {
                let screen_loc = (surface_loc + surface_origin).to_f64();
                let adjusted = screen_space_focus_loc(
                    ScreenPos(screen_loc),
                    CanvasPos(canvas_pos),
                    ScreenPos(screen_pos),
                );
                return Some((FocusTarget(surface), adjusted));
            }

            let width = window.geometry().size.w;
            let origin = p.screen_pos.to_f64();
            if self
                .decorations
                .contains_key(&DecorationKey::Surface(wl_surface.id()))
                && (crate::decorations::close_button_contains(
                    screen_pos, origin, width, bar_height,
                ) || crate::decorations::title_bar_contains(
                    screen_pos, origin, width, bar_height,
                ))
            {
                return None;
            }
            if self
                .resize_band_at(element, origin, screen_pos, 1.0)
                .is_some()
            {
                return None;
            }
        }
        None
    }

    pub(crate) fn pinned_decoration_under(
        &self,
        screen_pos: Point<f64, smithay::utils::Logical>,
    ) -> PinnedChrome {
        match self.active_output() {
            Some(output) => self.pinned_decoration_under_on(&output, screen_pos),
            None => PinnedChrome::Miss,
        }
    }

    pub(crate) fn pinned_decoration_under_on(
        &self,
        output: &smithay::output::Output,
        screen_pos: Point<f64, smithay::utils::Logical>,
    ) -> PinnedChrome {
        use crate::decorations::DecorationHit;
        let Some(output_name) = self.pinned_hit_output_on(output) else {
            return PinnedChrome::Miss;
        };
        let bar_height = self.config.decorations.title_bar_height;

        for element in self.stage.windows().rev() {
            let Some(window) = element.client() else {
                continue;
            };
            let Some(wl_surface) = window.wl_surface() else {
                continue;
            };
            let Some(p) = self.stage.pin_of(window) else {
                continue;
            };
            if p.output != output_name {
                continue;
            }
            let loc = p.screen_pos.to_f64();
            let surface_origin = loc - window.geometry().loc.to_f64();
            let local = screen_pos - surface_origin;

            if window
                .surface_under(
                    local,
                    WindowSurfaceType::POPUP | WindowSurfaceType::SUBSURFACE,
                )
                .is_some()
            {
                return PinnedChrome::Covered;
            }

            let width = window.geometry().size.w;
            if self
                .decorations
                .contains_key(&DecorationKey::Surface(wl_surface.id()))
            {
                if crate::decorations::close_button_contains(screen_pos, loc, width, bar_height) {
                    return PinnedChrome::Hit(window.clone(), DecorationHit::CloseButton);
                }
                if crate::decorations::title_bar_contains(screen_pos, loc, width, bar_height) {
                    return PinnedChrome::Hit(window.clone(), DecorationHit::TitleBar);
                }
            }
            if let Some(hit) = self.resize_band_at(element, loc, screen_pos, 1.0) {
                return PinnedChrome::Hit(window.clone(), hit);
            }

            if window
                .surface_under(
                    local,
                    WindowSurfaceType::TOPLEVEL | WindowSurfaceType::SUBSURFACE,
                )
                .is_some()
            {
                return PinnedChrome::Covered;
            }
        }
        PinnedChrome::Miss
    }

    pub(crate) fn decoration_under(
        &self,
        pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<(DecoTarget, DecorationHit)> {
        let active = self.active_output();
        let zoom = self.zoom();

        for entry in self.stage.entries().rev() {
            let window = match entry.window {
                StageWindow::Suspended(s) => {
                    if let Some(hit) =
                        self.suspended_decoration_hit(entry.window, entry.position, pos, zoom)
                    {
                        return Some((DecoTarget::Suspended(s.clone()), hit));
                    }
                    continue;
                }
                StageWindow::Client(w) => w,
            };
            let Some(wl_surface) = window.wl_surface() else {
                continue;
            };
            if entry.pinned {
                continue;
            }
            if self.fullscreen_on_other_output(&wl_surface, &active) {
                continue;
            }
            if self.root_hidden_by_deferred_adopt(&wl_surface) {
                continue;
            }
            let loc = entry.position.to_f64();
            let surface_origin = loc - window.geometry().loc.to_f64();
            let local = pos - surface_origin;

            if window
                .surface_under(
                    local,
                    WindowSurfaceType::POPUP | WindowSurfaceType::SUBSURFACE,
                )
                .is_some()
            {
                return None;
            }

            if let Some(hit) = self.decoration_hit_for(entry.window, loc, pos, zoom) {
                return Some((DecoTarget::Client(window.clone()), hit));
            }

            if window
                .surface_under(
                    local,
                    WindowSurfaceType::TOPLEVEL | WindowSurfaceType::SUBSURFACE,
                )
                .is_some()
            {
                return None;
            }
        }
        None
    }

    fn decoration_hit_for(
        &self,
        element: &StageWindow,
        loc: Point<f64, Logical>,
        pos: Point<f64, Logical>,
        zoom: f64,
    ) -> Option<DecorationHit> {
        let wl_surface = element.wl_surface()?;

        if self
            .decorations
            .contains_key(&DecorationKey::Surface(wl_surface.id()))
        {
            let bar_height = self.config.decorations.title_bar_height;
            let width = element.geometry().size.w;
            if crate::decorations::close_button_contains(pos, loc, width, bar_height) {
                return Some(DecorationHit::CloseButton);
            }
            if crate::decorations::title_bar_contains(pos, loc, width, bar_height) {
                return Some(DecorationHit::TitleBar);
            }
        }
        self.resize_band_at(element, loc, pos, zoom)
    }

    fn pick_band_hit(
        &self,
        element: &StageWindow,
        loc: Point<f64, Logical>,
        pos: Point<f64, Logical>,
        zoom: f64,
    ) -> Option<HitKind> {
        if !(self.config.resize_on_border && self.pick_mode_at(zoom)) || element.is_widget() {
            return None;
        }
        self.resize_band_at(element, loc, pos, zoom)
            .map(HitKind::Decoration)
    }

    fn resize_band_at(
        &self,
        element: &StageWindow,
        loc: Point<f64, Logical>,
        pos: Point<f64, Logical>,
        zoom: f64,
    ) -> Option<DecorationHit> {
        let (size, bar) = self.band_frame(element);
        let band = f64::from(asciiwm::config::DecorationConfig::RESIZE_BORDER_WIDTH) / zoom;
        let pick = self.pick_mode_at(zoom);
        let reach = self.ring_width(band, f64::from(self.widest_border));
        if let Some(edge) = crate::decorations::resize_edge_at(pos, loc, size, bar, reach) {
            if pick && !element.is_widget() {
                return None;
            }
            let border = self.drawn_border(element);
            let ring = self.ring_width(band, border);
            crate::decorations::resize_edge_at(pos, loc, size, bar, ring)?;
            let on_border =
                crate::decorations::resize_edge_at(pos, loc, size, bar, border).is_some();
            let hit = if on_border {
                DecorationHit::Border(self.config.resize_on_border.then_some(edge))
            } else {
                DecorationHit::ResizeBorder(edge)
            };
            return (self.has_resize_band(element, size)
                && !self.neighbour_takes(element, loc, pos, pick, band, on_border))
            .then_some(hit);
        }
        let edge = (pick && self.config.resize_on_border)
            .then(|| crate::decorations::inner_resize_edge_at(pos, loc, size, bar, band))
            .flatten()?;
        (!element.is_widget() && self.has_resize_band(element, size))
            .then_some(DecorationHit::ResizeBorder(edge))
    }

    fn ring_width(&self, band: f64, border: f64) -> f64 {
        if self.config.resize_on_border {
            band.max(border)
        } else {
            border
        }
    }

    fn ring_holds(
        &self,
        element: &StageWindow,
        loc: Point<f64, Logical>,
        pos: Point<f64, Logical>,
        band: f64,
    ) -> bool {
        let (size, bar) = self.band_frame(element);
        let ring = self.ring_width(band, self.drawn_border(element));
        crate::decorations::resize_edge_at(pos, loc, size, bar, ring).is_some()
    }

    fn border_holds(
        &self,
        element: &StageWindow,
        loc: Point<f64, Logical>,
        pos: Point<f64, Logical>,
        pick: bool,
    ) -> bool {
        if self.widest_border == 0 {
            return false;
        }
        let (size, bar) = self.band_frame(element);
        let widest = f64::from(self.widest_border);
        crate::decorations::resize_edge_at(pos, loc, size, bar, widest).is_some()
            && crate::decorations::resize_edge_at(pos, loc, size, bar, self.drawn_border(element))
                .is_some()
            && self.has_resize_band(element, size)
            && !(pick && !element.is_widget())
    }

    fn drawn_border(&self, element: &StageWindow) -> f64 {
        if self.widest_border == 0 {
            0.0
        } else {
            f64::from(self.element_border_width(element))
        }
    }

    fn band_frame(&self, element: &StageWindow) -> (Size<i32, Logical>, i32) {
        let bar = self.config.decorations.title_bar_height;
        match element {
            StageWindow::Suspended(s) => (s.size.get(), bar),
            StageWindow::Client(w) => (
                w.geometry().size,
                if self.in_our_frame(w) { bar } else { 0 },
            ),
        }
    }

    fn in_our_frame(&self, window: &Window) -> bool {
        window.wl_surface().is_some_and(|s| {
            self.decorations
                .contains_key(&DecorationKey::Surface(s.id()))
        })
    }

    fn has_resize_band(&self, element: &StageWindow, size: Size<i32, Logical>) -> bool {
        if size.is_empty() {
            return false;
        }
        match element {
            StageWindow::Suspended(_) => true,
            StageWindow::Client(w) => {
                !w.widget_is_immovable() && (self.in_our_frame(w) || !self.is_window_fullscreen(w))
            }
        }
    }

    fn neighbour_takes(
        &self,
        owner: &StageWindow,
        loc: Point<f64, Logical>,
        pos: Point<f64, Logical>,
        pick: bool,
        band: f64,
        on_border: bool,
    ) -> bool {
        if self.stage.is_pinned(owner) {
            return false;
        }
        let (size, bar) = self.band_frame(owner);
        let frame = crate::decorations::frame_rect(loc, size, bar);
        let distance = crate::decorations::frame_distance(frame, pos);
        let mut above_owner = false;
        let mut others = Vec::new();
        for entry in self.stage.entries() {
            if entry.window == owner {
                above_owner = true;
                continue;
            }
            if entry.pinned
                || self.is_window_fullscreen(entry.window)
                || self.hidden_by_deferred_adopt(entry.window)
            {
                continue;
            }
            let (size, bar) = self.band_frame(entry.window);
            let origin = entry.position.to_f64();
            let other = crate::decorations::frame_rect(origin, size, bar);
            others.push((entry.window, size, other, above_owner, origin));
        }
        others.iter().any(|&(element, size, other, above, origin)| {
            if other.overlaps(frame) {
                return false;
            }
            let drawn_here = other.contains(pos) || self.border_holds(element, origin, pos, pick);
            if on_border {
                return drawn_here && {
                    let owner_is_widget = owner.is_widget();
                    if element.is_widget() == owner_is_widget {
                        above
                    } else {
                        owner_is_widget
                    }
                };
            }
            if drawn_here {
                return true;
            }
            let other_distance = crate::decorations::frame_distance(other, pos);
            (other_distance < distance || (other_distance == distance && above))
                && self.has_resize_band(element, size)
                && !(pick && !element.is_widget())
                && !others
                    .iter()
                    .any(|&(_, _, third, ..)| third.contains(pos) && !third.overlaps(other))
                && self.ring_holds(element, origin, pos, band)
        })
    }

    pub(super) fn resize_margin_under(&self, pos: Point<f64, Logical>) -> bool {
        let active = self.active_output();
        let zoom = self.zoom();

        self.stage.entries().any(|entry| {
            if let StageWindow::Client(w) = entry.window {
                let Some(wl_surface) = w.wl_surface() else {
                    return false;
                };
                if entry.pinned
                    || self.fullscreen_on_other_output(&wl_surface, &active)
                    || self.root_hidden_by_deferred_adopt(&wl_surface)
                {
                    return false;
                }
            }
            self.resize_band_at(entry.window, entry.position.to_f64(), pos, zoom)
                .is_some()
        })
    }

    #[cfg(test)]
    pub(crate) fn pinned_resize_margin_under(
        &self,
        screen_pos: Point<f64, Logical>,
    ) -> Option<Window> {
        let output_name = self.pinned_hit_output()?;
        self.stage
            .windows()
            .rev()
            .find(|&element| {
                self.stage.pin_of(element).is_some_and(|p| {
                    p.output == output_name
                        && self
                            .resize_band_at(element, p.screen_pos.to_f64(), screen_pos, 1.0)
                            .is_some()
                })
            })
            .and_then(|element| element.client())
            .cloned()
    }

    #[cfg(test)]
    pub(crate) fn ring_owners_at(&self, pos: Point<f64, Logical>) -> Vec<StageWindow> {
        let zoom = self.zoom();
        self.stage
            .entries()
            .filter(|entry| {
                !entry.pinned
                    && self
                        .resize_band_at(entry.window, entry.position.to_f64(), pos, zoom)
                        .is_some()
            })
            .map(|entry| entry.window.clone())
            .collect()
    }

    fn suspended_decoration_hit(
        &self,
        element: &StageWindow,
        loc: CanvasLoc,
        pos: Point<f64, smithay::utils::Logical>,
        zoom: f64,
    ) -> Option<DecorationHit> {
        let StageWindow::Suspended(s) = element else {
            return None;
        };
        let size = s.size.get();
        let bar = self.config.decorations.title_bar_height;
        let loc = loc.to_f64();

        if crate::decorations::close_button_contains(pos, loc, size.w, bar) {
            return Some(DecorationHit::CloseButton);
        }
        if crate::decorations::title_bar_contains(pos, loc, size.w, bar) {
            return Some(DecorationHit::TitleBar);
        }
        let in_body = pos.x >= loc.x
            && pos.x < loc.x + size.w as f64
            && pos.y >= loc.y
            && pos.y < loc.y + size.h as f64;
        if in_body {
            let chrome = s.chrome.borrow();
            for r in [chrome.label_rect, chrome.relaunch_line_rect]
                .into_iter()
                .flatten()
            {
                let lx = loc.x + r.loc.x as f64;
                let ly = loc.y + r.loc.y as f64;
                if pos.x >= lx
                    && pos.x < lx + r.size.w as f64
                    && pos.y >= ly
                    && pos.y < ly + r.size.h as f64
                {
                    return Some(DecorationHit::Label);
                }
            }
            return Some(DecorationHit::Body);
        }
        self.resize_band_at(element, loc, pos, zoom)
    }

    pub(crate) fn canvas_layer_under(
        &self,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<(FocusTarget, Point<f64, smithay::utils::Logical>)> {
        for idx in self.canvas_layer_indices_sorted() {
            let cl = &self.canvas_layers[idx];
            let Some(pos) = cl.position.map(CanvasLoc::to_f64) else {
                continue;
            };
            let surface_local = canvas_pos - pos;
            if let Some((wl_surface, sub_loc)) = cl
                .surface
                .surface_under(surface_local, WindowSurfaceType::ALL)
            {
                return Some((FocusTarget(wl_surface), sub_loc.to_f64() + pos));
            }
        }
        None
    }

    pub(crate) fn layer_surface_under(
        &self,
        screen_pos: Point<f64, smithay::utils::Logical>,
        canvas_pos: Point<f64, smithay::utils::Logical>,
        layers: &[WlrLayer],
    ) -> Option<(FocusTarget, Point<f64, smithay::utils::Logical>)> {
        let output = self.active_output()?;
        for &layer in layers {
            for (surface, geo) in self.layers_on_sorted(&output, layer) {
                let surface_local = screen_pos - geo.loc.to_f64();
                if let Some((wl_surface, sub_loc)) =
                    surface.surface_under(surface_local, WindowSurfaceType::ALL)
                {
                    let screen_loc = (sub_loc + geo.loc).to_f64();
                    let adjusted = screen_space_focus_loc(
                        ScreenPos(screen_loc),
                        CanvasPos(canvas_pos),
                        ScreenPos(screen_pos),
                    );
                    return Some((FocusTarget(wl_surface), adjusted));
                }
            }
        }
        None
    }

    pub(crate) fn layer_above_windows_under(
        &self,
        screen_pos: Point<f64, smithay::utils::Logical>,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<(FocusTarget, Point<f64, smithay::utils::Logical>)> {
        let above: &[WlrLayer] = if self.is_fullscreen() {
            &[WlrLayer::Overlay]
        } else {
            &[WlrLayer::Overlay, WlrLayer::Top]
        };
        self.layer_surface_under(screen_pos, canvas_pos, above)
    }
}
