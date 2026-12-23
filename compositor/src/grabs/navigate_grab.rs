use smithay::{
    input::{
        SeatHandler,
        pointer::{ButtonEvent, GrabStartData, MotionEvent, PointerGrab, PointerInnerHandle},
    },
    output::Output,
    utils::{Logical, Point},
};

use crate::input::gestures::direction_from_vector;
use crate::state::{InfinityCastle, output_state};
use infinitycastlewm::canvas::{CanvasPos, canvas_to_screen};
use infinitycastlewm::config::{Action, Direction};

/// Squared pixel threshold before a direction is chosen (same as 4-finger swipe).
const THRESHOLD_SQ: f64 = 16.0 * 16.0;

/// Pointer grab that accumulates drag delta to navigate to the nearest window.
/// Uses the pan sense: drag right → navigate left, as if the drag pulled the
/// canvas (negated screen delta, matching the 4-finger swipe).
pub struct NavigateGrab {
    pub start_data: GrabStartData<InfinityCastle>,
    last_screen_pos: Point<f64, Logical>,
    cumulative: Point<f64, Logical>,
    fired: bool,
    /// Output this grab is pinned to (uses its camera/zoom throughout).
    pub output: Output,
    /// The directional action the drag fires: `Action::CenterNearest` or
    /// `Action::FocusNearest`.
    action: fn(Direction) -> Action,
}

impl NavigateGrab {
    pub fn new(
        start_data: GrabStartData<InfinityCastle>,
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

impl PointerGrab<InfinityCastle> for NavigateGrab {
    fn motion(
        &mut self,
        data: &mut InfinityCastle,
        handle: &mut PointerInnerHandle<'_, InfinityCastle>,
        _focus: Option<(<InfinityCastle as SeatHandler>::PointerFocus, Point<f64, Logical>)>,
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
            // Pan sense: negate delta (drag right → navigate left)
            self.cumulative -= screen_delta;

            let mag_sq =
                self.cumulative.x * self.cumulative.x + self.cumulative.y * self.cumulative.y;

            if mag_sq >= THRESHOLD_SQ {
                let action = (self.action)(direction_from_vector(self.cumulative));
                // Deferred: the action can exit fullscreen, which warps the
                // pointer — outer pointer calls from inside this grab callback
                // would deadlock on the pointer mutex.
                data.loop_handle.insert_idle(move |data| {
                    data.execute_action(&action);
                });
                self.fired = true;
            }
        }

        // Always forward — warp_pointer sends motion during camera animation
        // to keep cursor at the same screen position
        handle.motion(data, None, event);
    }

    fn button(
        &mut self,
        data: &mut InfinityCastle,
        handle: &mut PointerInnerHandle<'_, InfinityCastle>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if handle.current_pressed().is_empty() {
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn unset(&mut self, _data: &mut InfinityCastle) {}

    crate::grabs::forward_pointer_grab_methods!();
}
