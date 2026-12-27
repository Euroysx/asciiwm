mod device_config;
mod hold;
mod pinch;
mod swipe;

use smithay::input::keyboard::ModifiersState;
use smithay::output::Output;
use smithay::utils::{Logical, Point};

use asciiwm::canvas::ZoomDetent;
use asciiwm::config::{
    Action, AdaptivePanAction, AdaptivePanType, BindingContext, Direction, GestureConfigEntry,
    GestureTrigger, ThresholdAction,
};

use crate::state::AsciiWm;

pub enum GestureState {
    SwipePan,
    SwipeMove,
    SwipeResizeGrab,
    SwipeThreshold {
        cumulative: Point<f64, Logical>,
        fired: bool,
        up: Option<ThresholdAction>,
        down: Option<ThresholdAction>,
        left: Option<ThresholdAction>,
        right: Option<ThresholdAction>,
        directional: Option<ThresholdAction>,
    },
    SwipeAdaptivePan {
        start_time: std::time::Instant,
        cumulative: Point<f64, Logical>,
        action: AdaptivePanAction,
    },
    PinchZoom {
        initial_zoom: f64,
        min_zoom: f64,
        detent: ZoomDetent,
    },
    PinchForward,
    PinchThreshold {
        fired_in: bool,
        fired_out: bool,
        action_in: Option<Action>,
        action_out: Option<Action>,
    },
    HoldAction { action: Action },
}

pub(crate) const DOUBLE_TAP_WINDOW_MS: u64 = 300;

const ADAPTIVE_STEP_MIN_SQ: f64 = 25.0;

impl AsciiWm {
    pub(super) fn gesture_camera_zoom(&self) -> (f64, Point<f64, Logical>) {
        match self.gesture_output {
            Some(ref o) => {
                let os = crate::state::output_state(o);
                (os.zoom, os.camera)
            }
            None => (self.zoom(), self.camera()),
        }
    }

    pub(super) fn gesture_output_or_active(&self) -> Option<Output> {
        self.gesture_output.clone().or_else(|| self.active_output())
    }

    pub(super) fn gesture_output_fullscreen(&self) -> bool {
        self.gesture_output_or_active()
            .is_some_and(|o| self.is_output_fullscreen(&o))
    }

    pub(crate) fn cancel_animations(&mut self) {
        if let Some(output) = self.active_output() {
            self.cancel_animations_on(&output);
        }
    }

    pub(crate) fn step_adaptive_pan_on(&mut self, output: &Output, step: &Action) {
        if self.session_lock.is_locked() || !self.space.outputs().any(|o| o == output) {
            return;
        }
        self.focused_output = Some(output.clone());
        self.execute_action(step);
    }

    fn touch_young_window_by_gesture(
        &mut self,
        context: BindingContext,
        mods: &ModifiersState,
        triggers: &[GestureTrigger],
    ) {
        if context != BindingContext::OnWindow {
            return;
        }
        let resolving = match triggers
            .first()
            .and_then(|t| self.config.gesture_lookup(mods, t, context))
        {
            Some(GestureConfigEntry::Continuous(_)) => &triggers[..1],
            _ => triggers,
        };
        if resolving
            .iter()
            .any(|t| self.config.gesture_bound_on_window(mods, t))
        {
            self.touch_young_window_under_pointer();
        }
    }
}

pub(crate) fn adaptive_step(
    action: &AdaptivePanAction,
    net: Point<f64, Logical>,
) -> Option<Action> {
    if net.x * net.x + net.y * net.y < ADAPTIVE_STEP_MIN_SQ {
        return None;
    }
    let dir = direction_from_vector(net);
    Some(match action.pan_type {
        AdaptivePanType::Center => Action::CenterNearest(dir),
        AdaptivePanType::Focus => Action::FocusNearest(dir),
    })
}

pub(crate) fn direction_from_vector(v: Point<f64, Logical>) -> Direction {
    let ax = v.x.abs();
    let ay = v.y.abs();
    let minor = ax.min(ay);
    let major = ax.max(ay);

    if major > 0.0 && minor > major * 0.4142 {
        match (v.x > 0.0, v.y > 0.0) {
            (true, true) => Direction::DownRight,
            (true, false) => Direction::UpRight,
            (false, true) => Direction::DownLeft,
            (false, false) => Direction::UpLeft,
        }
    } else if ax > ay {
        if v.x > 0.0 {
            Direction::Right
        } else {
            Direction::Left
        }
    } else if v.y > 0.0 {
        Direction::Down
    } else {
        Direction::Up
    }
}
