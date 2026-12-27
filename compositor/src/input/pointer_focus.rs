use asciiwm::canvas::CanvasRect;
use smithay::backend::input::InputTime;
use smithay::desktop::{PopupPointerGrab, Window};
use smithay::input::pointer::{ClickGrab, MotionEvent, PointerHandle, RelativeMotionEvent};
use smithay::input::tablet::TabletSeatTrait;
use smithay::input::tablet::tool::TabletToolHandle;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Serial};
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;

use super::constraint::{activate_constraint, deactivate_constraint, find_constraint};
use super::hit_test::{DecoTarget, HitKind, PinnedChrome};
use super::window_origin_for_surface;
use super::zero_relative_motion_armed;
use crate::decorations::{DecorationHit, DecorationKey};
use crate::state::{AsciiWm, FocusTarget, PointerOver, StageWindow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointerGrabKind {
    Free,
    Popup,
    Click,
    Other,
}

impl AsciiWm {
    pub(crate) fn pointer_focus_under(
        &mut self,
        screen_pos: Point<f64, smithay::utils::Logical>,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<(FocusTarget, Point<f64, smithay::utils::Logical>)> {
        self.focus_cascade(screen_pos, canvas_pos, false)
    }

    pub(crate) fn pointer_focus_under_pick(
        &mut self,
        screen_pos: Point<f64, smithay::utils::Logical>,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<(FocusTarget, Point<f64, smithay::utils::Logical>)> {
        let pick_guard = self.pick_mode();
        self.focus_cascade(screen_pos, canvas_pos, pick_guard)
    }

    fn focus_cascade(
        &mut self,
        screen_pos: Point<f64, smithay::utils::Logical>,
        canvas_pos: Point<f64, smithay::utils::Logical>,
        pick_guard: bool,
    ) -> Option<(FocusTarget, Point<f64, smithay::utils::Logical>)> {
        if let Some(hit) = self.layer_above_windows_under(screen_pos, canvas_pos) {
            self.pointer_over = PointerOver::Layer;
            return Some(hit);
        }

        if let Some(hit) = self.pinned_window_under(screen_pos, canvas_pos) {
            self.pointer_over = PointerOver::Pinned;
            return Some(hit);
        }
        if !matches!(self.pinned_decoration_under(screen_pos), PinnedChrome::Miss) {
            self.pointer_over = PointerOver::Pinned;
            return None;
        }

        if self.suspended_occludes(canvas_pos) {
            self.pointer_over = PointerOver::Canvas;
            return None;
        }

        if let Some(hit) = self.surface_under(canvas_pos, Some(false)) {
            self.pointer_over = PointerOver::Canvas;
            if pick_guard {
                return None;
            }
            return Some(hit);
        }
        if self.decoration_under(canvas_pos).is_some() || self.resize_margin_under(canvas_pos) {
            self.pointer_over = PointerOver::Canvas;
            return None;
        }

        if let Some(hit) = self.canvas_layer_under(canvas_pos) {
            self.pointer_over = PointerOver::Canvas;
            return Some(hit);
        }

        if let Some(hit) = self.surface_under(canvas_pos, Some(true)) {
            self.pointer_over = PointerOver::Canvas;
            return Some(hit);
        }

        if !self.is_fullscreen()
            && let Some(hit) = self.layer_surface_under(
                screen_pos,
                canvas_pos,
                &[WlrLayer::Bottom, WlrLayer::Background],
            )
        {
            self.pointer_over = PointerOver::Layer;
            return Some(hit);
        }

        self.pointer_over = PointerOver::Canvas;
        None
    }

    pub(crate) fn user_moved_camera(&mut self) {
        self.hover_follows_camera = true;
    }

    pub(crate) fn maybe_hover_focus(&mut self, canvas_pos: Point<f64, smithay::utils::Logical>) {
        self.hover_viewport = Some((self.camera(), self.zoom()));
        if !self.config.focus_follows_mouse || self.pointer_over.is_layer() {
            return;
        }
        if self.seat.get_pointer().unwrap().is_grabbed() {
            return;
        }
        if let Some(window) = self.active_fullscreen_window() {
            let focus_surface = window.wl_surface().map(|s| FocusTarget(s.into_owned()));
            let already_focused = focus_surface
                .as_ref()
                .is_some_and(|t| self.window_focus_surface().is_some_and(|f| f.0 == t.0));
            if !already_focused {
                let serial = SERIAL_COUNTER.next_serial();
                self.set_window_focus(focus_surface, serial);
                self.set_activated_exclusive(&window);
            }
            return;
        }
        let screen_pos = asciiwm::canvas::canvas_to_screen(
            asciiwm::canvas::CanvasPos(canvas_pos),
            self.camera(),
            self.zoom(),
        )
        .0;
        if let Some(window) = self.pinned_topmost_under(screen_pos, |hit| {
            !matches!(hit, HitKind::Decoration(DecorationHit::ResizeBorder(_)))
        }) {
            self.hover_focus_window(window);
            return;
        }

        let hit = self.topmost_under(canvas_pos, |elem, hit| {
            !(matches!(elem, StageWindow::Client(_))
                && matches!(hit, HitKind::Decoration(DecorationHit::ResizeBorder(_))))
        });
        match hit {
            Some((StageWindow::Client(window), _)) => self.hover_focus_window(window),
            Some((StageWindow::Suspended(s), _)) => {
                let id = s.id;
                let already = matches!(
                    self.window_focus,
                    Some(crate::state::FocusIntent::Suspended(sid)) if sid == id
                );
                if !already {
                    let serial = SERIAL_COUNTER.next_serial();
                    self.set_suspended_focus(id, serial);
                    self.set_activated_exclusive(&StageWindow::Suspended(s));
                }
            }
            None => {}
        }
    }

    fn hover_focus_window(&mut self, window: Window) {
        let is_widget = window
            .wl_surface()
            .and_then(|s| asciiwm::config::applied_rule(&s))
            .is_some_and(|r| r.is_widget());
        if is_widget {
            return;
        }

        let target = self.topmost_modal_child(&window).unwrap_or(window);
        let focus_surface = target.wl_surface().map(|s| FocusTarget(s.into_owned()));

        let already_focused = focus_surface
            .as_ref()
            .is_some_and(|target| self.window_focus_surface().is_some_and(|f| f.0 == target.0));
        if already_focused {
            return;
        }

        let serial = SERIAL_COUNTER.next_serial();
        self.set_window_focus(focus_surface, serial);
        self.set_activated_exclusive(&target);
    }

    pub(super) fn update_pointer_constraint(&mut self, old_focus: Option<FocusTarget>) {
        let pointer = self.seat.get_pointer().unwrap();
        let new_focus = pointer.current_focus();

        let old_c = old_focus
            .as_ref()
            .and_then(|f| find_constraint(&f.0, &pointer));
        let new_c = new_focus
            .as_ref()
            .and_then(|f| find_constraint(&f.0, &pointer));

        let same_constraint = match (&old_c, &new_c) {
            (Some((old_s, _)), Some((new_s, _))) => old_s == new_s,
            _ => false,
        };

        if !same_constraint {
            if let Some((old_s, _)) = old_c {
                deactivate_constraint(&old_s, &pointer);
            } else if let Some(old) = &old_focus {
                deactivate_constraint(&old.0, &pointer);
            }
        }

        self.maybe_activate_pointer_constraint();
    }

    pub(crate) fn maybe_activate_pointer_constraint(&mut self) {
        if self.session_lock.is_locked() {
            return;
        }
        let pointer = self.seat.get_pointer().unwrap();
        let Some(focus) = pointer.current_focus() else {
            return;
        };
        if self.pen_mutes(&focus) {
            return;
        }

        let Some((constraining_surface, snapshot)) = find_constraint(&focus.0, &pointer) else {
            return;
        };
        if snapshot.active {
            return;
        }
        if self.keyboard_on_dialog_of(&constraining_surface) {
            return;
        }

        if let Some(region) = snapshot.region {
            let pointer_canvas = pointer.current_location();
            let Some(surface_origin) = window_origin_for_surface(self, &constraining_surface)
            else {
                return;
            };
            let local = pointer_canvas - surface_origin;
            if !region.contains(local.to_i32_round()) {
                return;
            }
        }

        activate_constraint(&constraining_surface, &pointer);
        if let Some(previous) = self.armed_constraint.replace(constraining_surface.clone())
            && previous != constraining_surface
        {
            deactivate_constraint(&previous, &pointer);
        }
    }

    pub(crate) fn focus_within_constraint(&self, surface: &WlSurface) -> bool {
        if self.session_lock.is_locked() || self.keyboard_on_dialog_of(surface) {
            return false;
        }
        let pointer = self.seat.get_pointer().unwrap();
        if self.pointer_grab_kind(&pointer) == PointerGrabKind::Click {
            return true;
        }
        pointer.current_focus().is_some_and(|focus| {
            !focus.0.is_alive()
                || find_constraint(&focus.0, &pointer)
                    .is_some_and(|(constraining, _)| constraining == *surface)
        })
    }

    fn keyboard_on_dialog_of(&self, surface: &WlSurface) -> bool {
        let Some(focus) = self.seat.get_keyboard().unwrap().current_focus() else {
            return false;
        };
        let mut root = surface.clone();
        while let Some(parent) = smithay::wayland::compositor::get_parent(&root) {
            root = parent;
        }
        if focus.0 == root {
            return false;
        }
        let (Some(window), Some(constrained)) = (
            self.window_for_surface_root(&focus.0),
            self.window_for_surface(&root),
        ) else {
            return false;
        };
        self.ancestors(&window).contains(&constrained)
    }

    fn release_stranded_constraint(&mut self) {
        let Some(armed) = self.armed_constraint.clone() else {
            return;
        };
        if !self.focus_within_constraint(&armed) {
            self.armed_constraint = None;
            let pointer = self.seat.get_pointer().unwrap();
            deactivate_constraint(&armed, &pointer);
        }
    }

    pub(crate) fn dispatch_pointer_motion(
        &mut self,
        under: Option<(FocusTarget, Point<f64, Logical>)>,
        location: Point<f64, Logical>,
        serial: Serial,
        time: InputTime,
    ) {
        let pointer = self.seat.get_pointer().unwrap();
        let grab = self.pointer_grab_kind(&pointer);
        let delivered = self.delivered_focus(&pointer, grab, under.clone());
        self.last_pointer_delivery = delivered
            .as_ref()
            .map(|(focus, origin)| (focus.clone(), *origin, location - *origin));
        self.last_pointer_under = under.clone();
        pointer.motion(
            self,
            under,
            &MotionEvent {
                location,
                serial,
                time,
            },
        );
    }

    pub(crate) fn dispatch_compositor_pointer_motion(
        &mut self,
        under: Option<(FocusTarget, Point<f64, Logical>)>,
        location: Point<f64, Logical>,
        serial: Serial,
        time: InputTime,
    ) {
        self.dispatch_pointer_motion(under, location, serial, time);
        if !zero_relative_motion_armed(self.last_device_motion, self.pointer_devices) {
            return;
        }
        let focus = self.last_pointer_under.clone();
        let pointer = self.seat.get_pointer().unwrap();
        pointer.relative_motion(
            self,
            focus,
            &RelativeMotionEvent {
                delta: (0.0, 0.0).into(),
                delta_unaccel: (0.0, 0.0).into(),
                time,
            },
        );
    }

    pub(crate) fn pointer_grab_kind(&self, pointer: &PointerHandle<AsciiWm>) -> PointerGrabKind {
        let kinds = pointer.with_grab(|_, grab| {
            (
                grab.is::<PopupPointerGrab<AsciiWm>>(),
                grab.is::<ClickGrab<AsciiWm>>(),
            )
        });
        match kinds {
            None => PointerGrabKind::Free,
            Some((true, _)) if self.popup_grab.is_some() => PointerGrabKind::Popup,
            Some((true, _)) => PointerGrabKind::Free,
            Some((_, true)) => PointerGrabKind::Click,
            Some(_) => PointerGrabKind::Other,
        }
    }

    pub(crate) fn pointer_pen_tool(&self) -> Option<TabletToolHandle<AsciiWm>> {
        self.seat.tablet_seat().get_tool(self.pointer_pen.as_ref()?)
    }

    pub(crate) fn pen_mutes(&self, target: &FocusTarget) -> bool {
        self.pointer_pen_tool()
            .is_some_and(|tool| target.takes_tool(&tool))
    }

    pub(crate) fn reseat_pointer_after_pen(
        &mut self,
        tool: &TabletToolHandle<AsciiWm>,
        time: InputTime,
    ) {
        let pointer = self.seat.get_pointer().unwrap();
        if self.pointer_constraint_active() {
            return;
        }
        if !pointer
            .current_focus()
            .is_some_and(|focus| focus.takes_tool(tool))
        {
            return;
        }
        let grab_forwards = match self.pointer_grab_kind(&pointer) {
            PointerGrabKind::Free => true,
            PointerGrabKind::Popup => self
                .popup_grab
                .as_ref()
                .is_some_and(|g| !g.grab.has_ended()),
            PointerGrabKind::Click | PointerGrabKind::Other => false,
        };
        if !grab_forwards {
            self.last_pointer_delivery = None;
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        self.dispatch_pointer_motion(None, pointer.current_location(), serial, time);
        pointer.frame(self);
        self.refresh_pointer_focus();
        if pointer.current_focus().is_none() || self.pointer_constraint_locked() {
            return;
        }
        self.dispatch_compositor_pointer_motion(
            self.last_pointer_under.clone(),
            pointer.current_location(),
            SERIAL_COUNTER.next_serial(),
            crate::input::monotonic_time(),
        );
        pointer.frame(self);
    }

    pub(crate) fn pointer_at_pen(&self) -> bool {
        self.pointer_pen_tool()
            .and_then(|tool| tool.current_location())
            == Some(self.seat.get_pointer().unwrap().current_location())
    }

    fn delivered_focus(
        &self,
        pointer: &PointerHandle<AsciiWm>,
        grab: PointerGrabKind,
        under: Option<(FocusTarget, Point<f64, Logical>)>,
    ) -> Option<(FocusTarget, Point<f64, Logical>)> {
        match grab {
            PointerGrabKind::Free => under,
            PointerGrabKind::Popup => {
                let popup = self.popup_grab.as_ref()?.grab.current_grab()?;
                let popup_id = popup.wl_surface()?.id();
                under.filter(|(focus, _)| focus.0.id().same_client_as(&popup_id))
            }
            PointerGrabKind::Click => {
                let start = pointer.grab_start_data()?.focus?.0;
                under.filter(|(focus, _)| *focus == start)
            }
            PointerGrabKind::Other => None,
        }
    }

    fn focus_holds_through_transition(
        &self,
        focus: &FocusTarget,
        canvas_pos: Point<f64, Logical>,
    ) -> bool {
        let Some(window) = self.window_for_surface_root(&focus.0) else {
            return false;
        };
        let Some(root) = window.wl_surface() else {
            return false;
        };
        let element = StageWindow::Client(window.clone());
        let Some(position) = self.stage.position_of(&element) else {
            return false;
        };
        let destination = if let Some(output) = self.find_fullscreen_output_for_surface(&root) {
            let awaiting = self
                .stage
                .fullscreen_on(&output.name())
                .and_then(|entry| entry.awaiting_size);
            if awaiting != Some(window.geometry().size) {
                return false;
            }
            CanvasRect::new(position, crate::state::output_logical_size(&output))
        } else {
            let size = crate::state::configured_window_size(&window);
            let Some(loc) = self.owed_loc(&window, size) else {
                return false;
            };
            CanvasRect::new(loc, size)
        };
        destination.to_f64().contains(canvas_pos)
    }

    pub(crate) fn refresh_pointer_focus(&mut self) {
        self.repick_pointer_focus();
        self.release_stranded_constraint();
    }

    fn repick_pointer_focus(&mut self) {
        if self.session_lock.is_locked() {
            return;
        }
        let pointer = self.seat.get_pointer().unwrap();
        let mut grab = self.pointer_grab_kind(&pointer);
        let menu_ended = grab == PointerGrabKind::Popup
            && self.popup_grab.as_ref().is_some_and(|g| g.grab.has_ended());
        let menu_lost_the_pointer = self.popup_grab.is_some() && grab != PointerGrabKind::Popup;
        if menu_ended || menu_lost_the_pointer {
            let serial = SERIAL_COUNTER.next_serial();
            self.tear_down_popup_grab();
            self.update_keyboard_focus(serial);
            grab = self.pointer_grab_kind(&pointer);
        }
        if matches!(grab, PointerGrabKind::Other | PointerGrabKind::Click) {
            return;
        }
        let canvas_pos = pointer.current_location();
        let screen_pos = asciiwm::canvas::canvas_to_screen(
            asciiwm::canvas::CanvasPos(canvas_pos),
            self.camera(),
            self.zoom(),
        )
        .0;
        let old_focus = pointer.current_focus();
        let under = self.pointer_focus_under_pick(screen_pos, canvas_pos);
        let holds = !self.pointer_over.is_screen_space()
            && old_focus
                .as_ref()
                .is_some_and(|focus| self.focus_holds_through_transition(focus, canvas_pos));
        if holds {
            self.update_pointer_constraint(old_focus);
            return;
        }
        let delivered = self.delivered_focus(&pointer, grab, under.clone());
        let focus_unchanged = delivered.as_ref().map(|(focus, _)| focus) == old_focus.as_ref();
        let lock_held = self.pointer_constraint_locked()
            && (focus_unchanged || {
                let constraining = |focus: Option<&FocusTarget>| {
                    focus
                        .and_then(|f| find_constraint(&f.0, &pointer))
                        .map(|(s, _)| s)
                };
                let old_constraining = constraining(old_focus.as_ref());
                old_constraining.is_some()
                    && old_constraining == constraining(delivered.as_ref().map(|(f, _)| f))
            });
        if lock_held {
            return;
        }
        let delivery = delivered
            .as_ref()
            .map(|(focus, origin)| (focus.clone(), *origin, canvas_pos - *origin));
        let redundant = focus_unchanged
            && delivery == self.last_pointer_delivery
            && under == self.last_pointer_under;
        if !redundant {
            let serial = SERIAL_COUNTER.next_serial();
            let time = crate::input::monotonic_time();
            self.dispatch_compositor_pointer_motion(under, canvas_pos, serial, time);
            pointer.frame(self);
        }
        self.update_pointer_constraint(old_focus);
        let view = Some((self.camera(), self.zoom()));
        let zoomed = self.hover_viewport.map(|(_, zoom)| zoom) != Some(self.zoom());
        if self.hover_viewport != view {
            if self.hover_follows_camera && !self.cursor.hidden_by_touch {
                self.maybe_hover_focus(canvas_pos);
            } else {
                self.hover_viewport = view;
            }
        }
        if !redundant || zoomed || self.pick_mode() || self.cursor.decoration_cursor {
            self.update_decoration_cursor(canvas_pos);
        }
    }

    pub(crate) fn update_decoration_cursor(
        &mut self,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) {
        use smithay::input::pointer::{CursorIcon, CursorImageStatus};
        if self.cursor.grab_cursor {
            return;
        }
        if self.pick_mode() {
            if let Some((_, edge)) = self.pick_target_under(canvas_pos) {
                let icon = edge.map_or(CursorIcon::Pointer, crate::input::pointer::resize_cursor);
                self.cursor.decoration_cursor = true;
                self.cursor.cursor_status = CursorImageStatus::Named(icon);
                self.clear_all_close_hovered();
                return;
            }
            if self.cursor.decoration_cursor {
                self.cursor.decoration_cursor = false;
                self.cursor.cursor_status = CursorImageStatus::default_named();
                self.clear_all_close_hovered();
            }
        }
        if self.pointer_over.is_layer() {
            return;
        }
        let screen_pos = asciiwm::canvas::canvas_to_screen(
            asciiwm::canvas::CanvasPos(canvas_pos),
            self.camera(),
            self.zoom(),
        )
        .0;
        let hit: Option<(DecorationKey, DecorationHit)> =
            match self.pinned_decoration_under(screen_pos) {
                PinnedChrome::Hit(window, h) => window
                    .wl_surface()
                    .map(|s| (DecorationKey::Surface(s.id()), h)),
                PinnedChrome::Covered => None,
                PinnedChrome::Miss => {
                    self.decoration_under(canvas_pos)
                        .and_then(|(target, h)| match target {
                            DecoTarget::Client(w) => {
                                w.wl_surface().map(|s| (DecorationKey::Surface(s.id()), h))
                            }
                            DecoTarget::Suspended(s) => Some((DecorationKey::Suspended(s.id), h)),
                        })
                }
            };
        match hit {
            Some((key, DecorationHit::CloseButton)) => {
                self.cursor.decoration_cursor = true;
                self.cursor.cursor_status = CursorImageStatus::Named(CursorIcon::Pointer);
                self.set_close_hovered_key(&key, true);
            }
            Some((key, DecorationHit::ResizeBorder(edge) | DecorationHit::Border(Some(edge)))) => {
                self.cursor.decoration_cursor = true;
                self.cursor.cursor_status =
                    CursorImageStatus::Named(crate::input::pointer::resize_cursor(edge));
                self.set_close_hovered_key(&key, false);
            }
            Some((key, DecorationHit::Label)) => {
                self.cursor.decoration_cursor = true;
                self.cursor.cursor_status = CursorImageStatus::Named(CursorIcon::Pointer);
                self.set_close_hovered_key(&key, false);
            }
            Some((
                key,
                DecorationHit::TitleBar | DecorationHit::Body | DecorationHit::Border(None),
            )) => {
                self.cursor.decoration_cursor = true;
                self.cursor.cursor_status = CursorImageStatus::default_named();
                self.set_close_hovered_key(&key, false);
            }
            None => {
                if self.cursor.decoration_cursor {
                    self.cursor.decoration_cursor = false;
                    self.cursor.cursor_status = CursorImageStatus::default_named();
                    self.clear_all_close_hovered();
                }
            }
        }
    }

    fn set_close_hovered_key(&mut self, key: &DecorationKey, hovered: bool) {
        if let Some(deco) = self.decorations.get_mut(key)
            && deco.close_hovered != hovered
        {
            deco.close_hovered = hovered;
            deco.redraw(&self.config.decorations);
        }
    }

    fn clear_all_close_hovered(&mut self) {
        for deco in self.decorations.values_mut() {
            if deco.close_hovered {
                deco.close_hovered = false;
                deco.redraw(&self.config.decorations);
            }
        }
    }
}
