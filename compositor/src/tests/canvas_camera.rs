use std::collections::HashMap;

use smithay::backend::input::AxisSource;
use smithay::desktop::Window;
use smithay::output::Output;
use smithay::utils::{Logical, Point};

use asciiwm::canvas::{CanvasPos, canvas_to_screen};
use asciiwm::config::{Action, BTN_LEFT, BTN_MIDDLE};

use super::input_backend::{
    FakeDevice, axis_at, key_press, key_release, pointer_relative_motion_at, pointer_to_screen,
    press, release, touch_down_screen_at, touch_motion_screen_at, touch_up, trackpad_pinch_begin,
    trackpad_pinch_end, trackpad_pinch_update, trackpad_scroll_axes_at, trackpad_scroll_lift_at,
    trackpad_swipe,
};
use super::{
    Fixture, MAX_TICKS, TICK, adopt_last_configure, config, map_top_panel, map_window, park_view,
    settle, tick_until_settled, window_by_app_id,
};
use crate::ipc::dispatch;
use crate::ipc::protocol::{Request, WindowSelector};
use crate::state::{CameraSeed, StageWindow, output_state};

const CANVAS: &str = "[canvas]\nsize = [4000, 3000]\n";
const LEFT: f64 = -2000.0;
const RIGHT: f64 = 2000.0;
const TOP: f64 = -1500.0;
const BOTTOM: f64 = 1500.0;

fn fixture(extra: &str) -> (Fixture, Output) {
    let mut f = Fixture::with_config(config(&format!("{CANVAS}{extra}")));
    let output = f.add_output(1, (1920, 1080));
    centre_on(&mut f, (0.0, 0.0), 1.0);
    (f, output)
}

fn centre_on(f: &mut Fixture, at: (f64, f64), zoom: f64) {
    let u = f.state().usable_center_screen();
    park_view(f, Point::from((at.0 - u.x / zoom, at.1 - u.y / zoom)), zoom);
    f.state().update_output_from_camera();
}

fn centre(f: &mut Fixture) -> Point<f64, Logical> {
    f.state().viewport_center_canvas()
}

fn assert_near(got: Point<f64, Logical>, want: (f64, f64), why: &str) {
    assert!(
        (got.x - want.0).abs() < 1e-6 && (got.y - want.1).abs() < 1e-6,
        "{why}: {got:?}, wanted {want:?}"
    );
}

fn pointer_screen(f: &mut Fixture) -> Point<f64, Logical> {
    let pos = f.state().seat.get_pointer().unwrap().current_location();
    canvas_to_screen(CanvasPos(pos), f.state().camera(), f.state().zoom()).0
}

fn come_to_rest(f: &mut Fixture, output: &Output) {
    for _ in 0..MAX_TICKS {
        if !f.state().output_has_active_animations(output) {
            return;
        }
        f.state().tick_viewports(TICK);
    }
    panic!("the view did not come to rest");
}

const SWIPES: [((f64, f64), (f64, f64)); 4] = [
    ((6000.0, 0.0), (LEFT, 0.0)),
    ((-6000.0, 0.0), (RIGHT, 0.0)),
    ((0.0, 6000.0), (0.0, TOP)),
    ((0.0, -6000.0), (0.0, BOTTOM)),
];

#[test]
fn a_swipe_stops_with_the_centre_on_each_edge_and_the_cursor_keeps_its_screen_spot() {
    for (fingers, wall) in SWIPES {
        let (mut f, output) = fixture("");
        pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((700.0, 400.0)));

        trackpad_swipe(&mut f, 3, Point::from(fingers), 60);

        assert_near(centre(&mut f), wall, "the swipe stops on the wall");
        assert_near(
            pointer_screen(&mut f),
            (700.0, 400.0),
            "the cursor moved with the canvas only as far as the canvas went",
        );
        come_to_rest(&mut f, &output);
        assert_near(centre(&mut f), wall, "and its coast stays there");
    }
}

#[test]
fn a_trackpad_scroll_stops_with_the_centre_on_the_wall_and_the_cursor_keeps_its_screen_spot() {
    let (mut f, output) = fixture("");
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((700.0, 400.0)));
    let touchpad = FakeDevice::touchpad();

    for n in 0..40 {
        trackpad_scroll_axes_at(&mut f, &touchpad, (Some(-100.0), None), 1_000 + n * 4);
    }
    trackpad_scroll_lift_at(&mut f, &touchpad, 1_160);

    assert_near(centre(&mut f), (LEFT, 0.0), "the scroll stops on the wall");
    assert_near(pointer_screen(&mut f), (700.0, 400.0), "the cursor");
    come_to_rest(&mut f, &output);
    assert_near(centre(&mut f), (LEFT, 0.0), "and its coast stays there");
}

#[test]
fn a_canvas_drag_stops_with_the_centre_on_the_wall_and_the_cursor_goes_on() {
    let (mut f, output) = fixture("");
    centre_on(&mut f, (-1500.0, 0.0), 1.0);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, Point::from((20.0, 400.0)));

    press(&mut f, &mouse, BTN_LEFT);
    for n in 0..30 {
        pointer_relative_motion_at(&mut f, &mouse, Point::from((60.0, 0.0)), 1_000 + n * 10);
    }
    release(&mut f, &mouse, BTN_LEFT);

    assert_near(centre(&mut f), (LEFT, 0.0), "the drag stops on the wall");
    assert_near(pointer_screen(&mut f), (1820.0, 400.0), "the cursor");
    come_to_rest(&mut f, &output);
    assert_near(centre(&mut f), (LEFT, 0.0), "and its coast stays there");
}

#[test]
fn a_touchscreen_drag_stops_with_the_centre_on_the_wall() {
    let (mut f, output) = fixture("");
    centre_on(&mut f, (-1000.0, 0.0), 1.0);

    touch_down_screen_at(&mut f, Point::from((100.0, 500.0)), 0, 1_000);
    for n in 1..=34u32 {
        let x = 100.0 + f64::from(n) * 50.0;
        touch_motion_screen_at(&mut f, Point::from((x, 500.0)), 0, 1_000 + n * 10);
    }
    touch_up(&mut f, 0);

    assert_near(centre(&mut f), (LEFT, 0.0), "the drag stops on the wall");
    come_to_rest(&mut f, &output);
    assert_near(centre(&mut f), (LEFT, 0.0), "and its coast stays there");
}

const POINTER_ADAPTIVE: &str = "[mouse.on-canvas]\n\"left\" = \"adaptive-pan center 0\"\n";
const SWIPE_ADAPTIVE: &str =
    "[gestures.anywhere]\n\"3-finger-swipe\" = \"adaptive-pan center 0\"\n";
const TOUCH_ADAPTIVE: &str = "[touch.on-canvas]\n\"1-finger-swipe\" = \"adaptive-pan center 0\"\n";

#[test]
fn an_adaptive_canvas_drag_stops_with_the_centre_on_the_wall() {
    let (mut f, output) = fixture(POINTER_ADAPTIVE);
    centre_on(&mut f, (-1500.0, 0.0), 1.0);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, Point::from((20.0, 400.0)));

    press(&mut f, &mouse, BTN_LEFT);
    for n in 0..30 {
        pointer_relative_motion_at(&mut f, &mouse, Point::from((60.0, 0.0)), 1_000 + n * 10);
    }
    release(&mut f, &mouse, BTN_LEFT);

    assert_near(centre(&mut f), (LEFT, 0.0), "the drag stops on the wall");
    come_to_rest(&mut f, &output);
    assert_near(centre(&mut f), (LEFT, 0.0), "and its coast stays there");
}

#[test]
fn an_adaptive_swipe_stops_with_the_centre_on_each_edge() {
    for (fingers, wall) in SWIPES {
        let (mut f, output) = fixture(SWIPE_ADAPTIVE);

        trackpad_swipe(&mut f, 3, Point::from(fingers), 60);

        assert_near(centre(&mut f), wall, "the swipe stops on the wall");
        come_to_rest(&mut f, &output);
        assert_near(centre(&mut f), wall, "and its coast stays there");
    }
}

#[test]
fn an_adaptive_touchscreen_drag_stops_with_the_centre_on_the_wall() {
    let (mut f, output) = fixture(TOUCH_ADAPTIVE);
    centre_on(&mut f, (-1000.0, 0.0), 1.0);

    touch_down_screen_at(&mut f, Point::from((100.0, 500.0)), 0, 1_000);
    for n in 1..=34u32 {
        let x = 100.0 + f64::from(n) * 50.0;
        touch_motion_screen_at(&mut f, Point::from((x, 500.0)), 0, 1_000 + n * 10);
    }
    touch_up(&mut f, 0);

    assert_near(centre(&mut f), (LEFT, 0.0), "the drag stops on the wall");
    come_to_rest(&mut f, &output);
    assert_near(centre(&mut f), (LEFT, 0.0), "and its coast stays there");
}

#[test]
fn with_a_bar_the_centre_held_on_the_wall_is_the_usable_areas() {
    let (mut f, _output) = fixture("");
    let id = f.add_client();
    map_top_panel(&mut f, id, 100);
    centre_on(&mut f, (0.0, 0.0), 1.0);

    trackpad_swipe(&mut f, 3, Point::from((0.0, 6000.0)), 60);

    assert_near(centre(&mut f), (0.0, TOP), "the usable centre");
    assert!(
        (f.state().camera().y - (TOP - 590.0)).abs() < 1e-6,
        "the camera clears the bar: {:?}",
        f.state().camera()
    );
}

fn fling(f: &mut Fixture, step: (f64, f64), time: u32) {
    let touchpad = FakeDevice::touchpad();
    for n in 0..3 {
        trackpad_scroll_axes_at(f, &touchpad, (Some(step.0), Some(step.1)), time + n * 4);
    }
    trackpad_scroll_lift_at(f, &touchpad, time + 12);
}

fn velocity(output: &Output) -> Point<f64, Logical> {
    output_state(output).momentum.velocity
}

#[test]
fn a_fling_against_a_wall_launches_no_coast() {
    let (mut f, output) = fixture("");
    centre_on(&mut f, (LEFT, 0.0), 1.0);

    fling(&mut f, (-30.0, 0.0), 1_000);

    assert_eq!(velocity(&output), Point::from((0.0, 0.0)), "nothing banked");
    come_to_rest(&mut f, &output);
    assert_near(centre(&mut f), (LEFT, 0.0), "the view");

    fling(&mut f, (30.0, 0.0), 2_000);
    assert!(
        velocity(&output).x > 0.0,
        "precondition: the same fling away from the wall coasts"
    );
}

#[test]
fn a_coast_that_reaches_a_wall_stops_on_that_axis_and_goes_on_along_the_other() {
    for (start, step, vertical) in [
        ((-1800.0, 0.0), (-30.0, 30.0), true),
        ((0.0, -1300.0), (30.0, -30.0), false),
    ] {
        let across = |p: Point<f64, Logical>| if vertical { p.x } else { p.y };
        let along = |p: Point<f64, Logical>| if vertical { p.y } else { p.x };
        let wall = if vertical { LEFT } else { TOP };
        let (mut f, output) = fixture("");
        centre_on(&mut f, start, 1.0);

        fling(&mut f, step, 1_000);
        let lifted = centre(&mut f);
        assert!(
            across(lifted) > wall && across(velocity(&output)) < 0.0,
            "precondition: the fling lifts inside the canvas, coasting at the wall: {lifted:?}"
        );

        f.state().tick_viewports(TICK);
        let at_wall = centre(&mut f);
        assert!(
            (across(at_wall) - wall).abs() < 1e-6,
            "on the wall: {at_wall:?}"
        );
        assert!(along(at_wall) > along(lifted), "and went along it");
        assert_eq!(across(velocity(&output)), 0.0, "the speed into it is spent");

        f.state().tick_viewports(TICK);
        let next = centre(&mut f);
        assert!((across(next) - wall).abs() < 1e-6, "stays on it: {next:?}");
        assert!(along(next) > along(at_wall), "and goes on along it");
    }
}

#[test]
fn a_reload_giving_a_size_stops_a_coast_at_its_next_step() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    centre_on(&mut f, (-1990.0, 0.0), 1.0);
    output_state(&output).momentum.velocity = Point::from((-3000.0, 0.0));
    output_state(&output).momentum.coasting = true;

    f.state().reload_config_from_contents(CANVAS);
    f.state().pending_mode_changes.clear();
    assert_near(centre(&mut f), (-1990.0, 0.0), "the reload moves nothing");

    f.state().tick_viewports(TICK);
    assert_near(centre(&mut f), (LEFT, 0.0), "the coast stops on the wall");
}

const KEY_LEFTMETA: u32 = 125;
const KEY_Z: u32 = 44;

const DRAG_WITH_MOD_MIDDLE: &str = "[mouse.on-window]\n\"mod+middle\" = \"move-window\"\n";

fn drag_into_the_left_edge(f: &mut Fixture, mouse: &FakeDevice) -> Window {
    let id = f.add_client();
    map_window(f, id, "a", (400, 300));
    let window = window_by_app_id(f, "a").unwrap();
    let camera = f.state().camera();
    let at = camera + Point::from((400.0, 300.0));
    f.state().map_window(
        StageWindow::Client(window.clone()),
        (at.x as i32, at.y as i32),
        true,
    );
    key_press(f, KEY_LEFTMETA);
    pointer_to_screen(f, mouse, Point::from((600.0, 450.0)));
    press(f, mouse, BTN_MIDDLE);
    pointer_to_screen(f, mouse, Point::from((50.0, 500.0)));
    window
}

#[test]
fn edge_pan_under_a_dragged_window_stops_with_the_centre_on_the_wall() {
    let (mut f, output) = fixture(DRAG_WITH_MOD_MIDDLE);
    centre_on(&mut f, (-1900.0, 0.0), 1.0);
    let mouse = FakeDevice::mouse();
    drag_into_the_left_edge(&mut f, &mouse);
    assert!(
        { output_state(&output).edge_pan_velocity }.is_some(),
        "precondition: the drag armed edge-pan"
    );

    for _ in 0..100 {
        f.state().tick_viewports(TICK);
        assert!(centre(&mut f).x >= LEFT - 1e-6, "{:?}", centre(&mut f));
    }
    assert_near(
        centre(&mut f),
        (LEFT, 0.0),
        "the edge-pan stops on the wall",
    );
    assert_near(pointer_screen(&mut f), (50.0, 500.0), "the cursor");

    release(&mut f, &mouse, BTN_MIDDLE);
    key_release(&mut f, KEY_LEFTMETA);
}

const CURSOR_PAN: &str = "[navigation.edge_pan]\ncursor_pan = true\ncursor_zone = 200.0\n";

fn cursor_edge_pan_frame(f: &mut Fixture) {
    f.state().refresh_cursor_edge_pan();
    f.state().tick_viewports(TICK);
}

#[test]
fn edge_pan_with_a_bare_cursor_stops_with_the_centre_on_the_wall() {
    let (mut f, _output) = fixture(CURSOR_PAN);
    centre_on(&mut f, (-1950.0, 0.0), 1.0);
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((0.0, 500.0)));

    for _ in 0..100 {
        cursor_edge_pan_frame(&mut f);
        assert!(centre(&mut f).x >= LEFT - 1e-6, "{:?}", centre(&mut f));
    }
    assert_near(
        centre(&mut f),
        (LEFT, 0.0),
        "the edge-pan stops on the wall",
    );
}

#[test]
fn edge_pan_during_a_zoom_flight_reaches_the_wall_and_neither_is_pulled_back_nor_passes_it() {
    let (mut f, _output) = fixture(&format!(
        "{CURSOR_PAN}[keybindings]\n\"z\" = \"zoom-out\"\n"
    ));
    centre_on(&mut f, (-1950.0, 0.0), 1.0);
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((0.0, 500.0)));
    key_press(&mut f, KEY_Z);
    key_release(&mut f, KEY_Z);
    assert!(
        f.state().zoom_target().is_some(),
        "precondition: a zoom flies"
    );

    let mut previous = centre(&mut f).x;
    for _ in 0..MAX_TICKS {
        if f.state().zoom_target().is_none() {
            break;
        }
        cursor_edge_pan_frame(&mut f);
        let now = centre(&mut f).x;
        assert!(now >= LEFT - 1e-6, "past the wall: {now}");
        assert!(now <= previous + 1e-9, "pulled back: {previous} -> {now}");
        previous = now;
    }
    assert_eq!(f.state().zoom_target(), None, "the zoom lands");
    assert_near(centre(&mut f), (LEFT, 0.0), "on the wall");
}

#[test]
fn edge_pan_does_not_walk_a_wheel_flights_landing_out() {
    let (mut f, _output) = fixture(&format!("{CURSOR_PAN}{MAX_4}"));
    centre_on(&mut f, (-1980.0, 0.0), 1.0);
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((0.0, 540.0)));
    notch(&mut f, false, 1_000);
    assert!(
        (f.state().landing_view().0.x + 960.0 / f.state().landing_view().1 - LEFT).abs() < 1e-6,
        "precondition: the flight lands on the wall"
    );

    for _ in 0..MAX_TICKS {
        if f.state().zoom_target().is_none() {
            break;
        }
        cursor_edge_pan_frame(&mut f);
    }
    assert_eq!(f.state().zoom_target(), None, "the zoom lands");
    for _ in 0..20 {
        cursor_edge_pan_frame(&mut f);
    }
    assert_near(centre(&mut f), (LEFT, 0.0), "on the wall");
}

#[test]
fn edge_pan_does_not_carry_the_live_view_out_while_a_zoom_flies_inward() {
    let (mut f, _output) = fixture(CURSOR_PAN);
    centre_on(&mut f, (LEFT, 0.0), 1.0);
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((0.0, 540.0)));
    notch(&mut f, true, 1_000);
    assert!(
        f.state().zoom_target().is_some(),
        "precondition: a zoom flies"
    );

    for _ in 0..60 {
        cursor_edge_pan_frame(&mut f);
        assert!(
            centre(&mut f).x >= LEFT - 1e-6,
            "past the wall: {:?}",
            centre(&mut f)
        );
    }
    assert_eq!(f.state().zoom_target(), None, "the zoom lands");
    assert_near(centre(&mut f), (LEFT, 0.0), "on the wall");
}

fn landing_centre(f: &mut Fixture) -> Point<f64, Logical> {
    let (camera, zoom) = f.state().landing_view();
    let u = f.state().usable_center_screen();
    Point::from((camera.x + u.x / zoom, camera.y + u.y / zoom))
}

#[test]
fn edge_pan_under_a_pan_keys_flight_reaches_the_wall_and_never_carries_its_target_past() {
    let (mut f, _output) = fixture(&format!("{CURSOR_PAN}{PAN_KEYS}"));
    centre_on(&mut f, (-1850.0, 0.0), 1.0);
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((0.0, 500.0)));
    tap(&mut f, KEY_Z);
    assert!(
        f.state().camera_target().is_some()
            && f.state()
                .with_output_state(|os| os.zoom_animation_anchor)
                .flatten()
                .is_none(),
        "precondition: a flight with a target and no anchor"
    );

    for _ in 0..100 {
        cursor_edge_pan_frame(&mut f);
        let now = centre(&mut f).x;
        assert!(now >= LEFT - 1e-6, "past the wall: {now}");
        let heading = landing_centre(&mut f).x;
        assert!(
            heading >= LEFT - 1e-6,
            "the target past the wall: {heading}"
        );
    }
    assert_near(centre(&mut f), (LEFT, 0.0), "on the wall");

    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((960.0, 500.0)));
    assert_near(landed(&mut f), (LEFT, 0.0), "the flight lands on the wall");
}

const NOTCH_DOUBLES: &str = "[zoom]\nmax = 4\nstep = 2.0\nmouse_speed = 2.0\n";

#[test]
fn a_wheel_flight_an_edge_pan_moved_still_judges_the_next_notch_from_its_landing() {
    let (mut f, _output) = fixture(&format!("{CURSOR_PAN}{NOTCH_DOUBLES}"));
    centre_on(&mut f, (LEFT, 0.0), 1.0);
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((0.0, 100.0)));
    notch(&mut f, false, 1_000);
    assert_eq!(f.state().zoom_target(), Some(2.0), "precondition");
    let heading = landing_centre(&mut f).y;
    for _ in 0..3 {
        cursor_edge_pan_frame(&mut f);
    }
    assert!(
        landing_centre(&mut f).y < heading,
        "precondition: the edge-pan moved the flight up"
    );

    notch(&mut f, false, 1_040);
    assert_eq!(f.state().zoom_target(), Some(4.0), "precondition");
    for _ in 0..MAX_TICKS {
        if f.state().zoom_target().is_none() {
            break;
        }
        cursor_edge_pan_frame(&mut f);
    }

    assert_eq!(f.state().zoom_target(), None, "the zoom lands");
    let landed = centre(&mut f).x;
    assert!(
        (landed - LEFT).abs() < 1e-6,
        "on the wall, not past it: {landed}"
    );
}

#[test]
fn a_notch_out_during_a_cut_notch_in_lands_as_after_a_pause() {
    for (wall, _, void) in WALLS {
        let run = |pause: bool| {
            let (mut f, _output) = fixture(MAX_4);
            centre_on(&mut f, wall, 1.0);
            pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from(void));
            notch(&mut f, false, 1_000);
            if pause {
                settle(&mut f);
            } else {
                f.state().tick_viewports(TICK);
                f.state().tick_viewports(TICK);
            }
            notch(&mut f, true, 1_040);
            settle(&mut f);
            (centre(&mut f), f.state().zoom())
        };
        let (paused, paused_zoom) = run(true);
        let (quick, quick_zoom) = run(false);

        assert_eq!(quick_zoom, paused_zoom, "{wall:?}: the zoom");
        assert_near(
            quick,
            (paused.x, paused.y),
            &format!("{wall:?}: the centre"),
        );
    }
}

const KEY_X: u32 = 45;
const PAN_KEYS: &str =
    "[keybindings]\n\"z\" = \"pan-viewport left\"\n\"x\" = \"pan-viewport right\"\n";

fn tap(f: &mut Fixture, key: u32) {
    key_press(f, key);
    key_release(f, key);
}

fn landed(f: &mut Fixture) -> Point<f64, Logical> {
    settle(f);
    centre(f)
}

#[test]
fn pan_keys_stop_with_the_centre_on_the_wall() {
    let (mut f, _output) = fixture(PAN_KEYS);
    centre_on(&mut f, (-1950.0, 0.0), 1.0);

    tap(&mut f, KEY_Z);
    tap(&mut f, KEY_Z);
    assert_near(landed(&mut f), (LEFT, 0.0), "the steps stop on the wall");
    tap(&mut f, KEY_Z);
    assert_near(landed(&mut f), (LEFT, 0.0), "the next one goes nowhere");
}

const OUTSIDE: &str = "[navigation.bookmarks]\n\"b\" = [-3000, 0]\n";

#[test]
fn a_pan_key_during_a_navigation_leaves_its_destination_and_judges_only_its_own_step() {
    for frames in [0, 6] {
        for (key, want) in [(KEY_Z, -3000.0), (KEY_X, -2900.0)] {
            let (mut f, _output) = fixture(&format!("{PAN_KEYS}{OUTSIDE}"));
            f.state().execute_action(&Action::GoToBookmark("b".into()));
            for _ in 0..frames {
                f.state().tick_viewports(TICK);
            }
            assert!(
                f.state().zoom_target().is_some(),
                "precondition: the navigation flies"
            );

            tap(&mut f, key);

            assert_near(
                landed(&mut f),
                (want, 0.0),
                &format!("pressed {frames} frames in"),
            );
        }
    }
}

#[test]
fn a_pan_key_during_a_zoom_flight_near_a_wall_lands_on_it_at_the_zoom() {
    let (mut f, _output) = fixture(PAN_KEYS);
    centre_on(&mut f, (-1950.0, 0.0), 1.0);
    f.state().execute_action(&Action::ZoomOut);
    let target = f.state().zoom_target().expect("precondition: a zoom flies");
    for _ in 0..3 {
        f.state().tick_viewports(TICK);
    }

    tap(&mut f, KEY_Z);

    assert_near(landed(&mut f), (LEFT, 0.0), "the step stops on the wall");
    assert_eq!(f.state().zoom(), target, "the zoom lands at its target");
}

#[test]
fn a_pan_key_during_a_zoom_flight_heading_outside_judges_only_its_own_step() {
    for (key, steps) in [(KEY_Z, 0.0), (KEY_X, 1.0)] {
        let (mut f, _output) = fixture(&format!("{PAN_KEYS}{OUTSIDE}"));
        f.state().execute_action(&Action::GoToBookmark("b".into()));
        f.state().tick_viewports(TICK);
        f.state().execute_action(&Action::ZoomOut);
        let target = f.state().zoom_target().expect("precondition: a zoom flies");
        for _ in 0..3 {
            f.state().tick_viewports(TICK);
        }

        tap(&mut f, key);

        let step = f.state().config.pan_step / target;
        assert_near(
            landed(&mut f),
            (-3000.0 + steps * step, 0.0),
            "the view lands",
        );
        assert_eq!(f.state().zoom(), target, "the zoom lands at its target");
    }
}

const MAX_4: &str = "[zoom]\nmax = 4\n";

type Xy = (f64, f64);

const WALLS: [(Xy, Xy, Xy); 4] = [
    ((LEFT, 0.0), (1800.0, 540.0), (100.0, 540.0)),
    ((RIGHT, 0.0), (120.0, 540.0), (1820.0, 540.0)),
    ((0.0, TOP), (960.0, 1000.0), (960.0, 60.0)),
    ((0.0, BOTTOM), (960.0, 80.0), (960.0, 1020.0)),
];

fn notch(f: &mut Fixture, out: bool, time: u32) {
    let sign = if out { 1.0 } else { -1.0 };
    axis_at(
        f,
        &FakeDevice::mouse(),
        AxisSource::Wheel,
        (None, Some(15.0 * sign)),
        Some(120.0 * sign),
        time,
    );
}

#[test]
fn wheel_notches_zooming_out_with_the_centre_on_a_wall_leave_it_there() {
    for (wall, far, _) in WALLS {
        let (mut f, _output) = fixture("");
        centre_on(&mut f, wall, 1.0);
        pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from(far));

        for n in 0..3 {
            notch(&mut f, true, 1_000 + n * 500);
            assert_near(landed(&mut f), wall, "after a notch");
        }
        for n in 0..3 {
            notch(&mut f, true, 3_000 + n * 4);
        }
        assert_near(landed(&mut f), wall, "after a quick run");
        assert!(f.state().zoom() < 0.8, "precondition: the view zoomed out");
    }
}

#[test]
fn a_wheel_notch_zooming_in_toward_a_wall_lands_on_it() {
    for (wall, _, void) in WALLS {
        let (mut f, _output) = fixture(MAX_4);
        centre_on(&mut f, wall, 1.0);
        pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from(void));

        notch(&mut f, false, 1_000);

        assert_near(landed(&mut f), wall, "the landing");
        assert!(f.state().zoom() > 1.0, "precondition: the view zoomed in");
    }
}

#[test]
fn a_quick_run_of_wheel_notches_zooming_in_toward_a_wall_lands_on_it() {
    for (wall, _, void) in WALLS {
        let (mut f, _output) = fixture(MAX_4);
        centre_on(&mut f, wall, 1.0);
        pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from(void));

        for n in 0..6 {
            notch(&mut f, false, 1_000 + n * 30);
            f.state().tick_viewports(TICK);
            f.state().tick_viewports(TICK);
        }

        assert_near(landed(&mut f), wall, "the landing");
        assert!(f.state().zoom() > 1.25, "precondition: the view zoomed in");
    }
}

#[test]
fn a_wheel_notch_during_a_navigation_heading_outside_is_judged_from_the_live_view() {
    let (mut f, _output) = fixture(&format!("{MAX_4}{OUTSIDE}"));
    centre_on(&mut f, (-1990.0, 0.0), 1.0);
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((100.0, 540.0)));
    f.state().execute_action(&Action::GoToBookmark("b".into()));

    notch(&mut f, false, 1_000);

    assert_near(landed(&mut f), (LEFT, 0.0), "the landing");
}

const INSIDE: &str = "[navigation.bookmarks]\n\"in\" = [0, 0]\n";

#[test]
fn a_wheel_notch_during_a_navigation_inward_from_outside_holds_the_point_under_the_cursor() {
    let (mut f, _output) = fixture(&format!("{MAX_4}{INSIDE}"));
    centre_on(&mut f, (-6000.0, 0.0), 1.0);
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((960.0, 540.0)));
    f.state().execute_action(&Action::GoToBookmark("in".into()));
    f.state().tick_viewports(TICK);
    let under = f.state().seat.get_pointer().unwrap().current_location();
    assert!(under.x < LEFT - 100.0, "precondition: outside: {under:?}");

    notch(&mut f, false, 1_000);

    assert_near(
        landed(&mut f),
        (under.x, under.y),
        "the point under the cursor",
    );
    assert!(f.state().zoom() > 1.0, "precondition: the view zoomed in");
}

fn pinch_at_each_wall(scales: &[f64], over_void: bool, toml: &str) {
    for (wall, far, void) in WALLS {
        let (mut f, _output) = fixture(toml);
        centre_on(&mut f, wall, 1.0);
        let spot = if over_void { void } else { far };
        pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from(spot));

        trackpad_pinch_begin(&mut f, 2);
        for &scale in scales {
            trackpad_pinch_update(&mut f, scale);
            assert_near(centre(&mut f), wall, "after an update");
            assert_near(pointer_screen(&mut f), spot, "the cursor");
        }
        trackpad_pinch_end(&mut f);
        assert_near(centre(&mut f), wall, "after the snap");
        assert_near(pointer_screen(&mut f), spot, "the cursor after the snap");
        assert_ne!(f.state().zoom(), 1.0, "precondition: the pinch zoomed");
    }
}

#[test]
fn a_trackpad_pinch_zooming_out_with_the_centre_on_a_wall_leaves_it_there() {
    pinch_at_each_wall(&[0.93, 0.85, 0.77, 0.69], false, "");
}

#[test]
fn a_trackpad_pinch_zooming_in_toward_a_wall_keeps_the_centre_on_it() {
    pinch_at_each_wall(&[1.13, 1.37, 1.71, 2.03], true, MAX_4);
}

fn touch_pinch(f: &mut Fixture, at: (f64, f64), gap: f64, to_gap: f64, time: u32) {
    let horizontal = at.1 == 540.0;
    let finger = |half: f64, side: f64| {
        if horizontal {
            Point::from((at.0 + side * half, at.1))
        } else {
            Point::from((at.0, at.1 + side * half))
        }
    };
    touch_down_screen_at(f, finger(gap / 2.0, -1.0), 0, time);
    touch_down_screen_at(f, finger(gap / 2.0, 1.0), 1, time);
    for step in 1..=12u32 {
        let half = (gap + (to_gap - gap) * f64::from(step) / 12.0) / 2.0;
        let t = time + step * 10;
        touch_motion_screen_at(f, finger(half, -1.0), 0, t);
        touch_motion_screen_at(f, finger(half, 1.0), 1, t);
    }
    touch_up(f, 0);
    touch_up(f, 1);
}

#[test]
fn a_touchscreen_pinch_zooming_out_with_the_centre_on_a_wall_leaves_it_there() {
    for (wall, far, _) in WALLS {
        let (mut f, _output) = fixture("");
        centre_on(&mut f, wall, 1.0);

        touch_pinch(&mut f, far, 120.0, 40.0, 1_000);

        let got = centre(&mut f);
        assert!(
            got.x.abs() <= RIGHT + 1e-6 && got.y.abs() <= BOTTOM + 1e-6,
            "the centre left the canvas: {got:?}"
        );
        assert!(
            (got.x - wall.0).abs() + (got.y - wall.1).abs() < 5.0,
            "the centre left the wall: {got:?}, wall {wall:?}"
        );
        assert!(f.state().zoom() < 0.9, "precondition: the pinch zoomed out");
    }
}

#[test]
fn a_touchscreen_spread_zooming_in_toward_a_wall_keeps_the_centre_on_it() {
    for (wall, _, void) in WALLS {
        let (mut f, _output) = fixture(MAX_4);
        centre_on(&mut f, wall, 1.0);

        touch_pinch(&mut f, void, 40.0, 110.0, 1_000);

        assert_near(centre(&mut f), wall, "the centre");
        assert!(f.state().zoom() > 1.2, "precondition: the spread zoomed in");
    }
}

const BEYOND: (f64, f64) = (-3000.0, 0.0);

#[test]
fn a_view_msg_camera_takes_outside_stays_and_pans_inward_freely_and_never_farther_out() {
    let (mut f, output) = fixture(PAN_KEYS);

    dispatch(Request::Camera(Some(BEYOND)), f.state()).unwrap();
    assert_near(landed(&mut f), BEYOND, "msg camera lands outside");
    come_to_rest(&mut f, &output);
    assert_near(centre(&mut f), BEYOND, "and the view stays there");

    trackpad_swipe(&mut f, 3, Point::from((400.0, 0.0)), 10);
    come_to_rest(&mut f, &output);
    assert_near(centre(&mut f), BEYOND, "a swipe farther out goes nowhere");
    tap(&mut f, KEY_Z);
    assert_near(landed(&mut f), BEYOND, "nor does a pan key");

    let s = f.state().config.trackpad_speed;
    trackpad_swipe(&mut f, 3, Point::from((-400.0, 300.0)), 10);
    assert_near(
        centre(&mut f),
        (BEYOND.0 + 400.0 * s, -300.0 * s),
        "a swipe inward goes the whole way, and along the wall too",
    );
}

#[test]
fn an_adaptive_swipe_from_a_view_outside_pans_inward_freely_and_never_farther_out() {
    let (mut f, output) = fixture(SWIPE_ADAPTIVE);
    centre_on(&mut f, BEYOND, 1.0);

    trackpad_swipe(&mut f, 3, Point::from((400.0, 0.0)), 10);
    come_to_rest(&mut f, &output);
    assert_near(centre(&mut f), BEYOND, "a swipe farther out goes nowhere");

    let s = f.state().config.trackpad_speed;
    trackpad_swipe(&mut f, 3, Point::from((-400.0, 300.0)), 10);
    assert_near(
        centre(&mut f),
        (BEYOND.0 + 400.0 * s, -300.0 * s),
        "a swipe inward goes the whole way, and along the wall too",
    );
}

#[test]
fn a_bookmark_outside_the_canvas_lands_outside() {
    let (mut f, _output) = fixture(OUTSIDE);

    f.state().execute_action(&Action::GoToBookmark("b".into()));

    assert_near(landed(&mut f), BEYOND, "the bookmark");
}

fn window_beyond(f: &mut Fixture) -> Window {
    let id = f.add_client();
    map_window(f, id, "beyond", (400, 300));
    let window = window_by_app_id(f, "beyond").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (-3200, -150), true);
    tick_until_settled(f);
    centre_on(f, (0.0, 0.0), 1.0);
    window
}

fn assert_shows_whole(f: &mut Fixture, window: &Window, why: &str) {
    assert!(
        f.state()
            .window_fully_in_viewport(&StageWindow::Client(window.clone())),
        "{why}: the window is not on screen, centre {:?}",
        centre(f)
    );
}

#[test]
fn centring_a_window_outside_the_canvas_lands_outside() {
    let (mut f, _output) = fixture("");
    window_beyond(&mut f);

    f.state().execute_action(&Action::CenterWindow);

    assert_near(landed(&mut f), BEYOND, "the window's centre");
}

#[test]
fn msg_focus_reveals_a_window_outside_the_canvas() {
    let (mut f, _output) = fixture("");
    let window = window_beyond(&mut f);
    let id = f
        .state()
        .stage
        .id_of(&StageWindow::Client(window.clone()))
        .unwrap()
        .0;

    dispatch(Request::Focus(Some(WindowSelector::Id(id))), f.state()).unwrap();
    settle(&mut f);

    assert_shows_whole(&mut f, &window, "msg focus");
    assert!(centre(&mut f).x < LEFT, "the view is outside");
}

#[test]
fn zoom_to_fit_around_a_window_outside_the_canvas_lands_outside() {
    let (mut f, _output) = fixture("");
    let window = window_beyond(&mut f);

    f.state().execute_action(&Action::ZoomToFit);
    settle(&mut f);

    assert_shows_whole(&mut f, &window, "zoom-to-fit");
    assert!(centre(&mut f).x < LEFT, "the view is outside");
}

#[test]
fn fitting_a_window_outside_the_canvas_takes_the_view_outside() {
    let (mut f, _output) = fixture("");
    let window = window_beyond(&mut f);

    f.state().execute_action(&Action::FitWindow);
    tick_until_settled(&mut f);
    settle(&mut f);

    assert_shows_whole(&mut f, &window, "fit");
    assert!(centre(&mut f).x < LEFT, "the view is outside");
}

#[test]
fn filling_a_window_outside_the_canvas_leaves_the_view_resting_outside() {
    let (mut f, _output) = fixture("");
    let window = window_beyond(&mut f);
    centre_on(&mut f, BEYOND, 1.0);
    let before = f
        .state()
        .stage
        .position_of(&StageWindow::Client(window.clone()));

    f.state().execute_action(&Action::FillWindow);
    settle(&mut f);

    assert_ne!(
        f.state().stage.position_of(&StageWindow::Client(window)),
        before,
        "precondition: the window filled"
    );
    assert_near(centre(&mut f), BEYOND, "the view");
}

#[test]
fn a_fullscreen_output_resting_outside_parks_and_restores_there() {
    let (mut f, output) = fixture("");
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    centre_on(&mut f, BEYOND, 1.0);
    let resting = f.state().camera();

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    assert_eq!(
        f.state().camera(),
        resting,
        "the park is where the view was"
    );

    f.state().exit_fullscreen_on(&output);
    settle(&mut f);
    assert_near(centre(&mut f), BEYOND, "the restore");
}

#[test]
fn an_output_restored_with_a_view_outside_the_canvas_starts_on_it() {
    let mut f = Fixture::with_config(config(CANVAS));
    let saved = HashMap::from([(
        "HEADLESS-1".to_string(),
        (CameraSeed::Camera(Point::from((-5000.0, 700.0))), 1.0),
    )]);

    let (output, _global) =
        super::headless::add_output_with_saved(f.state(), 1, (1920, 1080), &saved);

    assert_eq!(output_state(&output).camera, Point::from((-5000.0, 700.0)));
}

#[test]
fn zoom_keys_and_msg_zoom_leave_the_centre_where_it_is() {
    for at in [(LEFT, 0.0), (0.0, BOTTOM), BEYOND] {
        let (mut f, _output) = fixture(&format!("{MAX_4}[keybindings]\n\"z\" = \"zoom-out\"\n"));
        centre_on(&mut f, at, 1.0);

        tap(&mut f, KEY_Z);
        assert_near(landed(&mut f), at, "a zoom key");
        dispatch(Request::Zoom(Some(2.0)), f.state()).unwrap();
        assert_near(landed(&mut f), at, "msg zoom");
        assert_eq!(f.state().zoom(), 2.0, "precondition: the view zoomed");
    }
}

#[test]
fn with_no_size_a_pan_the_float_grid_swallows_far_out_still_flings() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    park_view(&mut f, Point::from((9e15, 0.0)), 1.0);
    f.state().update_output_from_camera();

    fling(&mut f, (0.2, 0.0), 1_000);
    assert_eq!(
        f.state().camera(),
        Point::from((9e15, 0.0)),
        "precondition: the grid swallowed the pan"
    );
    come_to_rest(&mut f, &output);

    assert!(f.state().camera().x > 9e15, "the fling coasted");
}
