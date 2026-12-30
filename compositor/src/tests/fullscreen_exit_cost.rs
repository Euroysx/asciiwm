use smithay::utils::Point;

use super::input_backend::{FakeDevice, pointer_to};
use super::{Fixture, map_window, window_by_app_id};

fn fullscreen_ready(
    f: &mut Fixture,
) -> (
    super::client::ClientId,
    smithay::output::Output,
    smithay::desktop::Window,
) {
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    map_window(f, id, "w", (600, 400));
    let window = window_by_app_id(f, "w").unwrap();
    f.state().map_window(
        crate::state::StageWindow::Client(window.clone()),
        (200, 150),
        false,
    );
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.zoom = 0.5;
        os.camera_target = None;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
        os.momentum.stop();
    });
    f.state().update_output_from_camera();
    pointer_to(f, &FakeDevice::mouse(), Point::from((400.0, 300.0)));
    (id, output, window)
}

#[test]
fn leaving_fullscreen_reveals_a_window_parked_out_of_view() {
    let mut f = Fixture::new();
    let (id, output, window) = fullscreen_ready(&mut f);
    f.state().map_window(
        crate::state::StageWindow::Client(window.clone()),
        (5000, 3000),
        false,
    );
    assert!(!f.state().window_visible_at_least(&window, 0.01));
    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);
    f.state()
        .execute_action(&asciiwm::config::Action::ToggleFullscreen);
    f.double_roundtrip(id);
    let (camera, zoom) = f.state().landing_view();
    assert!(
        f.state()
            .window_visible_at_least_at(&window, camera, zoom, 0.9)
    );
    assert_eq!(zoom, 0.5);
}

#[test]
fn leaving_fullscreen_keeps_a_partially_visible_window_in_place() {
    let mut f = Fixture::new();
    let (id, output, window) = fullscreen_ready(&mut f);
    f.state().map_window(
        crate::state::StageWindow::Client(window.clone()),
        (-300, 150),
        false,
    );
    let view = f.state().landing_view();
    assert!(f.state().window_visible_at_least(&window, 0.4));
    assert!(!f.state().window_visible_at_least(&window, 0.6));
    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);
    f.state()
        .execute_action(&asciiwm::config::Action::ToggleFullscreen);
    f.double_roundtrip(id);
    assert_eq!(f.state().landing_view(), view);
}

#[test]
fn exiting_fullscreen_stops_a_coasting_camera() {
    let mut f = Fixture::new();
    let (id, output, window) = fullscreen_ready(&mut f);

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);

    f.state().with_output_state(|os| {
        os.momentum.accumulate(Point::from((40.0, 25.0)), 0);
        os.momentum.accumulate(Point::from((40.0, 25.0)), 8);
        os.momentum.launch();
    });
    assert!(
        f.state().with_output_state(|os| os.momentum.coasting) == Some(true),
        "the scenario needs a live coast to exit out of"
    );

    f.state().exit_fullscreen_on(&output);
    let restored = f.state().camera();
    assert!(
        f.state().with_output_state(|os| os.panning) != Some(true),
        "a live pan would make the momentum ticks below no-ops"
    );

    for _ in 0..10 {
        f.state().tick_all_animations();
    }

    assert_eq!(
        f.state().camera(),
        restored,
        "the restored camera must stay put; a coast aimed at the parked \
         viewport has no business moving it"
    );
}
