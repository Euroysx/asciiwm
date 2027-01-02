use asciiwm::config::Action;
use smithay::desktop::Window;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use crate::state::StageWindow;

use super::{
    Fixture, TICK, client::ClientId, config, map_top_panel, map_window, settle, window_by_app_id,
};

fn three_windows(f: &mut Fixture) -> ClientId {
    let id = f.add_client();
    map_window(f, id, "a", (400, 300));
    map_window(f, id, "b", (400, 300));
    map_window(f, id, "c", (400, 300));
    id
}

fn cycle_forward(f: &mut Fixture) {
    f.state()
        .execute_action(&Action::CycleWindows { backward: false });
}

fn held_cycle_step(f: &mut Fixture) {
    f.state().step_cycle(false);
}

fn open_two_step_session(f: &mut Fixture) -> Window {
    held_cycle_step(f);
    held_cycle_step(f);
    let idx = f.state().stage.cycle_state().expect("mid-cycle");
    f.state().stage.focus_history()[idx]
        .client()
        .expect("cycle selection is a client")
        .clone()
}

#[test]
fn modifier_less_fires_commit_each_step() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    three_windows(&mut f);
    let win_b = window_by_app_id(&mut f, "b").unwrap();
    let win_c = window_by_app_id(&mut f, "c").unwrap();

    cycle_forward(&mut f);
    assert_eq!(f.state().stage.cycle_state(), None, "no lingering session");
    assert_eq!(
        f.state()
            .stage
            .focus_history()
            .first()
            .and_then(|w| w.client()),
        Some(&win_b),
        "first fire commits the previous window"
    );

    cycle_forward(&mut f);
    assert_eq!(f.state().stage.cycle_state(), None, "still no session");
    assert_eq!(
        f.state()
            .stage
            .focus_history()
            .first()
            .and_then(|w| w.client()),
        Some(&win_c),
        "second fire toggles back"
    );
}

#[test]
fn held_session_digs_deeper_without_committing() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    three_windows(&mut f);

    let before = f.state().stage.focus_history().to_vec();
    held_cycle_step(&mut f);
    let after_one = f.state().stage.cycle_state();
    held_cycle_step(&mut f);
    let after_two = f.state().stage.cycle_state();

    assert!(after_one.is_some(), "first step opens a session");
    assert!(after_two.is_some(), "second step keeps it open");
    assert_ne!(after_one, after_two, "the second step digs deeper");
    assert_eq!(
        f.state().stage.focus_history().to_vec(),
        before,
        "held cycling must not reorder history until it ends"
    );
}

#[test]
fn non_cycle_action_commits_the_selection() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    three_windows(&mut f);
    let selected = open_two_step_session(&mut f);

    f.state().execute_action(&Action::ZoomReset);

    assert_eq!(f.state().stage.cycle_state(), None, "the session ended");
    assert_eq!(
        f.state()
            .stage
            .focus_history()
            .first()
            .and_then(|w| w.client()),
        Some(&selected),
        "the selected window is committed to the MRU head"
    );
}

#[test]
fn click_focus_during_cycle_commits_then_promotes() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    three_windows(&mut f);
    let selected = open_two_step_session(&mut f);

    let clicked = window_by_app_id(&mut f, "c").unwrap();
    assert_ne!(
        clicked, selected,
        "focus a different window than the selection"
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&clicked, serial);

    assert_eq!(f.state().stage.cycle_state(), None, "the session ended");
    let history = f.state().stage.focus_history();
    assert_eq!(
        history.first().and_then(|w| w.client()),
        Some(&clicked),
        "clicked window on top"
    );
    assert_eq!(
        history.get(1).and_then(|w| w.client()),
        Some(&selected),
        "the selection committed just under the clicked window, not lost"
    );
}

#[test]
fn mapping_a_window_during_cycle_commits_the_selection() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = three_windows(&mut f);
    let selected = open_two_step_session(&mut f);

    map_window(&mut f, id, "d", (400, 300));
    let mapped = window_by_app_id(&mut f, "d").unwrap();

    assert_eq!(f.state().stage.cycle_state(), None, "the session ended");
    let history = f.state().stage.focus_history();
    assert_eq!(
        history.first().and_then(|w| w.client()),
        Some(&mapped),
        "the new window is on top"
    );
    assert_eq!(
        history.get(1).and_then(|w| w.client()),
        Some(&selected),
        "the selection committed just under the new window, not lost"
    );
}

fn assert_centered(f: &mut Fixture, window: &Window, middle: Point<f64, Logical>) {
    let element = StageWindow::Client(window.clone());
    let frame = f.state().visual_frame_rect(&element).unwrap();
    let (camera, zoom) = (f.state().camera(), f.state().zoom());
    let x = ((frame.x_low + frame.x_high) / 2.0 - camera.x) * zoom;
    let y = ((frame.y_low + frame.y_high) / 2.0 - camera.y) * zoom;
    assert!(
        (x - middle.x).abs() <= 1.0 && (y - middle.y).abs() <= 1.0,
        "the window is at {x}, {y} instead of {middle:?}"
    );
}

#[test]
fn a_fully_visible_step_centers_and_keeps_the_session() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    three_windows(&mut f);
    settle(&mut f);
    let win_b = window_by_app_id(&mut f, "b").unwrap();
    assert!(
        f.state().window_fully_in_viewport(&win_b),
        "precondition: b is fully on screen"
    );

    held_cycle_step(&mut f);

    assert_eq!(f.state().focused_window(), Some(win_b.clone()));
    assert!(
        f.state().stage.cycle_state().is_some(),
        "the step kept the held session open"
    );
    settle(&mut f);
    assert_centered(&mut f, &win_b, Point::from((960.0, 540.0)));

    f.state().end_cycle();
    assert_eq!(
        f.state()
            .stage
            .focus_history()
            .first()
            .and_then(|w| w.client()),
        Some(&win_b),
        "the release commits the selection"
    );
}

#[test]
fn an_off_screen_step_still_pans_in() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    three_windows(&mut f);
    let win_b = window_by_app_id(&mut f, "b").unwrap();
    f.state()
        .map_window(StageWindow::Client(win_b.clone()), (6000, 6000), false);
    settle(&mut f);

    cycle_forward(&mut f);

    assert_eq!(f.state().focused_window(), Some(win_b.clone()));
    assert!(f.state().camera_target().is_some(), "the step armed a pan");
    settle(&mut f);
    assert!(
        f.state().window_fully_in_viewport(&win_b),
        "b is on screen once the pan lands"
    );
}

fn place_three(f: &mut Fixture, a: (i32, i32), b: (i32, i32), c: (i32, i32)) {
    for (app_id, pos) in [("a", a), ("b", b), ("c", c)] {
        let window = window_by_app_id(f, app_id).unwrap();
        f.state()
            .map_window(StageWindow::Client(window), pos, false);
    }
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
    });
}

#[test]
fn a_step_mid_pan_retargets_the_pan() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    three_windows(&mut f);
    let win_a = window_by_app_id(&mut f, "a").unwrap();
    let win_b = window_by_app_id(&mut f, "b").unwrap();
    place_three(&mut f, (800, 400), (2600, 400), (100, 400));

    held_cycle_step(&mut f);
    let toward_b = f
        .state()
        .camera_target()
        .expect("the pan toward b is armed");
    assert_eq!(f.state().focused_window(), Some(win_b));
    f.state().tick_viewports(TICK);
    assert_eq!(f.state().camera_target(), None);
    assert!(f.state().zoom_target().is_some(), "still in flight");
    assert!(
        f.state().window_fully_in_viewport(&win_a),
        "precondition: at this frame a still reads as fully on screen"
    );

    held_cycle_step(&mut f);

    assert_eq!(f.state().focused_window(), Some(win_a.clone()));
    let toward_a = f.state().camera_target().expect("the pan is still armed");
    assert_ne!(toward_a, toward_b, "and now heads for a instead of b");
    settle(&mut f);
    assert!(
        f.state().window_fully_in_viewport(&win_a),
        "a is on screen once the view rests"
    );
}

#[test]
fn a_clipped_step_during_a_zoom_out_lets_the_zoom_land() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    three_windows(&mut f);
    let win_b = window_by_app_id(&mut f, "b").unwrap();
    place_three(&mut f, (800, 400), (2600, 400), (100, 400));
    let resting = f.state().zoom_target();

    f.state().execute_action(&Action::ZoomOut);
    let heading = f.state().zoom_target().expect("zoom-out armed a zoom");
    assert_ne!(Some(heading), resting, "the zoom target moved");
    f.state().tick_viewports(TICK);
    assert!(
        f.state().zoom() > heading,
        "precondition: the zoom is under way"
    );
    let (camera, zoom) = f.state().landing_view();
    assert!(
        !f.state().window_fully_in_view_at(&win_b, camera, zoom),
        "precondition: b is clipped where the zoom lands"
    );

    cycle_forward(&mut f);
    assert_eq!(f.state().focused_window(), Some(win_b.clone()));
    settle(&mut f);
    assert_eq!(f.state().zoom(), heading, "the zoom-out landed");
    assert!(f.state().window_fully_in_viewport(&win_b));
}

#[test]
fn a_clipped_step_parks_on_the_placement_point() {
    let mut f = Fixture::with_config(config(
        "focus_placement = \"left\"\n[snap]\nouter_gap = 20.0\n",
    ));
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    three_windows(&mut f);
    let win_b = window_by_app_id(&mut f, "b").unwrap();
    place_three(&mut f, (100, 700), (1750, 400), (100, 300));
    assert!(
        !f.state().window_fully_in_viewport(&win_b),
        "precondition: b is clipped"
    );

    cycle_forward(&mut f);
    assert_eq!(f.state().focused_window(), Some(win_b.clone()));
    settle(&mut f);

    let rect = f
        .state()
        .visual_frame_rect(&StageWindow::Client(win_b))
        .unwrap();
    let left = rect.x_low - f.state().camera().x;
    assert!(
        (left - 20.0).abs() < 1e-6,
        "b parks on the left placement point: {left}"
    );
}

#[test]
fn a_step_centers_beside_a_bar() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = three_windows(&mut f);
    map_top_panel(&mut f, id, 58);
    settle(&mut f);
    let win_b = window_by_app_id(&mut f, "b").unwrap();

    held_cycle_step(&mut f);
    settle(&mut f);

    assert_centered(&mut f, &win_b, Point::from((960.0, 569.0)));
}
