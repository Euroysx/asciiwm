use std::collections::HashSet;
use std::time::Duration;

use crate::surface_tree::focus_belongs_to_window;
use asciiwm::canvas::{
    CanvasPos, ScreenPos, canvas_to_screen, closest_point_on_rect, grid_step, leading_edge_camera,
    minimal_reveal_camera, screen_to_canvas,
};
use asciiwm::layout::snap::SnapRect;
use asciiwm::window_ext::WindowExt;
use smithay::{
    desktop::Window,
    output::Output,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge,
        wayland_server::{Resource, protocol::wl_surface::WlSurface},
    },
    utils::{IsAlive, Logical, Point},
    wayland::seat::WaylandFocus,
};

use super::{
    AsciiWm, PendingClickNavigate, PendingPick, PickTarget, StageWindow, ZoomAnimationAnchor,
    output_state,
};

pub(crate) const CLICK_NAVIGATE_SLOP: f64 = 5.0;

const ACTIVATION_VISIBLE_THRESHOLD: f64 = 1.0;

const ACTIVATION_ONSCREEN_THRESHOLD: f64 = f64::EPSILON;

const IN_VIEW_NOISE: f64 = 1e-6;

fn in_view_noise(camera: f64, zoom: f64) -> f64 {
    IN_VIEW_NOISE.max(4.0 * zoom * grid_step(camera))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavZoom {
    Reset,
    Keep,
    RestoreFillElseReset,
}

impl NavZoom {
    pub fn from_reset(reset_zoom: bool) -> Self {
        if reset_zoom { Self::Reset } else { Self::Keep }
    }

    fn resets_zoom(self) -> bool {
        match self {
            Self::Reset | Self::RestoreFillElseReset => true,
            Self::Keep => false,
        }
    }

    fn restores_fill(self) -> bool {
        matches!(self, Self::RestoreFillElseReset)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealPan {
    Park(NavZoom),
    Minimal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MinimalPan {
    Whole,
    LeadingEdge { horizontal: bool, forward: bool },
}

impl AsciiWm {
    pub fn navigate_to_window(&mut self, window: &Window, zoom: NavZoom) {
        if let Some(output) = self.active_output() {
            self.navigate_to_window_on(window, &output, zoom);
        }
    }

    pub fn navigate_to_element(&mut self, element: &StageWindow, zoom: NavZoom) {
        match element {
            StageWindow::Client(w) => self.navigate_to_window(w, zoom),
            StageWindow::Suspended(s) => self.center_on_suspended(s.id, zoom.resets_zoom()),
        }
    }

    pub fn reveal_element(&mut self, element: &StageWindow, pan: RevealPan) {
        let (camera, zoom) = self.landing_view();
        if self.window_fully_in_view_at(element, camera, zoom) {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            self.raise_and_focus_element(element, serial);
            self.hover_follows_camera = false;
            return;
        }
        match pan {
            RevealPan::Park(nav_zoom) => self.navigate_to_element(element, nav_zoom),
            RevealPan::Minimal => {
                if let Some(frame) = self.reveal_frame(element) {
                    self.pan_minimally_to_element(element, &frame, camera, zoom, MinimalPan::Whole);
                }
            }
        }
    }

    pub(super) fn minimal_pan_moves(
        &self,
        element: &StageWindow,
        frame: &SnapRect,
        camera: Point<f64, Logical>,
        zoom: f64,
        pan: MinimalPan,
    ) -> bool {
        let Some(output) = self.active_output() else {
            return false;
        };
        let target = self.minimal_pan_camera(&output, element, frame, camera, zoom, pan);
        (target.x - camera.x).abs() * zoom > in_view_noise(camera.x, zoom)
            || (target.y - camera.y).abs() * zoom > in_view_noise(camera.y, zoom)
    }

    fn minimal_pan_camera(
        &self,
        output: &Output,
        element: &StageWindow,
        frame: &SnapRect,
        camera: Point<f64, Logical>,
        zoom: f64,
        pan: MinimalPan,
    ) -> Point<f64, Logical> {
        let border = self.element_chrome(element).border;
        let inset = self
            .config
            .outer_frame_inset(&output.name(), border)
            .max(0.0);
        let usable = self.usable_area_on(output);
        match pan {
            MinimalPan::Whole => minimal_reveal_camera(frame, camera, zoom, usable, inset),
            MinimalPan::LeadingEdge {
                horizontal,
                forward,
            } => leading_edge_camera(frame, camera, zoom, usable, inset, horizontal, forward),
        }
    }

    pub(super) fn pan_minimally_to_element(
        &mut self,
        element: &StageWindow,
        frame: &SnapRect,
        camera: Point<f64, Logical>,
        zoom: f64,
        pan: MinimalPan,
    ) {
        if self.hidden_by_deferred_adopt(element) {
            return;
        }
        let Some(output) = self.active_output() else {
            return;
        };
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        self.raise_and_focus_element(element, serial);
        self.hover_follows_camera = false;

        let target = self.minimal_pan_camera(&output, element, frame, camera, zoom, pan);

        let (anchor, anchor_screen) = match pan {
            MinimalPan::Whole => {
                let center = Point::from((
                    (frame.x_low + frame.x_high) / 2.0,
                    (frame.y_low + frame.y_high) / 2.0,
                ));
                let center_screen =
                    Point::from(((center.x - target.x) * zoom, (center.y - target.y) * zoom));
                (center, center_screen)
            }
            MinimalPan::LeadingEdge {
                horizontal,
                forward,
            } => {
                let held =
                    output_state(&output)
                        .zoom_animation_anchor
                        .unwrap_or(ZoomAnimationAnchor {
                            canvas: camera,
                            screen: Point::from((0.0, 0.0)),
                        });
                if horizontal {
                    let edge = if forward { frame.x_high } else { frame.x_low };
                    (
                        Point::from((edge, held.canvas.y)),
                        Point::from(((edge - target.x) * zoom, held.screen.y)),
                    )
                } else {
                    let edge = if forward { frame.y_high } else { frame.y_low };
                    (
                        Point::from((held.canvas.x, edge)),
                        Point::from((held.screen.x, (edge - target.y) * zoom)),
                    )
                }
            }
        };
        self.set_camera_anchor(&output, anchor, anchor_screen, zoom);
    }

    fn reveal_frame(&self, element: &StageWindow) -> Option<SnapRect> {
        let loc = self.stage.position_of(element)?;
        let chrome = self.element_chrome(element);
        let size = match element {
            StageWindow::Client(w) => super::configured_window_size(w),
            StageWindow::Suspended(s) => s.size.get(),
        };
        Some(super::fit::snap_rect_at(
            loc,
            size,
            chrome.bar,
            chrome.border,
        ))
    }

    pub fn navigate_to_window_on(&mut self, window: &Window, output: &Output, zoom: NavZoom) {
        if self.hidden_by_deferred_adopt(window) {
            return;
        }

        let serial = smithay::utils::SERIAL_COUNTER.next_serial();

        let fullscreen_output = window
            .wl_surface()
            .and_then(|s| self.find_fullscreen_output_for_surface(&s));
        if fullscreen_output.as_ref().is_some_and(|fs| fs != output) {
            return;
        }

        self.raise_and_focus(window, serial);
        self.hover_follows_camera = false;

        if fullscreen_output.is_some() || self.stage.is_pinned(window) {
            return;
        }

        let restored = zoom
            .restores_fill()
            .then(|| self.fill_restore_view(window, output))
            .flatten();

        let vc = self.usable_center_screen_on(output);
        let (target_zoom, anchor_canvas, anchor_screen) =
            if let Some((camera, fill_zoom)) = restored {
                (
                    fill_zoom,
                    screen_to_canvas(ScreenPos(vc), camera, fill_zoom).0,
                    vc,
                )
            } else {
                let target_zoom = self.navigation_target_zoom(output, zoom.resets_zoom());

                let Some(window_loc) = self.stage.position_of(window) else {
                    return;
                };
                let window_size = super::configured_window_size(window);
                let window_center = self.window_visual_center(window).unwrap_or_else(|| {
                    Point::from((
                        window_loc.x() + window_size.w as f64 / 2.0,
                        window_loc.y() + window_size.h as f64 / 2.0,
                    ))
                });
                let align = self.align_point_on(
                    output,
                    self.element_chrome(window),
                    window_size,
                    target_zoom,
                );
                (target_zoom, window_center, align)
            };

        self.set_camera_anchor(output, anchor_canvas, anchor_screen, target_zoom);
    }

    pub(crate) fn navigation_target_zoom(&self, output: &Output, reset_zoom: bool) -> f64 {
        if reset_zoom {
            1.0
        } else {
            self.landing_view_on(output).1
        }
    }

    pub fn arm_click_navigate(
        &mut self,
        window: &Window,
        press_pos: Point<f64, Logical>,
        button: u32,
        defer: bool,
    ) {
        if !self.config.auto_navigate_on_click {
            return;
        }
        let Some(output) = self.active_output() else {
            return;
        };
        let press_screen_pos = canvas_to_screen(CanvasPos(press_pos), self.camera(), self.zoom()).0;
        self.pending_click_navigate = Some(PendingClickNavigate {
            window: window.clone(),
            press_screen_pos,
            button,
            output,
            defer,
        });
    }

    pub fn resolve_click_navigate(&mut self, button: u32, release_pos: Point<f64, Logical>) {
        let Some(pending) = self.pending_click_navigate.take() else {
            return;
        };
        if pending.button != button {
            self.pending_click_navigate = Some(pending);
            return;
        }
        if self.active_output().as_ref() != Some(&pending.output) {
            return;
        }
        if !pending.window.alive() {
            return;
        }
        let release_screen_pos =
            canvas_to_screen(CanvasPos(release_pos), self.camera(), self.zoom()).0;
        let dx = release_screen_pos.x - pending.press_screen_pos.x;
        let dy = release_screen_pos.y - pending.press_screen_pos.y;
        if dx * dx + dy * dy > CLICK_NAVIGATE_SLOP * CLICK_NAVIGATE_SLOP {
            return;
        }
        if !pending.defer {
            self.fire_click_navigate(&pending.window);
            return;
        }
        if let Some(token) = self.click_navigate_timer.take() {
            self.loop_handle.remove(token);
        }
        let window = pending.window;
        let timer = Timer::from_duration(Duration::from_millis(
            crate::input::gestures::DOUBLE_TAP_WINDOW_MS,
        ));
        self.click_navigate_timer = self
            .loop_handle
            .insert_source(timer, move |_, _, data: &mut AsciiWm| {
                data.click_navigate_timer = None;
                data.fire_click_navigate(&window);
                TimeoutAction::Drop
            })
            .ok();
    }

    pub fn fire_click_navigate(&mut self, window: &Window) {
        if !window.alive() {
            return;
        }
        let focused = self
            .seat
            .get_keyboard()
            .and_then(|kb| kb.current_focus())
            .is_some_and(|focus| focus_belongs_to_window(&focus.0, window));
        if !focused {
            return;
        }
        if self.window_fully_in_viewport(window)
            || self.stage.is_pinned(window)
            || self.stage.is_fullscreen(window)
        {
            return;
        }
        let element = StageWindow::Client(window.clone());
        let Some(frame) = self.reveal_frame(&element) else {
            return;
        };
        let (camera, zoom) = self.landing_view();
        self.pan_minimally_to_element(&element, &frame, camera, zoom, MinimalPan::Whole);
    }

    pub fn cancel_click_navigate(&mut self) {
        self.pending_click_navigate = None;
        if let Some(token) = self.click_navigate_timer.take() {
            self.loop_handle.remove(token);
        }
    }

    pub(crate) fn pick_mode(&self) -> bool {
        self.pick_mode_at(self.zoom())
    }

    pub(crate) fn pick_mode_at(&self, zoom: f64) -> bool {
        let t = self.config.zoom_interact_min;
        t > 0.0 && zoom < t
    }

    pub(crate) fn arm_pick(
        &mut self,
        target: PickTarget,
        press_pos: Point<f64, Logical>,
        button: u32,
        edge: Option<ResizeEdge>,
    ) {
        let Some(output) = self.active_output() else {
            return;
        };
        let press_screen_pos = canvas_to_screen(CanvasPos(press_pos), self.camera(), self.zoom()).0;
        self.pending_pick = Some(PendingPick {
            target,
            press_screen_pos,
            button,
            output,
            edge,
        });
    }

    pub(crate) fn resolve_pick(&mut self, button: u32) {
        let Some(pending) = self.pending_pick.take() else {
            return;
        };
        if pending.button != button {
            self.pending_pick = Some(pending);
            return;
        }
        if self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        if self.active_output().as_ref() != Some(&pending.output) {
            return;
        }
        if !self.pick_mode() {
            return;
        }
        if pending.button == asciiwm::config::BTN_MIDDLE {
            match pending.target {
                PickTarget::Client(window) => {
                    if window.alive() {
                        window.send_close();
                    }
                }
                PickTarget::Suspended(id) => self.dismiss_suspended(id),
            }
            return;
        }
        match pending.target {
            PickTarget::Client(window) => {
                if window.alive() {
                    let restore_clears_threshold = self
                        .active_output()
                        .and_then(|output| self.fill_restore_view(&window, &output))
                        .is_some_and(|(_, zoom)| zoom >= self.config.zoom_interact_min);
                    let policy = if restore_clears_threshold {
                        NavZoom::RestoreFillElseReset
                    } else {
                        NavZoom::Reset
                    };
                    self.navigate_to_window(&window, policy);
                }
            }
            PickTarget::Suspended(id) => {
                if self.find_suspended(id).is_some() {
                    self.center_on_suspended(id, true);
                }
            }
        }
    }

    pub(crate) fn cancel_pick(&mut self) {
        self.pending_pick = None;
    }

    pub fn activate_window_output_local(&mut self, window: &Window) {
        if self.hidden_by_deferred_adopt(window) {
            return;
        }
        let Some(home) = self.output_for_window(window) else {
            return;
        };
        if self
            .fullscreen_window_on(&home)
            .is_some_and(|fs| &fs != window)
        {
            self.exit_fullscreen_on(&home);
        }
        if self.window_visible_at_least_on(window, &home, ACTIVATION_VISIBLE_THRESHOLD) {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            self.raise_and_focus(window, serial);
            self.hover_follows_camera = false;
        } else {
            self.navigate_to_window_on(
                window,
                &home,
                NavZoom::from_reset(self.config.zoom_reset_on_activation),
            );
        }
    }

    pub fn window_already_active(&self, window: &Window) -> bool {
        let focused = self
            .seat
            .get_keyboard()
            .and_then(|kb| kb.current_focus())
            .is_some_and(|focus| focus_belongs_to_window(&focus.0, window));
        if !focused {
            return false;
        }
        if self.stage.is_pinned(window) {
            return true;
        }
        self.output_for_window(window).is_some_and(|home| {
            self.window_visible_at_least_on(window, &home, ACTIVATION_ONSCREEN_THRESHOLD)
        })
    }

    pub fn cycle_anchor(&self) -> Option<super::StageWindow> {
        if let Some(id) = self.gated_suspended_focus() {
            return self
                .stage
                .windows()
                .find(|w| w.suspended().is_some_and(|s| s.id == id))
                .cloned();
        }
        let focus = self.seat.get_keyboard()?.current_focus()?;
        let mut window = self
            .stage
            .windows()
            .find(|w| focus_belongs_to_window(&focus.0, *w))
            .and_then(|w| w.client())
            .cloned()?;
        for _ in 0..10 {
            if !window.is_modal() {
                break;
            }
            let Some(parent) = window
                .parent_surface()
                .and_then(|s| self.window_for_surface(&s))
            else {
                break;
            };
            window = parent;
        }
        Some(super::StageWindow::Client(window))
    }

    pub fn min_zoom(&self) -> f64 {
        if let Some(floor) = self.config.zoom_min.fixed_floor() {
            return floor;
        }
        let viewport = self.get_usable_area().size;
        asciiwm::canvas::dynamic_min_zoom(
            self.stage
                .windows()
                .filter(|w| self.is_canvas_window(*w))
                .map(|w| {
                    let loc = self.stage.position_of(w).unwrap_or_default();
                    let size = w.geometry().size;
                    (loc, size)
                }),
            viewport,
            self.config.zoom_fit_padding,
        )
    }

    pub fn update_focus_history(&mut self, surface: &WlSurface) {
        let window = self
            .stage
            .windows()
            .find(|w| focus_belongs_to_window(surface, *w))
            .cloned();
        if let Some(window) = window
            && self.enters_focus_history(&window)
        {
            self.stage.push_focus(&window);
        }
    }

    pub(super) fn join_focus_history_last(&mut self, window: &StageWindow) {
        if self.enters_focus_history(window) && self.stage.cycle_state().is_none() {
            let back = self.stage.focus_history().len();
            self.stage.restore_focus_history_at(window, back);
        }
    }

    pub(crate) fn enters_focus_history(&self, window: &StageWindow) -> bool {
        !window
            .wl_surface()
            .and_then(|s| asciiwm::config::applied_rule(&s))
            .is_some_and(|r| r.is_widget())
            && !self.is_pinned(window)
            && !window.is_modal()
    }

    pub fn window_fully_in_viewport<Q>(&self, w: &Q) -> bool
    where
        super::StageWindow: PartialEq<Q>,
    {
        self.window_fully_in_view_at(w, self.camera(), self.zoom())
    }

    pub fn window_fully_in_view_at<Q>(&self, w: &Q, camera: Point<f64, Logical>, zoom: f64) -> bool
    where
        super::StageWindow: PartialEq<Q>,
    {
        let Some(elem) = self.stage.windows().find(|e| **e == *w) else {
            return false;
        };
        let Some(rect) = self.visual_frame_rect(elem) else {
            return false;
        };
        self.frame_fully_in_view_at(&rect, camera, zoom)
    }

    pub(crate) fn frame_fully_in_view_at(
        &self,
        rect: &SnapRect,
        camera: Point<f64, Logical>,
        zoom: f64,
    ) -> bool {
        let usable = self.get_usable_area();

        let screen_x_low = (rect.x_low - camera.x) * zoom;
        let screen_y_low = (rect.y_low - camera.y) * zoom;
        let screen_x_high = (rect.x_high - camera.x) * zoom;
        let screen_y_high = (rect.y_high - camera.y) * zoom;

        let (noise_x, noise_y) = (in_view_noise(camera.x, zoom), in_view_noise(camera.y, zoom));
        let u_x_low = usable.loc.x as f64 - noise_x;
        let u_y_low = usable.loc.y as f64 - noise_y;
        let u_x_high = (usable.loc.x + usable.size.w) as f64 + noise_x;
        let u_y_high = (usable.loc.y + usable.size.h) as f64 + noise_y;

        screen_x_low >= u_x_low
            && screen_y_low >= u_y_low
            && screen_x_high <= u_x_high
            && screen_y_high <= u_y_high
    }

    pub fn window_shown_as_fully_at(
        &self,
        w: &StageWindow,
        camera: Point<f64, Logical>,
        zoom: f64,
    ) -> bool {
        let Some(frame) = self.reveal_frame(w) else {
            return false;
        };
        let reveal = minimal_reveal_camera(&frame, camera, zoom, self.get_usable_area(), 0.0);
        (reveal.x - camera.x).abs() * zoom <= in_view_noise(camera.x, zoom)
            && (reveal.y - camera.y).abs() * zoom <= in_view_noise(camera.y, zoom)
    }

    pub fn window_intersects_viewport_on<Q>(&self, w: &Q, output: &Output) -> bool
    where
        super::StageWindow: PartialEq<Q>,
    {
        let Some(elem) = self.stage.windows().find(|e| **e == *w) else {
            return false;
        };
        let Some(rect) = self.visual_frame_rect(elem) else {
            return false;
        };
        let (camera, zoom) = {
            let os = output_state(output);
            (os.camera, os.zoom)
        };
        let usable = smithay::desktop::layer_map_for_output(output).non_exclusive_zone();

        let screen_x_low = (rect.x_low - camera.x) * zoom;
        let screen_y_low = (rect.y_low - camera.y) * zoom;
        let screen_x_high = (rect.x_high - camera.x) * zoom;
        let screen_y_high = (rect.y_high - camera.y) * zoom;

        let u_x_low = usable.loc.x as f64;
        let u_y_low = usable.loc.y as f64;
        let u_x_high = (usable.loc.x + usable.size.w) as f64;
        let u_y_high = (usable.loc.y + usable.size.h) as f64;

        screen_x_low < u_x_high
            && u_x_low < screen_x_high
            && screen_y_low < u_y_high
            && u_y_low < screen_y_high
    }

    pub fn nav_center(&self, w: &super::StageWindow) -> Point<f64, Logical> {
        let loc = self.stage.position_of(w).unwrap_or_default();
        let size = w.geometry().size;
        let bar = self.window_ssd_bar(w) as f64;
        super::visual_frame_center(loc, size, bar)
    }

    pub fn element_closest_point(
        &self,
        origin: Point<f64, Logical>,
        w: &super::StageWindow,
    ) -> Point<f64, Logical> {
        let loc = self.stage.position_of(w).unwrap_or_default();
        closest_point_on_rect(origin, loc, w.geometry().size)
    }

    pub fn nearest_visible_window_on(
        &self,
        from_center: Point<f64, Logical>,
        output: &Output,
        exclude: Option<&Window>,
    ) -> Option<Window> {
        self.stage
            .windows()
            .filter_map(|w| w.client())
            .filter(|w| {
                exclude.is_none_or(|e| *w != e) && self.window_intersects_viewport_on(*w, output)
            })
            .min_by(|a, b| {
                let dist = |w: &Window| {
                    self.window_visual_center(w)
                        .map(|c| {
                            let dx = c.x - from_center.x;
                            let dy = c.y - from_center.y;
                            dx * dx + dy * dy
                        })
                        .unwrap_or(f64::INFINITY)
                };
                dist(a)
                    .partial_cmp(&dist(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned()
    }

    #[allow(clippy::mutable_key_type)]
    pub fn first_spatially_related_in_history(&self, departing: &StageWindow) -> Option<Window> {
        let cached_destroyed_rect = departing
            .client()
            .and_then(|w| w.wl_surface())
            .and_then(|s| self.stable_snap_rects.get(&s.id()).copied());
        let destroyed_rect = cached_destroyed_rect.or_else(|| self.snap_rect_for(departing))?;
        let related = self.spatial_relatives(departing, destroyed_rect);

        self.stage
            .focus_history()
            .iter()
            .filter_map(|w| w.client())
            .filter(|w| *departing != **w)
            .find(|w| related.contains(&StageWindow::Client((*w).clone())))
            .cloned()
    }

    pub fn related_to_focus(&self, target: &StageWindow, left_fullscreen: Option<&Window>) -> bool {
        let Some(focused) = self.focused_anchor_element() else {
            return false;
        };
        let Some(live) = self.snap_rect_for(&focused) else {
            return false;
        };
        let exit_unanswered = left_fullscreen.is_some_and(|w| {
            focused == *w
                && w.wl_surface()
                    .is_some_and(|s| self.pending_recenter.contains_key(&s.id()))
        });
        let frame = if exit_unanswered {
            self.reveal_frame(&focused).unwrap_or(live)
        } else {
            live
        };
        self.spatial_relatives(&focused, frame).contains(target)
    }

    #[allow(clippy::mutable_key_type)]
    fn spatial_relatives(&self, of: &StageWindow, frame: SnapRect) -> HashSet<StageWindow> {
        let mut rects = self.all_windows_with_snap_rects();
        for (w, r) in &mut rects {
            if w == of {
                *r = frame;
            }
        }
        let mut related = asciiwm::layout::cluster::cluster_of(of, &rects, self.config.snap_gap);
        related.extend(
            rects
                .into_iter()
                .filter(|(_, r)| frame.overlaps(r))
                .map(|(w, _)| w),
        );
        related
    }

    pub fn step_cycle(&mut self, backward: bool) -> bool {
        let anchor = self.cycle_anchor();
        let Some(window) = self
            .stage
            .cycle_step(backward, anchor.as_ref())
            .as_ref()
            .and_then(|w| w.client())
            .cloned()
        else {
            return false;
        };
        self.cycle_navigating = true;
        self.reveal_element(&StageWindow::Client(window), RevealPan::Park(NavZoom::Keep));
        self.cycle_navigating = false;
        true
    }

    pub fn end_cycle(&mut self) {
        self.stage.end_cycle();
    }

    pub fn is_canvas_window<Q>(&self, window: &Q) -> bool
    where
        Q: WindowExt + WaylandFocus,
        StageWindow: PartialEq<Q>,
    {
        !window.is_widget()
            && !self.is_pinned(window)
            && !self.is_window_fullscreen(window)
            && !self.hidden_by_deferred_adopt(window)
    }

    pub fn is_movable_window<Q>(&self, window: &Q) -> bool
    where
        Q: WindowExt + WaylandFocus,
        StageWindow: PartialEq<Q>,
    {
        !window.widget_is_immovable()
            && !self.is_pinned(window)
            && !self.is_window_fullscreen(window)
            && !self.hidden_by_deferred_adopt(window)
    }
}

#[cfg(test)]
mod tests {
    use super::{IN_VIEW_NOISE, in_view_noise};

    #[test]
    fn in_view_noise_is_the_floor_anywhere_in_range() {
        for camera in [0.0, -12345.678, 1.05e9, -1.05e9, 2.1e9] {
            for zoom in [1.0, 0.5, 0.001] {
                assert_eq!(
                    in_view_noise(camera, zoom),
                    IN_VIEW_NOISE,
                    "{camera} at {zoom}"
                );
            }
        }
    }

    #[test]
    fn in_view_noise_far_out_is_a_few_grid_steps_on_screen() {
        assert_eq!(in_view_noise(1e17, 1.0), 64.0);
        assert_eq!(in_view_noise(-1e17, 0.5), 32.0);
    }
}
