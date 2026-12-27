use std::time::Duration;

use asciiwm::config::{BTN_LEFT, BTN_MIDDLE, Config};
use smithay::backend::input::ButtonState;
use smithay::desktop::Window;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Transform};

use crate::input::is_interaction_tail;
use crate::state::StageWindow;

use super::client::ClientId;
use super::client::TouchEvent;
use super::input_backend::{
    FakeDevice, button_event, click, key_press, key_release, pointer_to, pointer_to_screen, press,
    touch_cancel, touch_down, touch_motion, touch_up_event,
};
use super::{
    Fixture, PositionOfI32, config, keyboard_focus, last_configured, map_window, server_surface,
    warnings_during, window_by_app_id,
};

fn center_of(f: &mut Fixture, window: &Window) -> Point<f64, Logical> {
    let pos = f.state().stage.position_of_i32(window).unwrap();
    let size = window.geometry().size;
    Point::from((
        pos.x as f64 + size.w as f64 / 2.0,
        pos.y as f64 + size.h as f64 / 2.0,
    ))
}

fn two_windows(f: &mut Fixture, id: ClientId) -> (Window, Window) {
    map_window(f, id, "first", (400, 300));
    let first = window_by_app_id(f, "first").unwrap();
    f.state()
        .map_window(StageWindow::Client(first.clone()), (0, 0), false);

    map_window(f, id, "second", (400, 300));
    let second = window_by_app_id(f, "second").unwrap();
    f.state()
        .map_window(StageWindow::Client(second.clone()), (1000, 0), false);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&second, serial);
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
    });
    (first, second)
}

#[test]
fn click_focuses_the_window_under_the_pointer() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (first, second) = two_windows(&mut f, id);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&second)),
        "the second window holds focus before the click"
    );

    let target = center_of(&mut f, &first);
    click(&mut f, &FakeDevice::mouse(), target, BTN_LEFT);
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&first)),
        "a click on a window focuses it"
    );
}

#[test]
fn touchpad_middle_press_is_buffered() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (first, second) = two_windows(&mut f, id);

    let target = center_of(&mut f, &first);
    let touchpad = FakeDevice::touchpad();
    pointer_to(&mut f, &touchpad, target);
    press(&mut f, &touchpad, BTN_MIDDLE);

    assert!(
        f.state().pending_middle_click.is_some(),
        "a gesture-capable device's middle click waits for a possible swipe"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&second)),
        "the buffered press must not have been dispatched yet"
    );
}

#[test]
fn mouse_middle_press_is_never_buffered() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (first, second) = two_windows(&mut f, id);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&second)),
        "the second window holds focus before the click"
    );

    let target = center_of(&mut f, &first);
    click(&mut f, &FakeDevice::mouse(), target, BTN_MIDDLE);
    f.double_roundtrip(id);

    assert!(
        f.state().pending_middle_click.is_none(),
        "a device without gesture capability must never have its click delayed"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&first)),
        "the press went straight through to the normal dispatch"
    );
}

#[test]
fn touch_down_focuses_the_window_under_the_finger() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (first, second) = two_windows(&mut f, id);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&second)),
        "the second window holds focus before the touch"
    );

    let target = center_of(&mut f, &first);
    touch_down(&mut f, target, 0);
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&first)),
        "a touch on a window focuses it"
    );
}

#[test]
fn a_hardware_touch_cancel_and_the_frame_behind_it_log_no_warning() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (first, _second) = two_windows(&mut f, id);
    let target = center_of(&mut f, &first);

    touch_down(&mut f, target, 0);
    std::thread::sleep(Duration::from_millis(80));
    f.pump(5);
    f.roundtrip(id);
    assert!(
        f.client(id).state.touch_events.contains(&TouchEvent::Down),
        "precondition: the finger reached the window"
    );

    let warnings = warnings_during(|| {
        touch_motion(&mut f, target + Point::from((10.0, 10.0)), 0);
        f.roundtrip(id);
        touch_cancel(&mut f);
        f.state().frame_touch_if_owed();
        f.roundtrip(id);
    });

    assert!(
        f.client(id)
            .state
            .touch_events
            .contains(&TouchEvent::Cancel),
        "the unframed motion is what the cancel revokes"
    );
    assert!(
        !warnings.contains("without prior events"),
        "the cancel and the frame behind it must each find work to do: {warnings}"
    );
}

#[test]
fn absolute_motion_maps_screen_through_camera_and_zoom() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.state().with_output_state(|os| {
        os.camera = Point::from((300.0, -200.0));
        os.camera_target = None;
        os.zoom = 2.0;
        os.zoom_target = None;
    });

    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((640.0, 360.0)));

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        Point::from((620.0, -20.0)),
        "the pointer sits where the camera and zoom put the reported position"
    );
}

#[test]
fn a_flipped_panel_mirrors_absolute_input_vertically() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    output.change_current_state(None, Some(Transform::Flipped180), None, None);
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
    });

    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((100.0, 200.0)));

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        Point::from((100.0, 880.0)),
        "a rotated panel's transform must mirror the reported position"
    );
}

#[test]
fn a_render_only_transform_leaves_absolute_input_unrotated() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    output.change_current_state(None, Some(Transform::Flipped180), None, None);
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
    });
    crate::state::output_state(&output).render_only_transform = true;

    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((100.0, 200.0)));

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        Point::from((100.0, 200.0)),
        "a render-only transform must not be read as a rotation of absolute input"
    );
}

#[test]
fn a_release_is_not_a_reason_to_wake_a_dark_panel() {
    let mouse = FakeDevice::mouse();

    assert!(
        !is_interaction_tail(&button_event(&mouse, BTN_LEFT, ButtonState::Pressed)),
        "a press is the input that should wake a dark panel"
    );
    assert!(
        is_interaction_tail(&button_event(&mouse, BTN_LEFT, ButtonState::Released)),
        "a button coming back up must not undo what its press did"
    );
    assert!(
        is_interaction_tail(&touch_up_event(0)),
        "a finger lifting must not undo what its landing did"
    );
}

const KEY_Z: u32 = 44;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTALT: u32 = 56;
const KEY_F1: u32 = 59;

fn held_grow_config() -> Config {
    config(
        r#"
        [input.keyboard]
        repeat_delay = 0
        repeat_rate = 100
        [keybindings]
        "z" = "grow-window right"
    "#,
    )
}

fn repeat_tick(f: &mut Fixture) {
    std::thread::sleep(Duration::from_millis(15));
    f.state().apply_key_repeat();
}

#[test]
fn releasing_the_key_ends_a_repeated_action() {
    let mut f = Fixture::with_config(held_grow_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));

    key_press(&mut f, KEY_Z);
    repeat_tick(&mut f);
    assert_eq!(
        last_configured(&mut f, id, &surface),
        (440, 300),
        "the press grows once and the held key grows again"
    );

    key_release(&mut f, KEY_Z);
    repeat_tick(&mut f);

    assert_eq!(last_configured(&mut f, id, &surface), (440, 300));
}

#[test]
fn a_vt_switch_ends_a_repeated_action() {
    let mut f = Fixture::with_config(held_grow_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));

    key_press(&mut f, KEY_Z);
    repeat_tick(&mut f);
    assert_eq!(last_configured(&mut f, id, &surface), (440, 300));

    key_press(&mut f, KEY_LEFTCTRL);
    key_press(&mut f, KEY_LEFTALT);
    key_press(&mut f, KEY_F1);
    repeat_tick(&mut f);
    repeat_tick(&mut f);

    assert_eq!(
        last_configured(&mut f, id, &surface),
        (440, 300),
        "the held action must not keep firing on the VT we left"
    );
}
