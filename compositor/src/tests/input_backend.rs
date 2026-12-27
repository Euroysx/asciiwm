use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use asciiwm::canvas::{CanvasPos, canvas_to_screen};
use smithay::backend::input::{
    AbsolutePositionEvent, Axis, AxisRelativeDirection, AxisSource, ButtonState, Device,
    DeviceCapability, Event, GestureBeginEvent, GestureEndEvent, GesturePinchBeginEvent,
    GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
    GestureSwipeUpdateEvent, InputBackend, InputEvent, InputTime, KeyState, KeyboardKeyEvent,
    Keycode, PointerAxisEvent, PointerButtonEvent, PointerMotionAbsoluteEvent, PointerMotionEvent,
    ProximityState, TabletToolAxisEvent, TabletToolButtonEvent, TabletToolCapabilities,
    TabletToolDescriptor, TabletToolEvent, TabletToolProximityEvent, TabletToolTipEvent,
    TabletToolTipState, TabletToolType, TouchCancelEvent, TouchDownEvent, TouchEvent,
    TouchMotionEvent, TouchSlot, TouchUpEvent, UnusedEvent,
};
use smithay::utils::{Logical, Point};

use super::Fixture;

pub struct FakeInput;

fn next_time() -> u32 {
    static CLOCK: AtomicU32 = AtomicU32::new(1);
    CLOCK.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, PartialEq, Eq)]
pub struct FakeDevice {
    name: String,
    capabilities: Vec<DeviceCapability>,
}

impl FakeDevice {
    fn new(name: &str, capabilities: &[DeviceCapability]) -> Self {
        Self {
            name: name.to_string(),
            capabilities: capabilities.to_vec(),
        }
    }

    pub fn mouse() -> Self {
        Self::new("fake-mouse", &[DeviceCapability::Pointer])
    }

    pub fn touchpad() -> Self {
        Self::new(
            "fake-touchpad",
            &[DeviceCapability::Pointer, DeviceCapability::Gesture],
        )
    }

    pub fn touchscreen() -> Self {
        Self::touchscreen_named("fake-touchscreen")
    }

    pub fn touchscreen_named(name: &str) -> Self {
        Self::new(name, &[DeviceCapability::Touch])
    }

    pub fn keyboard() -> Self {
        Self::new("fake-keyboard", &[DeviceCapability::Keyboard])
    }

    pub fn tablet() -> Self {
        Self::new("fake-tablet", &[DeviceCapability::TabletTool])
    }
}

impl Hash for FakeDevice {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl Device for FakeDevice {
    fn id(&self) -> String {
        self.name.clone()
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn has_capability(&self, capability: DeviceCapability) -> bool {
        self.capabilities.contains(&capability)
    }

    fn usb_id(&self) -> Option<(u32, u32)> {
        None
    }

    fn syspath(&self) -> Option<PathBuf> {
        None
    }
}

macro_rules! impl_event {
    ($($ty:ty),+ $(,)?) => {$(
        impl Event<FakeInput> for $ty {
            fn time(&self) -> InputTime {
                InputTime::from_millis(self.time)
            }

            fn device(&self) -> FakeDevice {
                self.device.clone()
            }
        }
    )+};
}

macro_rules! impl_absolute_position {
    ($($ty:ty),+ $(,)?) => {$(
        impl AbsolutePositionEvent<FakeInput> for $ty {
            fn x(&self) -> f64 {
                self.screen.x
            }

            fn y(&self) -> f64 {
                self.screen.y
            }

            fn x_transformed(&self, _width: i32) -> f64 {
                self.screen.x
            }

            fn y_transformed(&self, _height: i32) -> f64 {
                self.screen.y
            }
        }
    )+};
}

pub struct FakeKeyEvent {
    device: FakeDevice,
    keycode: u32,
    state: KeyState,
    time: u32,
}

impl KeyboardKeyEvent<FakeInput> for FakeKeyEvent {
    fn key_code(&self) -> Keycode {
        (self.keycode + 8).into()
    }

    fn state(&self) -> KeyState {
        self.state
    }

    fn count(&self) -> u32 {
        1
    }
}

pub struct FakeButtonEvent {
    device: FakeDevice,
    button: u32,
    state: ButtonState,
    time: u32,
}

impl PointerButtonEvent<FakeInput> for FakeButtonEvent {
    fn button_code(&self) -> u32 {
        self.button
    }

    fn state(&self) -> ButtonState {
        self.state
    }
}

pub struct FakeAbsoluteEvent {
    device: FakeDevice,
    screen: Point<f64, Logical>,
    time: u32,
}

impl PointerMotionAbsoluteEvent<FakeInput> for FakeAbsoluteEvent {}

pub struct FakeRelativeEvent {
    device: FakeDevice,
    delta: Point<f64, Logical>,
    time: u32,
}

impl PointerMotionEvent<FakeInput> for FakeRelativeEvent {
    fn delta_x(&self) -> f64 {
        self.delta.x
    }

    fn delta_y(&self) -> f64 {
        self.delta.y
    }

    fn delta_x_unaccel(&self) -> f64 {
        self.delta.x
    }

    fn delta_y_unaccel(&self) -> f64 {
        self.delta.y
    }
}

pub struct FakeAxisEvent {
    device: FakeDevice,
    source: AxisSource,
    amount: (Option<f64>, Option<f64>),
    v120: Option<f64>,
    time: u32,
}

impl PointerAxisEvent<FakeInput> for FakeAxisEvent {
    fn amount(&self, axis: Axis) -> Option<f64> {
        match axis {
            Axis::Horizontal => self.amount.0,
            _ => self.amount.1,
        }
    }

    fn amount_v120(&self, axis: Axis) -> Option<f64> {
        self.v120.filter(|_| axis == Axis::Vertical)
    }

    fn source(&self) -> AxisSource {
        self.source
    }

    fn relative_direction(&self, _axis: Axis) -> AxisRelativeDirection {
        AxisRelativeDirection::Identical
    }
}

pub struct FakeTouchDownEvent {
    device: FakeDevice,
    screen: Point<f64, Logical>,
    slot: TouchSlot,
    time: u32,
}

impl TouchEvent<FakeInput> for FakeTouchDownEvent {
    fn slot(&self) -> TouchSlot {
        self.slot
    }
}

impl TouchDownEvent<FakeInput> for FakeTouchDownEvent {}

pub struct FakeTouchMotionEvent {
    device: FakeDevice,
    screen: Point<f64, Logical>,
    slot: TouchSlot,
    time: u32,
}

impl TouchEvent<FakeInput> for FakeTouchMotionEvent {
    fn slot(&self) -> TouchSlot {
        self.slot
    }
}

impl TouchMotionEvent<FakeInput> for FakeTouchMotionEvent {}

pub struct FakeTouchUpEvent {
    device: FakeDevice,
    slot: TouchSlot,
    time: u32,
}

impl TouchEvent<FakeInput> for FakeTouchUpEvent {
    fn slot(&self) -> TouchSlot {
        self.slot
    }
}

impl TouchUpEvent<FakeInput> for FakeTouchUpEvent {}

pub struct FakeTouchCancelEvent {
    device: FakeDevice,
    slot: TouchSlot,
    time: u32,
}

impl TouchEvent<FakeInput> for FakeTouchCancelEvent {
    fn slot(&self) -> TouchSlot {
        self.slot
    }
}

impl TouchCancelEvent<FakeInput> for FakeTouchCancelEvent {}

pub struct FakeSwipeBeginEvent {
    device: FakeDevice,
    fingers: u32,
    time: u32,
}

impl GestureBeginEvent<FakeInput> for FakeSwipeBeginEvent {
    fn fingers(&self) -> u32 {
        self.fingers
    }
}

impl GestureSwipeBeginEvent<FakeInput> for FakeSwipeBeginEvent {}

pub struct FakeSwipeUpdateEvent {
    device: FakeDevice,
    delta: Point<f64, Logical>,
    time: u32,
}

impl GestureSwipeUpdateEvent<FakeInput> for FakeSwipeUpdateEvent {
    fn delta_x(&self) -> f64 {
        self.delta.x
    }

    fn delta_y(&self) -> f64 {
        self.delta.y
    }
}

pub struct FakeSwipeEndEvent {
    device: FakeDevice,
    cancelled: bool,
    time: u32,
}

impl GestureEndEvent<FakeInput> for FakeSwipeEndEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}

impl GestureSwipeEndEvent<FakeInput> for FakeSwipeEndEvent {}

pub struct FakePinchBeginEvent {
    device: FakeDevice,
    fingers: u32,
    time: u32,
}

impl GestureBeginEvent<FakeInput> for FakePinchBeginEvent {
    fn fingers(&self) -> u32 {
        self.fingers
    }
}

impl GesturePinchBeginEvent<FakeInput> for FakePinchBeginEvent {}

pub struct FakePinchUpdateEvent {
    device: FakeDevice,
    scale: f64,
    time: u32,
}

impl GesturePinchUpdateEvent<FakeInput> for FakePinchUpdateEvent {
    fn delta_x(&self) -> f64 {
        0.0
    }

    fn delta_y(&self) -> f64 {
        0.0
    }

    fn scale(&self) -> f64 {
        self.scale
    }

    fn rotation(&self) -> f64 {
        0.0
    }
}

pub struct FakePinchEndEvent {
    device: FakeDevice,
    time: u32,
}

impl GestureEndEvent<FakeInput> for FakePinchEndEvent {
    fn cancelled(&self) -> bool {
        false
    }
}

impl GesturePinchEndEvent<FakeInput> for FakePinchEndEvent {}

#[derive(Clone, Default)]
pub struct FakeTabletAxes {
    pub pressure: Option<f64>,
    pub distance: Option<f64>,
    pub tilt: Option<(f64, f64)>,
    pub rotation: Option<f64>,
    pub slider: Option<f64>,
    pub wheel: Option<(f64, i32)>,
}

pub fn fake_tool() -> TabletToolDescriptor {
    TabletToolDescriptor {
        tool_type: TabletToolType::Pen,
        hardware_serial: 1,
        hardware_id_wacom: 1,
        capabilities: TabletToolCapabilities::PRESSURE
            | TabletToolCapabilities::DISTANCE
            | TabletToolCapabilities::TILT
            | TabletToolCapabilities::ROTATION
            | TabletToolCapabilities::SLIDER
            | TabletToolCapabilities::WHEEL,
    }
}

macro_rules! impl_tablet_tool_event {
    ($($ty:ty),+ $(,)?) => {$(
        impl TabletToolEvent<FakeInput> for $ty {
            fn tool(&self) -> TabletToolDescriptor {
                self.tool.clone()
            }

            fn delta_x(&self) -> f64 {
                0.0
            }

            fn delta_y(&self) -> f64 {
                0.0
            }

            fn distance(&self) -> f64 {
                self.axes.distance.unwrap_or(0.0)
            }

            fn distance_has_changed(&self) -> bool {
                self.axes.distance.is_some()
            }

            fn pressure(&self) -> f64 {
                self.axes.pressure.unwrap_or(0.0)
            }

            fn pressure_has_changed(&self) -> bool {
                self.axes.pressure.is_some()
            }

            fn slider_position(&self) -> f64 {
                self.axes.slider.unwrap_or(0.0)
            }

            fn slider_has_changed(&self) -> bool {
                self.axes.slider.is_some()
            }

            fn tilt_x(&self) -> f64 {
                self.axes.tilt.map_or(0.0, |(x, _)| x)
            }

            fn tilt_x_has_changed(&self) -> bool {
                self.axes.tilt.is_some()
            }

            fn tilt_y(&self) -> f64 {
                self.axes.tilt.map_or(0.0, |(_, y)| y)
            }

            fn tilt_y_has_changed(&self) -> bool {
                self.axes.tilt.is_some()
            }

            fn rotation(&self) -> f64 {
                self.axes.rotation.unwrap_or(0.0)
            }

            fn rotation_has_changed(&self) -> bool {
                self.axes.rotation.is_some()
            }

            fn wheel_delta(&self) -> f64 {
                self.axes.wheel.map_or(0.0, |(d, _)| d)
            }

            fn wheel_delta_discrete(&self) -> i32 {
                self.axes.wheel.map_or(0, |(_, d)| d)
            }

            fn wheel_has_changed(&self) -> bool {
                self.axes.wheel.is_some()
            }
        }
    )+};
}

pub struct FakeTabletAxisEvent {
    device: FakeDevice,
    screen: Point<f64, Logical>,
    tool: TabletToolDescriptor,
    axes: FakeTabletAxes,
    time: u32,
}

impl TabletToolAxisEvent<FakeInput> for FakeTabletAxisEvent {}

pub struct FakeTabletProximityEvent {
    device: FakeDevice,
    screen: Point<f64, Logical>,
    tool: TabletToolDescriptor,
    axes: FakeTabletAxes,
    state: ProximityState,
    time: u32,
}

impl TabletToolProximityEvent<FakeInput> for FakeTabletProximityEvent {
    fn state(&self) -> ProximityState {
        self.state
    }
}

pub struct FakeTabletTipEvent {
    device: FakeDevice,
    screen: Point<f64, Logical>,
    tool: TabletToolDescriptor,
    axes: FakeTabletAxes,
    tip_state: TabletToolTipState,
    time: u32,
}

impl TabletToolTipEvent<FakeInput> for FakeTabletTipEvent {
    fn tip_state(&self) -> TabletToolTipState {
        self.tip_state
    }
}

pub struct FakeTabletButtonEvent {
    device: FakeDevice,
    screen: Point<f64, Logical>,
    tool: TabletToolDescriptor,
    axes: FakeTabletAxes,
    button: u32,
    button_state: ButtonState,
    time: u32,
}

impl TabletToolButtonEvent<FakeInput> for FakeTabletButtonEvent {
    fn button(&self) -> u32 {
        self.button
    }

    fn seat_button_count(&self) -> u32 {
        1
    }

    fn button_state(&self) -> ButtonState {
        self.button_state
    }
}

impl_tablet_tool_event!(
    FakeTabletAxisEvent,
    FakeTabletProximityEvent,
    FakeTabletTipEvent,
    FakeTabletButtonEvent,
);

impl_event!(
    FakeKeyEvent,
    FakeButtonEvent,
    FakeAbsoluteEvent,
    FakeRelativeEvent,
    FakeAxisEvent,
    FakeTouchDownEvent,
    FakeTouchMotionEvent,
    FakeTouchUpEvent,
    FakeTouchCancelEvent,
    FakeSwipeBeginEvent,
    FakeSwipeUpdateEvent,
    FakeSwipeEndEvent,
    FakePinchBeginEvent,
    FakePinchUpdateEvent,
    FakePinchEndEvent,
    FakeTabletAxisEvent,
    FakeTabletProximityEvent,
    FakeTabletTipEvent,
    FakeTabletButtonEvent,
);
impl_absolute_position!(
    FakeAbsoluteEvent,
    FakeTouchDownEvent,
    FakeTouchMotionEvent,
    FakeTabletAxisEvent,
    FakeTabletProximityEvent,
    FakeTabletTipEvent,
    FakeTabletButtonEvent,
);

impl InputBackend for FakeInput {
    type Device = FakeDevice;
    type KeyboardKeyEvent = FakeKeyEvent;
    type PointerButtonEvent = FakeButtonEvent;
    type PointerMotionAbsoluteEvent = FakeAbsoluteEvent;
    type PointerMotionEvent = FakeRelativeEvent;
    type TouchDownEvent = FakeTouchDownEvent;
    type TouchUpEvent = FakeTouchUpEvent;
    type TouchCancelEvent = FakeTouchCancelEvent;
    type TouchMotionEvent = FakeTouchMotionEvent;
    type PointerAxisEvent = FakeAxisEvent;

    type GestureSwipeBeginEvent = FakeSwipeBeginEvent;
    type GestureSwipeUpdateEvent = FakeSwipeUpdateEvent;
    type GestureSwipeEndEvent = FakeSwipeEndEvent;
    type GesturePinchBeginEvent = FakePinchBeginEvent;
    type GesturePinchUpdateEvent = FakePinchUpdateEvent;
    type GesturePinchEndEvent = FakePinchEndEvent;
    type GestureHoldBeginEvent = UnusedEvent;
    type GestureHoldEndEvent = UnusedEvent;
    type TouchFrameEvent = UnusedEvent;
    type TabletToolAxisEvent = FakeTabletAxisEvent;
    type TabletToolProximityEvent = FakeTabletProximityEvent;
    type TabletToolTipEvent = FakeTabletTipEvent;
    type TabletToolButtonEvent = FakeTabletButtonEvent;
    type SwitchToggleEvent = UnusedEvent;
    type SpecialEvent = UnusedEvent;
}

fn assert_on_viewport(f: &mut Fixture, screen: Point<f64, Logical>) {
    let size = f.state().get_viewport_size();
    debug_assert!(
        (0.0..=f64::from(size.w)).contains(&screen.x)
            && (0.0..=f64::from(size.h)).contains(&screen.y),
        "{screen:?} is off the {size:?} viewport — no device could report it"
    );
}

pub fn screen_of(f: &mut Fixture, canvas: Point<f64, Logical>) -> Point<f64, Logical> {
    let camera = f.state().camera();
    let zoom = f.state().zoom();
    let screen = canvas_to_screen(CanvasPos(canvas), camera, zoom).0;
    assert_on_viewport(f, screen);
    screen
}

pub fn pointer_to_screen(f: &mut Fixture, device: &FakeDevice, screen: Point<f64, Logical>) {
    assert_on_viewport(f, screen);
    f.state()
        .process_input_event::<FakeInput>(InputEvent::PointerMotionAbsolute {
            event: FakeAbsoluteEvent {
                device: device.clone(),
                screen,
                time: next_time(),
            },
        });
}

pub fn pointer_to(f: &mut Fixture, device: &FakeDevice, at: Point<f64, Logical>) {
    let screen = screen_of(f, at);
    pointer_to_screen(f, device, screen);
}

pub fn pointer_relative_motion(f: &mut Fixture, device: &FakeDevice, delta: Point<f64, Logical>) {
    pointer_relative_motion_at(f, device, delta, next_time());
}

pub fn pointer_relative_motion_at(
    f: &mut Fixture,
    device: &FakeDevice,
    delta: Point<f64, Logical>,
    time_ms: u32,
) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::PointerMotion {
            event: FakeRelativeEvent {
                device: device.clone(),
                delta,
                time: time_ms,
            },
        });
}

fn key(f: &mut Fixture, keycode: u32, state: KeyState) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::Keyboard {
            event: FakeKeyEvent {
                device: FakeDevice::keyboard(),
                keycode,
                state,
                time: next_time(),
            },
        });
}

pub fn key_press(f: &mut Fixture, keycode: u32) {
    key(f, keycode, KeyState::Pressed);
}

pub fn key_release(f: &mut Fixture, keycode: u32) {
    key(f, keycode, KeyState::Released);
}

pub const KEY_1: u32 = 2;
pub const KEY_2: u32 = 3;
pub const KEY_3: u32 = 4;
pub const KEY_4: u32 = 5;
pub const KEY_MINUS: u32 = 12;
pub const KEY_EQUAL: u32 = 13;
pub const KEY_TAB: u32 = 15;
pub const KEY_Q: u32 = 16;
pub const KEY_W: u32 = 17;
pub const KEY_ENTER: u32 = 28;
pub const KEY_LEFTCTRL: u32 = 29;
pub const KEY_A: u32 = 30;
pub const KEY_D: u32 = 32;
pub const KEY_L: u32 = 38;
pub const KEY_LEFTSHIFT: u32 = 42;
pub const KEY_X: u32 = 45;
pub const KEY_C: u32 = 46;
pub const KEY_M: u32 = 50;
pub const KEY_LEFTALT: u32 = 56;
pub const KEY_UP: u32 = 103;
pub const KEY_LEFT: u32 = 105;
pub const KEY_RIGHT: u32 = 106;
pub const KEY_DOWN: u32 = 108;
pub const KEY_LEFTMETA: u32 = 125;

pub fn combo(f: &mut Fixture, keys: &[u32]) {
    for &key in keys {
        key_press(f, key);
    }
    for &key in keys.iter().rev() {
        key_release(f, key);
    }
}

pub fn button_event(device: &FakeDevice, button: u32, state: ButtonState) -> InputEvent<FakeInput> {
    InputEvent::PointerButton {
        event: FakeButtonEvent {
            device: device.clone(),
            button,
            state,
            time: next_time(),
        },
    }
}

pub fn relative_motion_event(
    device: &FakeDevice,
    delta: Point<f64, Logical>,
) -> InputEvent<FakeInput> {
    InputEvent::PointerMotion {
        event: FakeRelativeEvent {
            device: device.clone(),
            delta,
            time: next_time(),
        },
    }
}

fn button(f: &mut Fixture, device: &FakeDevice, button: u32, state: ButtonState) {
    let event = button_event(device, button, state);
    f.state().process_input_event::<FakeInput>(event);
}

pub fn press(f: &mut Fixture, device: &FakeDevice, button_code: u32) {
    button(f, device, button_code, ButtonState::Pressed);
}

pub fn release(f: &mut Fixture, device: &FakeDevice, button_code: u32) {
    button(f, device, button_code, ButtonState::Released);
}

pub fn click(f: &mut Fixture, device: &FakeDevice, at: Point<f64, Logical>, button_code: u32) {
    pointer_to(f, device, at);
    press(f, device, button_code);
    release(f, device, button_code);
}

fn axis(f: &mut Fixture, device: &FakeDevice, source: AxisSource, amount: f64, v120: Option<f64>) {
    axis_at(f, device, source, (None, Some(amount)), v120, next_time());
}

pub fn axis_at(
    f: &mut Fixture,
    device: &FakeDevice,
    source: AxisSource,
    amount: (Option<f64>, Option<f64>),
    v120: Option<f64>,
    time: u32,
) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::PointerAxis {
            event: FakeAxisEvent {
                device: device.clone(),
                source,
                amount,
                v120,
                time,
            },
        });
}

pub fn wheel_notch_down(f: &mut Fixture, device: &FakeDevice) {
    axis(f, device, AxisSource::Wheel, 15.0, Some(120.0));
}

pub fn trackpad_scroll(f: &mut Fixture, device: &FakeDevice) {
    axis(f, device, AxisSource::Finger, 15.0, None);
}

pub fn trackpad_scroll_axes_at(
    f: &mut Fixture,
    device: &FakeDevice,
    amount: (Option<f64>, Option<f64>),
    time: u32,
) {
    axis_at(f, device, AxisSource::Finger, amount, None, time);
}

pub fn trackpad_scroll_lift_at(f: &mut Fixture, device: &FakeDevice, time: u32) {
    axis_at(f, device, AxisSource::Finger, (None, Some(0.0)), None, time);
}

pub fn touch_down(f: &mut Fixture, at: Point<f64, Logical>, slot: u32) {
    let screen = screen_of(f, at);
    touch_down_screen_at(f, screen, slot, next_time());
}

pub fn touch_motion(f: &mut Fixture, at: Point<f64, Logical>, slot: u32) {
    let screen = screen_of(f, at);
    touch_motion_screen_at(f, screen, slot, next_time());
}

pub fn touch_down_screen_at(f: &mut Fixture, at: Point<f64, Logical>, slot: u32, time_ms: u32) {
    touch_down_screen_from(f, &FakeDevice::touchscreen(), at, slot, time_ms);
}

pub fn touch_down_screen_from(
    f: &mut Fixture,
    device: &FakeDevice,
    at: Point<f64, Logical>,
    slot: u32,
    time_ms: u32,
) {
    assert_on_viewport(f, at);
    f.state()
        .process_input_event::<FakeInput>(InputEvent::TouchDown {
            event: FakeTouchDownEvent {
                device: device.clone(),
                screen: at,
                slot: TouchSlot::from(Some(slot)),
                time: time_ms,
            },
        });
}

pub fn touch_motion_screen_at(f: &mut Fixture, at: Point<f64, Logical>, slot: u32, time_ms: u32) {
    touch_motion_screen_from(f, &FakeDevice::touchscreen(), at, slot, time_ms);
}

pub fn touch_motion_screen_from(
    f: &mut Fixture,
    device: &FakeDevice,
    at: Point<f64, Logical>,
    slot: u32,
    time_ms: u32,
) {
    assert_on_viewport(f, at);
    f.state()
        .process_input_event::<FakeInput>(InputEvent::TouchMotion {
            event: FakeTouchMotionEvent {
                device: device.clone(),
                screen: at,
                slot: TouchSlot::from(Some(slot)),
                time: time_ms,
            },
        });
}

pub fn touch_up_event(slot: u32) -> InputEvent<FakeInput> {
    InputEvent::TouchUp {
        event: FakeTouchUpEvent {
            device: FakeDevice::touchscreen(),
            slot: TouchSlot::from(Some(slot)),
            time: next_time(),
        },
    }
}

pub fn touch_up(f: &mut Fixture, slot: u32) {
    let event = touch_up_event(slot);
    f.state().process_input_event::<FakeInput>(event);
}

pub fn touch_up_from(f: &mut Fixture, device: &FakeDevice, slot: u32) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::TouchUp {
            event: FakeTouchUpEvent {
                device: device.clone(),
                slot: TouchSlot::from(Some(slot)),
                time: next_time(),
            },
        });
}

pub fn touch_cancel(f: &mut Fixture) {
    touch_cancel_from(f, &FakeDevice::touchscreen(), 0);
}

pub fn touch_cancel_from(f: &mut Fixture, device: &FakeDevice, slot: u32) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::TouchCancel {
            event: FakeTouchCancelEvent {
                device: device.clone(),
                slot: TouchSlot::from(Some(slot)),
                time: next_time(),
            },
        });
}

pub fn tablet_added(f: &mut Fixture, device: &FakeDevice) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::DeviceAdded {
            device: device.clone(),
        });
}

pub fn tablet_removed(f: &mut Fixture, device: &FakeDevice) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::DeviceRemoved {
            device: device.clone(),
        });
}

pub fn pen_proximity_in_screen(f: &mut Fixture, device: &FakeDevice, screen: Point<f64, Logical>) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::TabletToolProximity {
            event: FakeTabletProximityEvent {
                device: device.clone(),
                screen,
                tool: fake_tool(),
                axes: FakeTabletAxes::default(),
                state: ProximityState::In,
                time: next_time(),
            },
        });
}

pub fn pen_proximity_in(f: &mut Fixture, device: &FakeDevice, at: Point<f64, Logical>) {
    let screen = screen_of(f, at);
    pen_proximity_in_screen(f, device, screen);
}

pub fn pen_proximity_out(f: &mut Fixture, device: &FakeDevice) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::TabletToolProximity {
            event: FakeTabletProximityEvent {
                device: device.clone(),
                screen: Point::default(),
                tool: fake_tool(),
                axes: FakeTabletAxes::default(),
                state: ProximityState::Out,
                time: next_time(),
            },
        });
}

pub fn pen_to_screen_with(
    f: &mut Fixture,
    device: &FakeDevice,
    screen: Point<f64, Logical>,
    axes: FakeTabletAxes,
) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::TabletToolAxis {
            event: FakeTabletAxisEvent {
                device: device.clone(),
                screen,
                tool: fake_tool(),
                axes,
                time: next_time(),
            },
        });
}

pub fn pen_to_with(
    f: &mut Fixture,
    device: &FakeDevice,
    at: Point<f64, Logical>,
    axes: FakeTabletAxes,
) {
    let screen = screen_of(f, at);
    pen_to_screen_with(f, device, screen, axes);
}

pub fn pen_to(f: &mut Fixture, device: &FakeDevice, at: Point<f64, Logical>) {
    pen_to_with(f, device, at, FakeTabletAxes::default());
}

fn tip(f: &mut Fixture, device: &FakeDevice, tip_state: TabletToolTipState) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::TabletToolTip {
            event: FakeTabletTipEvent {
                device: device.clone(),
                screen: Point::default(),
                tool: fake_tool(),
                axes: FakeTabletAxes::default(),
                tip_state,
                time: next_time(),
            },
        });
}

pub fn trackpad_swipe(f: &mut Fixture, fingers: u32, delta: Point<f64, Logical>, steps: u32) {
    swipe(f, fingers, delta, steps, false);
}

pub fn trackpad_swipe_cancelled(
    f: &mut Fixture,
    fingers: u32,
    delta: Point<f64, Logical>,
    steps: u32,
) {
    swipe(f, fingers, delta, steps, true);
}

fn swipe(f: &mut Fixture, fingers: u32, delta: Point<f64, Logical>, steps: u32, cancelled: bool) {
    let device = FakeDevice::touchpad();
    f.state()
        .process_input_event::<FakeInput>(InputEvent::GestureSwipeBegin {
            event: FakeSwipeBeginEvent {
                device: device.clone(),
                fingers,
                time: next_time(),
            },
        });
    for _ in 0..steps {
        f.state()
            .process_input_event::<FakeInput>(InputEvent::GestureSwipeUpdate {
                event: FakeSwipeUpdateEvent {
                    device: device.clone(),
                    delta: delta.downscale(f64::from(steps)),
                    time: next_time(),
                },
            });
    }
    f.state()
        .process_input_event::<FakeInput>(InputEvent::GestureSwipeEnd {
            event: FakeSwipeEndEvent {
                device,
                cancelled,
                time: next_time(),
            },
        });
}

pub fn trackpad_pinch_begin(f: &mut Fixture, fingers: u32) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::GesturePinchBegin {
            event: FakePinchBeginEvent {
                device: FakeDevice::touchpad(),
                fingers,
                time: next_time(),
            },
        });
}

pub fn trackpad_pinch_update(f: &mut Fixture, scale: f64) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::GesturePinchUpdate {
            event: FakePinchUpdateEvent {
                device: FakeDevice::touchpad(),
                scale,
                time: next_time(),
            },
        });
}

pub fn trackpad_pinch_end(f: &mut Fixture) {
    f.state()
        .process_input_event::<FakeInput>(InputEvent::GesturePinchEnd {
            event: FakePinchEndEvent {
                device: FakeDevice::touchpad(),
                time: next_time(),
            },
        });
}

pub fn pen_tip_down(f: &mut Fixture, device: &FakeDevice) {
    tip(f, device, TabletToolTipState::Down);
}

pub fn pen_tip_up(f: &mut Fixture, device: &FakeDevice) {
    tip(f, device, TabletToolTipState::Up);
}
