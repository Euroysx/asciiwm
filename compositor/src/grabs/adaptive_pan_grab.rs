use smithay::{
    input::{
        SeatHandler,
        pointer::{ButtonEvent, GrabStartData, MotionEvent, PointerGrab, PointerInnerHandle},
    },
    utils::{Logical, Point},
};

use crate::grabs::PanGrabState;
use crate::input::gestures::adaptive_step;
use crate::state::{AsciiWm, output_state};
use asciiwm::config::AdaptivePanAction;

pub struct AdaptivePanGrab {
    pub start_data: GrabStartData<AsciiWm>,
    pub(crate) pan: PanGrabState,
    pub start_time: std::time::Instant,
    pub cumulative: Point<f64, Logical>,
    pub action: AdaptivePanAction,
}

impl PointerGrab<AsciiWm> for AdaptivePanGrab {
    fn motion(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        _focus: Option<(<AsciiWm as SeatHandler>::PointerFocus, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        self.cumulative += self.pan.update_motion(data, handle, event);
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

            let duration = self.start_time.elapsed();
            if duration < std::time::Duration::from_millis(self.action.threshold_ms as u64) {
                if let Some(step) = adaptive_step(&self.action, self.cumulative) {
                    let output = self.pan.output.clone();
                    data.loop_handle.insert_idle(move |data| {
                        data.step_adaptive_pan_on(&output, &step);
                    });
                }
            } else {
                output_state(&self.pan.output).panning = false;
                data.launch_momentum_on(&self.pan.output);
            }

            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn unset(&mut self, _data: &mut AsciiWm) {
        self.pan.stop_if_held();
    }

    crate::grabs::forward_pointer_grab_methods!();
}
