use std::time::Duration;

use smithay::desktop::Window;
use smithay::output::Output;
use smithay::utils::{Point, SERIAL_COUNTER};
use smithay::wayland::session_lock::SessionLockHandler;

use asciiwm::config::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT};

use crate::grabs::{AdaptivePanGrab, MoveGrab, PanGrab};
use crate::state::{AsciiWm, StageWindow, output_state};

use super::client::ClientId;
use super::input_backend::{
    FakeDevice, key_press, key_release, pen_proximity_in_screen, pointer_relative_motion,
    pointer_relative_motion_at, pointer_to_screen, press, release, tablet_added,
    touch_down_screen_at, touch_motion_screen_at, touch_up, trackpad_scroll_axes_at,
    trackpad_scroll_lift_at, trackpad_swipe, trackpad_swipe_cancelled,
};
use super::{
    Fixture, MAX_TICKS, TICK, config, keyboard_focus, map_window, settle, tick_until_settled,
    window_by_app_id,
};

const KEY_LEFTALT: u32 = 56;
const KEY_LEFTMETA: u32 = 125;

const PAST_MOMENTUM_DEADLINE: Duration = Duration::from_millis(80);

const ON_CANVAS: (f64, f64) = (960.0, 900.0);

const LEFT_STEPS_TO_FOCUS: &str = "[mouse.on-canvas]\n\"left\" = \"adaptive-pan focus 600000\"\n";
const LEFT_STEPS_TO_CENTRE: &str = "[mouse.on-canvas]\n\"left\" = \"adaptive-pan center 600000\"\n";
const LEFT_COASTS: &str = "[mouse.on-canvas]\n\"left\" = \"adaptive-pan center 0\"\n";

fn origin_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
    });
}

fn window_at(f: &mut Fixture, id: ClientId, app_id: &str, pos: (i32, i32)) -> Window {
    map_window(f, id, app_id, (300, 200));
    let window = window_by_app_id(f, app_id).unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), pos, false);
    window
}

fn focused_middle_of_three(f: &mut Fixture) -> (Window, Window, Window) {
    let id = f.add_client();
    let a = window_at(f, id, "a", (100, 400));
    let b = window_at(f, id, "b", (700, 400));
    let c = window_at(f, id, "c", (1300, 400));
    origin_view(f);
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&b, serial);
    (a, b, c)
}

fn grab_is<G: smithay::input::pointer::PointerGrab<AsciiWm>>(f: &mut Fixture) -> bool {
    f.state()
        .seat
        .get_pointer()
        .unwrap()
        .with_grab(|_, g| g.is::<G>())
        .unwrap_or(false)
}

fn panning(output: &Output) -> bool {
    output_state(output).panning
}

fn coasting(output: &Output) -> bool {
    output_state(output).momentum.coasting
}

fn comes_to_rest(f: &mut Fixture, output: &Output) -> bool {
    for _ in 0..MAX_TICKS {
        if !f.state().output_has_active_animations(output) {
            return true;
        }
        f.state().tick_viewports(TICK);
    }
    false
}

fn trackpad_fling(f: &mut Fixture) {
    let touchpad = FakeDevice::touchpad();
    for time in [20_000, 20_004, 20_008] {
        trackpad_scroll_axes_at(f, &touchpad, (None, Some(30.0)), time);
    }
    trackpad_scroll_lift_at(f, &touchpad, 20_012);
}

fn assert_centred_on_a(f: &mut Fixture) {
    settle(f);
    let centre = f.state().viewport_center_canvas();
    assert!(
        (centre.x - 250.0).abs() < 1.0 && (centre.y - 500.0).abs() < 1.0,
        "a is centred: the view's centre is {centre:?}"
    );
}

#[test]
fn a_quick_drag_steps_in_the_pan_sense() {
    let mut f = Fixture::with_config(config(LEFT_STEPS_TO_FOCUS));
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let (a, _b, _c) = focused_middle_of_three(&mut f);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, ON_CANVAS.into());

    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion(&mut f, &mouse, Point::from((40.0, 0.0)));
    release(&mut f, &mouse, BTN_LEFT);
    f.pump(1);

    assert_eq!(
        f.state().focused_window(),
        Some(a),
        "a drag right looks left"
    );
}

#[test]
fn a_slow_drag_coasts_as_a_pan_does() {
    let mut f = Fixture::with_config(config(LEFT_COASTS));
    let output = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, ON_CANVAS.into());

    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 1_000);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 1_010);
    release(&mut f, &mouse, BTN_LEFT);

    assert!(!panning(&output), "the release lifted the hold");
    let released_at = f.state().camera();
    assert!(comes_to_rest(&mut f, &output), "the fling comes to rest");
    assert_ne!(
        f.state().camera(),
        released_at,
        "after coasting the camera on"
    );
}

#[test]
fn a_click_on_empty_canvas_unfocuses_as_a_pan_click_does() {
    for threshold in [0, 600_000] {
        let mut f = Fixture::with_config(config(&format!(
            "[mouse.on-canvas]\n\"left\" = \"adaptive-pan center {threshold}\"\n"
        )));
        f.add_output(1, (1920, 1080));
        f.skip_baseline_check();
        focused_middle_of_three(&mut f);
        let mouse = FakeDevice::mouse();
        pointer_to_screen(&mut f, &mouse, ON_CANVAS.into());
        assert!(
            keyboard_focus(&mut f).is_some(),
            "precondition: b holds the keyboard"
        );

        press(&mut f, &mouse, BTN_LEFT);
        release(&mut f, &mouse, BTN_LEFT);
        f.pump(1);

        assert_eq!(keyboard_focus(&mut f), None, "threshold {threshold}");
    }
}

#[test]
fn a_quick_drag_released_over_fullscreen_leaves_it_and_centres_the_nearest_window() {
    let mut f = Fixture::with_config(config(LEFT_STEPS_TO_CENTRE));
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let (a, b, _c) = focused_middle_of_three(&mut f);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, ON_CANVAS.into());

    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion(&mut f, &mouse, Point::from((40.5, 0.0)));
    f.state().enter_fullscreen(&b, Some(output));
    release(&mut f, &mouse, BTN_LEFT);
    f.pump(1);

    assert!(!f.state().is_fullscreen(), "the step left fullscreen");
    assert_eq!(
        f.state().focused_window(),
        Some(a),
        "a drag right looks left"
    );
    assert_centred_on_a(&mut f);
}

#[test]
fn a_quick_touch_drag_lifted_over_fullscreen_leaves_it_and_centres_the_nearest_window() {
    let mut f = Fixture::with_config(config(
        "[touch.on-canvas]\n\"1-finger-swipe\" = \"adaptive-pan center 600000\"\n",
    ));
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let (a, b, _c) = focused_middle_of_three(&mut f);
    pointer_to_screen(&mut f, &FakeDevice::mouse(), ON_CANVAS.into());

    touch_down_screen_at(&mut f, ON_CANVAS.into(), 0, 1_000);
    touch_motion_screen_at(&mut f, Point::from((1010.0, 900.0)), 0, 1_010);
    touch_motion_screen_at(&mut f, Point::from((1060.5, 900.0)), 0, 1_020);
    f.state().enter_fullscreen(&b, Some(output));
    touch_up(&mut f, 0);
    f.pump(1);

    assert!(!f.state().is_fullscreen(), "the step left fullscreen");
    assert_eq!(
        f.state().focused_window(),
        Some(a),
        "a drag right looks left"
    );
    assert_centred_on_a(&mut f);
}

#[test]
fn a_quick_touch_drag_too_short_to_step_does_not_coast_after_the_lift() {
    let mut f = Fixture::with_config(config(
        "[touch.on-canvas]\n\"1-finger-swipe\" = \"adaptive-pan center 600000\"\n",
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    touch_down_screen_at(&mut f, ON_CANVAS.into(), 0, 1_000);
    touch_motion_screen_at(&mut f, Point::from((1010.0, 900.0)), 0, 1_010);
    touch_motion_screen_at(&mut f, Point::from((1012.0, 900.0)), 0, 1_020);
    touch_motion_screen_at(&mut f, Point::from((1014.0, 900.0)), 0, 1_030);
    touch_up(&mut f, 0);
    let lifted_at = f.state().camera();
    assert_ne!(
        lifted_at,
        Point::from((0.0, 0.0)),
        "precondition: the finger panned"
    );
    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);
    for _ in 0..10 {
        f.state().tick_viewports(TICK);
    }

    assert_eq!(f.state().camera(), lifted_at, "the view stays put");
}

#[test]
fn a_fling_after_an_adaptive_drag_a_window_move_took_over_coasts_and_comes_to_rest() {
    let mut f = Fixture::with_config(config(
        "[mouse.anywhere]\n\"mod+right\" = \"adaptive-pan center 0\"\n",
    ));
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    focused_middle_of_three(&mut f);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, Point::from((850.0, 500.0)));

    key_press(&mut f, KEY_LEFTMETA);
    press(&mut f, &mouse, BTN_RIGHT);
    key_release(&mut f, KEY_LEFTMETA);
    assert!(
        grab_is::<AdaptivePanGrab>(&mut f),
        "precondition: mod+right started the adaptive drag"
    );
    key_press(&mut f, KEY_LEFTALT);
    press(&mut f, &mouse, BTN_LEFT);
    assert!(
        grab_is::<MoveGrab>(&mut f),
        "precondition: alt+left took the grab over with a window move"
    );
    release(&mut f, &mouse, BTN_LEFT);
    key_release(&mut f, KEY_LEFTALT);
    release(&mut f, &mouse, BTN_RIGHT);
    assert!(!panning(&output), "the takeover lifted the hold");
    tick_until_settled(&mut f);

    pointer_to_screen(&mut f, &mouse, ON_CANVAS.into());
    trackpad_fling(&mut f);
    let lifted_at = f.state().camera();
    assert!(comes_to_rest(&mut f, &output), "the fling comes to rest");
    assert_ne!(
        f.state().camera(),
        lifted_at,
        "after coasting the camera on"
    );
}

const TABLET_ON_SECOND_OUTPUT: &str = r#"
[input.tablet]
map_to_output = "HEADLESS-2"

[mouse.on-canvas]
"left" = "adaptive-pan center 0"
"#;

#[test]
fn an_adaptive_drag_released_after_a_pen_made_another_output_active_flings_where_it_panned() {
    let mut f = Fixture::with_config(config(TABLET_ON_SECOND_OUTPUT));
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    origin_view(&mut f);
    let pen = FakeDevice::tablet();
    tablet_added(&mut f, &pen);

    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, Point::from((600.0, 450.0)));
    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 1_000);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 1_010);
    pen_proximity_in_screen(&mut f, &pen, Point::from((640.0, 360.0)));
    assert_eq!(
        f.state().active_output(),
        Some(out2),
        "precondition: the pen made its own output the active one"
    );
    release(&mut f, &mouse, BTN_LEFT);

    assert!(!panning(&out1), "the release lifted the drag's own hold");
    let released_at = output_state(&out1).camera;
    assert!(comes_to_rest(&mut f, &out1), "the fling comes to rest");
    assert_ne!(
        output_state(&out1).camera,
        released_at,
        "after coasting the panned camera on"
    );
}

#[test]
fn a_quick_drag_released_after_a_pen_made_another_output_active_steps_where_it_panned() {
    let mut f = Fixture::with_config(config(
        "[input.tablet]\nmap_to_output = \"HEADLESS-2\"\n\n\
         [mouse.on-canvas]\n\"left\" = \"adaptive-pan center 600000\"\n",
    ));
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    f.skip_baseline_check();
    focused_middle_of_three(&mut f);
    tick_until_settled(&mut f);
    for output in [&out1, &out2] {
        let mut os = output_state(output);
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
    }
    let pen = FakeDevice::tablet();
    tablet_added(&mut f, &pen);

    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, Point::from((600.0, 450.0)));
    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion(&mut f, &mouse, Point::from((40.0, 0.0)));
    pen_proximity_in_screen(&mut f, &pen, Point::from((640.0, 360.0)));
    assert_eq!(
        f.state().active_output(),
        Some(out2.clone()),
        "precondition: the pen made its own output the active one"
    );
    release(&mut f, &mouse, BTN_LEFT);
    f.pump(1);

    assert!(comes_to_rest(&mut f, &out1), "the step comes to rest");
    assert!(comes_to_rest(&mut f, &out2), "nothing runs on for ever");
    let centre = {
        let os = output_state(&out1);
        os.camera + Point::from((960.0 / os.zoom, 540.0 / os.zoom))
    };
    assert!(
        (centre.x - 250.0).abs() < 1.0 && (centre.y - 500.0).abs() < 1.0,
        "the drag's output centres a: its view's centre is {centre:?}"
    );
    assert_eq!(
        output_state(&out2).camera,
        Point::from((0.0, 0.0)),
        "the pen's output keeps its view"
    );
}

#[test]
fn an_adaptive_drag_taking_over_from_a_pan_still_holds_the_camera() {
    let mut f = Fixture::with_config(config(
        "[mouse.on-canvas]\n\"middle\" = \"adaptive-pan center 0\"\n",
    ));
    let output = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, Point::from((600.0, 450.0)));

    press(&mut f, &mouse, BTN_LEFT);
    assert!(
        grab_is::<PanGrab>(&mut f),
        "precondition: the left press started a pan"
    );
    press(&mut f, &mouse, BTN_MIDDLE);
    assert!(
        grab_is::<AdaptivePanGrab>(&mut f),
        "precondition: the middle press took over with an adaptive drag"
    );
    assert!(panning(&output), "the adaptive drag holds the camera");

    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 1_000);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 1_010);
    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);
    assert!(
        coasting(&output),
        "precondition: the still hand auto-launched momentum"
    );
    let held_at = f.state().camera();
    for _ in 0..10 {
        f.state().tick_viewports(TICK);
    }
    assert_eq!(
        f.state().camera(),
        held_at,
        "the camera stays under the hand"
    );

    release(&mut f, &mouse, BTN_MIDDLE);
    release(&mut f, &mouse, BTN_LEFT);
}

#[test]
fn a_quick_release_that_barely_moved_leaves_no_coast() {
    let mut f = Fixture::with_config(config(LEFT_STEPS_TO_CENTRE));
    let output = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, ON_CANVAS.into());

    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((2.0, 0.0)), 1_000);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((2.0, 0.0)), 1_010);
    release(&mut f, &mouse, BTN_LEFT);
    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);

    assert!(!panning(&output), "the release lifted the hold");
    let released_at = f.state().camera();
    for _ in 0..10 {
        f.state().tick_viewports(TICK);
    }
    assert_eq!(f.state().camera(), released_at, "the camera stays put");
}

#[test]
fn a_quick_wiggle_back_to_where_it_began_steps_nowhere() {
    let mut f = Fixture::with_config(config(LEFT_STEPS_TO_FOCUS));
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let (_a, b, _c) = focused_middle_of_three(&mut f);
    let id = f.add_client();
    window_at(&mut f, id, "d", (700, 100));
    origin_view(&mut f);
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&b, serial);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, ON_CANVAS.into());

    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((30.0, 0.0)), 1_000);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((-30.0, 0.0)), 1_010);
    release(&mut f, &mouse, BTN_LEFT);
    f.pump(1);
    assert_eq!(f.state().focused_window(), Some(b), "no step");

    let released_at = f.state().camera();
    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);
    for _ in 0..10 {
        f.state().tick_viewports(TICK);
    }
    assert_eq!(f.state().camera(), released_at, "no coast");
}

#[test]
fn a_quick_drag_released_as_the_session_locks_steps_nowhere() {
    let mut f = Fixture::with_config(config(LEFT_STEPS_TO_CENTRE));
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let (_a, b, _c) = focused_middle_of_three(&mut f);
    tick_until_settled(&mut f);
    let locker = f.add_client();
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, ON_CANVAS.into());

    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion(&mut f, &mouse, Point::from((40.0, 0.0)));
    release(&mut f, &mouse, BTN_LEFT);
    f.client(locker).lock_session();
    f.client(locker).flush();
    f.state.server.dispatch_clients();
    assert!(
        f.state().session_lock.is_locked(),
        "precondition: the lock landed before the step's idle callback"
    );
    f.pump(1);

    assert!(
        !f.state().output_has_active_animations(&output),
        "no flight under the lock"
    );
    f.state().unlock();
    f.pump(1);
    assert_eq!(f.state().focused_window(), Some(b), "b keeps the focus");
}

#[test]
fn a_quick_swipe_steps_in_the_pan_sense() {
    let mut f = Fixture::with_config(config(
        "[gestures.anywhere]\n\"3-finger-swipe\" = \"adaptive-pan focus 600000\"\n",
    ));
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let (_a, _b, c) = focused_middle_of_three(&mut f);

    trackpad_swipe(&mut f, 3, Point::from((-300.0, 0.0)), 10);

    assert_eq!(
        f.state().focused_window(),
        Some(c),
        "fingers left look right"
    );
}

#[test]
fn a_slow_swipe_coasts_as_a_pan_swipe_does() {
    let mut f = Fixture::with_config(config(
        "[gestures.anywhere]\n\"3-finger-swipe\" = \"adaptive-pan focus 0\"\n",
    ));
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let (_a, b, _c) = focused_middle_of_three(&mut f);

    trackpad_swipe(&mut f, 3, Point::from((-300.0, 0.0)), 10);

    assert!(coasting(&output), "the lift launched its fling");
    assert_eq!(f.state().focused_window(), Some(b), "and stepped nowhere");
}

#[test]
fn a_quick_swipe_too_short_to_step_does_not_coast_after_the_lift() {
    let mut f = Fixture::with_config(config(
        "[gestures.anywhere]\n\"3-finger-swipe\" = \"adaptive-pan focus 600000\"\n",
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    trackpad_swipe(&mut f, 3, Point::from((-4.0, 0.0)), 2);
    let lifted_at = f.state().camera();
    assert_ne!(
        lifted_at,
        Point::from((0.0, 0.0)),
        "precondition: the swipe panned"
    );
    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);
    for _ in 0..10 {
        f.state().tick_viewports(TICK);
    }

    assert_eq!(f.state().camera(), lifted_at, "the view stays put");
}

#[test]
fn a_cancelled_swipe_ends_as_a_cancelled_pan_swipe_does() {
    let mut f = Fixture::with_config(config(
        "[gestures.anywhere]\n\"3-finger-swipe\" = \"adaptive-pan focus 600000\"\n",
    ));
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let (_a, b, _c) = focused_middle_of_three(&mut f);

    trackpad_swipe_cancelled(&mut f, 3, Point::from((-300.0, 0.0)), 10);

    assert_eq!(f.state().focused_window(), Some(b), "no step");
    assert!(coasting(&output), "the lift launched its fling");
    assert_eq!(
        f.state().gesture_output,
        None,
        "the swipe let go of its output"
    );
}
