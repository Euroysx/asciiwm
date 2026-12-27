use smithay::backend::input::AxisSource;
use smithay::desktop::Window;
use smithay::utils::{Logical, Point};

use crate::state::StageWindow;

use super::client::ClientId;
use super::input_backend::{
    FakeDevice, axis_at, key_press, pointer_to, trackpad_scroll_axes_at, trackpad_scroll_lift_at,
    wheel_notch_down,
};
use super::{
    Fixture, PositionOfI32, canvas_loc, config, map_window, pointer_focus, server_surface,
    window_by_app_id,
};

const KEY_LEFTMETA: u32 = 125;

const FRAME_MS: u32 = 4;

const PAUSE_MS: u32 = 60;

fn scroll_v(f: &mut Fixture, clock: &mut u32, amount: f64) {
    *clock += FRAME_MS;
    trackpad_scroll_axes_at(f, &FakeDevice::touchpad(), (None, Some(amount)), *clock);
}

fn scroll_h(f: &mut Fixture, clock: &mut u32, amount: f64) {
    *clock += FRAME_MS;
    trackpad_scroll_axes_at(f, &FakeDevice::touchpad(), (Some(amount), None), *clock);
}

fn scroll_hv(f: &mut Fixture, clock: &mut u32, amount: (Option<f64>, Option<f64>)) {
    *clock += FRAME_MS;
    trackpad_scroll_axes_at(f, &FakeDevice::touchpad(), amount, *clock);
}

fn lift(f: &mut Fixture, clock: &mut u32) {
    *clock += FRAME_MS;
    trackpad_scroll_lift_at(f, &FakeDevice::touchpad(), *clock);
}

fn gesture_clock() -> u32 {
    10_000
}

fn client_axes_h(f: &mut Fixture, id: ClientId) -> Vec<f64> {
    f.double_roundtrip(id);
    f.client(id).state.pointer_axes_h.clone()
}

const LIFTOFF: &str = r#"
[input.trackpad]
scroll_liftoff_damping = true

[[window_rules]]
app_id = "app"
pass_mouse = ["mod+trackpad-scroll", "mod+wheel-scroll"]
"#;

fn client_axes(f: &mut Fixture, id: ClientId) -> Vec<f64> {
    f.double_roundtrip(id);
    f.client(id).state.pointer_axes.clone()
}

fn window_under_pointer(f: &mut Fixture) -> (ClientId, Window) {
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(f, id, "app", (400, 300));
    let window = window_by_app_id(f, "app").unwrap();
    f.state().with_output_state(|os| {
        os.camera_target = None;
        os.zoom_target = None;
    });
    let loc = f.state().stage.position_of_i32(&window).expect("staged");
    let center = Point::<f64, Logical>::from((
        loc.x as f64 + window.geometry().size.w as f64 / 2.0,
        loc.y as f64 + window.geometry().size.h as f64 / 2.0,
    ));
    key_press(f, KEY_LEFTMETA);
    pointer_to(f, &FakeDevice::mouse(), center);
    (id, window)
}

#[test]
fn a_spike_reaches_the_client_capped_to_the_gesture_speed() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (id, _) = window_under_pointer(&mut f);

    let clock = &mut gesture_clock();
    for _ in 0..4 {
        scroll_v(&mut f, clock, 15.0);
    }
    scroll_v(&mut f, clock, 150.0);

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0, 15.0, 15.0, 15.0, 16.5],
        "the spike arrives at the cap, the rest untouched"
    );
}

#[test]
fn a_lift_parts_with_a_fraction_of_the_gesture_speed() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (id, _) = window_under_pointer(&mut f);

    let clock = &mut gesture_clock();
    for _ in 0..4 {
        scroll_v(&mut f, clock, 15.0);
    }
    lift(&mut f, clock);

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0, 15.0, 15.0, 15.0, 4.5],
        "the parting delta is a fraction of the sliding average and precedes the stop"
    );
}

#[test]
fn a_stop_on_one_axis_mid_gesture_is_not_a_lift() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (id, _) = window_under_pointer(&mut f);

    let clock = &mut gesture_clock();
    for _ in 0..4 {
        scroll_hv(&mut f, clock, (Some(15.0), Some(15.0)));
    }
    scroll_hv(&mut f, clock, (Some(0.0), Some(15.0)));
    scroll_v(&mut f, clock, 150.0);

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0, 15.0, 15.0, 15.0, 15.0, 16.5],
        "no parting delta at the sideways stop, and the spike after it arrives at the cap"
    );
}

#[test]
fn a_surface_that_came_under_the_pointer_gets_no_parting_delta() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (first_id, first) = window_under_pointer(&mut f);

    let clock = &mut gesture_clock();
    for _ in 0..4 {
        scroll_v(&mut f, clock, 15.0);
    }

    let second_id = f.add_client();
    map_window(&mut f, second_id, "app", (400, 300));
    let second = f
        .state()
        .stage
        .windows()
        .filter_map(|w| w.client())
        .find(|w| **w != first)
        .cloned()
        .expect("the second window is staged");
    f.state().with_output_state(|os| {
        os.camera_target = None;
        os.zoom_target = None;
    });
    let loc = f.state().stage.position_of_i32(&first).expect("staged");
    f.state()
        .map_window(StageWindow::Client(second.clone()), canvas_loc(loc), true);
    lift(&mut f, clock);

    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&second)),
        "precondition: the second window holds the pointer at the lift"
    );
    assert_eq!(
        client_axes(&mut f, first_id),
        vec![15.0, 15.0, 15.0, 15.0],
        "precondition: the gesture scrolled the first window"
    );
    assert_eq!(
        client_axes(&mut f, second_id),
        Vec::<f64>::new(),
        "the window that came under the pointer receives no scroll from the lift"
    );
}

#[test]
fn the_opening_frames_of_a_gesture_pass_uncapped() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (id, _) = window_under_pointer(&mut f);

    let clock = &mut gesture_clock();
    scroll_v(&mut f, clock, 15.0);
    scroll_v(&mut f, clock, 150.0);

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0, 150.0],
        "with two samples there is no average worth capping against"
    );
}

#[test]
fn a_wheel_notch_passes_untouched() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (id, _) = window_under_pointer(&mut f);

    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0],
        "wheel scroll reaches the app as it arrives"
    );
}

#[test]
fn a_pause_before_the_lift_parts_with_nothing() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (id, _) = window_under_pointer(&mut f);

    let clock = &mut gesture_clock();
    for _ in 0..4 {
        scroll_v(&mut f, clock, 15.0);
    }
    *clock += PAUSE_MS;
    lift(&mut f, clock);

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0, 15.0, 15.0, 15.0],
        "the stop arrives on its own — nothing to fling from after the pause"
    );
}

#[test]
fn a_flick_after_a_pause_is_not_capped_against_it() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (id, _) = window_under_pointer(&mut f);

    let clock = &mut gesture_clock();
    for _ in 0..4 {
        scroll_v(&mut f, clock, 15.0);
    }
    *clock += PAUSE_MS;
    scroll_v(&mut f, clock, 150.0);

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0, 15.0, 15.0, 15.0, 150.0],
        "the flick opens a fresh gesture with no average to cap it"
    );
}

#[test]
fn a_sideways_spike_is_capped_against_the_gesture_speed() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (id, _) = window_under_pointer(&mut f);

    let clock = &mut gesture_clock();
    for _ in 0..4 {
        scroll_v(&mut f, clock, 15.0);
    }
    scroll_h(&mut f, clock, 150.0);

    assert_eq!(
        client_axes_h(&mut f, id),
        vec![16.5],
        "the sideways half of the burst is capped like the vertical half"
    );
}

#[test]
fn a_sideways_scroll_is_not_diluted_by_the_vertical_frames_around_it() {
    let mut f = Fixture::with_config(config(LIFTOFF));
    let (id, _) = window_under_pointer(&mut f);

    let clock = &mut gesture_clock();
    for _ in 0..4 {
        scroll_v(&mut f, clock, 15.0);
    }
    scroll_h(&mut f, clock, 15.0);
    scroll_h(&mut f, clock, 15.0);

    assert_eq!(
        client_axes_h(&mut f, id),
        vec![15.0, 15.0],
        "a sideways scroll arrives at its own size"
    );
}

#[test]
fn the_canvas_flings_from_the_gesture_speed_not_the_burst() {
    let damped = canvas_launch_speed(true);
    let raw = canvas_launch_speed(false);

    assert!(
        damped < raw / 2.0,
        "the spike dominates the launch velocity undamped \
         ({raw:.0} px/s) and is capped out of it with the option on \
         ({damped:.0} px/s)"
    );
}

fn canvas_launch_speed(damping: bool) -> f64 {
    let cfg = format!(
        r#"
[input.trackpad]
scroll_liftoff_damping = {damping}
"#
    );
    let mut f = Fixture::with_config(config(&cfg));
    f.add_output(1, (1920, 1080));
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.zoom = 1.0;
        os.camera_target = None;
        os.zoom_target = None;
    });
    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((960.0, 540.0)));

    let clock = &mut gesture_clock();
    for _ in 0..4 {
        scroll_v(&mut f, clock, 15.0);
    }
    scroll_v(&mut f, clock, 150.0);
    lift(&mut f, clock);

    let v = f
        .state()
        .with_output_state(|os| os.momentum.velocity)
        .expect("an output to fling on");
    (v.x * v.x + v.y * v.y).sqrt()
}

#[test]
fn a_wheel_pan_does_not_count_toward_the_cap_of_a_finger_scroll_after_it() {
    let mut f = Fixture::with_config(config(
        r#"
[input.trackpad]
scroll_liftoff_damping = true

[mouse.on-canvas]
"wheel-scroll" = "pan-viewport"
"#,
    ));
    f.add_output(1, (1920, 1080));
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.zoom = 1.0;
        os.camera_target = None;
        os.zoom_target = None;
    });
    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((960.0, 540.0)));

    let clock = &mut gesture_clock();
    axis_at(
        &mut f,
        &FakeDevice::mouse(),
        AxisSource::Wheel,
        (None, Some(15.0)),
        Some(120.0),
        *clock,
    );
    scroll_v(&mut f, clock, 15.0);
    scroll_v(&mut f, clock, 15.0);
    let before = f.state().camera();
    scroll_v(&mut f, clock, 150.0);
    let moved = f.state().camera().y - before.y;

    let full = 150.0 * f.state().config.trackpad_speed;
    assert!(
        (moved - full).abs() < 1e-9,
        "two finger frames are too few to cap against, so the flick pans in full: \
         expected {full} px, moved {moved} px"
    );
}
