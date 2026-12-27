use std::time::{Duration, Instant};

use smithay::backend::input::{AxisSource, InputTime};
use smithay::input::keyboard::ModifiersState;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Size};

use asciiwm::config::{Action, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, Direction};

use crate::grabs::{MoveGrab, NavigateGrab, PanGrab};
use crate::state::{StageWindow, ZoomAnimationAnchor, output_state};

use super::client::ClientId;
use super::input_backend::{
    FakeDevice, axis_at, key_press, key_release, pen_proximity_in_screen, pointer_relative_motion,
    pointer_relative_motion_at, pointer_to, pointer_to_screen, press, release, tablet_added,
    touch_down, touch_motion, touch_up, trackpad_scroll_axes_at, trackpad_scroll_lift_at,
    wheel_notch_down,
};
use super::{
    Fixture, PositionOfI32, adopt_last_configure, config, end_grab, map_top_panel, map_window,
    motion, park_view, settle, tick_until_settled, window_by_app_id, window_position,
};

const TICK: Duration = Duration::from_millis(16);
const MAX_TICKS: usize = 600;
const PX_PER_UNIT_PER_TICK: f64 = TICK.as_secs_f64() * 180.0;

const KEY_LEFTMETA: u32 = 125;

fn approx(a: Point<f64, Logical>, b: Point<f64, Logical>, tol: f64) -> bool {
    (a.x - b.x).abs() <= tol && (a.y - b.y).abs() <= tol
}

fn dist_sq(a: Point<f64, Logical>, b: Point<f64, Logical>) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

fn point_at_screen(f: &mut Fixture, s: Point<f64, Logical>) -> Point<f64, Logical> {
    let camera = f.state().camera();
    let zoom = f.state().zoom();
    Point::from((camera.x + s.x / zoom, camera.y + s.y / zoom))
}

fn zoom_anchor(f: &mut Fixture) -> Option<ZoomAnimationAnchor> {
    f.state()
        .with_output_state(|os| os.zoom_animation_anchor)
        .flatten()
}

fn run_camera_animation(f: &mut Fixture) {
    for _ in 0..MAX_TICKS {
        if f.state().camera_target().is_none() {
            return;
        }
        f.state().tick_viewports(TICK);
    }
    panic!("camera animation did not converge within {MAX_TICKS} ticks");
}

fn run_zoom_animation(f: &mut Fixture) {
    for _ in 0..MAX_TICKS {
        if f.state().zoom_target().is_none() {
            return;
        }
        f.state().tick_viewports(TICK);
    }
    panic!("zoom animation did not converge within {MAX_TICKS} ticks");
}

#[test]
fn pan_viewport_sets_target_instead_of_jumping() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let camera = f.state().camera();
    let step = f.state().config.pan_step / f.state().zoom();
    let (ux, uy) = Direction::Right.to_unit_vec();
    let delta = Point::from((ux * step, uy * step));

    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));

    assert!(
        approx(f.state().camera(), camera, 1e-9),
        "a pan must not move the camera directly"
    );
    assert!(
        approx(f.state().camera_target().unwrap(), camera + delta, 1e-9),
        "a pan sets the target one step from the camera"
    );

    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));

    assert!(approx(f.state().camera(), camera, 1e-9));
    assert!(
        approx(
            f.state().camera_target().unwrap(),
            camera + delta + delta,
            1e-9
        ),
        "a repeated pan extends the target from the target, not the camera"
    );
}

#[test]
fn pan_viewport_converges_and_clears_target() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));
    let target = f
        .state()
        .camera_target()
        .expect("a pan sets a camera target");

    run_camera_animation(&mut f);

    assert!(
        f.state().camera_target().is_none(),
        "the target clears when the camera arrives"
    );
    assert!(
        approx(f.state().camera(), target, 1e-6),
        "the camera settles exactly on the target"
    );
}

#[test]
fn pan_keeps_pointer_screen_position() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let camera_before = f.state().camera();
    let pointer_before = f.state().seat.get_pointer().unwrap().current_location();

    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));
    for _ in 0..MAX_TICKS {
        if f.state().camera_target().is_none() {
            break;
        }
        f.state().tick_viewports(TICK);
        let camera_delta = f.state().camera() - camera_before;
        let pointer_delta =
            f.state().seat.get_pointer().unwrap().current_location() - pointer_before;
        assert!(
            approx(pointer_delta, camera_delta, 1e-6),
            "the pointer shifts by the camera delta on every tick, not just overall"
        );
    }
    assert!(
        f.state().camera_target().is_none(),
        "camera animation did not converge within {MAX_TICKS} ticks"
    );
}

fn parked(toml: &str) -> Fixture {
    let mut f = Fixture::with_config(config(toml));
    f.add_output(1, (1920, 1080));
    park_view(&mut f, Point::from((0.0, 0.0)), 1.0);
    f
}

fn zoom_out_flying(f: &mut Fixture, frames: usize) -> (Point<f64, Logical>, f64) {
    let centre = f.state().viewport_center_canvas();
    f.state().execute_action(&Action::ZoomOut);
    let target = f.state().zoom_target().expect("precondition: a zoom flies");
    for _ in 0..frames {
        f.state().tick_viewports(TICK);
    }
    (centre, target)
}

fn landed_shift(f: &mut Fixture, centre: Point<f64, Logical>) -> Point<f64, Logical> {
    settle(f);
    f.state().viewport_center_canvas() - centre
}

#[test]
fn a_pan_key_during_a_zoom_flight_lands_at_its_zoom_with_the_centre_one_step_over() {
    let mut f = parked("");
    let (centre, target) = zoom_out_flying(&mut f, 3);

    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));

    let step = f.state().config.pan_step / target;
    let shift = landed_shift(&mut f, centre);
    assert_eq!(f.state().zoom(), target, "the zoom lands at its target");
    assert!(
        approx(shift, Point::from((step, 0.0)), 1e-6),
        "the centre lands one step over: {shift:?}, wanted {step}"
    );
}

#[test]
fn a_pan_keys_step_is_sized_for_the_zoom_the_flight_lands_at() {
    let mut f = parked("[zoom]\nstep = 2.0\n");
    let (centre, target) = zoom_out_flying(&mut f, 1);
    assert_eq!(target, 0.5, "precondition: the flight lands at 0.5");
    let live = f.state().zoom();
    assert!(live > 0.8, "precondition: the live zoom {live} is near 1");

    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));

    let step = f.state().config.pan_step / 0.5;
    let shift = landed_shift(&mut f, centre);
    assert!(
        approx(shift, Point::from((step, 0.0)), 1e-6),
        "{shift:?}, wanted {step}"
    );
}

#[test]
fn two_quick_pan_keys_during_a_zoom_flight_add_up_to_two_steps() {
    let mut f = parked("");
    let (centre, target) = zoom_out_flying(&mut f, 2);

    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));
    f.state().tick_viewports(TICK);
    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));

    let step = f.state().config.pan_step / target;
    let shift = landed_shift(&mut f, centre);
    assert!(
        approx(shift, Point::from((2.0 * step, 0.0)), 1e-6),
        "{shift:?}, wanted {}",
        2.0 * step
    );
}

fn wheel_notch_out_at(f: &mut Fixture, time: u32) {
    axis_at(
        f,
        &FakeDevice::mouse(),
        AxisSource::Wheel,
        (None, Some(15.0)),
        Some(120.0),
        time,
    );
}

#[test]
fn a_pan_key_between_two_wheel_notches_keeps_its_whole_step() {
    let run = |pan: bool| {
        let mut f = parked("");
        pointer_to(&mut f, &FakeDevice::mouse(), Point::from((500.0, 300.0)));
        wheel_notch_out_at(&mut f, 1_000);
        let heading = f.state().zoom_target().expect("precondition: a zoom flies");
        f.state().tick_viewports(TICK);
        f.state().tick_viewports(TICK);
        if pan {
            f.state()
                .execute_action(&Action::PanViewport(Direction::Right));
        }
        wheel_notch_out_at(&mut f, 1_040);
        let step = f.state().config.pan_step / heading;
        settle(&mut f);
        (f.state().camera(), f.state().zoom(), heading, step)
    };
    let (alone, zoom, first, step) = run(false);
    let (panned, panned_zoom, _, _) = run(true);

    assert!(
        zoom < first,
        "precondition: the second notch zooms on from {first}: {zoom}"
    );
    assert_eq!(panned_zoom, zoom, "the pan key leaves the zoom alone");
    assert!(
        approx(panned, alone + Point::from((step, 0.0)), 1e-6),
        "{panned:?}, wanted {alone:?} one step of {step} to the right"
    );
}

#[test]
fn a_pan_keys_step_between_two_wheel_notches_survives_an_edge_pan_in_between() {
    let run = |pan: bool| {
        let mut f = parked(CURSOR_PAN_ON);
        let mouse = FakeDevice::mouse();
        pointer_to_screen(&mut f, &mouse, Point::from((500.0, 300.0)));
        wheel_notch_out_at(&mut f, 1_000);
        let heading = f.state().zoom_target().expect("precondition: a zoom flies");
        f.state().tick_viewports(TICK);
        if pan {
            f.state()
                .execute_action(&Action::PanViewport(Direction::Right));
        }
        pointer_to_screen(&mut f, &mouse, Point::from((50.0, 300.0)));
        assert!(
            { output_state(&f.state().active_output().unwrap()).edge_pan_velocity }.is_some(),
            "precondition: the cursor rests in the zone"
        );
        for _ in 0..3 {
            resting_cursor_frame(&mut f);
        }
        wheel_notch_out_at(&mut f, 1_040);
        pointer_to_screen(&mut f, &mouse, Point::from((500.0, 300.0)));
        let step = f.state().config.pan_step / heading;
        settle(&mut f);
        (f.state().camera(), step)
    };
    let (alone, step) = run(false);
    let (panned, _) = run(true);

    assert!(
        approx(panned, alone + Point::from((step, 0.0)), 1e-6),
        "{panned:?}, wanted {alone:?} one step of {step} to the right"
    );
}

#[test]
fn zoom_anchor_holds_screen_point() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let s = Point::from((960.0, 540.0));
    let camera = Point::from((100.0, 50.0));
    let c = Point::from((camera.x + s.x, camera.y + s.y));
    f.state().with_output_state(|os| {
        os.camera = camera;
        os.zoom = 1.0;
        os.zoom_target = Some(0.5);
        os.zoom_animation_anchor = Some(ZoomAnimationAnchor {
            canvas: c,
            screen: s,
        });
        os.camera_target = None;
        os.overview_return = None;
    });

    let mut prev = dist_sq(point_at_screen(&mut f, s), c);
    let mut converged = false;
    for _ in 0..MAX_TICKS {
        f.state().tick_viewports(TICK);
        let d = dist_sq(point_at_screen(&mut f, s), c);
        assert!(
            d <= prev + 1e-6,
            "the screen anchor drifted off its canvas point"
        );
        prev = d;
        if f.state().zoom_target().is_none() {
            converged = true;
            break;
        }
    }
    assert!(
        converged,
        "zoom animation did not converge within {MAX_TICKS} ticks"
    );

    assert_eq!(f.state().zoom(), 0.5, "zoom lands exactly on target");
    assert!(
        approx(point_at_screen(&mut f, s), c, 1e-9),
        "the anchor's canvas point ends at its screen point"
    );
    assert!(zoom_anchor(&mut f).is_none());
    assert!(
        f.state().camera_target().is_none(),
        "there is no camera-only handoff tail"
    );
}

#[test]
fn zoom_finish_is_coupled() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let s = Point::from((960.0, 540.0));
    let camera = Point::from((100.0, 50.0));
    let zoom = 0.4995;
    let at_screen: Point<f64, Logical> =
        Point::from((camera.x + s.x / zoom, camera.y + s.y / zoom));
    let c = Point::from((at_screen.x + 100.0, at_screen.y));
    f.state().with_output_state(|os| {
        os.camera = camera;
        os.zoom = zoom;
        os.zoom_target = Some(0.5);
        os.zoom_animation_anchor = Some(ZoomAnimationAnchor {
            canvas: c,
            screen: s,
        });
        os.camera_target = None;
        os.overview_return = None;
    });

    f.state().tick_viewports(TICK);

    assert_eq!(
        f.state().zoom(),
        0.5,
        "zoom snaps to target inside the close band"
    );
    assert!(
        f.state().zoom_target().is_some(),
        "the animation keeps running while the anchor converges"
    );
    assert!(
        f.state().camera_target().is_none(),
        "the anchor drives the camera directly, no handoff"
    );

    run_zoom_animation(&mut f);

    assert!(zoom_anchor(&mut f).is_none());
    assert!(f.state().camera_target().is_none());
    let expected_camera = Point::from((c.x - s.x / 0.5, c.y - s.y / 0.5));
    assert!(
        approx(f.state().camera(), expected_camera, 1e-9),
        "the camera lands exactly where the finish places it, not one lerp short"
    );
}

#[test]
fn zoom_action_anchors_at_viewport_center() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let camera = f.state().camera();
    let zoom = f.state().zoom();
    let center = f.state().usable_center_screen();

    f.state().execute_action(&Action::ZoomOut);

    let anchor = zoom_anchor(&mut f).expect("a zoom action arms the anchor");
    assert!(
        approx(anchor.screen, center, 1e-9),
        "the anchor screen point is the viewport center"
    );
    let expected_canvas = Point::from((camera.x + center.x / zoom, camera.y + center.y / zoom));
    assert!(
        approx(anchor.canvas, expected_canvas, 1e-9),
        "the anchor canvas point is what the viewport center shows"
    );

    run_zoom_animation(&mut f);

    assert!(
        approx(point_at_screen(&mut f, center), anchor.canvas, 1e-9),
        "the anchor's canvas point ends back under the viewport center"
    );
}

#[test]
fn zoom_out_with_a_step_below_1_stops_at_the_max_zoom() {
    let mut f = Fixture::with_config(config("[zoom]\nstep = 0.5\n"));
    f.add_output(1, (1920, 1080));
    super::park_view(&mut f, Point::from((0.0, 0.0)), 0.5);

    for press in 1..=4 {
        f.state().execute_action(&Action::ZoomOut);
        let target = f
            .state()
            .zoom_target()
            .expect("the action arms a zoom target");
        assert!(
            target <= asciiwm::canvas::NATIVE_ZOOM,
            "press {press}: zoom target {target} is past the max zoom"
        );
        super::settle(&mut f);
    }
}

#[test]
fn zoom_in_with_a_step_below_1_stops_at_the_min_zoom() {
    let mut f = Fixture::with_config(config("[zoom]\nstep = 0.5\n"));
    f.add_output(1, (1920, 1080));
    super::park_view(&mut f, Point::from((0.0, 0.0)), 1.0);

    for press in 1..=8 {
        f.state().execute_action(&Action::ZoomIn);
        let target = f
            .state()
            .zoom_target()
            .expect("the action arms a zoom target");
        let min = f.state().min_zoom();
        assert!(
            target >= min,
            "press {press}: zoom target {target} is below the min zoom {min}"
        );
        super::settle(&mut f);
    }
}

fn tick_flight_asserting_each_move_redraws(f: &mut Fixture, output: &smithay::output::Output) {
    let view = || {
        let os = output_state(output);
        (os.camera, os.zoom)
    };
    for _ in 0..MAX_TICKS {
        let in_flight = {
            let os = output_state(output);
            os.camera_target.is_some() || os.zoom_target.is_some()
        };
        if !in_flight {
            return;
        }
        f.state().redraws_needed.clear();
        let before = view();
        f.state().tick_viewports(TICK);
        if view() != before {
            assert!(
                f.state().redraws_needed.contains(output)
                    || f.state().output_has_active_animations(output),
                "a tick moved the view and left nothing to compose it: {before:?} -> {:?}",
                view()
            );
        }
    }
    panic!("the flight did not land within {MAX_TICKS} ticks");
}

#[test]
fn the_tick_that_lands_a_zoom_reset_still_redraws_the_output() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().with_output_state(|os| os.zoom = 0.5);

    f.state().execute_action(&Action::ZoomReset);
    tick_flight_asserting_each_move_redraws(&mut f, &output);

    assert_eq!(f.state().zoom(), 1.0, "the reset lands on zoom 1");
}

#[test]
fn the_tick_that_lands_a_pan_still_redraws_the_output() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));

    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));
    let target = f
        .state()
        .camera_target()
        .expect("a pan sets a camera target");
    tick_flight_asserting_each_move_redraws(&mut f, &output);

    assert_eq!(f.state().camera(), target, "the pan lands on its target");
}

fn origin_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.zoom = 1.0;
    });
}

fn arm_distant_flight(f: &mut Fixture) {
    arm_distant_pan(f);
    f.state().with_output_state(|os| os.zoom_target = Some(2.0));
}

fn arm_distant_pan(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.camera_target = Some(Point::from((2000.0, 0.0)));
    });
}

fn configure_trace(
    f: &mut Fixture,
    id: ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) -> (usize, (i32, i32)) {
    let configures = &f.client(id).window(surface).configures_received;
    (
        configures.len(),
        configures
            .last()
            .expect("the client has been configured at least once")
            .1
            .size,
    )
}

fn one_window(f: &mut Fixture) -> (ClientId, wayland_client::protocol::wl_surface::WlSurface) {
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(f, id, "a", (400, 300));
    let window = window_by_app_id(f, "a").unwrap();
    origin_view(f);
    f.state()
        .map_window(StageWindow::Client(window), (400, 300), true);
    (id, surface)
}

#[test]
fn a_camera_flight_does_not_resize_the_window_a_resize_grab_just_took() {
    let mut f = Fixture::new();
    let (id, surface) = one_window(&mut f);
    let window = window_by_app_id(&mut f, "a").unwrap();

    arm_distant_flight(&mut f);
    assert!(
        f.state().camera_target().is_some(),
        "precondition: a camera flight is in progress when the grab installs"
    );

    let grab_at = Point::from((790.0, 450.0));
    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    assert!(
        f.state().start_compositor_resize_with_edge(
            &pointer,
            &window,
            grab_at,
            BTN_LEFT,
            serial,
            Some(xdg_toplevel::ResizeEdge::Right),
            false,
        ),
        "precondition: the resize grab installed"
    );
    motion(&mut f, grab_at);
    f.double_roundtrip(id);
    let before = configure_trace(&mut f, id, &surface);
    assert!(
        f.state().seat.get_pointer().unwrap().is_grabbed(),
        "precondition: the pointer is grabbed, so a warp reaches the grab \
         synchronously instead of taking the deferred branch"
    );

    for _ in 0..5 {
        f.state().tick_viewports(TICK);
    }
    f.double_roundtrip(id);

    assert_eq!(
        configure_trace(&mut f, id, &surface),
        before,
        "a motionless mouse resized nothing"
    );
    end_grab(&mut f);
}

#[test]
fn a_camera_flight_does_not_move_the_window_a_move_grab_just_took() {
    let mut f = Fixture::new();
    let (_id, _surface) = one_window(&mut f);
    let element = StageWindow::Client(window_by_app_id(&mut f, "a").unwrap());

    arm_distant_flight(&mut f);
    assert!(
        f.state().camera_target().is_some(),
        "precondition: a camera flight is in progress when the grab installs"
    );

    let grab_at = Point::from((600.0, 450.0));
    assert!(
        f.state().try_start_gesture_move(grab_at, false),
        "precondition: the move grab installed"
    );
    motion(&mut f, grab_at);
    assert!(
        f.state().seat.get_pointer().unwrap().is_grabbed(),
        "precondition: the pointer is grabbed, so a warp reaches the grab \
         synchronously instead of taking the deferred branch"
    );

    for _ in 0..5 {
        f.state().tick_viewports(TICK);
    }

    assert_eq!(
        f.state().stage.position_of_i32(&element),
        Some(Point::from((400, 300))),
        "a motionless mouse dragged nothing"
    );
    end_grab(&mut f);
}

#[test]
fn starting_a_client_resize_ends_the_camera_flight() {
    let mut f = Fixture::new();
    let (_id, _surface) = one_window(&mut f);
    let window = window_by_app_id(&mut f, "a").unwrap();

    arm_distant_flight(&mut f);
    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    assert!(f.state().start_compositor_resize_with_edge(
        &pointer,
        &window,
        Point::from((790.0, 450.0)),
        BTN_LEFT,
        serial,
        Some(xdg_toplevel::ResizeEdge::Right),
        false,
    ));

    assert!(f.state().camera_target().is_none(), "the pan is called off");
    assert!(f.state().zoom_target().is_none(), "and so is the zoom");
    end_grab(&mut f);
}

#[test]
fn starting_a_move_grab_ends_the_camera_flight() {
    let mut f = Fixture::new();
    let (_id, _surface) = one_window(&mut f);

    arm_distant_flight(&mut f);
    assert!(
        f.state()
            .try_start_gesture_move(Point::from((600.0, 450.0)), false)
    );

    assert!(f.state().camera_target().is_none(), "the pan is called off");
    assert!(f.state().zoom_target().is_none(), "and so is the zoom");
    end_grab(&mut f);
}

#[test]
fn starting_a_stand_in_resize_ends_the_camera_flight() {
    let config = config(
        r#"
        [mouse.anywhere]
        "super+left" = "resize-window"
    "#,
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");

    arm_distant_flight(&mut f);
    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    let held = ModifiersState {
        logo: true,
        ..Default::default()
    };
    assert!(
        f.state().try_suspended_button(
            &pointer,
            Point::from((790.0, 450.0)),
            BTN_LEFT,
            serial,
            held
        ),
        "precondition: the stand-in resize grab installed"
    );

    assert!(f.state().camera_target().is_none(), "the pan is called off");
    assert!(f.state().zoom_target().is_none(), "and so is the zoom");
    end_grab(&mut f);
    f.state().dismiss_suspended(sid);
}

#[test]
fn a_grab_install_ends_the_camera_flight_on_every_output() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);
    assert_eq!(
        f.state().active_output(),
        Some(out1),
        "precondition: the grab installs while the other output is inactive"
    );

    {
        let mut os = output_state(&out2);
        os.camera_target = Some(Point::from((2000.0, 0.0)));
        os.zoom_target = Some(2.0);
    }

    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    assert!(f.state().start_compositor_resize_with_edge(
        &pointer,
        &window,
        Point::from((790.0, 450.0)),
        BTN_LEFT,
        serial,
        Some(xdg_toplevel::ResizeEdge::Right),
        false,
    ));

    let os = output_state(&out2);
    assert!(
        os.camera_target.is_none() && os.zoom_target.is_none(),
        "the inactive output's flight is called off too"
    );
    drop(os);
    end_grab(&mut f);
}

#[test]
fn edge_pan_still_drives_the_camera_under_a_live_move_grab() {
    let mut f = Fixture::new();
    let out = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window), (400, 300), true);

    assert!(
        f.state()
            .try_start_gesture_move(Point::from((600.0, 450.0)), false)
    );
    motion(&mut f, Point::from((50.0, 500.0)));
    assert!(
        { output_state(&out).edge_pan_velocity }.is_some(),
        "precondition: the drag armed edge-pan"
    );

    let mut previous = f.state().camera().x;
    for _ in 0..3 {
        f.state().tick_viewports(TICK);
        let now = f.state().camera().x;
        assert!(
            now < previous,
            "the grab's own camera motion still runs, tick after tick"
        );
        previous = now;
    }
    end_grab(&mut f);
}

#[test]
fn a_wheel_zoom_during_an_edge_pan_drag_lets_both_carry_on() {
    let mut f = Fixture::with_config(config(
        r#"
        [mouse.on-window]
        "mod+middle" = "move-window"
    "#,
    ));
    let out = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);

    let mouse = FakeDevice::mouse();
    key_press(&mut f, KEY_LEFTMETA);
    pointer_to(&mut f, &mouse, Point::from((600.0, 450.0)));
    press(&mut f, &mouse, BTN_MIDDLE);
    pointer_to(&mut f, &mouse, Point::from((50.0, 500.0)));
    assert!(
        { output_state(&out).edge_pan_velocity }.is_some(),
        "precondition: the drag armed edge-pan"
    );

    let resting = f.state().zoom_target();
    wheel_notch_down(&mut f, &mouse);
    assert_ne!(
        f.state().zoom_target(),
        resting,
        "precondition: the notch armed a zoom-out"
    );

    let mut trace = Vec::new();
    for _ in 0..60 {
        f.state().last_animation_tick = Instant::now() - TICK;
        f.state().tick_all_animations();
        trace.push((f.state().camera().x, window_position(&mut f, &window).x));
    }

    for pair in trace[trace.len() - 10..].windows(2) {
        let ((camera_before, window_before), (camera_after, window_after)) = (pair[0], pair[1]);
        assert!(
            camera_before - camera_after >= 1.0,
            "the edge-pan keeps moving the camera: {camera_before} -> {camera_after}"
        );
        assert!(
            window_before - window_after >= 1,
            "and the dragged window with it: {window_before} -> {window_after}"
        );
    }
    assert_eq!(f.state().zoom_target(), None, "the zoom lands");

    release(&mut f, &mouse, BTN_MIDDLE);
    key_release(&mut f, KEY_LEFTMETA);
}

#[test]
fn a_press_on_the_canvas_catches_a_camera_flight() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    arm_distant_flight(&mut f);

    let mouse = FakeDevice::mouse();
    pointer_to(&mut f, &mouse, Point::from((600.0, 450.0)));
    press(&mut f, &mouse, BTN_LEFT);
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .with_grab(|_, g| g.is::<PanGrab>())
            .unwrap_or(false),
        "precondition: a press on empty canvas starts a PanGrab"
    );

    for _ in 0..10 {
        f.state().tick_viewports(TICK);
    }
    assert!(f.state().camera_target().is_none(), "the pan is called off");
    assert!(f.state().zoom_target().is_none(), "and so is the zoom");

    release(&mut f, &mouse, BTN_LEFT);
}

#[test]
fn a_wheel_zoom_under_a_held_still_pan_grab_lands() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let camera = Point::from((12345.678, -9876.543));
    f.state().with_output_state(|os| {
        os.camera = camera;
        os.zoom = 1.0;
    });

    let mouse = FakeDevice::mouse();
    key_press(&mut f, KEY_LEFTMETA);
    pointer_to(&mut f, &mouse, camera + Point::from((600.37, 450.71)));
    press(&mut f, &mouse, BTN_LEFT);
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .with_grab(|_, g| g.is::<PanGrab>())
            .unwrap_or(false),
        "precondition: mod+left started a PanGrab"
    );

    wheel_notch_down(&mut f, &mouse);
    let target = f
        .state()
        .zoom_target()
        .expect("precondition: the notch armed a zoom");
    assert!(target < 1.0, "precondition: the notch zooms out");

    run_zoom_animation(&mut f);
    assert_eq!(
        f.state().zoom(),
        target,
        "the zoom lands where the notch aimed it"
    );

    release(&mut f, &mouse, BTN_LEFT);
    key_release(&mut f, KEY_LEFTMETA);
}

const DRAG_OUT: Point<f64, Logical> = Point::new(60.5, 0.0);

#[test]
fn a_camera_flight_armed_after_a_resize_grab_does_not_resize_the_window() {
    let mut f = Fixture::new();
    let (id, surface) = one_window(&mut f);
    let window = window_by_app_id(&mut f, "a").unwrap();

    let grab_at = Point::from((790.0, 450.0));
    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    assert!(
        f.state().start_compositor_resize_with_edge(
            &pointer,
            &window,
            grab_at,
            BTN_LEFT,
            serial,
            Some(xdg_toplevel::ResizeEdge::Right),
            false,
        ),
        "precondition: the resize grab installed"
    );
    motion(&mut f, grab_at + DRAG_OUT);
    f.double_roundtrip(id);
    let before = configure_trace(&mut f, id, &surface);

    arm_distant_pan(&mut f);
    assert!(
        f.state().seat.get_pointer().unwrap().is_grabbed(),
        "precondition: the pointer is grabbed, so a warp reaches the grab \
         synchronously instead of taking the deferred branch"
    );
    for _ in 0..5 {
        f.state().tick_viewports(TICK);
    }
    f.double_roundtrip(id);

    assert!(
        f.state().camera().x > 100.0,
        "precondition: the flight moved the camera a long way — an unchanged \
         trace means nothing if nothing happened"
    );
    assert_eq!(
        configure_trace(&mut f, id, &surface),
        before,
        "the canvas slid under a held edge without resizing it"
    );
    end_grab(&mut f);
}

#[test]
fn a_zoom_flight_armed_after_a_resize_grab_does_not_rescale_the_window() {
    let mut f = Fixture::new();
    let (id, surface) = one_window(&mut f);
    let window = window_by_app_id(&mut f, "a").unwrap();

    let grab_at = Point::from((790.0, 450.0));
    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    assert!(
        f.state().start_compositor_resize_with_edge(
            &pointer,
            &window,
            grab_at,
            BTN_LEFT,
            serial,
            Some(xdg_toplevel::ResizeEdge::Right),
            false,
        ),
        "precondition: the resize grab installed"
    );
    motion(&mut f, grab_at + DRAG_OUT);
    f.double_roundtrip(id);
    let before = configure_trace(&mut f, id, &surface);
    assert_eq!(
        before.1,
        (460, 300),
        "precondition: the drag is displaced from the grab origin, so a zoom \
         change has something to rescale"
    );

    f.state().with_output_state(|os| os.zoom_target = Some(0.5));
    run_zoom_animation(&mut f);
    f.double_roundtrip(id);

    assert_eq!(
        f.state().zoom(),
        0.5,
        "precondition: the zoom flight actually ran"
    );
    assert_eq!(
        configure_trace(&mut f, id, &surface),
        before,
        "the drag stayed the size the hand made it, at the new zoom"
    );
    end_grab(&mut f);
}

#[test]
fn a_camera_flight_armed_after_a_pinned_resize_grab_does_not_resize_the_window() {
    let config = config(
        r#"
        [[window_rules]]
        app_id = "a"
        pinned_to_screen = true
        size = [400, 300]
    "#,
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    origin_view(&mut f);
    let window = window_by_app_id(&mut f, "a").unwrap();
    let site = f
        .state()
        .stage
        .pin_of(&window)
        .expect("precondition: the rule pinned the window to the screen")
        .screen_pos;

    let grab_at = Point::from((site.x as f64 + 390.0, site.y as f64 + 150.0));
    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    assert!(
        f.state().start_compositor_resize_with_edge(
            &pointer,
            &window,
            grab_at,
            BTN_LEFT,
            serial,
            Some(xdg_toplevel::ResizeEdge::Right),
            false,
        ),
        "precondition: the pinned resize grab installed"
    );
    motion(&mut f, grab_at + DRAG_OUT);
    f.double_roundtrip(id);
    let before = configure_trace(&mut f, id, &surface);

    arm_distant_pan(&mut f);
    for _ in 0..5 {
        f.state().tick_viewports(TICK);
    }
    f.double_roundtrip(id);

    assert!(
        f.state().camera().x > 100.0,
        "precondition: the flight moved the camera a long way — an unchanged \
         trace means nothing if nothing happened"
    );
    assert_eq!(
        configure_trace(&mut f, id, &surface),
        before,
        "a pinned window ignores the camera it is pinned away from"
    );
    end_grab(&mut f);
}

#[test]
fn a_camera_flight_armed_after_a_move_grab_still_carries_the_window() {
    let mut f = Fixture::new();
    let (_id, _surface) = one_window(&mut f);
    let element = StageWindow::Client(window_by_app_id(&mut f, "a").unwrap());

    let grab_at = Point::from((600.0, 450.0));
    assert!(
        f.state().try_start_gesture_move(grab_at, false),
        "precondition: the move grab installed"
    );
    motion(&mut f, grab_at);
    assert_eq!(
        f.state().stage.position_of_i32(&element),
        Some(Point::from((400, 300))),
        "precondition: the grab itself moved nothing"
    );

    arm_distant_pan(&mut f);
    for _ in 0..5 {
        f.state().tick_viewports(TICK);
    }

    let travelled = f.state().camera().x;
    assert!(
        travelled > 100.0,
        "precondition: the flight moved the camera a long way, not a hair"
    );
    let position = f.state().stage.position_of_i32(&element).unwrap();
    assert!(
        (position.x as f64 - (400.0 + travelled)).abs() <= 1.0,
        "the held window rode the camera to {travelled}, landing at {position:?}"
    );
    end_grab(&mut f);
}

const PAST_MOMENTUM_DEADLINE: Duration = Duration::from_millis(80);

fn pan_burst(f: &mut Fixture, output: &smithay::output::Output, first_time_ms: u32) {
    f.state()
        .drift_pan_on(Point::from((10.0, 0.0)), first_time_ms, output);
    f.state()
        .drift_pan_on(Point::from((10.0, 0.0)), first_time_ms + 10, output);
}

fn coasting(output: &smithay::output::Output) -> bool {
    output_state(output).momentum.coasting
}

#[test]
fn a_pan_burst_arms_the_momentum_timer_once() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    f.state().drift_pan(Point::from((10.0, 0.0)), 0);
    let armed = f.state().momentum_timer;
    assert!(
        armed.is_some(),
        "the first pan of the burst armed the timer"
    );
    let first_deadline = f.state().momentum_deadline.clone().unwrap().0;

    for n in 1..8 {
        f.state().drift_pan(Point::from((10.0, 0.0)), n * 5);
        assert_eq!(
            f.state().momentum_timer,
            armed,
            "pan {n} rode the timer already armed instead of re-registering one"
        );
    }

    assert!(
        f.state().momentum_deadline.clone().unwrap().0 > first_deadline,
        "the deadline is what the burst moves"
    );
}

#[test]
fn the_momentum_timer_fires_once_and_a_later_pan_re_arms_it() {
    let mut f = Fixture::new();
    let out = f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    pan_burst(&mut f, &out, 0);
    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);

    assert!(
        f.state().momentum_timer.is_none(),
        "the fired timer dropped itself"
    );
    assert!(
        f.state().momentum_deadline.is_none(),
        "and took its deadline with it"
    );
    assert!(
        coasting(&out),
        "the finger lift the touchpad never reported auto-launched momentum"
    );

    pan_burst(&mut f, &out, 100);
    assert!(
        !coasting(&out),
        "precondition: the new burst is live input again"
    );
    assert!(
        f.state().momentum_timer.is_some(),
        "the next burst arms a fresh timer"
    );

    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);
    assert!(
        coasting(&out),
        "and it fires, so auto-launch survives the first burst"
    );
}

#[test]
fn a_pan_on_an_inactive_output_auto_launches_momentum_there() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    assert_eq!(
        f.state().active_output(),
        Some(out1.clone()),
        "precondition: the panned output is not the active one"
    );

    pan_burst(&mut f, &out2, 0);
    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);

    assert!(coasting(&out2), "the output the hand panned coasts");
    assert!(
        !coasting(&out1),
        "and the active output, which was never panned, does not"
    );
}

#[test]
fn an_explicit_launch_leaves_the_armed_timer_to_collect_itself() {
    let mut f = Fixture::new();
    let out = f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    pan_burst(&mut f, &out, 0);
    f.state().launch_momentum();
    assert!(
        f.state().momentum_deadline.is_none(),
        "the lift took the pending auto-launch with it"
    );
    assert!(coasting(&out), "and launched momentum itself");

    output_state(&out).momentum.stop();
    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);

    assert!(
        f.state().momentum_timer.is_none(),
        "the orphaned timer collected itself"
    );
    assert!(
        !coasting(&out),
        "and did not launch a second time behind the lift"
    );
}

#[test]
fn cancelling_one_output_leaves_anothers_pending_launch_armed() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));

    pan_burst(&mut f, &out2, 0);
    assert!(
        f.state().momentum_deadline.is_some(),
        "precondition: a launch is pending on the second output"
    );

    f.state().cancel_animations_on(&out1);
    assert!(
        f.state().momentum_deadline.is_some(),
        "a cancel on the other output leaves it armed"
    );

    f.state().cancel_animations_on(&out2);
    assert!(
        f.state().momentum_deadline.is_none(),
        "its own output's cancel disarms it"
    );

    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);
    assert!(
        !coasting(&out2),
        "so the cancelled burst never coasts after the fact"
    );
}

#[test]
fn launching_one_output_leaves_anothers_pending_launch_armed() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    assert_eq!(
        f.state().active_output(),
        Some(out1.clone()),
        "precondition: the lift below lands on the output that was never panned"
    );

    pan_burst(&mut f, &out2, 0);
    assert!(
        f.state().momentum_deadline.is_some(),
        "precondition: a launch is pending on the second output"
    );

    f.state().launch_momentum();
    assert!(
        f.state().momentum_deadline.is_some(),
        "a lift on the other output leaves it armed"
    );

    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);
    assert!(
        coasting(&out2),
        "so the burst still gets the auto-launch it was waiting for"
    );
}

const RIGHT_DRAG_FOCUSES_NEAREST: &str = r#"
[mouse.on-canvas]
"right" = "focus-nearest"
"#;

const MIDDLE_DRAG_PANS: &str = r#"
[mouse.on-canvas]
"middle" = "pan-viewport"
"#;

const TABLET_ON_SECOND_OUTPUT: &str = r#"
[input.tablet]
map_to_output = "HEADLESS-2"
"#;

fn trackpad_fling(f: &mut Fixture) {
    let touchpad = FakeDevice::touchpad();
    for time in [20_000, 20_004, 20_008] {
        trackpad_scroll_axes_at(f, &touchpad, (None, Some(30.0)), time);
    }
    trackpad_scroll_lift_at(f, &touchpad, 20_012);
}

fn comes_to_rest(f: &mut Fixture, output: &smithay::output::Output) -> bool {
    for _ in 0..MAX_TICKS {
        if !f.state().output_has_active_animations(output) {
            return true;
        }
        f.state().tick_viewports(TICK);
    }
    false
}

#[test]
fn a_fling_after_a_pan_another_drag_took_over_coasts_and_comes_to_rest() {
    let mut f = Fixture::with_config(config(RIGHT_DRAG_FOCUSES_NEAREST));
    let output = f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    let mouse = FakeDevice::mouse();
    pointer_to(&mut f, &mouse, Point::from((600.0, 450.0)));
    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion(&mut f, &mouse, Point::from((40.0, 0.0)));
    press(&mut f, &mouse, BTN_RIGHT);
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .with_grab(|_, g| g.is::<NavigateGrab>())
            .unwrap_or(false),
        "precondition: the right press took the grab over from the pan"
    );
    release(&mut f, &mouse, BTN_RIGHT);
    release(&mut f, &mouse, BTN_LEFT);

    trackpad_fling(&mut f);
    let lifted_at = f.state().camera();
    assert!(comes_to_rest(&mut f, &output), "the fling comes to rest");
    assert_ne!(
        f.state().camera(),
        lifted_at,
        "after coasting the camera on"
    );
}

#[test]
fn a_pan_released_after_a_pen_made_another_output_active_flings_where_it_panned() {
    let mut f = Fixture::with_config(config(TABLET_ON_SECOND_OUTPUT));
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    origin_view(&mut f);
    let pen = FakeDevice::tablet();
    tablet_added(&mut f, &pen);

    let mouse = FakeDevice::mouse();
    pointer_to(&mut f, &mouse, Point::from((600.0, 450.0)));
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

    let released_at = output_state(&out1).camera;
    assert!(comes_to_rest(&mut f, &out1), "the fling comes to rest");
    assert_ne!(
        output_state(&out1).camera,
        released_at,
        "after coasting the panned camera on"
    );
}

#[test]
fn a_pan_taking_over_from_another_pan_still_holds_the_camera() {
    let mut f = Fixture::with_config(config(MIDDLE_DRAG_PANS));
    let output = f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    let mouse = FakeDevice::mouse();
    pointer_to(&mut f, &mouse, Point::from((600.0, 450.0)));
    press(&mut f, &mouse, BTN_LEFT);
    press(&mut f, &mouse, BTN_MIDDLE);
    assert_eq!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .with_grab(|_, g| g.is::<PanGrab>().then(|| g.start_data().button))
            .flatten(),
        Some(BTN_MIDDLE),
        "precondition: the middle press started a pan of its own"
    );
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
fn momentum_under_a_pan_held_still_is_no_animation() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    let mouse = FakeDevice::mouse();
    pointer_to(&mut f, &mouse, Point::from((600.0, 450.0)));
    press(&mut f, &mouse, BTN_LEFT);
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .with_grab(|_, g| g.is::<PanGrab>())
            .unwrap_or(false),
        "precondition: a press on empty canvas starts a PanGrab"
    );
    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 1_000);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 1_010);
    std::thread::sleep(PAST_MOMENTUM_DEADLINE);
    f.pump(1);
    assert_ne!(
        output_state(&output).momentum.velocity,
        Point::from((0.0, 0.0)),
        "precondition: momentum auto-launched under the still hand"
    );

    assert!(
        !f.state().output_has_active_animations(&output),
        "momentum the hand holds back is no animation"
    );

    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 2_000);
    pointer_relative_motion_at(&mut f, &mouse, Point::from((40.0, 0.0)), 2_010);
    release(&mut f, &mouse, BTN_LEFT);
    let released_at = f.state().camera();
    assert!(comes_to_rest(&mut f, &output), "the fling comes to rest");
    assert_ne!(
        f.state().camera(),
        released_at,
        "after coasting the camera on"
    );
}

#[test]
fn a_coast_a_new_burst_stopped_is_no_animation_before_the_burst_launches() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));

    pan_burst(&mut f, &output, 0);
    f.state().launch_momentum_on(&output);
    assert!(coasting(&output), "precondition: the output coasts");

    pan_burst(&mut f, &output, 100);
    assert!(
        !coasting(&output),
        "precondition: the new burst stopped the coast"
    );
    assert_ne!(
        output_state(&output).momentum.velocity,
        Point::from((0.0, 0.0)),
        "precondition: and left its velocity behind"
    );
    assert!(
        f.state().momentum_deadline.is_some(),
        "precondition: the burst's auto-launch is still pending"
    );

    assert!(
        !f.state().output_has_active_animations(&output),
        "a velocity nothing ticks is no animation"
    );
}

#[test]
fn fullscreen_mid_pan_grab_freezes_the_camera_and_release_banks_no_fling() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    f.state().with_output_state(|os| {
        os.camera = Point::from((120.3, 45.7));
        os.zoom = 1.0;
    });
    f.state()
        .map_window(StageWindow::Client(window.clone()), (3000, 3000), true);
    let pre_fullscreen_camera = f.state().camera();

    let device = FakeDevice::mouse();
    pointer_to(&mut f, &device, Point::from((200.0, 100.0)));
    press(&mut f, &device, BTN_LEFT);
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .with_grab(|_, g| g.is::<PanGrab>())
            .unwrap_or(false),
        "precondition: a press on empty canvas starts a PanGrab"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    let parked_camera = f.state().camera();
    assert_ne!(
        parked_camera, pre_fullscreen_camera,
        "precondition: the park rounded the camera to a different value"
    );
    assert_eq!(
        window_position(&mut f, &window),
        parked_camera.to_i32_round(),
        "precondition: the fullscreen park mapped the window at the camera origin"
    );

    pointer_relative_motion_at(&mut f, &device, Point::from((80.0, -40.0)), 1_000);
    pointer_relative_motion_at(&mut f, &device, Point::from((-30.0, 90.0)), 1_010);
    assert_eq!(
        f.state().camera(),
        parked_camera,
        "further drag motion after fullscreen lands must not move the locked camera"
    );
    assert_eq!(
        window_position(&mut f, &window),
        parked_camera.to_i32_round(),
        "and the window must stay exactly where the park put it"
    );

    release(&mut f, &device, BTN_LEFT);
    f.state().tick_all_animations();
    assert!(
        !coasting(&output),
        "the release must bank no momentum for a drag that only ran while frozen"
    );
    assert_eq!(
        f.state().camera(),
        parked_camera,
        "no fling appeared on release"
    );

    f.state().exit_fullscreen_on(&output);
    assert_eq!(
        f.state().camera(),
        pre_fullscreen_camera,
        "exiting restores the camera the drag was interrupted at, not the rounded park value"
    );
}

#[test]
fn a_live_pan_grabs_pointer_does_not_drift_once_fullscreen_locks_the_camera() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window.clone()), (3000, 3000), true);

    let device = FakeDevice::mouse();
    pointer_to(&mut f, &device, Point::from((500.0, 500.0)));
    press(&mut f, &device, BTN_LEFT);
    f.state().enter_fullscreen(&window, Some(output.clone()));

    let delta = Point::from((30.0, -15.0));
    let before1 = f.state().seat.get_pointer().unwrap().current_location();
    pointer_relative_motion(&mut f, &device, delta);
    let after1 = f.state().seat.get_pointer().unwrap().current_location();
    assert!(
        approx(after1 - before1, delta, 1e-6),
        "the cursor must track the hand exactly while the camera is locked"
    );

    let before2 = after1;
    pointer_relative_motion(&mut f, &device, delta);
    let after2 = f.state().seat.get_pointer().unwrap().current_location();
    assert!(
        approx(after2 - before2, delta, 1e-6),
        "a second motion must not compound an extra offset carried over from the first"
    );

    release(&mut f, &device, BTN_LEFT);
    f.state().exit_fullscreen_on(&output);
}

#[test]
fn panning_output_b_still_works_while_output_a_is_fullscreen() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));

    let id = f.add_client();
    map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    f.state().enter_fullscreen(&window, Some(out1.clone()));
    let out1_parked = { output_state(&out1).camera };

    {
        let mut os = output_state(&out2);
        os.camera = Point::from((50_000.0, 50_000.0));
        os.zoom = 1.0;
    }
    f.state().focused_output = Some(out2.clone());

    let device = FakeDevice::mouse();
    pointer_to(&mut f, &device, Point::from((50_100.0, 50_100.0)));
    press(&mut f, &device, BTN_LEFT);
    let grab_output = f
        .state()
        .seat
        .get_pointer()
        .unwrap()
        .with_grab(|_, g| g.downcast_ref::<PanGrab>().map(|p| p.pan.output.clone()))
        .flatten();
    assert_eq!(
        grab_output,
        Some(out2.clone()),
        "precondition: the press pinned the grab to output B"
    );

    let out2_before = { output_state(&out2).camera };
    pointer_relative_motion(&mut f, &device, Point::from((60.0, 40.0)));

    assert_ne!(
        { output_state(&out2).camera },
        out2_before,
        "output B's camera must still move — the fullscreen lock is per-output"
    );
    assert_eq!(
        { output_state(&out1).camera },
        out1_parked,
        "output A's parked camera must stay put; a global guard would be the real regression"
    );

    release(&mut f, &device, BTN_LEFT);
    f.state().exit_fullscreen_on(&out1);
}

#[test]
fn a_touch_pan_in_flight_goes_inert_once_fullscreen_locks_the_camera() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window.clone()), (3000, 3000), true);

    touch_down(&mut f, Point::from((500.0, 500.0)), 0);
    touch_motion(&mut f, Point::from((500.0, 480.0)), 0);
    touch_motion(&mut f, Point::from((500.0, 440.0)), 0);
    assert_ne!(
        f.state().camera(),
        Point::from((0.0, 0.0)),
        "precondition: the touch drag is really panning before fullscreen lands"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    let parked_camera = f.state().camera();

    touch_motion(&mut f, Point::from((500.0, 400.0)), 0);
    touch_motion(&mut f, Point::from((500.0, 350.0)), 0);
    assert_eq!(
        f.state().camera(),
        parked_camera,
        "touch motion after fullscreen lands must not move the locked camera"
    );
    assert_eq!(
        window_position(&mut f, &window),
        parked_camera.to_i32_round(),
        "the window must stay exactly where the park put it"
    );

    touch_up(&mut f, 0);
    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_touch_pinch_in_flight_goes_inert_once_fullscreen_locks_the_zoom() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window.clone()), (3000, 3000), true);

    touch_down(&mut f, Point::from((300.0, 500.0)), 0);
    touch_down(&mut f, Point::from((900.0, 500.0)), 1);
    touch_motion(&mut f, Point::from((360.0, 500.0)), 0);
    touch_motion(&mut f, Point::from((840.0, 500.0)), 1);
    touch_motion(&mut f, Point::from((420.0, 500.0)), 0);
    touch_motion(&mut f, Point::from((780.0, 500.0)), 1);
    touch_motion(&mut f, Point::from((480.0, 500.0)), 0);
    touch_motion(&mut f, Point::from((720.0, 500.0)), 1);
    assert_ne!(
        f.state().zoom(),
        1.0,
        "precondition: the touch pinch is really zooming before fullscreen lands"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    let parked_camera = f.state().camera();
    let parked_zoom = f.state().zoom();

    touch_motion(&mut f, Point::from((540.0, 500.0)), 0);
    touch_motion(&mut f, Point::from((660.0, 500.0)), 1);
    touch_motion(&mut f, Point::from((570.0, 500.0)), 0);
    touch_motion(&mut f, Point::from((630.0, 500.0)), 1);
    assert_eq!(
        f.state().zoom(),
        parked_zoom,
        "pinch motion after fullscreen lands must not move the locked zoom"
    );
    assert_eq!(
        f.state().camera(),
        parked_camera,
        "nor the locked camera — apply_zoom re-anchors it on every engaged frame"
    );
    assert_eq!(
        window_position(&mut f, &window),
        parked_camera.to_i32_round(),
        "the window must stay exactly where the park put it"
    );

    touch_up(&mut f, 0);
    touch_up(&mut f, 1);
    f.state().exit_fullscreen_on(&output);
}

#[test]
fn edge_pan_goes_inert_on_a_fullscreen_output() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    f.state().enter_fullscreen(&window, Some(output.clone()));

    {
        let mut os = output_state(&output);
        os.edge_pan_velocity = Some(Point::from((-400.0, 0.0)));
        os.edge_pan_screen_pos = Some(Point::from((0.0, 500.0)));
    }

    let camera_before = f.state().camera();
    let pointer_before = f.state().seat.get_pointer().unwrap().current_location();

    f.state().tick_viewports(TICK);

    assert_eq!(
        f.state().camera(),
        camera_before,
        "edge-pan must not move a fullscreen output's locked camera"
    );
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        pointer_before,
        "with nothing to compensate for, the warp must not run either"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn arming_a_zoom_target_on_a_fullscreen_output_gets_cleared_not_ignored() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    f.state().enter_fullscreen(&window, Some(output.clone()));

    f.state().zoom_to_anchored(0.5);
    assert!(
        f.state().zoom_target().is_some(),
        "precondition: arming a target is not itself guarded"
    );

    f.state().disarm_view_flight_on_fullscreen(&output);
    assert!(
        f.state().zoom_target().is_none(),
        "the per-tick disarm cleared the target rather than leaving it stuck"
    );
    assert!(f.state().camera_target().is_none());
    assert_eq!(f.state().zoom(), 1.0, "zoom itself never left the park");

    f.state().zoom_to_anchored(0.5);
    f.state().tick_all_animations();
    assert!(
        f.state().zoom_target().is_none(),
        "udev's per-output tick disarms it the same way"
    );
    assert_eq!(f.state().zoom(), 1.0);

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_fit_released_by_the_window_tick_moves_the_camera_in_that_same_tick() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window.clone()), (1500, 800), false);
    tick_until_settled(&mut f);
    origin_view(&mut f);

    f.state().fit_window(&window);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    let (staged_camera, staged_zoom) = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    f.state().with_output_state(|os| {
        assert!(
            os.camera_target.is_none() && os.zoom_target.is_none(),
            "the fit's move is still parked on the window, not armed"
        );
    });

    f.state().last_animation_tick = Instant::now() - TICK;
    f.state().tick_all_animations();

    let (camera, zoom) = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    assert!(
        camera != staged_camera || zoom != staged_zoom,
        "the tick that released the fit's view also moved it"
    );
}

#[test]
fn a_camera_flight_on_an_inactive_output_advances_without_moving_the_pointer() {
    let mut f = Fixture::new();
    let a = f.add_output(1, (1920, 1080));
    let b = f.add_output(2, (1920, 1080));
    f.state().focused_output = Some(a.clone());
    assert_eq!(
        f.state().active_output(),
        Some(a.clone()),
        "precondition: the flight below is on the output the pointer is not on"
    );

    for (output, camera) in [(&a, (0.0, 0.0)), (&b, (5000.0, 0.0))] {
        let mut os = output_state(output);
        os.camera = Point::from(camera);
        os.zoom = 1.0;
        os.camera_target = None;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
        os.momentum.stop();
    }
    let target = Point::from((9000.0, 0.0));
    output_state(&b).camera_target = Some(target);

    let camera_a = { output_state(&a).camera };
    let camera_b = { output_state(&b).camera };
    let pointer = f.state().seat.get_pointer().unwrap().current_location();

    f.state().last_animation_tick = Instant::now() - TICK;
    f.state().tick_all_animations();

    let moved = { output_state(&b).camera }.x - camera_b.x;
    assert!(
        moved >= 1.0,
        "the inactive output's camera flew toward its target, moved {moved}"
    );
    assert_eq!(
        { output_state(&a).camera },
        camera_a,
        "the active output, which was never aimed anywhere, stayed put"
    );
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        pointer,
        "only the active output's steps warp the pointer"
    );
}

fn cursor_edge_pan_tick_at(x: f64) -> f64 {
    let mut f = Fixture::with_config(config(
        r#"
        [navigation.edge_pan]
        cursor_pan = true
        cursor_zone = 200.0
    "#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    motion(&mut f, Point::from((x, 500.0)));
    f.state().refresh_cursor_edge_pan();
    let before = f.state().camera().x;
    f.state().tick_viewports(TICK);
    f.state().camera().x - before
}

#[test]
fn bare_cursor_edge_pan_is_slower_just_inside_the_zone_than_at_the_edge() {
    let shallow = cursor_edge_pan_tick_at(190.0).abs();
    let at_edge = cursor_edge_pan_tick_at(0.0).abs();
    assert!(shallow > 0.0, "precondition: the cursor zone pans");
    assert!(shallow < at_edge, "{shallow} should be below {at_edge}");
    assert!(
        (shallow - 0.20075 * PX_PER_UNIT_PER_TICK).abs() < 1e-9,
        "shallow tick moved {shallow}"
    );
}

fn cursor_edge_pan_tick_below_a_panel(pos: (f64, f64)) -> Point<f64, Logical> {
    let mut f = Fixture::with_config(config(
        r#"
        [navigation.edge_pan]
        cursor_pan = true
        cursor_zone = 200.0
    "#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_top_panel(&mut f, id, 100);
    origin_view(&mut f);
    motion(&mut f, Point::from(pos));
    f.state().refresh_cursor_edge_pan();
    let before = f.state().camera();
    f.state().tick_viewports(TICK);
    let after = f.state().camera();
    Point::from((after.x - before.x, after.y - before.y))
}

#[test]
fn bare_cursor_below_a_top_panel_pans_at_speed_max_across_the_band() {
    for y in [100.0, 101.0, 200.0, 299.0] {
        let moved = cursor_edge_pan_tick_below_a_panel((960.0, y));
        assert!(
            approx(
                moved,
                Point::from((0.0, -10.0 * PX_PER_UNIT_PER_TICK)),
                1e-9
            ),
            "at y {y} the camera moved {moved:?}"
        );
    }
    for (y, place) in [(50.0, "over the panel"), (300.5, "past the band")] {
        let moved = cursor_edge_pan_tick_below_a_panel((960.0, y));
        assert_eq!(
            moved,
            Point::from((0.0, 0.0)),
            "{place} the camera moved {moved:?}"
        );
    }
}

#[test]
fn bare_cursor_below_a_top_panel_still_ramps_at_the_bare_bottom_edge() {
    let shallow = cursor_edge_pan_tick_below_a_panel((960.0, 1079.0 - 190.0));
    let at_edge = cursor_edge_pan_tick_below_a_panel((960.0, 1079.0));
    assert!(
        approx(
            shallow,
            Point::from((0.0, 0.20075 * PX_PER_UNIT_PER_TICK)),
            1e-9
        ),
        "shallow tick moved {shallow:?}"
    );
    assert!(
        approx(
            at_edge,
            Point::from((0.0, 10.0 * PX_PER_UNIT_PER_TICK)),
            1e-9
        ),
        "edge tick moved {at_edge:?}"
    );
}

#[test]
fn bare_cursor_at_a_fractional_scale_ramps_at_the_bare_right_edge() {
    let mut f = Fixture::with_config(config(
        r#"
        [navigation.edge_pan]
        cursor_pan = true
        cursor_zone = 200.0
    "#,
    ));
    f.add_output_scaled(1, (1920, 1080), 1.75);
    origin_view(&mut f);
    motion(&mut f, Point::from((906.0, 300.0)));
    f.state().refresh_cursor_edge_pan();
    let before = f.state().camera().x;
    f.state().tick_viewports(TICK);
    let moved = f.state().camera().x - before;
    assert!(
        (moved - 0.20075 * PX_PER_UNIT_PER_TICK).abs() < 1e-9,
        "shallow tick moved {moved}"
    );
}

#[test]
fn window_drag_edge_pan_moves_the_camera_by_the_ramp_value_in_speed_units() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window), (400, 300), true);
    assert!(
        f.state()
            .try_start_gesture_move(Point::from((600.0, 450.0)), false)
    );
    motion(&mut f, Point::from((50.0, 500.0)));

    let before = f.state().camera();
    f.state().tick_viewports(TICK);
    let after = f.state().camera();
    end_grab(&mut f);

    assert!(
        approx(
            Point::from((after.x - before.x, after.y - before.y)),
            Point::from((-2.75 * PX_PER_UNIT_PER_TICK, 0.0)),
            1e-9
        ),
        "camera moved by ({}, {})",
        after.x - before.x,
        after.y - before.y
    );
}

fn window_drag_held_in_the_left_edge_zone() -> Fixture {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window), (400, 300), true);
    assert!(
        f.state()
            .try_start_gesture_move(Point::from((600.0, 450.0)), false)
    );
    motion(&mut f, Point::from((50.0, 500.0)));
    f
}

fn touch_drag_held_in_the_left_edge_zone() -> Fixture {
    let mut f = Fixture::new();
    let out = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window), (400, 300), true);

    let slot = smithay::backend::input::TouchSlot::from(Some(0));
    let at = Point::from((600.0, 450.0));
    let start = smithay::input::touch::GrabStartData {
        focus: None,
        slot,
        location: at,
    };
    let grab = f
        .state()
        .build_touch_move_grab(at, start, out, 1, false)
        .expect("a window under the finger");
    let touch = f.state().seat.get_touch().unwrap();
    touch.set_grab(f.state(), grab, SERIAL_COUNTER.next_serial());
    touch.motion(
        f.state(),
        None,
        &smithay::input::touch::MotionEvent {
            slot,
            location: Point::from((50.0, 500.0)),
            time: InputTime::from_millis(0),
        },
    );
    f
}

fn camera_x_travel(f: &mut Fixture, ticks: &[Duration]) -> f64 {
    let before = f.state().camera().x;
    for &dt in ticks {
        f.state().tick_viewports(dt);
    }
    f.state().camera().x - before
}

#[test]
fn window_drag_edge_pan_travels_the_same_over_split_ticks() {
    let mut whole = window_drag_held_in_the_left_edge_zone();
    let mut split = window_drag_held_in_the_left_edge_zone();
    let one = camera_x_travel(&mut whole, &[Duration::from_millis(16)]);
    let four = camera_x_travel(&mut split, &[Duration::from_millis(4); 4]);
    assert!(one < 0.0, "precondition: the drag pans left");
    assert!(
        (one - four).abs() < 1e-9,
        "one tick {one}, four ticks {four}"
    );
}

#[test]
fn bare_cursor_edge_pan_travels_the_same_over_split_ticks() {
    let travel = |ticks: &[Duration]| {
        let mut f = Fixture::with_config(config(
            r#"
            [navigation.edge_pan]
            cursor_pan = true
            cursor_zone = 200.0
        "#,
        ));
        f.add_output(1, (1920, 1080));
        origin_view(&mut f);
        motion(&mut f, Point::from((50.0, 500.0)));
        f.state().refresh_cursor_edge_pan();
        camera_x_travel(&mut f, ticks)
    };
    let one = travel(&[Duration::from_millis(16)]);
    let four = travel(&[Duration::from_millis(4); 4]);
    assert!(one < 0.0, "precondition: the cursor pans left");
    assert!(
        (one - four).abs() < 1e-9,
        "one tick {one}, four ticks {four}"
    );
}

#[test]
fn touch_drag_edge_pan_travels_the_same_over_split_ticks() {
    let mut whole = touch_drag_held_in_the_left_edge_zone();
    let mut split = touch_drag_held_in_the_left_edge_zone();
    let one = camera_x_travel(&mut whole, &[Duration::from_millis(16)]);
    let four = camera_x_travel(&mut split, &[Duration::from_millis(4); 4]);
    assert!(one < 0.0, "precondition: the touch drag pans left");
    assert!(
        (one - four).abs() < 1e-9,
        "one tick {one}, four ticks {four}"
    );
}

#[test]
fn edge_pan_travels_the_same_in_a_second_at_60_and_144_ticks_per_second() {
    let mut at_60 = window_drag_held_in_the_left_edge_zone();
    let mut at_144 = window_drag_held_in_the_left_edge_zone();
    let slow = camera_x_travel(&mut at_60, &[Duration::from_secs_f64(1.0 / 60.0); 60]);
    let fast = camera_x_travel(&mut at_144, &[Duration::from_secs_f64(1.0 / 144.0); 144]);
    assert!(slow < 0.0, "precondition: the drag pans left");
    assert!(
        (slow - fast).abs() < slow.abs() * 1e-6,
        "60 Hz travelled {slow}, 144 Hz travelled {fast}"
    );
}

#[test]
fn a_zero_length_tick_does_not_edge_pan() {
    let mut f = window_drag_held_in_the_left_edge_zone();
    assert_eq!(camera_x_travel(&mut f, &[Duration::ZERO]), 0.0);
}

#[test]
fn window_drag_pointer_keeps_its_screen_position_across_uneven_ticks() {
    let mut f = window_drag_held_in_the_left_edge_zone();
    let screen_pos = |f: &mut Fixture| {
        let location = f.state().seat.get_pointer().unwrap().current_location();
        let camera = f.state().camera();
        let zoom = f.state().zoom();
        Point::<f64, Logical>::from((
            (location.x - camera.x) * zoom,
            (location.y - camera.y) * zoom,
        ))
    };
    let before = screen_pos(&mut f);
    for ms in [3, 16, 7, 33] {
        f.state().tick_viewports(Duration::from_millis(ms));
        let now = screen_pos(&mut f);
        assert!(
            approx(now, before, 1e-6),
            "after a {ms} ms tick the pointer sits at {now:?}, not {before:?}"
        );
    }
}

const CURSOR_PAN_ON: &str = "[navigation.edge_pan]\ncursor_pan = true\ncursor_zone = 200.0\n";
const CURSOR_PAN_OFF: &str = "[navigation.edge_pan]\ncursor_pan = false\ncursor_zone = 200.0\n";

fn bare_cursor_resting_at_the_left_edge(toml: &str) -> Fixture {
    let mut f = Fixture::with_config(config(toml));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    motion(&mut f, Point::from((50.0, 500.0)));
    f.state().refresh_cursor_edge_pan();
    f
}

fn reload(f: &mut Fixture, toml: &str) {
    f.state().reload_config_from_contents(toml);
    f.state().pending_mode_changes.clear();
}

fn refreshed_tick_travel(f: &mut Fixture) -> f64 {
    let before = f.state().camera().x;
    f.state().last_animation_tick = Instant::now() - TICK;
    f.state().tick_all_animations();
    f.state().camera().x - before
}

#[test]
fn a_reload_turning_cursor_pan_on_pans_a_resting_cursor() {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_OFF);
    reload(&mut f, CURSOR_PAN_ON);
    assert!(refreshed_tick_travel(&mut f) < 0.0);
}

#[test]
fn a_reload_turning_cursor_pan_off_stops_an_armed_cursor_pan() {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_ON);
    reload(&mut f, CURSOR_PAN_OFF);
    assert_eq!(refreshed_tick_travel(&mut f), 0.0, "armed pan stopped");
    assert_eq!(refreshed_tick_travel(&mut f), 0.0, "and stays off");
}

#[test]
fn a_reload_of_another_key_keeps_a_cursor_pan_toggled_off() {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_ON);
    f.state().execute_action(&Action::ToggleCursorPan);
    reload(
        &mut f,
        "[navigation.edge_pan]\ncursor_pan = true\ncursor_zone = 150.0\n",
    );
    assert_eq!(refreshed_tick_travel(&mut f), 0.0);
}

#[test]
fn a_reload_of_another_key_keeps_a_cursor_pan_toggled_on() {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_OFF);
    f.state().execute_action(&Action::ToggleCursorPan);
    reload(
        &mut f,
        "[navigation.edge_pan]\ncursor_pan = false\ncursor_zone = 150.0\n",
    );
    assert!(refreshed_tick_travel(&mut f) < 0.0);
}

#[test]
fn a_broken_reload_leaves_the_cursor_pan_switch_alone() {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_ON);
    f.state().execute_action(&Action::ToggleCursorPan);
    reload(&mut f, "not [valid toml");
    assert_eq!(refreshed_tick_travel(&mut f), 0.0);
}

#[test]
fn toggle_cursor_pan_on_pans_a_resting_cursor() {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_OFF);
    f.state().execute_action(&Action::ToggleCursorPan);
    assert!(refreshed_tick_travel(&mut f) < 0.0);
}

#[test]
fn toggle_cursor_pan_off_stops_an_armed_cursor_pan() {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_ON);
    f.state().execute_action(&Action::ToggleCursorPan);
    assert_eq!(refreshed_tick_travel(&mut f), 0.0);
}

#[test]
fn toggle_cursor_pan_off_leaves_a_window_drags_pan_running() {
    let mut f = window_drag_held_in_the_left_edge_zone();
    f.state().execute_action(&Action::ToggleCursorPan);
    f.state().execute_action(&Action::ToggleCursorPan);
    assert!(camera_x_travel(&mut f, &[TICK]) < 0.0);
}

#[test]
fn a_reload_turning_cursor_pan_off_leaves_a_window_drags_pan_running() {
    let mut f = window_drag_held_in_the_left_edge_zone();
    reload(&mut f, CURSOR_PAN_ON);
    reload(&mut f, CURSOR_PAN_OFF);
    assert!(camera_x_travel(&mut f, &[TICK]) < 0.0);
}

fn resting_cursor_frame(f: &mut Fixture) -> f64 {
    let before = f.state().camera().x;
    f.state().refresh_cursor_edge_pan();
    f.state().tick_viewports(TICK);
    f.state().camera().x - before
}

#[test]
fn a_pan_key_flight_under_a_resting_cursor_pans_on_and_lands_shifted() {
    const FRAMES: usize = 60;
    let mut alone = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_ON);
    let edge_pan: f64 = (0..FRAMES).map(|_| resting_cursor_frame(&mut alone)).sum();

    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_ON);
    f.state()
        .execute_action(&Action::PanViewport(Direction::Left));
    let target = f
        .state()
        .camera_target()
        .expect("precondition: the pan key flies");
    assert!(
        zoom_anchor(&mut f).is_none(),
        "precondition: a flight with a target and no anchor"
    );

    for frame in 0..FRAMES {
        let travel = resting_cursor_frame(&mut f);
        assert!(
            travel <= -1.0,
            "frame {frame}: the camera moves a whole px: {travel}"
        );
    }
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((960.0, 500.0)));
    assert!(
        { output_state(&f.state().active_output().unwrap()).edge_pan_velocity }.is_none(),
        "precondition: the cursor left the zone"
    );
    settle(&mut f);

    assert!(
        approx(
            f.state().camera(),
            target + Point::from((edge_pan, 0.0)),
            1e-6
        ),
        "the flight lands shifted by the edge-pan: {:?}, wanted {:?} moved by {edge_pan}",
        f.state().camera(),
        target
    );
}

fn bare_cursor_at_the_edge_with_a_button_held() -> Fixture {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_ON);
    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    assert!(
        f.state().seat.get_pointer().unwrap().is_grabbed(),
        "the held button installed a click grab"
    );
    f
}

#[test]
fn toggle_cursor_pan_off_under_a_held_button_stops_the_pan_after_release() {
    let mut f = bare_cursor_at_the_edge_with_a_button_held();
    f.state().execute_action(&Action::ToggleCursorPan);
    release(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    assert_eq!(refreshed_tick_travel(&mut f), 0.0);
}

#[test]
fn a_reload_turning_cursor_pan_off_under_a_held_button_stops_the_pan_after_release() {
    let mut f = bare_cursor_at_the_edge_with_a_button_held();
    reload(&mut f, CURSOR_PAN_OFF);
    release(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    assert_eq!(refreshed_tick_travel(&mut f), 0.0);
}

const TAP_TOGGLES_CURSOR_PAN: &str = "[touch.anywhere]\n\"1-finger-tap\" = \"toggle-cursor-pan\"\n";

fn tap_away_from_the_cursor(f: &mut Fixture) {
    touch_down(f, Point::from((1000.0, 500.0)), 0);
    touch_up(f, 0);
}

#[test]
fn a_touch_tap_bound_to_toggle_cursor_pan_turns_it_on() {
    let mut f =
        bare_cursor_resting_at_the_left_edge(&format!("{CURSOR_PAN_OFF}{TAP_TOGGLES_CURSOR_PAN}"));
    tap_away_from_the_cursor(&mut f);
    assert!(refreshed_tick_travel(&mut f) < 0.0);
}

#[test]
fn a_touch_tap_bound_to_toggle_cursor_pan_stops_an_armed_cursor_pan() {
    let mut f =
        bare_cursor_resting_at_the_left_edge(&format!("{CURSOR_PAN_ON}{TAP_TOGGLES_CURSOR_PAN}"));
    tap_away_from_the_cursor(&mut f);
    assert_eq!(refreshed_tick_travel(&mut f), 0.0);
}

#[test]
fn an_unbound_touch_tap_leaves_an_armed_cursor_pan_running() {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_ON);
    tap_away_from_the_cursor(&mut f);
    assert!(refreshed_tick_travel(&mut f) < 0.0);
}

fn frame_x_travel(f: &mut Fixture) -> f64 {
    let before = f.state().camera().x;
    f.state().last_animation_tick = Instant::now() - TICK;
    f.state().tick_all_animations();
    f.state().camera().x - before
}

#[test]
fn a_held_click_stops_a_bare_cursor_pan_until_release() {
    let mut f = bare_cursor_resting_at_the_left_edge(CURSOR_PAN_ON);
    assert!(
        frame_x_travel(&mut f) < 0.0,
        "precondition: the resting cursor pans"
    );

    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    let pointer = f.state().seat.get_pointer().unwrap();
    assert_eq!(
        pointer.with_grab(|_, grab| grab.is::<MoveGrab>()),
        Some(false),
        "test setup bug: the press must hold a grab that is not a window move"
    );
    for frame in 0..3 {
        assert_eq!(
            frame_x_travel(&mut f),
            0.0,
            "frame {frame} under the held click moved the camera"
        );
    }

    release(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    assert!(
        frame_x_travel(&mut f) < 0.0,
        "the pan resumes once the button is up"
    );
}

#[test]
fn a_pointer_window_move_in_the_zone_keeps_edge_panning_through_the_refresh() {
    for cursor_pan in [false, true] {
        let mut f = window_drag_held_in_the_left_edge_zone();
        if cursor_pan {
            reload(&mut f, CURSOR_PAN_ON);
        }
        for frame in 0..3 {
            assert!(
                frame_x_travel(&mut f) < 0.0,
                "cursor_pan {cursor_pan}: frame {frame} of the move left the camera still"
            );
        }
        end_grab(&mut f);
    }
}

#[test]
fn a_pinned_window_move_in_the_zone_stops_a_bare_cursor_pan() {
    const KEY_LEFTALT: u32 = 56;
    let mut f = Fixture::with_config(config(CURSOR_PAN_ON));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(window.clone()), (0, 300), true);
    f.state().pin_window(&window).unwrap();
    motion(&mut f, Point::from((50.0, 450.0)));
    assert!(
        frame_x_travel(&mut f) < 0.0,
        "precondition: the resting cursor pans"
    );

    key_press(&mut f, KEY_LEFTALT);
    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    let pointer = f.state().seat.get_pointer().unwrap();
    assert_eq!(
        pointer.with_grab(|_, grab| grab
            .downcast_ref::<MoveGrab>()
            .is_some_and(|m| !m.edge_pans())),
        Some(true),
        "test setup bug: the press must move the pinned window"
    );
    for frame in 0..3 {
        assert_eq!(
            frame_x_travel(&mut f),
            0.0,
            "frame {frame} of the pinned move moved the camera"
        );
    }

    release(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    key_release(&mut f, KEY_LEFTALT);
}

#[test]
fn a_touch_window_move_in_the_zone_keeps_edge_panning_through_the_refresh() {
    let mut f = touch_drag_held_in_the_left_edge_zone();
    for frame in 0..3 {
        assert!(
            frame_x_travel(&mut f) < 0.0,
            "frame {frame} of the touch move left the camera still"
        );
    }
}

#[test]
fn long_zoom_flight_eases_in_by_ratio() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    output_state(&output).zoom = 0.1;
    let centre = Point::from((960.0, 540.0));
    f.state().set_camera_anchor(&output, centre, centre, 1.0);

    let mut last = f.state().zoom();
    f.state().tick_viewports(TICK);
    let first = f.state().zoom();
    assert!(first > last, "the flight moves from its first frame");
    assert!(first < 0.12, "the first frame is a sliver of the way, got {first}");
    for _ in 0..MAX_TICKS {
        last = f.state().zoom();
        f.state().tick_viewports(TICK);
        assert!(f.state().zoom() >= last, "the zoom never turns back");
    }
    assert_eq!(f.state().zoom(), 1.0);
    assert!(f.state().zoom_target().is_none());
}

#[test]
fn short_pan_starts_at_full_speed() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let from = f.state().camera();
    f.state()
        .execute_action(&Action::PanViewport(Direction::Right));
    let way = f.state().camera_target().unwrap().x - from.x;
    f.state().tick_viewports(TICK);
    let moved = f.state().camera().x - from.x;
    assert!(moved > way * 0.2, "moved {moved} of {way}");
}
