use std::time::{Duration, Instant};

use smithay::input::pointer::CursorImageStatus;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::{Logical, Point};

use asciiwm::canvas::{self, CanvasPos};
use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;

use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

use super::{AsciiWm, FocusTarget, output_state};
use crate::input::actions::ZoomStepKind;
use crate::input::constraint::{ConstraintKind, deactivate_constraint, find_constraint};

pub(crate) const MOMENTUM_LAUNCH_DELAY: Duration = Duration::from_millis(50);

const EDGE_PAN_PX_PER_SEC_PER_UNIT: f64 = 180.0;

const FLIGHT_EASE_IN: Duration = Duration::from_millis(160);
const FLIGHT_FAR_ZOOM: f64 = 1.5;
const FLIGHT_FAR_SCREENS: f64 = 0.6;

impl AsciiWm {
    pub(crate) fn cancel_animations_on(&mut self, output: &Output) {
        {
            let mut os = output_state(output);
            os.camera_target = None;
            os.zoom_target = None;
            os.zoom_animation_anchor = None;
            os.momentum.stop();
        }
        self.disarm_momentum_launch_on(&output.name());
    }

    fn disarm_momentum_launch_on(&mut self, output_name: &str) {
        if self
            .momentum_deadline
            .as_ref()
            .is_some_and(|(_, name)| name == output_name)
        {
            self.momentum_deadline = None;
        }
    }

    pub(crate) fn cancel_animations_everywhere(&mut self) {
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            self.cancel_animations_on(&output);
        }
    }

    fn animation_factor(&self, dt: Duration) -> f64 {
        let base = self.config.camera_speed;
        let dt_secs = dt.as_secs_f64();
        1.0 - (1.0 - base).powf(dt_secs * 60.0)
    }

    fn flight_dt(&self, output: &Output, dt: Duration) -> Duration {
        let mut os = output_state(output);
        if os.camera_target.is_none() && os.zoom_target.is_none() {
            os.flight_age = None;
            os.in_flight = false;
            os.long_flight = false;
            return dt;
        }
        if !os.in_flight {
            os.in_flight = true;
            let zoom = os.zoom_target.unwrap_or(os.zoom);
            let ratio = (zoom / os.zoom).max(os.zoom / zoom);
            let screen = crate::state::output_logical_size(output);
            let far = os.camera_target.is_some_and(|to| {
                let way = to - os.camera;
                way.x.abs() * os.zoom > f64::from(screen.w) * FLIGHT_FAR_SCREENS
                    || way.y.abs() * os.zoom > f64::from(screen.h) * FLIGHT_FAR_SCREENS
            });
            os.long_flight = ratio > FLIGHT_FAR_ZOOM || far;
            os.flight_age = os.long_flight.then_some(Duration::ZERO);
        }
        let Some(age) = os.flight_age else { return dt };
        let age = age + dt;
        let t = age.as_secs_f64() / FLIGHT_EASE_IN.as_secs_f64();
        if t >= 1.0 {
            os.flight_age = None;
            return dt;
        }
        os.flight_age = Some(age);
        dt.mul_f64((t * t * (3.0 - 2.0 * t)).max(0.05))
    }

    pub fn apply_key_repeat(&mut self) {
        let Some((_, ref action, next_fire)) = self.held_action else {
            return;
        };
        let now = std::time::Instant::now();
        if now < next_fire {
            return;
        }
        let action = action.clone();
        let rate_interval = Duration::from_millis(1000 / self.config.repeat_rate.max(1) as u64);
        self.held_action.as_mut().unwrap().2 = now + rate_interval;
        self.execute_action_as(&action, ZoomStepKind::Repeat);
    }

    fn focus_under(
        &self,
        canvas_pos: Point<f64, Logical>,
    ) -> Option<(FocusTarget, Point<f64, Logical>)> {
        if self.pointer_over.is_layer() {
            let screen_pos =
                canvas::canvas_to_screen(CanvasPos(canvas_pos), self.camera(), self.zoom()).0;
            self.layer_surface_under(
                screen_pos,
                canvas_pos,
                &[
                    WlrLayer::Overlay,
                    WlrLayer::Top,
                    WlrLayer::Bottom,
                    WlrLayer::Background,
                ],
            )
        } else {
            if self.suspended_occludes(canvas_pos) {
                return None;
            }
            let window_hit = self.surface_under(canvas_pos, Some(false));
            if window_hit.is_some() && self.pick_mode() {
                return None;
            }
            window_hit
                .or_else(|| self.canvas_layer_under(canvas_pos))
                .or_else(|| self.surface_under(canvas_pos, Some(true)))
        }
    }

    pub(crate) fn pointer_constraint_active(&self) -> bool {
        let pointer = self.seat.get_pointer().unwrap();
        pointer
            .current_focus()
            .is_some_and(|focus| find_constraint(&focus.0, &pointer).is_some_and(|(_, s)| s.active))
    }

    pub(crate) fn locked_to(&self, surface: &WlSurface) -> bool {
        let pointer = self.seat.get_pointer().unwrap();
        pointer.current_focus().is_some_and(|focus| {
            find_constraint(&focus.0, &pointer).is_some_and(|(c_surf, s)| {
                s.active && s.kind == ConstraintKind::Locked && c_surf == *surface
            })
        })
    }

    pub(crate) fn pointer_constraint_locked(&self) -> bool {
        let pointer = self.seat.get_pointer().unwrap();
        pointer.current_focus().is_some_and(|focus| {
            find_constraint(&focus.0, &pointer)
                .is_some_and(|(_, s)| s.active && s.kind == ConstraintKind::Locked)
        })
    }

    pub(crate) fn cursor_over_surface(&self, surface: &WlSurface) -> bool {
        let pointer = self.seat.get_pointer().unwrap();
        self.focus_under(pointer.current_location())
            .is_some_and(|(under, _)| {
                if under.0 == *surface {
                    return true;
                }
                let mut curr = under.0.clone();
                while let Some(parent) = smithay::wayland::compositor::get_parent(&curr) {
                    if parent == *surface {
                        return true;
                    }
                    curr = parent;
                }
                false
            })
    }

    pub(crate) fn warp_pointer(&mut self, new_pos: Point<f64, Logical>) {
        if self.session_lock.is_locked() {
            return;
        }
        let pointer = self.seat.get_pointer().unwrap();

        if self.pointer_constraint_active() {
            let screen_pos =
                canvas::canvas_to_screen(CanvasPos(new_pos), self.camera(), self.zoom()).0;
            let under = self.pointer_focus_under_pick(screen_pos, new_pos);
            let same_surface_under_cursor = pointer.current_focus().is_some_and(|current| {
                under.as_ref().is_some_and(|(under, _)| {
                    if *under == current {
                        return true;
                    }
                    let current_c = find_constraint(&current.0, &pointer).map(|(s, _)| s);
                    let under_c = find_constraint(&under.0, &pointer).map(|(s, _)| s);
                    current_c.is_some() && current_c == under_c
                })
            });
            if same_surface_under_cursor {
                pointer.set_location(new_pos);
                return;
            }
            if let Some(focus) = pointer.current_focus() {
                if let Some((c_surf, _)) = find_constraint(&focus.0, &pointer) {
                    deactivate_constraint(&c_surf, &pointer);
                } else {
                    deactivate_constraint(&focus.0, &pointer);
                }
            }
        }

        if pointer.is_grabbed() {
            let under = self.focus_under(new_pos);
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            let time = crate::input::monotonic_time();
            self.dispatch_compositor_pointer_motion(under, new_pos, serial, time);
            pointer.frame(self);
            return;
        }

        pointer.set_location(new_pos);
    }

    fn redrive_touch_edge_pan(&mut self, output: &Output) -> bool {
        let Some(tep) = self.touch_state.edge_pan.clone() else {
            return false;
        };
        if &tep.output != output {
            return false;
        }
        let (camera, zoom) = {
            let os = output_state(output);
            (os.camera, os.zoom)
        };
        let location = canvas::screen_to_canvas(canvas::ScreenPos(tep.screen_pos), camera, zoom).0;
        let Some(touch) = self.seat.get_touch() else {
            return false;
        };
        let time = crate::input::monotonic_time();
        touch.motion(
            self,
            None,
            &smithay::input::touch::MotionEvent {
                slot: tep.slot,
                location,
                time,
            },
        );
        touch.frame(self);
        true
    }

    fn edge_pan_camera_on(&mut self, output: &Output, canvas_delta: Point<f64, Logical>) {
        let (camera, zoom, anchor, target) = {
            let os = output_state(output);
            (
                os.camera,
                os.zoom,
                os.zoom_animation_anchor,
                os.camera_target,
            )
        };
        if !canvas::is_finite_point(camera + canvas_delta)
            || anchor.is_some_and(|a| !canvas::is_finite_point(a.canvas + canvas_delta))
            || target.is_some_and(|t| !canvas::is_finite_point(t + canvas_delta))
        {
            return;
        }
        let step = if self.canvas_bounds().is_some() {
            let in_flight = anchor.is_some() || target.is_some();
            self.edge_pan_step_on(output, (camera, zoom), canvas_delta, in_flight)
        } else {
            canvas_delta
        };
        self.user_moved_camera();
        {
            let mut os = output_state(output);
            if let Some(anchor) = anchor {
                let mut moved = anchor;
                moved.canvas += step;
                if let Some((wheel, wheel_zoom)) = os.wheel_zoom_flight
                    && wheel == anchor
                {
                    os.wheel_zoom_flight = Some((moved, wheel_zoom));
                }
                os.zoom_animation_anchor = Some(moved);
            }
            if let Some(target) = target {
                os.camera_target = Some(target + step);
            }
        }
        self.set_camera_on(output, camera + step);
    }

    fn edge_pan_step_on(
        &self,
        output: &Output,
        view: (Point<f64, Logical>, f64),
        delta: Point<f64, Logical>,
        in_flight: bool,
    ) -> Point<f64, Logical> {
        let allowed = |(camera, zoom): (Point<f64, Logical>, f64)| {
            self.hand_camera_on(output, (camera, zoom), camera + delta, zoom) - camera
        };
        let live = allowed(view);
        if !in_flight {
            return live;
        }
        let landing = allowed(self.landing_view_on(output));
        let smaller = |a: f64, b: f64| if a.abs() <= b.abs() { a } else { b };
        Point::from((smaller(live.x, landing.x), smaller(live.y, landing.y)))
    }

    pub fn drift_pan(&mut self, delta: Point<f64, Logical>, time_ms: u32) -> Point<f64, Logical> {
        match self.active_output() {
            Some(output) => self.drift_pan_on(delta, time_ms, &output),
            None => Point::from((0.0, 0.0)),
        }
    }

    pub fn drift_pan_on(
        &mut self,
        delta: Point<f64, Logical>,
        time_ms: u32,
        output: &smithay::output::Output,
    ) -> Point<f64, Logical> {
        if self.is_output_fullscreen(output) {
            return Point::from((0.0, 0.0));
        }
        let (camera, zoom) = {
            let os = output_state(output);
            (os.camera, os.zoom)
        };
        if !canvas::is_finite_point(camera + delta) {
            return Point::from((0.0, 0.0));
        }
        let to = self.hand_camera_on(output, (camera, zoom), camera + delta, zoom);
        let bounded = self.canvas_bounds().is_some();
        self.user_moved_camera();
        let moved = {
            let mut os = super::output_state(output);
            os.camera_target = None;
            os.zoom_target = None;
            os.zoom_animation_anchor = None;
            os.overview_return = None;
            let before = os.camera;
            os.camera = to;
            let moved = os.camera - before;
            os.momentum
                .accumulate(if bounded { moved } else { delta }, time_ms);
            moved
        };
        self.update_output_from_camera();
        self.schedule_momentum_timer(output);
        moved
    }

    fn schedule_momentum_timer(&mut self, output: &Output) {
        self.momentum_deadline = Some((Instant::now() + MOMENTUM_LAUNCH_DELAY, output.name()));
        if self.momentum_timer.is_some() {
            return;
        }
        self.momentum_timer = self
            .loop_handle
            .insert_source(
                Timer::from_duration(MOMENTUM_LAUNCH_DELAY),
                |_, _, data: &mut AsciiWm| {
                    let Some((deadline, name)) = data.momentum_deadline.clone() else {
                        data.momentum_timer = None;
                        return TimeoutAction::Drop;
                    };
                    if Instant::now() < deadline {
                        return TimeoutAction::ToInstant(deadline);
                    }
                    data.momentum_timer = None;
                    match data.output_by_name(&name) {
                        Some(output) => data.launch_momentum_on(&output),
                        None => data.momentum_deadline = None,
                    }
                    TimeoutAction::Drop
                },
            )
            .ok();
    }

    pub fn launch_momentum(&mut self) {
        if let Some(output) = self.active_output() {
            self.launch_momentum_on(&output);
        }
    }

    pub fn launch_momentum_on(&mut self, output: &smithay::output::Output) {
        self.disarm_momentum_launch_on(&output.name());
        let coasting = {
            let mut os = super::output_state(output);
            os.momentum.launch();
            os.momentum.velocity != Point::from((0.0, 0.0))
        };
        if coasting {
            self.user_moved_camera();
        }
    }

    pub fn check_exec_cursor_timeout(&mut self) {
        let Some(deadline) = self.cursor.exec_cursor_deadline else {
            return;
        };
        let now = Instant::now();
        if now >= deadline {
            self.cursor.exec_cursor_show_at = None;
            self.cursor.exec_cursor_deadline = None;
            self.cursor.cursor_status = CursorImageStatus::default_named();
            self.mark_all_dirty();
        } else if let Some(show_at) = self.cursor.exec_cursor_show_at
            && now >= show_at
        {
            self.cursor.exec_cursor_show_at = None;
            self.cursor.cursor_status =
                CursorImageStatus::Named(smithay::input::pointer::CursorIcon::Wait);
        }
    }

    pub(crate) fn disarm_view_flight_on_fullscreen(&mut self, output: &Output) {
        if !self.is_output_fullscreen(output) {
            return;
        }
        let mut os = output_state(output);
        os.camera_target = None;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
    }

    pub fn tick_all_animations(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_animation_tick).min(Duration::from_millis(33));
        self.last_animation_tick = now;

        self.apply_key_repeat();
        self.check_exec_cursor_timeout();
        self.tick_window_animations(dt);
        self.refresh_cursor_edge_pan();

        self.tick_viewports(dt);
        self.tick_title_glow(now);
    }

    pub(crate) fn tick_viewports(&mut self, dt: Duration) {
        let outputs: Vec<Output> = self.space.outputs().cloned().collect();
        let active = self.active_output();
        let view_of = |output: &Output| {
            let os = output_state(output);
            (os.camera, os.zoom)
        };

        for output in &outputs {
            let is_active = active.as_ref().is_some_and(|a| a == output);
            let view_before = view_of(output);

            self.tick_scroll_momentum_on(output, is_active, dt);
            self.tick_edge_pan_on(output, is_active, dt);
            self.disarm_view_flight_on_fullscreen(output);
            let flight_dt = self.flight_dt(output, dt);
            self.tick_zoom_animation_on(output, is_active, flight_dt);
            self.tick_camera_animation_on(output, is_active, flight_dt);

            if view_of(output) != view_before {
                self.redraws_needed.insert(output.clone());
            }
        }

        self.update_output_from_camera();
    }

    fn tick_scroll_momentum_on(&mut self, output: &Output, is_active: bool, dt: Duration) {
        {
            let os = output_state(output);
            if os.panning {
                return;
            }
        }

        let delta = {
            let mut os = output_state(output);
            os.momentum.tick(dt)
        };
        let Some(delta) = delta else { return };

        let (cam, zoom) = {
            let os = output_state(output);
            (os.camera, os.zoom)
        };
        let want = Point::from((cam.x + delta.x, cam.y + delta.y));
        let to = self.hand_camera_on(output, (cam, zoom), want, zoom);
        if to != want {
            let mut os = output_state(output);
            if to.x != want.x {
                os.momentum.velocity.x = 0.0;
            }
            if to.y != want.y {
                os.momentum.velocity.y = 0.0;
            }
        }
        self.set_camera_on(output, to);

        if is_active {
            let moved = output_state(output).camera - cam;
            let pos = self.seat.get_pointer().unwrap().current_location();
            self.warp_pointer(pos + moved);
        }
    }

    fn tick_edge_pan_on(&mut self, output: &Output, is_active: bool, dt: Duration) {
        let Some(velocity) = self.effective_edge_pan_velocity(output, Instant::now()) else {
            return;
        };
        let (canvas_delta, camera_before) = {
            let os = output_state(output);
            let step = dt.as_secs_f64() * EDGE_PAN_PX_PER_SEC_PER_UNIT;
            (
                Point::from((velocity.x * step / os.zoom, velocity.y * step / os.zoom)),
                os.camera,
            )
        };

        self.edge_pan_camera_on(output, canvas_delta);

        if self.redrive_touch_edge_pan(output) {
            return;
        }

        if is_active {
            let moved = output_state(output).camera - camera_before;
            let pos = self.seat.get_pointer().unwrap().current_location();
            self.warp_pointer(pos + moved);
        }
    }

    fn tick_camera_animation_on(&mut self, output: &Output, is_active: bool, dt: Duration) {
        let (target, old_camera) = {
            let os = output_state(output);
            let Some(target) = os.camera_target else {
                return;
            };
            (target, os.camera)
        };

        let factor = self.animation_factor(dt);

        let dx = target.x - old_camera.x;
        let dy = target.y - old_camera.y;
        let stepped = Point::from((old_camera.x + dx * factor, old_camera.y + dy * factor));
        if !canvas::is_finite_point(stepped) {
            output_state(output).camera_target = None;
            return;
        }

        let z = output_state(output).zoom.max(1.0);
        let new_camera =
            if (dx * dx + dy * dy) * z * z < 0.25 || (factor > 0.0 && stepped == old_camera) {
                output_state(output).camera_target = None;
                target
            } else {
                stepped
            };
        self.set_camera_on(output, new_camera);

        if is_active {
            let new_camera = output_state(output).camera;
            let delta = new_camera - old_camera;
            let pos = self.seat.get_pointer().unwrap().current_location();
            self.warp_pointer(pos + delta);
        }
    }

    fn tick_zoom_animation_on(&mut self, output: &Output, is_active: bool, dt: Duration) {
        let (target, old_zoom, old_camera, anim_anchor) = {
            let os = output_state(output);
            let Some(target) = os.zoom_target else { return };
            (target, os.zoom, os.camera, os.zoom_animation_anchor)
        };

        let factor = self.animation_factor(dt);

        let dz = target - old_zoom;
        let zoom_close = dz.abs() < 0.001;
        if zoom_close {
            self.set_zoom_on(output, target);
            if anim_anchor.is_none() {
                output_state(output).zoom_target = None;
            }
        } else {
            let by_ratio = output_state(output).long_flight;
            let stepped = if by_ratio {
                old_zoom * (target / old_zoom).powf(factor)
            } else {
                old_zoom + dz * factor
            };
            self.set_zoom_on(output, stepped);
        }

        if let Some(anchor) = anim_anchor {
            let current_anchor: Point<f64, Logical> = Point::from((
                old_camera.x + anchor.screen.x / old_zoom,
                old_camera.y + anchor.screen.y / old_zoom,
            ));
            let cx = current_anchor.x + (anchor.canvas.x - current_anchor.x) * factor;
            let cy = current_anchor.y + (anchor.canvas.y - current_anchor.y) * factor;

            let cur_zoom = output_state(output).zoom;
            self.set_camera_on(
                output,
                Point::from((
                    cx - anchor.screen.x / cur_zoom,
                    cy - anchor.screen.y / cur_zoom,
                )),
            );
            {
                let mut os = output_state(output);
                os.camera_target = None;

                let center_dx = anchor.canvas.x - current_anchor.x;
                let center_dy = anchor.canvas.y - current_anchor.y;
                let center_d2 = center_dx * center_dx + center_dy * center_dy;
                let next_dx = anchor.canvas.x - (os.camera.x + anchor.screen.x / cur_zoom);
                let next_dy = anchor.canvas.y - (os.camera.y + anchor.screen.y / cur_zoom);
                let stalled = factor > 0.0 && next_dx * next_dx + next_dy * next_dy >= center_d2;
                if zoom_close && (center_d2 * cur_zoom.max(1.0).powi(2) < 0.25 || stalled) {
                    let final_camera = Point::from((
                        anchor.canvas.x - anchor.screen.x / cur_zoom,
                        anchor.canvas.y - anchor.screen.y / cur_zoom,
                    ));
                    os.zoom_target = None;
                    os.zoom_animation_anchor = None;
                    drop(os);
                    self.set_camera_on(output, final_camera);
                }
            }

            if is_active {
                let (cur_zoom, cur_camera) = {
                    let os = output_state(output);
                    (os.zoom, os.camera)
                };
                let pos = self.seat.get_pointer().unwrap().current_location();
                let screen_x = (pos.x - old_camera.x) * old_zoom;
                let screen_y = (pos.y - old_camera.y) * old_zoom;
                let new_pos = Point::from((
                    screen_x / cur_zoom + cur_camera.x,
                    screen_y / cur_zoom + cur_camera.y,
                ));
                self.warp_pointer(new_pos);
            }
        } else {
            let cur_zoom = output_state(output).zoom;
            if cur_zoom != old_zoom && is_active {
                let cur_camera = output_state(output).camera;
                let pos = self.seat.get_pointer().unwrap().current_location();
                let screen_x = (pos.x - cur_camera.x) * old_zoom;
                let screen_y = (pos.y - cur_camera.y) * old_zoom;
                let new_pos = Point::from((
                    screen_x / cur_zoom + cur_camera.x,
                    screen_y / cur_zoom + cur_camera.y,
                ));
                self.warp_pointer(new_pos);
            }
        }
    }
}
