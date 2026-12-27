use smithay::utils::{Logical, Point, Size};

use super::{Fixture, PositionOfI32, map_window, settle, window_by_app_id};

fn settled_rect(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    app_id: &str,
) -> (Point<i32, Logical>, Size<i32, Logical>) {
    settle(f);
    f.double_roundtrip(id);
    super::adopt_last_configure(f, id, surface);
    f.double_roundtrip(id);
    settle(f);
    let window = window_by_app_id(f, app_id).expect("window still mapped");
    let pos = f.state().stage.position_of_i32(&window).expect("staged");
    (pos, window.geometry().size)
}

fn one_window(
    f: &mut Fixture,
) -> (
    super::client::ClientId,
    wayland_client::protocol::wl_surface::WlSurface,
) {
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(f, id, "w", (600, 400));
    let window = window_by_app_id(f, "w").unwrap();
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.zoom = 1.0;
        os.camera_target = None;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
        os.overview_return = None;
        os.momentum.stop();
    });
    f.state().map_window(window.clone(), (200, 150), false);
    f.state().update_output_from_camera();
    (id, surface)
}

#[test]
fn filling_straight_out_of_fullscreen_matches_a_plain_fill() {
    let want = {
        let mut f = Fixture::new();
        let (id, surface) = one_window(&mut f);
        let window = window_by_app_id(&mut f, "w").unwrap();
        f.state().fill_window(&window);
        settled_rect(&mut f, id, &surface, "w")
    };

    let mut f = Fixture::new();
    let (id, surface) = one_window(&mut f);
    let output = f.state().active_output().unwrap();
    let window = window_by_app_id(&mut f, "w").unwrap();

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);

    f.state().exit_fullscreen_on(&output);
    f.state().fill_window(&window);
    let got = settled_rect(&mut f, id, &surface, "w");

    assert_eq!(
        got, want,
        "fill out of fullscreen must match a plain fill of the restored window"
    );
}

#[test]
fn unfitting_straight_out_of_fullscreen_matches_a_plain_unfit() {
    let want = {
        let mut f = Fixture::new();
        let (id, surface) = one_window(&mut f);
        let window = window_by_app_id(&mut f, "w").unwrap();
        f.state().fit_window(&window);
        let _ = settled_rect(&mut f, id, &surface, "w");
        let window = window_by_app_id(&mut f, "w").unwrap();
        f.state().unfit_window(&window);
        settled_rect(&mut f, id, &surface, "w")
    };

    let mut f = Fixture::new();
    let (id, surface) = one_window(&mut f);
    let window = window_by_app_id(&mut f, "w").unwrap();
    f.state().fit_window(&window);
    let _ = settled_rect(&mut f, id, &surface, "w");
    let output = f.state().active_output().unwrap();
    let window = window_by_app_id(&mut f, "w").unwrap();

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.state().exit_fullscreen_on(&output);
    f.state().unfit_window(&window);
    let got = settled_rect(&mut f, id, &surface, "w");

    assert_eq!(
        got, want,
        "unfit out of fullscreen must match a plain unfit of the restored window"
    );
}
