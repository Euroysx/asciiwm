use asciiwm::config::{Action, Direction};
use smithay::utils::{Logical, Point};

use crate::state::StageWindow;

use super::{Fixture, PositionOfI32, TICK, map_window, settle, window_by_app_id};

fn two_spread_windows(f: &mut Fixture) {
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    map_window(f, id, "left", (400, 300));
    map_window(f, id, "right", (400, 300));

    let left = window_by_app_id(f, "left").expect("left window");
    let right = window_by_app_id(f, "right").expect("right window");
    f.state()
        .map_window(StageWindow::Client(left), (0, 0), false);
    f.state()
        .map_window(StageWindow::Client(right), (4000, 0), true);
    settle(f);
}

fn enter_fit_view(f: &mut Fixture) -> (f64, Point<f64, Logical>) {
    f.state().execute_action(&Action::ZoomToFit);
    settle(f);
    let fit_zoom = f.state().zoom();
    assert!(
        fit_zoom < 1.0,
        "the layout should need zooming out to fit, got {fit_zoom}"
    );
    (fit_zoom, f.state().camera())
}

#[test]
fn navigating_from_a_fit_view_keeps_the_zoomed_out_zoom() {
    let mut f = Fixture::new();
    two_spread_windows(&mut f);
    let (fit_zoom, _) = enter_fit_view(&mut f);

    f.state()
        .execute_action(&Action::CenterNearest(Direction::Left));
    settle(&mut f);

    let left = window_by_app_id(&mut f, "left").expect("left window");
    assert!(
        f.state().focused_window() == Some(left),
        "the search reached the left window"
    );
    assert!(
        (f.state().zoom() - fit_zoom).abs() < 1e-6,
        "navigating stays at the fit zoom instead of restoring the pre-fit one, \
         got {} want {fit_zoom}",
        f.state().zoom()
    );
}

#[test]
fn navigating_disarms_the_fit_toggle() {
    let mut f = Fixture::new();
    two_spread_windows(&mut f);
    let (fit_zoom, fit_camera) = enter_fit_view(&mut f);

    f.state()
        .execute_action(&Action::CenterNearest(Direction::Left));
    settle(&mut f);

    f.state().execute_action(&Action::ZoomToFit);
    settle(&mut f);

    assert!(
        (f.state().zoom() - fit_zoom).abs() < 1e-6,
        "a fresh fit lands on the fit zoom, got {}",
        f.state().zoom()
    );
    let camera = f.state().camera();
    assert!(
        (camera.x - fit_camera.x).abs() < 1e-6 && (camera.y - fit_camera.y).abs() < 1e-6,
        "a fresh fit reproduces the first fit's framing, got {camera:?} want {fit_camera:?}"
    );
}

#[test]
fn a_second_press_returns_to_the_pre_fit_viewport() {
    let mut f = Fixture::new();
    two_spread_windows(&mut f);
    let camera_before = f.state().camera();
    let zoom_before = f.state().zoom();

    enter_fit_view(&mut f);
    f.state().execute_action(&Action::ZoomToFit);
    settle(&mut f);

    assert!(
        (f.state().zoom() - zoom_before).abs() < 1e-6,
        "the toggle restores the pre-fit zoom, got {} want {zoom_before}",
        f.state().zoom()
    );
    let camera = f.state().camera();
    assert!(
        (camera.x - camera_before.x).abs() < 1e-6 && (camera.y - camera_before.y).abs() < 1e-6,
        "the toggle restores the pre-fit camera, got {camera:?} want {camera_before:?}"
    );
}

#[test]
fn fitting_straight_out_of_fullscreen_centers_the_window() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (600, 400));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);

    f.state().exit_fullscreen_on(&output);
    f.state().fit_window(&window);
    settle(&mut f);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    f.state().tick_window_animations(TICK);
    settle(&mut f);

    let usable = f.state().get_usable_area();
    let camera = f.state().camera();
    let center = f.state().window_visual_center(&window).unwrap();
    let want_x = camera.x + usable.loc.x as f64 + usable.size.w as f64 / 2.0;
    let want_y = camera.y + usable.loc.y as f64 + usable.size.h as f64 / 2.0;
    assert!(
        (center.x - want_x).abs() <= 2.0 && (center.y - want_y).abs() <= 2.0,
        "fit window centre {center:?} should sit at the usable centre ({want_x}, {want_y})"
    );
}

#[test]
fn fitting_snapped_out_of_fullscreen_still_pushes_its_neighbours() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let gap = f.state().config.snap_gap as i32;
    let id = f.add_client();

    let surface = map_window(&mut f, id, "primary", (400, 300));
    let primary = window_by_app_id(&mut f, "primary").unwrap();
    f.state().map_window(primary.clone(), (900, 300), false);

    let side_w = 300;
    map_window(&mut f, id, "right", (300, 300));
    let right = window_by_app_id(&mut f, "right").unwrap();
    f.state()
        .map_window(right.clone(), (900 + 400 + gap, 300), false);

    map_window(&mut f, id, "left", (300, 300));
    let left = window_by_app_id(&mut f, "left").unwrap();
    f.state()
        .map_window(left.clone(), (900 - gap - side_w, 300), false);
    settle(&mut f);

    f.state().enter_fullscreen(&primary, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);

    f.state().exit_fullscreen_on(&output);
    f.state().fit_window_snapped(&primary);

    let loc = f.state().stage.position_of_i32(&primary).unwrap();
    let size = crate::state::configured_window_size(&primary);
    assert_eq!(
        f.state().stage.position_of_i32(&right).unwrap(),
        Point::from((loc.x + size.w + gap, 300)),
        "the right neighbour tracks the fitted primary's right edge"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&left).unwrap(),
        Point::from((loc.x - gap - side_w, 300)),
        "the left neighbour tracks the fitted primary's left edge"
    );
}

#[test]
fn unfitting_snapped_out_of_fullscreen_still_pulls_the_neighbour_back() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let gap = f.state().config.snap_gap as i32;
    let id = f.add_client();

    let surface = map_window(&mut f, id, "primary", (400, 300));
    let primary = window_by_app_id(&mut f, "primary").unwrap();
    f.state().fit_window(&primary);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    settle(&mut f);

    let fit_loc = f.state().stage.position_of_i32(&primary).unwrap();
    let fit_size = primary.geometry().size;
    map_window(&mut f, id, "neighbour", (300, 300));
    let neighbour = window_by_app_id(&mut f, "neighbour").unwrap();
    f.state().map_window(
        neighbour.clone(),
        (fit_loc.x + fit_size.w + gap, fit_loc.y),
        false,
    );

    f.state().enter_fullscreen(&primary, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);

    f.state().exit_fullscreen_on(&output);
    f.state().unfit_window_snapped(&primary);

    let loc = f.state().stage.position_of_i32(&primary).unwrap();
    let size = crate::state::configured_window_size(&primary);
    assert_eq!(
        f.state().stage.position_of_i32(&neighbour).unwrap(),
        Point::from((loc.x + size.w + gap, fit_loc.y)),
        "the neighbour tracks the unfitted primary's right edge back in"
    );
}
