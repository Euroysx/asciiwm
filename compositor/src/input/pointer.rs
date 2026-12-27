use std::time::Duration;

use smithay::{
    backend::input::{
        Axis, AxisSource, ButtonState, Device, DeviceCapability, Event, InputBackend, InputTime,
        PointerAxisEvent, PointerButtonEvent,
    },
    input::pointer::{AxisFrame, ButtonEvent, CursorIcon, CursorImageStatus, Focus, GrabStartData},
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_protocols::xdg::shell::server::xdg_toplevel,
    },
    utils::{IsAlive, Point, SERIAL_COUNTER, Serial},
};

use smithay::wayland::seat::WaylandFocus;

use std::rc::Rc;

use crate::decorations::DecorationHit;
use crate::grabs::{AdaptivePanGrab, NavigateGrab, PanGrab, PanGrabState, ResizeGrab};
use crate::input::actions::ZoomStepKind;
use crate::input::{DecoTarget, HitKind, PinnedChrome};
use crate::state::{
    BindingDrag, CLICK_NAVIGATE_SLOP, ClusterResizeSnapshot, AsciiWm, FocusTarget, HeldBackPress,
    PendingMiddleClick, PickTarget, PressOrigin, StageWindow, SuspendedWindow, ZoomAnimationAnchor,
};
use asciiwm::canvas::{
    CanvasPos, ScreenPos, canvas_to_screen, screen_to_canvas, zoom_anchor_camera,
};
use asciiwm::config::{self, Action, AdaptivePanAction, BindingContext, Direction, MouseAction};
use asciiwm::window_ext::WindowExt;
use smithay::reexports::wayland_server::Resource;

impl AsciiWm {
    pub(crate) fn pointer_context(
        &self,
        pos: Point<f64, smithay::utils::Logical>,
    ) -> BindingContext {
        let over_pinned = self.stage.has_pinned() && {
            let screen_pos = canvas_to_screen(CanvasPos(pos), self.camera(), self.zoom()).0;
            self.pinned_window_under(screen_pos, pos).is_some()
                || !matches!(self.pinned_decoration_under(screen_pos), PinnedChrome::Miss)
        };
        let over_window = over_pinned
            || self.element_under(pos).is_some()
            || self.canvas_layer_under(pos).is_some()
            || self.decoration_under(pos).is_some();
        if over_window {
            BindingContext::OnWindow
        } else {
            BindingContext::OnCanvas
        }
    }

    fn modifier_button_binding(
        &self,
        mods: &smithay::input::keyboard::ModifiersState,
        button: u32,
        context: BindingContext,
    ) -> (Option<MouseAction>, bool) {
        let binding = self.press_binding(mods, button, context);
        let has_modifier = binding.is_some() && !config::Modifiers::from_state(mods).is_empty();
        (binding, has_modifier)
    }

    fn press_binding(
        &self,
        mods: &smithay::input::keyboard::ModifiersState,
        button: u32,
        context: BindingContext,
    ) -> Option<MouseAction> {
        if self.replaying_press {
            return None;
        }
        let binding = self.config.mouse_button_lookup_ctx(mods, button, context)?;
        let counts_as_unbound = context != BindingContext::OnCanvas
            && binding.is_drag()
            && config::Modifiers::from_state(mods).is_empty()
            && (self.seat.get_pointer().unwrap().is_grabbed()
                || self.held_buttons.iter().any(|&held| held != button)
                || self.pointer_constraint_locked());
        (!counts_as_unbound).then(|| binding.clone())
    }

    fn pass_mouse_claims(
        &self,
        window: &smithay::desktop::Window,
        mods: &smithay::input::keyboard::ModifiersState,
        trigger: config::MouseTrigger,
    ) -> bool {
        self.live_rule_for(window)
            .is_some_and(|r| r.pass_mouse.allows(mods, trigger))
    }

    fn pass_mouse_target_under(
        &self,
        pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<smithay::desktop::Window> {
        if self.stage.has_pinned() {
            let screen_pos = canvas_to_screen(CanvasPos(pos), self.camera(), self.zoom()).0;
            match self.pinned_decoration_under(screen_pos) {
                PinnedChrome::Hit(..) => return None,
                PinnedChrome::Covered => return self.pinned_element_under(screen_pos),
                PinnedChrome::Miss => {}
            }
        }
        match self.topmost_under(pos, |_, _| true)? {
            (StageWindow::Client(w), HitKind::Content) => Some(w),
            _ => None,
        }
    }

    fn fullscreen_claims(
        &self,
        mods: &smithay::input::keyboard::ModifiersState,
        trigger: config::MouseTrigger,
    ) -> bool {
        self.active_fullscreen_window()
            .is_some_and(|w| self.pass_mouse_claims(&w, mods, trigger))
    }

    fn target_claims(
        &self,
        pos: Point<f64, smithay::utils::Logical>,
        mods: &smithay::input::keyboard::ModifiersState,
        trigger: config::MouseTrigger,
    ) -> bool {
        self.pass_mouse_target_under(pos)
            .is_some_and(|w| self.pass_mouse_claims(&w, mods, trigger))
    }

    fn pass_mouse_claims_notch(
        &self,
        pos: Point<f64, smithay::utils::Logical>,
        mods: &smithay::input::keyboard::ModifiersState,
        up: bool,
        context: BindingContext,
    ) -> bool {
        let trigger = config::MouseTrigger::for_wheel_step(up);
        if self.is_fullscreen() {
            self.fullscreen_claims(mods, trigger)
        } else if context == BindingContext::OnWindow && !self.pick_mode() {
            self.target_claims(pos, mods, trigger)
        } else {
            false
        }
    }

    pub(super) fn track_held_button(
        &mut self,
        button: u32,
        state: ButtonState,
    ) -> ReleaseSuppression {
        if state == ButtonState::Pressed {
            self.held_buttons.insert(button);
            self.swallowed_buttons.remove(&button);
            self.unsent_buttons.remove(&button);
            ReleaseSuppression::default()
        } else {
            self.held_buttons.remove(&button);
            ReleaseSuppression {
                swallowed: self.swallowed_buttons.remove(&button),
                unsent: self.unsent_buttons.remove(&button),
            }
        }
    }

    pub(super) fn on_pointer_button<I: InputBackend, E: PointerButtonEvent<I>>(
        &mut self,
        event: E,
        forward_serial: Option<Serial>,
    ) {
        let button = event.button_code();
        let button_state = event.state();
        let gesture_device = button == config::BTN_MIDDLE
            && button_state == ButtonState::Pressed
            && event.device().has_capability(DeviceCapability::Gesture)
            && !self.nested_input();
        let origin = PressOrigin {
            gesture_device,
            forward_serial,
        };
        let suppression = self.track_held_button(button, button_state);
        self.pointer_button(
            button,
            button_state,
            Event::time(&event),
            origin,
            suppression,
        );
    }

    fn pointer_button(
        &mut self,
        button: u32,
        button_state: ButtonState,
        time: InputTime,
        origin: PressOrigin,
        mut suppression: ReleaseSuppression,
    ) {
        if self.space.outputs().next().is_none() {
            return;
        }
        self.refresh_pointer_focus();
        self.resolve_held_back_press(button, button_state, time, &mut suppression);
        let serial = SERIAL_COUNTER.next_serial();
        let forward_serial = origin.forward_serial.unwrap_or(serial);
        let pointer = self.seat.get_pointer().unwrap();

        if button == config::BTN_MIDDLE
            && button_state == ButtonState::Released
            && let Some(ref mut pending) = self.pending_middle_click
        {
            pending.release_time = Some(time);
            return;
        }

        if button_state == ButtonState::Pressed {
            self.touch_young_window_under_pointer();
            self.cancel_click_navigate();
            self.cancel_pick();
            self.set_last_scroll_pan(None);
            self.with_output_state(|os| os.momentum.stop());

            if button == config::BTN_MIDDLE && origin.gesture_device && {
                let kb = self.seat.get_keyboard().unwrap();
                let ctx = self.pointer_context(pointer.current_location());
                self.press_binding(&kb.modifier_state(), button, ctx)
                    .is_none()
            } {
                if let Some(old) = self.pending_middle_click.take() {
                    self.loop_handle.remove(old.timer_token);
                    self.flush_middle_click(old, false);
                }
                let pick = self.middle_click_pick_target();
                let timer = Timer::from_duration(Duration::from_millis(
                    super::gestures::DOUBLE_TAP_WINDOW_MS,
                ));
                if let Ok(token) =
                    self.loop_handle
                        .insert_source(timer, |_, _, data: &mut AsciiWm| {
                            data.flush_pending_middle_click();
                            TimeoutAction::Drop
                        })
                {
                    self.pending_middle_click = Some(PendingMiddleClick {
                        press_time: time,
                        release_time: None,
                        pick,
                        timer_token: token,
                    });
                    return;
                }
            }
            let mut pos = pointer.current_location();
            let keyboard = self.seat.get_keyboard().unwrap();
            let mods = keyboard.modifier_state();

            if self.is_fullscreen() {
                let mut fs_lookup = if self.pointer_over.is_layer() {
                    self.layer_button_binding(&pointer, &mods, button)
                } else {
                    self.press_binding(&mods, button, BindingContext::OnWindow)
                };
                if fs_lookup.is_some()
                    && !self.pointer_over.is_layer()
                    && self.fullscreen_claims(&mods, config::MouseTrigger::for_button(button))
                {
                    fs_lookup = None;
                }
                match fs_lookup {
                    Some(MouseAction::Action(_)) => {
                    }
                    Some(action)
                        if action.is_drag() && config::Modifiers::from_state(&mods).is_empty() =>
                    {
                        if !self.pointer_over.is_layer()
                            && let Some(window) = self.active_fullscreen_window()
                        {
                            let drag = BindingDrag::Unresolved { action, window };
                            self.start_or_hold_binding_drag(
                                &pointer, drag, pos, button, serial, true, origin,
                            );
                            return;
                        }
                    }
                    Some(_) => {
                        self.exit_fullscreen();
                        pos = pointer.current_location();
                    }
                    None => {
                        let over_layer = self.pointer_over.is_layer();
                        if over_layer {
                            let layer = pointer.current_focus().map(|f| f.0);
                            self.focus_layer_if_on_demand(layer, serial);
                        }
                        if (!over_layer || self.on_demand_layer.is_none())
                            && let Some(surface) = self
                                .active_fullscreen_window()
                                .and_then(|w| w.wl_surface().map(|s| FocusTarget(s.into_owned())))
                        {
                            let holds = self.on_demand_layer.is_none()
                                && self
                                    .window_focus_surface()
                                    .is_some_and(|f| f.0 == surface.0);
                            if !holds {
                                let focus_serial = SERIAL_COUNTER.next_serial();
                                self.set_window_focus(Some(surface), focus_serial);
                            }
                        }
                        pointer.button(
                            self,
                            &ButtonEvent {
                                button,
                                state: button_state,
                                serial: forward_serial,
                                time,
                            },
                        );
                        pointer.frame(self);
                        return;
                    }
                }
            }

            if self.pointer_over.is_layer() {
                if self.try_layer_button(&pointer, pos, button, serial, &mods, origin) {
                    return;
                }
                if button_state == ButtonState::Pressed {
                    let layer = pointer.current_focus().map(|f| f.0);
                    self.focus_layer_if_on_demand(layer, serial);
                    self.maybe_grab_screen_space_click(&pointer, button, forward_serial);
                }
                pointer.button(
                    self,
                    &ButtonEvent {
                        button,
                        state: button_state,
                        serial: forward_serial,
                        time,
                    },
                );
                pointer.frame(self);
                return;
            }

            if self.try_pinned_button(
                &pointer,
                pos,
                button,
                button_state,
                serial,
                forward_serial,
                mods,
                time,
                origin,
            ) {
                return;
            }

            if self.try_pick_button(&pointer, pos, button, serial, mods) {
                return;
            }

            if self.try_suspended_button(&pointer, pos, button, serial, mods) {
                self.swallowed_buttons.insert(button);
                return;
            }

            let context = self.pointer_context(pos);
            let (mut binding, mut modifier_binding) =
                self.modifier_button_binding(&mods, button, context);

            if binding.is_some()
                && context == BindingContext::OnWindow
                && !self.pick_mode()
                && self.target_claims(pos, &mods, config::MouseTrigger::for_button(button))
            {
                binding = None;
                modifier_binding = false;
            }

            if !modifier_binding
                && let Some((DecoTarget::Client(window), hit)) = self.decoration_under(pos)
            {
                if self
                    .surface_under(pos, None)
                    .and_then(|(target, _)| self.window_for_surface_root(&target.0))
                    .is_some_and(|top| top != window)
                {
                } else {
                    let Some(wl_surface) = window.wl_surface().map(|s| s.into_owned()) else {
                        return;
                    };
                    let applied = config::applied_rule(&wl_surface);
                    let is_widget = applied.as_ref().is_some_and(|r| r.is_widget());
                    let immovable = applied.as_ref().is_some_and(|r| r.widget_is_immovable());

                    if button == config::BTN_LEFT {
                        match hit {
                            DecorationHit::CloseButton => {
                                self.swallowed_buttons.insert(button);
                                window.send_close();
                                return;
                            }
                            DecorationHit::TitleBar if !immovable => {
                                let now = std::time::Instant::now();
                                let surface_id = wl_surface.id();
                                if let Some((prev_time, prev_id)) = self.last_titlebar_click.take()
                                    && prev_id == surface_id
                                    && now.duration_since(prev_time) < Duration::from_millis(300)
                                {
                                    self.swallowed_buttons.insert(button);
                                    self.raise_and_focus(&window, serial);
                                    self.decoration_toggle_fit(&window);
                                    return;
                                }
                                self.last_titlebar_click = Some((now, surface_id));
                                self.swallowed_buttons.insert(button);

                                self.raise_and_focus(&window, serial);
                                if !is_widget {
                                    self.arm_click_navigate(&window, pos, button, true);
                                }
                                let window = StageWindow::Client(window);
                                self.start_move(&pointer, &window, pos, button, serial, false);
                                return;
                            }
                            DecorationHit::ResizeBorder(edge)
                            | DecorationHit::Border(Some(edge))
                                if !immovable =>
                            {
                                self.swallowed_buttons.insert(button);
                                self.raise_and_focus(&window, serial);
                                let want_cluster = self.config.decoration_resize_snapped;
                                self.start_compositor_resize_with_edge(
                                    &pointer,
                                    &window,
                                    pos,
                                    button,
                                    serial,
                                    Some(edge),
                                    want_cluster,
                                );
                                return;
                            }
                            DecorationHit::Border(None) if !immovable => {
                                self.swallowed_buttons.insert(button);
                                self.tear_down_popup_grab();
                                if is_widget {
                                    self.set_window_focus(Some(FocusTarget(wl_surface)), serial);
                                } else {
                                    self.raise_and_focus(&window, serial);
                                    self.arm_click_navigate(&window, pos, button, false);
                                }
                                return;
                            }
                            _ => {
                                self.set_window_focus(Some(FocusTarget(wl_surface)), serial);
                            }
                        }
                    }
                }
            }

            if let Some(action) = binding {
                let hold = !modifier_binding && context != BindingContext::OnCanvas;
                match action {
                    MouseAction::Action(ref action) => {
                        if let Some((element, _)) = self.topmost_under(pos, |_, _| true) {
                            self.raise_and_focus_element(&element, serial);
                        }
                        self.swallowed_buttons.insert(button);
                        self.execute_action(action);
                        return;
                    }
                    _ => {
                        if let Some(drag) = self.binding_drag_at(&action, pos, context) {
                            self.start_or_hold_binding_drag(
                                &pointer, drag, pos, button, serial, hold, origin,
                            );
                            return;
                        }
                    }
                }
            }

            let window_under = self.topmost_client_under(pos);

            if let Some(ref window) = window_under {
                let is_widget = window
                    .wl_surface()
                    .and_then(|s| config::applied_rule(&s))
                    .is_some_and(|r| r.is_widget());
                if !is_widget {
                    self.raise_and_focus(window, serial);
                    self.arm_click_navigate(window, pos, button, false);
                } else if let Some((focus, _)) = self.canvas_layer_under(pos) {
                    self.focus_layer_if_on_demand(Some(focus.0), serial);
                } else {
                    self.set_window_focus(
                        window.wl_surface().map(|s| FocusTarget(s.into_owned())),
                        serial,
                    );
                }
            } else if let Some((focus, _)) = self.canvas_layer_under(pos) {
                self.focus_layer_if_on_demand(Some(focus.0), serial);
            }
        }

        let released = button_state == ButtonState::Released;
        let own_grab = released
            && suppression.swallowed
            && pointer
                .grab_start_data()
                .is_some_and(|start| start.button == button && start.focus.is_none());
        let suppress_forward =
            released && (suppression.unsent || (suppression.swallowed && !own_grab));
        if released {
            self.resolve_pick(button);
        }

        if !suppress_forward {
            pointer.button(
                self,
                &ButtonEvent {
                    button,
                    state: button_state,
                    serial: forward_serial,
                    time,
                },
            );
            pointer.frame(self);
        }

        if released {
            self.resolve_click_navigate(button, pointer.current_location());
        }
    }

    fn maybe_grab_screen_space_click(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        button: u32,
        serial: smithay::utils::Serial,
    ) {
        if pointer.is_grabbed() {
            return;
        }
        let Some(target) = pointer.current_focus() else {
            return;
        };
        let canvas_pos_0 = pointer.current_location();
        let screen_pos_0 = canvas_to_screen(CanvasPos(canvas_pos_0), self.camera(), self.zoom()).0;
        let Some((focus, adjusted_0)) = self.pointer_focus_under_pick(screen_pos_0, canvas_pos_0)
        else {
            return;
        };
        if focus != target {
            return;
        }
        let screen_loc = asciiwm::canvas::screen_space_origin(
            adjusted_0,
            CanvasPos(canvas_pos_0),
            asciiwm::canvas::ScreenPos(screen_pos_0),
        )
        .0;
        let start_data = GrabStartData {
            focus: Some((focus, adjusted_0)),
            button,
            location: canvas_pos_0,
        };
        let grab = crate::grabs::ScreenSpaceClickGrab {
            start_data,
            screen_loc,
        };
        pointer.set_grab(self, grab, serial, smithay::input::pointer::Focus::Keep);
    }

    fn layer_button_binding(
        &self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        mods: &smithay::input::keyboard::ModifiersState,
        button: u32,
    ) -> Option<MouseAction> {
        if pointer.is_grabbed() {
            return None;
        }
        self.press_binding(mods, button, BindingContext::Anywhere)
            .filter(|b| {
                matches!(
                    b,
                    MouseAction::PanViewport
                        | MouseAction::AdaptivePan(_)
                        | MouseAction::CenterNearest
                        | MouseAction::FocusNearest
                        | MouseAction::Action(_)
                )
            })
    }

    fn try_layer_button(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: Serial,
        mods: &smithay::input::keyboard::ModifiersState,
        origin: PressOrigin,
    ) -> bool {
        let hold = config::Modifiers::from_state(mods).is_empty();
        let drag = match self.layer_button_binding(pointer, mods, button) {
            Some(MouseAction::PanViewport) => BindingDrag::Pan {
                from_empty_canvas: false,
            },
            Some(MouseAction::CenterNearest) => BindingDrag::Navigate(Action::CenterNearest),
            Some(MouseAction::FocusNearest) => BindingDrag::Navigate(Action::FocusNearest),
            Some(MouseAction::AdaptivePan(action)) => BindingDrag::AdaptivePan {
                from_empty_canvas: false,
                action,
            },
            Some(MouseAction::Action(action)) => {
                self.swallowed_buttons.insert(button);
                self.execute_action(&action);
                return true;
            }
            _ => return false,
        };
        self.start_or_hold_binding_drag(pointer, drag, pos, button, serial, hold, origin);
        true
    }

    pub(crate) fn try_suspended_button(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: smithay::utils::Serial,
        mods: smithay::input::keyboard::ModifiersState,
    ) -> bool {
        let Some((DecoTarget::Suspended(s), hit)) = self.decoration_under(pos) else {
            return false;
        };
        let id = s.id;

        let (binding, modifier_binding) =
            self.modifier_button_binding(&mods, button, BindingContext::OnWindow);
        match binding {
            Some(action @ (MouseAction::MoveWindow | MouseAction::MoveSnappedWindows))
                if modifier_binding =>
            {
                let want_cluster = matches!(action, MouseAction::MoveSnappedWindows);
                self.focus_and_raise_suspended(id);
                let element = StageWindow::Suspended(s);
                self.start_move(pointer, &element, pos, button, serial, want_cluster);
                return true;
            }
            Some(action @ (MouseAction::ResizeWindow | MouseAction::ResizeWindowSnapped))
                if modifier_binding =>
            {
                let want_cluster = matches!(action, MouseAction::ResizeWindowSnapped);
                self.focus_and_raise_suspended(id);
                self.start_suspended_resize(pointer, &s, pos, button, serial, None, want_cluster);
                return true;
            }
            Some(_) if modifier_binding => return false,
            _ if viewport_drag_passes_through(binding.as_ref(), button) => return false,
            _ => {}
        }

        if button == config::BTN_LEFT {
            match hit {
                DecorationHit::CloseButton => self.dismiss_suspended(id),
                DecorationHit::Label => {
                    self.focus_and_raise_suspended(id);
                    self.relaunch_suspended(id);
                }
                DecorationHit::TitleBar => {
                    self.focus_and_raise_suspended(id);
                    let element = StageWindow::Suspended(s);
                    self.start_move(pointer, &element, pos, button, serial, false);
                }
                DecorationHit::ResizeBorder(edge) | DecorationHit::Border(Some(edge)) => {
                    self.focus_and_raise_suspended(id);
                    let want_cluster = self.config.decoration_resize_snapped;
                    self.start_suspended_resize(
                        pointer,
                        &s,
                        pos,
                        button,
                        serial,
                        Some(edge),
                        want_cluster,
                    );
                }
                DecorationHit::Body | DecorationHit::Border(None) => {
                    self.tear_down_popup_grab();
                    self.focus_and_raise_suspended(id);
                }
            }
            return true;
        }

        self.focus_and_raise_suspended(id);
        true
    }

    pub(crate) fn try_pick_button(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: smithay::utils::Serial,
        mods: smithay::input::keyboard::ModifiersState,
    ) -> bool {
        if !self.pick_mode() {
            return false;
        }
        if pointer.is_grabbed() {
            return false;
        }
        let (binding, modifier_binding) =
            self.modifier_button_binding(&mods, button, BindingContext::OnWindow);
        if modifier_binding || viewport_drag_passes_through(binding.as_ref(), button) {
            return false;
        }

        let Some((target, edge)) = self.pick_target_under(pos) else {
            return false;
        };

        self.swallowed_buttons.insert(button);
        match &target {
            PickTarget::Client(window) => self.raise_and_focus(window, serial),
            PickTarget::Suspended(id) => self.focus_and_raise_suspended(*id),
        }
        if button == config::BTN_LEFT || button == config::BTN_MIDDLE {
            self.arm_pick(target, pos, button, edge);
        }
        true
    }

    pub(crate) fn maybe_promote_pick(
        &mut self,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> bool {
        let Some(pending) = self.pending_pick.as_ref() else {
            return false;
        };
        let button = pending.button;
        let output = pending.output.clone();
        let press_screen_pos = pending.press_screen_pos;
        let target = pending.target.clone();
        let edge = pending.edge;

        if !self.held_buttons.contains(&button) {
            self.cancel_pick();
            return false;
        }
        let pointer = self.seat.get_pointer().unwrap();
        if pointer.is_grabbed() {
            return false;
        }
        if self.active_output().as_ref() != Some(&output) {
            return false;
        }
        let cur_screen = canvas_to_screen(CanvasPos(canvas_pos), self.camera(), self.zoom()).0;
        let dx = cur_screen.x - press_screen_pos.x;
        let dy = cur_screen.y - press_screen_pos.y;
        if dx * dx + dy * dy <= CLICK_NAVIGATE_SLOP * CLICK_NAVIGATE_SLOP {
            return false;
        }

        let serial = SERIAL_COUNTER.next_serial();
        self.cancel_pick();
        if button != config::BTN_LEFT {
            return false;
        }
        if let Some(edge) = edge {
            let start = screen_to_canvas(ScreenPos(press_screen_pos), self.camera(), self.zoom()).0;
            let want_cluster = self.config.decoration_resize_snapped;
            return match target {
                PickTarget::Client(window) => self.start_compositor_resize_with_edge(
                    &pointer,
                    &window,
                    start,
                    button,
                    serial,
                    Some(edge),
                    want_cluster,
                ),
                PickTarget::Suspended(id) => self.find_suspended(id).is_some_and(|s| {
                    self.start_suspended_resize(
                        &pointer,
                        &s,
                        start,
                        button,
                        serial,
                        Some(edge),
                        want_cluster,
                    )
                }),
            };
        }
        let element = match target {
            PickTarget::Client(window) => StageWindow::Client(window),
            PickTarget::Suspended(id) => {
                let Some(s) = self.find_suspended(id) else {
                    return false;
                };
                StageWindow::Suspended(s)
            }
        };
        if !self.start_move(&pointer, &element, canvas_pos, button, serial, false) {
            return false;
        }
        self.cursor.grab_cursor = true;
        self.cursor.cursor_status = CursorImageStatus::Named(CursorIcon::Grabbing);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn start_or_hold_binding_drag(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        mut drag: BindingDrag,
        pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: Serial,
        hold: bool,
        origin: PressOrigin,
    ) {
        if hold && let Some(output) = self.active_output() {
            if let BindingDrag::Resize { window, edge, .. } = &mut drag {
                *edge = self.resize_edge_at(window, pos);
            }
            self.held_back_press = Some(HeldBackPress {
                button,
                screen_pos: canvas_to_screen(CanvasPos(pos), self.camera(), self.zoom()).0,
                output,
                drag,
                origin,
            });
            return;
        }
        self.swallowed_buttons.insert(button);
        self.start_binding_drag(pointer, drag, pos, button, serial);
    }

    fn binding_drag_at(
        &self,
        action: &MouseAction,
        pos: Point<f64, smithay::utils::Logical>,
        context: BindingContext,
    ) -> Option<BindingDrag> {
        let moves = match action {
            MouseAction::MoveWindow | MouseAction::MoveSnappedWindows => true,
            MouseAction::ResizeWindow | MouseAction::ResizeWindowSnapped => false,
            MouseAction::PanViewport => {
                return Some(BindingDrag::Pan {
                    from_empty_canvas: context == BindingContext::OnCanvas,
                });
            }
            MouseAction::CenterNearest => {
                return Some(BindingDrag::Navigate(Action::CenterNearest));
            }
            MouseAction::FocusNearest => return Some(BindingDrag::Navigate(Action::FocusNearest)),
            MouseAction::AdaptivePan(action) => {
                return Some(BindingDrag::AdaptivePan {
                    from_empty_canvas: context == BindingContext::OnCanvas,
                    action: action.clone(),
                });
            }
            MouseAction::Action(_) | MouseAction::Zoom => return None,
        };
        if self.stage.has_pinned()
            && let Some(window) = self
                .pinned_owner_under(canvas_to_screen(CanvasPos(pos), self.camera(), self.zoom()).0)
        {
            if window.widget_is_immovable() {
                return None;
            }
            return Some(if moves {
                BindingDrag::PinnedMove(window)
            } else {
                BindingDrag::Resize {
                    window,
                    cluster: false,
                    edge: None,
                }
            });
        }
        let window = self
            .topmost_client_under(pos)
            .filter(|w| !w.widget_is_immovable())?;
        let cluster = matches!(
            action,
            MouseAction::MoveSnappedWindows | MouseAction::ResizeWindowSnapped
        );
        Some(if moves {
            BindingDrag::Move { window, cluster }
        } else {
            BindingDrag::Resize {
                window,
                cluster,
                edge: None,
            }
        })
    }

    fn start_binding_drag(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        drag: BindingDrag,
        pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: Serial,
    ) -> bool {
        match drag {
            BindingDrag::Move { window, cluster } => {
                self.raise_and_focus(&window, serial);
                let window = StageWindow::Client(window);
                self.start_move(pointer, &window, pos, button, serial, cluster)
            }
            BindingDrag::Resize {
                window,
                cluster,
                edge,
            } => {
                self.raise_and_focus(&window, serial);
                self.start_compositor_resize_with_edge(
                    pointer, &window, pos, button, serial, edge, cluster,
                )
            }
            BindingDrag::PinnedMove(window) => {
                self.raise_and_focus(&window, serial);
                let window = StageWindow::Client(window);
                self.start_move(pointer, &window, pos, button, serial, false)
            }
            BindingDrag::Pan { from_empty_canvas } => {
                self.start_pan_grab(pointer, pos, button, serial, from_empty_canvas)
            }
            BindingDrag::Navigate(action) => {
                self.start_navigate_grab(pointer, pos, button, serial, action)
            }
            BindingDrag::AdaptivePan {
                from_empty_canvas,
                action,
            } => self.start_adaptive_pan_grab(
                pointer,
                pos,
                button,
                serial,
                from_empty_canvas,
                action,
            ),
            BindingDrag::Unresolved { action, .. } => {
                match self.binding_drag_at(&action, pos, BindingContext::OnWindow) {
                    Some(drag) => self.start_binding_drag(pointer, drag, pos, button, serial),
                    None => false,
                }
            }
        }
    }

    fn resolve_held_back_press(
        &mut self,
        button: u32,
        button_state: ButtonState,
        time: InputTime,
        suppression: &mut ReleaseSuppression,
    ) {
        let Some(held_button) = self.held_back_press.as_ref().map(|held| held.button) else {
            return;
        };
        match button_state {
            ButtonState::Released if button == held_button => {
                self.deliver_held_press(time);
                suppression.swallowed |= self.swallowed_buttons.remove(&button);
                suppression.unsent |= self.unsent_buttons.remove(&button);
            }
            ButtonState::Pressed if button == held_button => self.held_back_press = None,
            ButtonState::Pressed if self.held_buttons.contains(&held_button) => {
                self.deliver_held_press(time);
            }
            ButtonState::Pressed => self.held_back_press = None,
            ButtonState::Released => {}
        }
    }

    fn deliver_held_press(&mut self, time: InputTime) {
        let Some(held) = self.held_back_press.take() else {
            return;
        };
        let grabbed = self.seat.get_pointer().unwrap().is_grabbed();
        if grabbed || self.active_output().as_ref() != Some(&held.output) {
            self.unsent_buttons.insert(held.button);
            return;
        }
        let origin = PressOrigin {
            forward_serial: held.origin.forward_serial.filter(|_| self.pointer_at_pen()),
            ..held.origin
        };
        self.replaying_press = true;
        self.pointer_button(
            held.button,
            ButtonState::Pressed,
            time,
            origin,
            ReleaseSuppression::default(),
        );
        self.replaying_press = false;
    }

    pub(crate) fn maybe_promote_held_press(
        &mut self,
        canvas_pos: Point<f64, smithay::utils::Logical>,
    ) -> bool {
        let Some(held) = self.held_back_press.as_ref() else {
            return false;
        };
        if !self.held_buttons.contains(&held.button) {
            self.held_back_press = None;
            return false;
        }
        let pointer = self.seat.get_pointer().unwrap();
        if pointer.is_grabbed()
            || self.active_output().as_ref() != Some(&held.output)
            || self.pointer_constraint_locked()
        {
            return false;
        }
        let cur_screen = canvas_to_screen(CanvasPos(canvas_pos), self.camera(), self.zoom()).0;
        let dx = cur_screen.x - held.screen_pos.x;
        let dy = cur_screen.y - held.screen_pos.y;
        if dx * dx + dy * dy <= CLICK_NAVIGATE_SLOP * CLICK_NAVIGATE_SLOP {
            return false;
        }

        let Some(held) = self.held_back_press.take() else {
            return false;
        };
        if self.is_fullscreen() {
            self.exit_fullscreen();
        }
        let gone = held
            .drag
            .window()
            .is_some_and(|w| !w.alive() || self.stage.position_of(w).is_none());
        let pin_flipped = match &held.drag {
            BindingDrag::Move { window, .. } => self.stage.pin_of(window).is_some(),
            BindingDrag::PinnedMove(window) => self.stage.pin_of(window).is_none(),
            _ => false,
        };
        if gone || pin_flipped {
            self.unsent_buttons.insert(held.button);
            return true;
        }
        let start = screen_to_canvas(ScreenPos(held.screen_pos), self.camera(), self.zoom()).0;
        let serial = SERIAL_COUNTER.next_serial();
        if self.start_binding_drag(&pointer, held.drag, start, held.button, serial) {
            self.swallowed_buttons.insert(held.button);
        } else {
            self.unsent_buttons.insert(held.button);
        }
        true
    }

    pub(crate) fn start_move(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        element: &StageWindow,
        pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: smithay::utils::Serial,
        cluster: bool,
    ) -> bool {
        let start = GrabStartData {
            focus: None,
            button,
            location: pos,
        };
        let Some(grab) = self.begin_move(element, start, self.active_output(), cluster) else {
            return false;
        };
        pointer.set_grab(self, grab, serial, Focus::Clear);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn start_suspended_resize(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        s: &Rc<SuspendedWindow>,
        pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: smithay::utils::Serial,
        explicit_edge: Option<xdg_toplevel::ResizeEdge>,
        want_cluster: bool,
    ) -> bool {
        let element = StageWindow::Suspended(s.clone());
        let Some(origin) = self.stage.position_of(&element) else {
            return false;
        };
        let Some(output) = self.active_output() else {
            return false;
        };
        let size = s.size.get();
        let edges =
            explicit_edge.unwrap_or_else(|| edges_from_position(pos, origin.to_f64(), size));
        self.cursor.grab_cursor = true;
        self.cursor.cursor_status = CursorImageStatus::Named(resize_cursor(edges));
        let start_data = GrabStartData {
            focus: None,
            button,
            location: pos,
        };
        let cluster_resize = if want_cluster {
            self.cluster_snapshot_for_resize(&element, edges)
        } else {
            ClusterResizeSnapshot::empty()
        };
        self.arm_interactive_move(&s.id);
        let suspended_constraints =
            crate::grabs::SizeConstraints::for_suspended(self.suspended_chrome());
        let grab = ResizeGrab::new(
            start_data,
            s.id,
            edges,
            origin,
            size,
            output,
            suspended_constraints,
            cluster_resize,
            None,
            None,
        );
        pointer.set_grab(self, grab, serial, Focus::Clear);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn try_pinned_button(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        button_state: ButtonState,
        serial: smithay::utils::Serial,
        forward_serial: smithay::utils::Serial,
        mods: smithay::input::keyboard::ModifiersState,
        time: InputTime,
        origin: PressOrigin,
    ) -> bool {
        if !self.stage.has_pinned() {
            return false;
        }
        let screen_pos = canvas_to_screen(CanvasPos(pos), self.camera(), self.zoom()).0;

        let (mut binding, mut modifier_binding) =
            self.modifier_button_binding(&mods, button, BindingContext::OnWindow);

        if binding.is_some()
            && self.target_claims(pos, &mods, config::MouseTrigger::for_button(button))
        {
            binding = None;
            modifier_binding = false;
        }

        if !modifier_binding
            && button == config::BTN_LEFT
            && let PinnedChrome::Hit(window, hit) = self.pinned_decoration_under(screen_pos)
        {
            let immovable = window
                .wl_surface()
                .and_then(|s| config::applied_rule(&s))
                .is_some_and(|r| r.widget_is_immovable());
            self.swallowed_buttons.insert(button);
            match hit {
                DecorationHit::CloseButton => window.send_close(),
                DecorationHit::TitleBar if !immovable => {
                    self.raise_and_focus(&window, serial);
                    let window = StageWindow::Client(window);
                    self.start_move(pointer, &window, pos, button, serial, false);
                }
                DecorationHit::ResizeBorder(edge) | DecorationHit::Border(Some(edge))
                    if !immovable =>
                {
                    self.raise_and_focus(&window, serial);
                    self.start_compositor_resize_with_edge(
                        pointer,
                        &window,
                        pos,
                        button,
                        serial,
                        Some(edge),
                        false,
                    );
                }
                DecorationHit::Border(None) if !immovable => {
                    self.tear_down_popup_grab();
                    if window.is_widget() {
                        self.set_window_focus(
                            window.wl_surface().map(|s| FocusTarget(s.into_owned())),
                            serial,
                        );
                    } else {
                        self.raise_and_focus(&window, serial);
                    }
                }
                _ => {
                    if let Some(s) = window.wl_surface() {
                        self.set_window_focus(Some(FocusTarget(s.into_owned())), serial);
                    }
                }
            }
            return true;
        }

        let Some(window) = self.pinned_owner_under(screen_pos) else {
            return false;
        };
        if let Some(
            action @ (MouseAction::PanViewport
            | MouseAction::CenterNearest
            | MouseAction::FocusNearest
            | MouseAction::AdaptivePan(_)),
        ) = &binding
            && let Some(drag) = self.binding_drag_at(action, pos, BindingContext::OnWindow)
        {
            let hold = !modifier_binding;
            self.start_or_hold_binding_drag(pointer, drag, pos, button, serial, hold, origin);
            return true;
        }
        if let Some(action) = binding
            && !window.widget_is_immovable()
        {
            match action {
                MouseAction::MoveWindow | MouseAction::MoveSnappedWindows => {
                    let drag = BindingDrag::PinnedMove(window);
                    let hold = !modifier_binding;
                    self.start_or_hold_binding_drag(
                        pointer, drag, pos, button, serial, hold, origin,
                    );
                    return true;
                }
                MouseAction::ResizeWindow | MouseAction::ResizeWindowSnapped => {
                    let drag = BindingDrag::Resize {
                        window,
                        cluster: false,
                        edge: None,
                    };
                    let hold = !modifier_binding;
                    self.start_or_hold_binding_drag(
                        pointer, drag, pos, button, serial, hold, origin,
                    );
                    return true;
                }
                MouseAction::Action(ref a) => {
                    self.raise_and_focus(&window, serial);
                    let a = a.clone();
                    self.swallowed_buttons.insert(button);
                    self.execute_action(&a);
                    return true;
                }
                _ => {}
            }
        }
        if window.is_widget() {
            self.set_window_focus(
                window.wl_surface().map(|s| FocusTarget(s.into_owned())),
                serial,
            );
        } else {
            self.raise_and_focus(&window, serial);
        }
        if button_state == ButtonState::Pressed {
            self.maybe_grab_screen_space_click(pointer, button, forward_serial);
        }
        pointer.button(
            self,
            &ButtonEvent {
                button,
                state: button_state,
                serial: forward_serial,
                time,
            },
        );
        pointer.frame(self);
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_compositor_resize_with_edge(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        window: &smithay::desktop::Window,
        pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: smithay::utils::Serial,
        explicit_edge: Option<xdg_toplevel::ResizeEdge>,
        want_cluster: bool,
    ) -> bool {
        let Some(initial_window_location) = self.stage.position_of(window) else {
            return false;
        };
        let initial_window_size = window.geometry().size;

        let Some(wl_surface) = window.wl_surface().map(|s| s.into_owned()) else {
            return false;
        };

        let pinned_site = self.stage.pin_of(window).cloned();
        let pinned_initial_screen_pos = pinned_site.as_ref().map(|s| s.screen_pos);
        let pinned_output = pinned_site
            .as_ref()
            .and_then(|s| self.output_by_name(&s.output));
        let Some(output) = pinned_output.or_else(|| self.active_output()) else {
            return false;
        };

        let Some(edges) = explicit_edge.or_else(|| self.resize_edge_at(window, pos)) else {
            return false;
        };

        self.begin_client_resize(
            window,
            &wl_surface,
            edges,
            initial_window_size,
            pinned_initial_screen_pos,
        );

        self.cursor.grab_cursor = true;
        self.cursor.cursor_status = CursorImageStatus::Named(resize_cursor(edges));

        let start_data = GrabStartData {
            focus: None,
            button,
            location: pos,
        };
        let cluster_resize = if want_cluster && pinned_initial_screen_pos.is_none() {
            self.cluster_snapshot_for_resize(&StageWindow::Client(window.clone()), edges)
        } else {
            ClusterResizeSnapshot::empty()
        };
        let constraints = crate::grabs::SizeConstraints::for_window(window);
        let locked_ratio = crate::grabs::locked_ratio_for(window, initial_window_size);
        let grab = ResizeGrab::new(
            start_data,
            window.clone(),
            edges,
            initial_window_location,
            initial_window_size,
            output,
            constraints,
            cluster_resize,
            pinned_initial_screen_pos,
            locked_ratio,
        );
        pointer.set_grab(self, grab, serial, Focus::Clear);
        true
    }

    fn resize_edge_at(
        &self,
        window: &smithay::desktop::Window,
        pos: Point<f64, smithay::utils::Logical>,
    ) -> Option<xdg_toplevel::ResizeEdge> {
        let size = window.geometry().size;
        if let Some((sp, output)) = self.stage.pin_of(window).and_then(|site| {
            self.output_by_name(&site.output)
                .map(|o| (site.screen_pos, o))
        }) {
            let (camera, zoom) = {
                let os = crate::state::output_state(&output);
                (os.camera, os.zoom)
            };
            let screen_pos = canvas_to_screen(CanvasPos(pos), camera, zoom).0;
            return Some(edges_from_position(screen_pos, sp.to_f64(), size));
        }
        let location = self.stage.position_of(window)?;
        Some(edges_from_position(pos, location.to_f64(), size))
    }

    fn nested_input(&self) -> bool {
        matches!(self.backend, Some(crate::backend::Backend::Winit(_)))
    }

    pub(super) fn axis_source<I: InputBackend>(&self, event: &I::PointerAxisEvent) -> AxisSource {
        if !self.nested_input() {
            return event.source();
        }
        if event.amount_v120(Axis::Vertical).is_some() {
            AxisSource::Wheel
        } else {
            AxisSource::Continuous
        }
    }

    pub(super) fn on_pointer_axis<I: InputBackend>(&mut self, event: I::PointerAxisEvent) {
        if self.space.outputs().next().is_none() {
            return;
        }
        self.refresh_pointer_focus();
        let over_layer = self.pointer_over.is_layer();

        let keyboard = self.seat.get_keyboard().unwrap();
        let mods = keyboard.modifier_state();
        let pointer = self.seat.get_pointer().unwrap();
        let mut pos = pointer.current_location();
        let source = self.axis_source::<I>(&event);

        let amounts = self.damp_axis_amounts::<I>(&event, source);

        if matches!(source, AxisSource::Wheel | AxisSource::WheelTilt) {
            let v = event
                .amount_v120(Axis::Vertical)
                .map(|v| v / 120.0)
                .or_else(|| event.amount(Axis::Vertical).map(|v| v / 15.0))
                .unwrap_or(0.0);
            let notch_context = if over_layer {
                BindingContext::Anywhere
            } else if self.is_fullscreen() {
                BindingContext::OnWindow
            } else {
                self.pointer_context(pos)
            };
            if v != 0.0
                && let Some(MouseAction::Action(act)) = self
                    .config
                    .mouse_wheel_step_lookup_ctx(&mods, v < 0.0, notch_context)
                    .cloned()
                && (over_layer || !self.pass_mouse_claims_notch(pos, &mods, v < 0.0, notch_context))
            {
                if matches!(act, Action::ZoomIn | Action::ZoomOut) {
                    self.note_wheel_zoom_event(Event::time(&event).millis());
                }
                if self.wheel_notch_accum != 0.0 && self.wheel_notch_accum.signum() != v.signum() {
                    self.wheel_notch_accum = 0.0;
                }
                self.wheel_notch_accum += v;
                let whole = self.wheel_notch_accum.abs().floor();
                self.wheel_notch_accum -= self.wheel_notch_accum.signum() * whole;
                let notches = (whole as u32).min(10);
                for _ in 0..notches {
                    self.execute_action_as(&act, ZoomStepKind::Continued);
                }
                self.reset_scroll_window();
                let frame = AxisFrame::new(Event::time(&event));
                pointer.axis(self, frame);
                pointer.frame(self);
                return;
            }
        }

        if self.is_fullscreen() {
            let fs_context = if over_layer {
                BindingContext::Anywhere
            } else {
                BindingContext::OnWindow
            };
            let mut fs_scroll = self
                .config
                .mouse_scroll_lookup_ctx(&mods, source, fs_context)
                .cloned();
            if fs_scroll.is_some()
                && !over_layer
                && self.fullscreen_claims(&mods, config::MouseTrigger::for_axis_source(source))
            {
                fs_scroll = None;
            }
            match fs_scroll {
                Some(MouseAction::PanViewport | MouseAction::Zoom) => {
                    self.exit_fullscreen();
                    pos = pointer.current_location();
                }
                Some(_) => {}
                None => {
                    let frame = build_client_axis_frame::<I>(&event, source, amounts);
                    self.forward_client_axis(frame, amounts);
                    return;
                }
            }
        }

        let recent_pan = self.last_scroll_pan().is_some_and(|t: std::time::Instant| {
            t.elapsed() < std::time::Duration::from_millis(150)
        });
        let context = if over_layer {
            BindingContext::Anywhere
        } else if recent_pan {
            BindingContext::OnCanvas
        } else {
            self.pointer_context(pos)
        };
        if context == BindingContext::OnWindow {
            self.touch_young_window_under_pointer();
        }

        let mut action = self
            .config
            .mouse_scroll_lookup_ctx(&mods, source, context)
            .cloned();

        if action.is_some()
            && context == BindingContext::OnWindow
            && !self.pick_mode()
            && self.target_claims(pos, &mods, config::MouseTrigger::for_axis_source(source))
        {
            action = None;
        }

        if action.is_none()
            && !self.pointer_over.is_screen_space()
            && self.pick_mode()
            && self.pick_target_under(pos).is_some()
        {
            action = self
                .config
                .mouse_scroll_lookup_ctx(&mods, source, BindingContext::OnCanvas)
                .cloned();
        }

        if let Some(action) = action {
            let mut panned = false;
            match action {
                MouseAction::PanViewport => {
                    let h = amounts.0.unwrap_or(0.0);
                    let v = amounts.1.unwrap_or(0.0);
                    if h != 0.0 || v != 0.0 {
                        if source == AxisSource::Finger {
                            self.set_last_scroll_pan(Some(std::time::Instant::now()));
                        }
                        panned = true;
                        if source == AxisSource::Finger
                            && self.config.trackpad.scroll_liftoff_damping
                        {
                            self.record_scroll_sample(amounts, Event::time(&event).millis());
                        }
                        let s = self.config.trackpad_speed;
                        let canvas_delta: Point<f64, smithay::utils::Logical> =
                            Point::from((h * s / self.zoom(), v * s / self.zoom()));
                        let canvas_delta =
                            self.drift_pan(canvas_delta, Event::time(&event).millis());
                        if canvas_delta.x != 0.0 || canvas_delta.y != 0.0 {
                            let new_pos = pos + canvas_delta;
                            if self.pointer_constraint_locked() {
                                self.warp_pointer(new_pos);
                            } else {
                                let serial = SERIAL_COUNTER.next_serial();
                                let screen_pos = canvas_to_screen(
                                    CanvasPos(new_pos),
                                    self.camera(),
                                    self.zoom(),
                                )
                                .0;
                                let under = self.pointer_focus_under_pick(screen_pos, new_pos);
                                self.dispatch_compositor_pointer_motion(
                                    under,
                                    new_pos,
                                    serial,
                                    Event::time(&event),
                                );
                            }
                        }
                    } else if source == AxisSource::Finger {
                        self.launch_momentum();
                    }
                }
                MouseAction::Zoom => {
                    let v = event
                        .amount(Axis::Vertical)
                        .or_else(|| event.amount_v120(Axis::Vertical).map(|v| v * 15.0 / 120.0))
                        .unwrap_or(0.0);
                    if v != 0.0 {
                        self.note_wheel_zoom_event(Event::time(&event).millis());
                        let steps = -v / 30.0 * self.config.zoom_mouse_speed;
                        let factor = self.config.zoom_step.powf(steps);
                        let cur_zoom = self.zoom();
                        let base_zoom = self.zoom_target().unwrap_or(cur_zoom);
                        let clamped =
                            (base_zoom * factor).clamp(self.min_zoom(), self.config.zoom_max);
                        let target_zoom =
                            self.stepped_zoom(ZoomStepKind::Continued, base_zoom, clamped);

                        if target_zoom != base_zoom {
                            self.user_moved_camera();
                            let camera = self.camera();
                            let screen_pos = canvas_to_screen(CanvasPos(pos), camera, cur_zoom).0;
                            let own_flight = self
                                .with_output_state(|os| {
                                    os.wheel_zoom_flight
                                        .filter(|&flight| {
                                            Some(flight)
                                                == os.zoom_animation_anchor.zip(os.zoom_target)
                                        })
                                        .map(|(anchor, _)| anchor)
                                })
                                .flatten();
                            let zoom_flying = own_flight.is_some();
                            let pivot = match own_flight {
                                Some(flight) => {
                                    pos + (zoom_anchor_camera(
                                        flight.canvas,
                                        flight.screen,
                                        cur_zoom,
                                    ) - camera)
                                }
                                None => pos,
                            };
                            let landing = zoom_anchor_camera(pivot, screen_pos, target_zoom);
                            let heading = self.landing_view();
                            let mut allowed =
                                self.hand_camera((camera, cur_zoom), landing, target_zoom);
                            if zoom_flying {
                                allowed = self.hand_camera(heading, allowed, target_zoom);
                            }
                            let anchor = if allowed == landing {
                                pivot
                            } else {
                                pivot + (allowed - landing)
                            };
                            self.with_output_state(|os| {
                                let flight = ZoomAnimationAnchor {
                                    canvas: anchor,
                                    screen: screen_pos,
                                };
                                os.zoom_target = Some(target_zoom);
                                os.zoom_animation_anchor = Some(flight);
                                os.wheel_zoom_flight = Some((flight, target_zoom));
                                os.camera_target = None;
                                os.overview_return = None;
                                os.momentum.stop();
                            });
                        }
                    } else if source == AxisSource::Finger
                        && event.amount(Axis::Horizontal).unwrap_or(0.0) == 0.0
                    {
                        self.with_output_state(|os| {
                            os.zoom_step_detent = None;
                            os.wheel_zoom_msec = None;
                        });
                    }
                }
                _ => {}
            }
            if !panned {
                self.reset_scroll_window();
            }
            let frame = AxisFrame::new(Event::time(&event));
            pointer.axis(self, frame);
            pointer.frame(self);
            return;
        }

        if !over_layer
            && !self.pointer_over.is_screen_space()
            && matches!(
                self.decoration_under(pos),
                Some((DecoTarget::Suspended(_), _))
            )
        {
            self.reset_scroll_window();
            let frame = AxisFrame::new(Event::time(&event));
            pointer.axis(self, frame);
            pointer.frame(self);
            return;
        }
        let frame = build_client_axis_frame::<I>(&event, source, amounts);
        self.forward_client_axis(frame, amounts);
    }

    fn note_wheel_zoom_event(&mut self, time: u32) {
        self.with_output_state(|os| {
            let continues = os
                .wheel_zoom_msec
                .is_some_and(|last| time.wrapping_sub(last) <= WHEEL_ZOOM_RUN_GAP_MS);
            if !continues {
                os.zoom_step_detent = None;
            }
            os.wheel_zoom_msec = Some(time);
        });
    }

    fn reset_scroll_window(&mut self) {
        self.scroll_window.clear();
        self.scroll_window_time = None;
        self.scroll_last_frame = None;
    }

    fn damp_axis_amounts<I: InputBackend>(
        &mut self,
        event: &I::PointerAxisEvent,
        source: AxisSource,
    ) -> (Option<f64>, Option<f64>) {
        let raw = (event.amount(Axis::Horizontal), event.amount(Axis::Vertical));
        if source != AxisSource::Finger || !self.config.trackpad.scroll_liftoff_damping {
            self.reset_scroll_window();
            return raw;
        }

        let time = Event::time(event).millis();
        if self
            .scroll_window_time
            .is_some_and(|t| time.wrapping_sub(t) > SCROLL_IDLE_MS)
        {
            self.reset_scroll_window();
        }

        let (mean_h, mean_v) = self.scroll_window_mean_abs();
        let mut damped = raw;
        cap_axis(&mut damped.0, mean_h.or(mean_v).map(|m| m * SCROLL_CLAMP));
        cap_axis(&mut damped.1, mean_v.or(mean_h).map(|m| m * SCROLL_CLAMP));
        damped
    }

    fn record_scroll_sample(&mut self, amounts: (Option<f64>, Option<f64>), time: u32) {
        if self.scroll_window.len() == SCROLL_WINDOW_LEN {
            self.scroll_window.pop_front();
        }
        self.scroll_window.push_back(amounts);
        self.scroll_window_time = Some(time);
    }

    fn forward_client_axis(&mut self, frame: AxisFrame, amounts: (Option<f64>, Option<f64>)) {
        let is_finger = frame.source == Some(AxisSource::Finger);
        if !is_finger || !self.config.trackpad.scroll_liftoff_damping {
            self.reset_scroll_window();
            self.send_axis_frame(frame);
            return;
        }

        if frame.stop.0 && frame.stop.1 {
            self.send_parting_delta(frame.time);
            self.reset_scroll_window();
            self.send_axis_frame(frame);
            return;
        }

        self.record_scroll_sample(amounts, frame.time.millis());
        let focus = self.seat.get_pointer().unwrap().current_focus();
        self.scroll_last_frame = Some((frame, focus));
        self.send_axis_frame(frame);
    }

    fn scroll_window_mean_abs(&self) -> (Option<f64>, Option<f64>) {
        let mut sum = (0.0, 0.0);
        let mut count = (0usize, 0usize);
        for (h, v) in &self.scroll_window {
            if let Some(h) = h {
                sum.0 += h.abs();
                count.0 += 1;
            }
            if let Some(v) = v {
                sum.1 += v.abs();
                count.1 += 1;
            }
        }
        let mean =
            |sum: f64, count: usize| (count >= SCROLL_WINDOW_MIN).then(|| sum / count as f64);
        (mean(sum.0, count.0), mean(sum.1, count.1))
    }

    fn send_parting_delta(&mut self, time: InputTime) {
        let Some((template, focus)) = self.scroll_last_frame.clone() else {
            return;
        };
        if self.seat.get_pointer().unwrap().current_focus() != focus {
            return;
        }
        if self.scroll_window.is_empty() {
            return;
        }
        let mut sum = (0.0, 0.0);
        let mut count = (0usize, 0usize);
        for (dh, dv) in &self.scroll_window {
            if let Some(dh) = dh {
                sum.0 += dh;
                count.0 += 1;
            }
            if let Some(dv) = dv {
                sum.1 += dv;
                count.1 += 1;
            }
        }
        let mean = |sum: f64, count: usize| {
            if count == 0 {
                0.0
            } else {
                sum / count as f64 * SCROLL_FLING
            }
        };
        let (h, v) = (mean(sum.0, count.0), mean(sum.1, count.1));
        if h == 0.0 && v == 0.0 {
            return;
        }
        let mut parting = template;
        parting.time = time;
        parting.axis = (h, v);
        parting.v120 = None;
        parting.stop = (false, false);
        self.send_axis_frame(parting);
    }

    fn send_axis_frame(&mut self, frame: AxisFrame) {
        let pointer = self.seat.get_pointer().unwrap();
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    fn start_pan_grab(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        canvas_pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: Serial,
        from_empty_canvas: bool,
    ) -> bool {
        let Some(output) = self.active_output() else {
            return false;
        };
        let screen_pos = canvas_to_screen(CanvasPos(canvas_pos), self.camera(), self.zoom()).0;
        let grab = PanGrab {
            start_data: GrabStartData {
                focus: None,
                button,
                location: canvas_pos,
            },
            pan: PanGrabState {
                last_screen_pos: screen_pos,
                start_screen_pos: screen_pos,
                from_empty_canvas,
                dragged: false,
                output,
                last_clamped_location: canvas_pos,
            },
        };
        self.cancel_animations_on(&grab.pan.output);
        pointer.set_grab(self, grab, serial, Focus::Clear);
        self.set_panning(true);
        true
    }

    fn start_navigate_grab(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        canvas_pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: Serial,
        action: fn(Direction) -> Action,
    ) -> bool {
        let Some(output) = self.active_output() else {
            return false;
        };
        let screen_pos = canvas_to_screen(CanvasPos(canvas_pos), self.camera(), self.zoom()).0;
        let start_data = GrabStartData {
            focus: None,
            button,
            location: canvas_pos,
        };
        let grab = NavigateGrab::new(start_data, screen_pos, output, action);
        pointer.set_grab(self, grab, serial, Focus::Clear);
        true
    }

    fn start_adaptive_pan_grab(
        &mut self,
        pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
        canvas_pos: Point<f64, smithay::utils::Logical>,
        button: u32,
        serial: Serial,
        from_empty_canvas: bool,
        action: AdaptivePanAction,
    ) -> bool {
        let Some(output) = self.active_output() else {
            return false;
        };
        let screen_pos = canvas_to_screen(CanvasPos(canvas_pos), self.camera(), self.zoom()).0;
        let grab = AdaptivePanGrab {
            start_data: GrabStartData {
                focus: None,
                button,
                location: canvas_pos,
            },
            pan: PanGrabState {
                last_screen_pos: screen_pos,
                start_screen_pos: screen_pos,
                from_empty_canvas,
                dragged: false,
                output,
                last_clamped_location: canvas_pos,
            },
            start_time: std::time::Instant::now(),
            cumulative: Point::from((0.0, 0.0)),
            action,
        };
        self.cancel_animations_on(&grab.pan.output);
        pointer.set_grab(self, grab, serial, Focus::Clear);
        self.set_panning(true);
        true
    }

    fn middle_click_pick_target(&self) -> Option<PickTarget> {
        let pointer = self.seat.get_pointer().unwrap();
        if !self.pick_mode()
            || pointer.is_grabbed()
            || self.is_fullscreen()
            || self.pointer_over.is_screen_space()
        {
            return None;
        }
        self.pick_target_under(pointer.current_location())
            .map(|(target, _)| target)
    }

    pub fn flush_middle_click(&mut self, pending: PendingMiddleClick, swipe_follows: bool) {
        let PendingMiddleClick {
            press_time,
            release_time,
            pick,
            ..
        } = pending;
        if let Some(target) = pick {
            let unchanged = !swipe_follows && {
                self.refresh_pointer_focus();
                self.middle_click_pick_target() == Some(target)
            };
            if !unchanged {
                if release_time.is_none() {
                    self.unsent_buttons.insert(config::BTN_MIDDLE);
                }
                return;
            }
            let origin = PressOrigin {
                gesture_device: false,
                forward_serial: None,
            };
            self.pointer_button(
                config::BTN_MIDDLE,
                ButtonState::Pressed,
                press_time,
                origin,
                ReleaseSuppression::default(),
            );
            if let Some(time) = release_time {
                let suppression = ReleaseSuppression {
                    swallowed: self.swallowed_buttons.remove(&config::BTN_MIDDLE),
                    ..Default::default()
                };
                self.pointer_button(
                    config::BTN_MIDDLE,
                    ButtonState::Released,
                    time,
                    origin,
                    suppression,
                );
            }
            return;
        }
        let pointer = self.seat.get_pointer().unwrap();
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        pointer.button(
            self,
            &smithay::input::pointer::ButtonEvent {
                button: asciiwm::config::BTN_MIDDLE,
                state: smithay::backend::input::ButtonState::Pressed,
                serial,
                time: press_time,
            },
        );
        pointer.frame(self);
        if let Some(rt) = release_time {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            pointer.button(
                self,
                &smithay::input::pointer::ButtonEvent {
                    button: asciiwm::config::BTN_MIDDLE,
                    state: smithay::backend::input::ButtonState::Released,
                    serial,
                    time: rt,
                },
            );
            pointer.frame(self);
        }
    }

    pub fn flush_pending_middle_click(&mut self) {
        let Some(pending) = self.pending_middle_click.take() else {
            return;
        };
        self.flush_middle_click(pending, false);
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct ReleaseSuppression {
    swallowed: bool,
    unsent: bool,
}

fn viewport_drag_passes_through(binding: Option<&MouseAction>, button: u32) -> bool {
    button != config::BTN_LEFT
        && matches!(
            binding,
            Some(
                MouseAction::PanViewport
                    | MouseAction::CenterNearest
                    | MouseAction::FocusNearest
                    | MouseAction::AdaptivePan(_)
            )
        )
}

pub(super) fn edges_from_position(
    pos: Point<f64, smithay::utils::Logical>,
    window_loc: Point<f64, smithay::utils::Logical>,
    window_size: smithay::utils::Size<i32, smithay::utils::Logical>,
) -> xdg_toplevel::ResizeEdge {
    let rel_x = pos.x - window_loc.x;
    let rel_y = pos.y - window_loc.y;
    let w = window_size.w as f64;
    let h = window_size.h as f64;
    let in_left = rel_x < w / 3.0;
    let in_right = rel_x > w * 2.0 / 3.0;
    let in_top = rel_y < h / 3.0;
    let in_bottom = rel_y > h * 2.0 / 3.0;
    match (in_left, in_right, in_top, in_bottom) {
        (true, _, true, _) => xdg_toplevel::ResizeEdge::TopLeft,
        (_, true, true, _) => xdg_toplevel::ResizeEdge::TopRight,
        (true, _, _, true) => xdg_toplevel::ResizeEdge::BottomLeft,
        (_, true, _, true) => xdg_toplevel::ResizeEdge::BottomRight,
        (true, _, _, _) => xdg_toplevel::ResizeEdge::Left,
        (_, true, _, _) => xdg_toplevel::ResizeEdge::Right,
        (_, _, true, _) => xdg_toplevel::ResizeEdge::Top,
        (_, _, _, true) => xdg_toplevel::ResizeEdge::Bottom,
        _ => xdg_toplevel::ResizeEdge::BottomRight,
    }
}

const SCROLL_CLAMP: f64 = 1.1;

const SCROLL_FLING: f64 = 0.3;

const SCROLL_WINDOW_LEN: usize = 8;

const SCROLL_WINDOW_MIN: usize = 3;

const SCROLL_IDLE_MS: u32 =
    crate::state::viewport_animation::MOMENTUM_LAUNCH_DELAY.as_millis() as u32;

const WHEEL_ZOOM_RUN_GAP_MS: u32 = 250;

fn cap_axis(value: &mut Option<f64>, limit: Option<f64>) {
    let (Some(v), Some(limit)) = (value.as_mut(), limit) else {
        return;
    };
    if limit > 0.0 && v.abs() > limit {
        *v = v.signum() * limit;
    }
}

fn build_client_axis_frame<I: InputBackend>(
    event: &I::PointerAxisEvent,
    source: AxisSource,
    amounts: (Option<f64>, Option<f64>),
) -> AxisFrame {
    let mut frame = AxisFrame::new(Event::time(event)).source(source);
    let is_finger = source == AxisSource::Finger;
    let is_stop =
        is_finger && !amounts.0.is_some_and(|a| a != 0.0) && !amounts.1.is_some_and(|a| a != 0.0);
    for axis in [Axis::Horizontal, Axis::Vertical] {
        let amount = match axis {
            Axis::Horizontal => amounts.0,
            _ => amounts.1,
        };
        if let Some(amount) = amount {
            if amount != 0.0 {
                frame = frame
                    .value(axis, amount)
                    .relative_direction(axis, event.relative_direction(axis));
            } else if is_finger {
                frame = frame.stop(axis);
            }
        } else if is_stop {
            frame = frame.stop(axis);
        }
        if let Some(v120) = event.amount_v120(axis) {
            frame = frame.v120(axis, v120 as i32);
        }
    }
    frame
}

pub(super) fn resize_cursor(edges: xdg_toplevel::ResizeEdge) -> CursorIcon {
    match edges {
        xdg_toplevel::ResizeEdge::Top => CursorIcon::NResize,
        xdg_toplevel::ResizeEdge::Bottom => CursorIcon::SResize,
        xdg_toplevel::ResizeEdge::Left => CursorIcon::WResize,
        xdg_toplevel::ResizeEdge::Right => CursorIcon::EResize,
        xdg_toplevel::ResizeEdge::TopLeft => CursorIcon::NwResize,
        xdg_toplevel::ResizeEdge::TopRight => CursorIcon::NeResize,
        xdg_toplevel::ResizeEdge::BottomLeft => CursorIcon::SwResize,
        xdg_toplevel::ResizeEdge::BottomRight => CursorIcon::SeResize,
        _ => CursorIcon::Default,
    }
}
