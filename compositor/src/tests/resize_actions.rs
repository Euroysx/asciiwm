use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Point, SERIAL_COUNTER, Size};

use super::real::TempDir;
use super::{
    Fixture, PositionOfI32, ack_but_keep_size, ack_with_size, adopt_last_configure, canvas_loc,
    config, configure_count, end_grab, install_client_resize_grab, last_configured, map_window,
    map_window_with_limits, window_by_app_id, window_position,
};
use crate::state::{ClusterResizeSnapshot, StageWindow};
use asciiwm::config::{Action, Direction};

fn step(f: &mut Fixture, action: Action) {
    f.state().execute_action(&action);
}

#[test]
fn growing_right_holds_the_left_edge() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    step(&mut f, Action::GrowWindow(Direction::Right));

    assert_eq!(last_configured(&mut f, id, &surface), (420, 300));
    assert_eq!(
        window_position(&mut f, &window),
        before,
        "the right edge moved, so the left one stayed where it was"
    );
}

#[test]
fn growing_up_holds_the_bottom_edge() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    step(&mut f, Action::GrowWindow(Direction::Up));

    assert_eq!(last_configured(&mut f, id, &surface), (400, 320));
    assert_eq!(
        window_position(&mut f, &window),
        before + Point::from((0, -20))
    );
}

#[test]
fn growing_down_holds_the_top_edge() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    step(&mut f, Action::GrowWindow(Direction::Down));

    assert_eq!(last_configured(&mut f, id, &surface), (400, 320));
    assert_eq!(window_position(&mut f, &window), before);
}

#[test]
fn shrinking_left_walks_the_left_edge_inward() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    step(&mut f, Action::ShrinkWindow(Direction::Left));

    assert_eq!(last_configured(&mut f, id, &surface), (380, 300));
    assert_eq!(
        window_position(&mut f, &window),
        before + Point::from((20, 0)),
        "the named edge walks inward while the right one holds"
    );
}

#[test]
fn a_diagonal_grow_steps_both_axes_by_the_projected_step() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    step(&mut f, Action::GrowWindow(Direction::UpLeft));

    assert_eq!(last_configured(&mut f, id, &surface), (414, 314));
    assert_eq!(
        window_position(&mut f, &window),
        before + Point::from((-14, -14))
    );
}

#[test]
fn a_diagonal_shrink_pulls_both_named_edges_in() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    step(&mut f, Action::ShrinkWindow(Direction::UpLeft));

    assert_eq!(last_configured(&mut f, id, &surface), (386, 286));
    assert_eq!(
        window_position(&mut f, &window),
        before + Point::from((14, 14)),
        "the down-right corner anchors, so the position follows the shrink"
    );
}

#[test]
fn a_partly_granted_grow_shifts_by_the_granted_delta() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window_with_limits(&mut f, id, "term", (400, 300), (0, 0), (410, 900));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    step(&mut f, Action::GrowWindow(Direction::Left));

    assert_eq!(last_configured(&mut f, id, &surface), (410, 300));
    assert_eq!(
        window_position(&mut f, &window),
        before + Point::from((-10, 0))
    );
}

#[test]
fn a_fully_clamped_grow_is_a_clean_no_op() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window_with_limits(&mut f, id, "term", (400, 300), (0, 0), (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);
    let configures = configure_count(&mut f, id, &surface);

    step(&mut f, Action::GrowWindow(Direction::Left));

    assert_eq!(
        window_position(&mut f, &window),
        before,
        "no size was granted, so the anchor edge must not drift either"
    );
    assert_eq!(
        configure_count(&mut f, id, &surface),
        configures,
        "a zero-delta step sends no configure at all"
    );

    let client_window = f.client(id).window(&surface);
    client_window.set_max_size(500, 900);
    client_window.commit();
    f.double_roundtrip(id);
    step(&mut f, Action::GrowWindow(Direction::Left));
    assert_eq!(last_configured(&mut f, id, &surface), (420, 300));
}

#[test]
fn a_step_leaves_the_axis_it_does_not_name_alone() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window_with_limits(&mut f, id, "term", (1000, 300), (0, 0), (800, 900));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    step(&mut f, Action::GrowWindow(Direction::Up));

    assert_eq!(
        last_configured(&mut f, id, &surface),
        (1000, 320),
        "grow-window up must not narrow the window to its declared maximum"
    );
    assert_eq!(
        window_position(&mut f, &window),
        before + Point::from((0, -20)),
        "and the right edge, which no clamp may move, stays put"
    );
}

#[test]
fn a_zero_resize_step_does_nothing() {
    let mut f = Fixture::with_config(config(
        r#"
[navigation]
resize_step = 0
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);
    let configures = configure_count(&mut f, id, &surface);

    step(&mut f, Action::GrowWindow(Direction::Left));

    assert_eq!(window_position(&mut f, &window), before);
    assert_eq!(configure_count(&mut f, id, &surface), configures);

    f.state().config.resize_step = 20;
    step(&mut f, Action::GrowWindow(Direction::Left));
    assert_eq!(last_configured(&mut f, id, &surface), (420, 300));
}

#[test]
fn a_pathological_resize_step_does_not_overflow() {
    let mut f = Fixture::with_config(config(
        r#"
[navigation]
resize_step = 2147483647
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));

    step(&mut f, Action::GrowWindow(Direction::Right));

    assert!(last_configured(&mut f, id, &surface).0 > 400);
}

#[test]
fn a_pathological_resize_step_does_not_overflow_the_anchor_shift() {
    let mut f = Fixture::with_config(config(
        r#"
[navigation]
resize_step = 2147483647
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (-1000, 0), false);

    step(&mut f, Action::GrowWindow(Direction::Left));

    let (w, _) = last_configured(&mut f, id, &surface);
    assert_eq!(
        f.state().stage.position_of(&window).unwrap().x(),
        -1000.0 - f64::from(w - 400)
    );
}

#[test]
fn a_pathological_resize_step_does_not_overflow_the_snap_rect() {
    let mut f = Fixture::with_config(config(
        r#"
[navigation]
resize_step = 2147483647
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let element = StageWindow::Client(window.clone());
    f.state().map_window(element.clone(), (1000, -1000), false);

    step(&mut f, Action::GrowWindow(Direction::Right));

    step(&mut f, Action::GrowWindow(Direction::Up));

    assert!(f.state().snap_rect_for(&element).is_some());
}

#[test]
fn a_pinned_window_is_left_alone() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [320, 240]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "pin", (320, 240));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    assert!(
        !f.state().is_canvas_window(&window),
        "precondition: a pinned window holds no canvas rect"
    );
    let before = f.state().stage.position_of_i32(&window);
    let configures = configure_count(&mut f, id, &surface);

    step(&mut f, Action::GrowWindow(Direction::Right));

    assert_eq!(f.state().stage.position_of_i32(&window), before);
    assert_eq!(configure_count(&mut f, id, &surface), configures);

    step(&mut f, Action::TogglePinToScreen);
    step(&mut f, Action::GrowWindow(Direction::Right));
    assert_eq!(last_configured(&mut f, id, &surface), (340, 240));
}

#[test]
fn a_step_is_ignored_under_an_interactive_move_grab() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);
    let configures = configure_count(&mut f, id, &surface);

    f.state().arm_interactive_move(&window);
    step(&mut f, Action::GrowWindow(Direction::Left));
    assert_eq!(window_position(&mut f, &window), before);
    assert_eq!(configure_count(&mut f, id, &surface), configures);

    f.state().disarm_interactive_move(&window);
    step(&mut f, Action::GrowWindow(Direction::Left));
    assert_eq!(last_configured(&mut f, id, &surface), (420, 300));
}

#[test]
fn a_step_is_ignored_under_a_client_resize_grab() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);
    let configures = configure_count(&mut f, id, &surface);

    install_client_resize_grab(
        &mut f,
        &window,
        xdg_toplevel::ResizeEdge::Right,
        Point::from((before.x as f64 + 390.0, before.y as f64 + 150.0)),
        output,
        ClusterResizeSnapshot::empty(),
    );

    step(&mut f, Action::GrowWindow(Direction::Left));

    assert_eq!(window_position(&mut f, &window), before);
    assert_eq!(configure_count(&mut f, id, &surface), configures);

    end_grab(&mut f);
    ack_but_keep_size(&mut f, id, &surface);

    step(&mut f, Action::GrowWindow(Direction::Left));
    assert_eq!(last_configured(&mut f, id, &surface), (420, 300));
}

#[test]
fn repeated_grows_do_not_walk_a_client_that_keeps_its_size() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    for _ in 0..5 {
        step(&mut f, Action::GrowWindow(Direction::Left));
        ack_but_keep_size(&mut f, id, &surface);
    }

    assert_eq!(
        window.geometry().size,
        Size::from((400, 300)),
        "precondition: the client never took any of the sizes it was handed"
    );
    assert_eq!(
        window_position(&mut f, &window),
        before + Point::from((-20, 0)),
        "five refused steps leave one step's outstanding offer, not five steps of drift"
    );
}

#[test]
fn a_correction_carried_by_a_fully_clamped_step_still_lands_whole() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window_with_limits(&mut f, id, "term", (400, 300), (0, 0), (410, 900));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    step(&mut f, Action::GrowWindow(Direction::Left));
    assert_eq!(last_configured(&mut f, id, &surface), (410, 300));

    let client_window = f.client(id).window(&surface);
    client_window.set_max_size(400, 900);
    client_window.attach_new_buffer();
    client_window.ack_last_and_commit();
    f.double_roundtrip(id);
    assert_eq!(
        window_position(&mut f, &window),
        before + Point::from((-10, 0)),
        "precondition: the anchor still carries the offer the client declined"
    );
    let generation = f.state().render.blur_geometry_generation;

    step(&mut f, Action::GrowWindow(Direction::Left));

    assert_eq!(
        window_position(&mut f, &window),
        before,
        "the refused offer came back"
    );
    assert!(
        f.state().render.blur_geometry_generation > generation,
        "and the frost above the window it moved was refreshed with it"
    );
    let bw = f.state().default_border_width() as f64;
    assert_eq!(
        f.state().stable_snap_rects[&super::server_surface(&window).id()].x_low,
        before.x as f64 - bw,
        "as was the settled footprint the reflow measures against"
    );
}

#[test]
fn repeated_grows_of_the_far_edges_never_move_the_window() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let before = window_position(&mut f, &window);

    for _ in 0..5 {
        step(&mut f, Action::GrowWindow(Direction::DownRight));
        ack_but_keep_size(&mut f, id, &surface);
        assert_eq!(window_position(&mut f, &window), before);
        assert_eq!(
            last_configured(&mut f, id, &surface),
            (414, 314),
            "and each step still offers the client the same rect from the size \
             it kept, rather than stacking another step onto a refused one"
        );
    }
}

#[test]
fn a_refused_shrink_beside_a_neighbour_leaves_the_window_put() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "w", (400, 300));
    let w = window_by_app_id(&mut f, "w").unwrap();
    map_window(&mut f, id, "n", (400, 300));
    let n = window_by_app_id(&mut f, "n").unwrap();

    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state()
        .map_window(StageWindow::Client(w.clone()), (400, 300), true);
    f.state()
        .refresh_stable_snap_rect(&StageWindow::Client(w.clone()));
    let w_frame = f
        .state()
        .visual_frame_rect(&StageWindow::Client(w.clone()))
        .unwrap();
    let gap = f.state().config.snap_gap as i32;
    let bw = f.state().default_border_width();
    let n_loc = Point::from((w_frame.x_high as i32 + gap + bw, 300));
    f.state()
        .map_window(StageWindow::Client(n.clone()), canvas_loc(n_loc), false);
    f.state()
        .refresh_stable_snap_rect(&StageWindow::Client(n.clone()));
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&w, serial);

    step(&mut f, Action::ShrinkWindow(Direction::Left));
    let placed = window_position(&mut f, &w);
    assert_eq!(
        placed,
        Point::from((420, 300)),
        "precondition: the named edge walked inward and the right one held"
    );

    ack_but_keep_size(&mut f, id, &surface);

    assert_eq!(
        w.geometry().size,
        Size::from((400, 300)),
        "precondition: the client refused the smaller size"
    );
    assert_eq!(
        window_position(&mut f, &w),
        placed,
        "the refused shrink is not a grow past the settled footprint"
    );
    assert_eq!(
        window_position(&mut f, &n),
        n_loc,
        "and the neighbour is untouched either way"
    );
}

#[test]
fn repeated_grows_do_not_creep_on_a_client_that_snaps_its_size() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let right_edge = window_position(&mut f, &window).x + 400;

    for granted in [416, 432, 448, 464] {
        step(&mut f, Action::GrowWindow(Direction::Left));
        ack_with_size(&mut f, id, &surface, (granted, 300));
        assert_eq!(
            right_edge - (window_position(&mut f, &window).x + window.geometry().size.w),
            4,
            "after the step granted as {granted} the anchored right edge is off by one \
             step's remainder, the same as after the first"
        );
    }
}

#[test]
fn a_move_between_steps_voids_the_previous_promise() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();

    step(&mut f, Action::GrowWindow(Direction::Left));
    ack_but_keep_size(&mut f, id, &surface);
    step(&mut f, Action::NudgeWindow(Direction::Right));
    let after_nudge = window_position(&mut f, &window);

    step(&mut f, Action::GrowWindow(Direction::Left));

    assert_eq!(
        window_position(&mut f, &window),
        after_nudge + Point::from((-20, 0)),
        "the step measured from the nudged position, not the pre-nudge promise"
    );
}

#[test]
fn the_promise_does_not_transfer_to_another_window() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface_a = map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    step(&mut f, Action::GrowWindow(Direction::Left));
    ack_but_keep_size(&mut f, id, &surface_a);
    let placed_a = window_position(&mut f, &a);

    f.state()
        .map_window(StageWindow::Client(b.clone()), canvas_loc(placed_a), true);
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&b, serial);

    step(&mut f, Action::GrowWindow(Direction::Left));

    assert_eq!(
        window_position(&mut f, &b),
        placed_a + Point::from((-20, 0)),
        "B stepped off its own rect, not off A's outstanding promise"
    );
}

#[test]
fn a_self_resize_between_steps_voids_the_previous_promise() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();

    step(&mut f, Action::GrowWindow(Direction::Left));
    let placed = window_position(&mut f, &window);
    ack_with_size(&mut f, id, &surface, (500, 300));
    assert_eq!(
        window.geometry().size,
        Size::from((500, 300)),
        "precondition: the client took a size of its own, past the one offered"
    );

    step(&mut f, Action::GrowWindow(Direction::Left));

    assert_eq!(last_configured(&mut f, id, &surface), (520, 300));
    assert_eq!(
        window_position(&mut f, &window),
        placed + Point::from((-20, 0)),
        "the step measured from where the window is, not from a promise it never took"
    );
}

#[test]
fn a_step_during_fullscreen_exits_first_and_resizes_the_restored_window() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let key = super::server_surface(&window).id();
    let before = window_position(&mut f, &window);

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    assert!(f.state().is_fullscreen(), "precondition: fullscreen");

    step(&mut f, Action::GrowWindow(Direction::Right));

    assert!(!f.state().is_fullscreen());
    assert!(!f.state().pending_recenter.contains_key(&key));
    assert_eq!(last_configured(&mut f, id, &surface), (420, 300));
    assert_eq!(
        window_position(&mut f, &window),
        before,
        "the left edge anchors the grow, and no owed recenter moved it"
    );

    adopt_last_configure(&mut f, id, &surface);
    assert_eq!(
        window_position(&mut f, &window),
        before,
        "nor did the commit that configure provoked"
    );
}

#[test]
fn a_stand_in_shrink_stops_at_the_chrome_floor() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(tmp.path().join("session.json"));

    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((130, 130)), "s", "S");
    f.state().focus_and_raise_suspended(sid);
    assert_eq!(
        f.state().gated_suspended_focus(),
        Some(sid),
        "precondition: the stand-in holds focus"
    );
    let generation = f.state().render.blur_geometry_generation;

    step(&mut f, Action::ShrinkWindow(Direction::Left));

    let element = crate::state::StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    assert_eq!(
        f.state().find_suspended(sid).unwrap().size.get(),
        Size::from((120, 130))
    );
    assert_eq!(
        f.state().stage.position_of_i32(&element),
        Some(Point::from((410, 300))),
        "the floor granted 10px of the 20px step, and the left edge walked only that far"
    );
    assert!(f.state().render.blur_geometry_generation > generation);
    assert!(
        f.state().session_store_dirty(),
        "a stand-in's canvas rect is durable session state"
    );

    f.state().dismiss_suspended(sid);
    f.state().session_store_write_now();
}
