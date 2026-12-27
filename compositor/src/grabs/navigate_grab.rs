use smithay::{
    input::{
        SeatHandler,
        pointer::{ButtonEvent, GrabStartData, MotionEvent, PointerGrab, PointerInnerHandle},
    },
    output::Output,
    utils::{Logical, Point},
};

use crate::input::gestures::direction_from_vector;
use crate::state::{AsciiWm, output_state};
use asciiwm::canvas::{CanvasPos, canvas_to_screen};
use asciiwm::config::{Action, Direction};

const THRESHOLD_SQ: f64 = 16.0 * 16.0;

pub struct NavigateGrab {
    pub start_data: GrabStartData<AsciiWm>,
    last_screen_pos: Point<f64, Logical>,
    cumulative: Point<f64, Logical>,
    fired: bool,
    pub output: Output,
    action: fn(Direction) -> Action,
}

impl NavigateGrab {
    pub fn new(
        start_data: GrabStartData<AsciiWm>,
        screen_pos: Point<f64, Logical>,
        output: Output,
        action: fn(Direction) -> Action,
    ) -> Self {
        Self {
            start_data,
            last_screen_pos: screen_pos,
            cumulative: Point::from((0.0, 0.0)),
            fired: false,
            output,
            action,
        }
    }
}

impl PointerGrab<AsciiWm> for NavigateGrab {
    fn motion(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        _focus: Option<(<AsciiWm as SeatHandler>::PointerFocus, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        let (camera, zoom) = {
            let os = output_state(&self.output);
            (os.camera, os.zoom)
        };
        let current_screen = canvas_to_screen(CanvasPos(event.location), camera, zoom).0;
        let screen_delta = current_screen - self.last_screen_pos;
        self.last_screen_pos = current_screen;

        if !self.fired {
            self.cumulative -= screen_delta;

            let mag_sq =
                self.cumulative.x * self.cumulative.x + self.cumulative.y * self.cumulative.y;

            if mag_sq >= THRESHOLD_SQ {
                let action = (self.action)(direction_from_vector(self.cumulative));
                data.loop_handle.insert_idle(move |data| {
                    data.execute_action(&action);
                });
                self.fired = true;
            }
        }

        handle.motion(data, None, event);
    }

    fn button(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if handle.current_pressed().is_empty() {
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn unset(&mut self, _data: &mut AsciiWm) {}

    crate::grabs::forward_pointer_grab_methods!();
}
