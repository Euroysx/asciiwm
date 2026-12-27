use smithay::output::Output;
use smithay::utils::Point;
use wayland_client::protocol::wl_surface::WlSurface;

use super::client::{ClientId, PopupProps};
use super::{Fixture, config, map_popup_with, map_window, settle, window_by_app_id};
use crate::ipc::dispatch;
use crate::ipc::protocol::{Request, Response};
use crate::state::output_state;

pub(super) fn view(output: &Output, camera: (f64, f64), zoom: f64) {
    let mut os = output_state(output);
    os.camera = Point::from(camera);
    os.camera_target = None;
    os.zoom = zoom;
    os.zoom_target = None;
    os.zoom_animation_anchor = None;
}

pub(super) fn place(f: &mut Fixture, app_id: &str, at: (i32, i32)) {
    let window = window_by_app_id(f, app_id).unwrap();
    f.state().map_window(window, at, false);
}

fn events(f: &mut Fixture, id: ClientId, surface: &WlSurface) -> Vec<(String, bool)> {
    f.client(id).output_events_of(surface)
}

pub(super) fn outputs(f: &mut Fixture, id: ClientId, surface: &WlSurface) -> Vec<String> {
    let mut names = f.client(id).outputs_of(surface);
    names.sort();
    names
}

#[test]
fn at_full_zoom_a_window_across_two_outputs_enters_both_and_takes_the_scale_of_the_larger_share() {
    let mut f = Fixture::new();
    let coarse = f.add_output_scaled(1, (1920, 1080), 1.0);
    let fine = f.add_output_scaled(2, (2880, 1800), 2.0);
    view(&coarse, (0.0, 0.0), 1.0);
    view(&fine, (1920.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    let id = f.add_client();
    let left = map_window(&mut f, id, "left", (400, 300));
    let right = map_window(&mut f, id, "right", (400, 300));

    place(&mut f, "left", (1700, 100));
    place(&mut f, "right", (1800, 500));
    f.double_roundtrip(id);
    f.client(id).get_fractional_scale(&left);
    f.client(id).get_fractional_scale(&right);
    f.double_roundtrip(id);

    let both = vec![coarse.name(), fine.name()];
    assert_eq!(
        [outputs(&mut f, id, &left), outputs(&mut f, id, &right)],
        [both.clone(), both]
    );
    assert_eq!(
        [
            f.client(id).preferred_scales_for(&left),
            f.client(id).preferred_scales_for(&right)
        ],
        [vec![120], vec![240]]
    );
}

#[test]
fn a_window_in_the_far_part_of_a_zoomed_out_view_is_entered_and_told_its_scale() {
    let mut f = Fixture::new();
    let coarse = f.add_output_scaled(1, (1920, 1080), 1.0);
    let fine = f.add_output_scaled(2, (2880, 1800), 2.0);
    view(&coarse, (0.0, 0.0), 1.0);
    view(&fine, (100_000.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    let id = f.add_client();
    let surface = map_window(&mut f, id, "app", (400, 300));
    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);
    assert_eq!(
        (
            events(&mut f, id, &surface),
            f.client(id).preferred_scales_for(&surface)
        ),
        (vec![(coarse.name(), true)], vec![120]),
        "test setup bug: the window opens on the coarse output alone"
    );

    place(&mut f, "app", (2000, 1200));
    view(&fine, (0.0, 0.0), 0.5);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        events(&mut f, id, &surface),
        [
            (coarse.name(), true),
            (fine.name(), true),
            (coarse.name(), false)
        ]
    );
    assert_eq!(f.client(id).preferred_scales_for(&surface), [120, 240]);
}

#[test]
fn a_window_past_the_edge_of_a_magnified_view_is_left() {
    let mut f = Fixture::with_config(config("[zoom]\nmax = 2\n"));
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let near = map_window(&mut f, id, "near", (400, 300));
    let away = map_window(&mut f, id, "away", (400, 300));
    place(&mut f, "near", (100, 100));
    place(&mut f, "away", (1200, 600));
    view(&output, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    let entered = vec![(output.name(), true)];
    assert_eq!(
        [events(&mut f, id, &near), events(&mut f, id, &away)],
        [entered.clone(), entered.clone()],
        "test setup bug: both windows are in view at 100%"
    );

    view(&output, (0.0, 0.0), 2.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(events(&mut f, id, &near), entered);
    assert_eq!(
        events(&mut f, id, &away),
        [(output.name(), true), (output.name(), false)]
    );
}

#[test]
fn an_overview_does_not_win_a_window_from_the_output_showing_most_of_it_at_full_size() {
    let mut f = Fixture::new();
    let coarse = f.add_output_scaled(1, (1920, 1080), 1.0);
    let fine = f.add_output_scaled(2, (2880, 1800), 2.0);
    view(&coarse, (100_000.0, 0.0), 1.0);
    view(&fine, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    f.state().focused_output = Some(fine.clone());
    let id = f.add_client();
    let surface = map_window(&mut f, id, "app", (1000, 500));
    place(&mut f, "app", (0, 0));
    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);
    assert_eq!(
        (
            events(&mut f, id, &surface),
            f.client(id).preferred_scales_for(&surface)
        ),
        (vec![(fine.name(), true)], vec![240]),
        "test setup bug: the window opens on the fine output alone"
    );

    view(&fine, (-100.0, -100.0), 0.25);
    view(&coarse, (400.0, -100.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        events(&mut f, id, &surface),
        [(fine.name(), true), (coarse.name(), true)]
    );
    assert_eq!(f.client(id).preferred_scales_for(&surface), [240, 120]);
}

#[test]
fn a_pin_on_its_output_stays_entered_with_its_popup_at_any_zoom() {
    let mut f = Fixture::with_config(config("[zoom]\nmax = 2\n"));
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let parent = map_window(&mut f, id, "pin", (400, 300));
    view(&output, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    place(&mut f, "pin", (1400, 100));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    f.state().pin_window(&window).unwrap();
    assert_eq!(
        f.state().stage.pin_of(&window).unwrap().screen_pos,
        Point::from((1400, 100)),
        "test setup bug: the pin site"
    );

    let popup = map_popup_with(
        &mut f,
        id,
        &parent,
        PopupProps {
            size: (50, 50),
            offset: (325, 125),
            ..Default::default()
        },
    );
    assert_eq!(
        f.client(id).popup(&popup).pending_configure.pos,
        (300, 100),
        "test setup bug: the popup's place in the window"
    );

    let entered = vec![(output.name(), true)];
    for zoom in [0.5, 2.0] {
        view(&output, (0.0, 0.0), zoom);
        f.state().update_output_from_camera();
        f.double_roundtrip(id);
        assert_eq!(
            [events(&mut f, id, &parent), events(&mut f, id, &popup)],
            [entered.clone(), entered.clone()],
            "at zoom {zoom}"
        );
    }

    f.client(id).popup(&popup).destroy();
    f.double_roundtrip(id);
}

#[test]
fn msg_zoom_out_enters_a_window_in_the_far_part_of_the_view_and_tells_it_the_scale() {
    let mut f = Fixture::new();
    let coarse = f.add_output_scaled(1, (1920, 1080), 1.0);
    let fine = f.add_output_scaled(2, (2880, 1800), 2.0);
    view(&coarse, (100_000.0, 0.0), 1.0);
    view(&fine, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    f.state().focused_output = Some(coarse.clone());
    let id = f.add_client();
    let surface = map_window(&mut f, id, "app", (400, 300));
    place(&mut f, "app", (1500, 900));
    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);
    assert_eq!(
        (
            events(&mut f, id, &surface),
            f.client(id).preferred_scales_for(&surface)
        ),
        (
            vec![(coarse.name(), true), (coarse.name(), false)],
            vec![120]
        ),
        "test setup bug: opened in view, then placed out of every view, with the \
         active output's scale as its guess"
    );

    f.state().focused_output = Some(fine.clone());
    view(&fine, (0.0, 0.0), 1.0);
    assert_eq!(
        dispatch(Request::Zoom(Some(0.5)), f.state()),
        Ok(Response::Zoom(0.5)),
        "test setup bug: the zoom is accepted as asked"
    );
    assert_eq!(
        f.state().zoom_target(),
        Some(0.5),
        "test setup bug: the zoom is a flight to 50%, not yet landed"
    );
    settle(&mut f);
    f.double_roundtrip(id);

    assert_eq!(output_state(&fine).zoom, 0.5, "test setup bug: it landed");
    assert_eq!(
        events(&mut f, id, &surface),
        [
            (coarse.name(), true),
            (coarse.name(), false),
            (fine.name(), true)
        ]
    );
    assert_eq!(f.client(id).preferred_scales_for(&surface), [120, 240]);
}

#[test]
fn zooming_out_without_moving_the_camera_enters_a_window_that_was_out_of_view() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    view(&output, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    let id = f.add_client();
    let surface = map_window(&mut f, id, "app", (400, 300));
    place(&mut f, "app", (2000, 1200));
    f.double_roundtrip(id);
    assert_eq!(
        events(&mut f, id, &surface),
        [(output.name(), true), (output.name(), false)],
        "test setup bug: opened in view, then placed out of it at 100%"
    );

    view(&output, (0.0, 0.0), 0.5);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        events(&mut f, id, &surface),
        [
            (output.name(), true),
            (output.name(), false),
            (output.name(), true)
        ]
    );
}

#[test]
fn equal_screen_pixels_at_different_zooms_go_to_the_larger_scale() {
    let mut f = Fixture::with_config(config("[zoom]\nmax = 2\n"));
    let fine = f.add_output_scaled(1, (2880, 1800), 2.0);
    let coarse = f.add_output_scaled(2, (1920, 1080), 1.0);
    view(&coarse, (0.0, 0.0), 1.0);
    view(&fine, (100_000.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    f.state().focused_output = Some(coarse.clone());
    let id = f.add_client();
    let surface = map_window(&mut f, id, "app", (400, 300));
    place(&mut f, "app", (100, 100));
    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);
    assert_eq!(
        (
            events(&mut f, id, &surface),
            f.client(id).preferred_scales_for(&surface)
        ),
        (vec![(coarse.name(), true)], vec![120]),
        "test setup bug: the window opens on the coarse output alone"
    );

    view(&fine, (300.0, 250.0), 2.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        events(&mut f, id, &surface),
        [(coarse.name(), true), (fine.name(), true)]
    );
    assert_eq!(f.client(id).preferred_scales_for(&surface), [120, 240]);
}

#[test]
fn a_window_magnified_out_of_the_only_view_is_left_and_keeps_its_scale() {
    let mut f = Fixture::with_config(config("[zoom]\nmax = 2\n"));
    let output = f.add_output_scaled(1, (2880, 1800), 1.5);
    view(&output, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    let id = f.add_client();
    let surface = map_window(&mut f, id, "app", (400, 300));
    place(&mut f, "app", (1200, 700));
    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);
    assert_eq!(
        (
            events(&mut f, id, &surface),
            f.client(id).preferred_scales_for(&surface)
        ),
        (vec![(output.name(), true)], vec![180]),
        "test setup bug: shown at 100%"
    );

    view(&output, (0.0, 0.0), 2.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        events(&mut f, id, &surface),
        [(output.name(), true), (output.name(), false)]
    );
    assert_eq!(f.client(id).preferred_scales_for(&surface), [180]);
}

#[test]
fn a_subsurface_of_a_window_in_the_far_part_of_a_zoomed_out_view_is_entered_too() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    view(&output, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    let id = f.add_client();
    let parent = map_window(&mut f, id, "app", (400, 300));
    let sub = f
        .client(id)
        .create_subsurface(&parent, (50, 50), (100, 100));
    place(&mut f, "app", (2000, 1200));
    f.double_roundtrip(id);
    let opened_then_left = vec![(output.name(), true), (output.name(), false)];
    assert_eq!(
        events(&mut f, id, &parent),
        opened_then_left,
        "test setup bug: opened in view, then placed out of it at 100%"
    );

    view(&output, (0.0, 0.0), 0.5);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    let mut reentered = opened_then_left;
    reentered.push((output.name(), true));
    assert_eq!(
        [events(&mut f, id, &parent), events(&mut f, id, &sub)],
        [reentered, vec![(output.name(), true)]]
    );
}

#[test]
fn a_pin_is_not_entered_on_a_second_output_whose_view_covers_its_canvas_point() {
    let mut f = Fixture::new();
    let home = f.add_output(1, (1920, 1080));
    let other = f.add_output(2, (1920, 1080));
    view(&home, (0.0, 0.0), 1.0);
    view(&other, (100_000.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    f.state().focused_output = Some(home.clone());
    let id = f.add_client();
    let surface = map_window(&mut f, id, "pin", (400, 300));
    place(&mut f, "pin", (500, 300));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    f.state().pin_window(&window).unwrap();
    assert_eq!(
        f.state().stage.pin_of(&window).unwrap().output,
        home.name(),
        "test setup bug: pinned to the first output"
    );
    f.double_roundtrip(id);
    assert_eq!(
        events(&mut f, id, &surface),
        [(home.name(), true)],
        "test setup bug: the pin opens on its home output alone"
    );

    view(&other, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(events(&mut f, id, &surface), [(home.name(), true)]);
}

#[test]
fn fullscreen_on_a_zoomed_out_output_keeps_its_one_enter_across_entry_and_exit() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    view(&output, (0.0, 0.0), 0.5);
    f.state().update_output_from_camera();
    let id = f.add_client();
    let surface = map_window(&mut f, id, "app", (400, 300));
    place(&mut f, "app", (2000, 1200));
    f.double_roundtrip(id);
    assert_eq!(
        events(&mut f, id, &surface),
        [(output.name(), true)],
        "test setup bug: shown by the zoomed out view"
    );

    let window = window_by_app_id(&mut f, "app").unwrap();
    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    assert!(
        f.state().is_fullscreen(),
        "test setup bug: the window is fullscreen"
    );
    f.state().exit_fullscreen_on(&output);
    f.double_roundtrip(id);

    assert!(
        !f.state().is_fullscreen(),
        "test setup bug: the window left fullscreen"
    );
    assert_eq!(events(&mut f, id, &surface), [(output.name(), true)]);
}
