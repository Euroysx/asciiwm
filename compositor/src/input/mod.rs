pub(crate) mod actions;
pub(crate) mod constraint;
pub(crate) mod gestures;
mod hit_test;
pub(crate) mod keyboard;
mod motion;
mod pointer;
mod pointer_focus;
pub(crate) mod tablet;
pub(crate) mod touch;

pub(crate) use hit_test::{DecoTarget, HitKind, PinnedChrome};
pub(crate) use motion::{
    PointerDevices, PointerMotionKind, RelativeMotionCarry, pointer_motion_kind,
    zero_relative_motion_armed,
};
#[cfg(test)]
pub(crate) use pointer_focus::PointerGrabKind;

use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, ButtonState, Event, InputBackend, InputEvent, InputTime,
        KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
    },
    utils::{Point, SERIAL_COUNTER, Transform},
};

use smithay::wayland::seat::WaylandFocus;

use crate::state::{AsciiWm, StageWindow};
use asciiwm::protocols::output_power::OutputPowerHandler;

pub(crate) fn monotonic_time() -> InputTime {
    InputTime::from_micros(
        smithay::utils::Clock::<smithay::utils::Monotonic>::new()
            .now()
            .as_micros(),
    )
}

pub(crate) fn event_screen_pos<I, E>(
    output: &smithay::output::Output,
    output_geo_size: smithay::utils::Size<i32, smithay::utils::Logical>,
    event: &E,
) -> Point<f64, smithay::utils::Logical>
where
    I: InputBackend,
    E: AbsolutePositionEvent<I>,
{
    let render_only = crate::state::output_state(output).render_only_transform;
    let transform = if render_only {
        Transform::Normal
    } else {
        output.current_transform()
    };
    let size = transform.invert().transform_size(output_geo_size);
    transform.transform_point_in(event.position_transformed(size), &size.to_f64())
}

pub(crate) fn window_origin_for_surface(
    state: &AsciiWm,
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
) -> Option<Point<f64, smithay::utils::Logical>> {
    let window = state.window_for_surface_root(surface)?;
    let position = state
        .stage
        .position_of(&StageWindow::Client(window.clone()))?;
    let toplevel_origin = position.to_f64() - window.geometry().loc.to_f64();
    if window.wl_surface().as_deref() == Some(surface) {
        return Some(toplevel_origin);
    }
    let mut offset = Point::<i32, smithay::utils::Logical>::default();
    let mut curr = surface.clone();
    let root = window.wl_surface()?;
    while curr != *root {
        if let Some(parent) = smithay::wayland::compositor::get_parent(&curr) {
            let loc = smithay::wayland::compositor::with_states(&curr, |states| {
                states
                    .cached_state
                    .get::<smithay::wayland::compositor::SubsurfaceCachedState>()
                    .current()
                    .location
            });
            offset += loc;
            curr = parent;
        } else {
            break;
        }
    }
    Some(toplevel_origin + offset.to_f64())
}

pub(crate) fn is_interaction_tail<I: InputBackend>(event: &InputEvent<I>) -> bool {
    match event {
        InputEvent::Keyboard { event } => KeyboardKeyEvent::state(event) == KeyState::Released,
        InputEvent::PointerButton { event } => {
            PointerButtonEvent::state(event) == ButtonState::Released
        }
        InputEvent::TouchUp { .. }
        | InputEvent::TouchCancel { .. }
        | InputEvent::TouchFrame { .. } => true,
        _ => false,
    }
}

impl AsciiWm {
    pub(crate) fn wake_dpms_off_outputs(&mut self) {
        if self.dpms_off_outputs.is_empty() {
            return;
        }
        let outputs: Vec<_> = self.dpms_off_outputs.iter().cloned().collect();
        for output in outputs {
            OutputPowerHandler::set_dpms(self, &output, true);
        }
    }

    fn is_relative_motion_to_locked_pointer<I: InputBackend>(&self, event: &InputEvent<I>) -> bool {
        matches!(event, InputEvent::PointerMotion { .. }) && self.pointer_constraint_locked()
    }

    pub fn process_input_batch<I: InputBackend>(
        &mut self,
        batch: Vec<InputEvent<I>>,
        mut before_each: impl FnMut(&mut Self, &mut InputEvent<I>),
    ) where
        I::Device: 'static,
    {
        let mut events = batch.into_iter();
        while let Some(mut event) = events.next() {
            before_each(self, &mut event);
            if self.is_held_release_on_device_removal(&event, events.as_slice())
                && let Some(held) = self.held_back_press.take()
            {
                self.unsent_buttons.insert(held.button);
            }
            self.process_input_event(event);
        }
    }

    fn is_held_release_on_device_removal<I: InputBackend>(
        &self,
        input: &InputEvent<I>,
        still_to_come: &[InputEvent<I>],
    ) -> bool {
        let InputEvent::PointerButton { event } = input else {
            return false;
        };
        let Some(held) = &self.held_back_press else {
            return false;
        };
        if PointerButtonEvent::state(event) != ButtonState::Released
            || PointerButtonEvent::button_code(event) != held.button
        {
            return false;
        }
        let device = Event::device(event);
        still_to_come.iter().any(|later| match later {
            InputEvent::DeviceRemoved { device: removed } => *removed == device,
            _ => false,
        })
    }

    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>)
    where
        I::Device: 'static,
    {
        if !self.is_relative_motion_to_locked_pointer(&event) {
            self.mark_all_dirty();
        }

        if !matches!(
            &event,
            InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. }
        ) {
            self.idle_notifier_state.notify_activity(&self.seat);
            if !is_interaction_tail(&event) && !self.session_lock.confirmation_pending() {
                self.wake_dpms_off_outputs();
            }
        }

        if matches!(
            event,
            InputEvent::PointerButton { .. }
                | InputEvent::PointerAxis { .. }
                | InputEvent::GestureSwipeBegin { .. }
                | InputEvent::GesturePinchBegin { .. }
                | InputEvent::GestureHoldBegin { .. }
                | InputEvent::TouchDown { .. }
                | InputEvent::TouchMotion { .. }
                | InputEvent::TabletToolTip { .. }
        ) {
            self.tap.taint();
        }

        match &event {
            InputEvent::DeviceAdded { device } => {
                self.on_device_added::<I>(device);
            }
            InputEvent::DeviceRemoved { device } => {
                self.on_device_removed::<I>(device);
            }
            _ => {}
        }

        if self.session_lock.is_locked() {
            match event {
                InputEvent::Keyboard { event } => self.on_keyboard::<I>(event),
                InputEvent::PointerMotion { event } => self.on_pointer_motion_relative::<I>(event),
                InputEvent::PointerMotionAbsolute { event } => {
                    self.on_pointer_motion_absolute::<I>(event)
                }
                InputEvent::PointerButton { event } => {
                    self.track_held_button(
                        PointerButtonEvent::button_code(&event),
                        PointerButtonEvent::state(&event),
                    );
                    let pointer = self.seat.get_pointer().unwrap();
                    pointer.button(
                        self,
                        &smithay::input::pointer::ButtonEvent {
                            button: PointerButtonEvent::button_code(&event),
                            state: PointerButtonEvent::state(&event),
                            serial: SERIAL_COUNTER.next_serial(),
                            time: Event::time(&event),
                        },
                    );
                    pointer.frame(self);
                }
                InputEvent::PointerAxis { event } => {
                    let pointer = self.seat.get_pointer().unwrap();
                    let mut frame = smithay::input::pointer::AxisFrame::new(Event::time(&event))
                        .source(self.axis_source::<I>(&event));
                    for axis in [Axis::Horizontal, Axis::Vertical] {
                        if let Some(amount) = event.amount(axis) {
                            frame = frame
                                .value(axis, amount)
                                .relative_direction(axis, event.relative_direction(axis));
                        }
                        if let Some(v120) = event.amount_v120(axis) {
                            frame = frame.v120(axis, v120 as i32);
                        }
                    }
                    pointer.axis(self, frame);
                    pointer.frame(self);
                }
                InputEvent::TouchDown { event } => self.on_touch_down::<I>(event),
                InputEvent::TouchMotion { event } => self.on_touch_motion::<I>(event),
                InputEvent::TouchUp { event } => self.on_touch_up::<I>(event),
                InputEvent::TouchCancel { event } => self.on_touch_cancel::<I>(event),
                InputEvent::TouchFrame { event } => self.on_touch_frame::<I>(event),
                _ => {}
            }
            return;
        }

        match event {
            InputEvent::Keyboard { event } => self.on_keyboard::<I>(event),
            InputEvent::PointerMotion { event } => self.on_pointer_motion_relative::<I>(event),
            InputEvent::PointerMotionAbsolute { event } => {
                self.on_pointer_motion_absolute::<I>(event)
            }
            InputEvent::PointerButton { event } => self.on_pointer_button::<I, _>(event, None),
            InputEvent::PointerAxis { event } => self.on_pointer_axis::<I>(event),
            InputEvent::GestureSwipeBegin { event } => self.on_gesture_swipe_begin::<I>(event),
            InputEvent::GestureSwipeUpdate { event } => self.on_gesture_swipe_update::<I>(event),
            InputEvent::GestureSwipeEnd { event } => self.on_gesture_swipe_end::<I>(event),
            InputEvent::GesturePinchBegin { event } => self.on_gesture_pinch_begin::<I>(event),
            InputEvent::GesturePinchUpdate { event } => self.on_gesture_pinch_update::<I>(event),
            InputEvent::GesturePinchEnd { event } => self.on_gesture_pinch_end::<I>(event),
            InputEvent::GestureHoldBegin { event } => self.on_gesture_hold_begin::<I>(event),
            InputEvent::GestureHoldEnd { event } => self.on_gesture_hold_end::<I>(event),
            InputEvent::TouchDown { event } => self.on_touch_down::<I>(event),
            InputEvent::TouchMotion { event } => self.on_touch_motion::<I>(event),
            InputEvent::TouchUp { event } => self.on_touch_up::<I>(event),
            InputEvent::TouchCancel { event } => self.on_touch_cancel::<I>(event),
            InputEvent::TouchFrame { event } => self.on_touch_frame::<I>(event),
            InputEvent::TabletToolAxis { event } => self.on_tablet_tool_axis::<I>(event),
            InputEvent::TabletToolProximity { event } => self.on_tablet_tool_proximity::<I>(event),
            InputEvent::TabletToolTip { event } => self.on_tablet_tool_tip::<I>(event),
            InputEvent::TabletToolButton { event } => self.on_tablet_tool_button::<I>(event),
            _ => {}
        }
    }
}
