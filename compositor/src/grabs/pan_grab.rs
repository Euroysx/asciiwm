use smithay::{
    input::{
        SeatHandler,
        pointer::{ButtonEvent, GrabStartData, MotionEvent, PointerGrab, PointerInnerHandle},
    },
    output::Output,
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::state::{AsciiWm, output_logical_size, output_state};
use asciiwm::canvas::{CanvasPos, ScreenPos, canvas_to_screen, grid_step, screen_to_canvas};

const CLICK_THRESHOLD_SQ: f64 = 25.0;

const WARP_NOISE: f64 = 1e-6;

pub struct PanGrab {
    pub start_data: GrabStartData<AsciiWm>,
    pub(crate) pan: PanGrabState,
}

pub(crate) struct PanGrabState {
    pub(crate) last_screen_pos: Point<f64, Logical>,
    pub(crate) start_screen_pos: Point<f64, Logical>,
    pub(crate) from_empty_canvas: bool,
    pub(crate) dragged: bool,
    pub(crate) output: Output,
    pub(crate) last_clamped_location: Point<f64, Logical>,
}

impl PanGrabState {
    pub(super) fn update_motion(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        event: &MotionEvent,
    ) -> Point<f64, Logical> {
        if data
            .focused_output
            .as_ref()
            .is_some_and(|fo| *fo != self.output)
        {
            data.focused_output = Some(self.output.clone());
            let clamped_event = MotionEvent {
                location: self.last_clamped_location,
                serial: event.serial,
                time: event.time,
            };
            handle.motion(data, None, &clamped_event);
            return Point::from((0.0, 0.0));
        }

        let (camera, zoom) = {
            let os = output_state(&self.output);
            (os.camera, os.zoom)
        };

        let output_size = output_logical_size(&self.output);
        let screen = canvas_to_screen(CanvasPos(event.location), camera, zoom).0;
        let current_screen_pos: Point<f64, Logical> = (
            screen.x.clamp(0.0, output_size.w as f64 - 1.0),
            screen.y.clamp(0.0, output_size.h as f64 - 1.0),
        )
            .into();
        let screen_delta = current_screen_pos - self.last_screen_pos;

        let mouse_speed = data.config.mouse_speed;
        let noise = |now: f64, before: f64| {
            WARP_NOISE.max(grid_step(now.abs().max(before.abs())) * zoom.max(1.0))
        };
        let held_still = screen_delta.x.abs()
            < noise(event.location.x, self.last_clamped_location.x)
            && screen_delta.y.abs() < noise(event.location.y, self.last_clamped_location.y);
        let camera_delta = if held_still {
            Point::from((0.0, 0.0))
        } else {
            data.drift_pan_on(
                Point::from((
                    -screen_delta.x * mouse_speed / zoom,
                    -screen_delta.y * mouse_speed / zoom,
                )),
                event.time.millis(),
                &self.output,
            )
        };
        self.last_screen_pos = current_screen_pos;

        if !self.dragged {
            let dx = current_screen_pos.x - self.start_screen_pos.x;
            let dy = current_screen_pos.y - self.start_screen_pos.y;
            if dx * dx + dy * dy >= CLICK_THRESHOLD_SQ {
                self.dragged = true;
            }
        }

        let location =
            screen_to_canvas(ScreenPos(current_screen_pos), camera, zoom).0 + camera_delta;
        self.last_clamped_location = location;
        let adjusted = MotionEvent {
            location,
            serial: event.serial,
            time: event.time,
        };
        handle.motion(data, None, &adjusted);
        if held_still {
            Point::from((0.0, 0.0))
        } else {
            Point::from((-screen_delta.x, -screen_delta.y))
        }
    }

    pub(super) fn clear_focus_if_click(&self, data: &mut AsciiWm) {
        if self.from_empty_canvas && !self.dragged {
            let serial = SERIAL_COUNTER.next_serial();
            data.clear_focus_to_empty_canvas(serial);
        }
    }

    pub(super) fn stop_if_held(&self) {
        let mut os = output_state(&self.output);
        if os.panning {
            os.panning = false;
            os.momentum.stop();
        }
    }
}

impl PointerGrab<AsciiWm> for PanGrab {
    fn motion(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        _focus: Option<(<AsciiWm as SeatHandler>::PointerFocus, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        self.pan.update_motion(data, handle, event);
    }

    fn button(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if handle.current_pressed().is_empty() {
            self.pan.clear_focus_if_click(data);
            output_state(&self.pan.output).panning = false;
            data.launch_momentum_on(&self.pan.output);
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn unset(&mut self, _data: &mut AsciiWm) {
        self.pan.stop_if_held();
    }

    crate::grabs::forward_pointer_grab_methods!();
}
