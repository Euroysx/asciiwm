use std::time::Instant;

use smithay::output::Output;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};

use crate::input::gestures::GestureState;

use super::{AsciiWm, OutputState, output_state};

impl OutputState {
    fn zoom_flying(&self) -> bool {
        self.zoom_target.is_some_and(|target| target != self.zoom)
    }

    pub(super) fn sharp_moving(&self) -> bool {
        self.fullscreen_return.is_some() || self.sharp_rest.moving(self.zoom, self.zoom_flying())
    }
}

impl AsciiWm {
    pub fn settle_sharp_zoom(&mut self, now: Instant) {
        let mut nearest: Option<Instant> = None;
        let mut factor_changed = false;
        for output in self.space.outputs() {
            if !self.disconnected_outputs.is_empty()
                && self.disconnected_outputs.contains(&output.name())
            {
                continue;
            }
            let trackpad_hand_on = self.trackpad_pinch_on(output);
            let mut os = output_state(output);
            if os.fullscreen_return.is_some() {
                continue;
            }
            let (zoom, flying) = (os.zoom, os.zoom_flying());
            let hand_on = trackpad_hand_on || os.touch_hand_on;
            let factor = os.sharp_rest.factor();
            if let Some(due) = os.sharp_rest.look(zoom, flying, hand_on, now) {
                nearest = Some(nearest.map_or(due, |n| n.min(due)));
            }
            factor_changed |= os.sharp_rest.factor() != factor;
        }
        if let Some(due) = nearest {
            self.arm_sharp_timer(due);
        }
        if factor_changed {
            self.recompute_canvas_density();
        }
    }

    pub(super) fn recompute_canvas_density(&mut self) {
        let density = self.canvas_decoration_scale;
        self.recompute_decoration_scale();
        if self.canvas_decoration_scale != density {
            self.mark_all_dirty();
        }
    }

    fn trackpad_pinch_on(&self, output: &Output) -> bool {
        matches!(self.gesture_state, Some(GestureState::PinchZoom { .. }))
            && self.gesture_output.as_ref() == Some(output)
    }

    fn arm_sharp_timer(&mut self, due: Instant) {
        if let Some((token, armed)) = self.sharp_timer {
            if armed <= due {
                return;
            }
            self.loop_handle.remove(token);
        }
        self.sharp_timer = self
            .loop_handle
            .insert_source(Timer::from_deadline(due), |_, _, data: &mut AsciiWm| {
                data.sharp_timer = None;
                TimeoutAction::Drop
            })
            .ok()
            .map(|token| (token, due));
    }

    pub fn set_texture_limit(&mut self, renderer_limit: i32) {
        self.texture_limit = renderer_limit.min(crate::decorations::MAX_BUFFER_EXTENT);
    }
}
