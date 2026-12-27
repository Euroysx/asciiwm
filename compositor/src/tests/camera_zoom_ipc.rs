use smithay::output::Output;

use super::{Fixture, TICK, map_window, settle, window_by_app_id};
use crate::ipc::dispatch;
use crate::ipc::protocol::{Request, Response};

fn read_camera(f: &mut Fixture) -> (f64, f64) {
    match dispatch(Request::Camera(None), f.state()) {
        Ok(Response::Camera { x, y }) => (x, y),
        other => panic!("expected a Camera reply, got {other:?}"),
    }
}

fn read_zoom(f: &mut Fixture) -> f64 {
    match dispatch(Request::Zoom(None), f.state()) {
        Ok(Response::Zoom(z)) => z,
        other => panic!("expected a Zoom reply, got {other:?}"),
    }
}

fn approx(got: (f64, f64), want: (f64, f64), tol: f64) -> bool {
    (got.0 - want.0).abs() < tol && (got.1 - want.1).abs() < tol
}

fn fullscreen_one_window(f: &mut Fixture) -> Output {
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(f, id, "term", (400, 300));
    let window = window_by_app_id(f, "term").unwrap();
    f.state().enter_fullscreen(&window, Some(output.clone()));
    assert!(f.state().is_fullscreen(), "precondition: fullscreen");
    output
}

#[test]
fn zoom_set_on_fullscreen_output_exits_fullscreen_and_applies() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    fullscreen_one_window(&mut f);

    let reply = dispatch(Request::Zoom(Some(0.8)), f.state());
    assert_eq!(reply, Ok(Response::Zoom(0.8)));

    settle(&mut f);

    assert!(
        !f.state().is_fullscreen(),
        "a zoom set must exit fullscreen"
    );
    assert_eq!(
        read_zoom(&mut f),
        0.8,
        "the zoom must actually apply, not get silently dropped"
    );
}

#[test]
fn camera_set_on_fullscreen_output_exits_fullscreen_and_applies() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    fullscreen_one_window(&mut f);

    let want = (300.0, -150.0);
    let reply = dispatch(Request::Camera(Some(want)), f.state());
    assert_eq!(
        reply,
        Ok(Response::Camera {
            x: want.0,
            y: want.1
        })
    );

    settle(&mut f);

    assert!(
        !f.state().is_fullscreen(),
        "a camera set must exit fullscreen"
    );
    assert!(
        approx(read_camera(&mut f), want, 1e-6),
        "the camera must actually land at the requested point, not get silently dropped"
    );
}

#[test]
fn camera_set_on_fullscreen_output_uses_the_restored_zoom_not_the_parked_one() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();

    dispatch(Request::Zoom(Some(0.6)), f.state()).unwrap();
    settle(&mut f);
    assert_eq!(
        read_zoom(&mut f),
        0.6,
        "precondition: a non-1.0 pre-fullscreen zoom"
    );

    f.state().enter_fullscreen(&window, Some(output));
    assert_eq!(
        f.state().zoom(),
        1.0,
        "precondition: fullscreen parks zoom at 1.0"
    );

    let want = (300.0, -150.0);
    dispatch(Request::Camera(Some(want)), f.state()).unwrap();
    settle(&mut f);

    assert!(!f.state().is_fullscreen());
    assert!(
        approx(read_camera(&mut f), want, 1e-6),
        "the camera must land where asked, computed from the restored zoom \
         (0.6) rather than the parked one (1.0)"
    );
}

#[test]
fn zoom_query_on_fullscreen_output_does_not_exit_fullscreen() {
    let mut f = Fixture::new();
    let output = fullscreen_one_window(&mut f);

    let reply = dispatch(Request::Zoom(None), f.state());
    assert_eq!(reply, Ok(Response::Zoom(1.0)));
    assert!(
        f.state().is_fullscreen(),
        "a bare query must not exit fullscreen"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn camera_query_on_fullscreen_output_does_not_exit_fullscreen() {
    let mut f = Fixture::new();
    let output = fullscreen_one_window(&mut f);

    assert!(dispatch(Request::Camera(None), f.state()).is_ok());
    assert!(
        f.state().is_fullscreen(),
        "a bare query must not exit fullscreen"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn zoom_set_without_fullscreen_still_applies() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));

    let reply = dispatch(Request::Zoom(Some(0.8)), f.state());
    assert_eq!(reply, Ok(Response::Zoom(0.8)));

    settle(&mut f);
    assert_eq!(read_zoom(&mut f), 0.8);
}

#[test]
fn camera_set_without_fullscreen_still_applies() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));

    let want = (300.0, -150.0);
    let reply = dispatch(Request::Camera(Some(want)), f.state());
    assert_eq!(
        reply,
        Ok(Response::Camera {
            x: want.0,
            y: want.1
        })
    );

    settle(&mut f);
    assert!(approx(read_camera(&mut f), want, 1e-6));
}

#[test]
fn camera_set_rejects_a_non_finite_target() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let reply = dispatch(Request::Camera(Some((f64::INFINITY, 0.0))), f.state());
    assert!(
        reply.is_err(),
        "a non-finite camera target must be rejected"
    );
}

#[test]
fn camera_set_rejecting_a_non_finite_target_leaves_fullscreen_intact() {
    let mut f = Fixture::new();
    let output = fullscreen_one_window(&mut f);

    let reply = dispatch(Request::Camera(Some((f64::NAN, 0.0))), f.state());
    assert!(
        reply.is_err(),
        "a non-finite camera target must be rejected"
    );
    assert!(
        f.state().is_fullscreen(),
        "the rejected request must not have torn down fullscreen"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn camera_set_right_behind_a_zoom_set_lands_at_the_point_and_the_zoom() {
    for ticks_between in [0, 1] {
        let mut f = Fixture::new();
        f.skip_baseline_check();
        f.add_output(1, (1920, 1080));

        assert_eq!(
            dispatch(Request::Zoom(Some(0.5)), f.state()),
            Ok(Response::Zoom(0.5))
        );
        for _ in 0..ticks_between {
            f.state().tick_viewports(TICK);
        }
        let want = (300.0, -150.0);
        dispatch(Request::Camera(Some(want)), f.state()).unwrap();
        settle(&mut f);

        assert_eq!(
            read_zoom(&mut f),
            0.5,
            "{ticks_between} tick(s) between: the zoom must land"
        );
        let got = read_camera(&mut f);
        assert!(
            approx(got, want, 1e-6),
            "{ticks_between} tick(s) between: the camera must land at {want:?}, got {got:?}"
        );
    }
}

#[test]
fn landing_names_the_target_before_a_frame_is_drawn_and_the_view_at_rest() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));
    let landing = |f: &mut Fixture| match dispatch(Request::Landing, f.state()) {
        Ok(Response::Landing { x, y, zoom }) => ((x, y), zoom),
        other => panic!("expected a Landing reply, got {other:?}"),
    };

    dispatch(Request::Camera(Some((500.0, 9000.0))), f.state()).unwrap();
    dispatch(Request::Zoom(Some(0.5)), f.state()).unwrap();
    let (center, zoom) = landing(&mut f);
    assert!(approx(center, (500.0, 9000.0), 0.01), "{center:?}");
    assert_eq!(zoom, 0.5);
    assert!(
        !approx(read_camera(&mut f), (500.0, 9000.0), 100.0),
        "precondition: the view itself has not moved yet"
    );

    settle(&mut f);
    let (center, zoom) = landing(&mut f);
    assert!(approx(center, read_camera(&mut f), 0.01), "{center:?}");
    assert_eq!(zoom, read_zoom(&mut f));
}
