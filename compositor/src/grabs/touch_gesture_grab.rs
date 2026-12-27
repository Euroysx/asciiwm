use std::collections::HashMap;
use std::time::Duration;

use smithay::{
    backend::input::TouchSlot,
    input::{
        SeatHandler,
        touch::{
            DownEvent, GrabStartData as TouchGrabStartData, MotionEvent, OrientationEvent,
            ShapeEvent, TouchGrab, TouchInnerHandle, UpEvent,
        },
    },
    output::Output,
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel,
    utils::{Logical, Point, SERIAL_COUNTER, Size},
};

use asciiwm::canvas::{self, CanvasPos, ScreenPos, canvas_to_screen, screen_to_canvas};
use asciiwm::config::ContinuousAction;

use asciiwm::window_ext::WindowExt;

use crate::decorations::DecorationHit;
use crate::input::DecoTarget;
use crate::input::touch::HeldTouchEvent;
use crate::state::{AsciiWm, FocusTarget, StageWindow, output_state};

use super::touch_recognizer::{Decision, TapOutcome, TouchInput, TouchKind, TouchRecognizer};

fn output_px_per_mm(output: &Output, device_mm: Option<(f64, f64)>) -> f64 {
    const FALLBACK: f64 = 4.0;
    let Some(mode) = output.current_mode() else {
        return FALLBACK;
    };
    if mode.size.w <= 0 || mode.size.h <= 0 {
        return FALLBACK;
    }
    let scale = output.current_scale().fractional_scale();
    let mode_area = mode.size.w as f64 * mode.size.h as f64;

    let density = |phys_w: f64, phys_h: f64| {
        (phys_w > 0.0 && phys_h > 0.0)
            .then(|| (mode_area / (phys_w * phys_h)).sqrt() / scale)
            .filter(|ppm| ppm.is_finite() && (1.5..20.0).contains(ppm))
    };

    let edid = output.physical_properties().size;
    device_mm
        .and_then(|(w, h)| density(w, h))
        .or_else(|| density(edid.w as f64, edid.h as f64))
        .unwrap_or(FALLBACK)
}

pub(crate) fn edge_from_origin(
    origin: Point<f64, Logical>,
    loc: Point<f64, Logical>,
    size: Size<i32, Logical>,
) -> xdg_toplevel::ResizeEdge {
    use xdg_toplevel::ResizeEdge;
    let fx = if size.w > 0 {
        (origin.x - loc.x) / size.w as f64
    } else {
        0.5
    };
    let fy = if size.h > 0 {
        (origin.y - loc.y) / size.h as f64
    } else {
        0.5
    };
    let left = fx < 1.0 / 3.0;
    let right = fx > 2.0 / 3.0;
    let top = fy < 1.0 / 3.0;
    let bottom = fy > 2.0 / 3.0;
    match (left, right, top, bottom) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (_, true, true, _) => ResizeEdge::TopRight,
        (true, _, _, true) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (_, _, true, _) => ResizeEdge::Top,
        (_, _, _, true) => ResizeEdge::Bottom,
        (true, _, _, _) => ResizeEdge::Left,
        (_, true, _, _) => ResizeEdge::Right,
        _ => ResizeEdge::BottomRight,
    }
}

type SlotFocus = Option<(FocusTarget, Point<f64, Logical>)>;

struct SlotDown {
    focus: SlotFocus,
    screen_delta: Option<Point<f64, Logical>>,
}

pub struct TouchGestureGrab {
    start_data: TouchGrabStartData<AsciiWm>,
    output: Output,
    focus: HashMap<TouchSlot, SlotDown>,
    core: TouchRecognizer,
    zoom_detent: Option<canvas::ZoomDetent>,
    first_down_heading: Option<(f64, f64)>,
}

impl TouchGestureGrab {
    pub fn new(
        start_data: TouchGrabStartData<AsciiWm>,
        output: Output,
        device_mm: Option<(f64, f64)>,
        heading_zoom: f64,
    ) -> Self {
        let px_per_mm = output_px_per_mm(&output, device_mm);
        let zoom = output_state(&output).zoom;
        Self {
            start_data,
            output,
            focus: HashMap::new(),
            core: TouchRecognizer::new(px_per_mm),
            zoom_detent: None,
            first_down_heading: Some((heading_zoom, zoom)),
        }
    }

    pub fn pinches(&self) -> bool {
        self.zoom_detent.is_some()
    }

    fn camera_zoom(&self) -> (Point<f64, Logical>, f64) {
        let os = output_state(&self.output);
        (os.camera, os.zoom)
    }

    fn slot_camera_zoom(&self, data: &AsciiWm, slot: TouchSlot) -> (Point<f64, Logical>, f64) {
        let output = data
            .touch_state
            .output_of_seat_slot(slot)
            .unwrap_or(&self.output);
        let os = output_state(output);
        (os.camera, os.zoom)
    }

    fn start_window_grab(
        &mut self,
        action: ContinuousAction,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        event: &MotionEvent,
    ) -> bool {
        match action {
            ContinuousAction::MoveWindow => self.try_start_move(data, handle, event, false),
            ContinuousAction::MoveSnappedWindows => self.try_start_move(data, handle, event, true),
            ContinuousAction::ResizeWindow => self.try_start_resize(data, handle, event, false),
            ContinuousAction::ResizeWindowSnapped => {
                self.try_start_resize(data, handle, event, true)
            }
            _ => false,
        }
    }

    fn try_start_move(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        event: &MotionEvent,
        cluster: bool,
    ) -> bool {
        let (camera, zoom) = self.camera_zoom();
        let finger_screen = canvas_to_screen(CanvasPos(event.location), camera, zoom).0;
        if let Some(window) = data.pinned_owner_under(finger_screen) {
            if window.widget_is_immovable() {
                return false;
            }
            let start = TouchGrabStartData {
                focus: None,
                slot: event.slot,
                location: event.location,
            };
            let element = StageWindow::Client(window);
            let slots = self.core.finger_count();
            let Some(grab) = data.build_touch_move_grab_for(&element, start, None, slots, false)
            else {
                return false;
            };
            handle.set_grab(self, data, SERIAL_COUNTER.next_serial(), grab);
            return true;
        }

        let start = TouchGrabStartData {
            focus: None,
            slot: event.slot,
            location: event.location,
        };
        let slots = self.core.finger_count();
        let Some(grab) =
            data.build_touch_move_grab(event.location, start, self.output.clone(), slots, cluster)
        else {
            return false;
        };
        handle.set_grab(self, data, SERIAL_COUNTER.next_serial(), grab);
        true
    }

    fn try_start_resize(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        event: &MotionEvent,
        snapped: bool,
    ) -> bool {
        let (camera, zoom) = self.camera_zoom();
        let screen_centroid = self.core.centroid();

        if let Some(window) = data.pinned_owner_under(screen_centroid) {
            if window.widget_is_immovable() {
                return false;
            }
            let Some(site) = data.stage.pin_of(&window).cloned() else {
                return false;
            };
            let edges = edge_from_origin(
                screen_centroid,
                site.screen_pos.to_f64(),
                window.geometry().size,
            );
            let start = TouchGrabStartData {
                focus: None,
                slot: event.slot,
                location: event.location,
            };
            let slots = self.core.finger_count();
            let Some(grab) = data.build_touch_resize_grab(
                &StageWindow::Client(window.clone()),
                edges,
                start,
                self.output.clone(),
                slots,
                false,
            ) else {
                return false;
            };
            let serial = SERIAL_COUNTER.next_serial();
            data.raise_and_focus(&window, serial);
            handle.set_grab(self, data, SERIAL_COUNTER.next_serial(), grab);
            return true;
        }

        let origin = screen_to_canvas(ScreenPos(screen_centroid), camera, zoom).0;
        let start = TouchGrabStartData {
            focus: None,
            slot: event.slot,
            location: event.location,
        };
        let slots = self.core.finger_count();
        let Some(grab) = data.build_touch_gesture_resize_grab(
            origin,
            start,
            self.output.clone(),
            slots,
            snapped,
        ) else {
            return false;
        };
        handle.set_grab(self, data, SERIAL_COUNTER.next_serial(), grab);
        true
    }

    fn flush_holdback_inner(&self, data: &mut AsciiWm, handle: &mut TouchInnerHandle<'_, AsciiWm>) {
        let Some(buffer) = data.touch_state.holdback.take() else {
            return;
        };
        if let Some(token) = buffer.timer {
            data.loop_handle.remove(token);
        }
        tracing::debug!(
            "touch holdback: flushing {} events (lift)",
            buffer.events.len()
        );
        for ev in buffer.events {
            match ev {
                HeldTouchEvent::Down {
                    slot,
                    focus,
                    location,
                    serial,
                    time,
                } => handle.down(
                    data,
                    focus,
                    &DownEvent {
                        slot,
                        location,
                        serial,
                        time,
                    },
                ),
                HeldTouchEvent::Motion {
                    slot,
                    location,
                    time,
                } => handle.motion(
                    data,
                    None,
                    &MotionEvent {
                        slot,
                        location,
                        time,
                    },
                ),
                HeldTouchEvent::Up { slot, time } => handle.up(
                    data,
                    &UpEvent {
                        slot,
                        serial: SERIAL_COUNTER.next_serial(),
                        time,
                    },
                ),
            }
        }
        if std::mem::take(&mut data.touch_state.frame_owed) {
            handle.frame(data);
        }
    }

    fn apply_pan(&self, data: &mut AsciiWm, delta: Point<f64, Logical>, time: u32) {
        let zoom = output_state(&self.output).zoom;
        let pan = Point::from((
            -delta.x * data.config.touch_speed / zoom,
            -delta.y * data.config.touch_speed / zoom,
        ));
        data.drift_pan_on(pan, time, &self.output);
    }

    fn apply_zoom(&mut self, data: &mut AsciiWm, scale: f64, anchor: Point<f64, Logical>) {
        if data.is_output_fullscreen(&self.output) {
            return;
        }
        let zoom = output_state(&self.output).zoom;
        let clamped = (zoom * (1.0 + (scale - 1.0) * data.config.zoom_touch_speed))
            .clamp(data.min_zoom(), data.config.zoom_max);
        let new_zoom = self
            .zoom_detent
            .get_or_insert_with(|| {
                let landing = data.landing_view_on(&self.output).1;
                let heading = match self.first_down_heading.take() {
                    Some((heading, zoom_then)) if zoom_then == zoom && landing == zoom => heading,
                    _ => landing,
                };
                canvas::ZoomDetent::starting_at(heading)
            })
            .apply(zoom, clamped);
        if new_zoom != zoom {
            data.user_moved_camera();
        }
        let camera_after = output_state(&self.output).camera;
        let anchor_canvas = screen_to_canvas(ScreenPos(anchor), camera_after, zoom).0;
        let new_camera = data.hand_camera_on(
            &self.output,
            (camera_after, zoom),
            canvas::zoom_anchor_camera(anchor_canvas, anchor, new_zoom),
            new_zoom,
        );
        {
            let mut os = output_state(&self.output);
            os.camera = new_camera;
            os.zoom = new_zoom;
        }
        data.update_output_from_camera();
    }

    fn apply_tap(
        &self,
        data: &mut AsciiWm,
        focus_at: Point<f64, Logical>,
        set_last_tap: Option<u32>,
        outcome: TapOutcome,
    ) {
        let (camera, zoom) = self.camera_zoom();
        let canvas = screen_to_canvas(ScreenPos(focus_at), camera, zoom).0;
        let serial = SERIAL_COUNTER.next_serial();
        let under = data
            .pinned_owner_under(focus_at)
            .or_else(|| match data.decoration_under(canvas) {
                Some((DecoTarget::Client(window), DecorationHit::Border(_))) => Some(window),
                _ => None,
            })
            .or_else(|| data.element_under_raw(canvas).map(|(w, _)| w.clone()));
        if let Some(window) = &under {
            data.raise_and_focus(window, serial);
        }
        data.touch_state.last_three_finger_tap = set_last_tap;
        match outcome {
            TapOutcome::Fire(action) => data.execute_action(&action),
            TapOutcome::DeferCenter { delay_ms } => {
                let target = under
                    .filter(|w| data.is_canvas_window(w))
                    .or_else(|| data.focused_window().filter(|w| data.is_canvas_window(w)));
                if let Some(window) = target {
                    data.schedule_pending_center(window, Duration::from_millis(delay_ms as u64));
                }
            }
            TapOutcome::None => {}
        }
    }
}

impl TouchGrab<AsciiWm> for TouchGestureGrab {
    fn down(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        focus: Option<(<AsciiWm as SeatHandler>::TouchFocus, Point<f64, Logical>)>,
        event: &DownEvent,
    ) {
        if data.touch_state.replaying_holdback {
            handle.down(data, focus, event);
            return;
        }
        let (slot_camera, slot_zoom) = self.slot_camera_zoom(data, event.slot);
        let screen = canvas_to_screen(CanvasPos(event.location), slot_camera, slot_zoom).0;
        let screen_delta = (focus.is_some() && data.pointer_over.is_screen_space())
            .then(|| event.location - screen);
        self.focus.insert(
            event.slot,
            SlotDown {
                focus: focus.clone(),
                screen_delta,
            },
        );

        let input = TouchInput {
            time_ms: event.time.millis(),
            slot: event.slot,
            kind: TouchKind::Down {
                location: screen,
                app_owns_hit: focus.is_some(),
            },
        };
        let decisions = self.core.process(
            &data.config,
            &data.config.touch_thresholds,
            &input,
            data.touch_state.last_three_finger_tap,
            data.touch_state.holdback.is_some(),
        );
        if self.core.finger_count() >= 2 {
            output_state(&self.output).touch_hand_on = true;
        }

        for decision in decisions {
            match decision {
                Decision::Forward => handle.down(data, focus.clone(), event),
                Decision::Consume => handle.down(data, None, event),
                Decision::Hold => data.hold_touch_event(HeldTouchEvent::Down {
                    slot: event.slot,
                    focus: focus.clone(),
                    location: event.location,
                    serial: event.serial,
                    time: event.time,
                }),
                Decision::Discard => {
                    data.discard_touch_holdback();
                    data.touch_state.forget_down_serials();
                }
                Decision::CancelAppSequence => {
                    let replays: Vec<(TouchSlot, Point<f64, Logical>)> = self
                        .focus
                        .iter()
                        .filter(|(slot, state)| **slot != event.slot && state.focus.is_some())
                        .filter_map(|(slot, state)| {
                            self.core.screen_pos(*slot).map(|sp| {
                                let location = match state.screen_delta {
                                    Some(delta) => sp + delta,
                                    None => {
                                        let (camera, zoom) = self.slot_camera_zoom(data, *slot);
                                        screen_to_canvas(ScreenPos(sp), camera, zoom).0
                                    }
                                };
                                (*slot, location)
                            })
                        })
                        .collect();
                    for (slot, location) in replays {
                        handle.motion(
                            data,
                            None,
                            &MotionEvent {
                                slot,
                                location,
                                time: event.time,
                            },
                        );
                    }
                    handle.cancel(data);
                }
                Decision::PreExitFullscreen => {
                    if let Some(window) = data.fullscreen_window_on(&self.output) {
                        data.pre_exited_fullscreen = Some(window);
                        data.exit_fullscreen_on(&self.output);
                    }
                }
                other => unreachable!("unexpected decision from down: {other:?}"),
            }
        }
    }

    fn up(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        event: &UpEvent,
    ) {
        if data.touch_state.replaying_holdback {
            handle.up(data, event);
            return;
        }

        let input = TouchInput {
            time_ms: event.time.millis(),
            slot: event.slot,
            kind: TouchKind::Up,
        };
        let decisions = self.core.process(
            &data.config,
            &data.config.touch_thresholds,
            &input,
            data.touch_state.last_three_finger_tap,
            data.touch_state.holdback.is_some(),
        );
        if self.core.finger_count() < 2 {
            self.zoom_detent = None;
            output_state(&self.output).touch_hand_on = false;
        }

        for decision in decisions {
            match decision {
                Decision::Forward => handle.up(data, event),
                Decision::Hold => data.hold_touch_event(HeldTouchEvent::Up {
                    slot: event.slot,
                    time: event.time,
                }),
                Decision::Flush => self.flush_holdback_inner(data, handle),
                Decision::Momentum => data.launch_momentum_on(&self.output),
                Decision::Tap {
                    focus_at,
                    set_last_tap,
                    outcome,
                } => self.apply_tap(data, focus_at, set_last_tap, outcome),
                Decision::AdaptiveQuickLift(step) => {
                    output_state(&self.output).momentum.stop();
                    if let Some(step) = step {
                        data.step_adaptive_pan_on(&self.output, &step);
                    }
                }
                Decision::UnsetGrab => handle.unset_grab(self, data),
                other => unreachable!("unexpected decision from up: {other:?}"),
            }
        }

        self.focus.remove(&event.slot);
    }

    fn motion(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        _focus: Option<(<AsciiWm as SeatHandler>::TouchFocus, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        if data.touch_state.replaying_holdback {
            handle.motion(data, None, event);
            return;
        }
        let (camera, zoom) = self.slot_camera_zoom(data, event.slot);
        let screen = canvas_to_screen(CanvasPos(event.location), camera, zoom).0;
        let slot_down = self.focus.get(&event.slot);
        let stored_focus = slot_down.and_then(|s| s.focus.clone());
        let screen_delta = slot_down.and_then(|s| s.screen_delta);

        let input = TouchInput {
            time_ms: event.time.millis(),
            slot: event.slot,
            kind: TouchKind::Motion { location: screen },
        };
        let decisions = self.core.process(
            &data.config,
            &data.config.touch_thresholds,
            &input,
            data.touch_state.last_three_finger_tap,
            data.touch_state.holdback.is_some(),
        );

        let forward_location = match screen_delta {
            Some(delta) => screen + delta,
            None => event.location,
        };

        for decision in decisions {
            match decision {
                Decision::Forward => {
                    let ev = MotionEvent {
                        slot: event.slot,
                        location: forward_location,
                        time: event.time,
                    };
                    handle.motion(data, stored_focus.clone(), &ev);
                }
                Decision::Consume => handle.motion(data, None, event),
                Decision::Hold => data.hold_touch_event(HeldTouchEvent::Motion {
                    slot: event.slot,
                    location: forward_location,
                    time: event.time,
                }),
                Decision::Pan(delta) => self.apply_pan(data, delta, event.time.millis()),
                Decision::Zoom { scale, anchor } => self.apply_zoom(data, scale, anchor),
                Decision::FireThreshold(action) => data.execute_action(&action),
                Decision::StartWindowGrab { action } => {
                    self.start_window_grab(action, data, handle, event);
                }
                other => unreachable!("unexpected decision from motion: {other:?}"),
            }
        }
    }

    fn frame(&mut self, data: &mut AsciiWm, handle: &mut TouchInnerHandle<'_, AsciiWm>) {
        handle.frame(data);
    }

    fn cancel(&mut self, data: &mut AsciiWm, handle: &mut TouchInnerHandle<'_, AsciiWm>) {
        handle.cancel(data);
        handle.unset_grab(self, data);
    }

    fn shape(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        event: &ShapeEvent,
    ) {
        handle.shape(data, event);
    }

    fn orientation(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        event: &OrientationEvent,
    ) {
        handle.orientation(data, event);
    }

    fn start_data(&self) -> &TouchGrabStartData<AsciiWm> {
        &self.start_data
    }

    fn unset(&mut self, data: &mut AsciiWm) {
        if let Some(buffer) = data.touch_state.holdback.take()
            && let Some(token) = buffer.timer
        {
            data.loop_handle.remove(token);
        }
        data.pre_exited_fullscreen = None;
        output_state(&self.output).touch_hand_on = false;
    }
}
