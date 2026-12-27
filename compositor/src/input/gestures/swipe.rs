use smithay::{
    backend::input::{
        Event, GestureBeginEvent, GestureEndEvent, GestureSwipeUpdateEvent, InputBackend, InputTime,
    },
    desktop::Window,
    input::pointer::{
        CursorImageStatus, Focus, GestureSwipeBeginEvent as WlSwipeBegin,
        GestureSwipeEndEvent as WlSwipeEnd, GestureSwipeUpdateEvent as WlSwipeUpdate,
        GrabStartData,
    },
    utils::{Logical, Point, SERIAL_COUNTER},
    wayland::seat::WaylandFocus,
};

use asciiwm::canvas::{self, CanvasPos, canvas_to_screen};
use asciiwm::config::{
    Action, BindingContext, ContinuousAction, GestureConfigEntry, GestureTrigger, ThresholdAction,
};
use asciiwm::window_ext::WindowExt;

use crate::grabs::ResizeGrab;
use crate::input::pointer::{edges_from_position, resize_cursor};
use crate::state::{ClusterMember, AsciiWm, StageWindow};

use super::{GestureState, adaptive_step, direction_from_vector};

enum GestureTarget {
    Pinned(Window),
    Canvas(StageWindow),
}

impl AsciiWm {
    pub fn on_gesture_swipe_begin<I: InputBackend>(&mut self, event: I::GestureSwipeBeginEvent) {
        let fingers = event.fingers();
        let time = Event::time(&event);

        let keyboard = self.seat.get_keyboard().unwrap();
        let mods = keyboard.modifier_state();
        let pointer = self.seat.get_pointer().unwrap();
        let mut pos = pointer.current_location();
        let context = if self.is_fullscreen() {
            BindingContext::OnWindow
        } else {
            self.pointer_context(pos)
        };
        self.touch_young_window_by_gesture(
            context,
            &mods,
            &[
                GestureTrigger::Swipe { fingers },
                GestureTrigger::SwipeUp { fingers },
                GestureTrigger::SwipeDown { fingers },
                GestureTrigger::SwipeLeft { fingers },
                GestureTrigger::SwipeRight { fingers },
            ],
        );

        if let Some(pending) = self.pending_middle_click.take() {
            self.loop_handle.remove(pending.timer_token);
            let dt_trigger = GestureTrigger::DoubletapSwipe { fingers };
            let dt_entry = self
                .config
                .gesture_lookup(&mods, &dt_trigger, context)
                .cloned();
            if let Some(entry) = dt_entry {
                self.cancel_animations();
                self.gesture_output = self.active_output();
                match entry {
                    GestureConfigEntry::Continuous(
                        action @ (ContinuousAction::MoveWindow
                        | ContinuousAction::MoveSnappedWindows),
                    ) => {
                        if self.is_fullscreen() {
                            self.exit_fullscreen();
                            pos = pointer.current_location();
                        }
                        let cluster = matches!(action, ContinuousAction::MoveSnappedWindows);
                        if self.try_start_gesture_move(pos, cluster) {
                            return;
                        }
                        self.flush_middle_click(pending, true);
                    }
                    GestureConfigEntry::Continuous(
                        action @ (ContinuousAction::ResizeWindow
                        | ContinuousAction::ResizeWindowSnapped),
                    ) => {
                        if self.is_fullscreen() {
                            self.exit_fullscreen();
                            pos = pointer.current_location();
                        }
                        let want_cluster = matches!(action, ContinuousAction::ResizeWindowSnapped);
                        if self.try_start_gesture_resize(pos, want_cluster) {
                            return;
                        }
                        self.flush_middle_click(pending, true);
                    }
                    _ => {
                        self.flush_middle_click(pending, true);
                    }
                }
            } else {
                self.flush_middle_click(pending, true);
            }
        }

        let swipe_trigger = GestureTrigger::Swipe { fingers };
        let entry = self
            .config
            .gesture_lookup(&mods, &swipe_trigger, context)
            .cloned();

        match entry {
            Some(GestureConfigEntry::Continuous(action)) => {
                if self.is_fullscreen() {
                    self.exit_fullscreen();
                    pos = pointer.current_location();
                }
                self.cancel_animations();
                self.gesture_output = self.active_output();
                match action {
                    ContinuousAction::PanViewport => {
                        self.gesture_state = Some(GestureState::SwipePan);
                    }
                    ContinuousAction::MoveWindow | ContinuousAction::MoveSnappedWindows => {
                        let cluster = matches!(action, ContinuousAction::MoveSnappedWindows);
                        if !self.try_start_gesture_move(pos, cluster) {
                            self.gesture_state = Some(GestureState::SwipePan);
                        }
                    }
                    ContinuousAction::ResizeWindow | ContinuousAction::ResizeWindowSnapped => {
                        let want_cluster = matches!(action, ContinuousAction::ResizeWindowSnapped);
                        if !self.try_start_gesture_resize(pos, want_cluster) {
                            self.gesture_state = Some(GestureState::SwipePan);
                        }
                    }
                    ContinuousAction::Zoom => {
                        self.gesture_state = Some(GestureState::SwipePan);
                    }
                    ContinuousAction::AdaptivePan(adaptive_action) => {
                        self.gesture_state = Some(GestureState::SwipeAdaptivePan {
                            start_time: std::time::Instant::now(),
                            cumulative: Point::from((0.0, 0.0)),
                            action: adaptive_action.clone(),
                        });
                    }
                }
            }
            Some(GestureConfigEntry::Threshold(action)) => {
                self.cancel_animations();
                self.gesture_output = self.active_output();
                self.gesture_state =
                    Some(self.build_swipe_threshold(fingers, &mods, context, Some(action)));
            }
            None => {
                let has_dirs = self.has_swipe_direction_bindings(fingers, &mods, context);
                if has_dirs {
                    self.cancel_animations();
                    self.gesture_output = self.active_output();
                    self.gesture_state =
                        Some(self.build_swipe_threshold(fingers, &mods, context, None));
                } else {
                    self.forward_swipe_begin(fingers, time);
                }
            }
        }
    }

    fn build_swipe_threshold(
        &self,
        fingers: u32,
        mods: &smithay::input::keyboard::ModifiersState,
        context: BindingContext,
        directional: Option<ThresholdAction>,
    ) -> GestureState {
        let resolve_dir = |trigger: GestureTrigger| -> Option<ThresholdAction> {
            self.config
                .gesture_lookup(mods, &trigger, context)
                .and_then(|entry| {
                    match entry {
                        GestureConfigEntry::Threshold(a) => Some(a.clone()),
                        _ => None,
                    }
                })
        };
        GestureState::SwipeThreshold {
            cumulative: Point::from((0.0, 0.0)),
            fired: false,
            up: resolve_dir(GestureTrigger::SwipeUp { fingers }),
            down: resolve_dir(GestureTrigger::SwipeDown { fingers }),
            left: resolve_dir(GestureTrigger::SwipeLeft { fingers }),
            right: resolve_dir(GestureTrigger::SwipeRight { fingers }),
            directional: directional.clone(),
        }
    }

    fn has_swipe_direction_bindings(
        &self,
        fingers: u32,
        mods: &smithay::input::keyboard::ModifiersState,
        context: BindingContext,
    ) -> bool {
        [
            GestureTrigger::SwipeUp { fingers },
            GestureTrigger::SwipeDown { fingers },
            GestureTrigger::SwipeLeft { fingers },
            GestureTrigger::SwipeRight { fingers },
        ]
        .iter()
        .any(|t| self.config.gesture_lookup(mods, t, context).is_some())
    }

    pub fn on_gesture_swipe_update<I: InputBackend>(&mut self, event: I::GestureSwipeUpdateEvent) {
        let delta = event.delta();
        let time = Event::time(&event);
        let (zoom, _) = self.gesture_camera_zoom();

        if let Some(GestureState::SwipeAdaptivePan { .. }) = self.gesture_state.as_ref() {
            let s = self.config.trackpad_speed;
            let requested: Point<f64, Logical> = (-delta.x * s / zoom, -delta.y * s / zoom).into();

            let canvas_delta = self
                .gesture_output_or_active()
                .map(|o| self.drift_pan_on(requested, time.millis(), &o))
                .unwrap_or_else(|| Point::from((0.0, 0.0)));

            if let Some(GestureState::SwipeAdaptivePan { cumulative, .. }) =
                self.gesture_state.as_mut()
            {
                *cumulative -= Point::from((delta.x, delta.y));
            }

            if canvas_delta.x != 0.0 || canvas_delta.y != 0.0 {
                let pointer = self.seat.get_pointer().unwrap();
                let pos = pointer.current_location();
                self.warp_pointer(pos + canvas_delta);
            }
            return;
        }

        let Some(ref mut state) = self.gesture_state else {
            self.forward_swipe_update(delta, time);
            return;
        };

        match state {
            GestureState::SwipePan => {
                let s = self.config.trackpad_speed;
                let requested: Point<f64, Logical> =
                    (-delta.x * s / zoom, -delta.y * s / zoom).into();
                let canvas_delta = match self.gesture_output_or_active() {
                    Some(output) => self.drift_pan_on(requested, time.millis(), &output),
                    None => Point::from((0.0, 0.0)),
                };

                if canvas_delta.x != 0.0 || canvas_delta.y != 0.0 {
                    let pointer = self.seat.get_pointer().unwrap();
                    let pos = pointer.current_location();
                    self.warp_pointer(pos + canvas_delta);
                }
            }
            GestureState::SwipeMove => {
                let pointer = self.seat.get_pointer().unwrap();
                let cursor_pos = pointer.current_location();
                drop(pointer);

                let gesture_output = match self.gesture_output.clone() {
                    Some(o) => o,
                    None => return,
                };
                let (cur_camera, cur_zoom, cur_layout_pos) = {
                    let os = crate::state::output_state(&gesture_output);
                    (os.camera, os.zoom, os.layout_position)
                };
                let output_size = crate::state::output_logical_size(&gesture_output);

                let old_screen = canvas_to_screen(CanvasPos(cursor_pos), cur_camera, cur_zoom).0;
                let new_screen: Point<f64, Logical> =
                    (old_screen.x + delta.x, old_screen.y + delta.y).into();
                let new_layout: Point<f64, Logical> = (
                    new_screen.x + cur_layout_pos.x as f64,
                    new_screen.y + cur_layout_pos.y as f64,
                )
                    .into();

                let (target_output, target_screen) =
                    if let Some(target) = self.output_at_layout_pos(new_layout) {
                        if target != gesture_output {
                            let target_lp = crate::state::output_state(&target).layout_position;
                            let ts: Point<f64, Logical> = (
                                new_layout.x - target_lp.x as f64,
                                new_layout.y - target_lp.y as f64,
                            )
                                .into();
                            (target, ts)
                        } else {
                            (gesture_output.clone(), new_screen)
                        }
                    } else {
                        let clamped: Point<f64, Logical> = (
                            new_screen.x.clamp(0.0, output_size.w as f64 - 1.0),
                            new_screen.y.clamp(0.0, output_size.h as f64 - 1.0),
                        )
                            .into();
                        (gesture_output.clone(), clamped)
                    };

                let (target_camera, target_zoom) = {
                    let os = crate::state::output_state(&target_output);
                    (os.camera, os.zoom)
                };
                let new_canvas = canvas::screen_to_canvas(
                    canvas::ScreenPos(target_screen),
                    target_camera,
                    target_zoom,
                )
                .0;

                if target_output != gesture_output {
                    self.focused_output = Some(target_output.clone());
                    self.gesture_output = Some(target_output);
                }
                self.warp_pointer(new_canvas);
            }
            GestureState::SwipeResizeGrab => {
                let Some(output) = self.gesture_output.clone() else {
                    return;
                };
                let (camera, zoom) = {
                    let os = crate::state::output_state(&output);
                    (os.camera, os.zoom)
                };
                let output_size = crate::state::output_logical_size(&output);
                let pointer = self.seat.get_pointer().unwrap();
                let cur_screen =
                    canvas_to_screen(CanvasPos(pointer.current_location()), camera, zoom).0;
                drop(pointer);
                let new_screen: Point<f64, Logical> = (
                    (cur_screen.x + delta.x).clamp(0.0, output_size.w as f64 - 1.0),
                    (cur_screen.y + delta.y).clamp(0.0, output_size.h as f64 - 1.0),
                )
                    .into();
                let warp_target =
                    canvas::screen_to_canvas(canvas::ScreenPos(new_screen), camera, zoom).0;
                self.warp_pointer(warp_target);
            }
            GestureState::SwipeThreshold {
                cumulative,
                fired,
                up,
                down,
                left,
                right,
                directional,
            } => {
                if *fired {
                    return;
                }
                *cumulative += Point::from((delta.x, delta.y));
                let mag_sq = cumulative.x.powi(2) + cumulative.y.powi(2);
                if mag_sq >= self.config.gesture_thresholds.swipe_distance.powi(2) {
                    *fired = true;
                    let action = if cumulative.y.abs() > cumulative.x.abs() {
                        if cumulative.y < 0.0 {
                            up.clone()
                        } else {
                            down.clone()
                        }
                    } else if cumulative.x < 0.0 {
                        left.clone()
                    } else {
                        right.clone()
                    };
                    let action = action.or(directional.clone());
                    let cum = *cumulative;
                    if let Some(action) = action {
                        self.execute_threshold_action(&action, cum);
                    }
                }
            }
            _ => {
                self.forward_swipe_update(delta, time);
            }
        }
    }

    pub fn on_gesture_swipe_end<I: InputBackend>(&mut self, event: I::GestureSwipeEndEvent) {
        let cancelled = event.cancelled();
        let time = Event::time(&event);

        let Some(state) = self.gesture_state.take() else {
            self.gesture_output = None;
            self.forward_swipe_end(cancelled, time);
            return;
        };

        match state {
            GestureState::SwipePan => {
                if let Some(output) = self.gesture_output.clone() {
                    self.launch_momentum_on(&output);
                } else {
                    self.launch_momentum();
                }
            }
            GestureState::SwipeAdaptivePan {
                start_time,
                cumulative,
                action,
            } => {
                let duration = start_time.elapsed();
                if !cancelled
                    && duration < std::time::Duration::from_millis(action.threshold_ms as u64)
                {
                    if let Some(output) = self.gesture_output.clone() {
                        crate::state::output_state(&output).momentum.stop();
                        if let Some(step) = adaptive_step(&action, cumulative) {
                            self.step_adaptive_pan_on(&output, &step);
                        }
                    }
                } else {
                    if let Some(output) = self.gesture_output.clone() {
                        self.launch_momentum_on(&output);
                    } else {
                        self.launch_momentum();
                    }
                }
            }
            GestureState::SwipeMove => {
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time(&event);
                let pointer = self.seat.get_pointer().unwrap();
                pointer.unset_grab(self, serial, time);
            }
            GestureState::SwipeResizeGrab => {
                let serial = SERIAL_COUNTER.next_serial();
                let pointer = self.seat.get_pointer().unwrap();
                pointer.unset_grab(self, serial, time);
            }
            GestureState::SwipeThreshold { fired: false, .. } if !cancelled => {
            }
            _ => {}
        }
        self.gesture_output = None;
    }

    pub(crate) fn try_start_gesture_move(
        &mut self,
        pos: Point<f64, Logical>,
        cluster: bool,
    ) -> bool {
        let Some(target) = self.gesture_target_under(pos) else {
            return false;
        };
        let serial = SERIAL_COUNTER.next_serial();
        let element = match target {
            GestureTarget::Pinned(window) => StageWindow::Client(window),
            GestureTarget::Canvas(element) => element,
        };
        let start = GrabStartData {
            focus: None,
            button: 0,
            location: pos,
        };
        let Some(grab) = self.begin_move(&element, start, self.active_output(), cluster) else {
            return false;
        };
        self.raise_and_focus_element(&element, serial);
        let pointer = self.seat.get_pointer().unwrap();
        pointer.set_grab(self, grab, serial, Focus::Clear);

        self.gesture_state = Some(GestureState::SwipeMove);
        true
    }

    pub(crate) fn try_start_gesture_resize(
        &mut self,
        pos: Point<f64, Logical>,
        want_cluster: bool,
    ) -> bool {
        let Some(target) = self.gesture_target_under(pos) else {
            return false;
        };
        let element = match target {
            GestureTarget::Pinned(window) => {
                let serial = SERIAL_COUNTER.next_serial();
                let pointer = self.seat.get_pointer().unwrap();
                if !self.start_compositor_resize_with_edge(
                    &pointer,
                    &window,
                    pos,
                    0,
                    serial,
                    None,
                    want_cluster,
                ) {
                    return false;
                }
                self.raise_and_focus(&window, serial);
                self.gesture_state = Some(GestureState::SwipeResizeGrab);
                return true;
            }
            GestureTarget::Canvas(element) => element,
        };
        let Some(initial_location) = self.stage.position_of(&element) else {
            return false;
        };
        let Some(output) = self.active_output() else {
            return false;
        };
        let initial_size = element.geometry().size;
        let edges = edges_from_position(pos, initial_location.to_f64(), initial_size);

        let cluster_resize = if want_cluster {
            self.cluster_snapshot_for_resize(&element, edges)
        } else {
            crate::state::ClusterResizeSnapshot::empty()
        };

        let (grab_target, constraints, locked_ratio) = match &element {
            StageWindow::Client(window) => {
                let Some(wl_surface) = window.wl_surface().map(|s| s.into_owned()) else {
                    return false;
                };
                self.begin_client_resize(window, &wl_surface, edges, initial_size, None);
                (
                    ClusterMember::Client(window.clone()),
                    crate::grabs::SizeConstraints::for_window(window),
                    crate::grabs::locked_ratio_for(window, initial_size),
                )
            }
            StageWindow::Suspended(s) => {
                self.arm_interactive_move(&s.id);
                (
                    ClusterMember::Suspended(s.id),
                    crate::grabs::SizeConstraints::for_suspended(self.suspended_chrome()),
                    None,
                )
            }
        };

        self.cursor.grab_cursor = true;
        self.cursor.cursor_status = CursorImageStatus::Named(resize_cursor(edges));

        let serial = SERIAL_COUNTER.next_serial();
        self.raise_and_focus_element(&element, serial);

        let grab = ResizeGrab::new(
            GrabStartData {
                focus: None,
                button: 0,
                location: pos,
            },
            grab_target,
            edges,
            initial_location,
            initial_size,
            output,
            constraints,
            cluster_resize,
            None,
            locked_ratio,
        );
        let pointer = self.seat.get_pointer().unwrap();
        pointer.set_grab(self, grab, serial, Focus::Clear);

        self.gesture_state = Some(GestureState::SwipeResizeGrab);
        true
    }

    fn execute_threshold_action(
        &mut self,
        action: &ThresholdAction,
        cumulative: Point<f64, Logical>,
    ) {
        let pan_dir = || direction_from_vector(Point::from((-cumulative.x, -cumulative.y)));
        match action {
            ThresholdAction::CenterNearest => {
                self.execute_action(&Action::CenterNearest(pan_dir()));
            }
            ThresholdAction::FocusNearest => {
                self.execute_action(&Action::FocusNearest(pan_dir()));
            }
            ThresholdAction::Fixed(a) => {
                self.execute_action(a);
            }
        }
    }

    fn gesture_target_under(&self, pos: Point<f64, Logical>) -> Option<GestureTarget> {
        let screen_pos = canvas_to_screen(CanvasPos(pos), self.camera(), self.zoom()).0;
        if let Some(window) = self.pinned_owner_under(screen_pos) {
            return (!window.widget_is_immovable()).then_some(GestureTarget::Pinned(window));
        }
        self.draggable_element_under(pos).map(GestureTarget::Canvas)
    }

    fn forward_swipe_begin(&mut self, fingers: u32, time: InputTime) {
        let pointer = self.seat.get_pointer().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        pointer.gesture_swipe_begin(
            self,
            &WlSwipeBegin {
                serial,
                time,
                fingers,
            },
        );
    }

    fn forward_swipe_update(&mut self, delta: Point<f64, Logical>, time: InputTime) {
        let pointer = self.seat.get_pointer().unwrap();
        pointer.gesture_swipe_update(self, &WlSwipeUpdate { time, delta });
    }

    fn forward_swipe_end(&mut self, cancelled: bool, time: InputTime) {
        let pointer = self.seat.get_pointer().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        pointer.gesture_swipe_end(
            self,
            &WlSwipeEnd {
                serial,
                time,
                cancelled,
            },
        );
    }
}
