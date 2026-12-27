use smithay::backend::input::{Event, InputBackend, InputTime, PointerMotionEvent};
use smithay::desktop::{WindowSurfaceType, layer_map_for_output};
use smithay::input::pointer::RelativeMotionEvent;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Serial};
use smithay::wayland::compositor::RegionAttributes;
use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;

use super::constraint::{ConstraintKind, find_constraint};
use super::{event_screen_pos, window_origin_for_surface};
use crate::grabs::MoveGrab;
use crate::state::{AsciiWm, FocusTarget, cursor_edge_pan_velocity, layer_map_output_size};
use asciiwm::canvas::{CanvasPos, ScreenPos, canvas_to_screen, clamp_to_output, screen_to_canvas};
use asciiwm::config::HotCorner;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PointerMotionKind {
    Relative,
    Absolute,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RelativeMotionCarry {
    canvas: Point<f64, Logical>,
    remainder: Point<f64, Logical>,
}

const CARRY_MIN: f64 = 1.0 / 64.0;

fn carried(remainder: f64) -> f64 {
    if remainder.abs() >= CARRY_MIN {
        remainder
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PointerDevices {
    pub(crate) relative: usize,
    pub(crate) absolute: usize,
}

pub(crate) fn pointer_motion_kind(
    pointer: bool,
    accel: bool,
    calibration: bool,
) -> Option<PointerMotionKind> {
    if !pointer {
        return None;
    }
    if calibration {
        Some(PointerMotionKind::Absolute)
    } else if accel {
        Some(PointerMotionKind::Relative)
    } else {
        None
    }
}

pub(crate) fn zero_relative_motion_armed(
    last_device_motion: Option<PointerMotionKind>,
    devices: PointerDevices,
) -> bool {
    match last_device_motion {
        Some(kind) => kind == PointerMotionKind::Relative,
        None => devices.relative > 0 && devices.absolute == 0,
    }
}

pub(crate) type DispatchedMotion = (
    Option<(FocusTarget, Point<f64, Logical>)>,
    Point<f64, Logical>,
);

fn advance_hot_corner_latch(
    latched: &mut Option<HotCorner>,
    active: Option<HotCorner>,
) -> Option<HotCorner> {
    if *latched == active {
        return None;
    }
    *latched = active;
    active
}

impl AsciiWm {
    pub(crate) fn check_hot_corners(
        &mut self,
        output: &smithay::output::Output,
        screen_pos: Point<f64, smithay::utils::Logical>,
    ) {
        let output_name = output.name();
        let Some(cfg) = self.config.output_config(&output_name) else {
            self.hot_corner_latch = None;
            return;
        };
        if cfg.hot_corners.bindings.is_empty() {
            self.hot_corner_latch = None;
            return;
        }

        let size = crate::state::output_logical_size(output);
        let out_w = size.w as f64;
        let out_h = size.h as f64;
        let threshold = cfg.hot_corners.threshold;

        let active_corner = [
            HotCorner::TopLeft,
            HotCorner::TopRight,
            HotCorner::BottomLeft,
            HotCorner::BottomRight,
        ]
        .into_iter()
        .find(|c| c.contains(screen_pos.x, screen_pos.y, out_w, out_h, threshold));

        let (previous_view, slot_is_other_output) = match &self.hot_corner_latch {
            Some((o, corner)) if o == output => (Some(*corner), false),
            Some(_) => (None, true),
            None => (None, false),
        };
        let mut latched = previous_view;
        let entered = advance_hot_corner_latch(&mut latched, active_corner);
        if latched != previous_view || slot_is_other_output {
            self.hot_corner_latch = latched.map(|c| (output.clone(), c));
        }

        let Some(entered) = entered else {
            return;
        };

        let fullscreen_suppressed =
            cfg.hot_corners.disable_when_fullscreen && self.is_output_fullscreen(output);
        let dragging_suppressed = cfg.hot_corners.disable_while_dragging
            && (self.seat.get_pointer().is_some_and(|p| p.is_grabbed())
                || !self.held_buttons.is_empty());
        if fullscreen_suppressed || dragging_suppressed {
            return;
        }

        let Some(action) = cfg.hot_corners.bindings.get(&entered).cloned() else {
            return;
        };
        tracing::info!("hot-corner fired: {:?} on {}", entered, output_name);
        self.execute_action(&action);
    }

    fn lock_surface_focus(
        &self,
        output: &smithay::output::Output,
    ) -> Option<(FocusTarget, Point<f64, Logical>)> {
        self.lock_surfaces.get(output).map(|ls| {
            (
                FocusTarget(ls.wl_surface().clone()),
                Point::from((0.0, 0.0)),
            )
        })
    }

    pub(super) fn on_pointer_motion_absolute<I: InputBackend>(
        &mut self,
        event: I::PointerMotionAbsoluteEvent,
    ) {
        self.cursor.hidden_by_touch = false;
        self.pointer_pen = None;
        self.last_device_motion = Some(PointerMotionKind::Absolute);
        let output = match self.active_output() {
            Some(o) => o,
            None => return,
        };
        let Some(output_geo) = self.space.output_geometry(&output) else {
            return;
        };

        let screen_pos = event_screen_pos::<I, _>(&output, output_geo.size, &event);

        if self.session_lock.is_locked() {
            let serial = SERIAL_COUNTER.next_serial();
            let time = Event::time(&event);
            let focus = self.lock_surface_focus(&output);
            let pointer = self.seat.get_pointer().unwrap();
            self.dispatch_pointer_motion(focus, screen_pos, serial, time);
            pointer.frame(self);
            return;
        }

        let canvas_pos = screen_to_canvas(ScreenPos(screen_pos), self.camera(), self.zoom()).0;
        let serial = SERIAL_COUNTER.next_serial();
        let time = Event::time(&event);
        self.dispatch_absolute_motion(&output, screen_pos, canvas_pos, serial, time);
    }

    pub(crate) fn dispatch_absolute_motion(
        &mut self,
        output: &smithay::output::Output,
        screen_pos: Point<f64, smithay::utils::Logical>,
        mut canvas_pos: Point<f64, smithay::utils::Logical>,
        serial: Serial,
        time: InputTime,
    ) -> DispatchedMotion {
        let pointer = self.seat.get_pointer().unwrap();
        let old_focus = pointer.current_focus();
        let mut under = self.pointer_focus_under_pick(screen_pos, canvas_pos);
        self.maybe_promote_pick(canvas_pos);
        if self.maybe_promote_held_press(canvas_pos) {
            canvas_pos = screen_to_canvas(ScreenPos(screen_pos), self.camera(), self.zoom()).0;
            under = self.pointer_focus_under_pick(screen_pos, canvas_pos);
        }
        self.dispatch_pointer_motion(under.clone(), canvas_pos, serial, time);
        pointer.frame(self);
        self.update_decoration_cursor(canvas_pos);
        self.update_pointer_constraint(old_focus);
        self.check_hot_corners(output, screen_pos);
        self.maybe_hover_focus(canvas_pos);
        self.refresh_cursor_edge_pan();
        (under, canvas_pos)
    }

    pub(super) fn on_pointer_motion_relative<I: InputBackend>(
        &mut self,
        event: I::PointerMotionEvent,
    ) {
        self.cursor.hidden_by_touch = false;
        self.pointer_pen = None;
        self.last_device_motion = Some(PointerMotionKind::Relative);
        let carry = self.relative_motion_carry.take();
        if self.session_lock.is_locked() {
            let Some(output) = self.active_output() else {
                return;
            };
            let output_size = crate::state::output_logical_size(&output);
            let pointer = self.seat.get_pointer().unwrap();
            let old_pos = pointer.current_location();
            let delta = event.delta();
            let new_pos = clamp_to_output(
                ScreenPos((old_pos.x + delta.x, old_pos.y + delta.y).into()),
                output_size,
            )
            .0;
            let serial = SERIAL_COUNTER.next_serial();
            let time = Event::time(&event);
            let focus = self.lock_surface_focus(&output);
            self.dispatch_pointer_motion(focus, new_pos, serial, time);
            pointer.frame(self);
            return;
        }

        let pointer = self.seat.get_pointer().unwrap();
        let old_canvas = pointer.current_location();
        let serial = SERIAL_COUNTER.next_serial();
        let time = Event::time(&event);
        let delta = event.delta();

        if let Some(focus) = pointer.current_focus() {
            let locked = find_constraint(&focus.0, &pointer)
                .is_some_and(|(_, s)| s.active && s.kind == ConstraintKind::Locked);
            if locked {
                let origin = window_origin_for_surface(self, &focus.0).unwrap_or(old_canvas);
                pointer.relative_motion(
                    self,
                    Some((focus, origin)),
                    &RelativeMotionEvent {
                        delta,
                        delta_unaccel: event.delta_unaccel(),
                        time: Event::time(&event),
                    },
                );
                pointer.frame(self);
                return;
            }
        }

        let confined: Option<(FocusTarget, Option<RegionAttributes>)> =
            pointer.current_focus().and_then(|focus| {
                let (constraining_surface, snapshot) = find_constraint(&focus.0, &pointer)?;
                if !snapshot.active || snapshot.kind != ConstraintKind::Confined {
                    return None;
                }
                let region = snapshot.region;
                if let Some(region) = &region
                    && let Some(origin) = window_origin_for_surface(self, &constraining_surface)
                    && !region.contains((old_canvas - origin).to_i32_round())
                {
                    return None;
                }
                Some((focus, region))
            });

        let cur_output = match self.active_output() {
            Some(o) => o,
            None => return,
        };

        let (cur_camera, cur_zoom, cur_layout_pos) = {
            let os = crate::state::output_state(&cur_output);
            (os.camera, os.zoom, os.layout_position)
        };

        let output_size = crate::state::output_logical_size(&cur_output);

        let mut old_screen = asciiwm::canvas::canvas_to_screen(
            asciiwm::canvas::CanvasPos(old_canvas),
            cur_camera,
            cur_zoom,
        )
        .0;
        if let Some(carry) = carry.filter(|c| c.canvas == old_canvas) {
            old_screen += carry.remainder;
        }
        let old_layout: Point<f64, smithay::utils::Logical> = Point::from((
            old_screen.x + cur_layout_pos.x as f64,
            old_screen.y + cur_layout_pos.y as f64,
        ));

        let new_layout: Point<f64, smithay::utils::Logical> =
            (old_layout.x + delta.x, old_layout.y + delta.y).into();

        let (target_output, screen_pos) = if confined.is_none()
            && let Some(target) = self.output_at_layout_pos(new_layout)
        {
            if target != cur_output {
                let target_lp = crate::state::output_state(&target).layout_position;
                let target_screen: Point<f64, smithay::utils::Logical> = (
                    new_layout.x - target_lp.x as f64,
                    new_layout.y - target_lp.y as f64,
                )
                    .into();
                (target, target_screen)
            } else {
                let screen: Point<f64, smithay::utils::Logical> = (
                    new_layout.x - cur_layout_pos.x as f64,
                    new_layout.y - cur_layout_pos.y as f64,
                )
                    .into();
                (cur_output.clone(), screen)
            }
        } else {
            let clamped = clamp_to_output(
                ScreenPos((old_screen.x + delta.x, old_screen.y + delta.y).into()),
                output_size,
            )
            .0;
            (cur_output.clone(), clamped)
        };

        let (mut target_camera, mut target_zoom) = {
            let os = crate::state::output_state(&target_output);
            (os.camera, os.zoom)
        };
        let mut canvas_pos =
            asciiwm::canvas::screen_to_canvas(ScreenPos(screen_pos), target_camera, target_zoom).0;

        let prev_focused_output = self.focused_output.clone();
        let prev_pointer_over = self.pointer_over;
        self.focused_output = Some(target_output.clone());

        let old_focus = pointer.current_focus();
        let mut under = self.pointer_focus_under_pick(screen_pos, canvas_pos);

        if let Some((focus, region)) = &confined {
            let constraining_origin = find_constraint(&focus.0, &pointer)
                .and_then(|(c_surf, _)| window_origin_for_surface(self, &c_surf));
            let origin = constraining_origin.or_else(|| window_origin_for_surface(self, &focus.0));
            let leaves_surface = match under.as_ref() {
                Some((f, _)) => {
                    let old_c = find_constraint(&focus.0, &pointer).map(|(s, _)| s);
                    let new_c = find_constraint(&f.0, &pointer).map(|(s, _)| s);
                    match (old_c, new_c) {
                        (Some(o), Some(n)) => o != n,
                        _ => f.0 != focus.0,
                    }
                }
                None => true,
            };
            let leaves_region = match (region, origin) {
                (Some(region), Some(origin)) => {
                    !region.contains((canvas_pos - origin).to_i32_round())
                }
                _ => false,
            };
            if leaves_surface || leaves_region {
                self.focused_output = prev_focused_output;
                self.pointer_over = prev_pointer_over;
                let held_focus = self.last_pointer_under.clone();
                pointer.relative_motion(
                    self,
                    held_focus,
                    &RelativeMotionEvent {
                        delta,
                        delta_unaccel: event.delta_unaccel(),
                        time: Event::time(&event),
                    },
                );
                pointer.frame(self);
                return;
            }
        }

        self.maybe_promote_pick(canvas_pos);
        if self.maybe_promote_held_press(canvas_pos) {
            (target_camera, target_zoom) = (self.camera(), self.zoom());
            canvas_pos = screen_to_canvas(ScreenPos(screen_pos), target_camera, target_zoom).0;
            under = self.pointer_focus_under_pick(screen_pos, canvas_pos);
        }
        let landed = canvas_to_screen(CanvasPos(canvas_pos), target_camera, target_zoom).0;
        let remainder = Point::<f64, Logical>::from((
            carried(screen_pos.x - landed.x),
            carried(screen_pos.y - landed.y),
        ));
        self.dispatch_pointer_motion(under.clone(), canvas_pos, serial, time);
        if remainder != Point::from((0.0, 0.0)) && pointer.current_location() == canvas_pos {
            self.relative_motion_carry = Some(RelativeMotionCarry {
                canvas: canvas_pos,
                remainder,
            });
        }
        pointer.relative_motion(
            self,
            under,
            &RelativeMotionEvent {
                delta,
                delta_unaccel: event.delta_unaccel(),
                time: Event::time(&event),
            },
        );
        pointer.frame(self);
        self.update_decoration_cursor(canvas_pos);
        self.update_pointer_constraint(old_focus);
        self.check_hot_corners(&target_output, screen_pos);
        self.maybe_hover_focus(canvas_pos);
        self.refresh_cursor_edge_pan();
    }

    pub(crate) fn set_cursor_edge_pan(&mut self, enabled: bool) {
        self.cursor_edge_pan = enabled;
    }

    pub(crate) fn refresh_cursor_edge_pan(&mut self) {
        if self.session_lock.is_locked() {
            return;
        }
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let pointer_grab = pointer.with_grab(|_, grab| {
            grab.downcast_ref::<MoveGrab>()
                .is_some_and(MoveGrab::edge_pans)
        });
        let touch_grab = self.seat.get_touch().and_then(|touch| {
            touch.with_grab(|_, grab| {
                grab.downcast_ref::<MoveGrab>()
                    .is_some_and(MoveGrab::edge_pans)
            })
        });
        if pointer_grab == Some(true) || touch_grab == Some(true) {
            return;
        }
        if pointer_grab.is_some() || touch_grab.is_some() || !self.cursor_edge_pan {
            let outputs: Vec<_> = self.space.outputs().cloned().collect();
            for o in outputs {
                self.clear_edge_pan(&o);
            }
            return;
        }

        let active = self.active_output();
        let outputs: Vec<_> = self.space.outputs().cloned().collect();
        for o in &outputs {
            if active.as_ref() != Some(o) {
                self.clear_edge_pan(o);
            }
        }

        let Some(output) = active else {
            return;
        };
        if self.is_output_fullscreen(&output) {
            self.clear_edge_pan(&output);
            return;
        }

        let (camera, zoom) = {
            let os = crate::state::output_state(&output);
            (os.camera, os.zoom)
        };
        let canvas_pos = pointer.current_location();
        let screen_pos =
            asciiwm::canvas::canvas_to_screen(asciiwm::canvas::CanvasPos(canvas_pos), camera, zoom)
                .0;

        let over_layer_surface = [WlrLayer::Top, WlrLayer::Overlay].iter().any(|&layer| {
            self.layers_on_sorted(&output, layer)
                .iter()
                .any(|(surface, geo)| {
                    let surface_local = screen_pos - geo.loc.to_f64();
                    surface
                        .surface_under(surface_local, WindowSurfaceType::ALL)
                        .is_some()
                })
        });
        if over_layer_surface {
            self.clear_edge_pan(&output);
            return;
        }
        let usable = layer_map_for_output(&output).non_exclusive_zone();
        let velocity = cursor_edge_pan_velocity(
            screen_pos,
            layer_map_output_size(&output),
            usable,
            self.config.edge_pan_cursor_zone,
            self.config.edge_pan_min,
            self.config.edge_pan_max,
        );
        self.update_edge_pan_request(&output, velocity, screen_pos);
    }
}

#[cfg(test)]
mod hot_corner_tests {
    use super::{HotCorner, advance_hot_corner_latch};

    #[test]
    fn suppressed_entry_stays_latched_until_pointer_leaves() {
        let mut latched = None;

        assert_eq!(
            advance_hot_corner_latch(&mut latched, Some(HotCorner::TopLeft)),
            Some(HotCorner::TopLeft)
        );
        assert_eq!(latched, Some(HotCorner::TopLeft));
        assert_eq!(
            advance_hot_corner_latch(&mut latched, Some(HotCorner::TopLeft)),
            None
        );

        assert_eq!(advance_hot_corner_latch(&mut latched, None), None);
        assert_eq!(latched, None);
        assert_eq!(
            advance_hot_corner_latch(&mut latched, Some(HotCorner::TopLeft)),
            Some(HotCorner::TopLeft)
        );
    }

    #[test]
    fn moving_directly_to_another_corner_is_a_new_entry() {
        let mut latched = Some(HotCorner::TopLeft);

        assert_eq!(
            advance_hot_corner_latch(&mut latched, Some(HotCorner::TopRight)),
            Some(HotCorner::TopRight)
        );
        assert_eq!(latched, Some(HotCorner::TopRight));
    }
}

#[cfg(test)]
mod carry_tests {
    use super::carried;

    #[test]
    fn a_remainder_a_sixty_fourth_of_a_pixel_or_more_is_carried() {
        assert_eq!(carried(1.0 / 64.0), 1.0 / 64.0);
        assert_eq!(carried(-7.5), -7.5);
    }

    #[test]
    fn float_noise_is_not_carried() {
        assert_eq!(carried(1.0 / 128.0), 0.0);
        assert_eq!(carried(-1.2e-7), 0.0);
    }
}

#[cfg(test)]
mod pointer_kind_tests {
    use super::{
        PointerDevices, PointerMotionKind, pointer_motion_kind, zero_relative_motion_armed,
    };

    #[test]
    fn a_mouse_is_relative() {
        assert_eq!(
            pointer_motion_kind(true, true, false),
            Some(PointerMotionKind::Relative)
        );
    }

    #[test]
    fn a_calibratable_pointer_is_absolute_even_with_acceleration() {
        assert_eq!(
            pointer_motion_kind(true, false, true),
            Some(PointerMotionKind::Absolute)
        );
        assert_eq!(
            pointer_motion_kind(true, true, true),
            Some(PointerMotionKind::Absolute)
        );
    }

    #[test]
    fn a_pointer_that_cannot_move_is_not_counted() {
        assert_eq!(pointer_motion_kind(true, false, false), None);
    }

    #[test]
    fn a_device_without_the_pointer_capability_is_not_counted() {
        assert_eq!(pointer_motion_kind(false, true, false), None);
        assert_eq!(pointer_motion_kind(false, false, true), None);
        assert_eq!(pointer_motion_kind(false, true, true), None);
    }

    fn devices(relative: usize, absolute: usize) -> PointerDevices {
        PointerDevices { relative, absolute }
    }

    #[test]
    fn before_any_motion_only_relative_pointers_arm_it() {
        let armed = |r, a| zero_relative_motion_armed(None, devices(r, a));
        assert!(!armed(0, 0));
        assert!(armed(1, 0));
        assert!(armed(2, 0));
        assert!(!armed(0, 1));
        assert!(!armed(1, 1));
        assert!(!armed(3, 1));
    }

    #[test]
    fn a_relative_motion_arms_it_whatever_devices_are_present() {
        for (r, a) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (3, 1)] {
            assert!(zero_relative_motion_armed(
                Some(PointerMotionKind::Relative),
                devices(r, a)
            ));
        }
    }

    #[test]
    fn an_absolute_motion_disarms_it_whatever_devices_are_present() {
        for (r, a) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (3, 1)] {
            assert!(!zero_relative_motion_armed(
                Some(PointerMotionKind::Absolute),
                devices(r, a)
            ));
        }
    }
}
