use asciiwm::desktop_entry::DesktopEntryCache;
use smithay::desktop::Window;
use smithay::output::Output;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Size};

use asciiwm::config::{Action, Direction};

use super::client::ClientId;
use super::real::TempDir;
use super::{
    Fixture, ack_with_size, adopt_last_configure, config, configure_count, last_configured,
    map_window, map_window_with_limits, park_view, settle, tick_until_settled, window_by_app_id,
    window_position,
};

type Surface = wayland_client::protocol::wl_surface::WlSurface;
type Placed<'a> = (&'a str, (i32, i32), (u16, u16));

const LOST: (i32, i32) = (3, 7);

fn fixture() -> (Fixture, ClientId) {
    let mut f = Fixture::with_config(config("[snap]\nouter_gap = 12.0\ngap = 12.0\n"));
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    (f, id)
}

fn origin() -> Point<f64, Logical> {
    Point::from((0.0, 0.0))
}

fn scene(
    f: &mut Fixture,
    id: ClientId,
    view: (Point<f64, Logical>, f64),
    others: &[Placed],
    window: Placed,
) -> (Window, Surface) {
    for &(name, loc, size) in others {
        map_window(f, id, name, size);
        let other = window_by_app_id(f, name).unwrap();
        f.state().map_window(other, loc, false);
    }
    let (name, loc, size) = window;
    let surface = map_window(f, id, name, size);
    let window = window_by_app_id(f, name).unwrap();
    f.state().map_window(window.clone(), loc, false);
    park_view(f, view.0, view.1);
    tick_until_settled(f);
    focus(f, &window);
    assert!(
        !f.state().stage.is_fill(&window),
        "precondition: not filled"
    );
    (window, surface)
}

fn focus(f: &mut Fixture, window: &Window) {
    f.state()
        .raise_and_focus(window, SERIAL_COUNTER.next_serial());
}

fn press(f: &mut Fixture) {
    f.state().execute_action(&Action::FillWindow);
}

fn press_and_adopt(f: &mut Fixture, id: ClientId, surface: &Surface) {
    press(f);
    f.double_roundtrip(id);
    adopt_last_configure(f, id, surface);
    tick_until_settled(f);
}

fn commit_cells(f: &mut Fixture, id: ClientId, surface: &Surface) {
    let (w, h) = last_configured(f, id, surface);
    ack_with_size(f, id, surface, ((w - LOST.0) as u16, (h - LOST.1) as u16));
    tick_until_settled(f);
}

fn pos(f: &mut Fixture, window: &Window) -> (i32, i32) {
    let p = window_position(f, window);
    (p.x, p.y)
}

fn drawn(window: &Window) -> (i32, i32) {
    let s = window.geometry().size;
    (s.w, s.h)
}

fn is_fill(f: &mut Fixture, window: &Window) -> bool {
    f.state().stage.is_fill(window)
}

fn nudge_there_and_back(f: &mut Fixture, window: &Window) {
    let before = pos(f, window);
    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Right));
    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Left));
    tick_until_settled(f);
    assert_eq!(pos(f, window), before, "precondition: nudged back");
    assert!(
        !is_fill(f, window),
        "precondition: the nudge cleared the fill"
    );
}

fn set_output_view(output: &Output, camera: Point<f64, Logical>, zoom: f64) {
    let mut os = crate::state::output_state(output);
    os.camera = camera;
    os.camera_target = None;
    os.zoom = zoom;
    os.zoom_target = None;
    os.zoom_animation_anchor = None;
}

fn center_window_and_settle(f: &mut Fixture, window: &Window) {
    focus(f, window);
    f.state().execute_action(&Action::CenterWindow);
    settle(f);
}

fn assert_view(f: &mut Fixture, camera: Point<f64, Logical>, zoom: f64) {
    let (c, z) = (f.state().camera(), f.state().zoom());
    assert!(
        (c.x - camera.x).abs() < 1e-6 && (c.y - camera.y).abs() < 1e-6 && (z - zoom).abs() < 1e-9,
        "the view is ({c:?}, {z}), wanted ({camera:?}, {zoom})"
    );
}

fn off_centre_by(f: &mut Fixture, window: &Window, by: f64) -> bool {
    let (camera, zoom) = (f.state().camera(), f.state().zoom());
    let p = window_position(f, window);
    let s = window.geometry().size;
    let centre: Point<f64, Logical> = Point::from((
        (p.x as f64 + s.w as f64 / 2.0 - camera.x) * zoom,
        (p.y as f64 + s.h as f64 / 2.0 - camera.y) * zoom,
    ));
    let vc = f.state().usable_center_screen();
    (centre.x - vc.x).abs() > by || (centre.y - vc.y).abs() > by
}

fn zoomed_slot(f: &mut Fixture, id: ClientId) -> (Window, Surface) {
    scene(
        f,
        id,
        (Point::from((5000.0, 5000.0)), 0.5),
        &[("b", (5012, 5012), (600, 2136))],
        ("a", (5624, 5012), (3204, 2136)),
    )
}

fn caged(f: &mut Fixture, id: ClientId, size: Option<(i32, i32)>) -> (Window, Surface) {
    let others = [
        ("left", (100, 0), (388, 1000)),
        ("right", (912, 0), (388, 1000)),
        ("top", (500, 0), (400, 388)),
        ("bottom", (500, 712), (400, 288)),
    ];
    for (name, loc, size) in others {
        map_window(f, id, name, size);
        let other = window_by_app_id(f, name).unwrap();
        f.state().map_window(other, loc, false);
    }
    let surface = match size {
        Some(fixed) => map_window_with_limits(f, id, "a", (400, 300), fixed, fixed),
        None => map_window(f, id, "a", (400, 300)),
    };
    let window = window_by_app_id(f, "a").unwrap();
    f.state().map_window(window.clone(), (500, 400), false);
    park_view(f, origin(), 1.0);
    tick_until_settled(f);
    focus(f, &window);
    (window, surface)
}

#[test]
fn an_in_place_fill_sends_nothing_moves_nothing_and_animates_nothing() {
    let (mut f, id) = fixture();
    let (a, surface) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (12, 12), (1896, 1056)),
    );
    let configures = configure_count(&mut f, id, &surface);

    press(&mut f);
    f.double_roundtrip(id);

    assert!(is_fill(&mut f, &a), "precondition: the fill marked it");
    assert_eq!(
        (
            configure_count(&mut f, id, &surface),
            pos(&mut f, &a),
            drawn(&a),
            f.state().window_animations.is_active(),
        ),
        (configures, (12, 12), (1896, 1056), false)
    );
}

#[test]
fn center_window_returns_to_the_view_of_an_in_place_fill() {
    let (mut f, id) = fixture();
    let (a, _) = zoomed_slot(&mut f, id);
    press(&mut f);
    assert!(is_fill(&mut f, &a), "precondition: the fill marked it");
    assert!(
        off_centre_by(&mut f, &a, 100.0),
        "precondition: centring would pick another view"
    );

    park_view(&mut f, Point::from((0.0, 0.0)), 1.0);
    center_window_and_settle(&mut f, &a);

    assert_view(&mut f, Point::from((5000.0, 5000.0)), 0.5);
}

#[test]
fn focus_center_returns_to_the_view_of_an_in_place_fill() {
    let (mut f, id) = fixture();
    let (a, _) = zoomed_slot(&mut f, id);
    press(&mut f);
    assert!(is_fill(&mut f, &a), "precondition: the fill marked it");

    park_view(&mut f, Point::from((5300.0, 5200.0)), 0.5);
    f.state().warp_pointer(Point::from((7226.0, 6080.0)));
    f.state().execute_action(&Action::FocusCenter);
    settle(&mut f);

    assert_view(&mut f, Point::from((5000.0, 5000.0)), 0.5);
}

#[test]
fn a_second_press_at_the_same_view_keeps_the_window_filled() {
    let (mut f, id) = fixture();
    let (a, surface) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (12, 12), (1896, 1056)),
    );
    let configures = configure_count(&mut f, id, &surface);

    press(&mut f);
    press(&mut f);
    press(&mut f);

    assert_eq!(
        (
            is_fill(&mut f, &a),
            pos(&mut f, &a),
            configure_count(&mut f, id, &surface)
        ),
        (true, (12, 12), configures)
    );
}

#[test]
fn a_second_press_from_another_view_saves_that_view() {
    let (mut f, id) = fixture();
    let (a, surface) = caged(&mut f, id, None);
    press(&mut f);
    assert!(
        is_fill(&mut f, &a),
        "precondition: the cage holds it in place"
    );

    park_view(&mut f, Point::from((50.0, 30.0)), 1.0);
    let configures = configure_count(&mut f, id, &surface);
    press(&mut f);
    assert!(
        is_fill(&mut f, &a) && configure_count(&mut f, id, &surface) == configures,
        "still filled, nothing sent"
    );

    park_view(&mut f, Point::from((900.0, 700.0)), 1.0);
    center_window_and_settle(&mut f, &a);

    assert_view(&mut f, Point::from((50.0, 30.0)), 1.0);
}

#[test]
fn a_window_that_already_fills_zoomed_out_grows_then_returns_to_its_rect() {
    let (mut f, id) = fixture();
    let (a, surface) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (12, 12), (800, 600)),
    );
    ack_with_size(&mut f, id, &surface, (1896, 1056));
    tick_until_settled(&mut f);
    assert_eq!(pos(&mut f, &a), (12, 12), "precondition: at the fill rect");
    assert_eq!(drawn(&a), (1896, 1056), "precondition: at the fill size");
    assert_eq!(
        f.state().stage.restore_size(&a),
        Some(Size::from((800, 600))),
        "precondition: the restore size is older than the rect"
    );

    press(&mut f);
    assert!(is_fill(&mut f, &a), "precondition: marked in place");
    park_view(&mut f, origin(), 0.5);
    press_and_adopt(&mut f, id, &surface);
    assert_eq!(
        (pos(&mut f, &a), drawn(&a)),
        ((12, 12), (3816, 2136)),
        "precondition: zoomed out it grows"
    );

    press_and_adopt(&mut f, id, &surface);

    assert_eq!((pos(&mut f, &a), drawn(&a)), ((12, 12), (1896, 1056)));
}

#[test]
fn a_fixed_size_window_that_does_not_fill_its_space_gets_no_status() {
    let (mut f, id) = fixture();
    let surface = map_window_with_limits(&mut f, id, "a", (400, 300), (400, 300), (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(a.clone(), (500, 400), false);
    park_view(&mut f, origin(), 1.0);
    focus(&mut f, &a);
    let configures = configure_count(&mut f, id, &surface);

    press(&mut f);

    assert_eq!(
        (is_fill(&mut f, &a), configure_count(&mut f, id, &surface)),
        (false, configures)
    );
}

#[test]
fn a_window_held_back_by_a_maximum_alone_gets_no_status() {
    let (mut f, id) = fixture();
    let _ = map_window_with_limits(&mut f, id, "a", (1000, 800), (0, 0), (1000, 800));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(a.clone(), (300, 100), false);
    park_view(&mut f, origin(), 1.0);
    focus(&mut f, &a);

    press(&mut f);

    assert!(!is_fill(&mut f, &a));
}

#[test]
fn a_fixed_size_window_that_exactly_fits_its_slot_gets_the_status() {
    let (mut f, id) = fixture();
    let (a, _) = caged(&mut f, id, Some((400, 300)));

    press(&mut f);

    assert!(is_fill(&mut f, &a));
}

fn terminal_in_place(f: &mut Fixture, id: ClientId) -> (Window, Surface) {
    let (a, surface) = scene(
        f,
        id,
        (origin(), 1.0),
        &[("b", (12, 12), (600, 1056))],
        ("a", (700, 300), (800, 600)),
    );
    press(f);
    assert_eq!(
        last_configured(f, id, &surface),
        (1284, 1056),
        "precondition: the slot beside the neighbour"
    );
    commit_cells(f, id, &surface);
    nudge_there_and_back(f, &a);
    assert_eq!(pos(f, &a), (624, 12), "precondition: at the slot's corner");
    (a, surface)
}

#[test]
fn a_terminal_pressed_in_place_again_and_again_never_moves() {
    let (mut f, id) = fixture();
    let (a, surface) = terminal_in_place(&mut f, id);
    let configures = configure_count(&mut f, id, &surface);

    for _ in 0..4 {
        press(&mut f);
        assert!(is_fill(&mut f, &a), "filled");
        assert_eq!(
            (
                pos(&mut f, &a),
                drawn(&a),
                configure_count(&mut f, id, &surface)
            ),
            ((624, 12), (1284 - LOST.0, 1056 - LOST.1), configures)
        );
    }
}

#[test]
fn a_terminal_marked_in_place_grows_zoomed_out_and_returns_to_its_corner_every_time() {
    let (mut f, id) = fixture();
    let (a, surface) = terminal_in_place(&mut f, id);

    for pair in 1..=3 {
        park_view(&mut f, origin(), 1.0);
        press(&mut f);
        assert!(is_fill(&mut f, &a), "pair {pair}: marked in place");

        park_view(&mut f, Point::from((0.0, -500.0)), 0.5);
        press(&mut f);
        assert_eq!(last_configured(&mut f, id, &surface), (3204, 2136));
        assert_eq!(pos(&mut f, &a), (624, -488), "pair {pair}: grown");
        commit_cells(&mut f, id, &surface);

        press(&mut f);
        assert_eq!(last_configured(&mut f, id, &surface), (1284, 1056));
        commit_cells(&mut f, id, &surface);
        assert_eq!(
            (pos(&mut f, &a), drawn(&a)),
            ((624, 12), (1284 - LOST.0, 1056 - LOST.1)),
            "pair {pair}: back in the slot"
        );
    }
}

#[test]
fn a_terminal_filled_and_unfilled_repeatedly_returns_to_its_corner() {
    let (mut f, id) = fixture();
    let (a, surface) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (300, 300), (800, 600)),
    );

    for pair in 1..=3 {
        press(&mut f);
        commit_cells(&mut f, id, &surface);
        assert!(is_fill(&mut f, &a), "pair {pair}: filled");

        press(&mut f);
        assert_eq!(last_configured(&mut f, id, &surface), (800, 600));
        commit_cells(&mut f, id, &surface);

        assert_eq!(
            pos(&mut f, &a),
            (300, 300),
            "pair {pair}: back at its corner"
        );
        assert!(!is_fill(&mut f, &a), "pair {pair}: unfilled");
    }
}

#[test]
fn a_terminal_sized_by_a_step_returns_to_its_corner_after_each_fill_and_unfill() {
    let (mut f, id) = fixture();
    let (a, surface) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (300, 300), (800, 600)),
    );
    f.state()
        .execute_action(&Action::GrowWindow(Direction::Right));
    assert_eq!(last_configured(&mut f, id, &surface), (820, 600));
    commit_cells(&mut f, id, &surface);
    assert_eq!(
        f.state().stage.restore_size(&a),
        Some(Size::from((820, 600))),
        "precondition: the restore size is the one asked for, not the one drawn"
    );

    for pair in 1..=3 {
        press(&mut f);
        commit_cells(&mut f, id, &surface);
        assert!(is_fill(&mut f, &a), "pair {pair}: filled");

        press(&mut f);
        assert_eq!(last_configured(&mut f, id, &surface), (820, 600));
        commit_cells(&mut f, id, &surface);

        assert_eq!(
            pos(&mut f, &a),
            (300, 300),
            "pair {pair}: back at its corner"
        );
    }
}

#[test]
fn a_fill_while_a_fullscreen_exit_owes_a_recenter_keeps_the_window_and_its_view() {
    let (mut f, id) = fixture();
    let (a, surface) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[("b", (12, 12), (600, 1056))],
        ("a", (624, 12), (1284, 1056)),
    );
    f.state().execute_action(&Action::ToggleFullscreen);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);

    f.state().execute_action(&Action::ToggleFullscreen);
    f.double_roundtrip(id);
    settle(&mut f);
    assert_eq!(
        last_configured(&mut f, id, &surface),
        (1284, 1056),
        "precondition: asked to go back to the slot's size"
    );
    press(&mut f);
    assert!(is_fill(&mut f, &a), "precondition: marked in place");

    commit_cells(&mut f, id, &surface);
    assert_eq!(pos(&mut f, &a), (624, 12), "the late commit moved nothing");

    park_view(&mut f, Point::from((4000.0, 3000.0)), 1.0);
    center_window_and_settle(&mut f, &a);
    assert_view(&mut f, origin(), 1.0);
}

#[test]
fn a_terminal_marked_in_place_leaves_fullscreen_at_the_same_corner_and_view() {
    let (mut f, id) = fixture();
    let (a, surface) = terminal_in_place(&mut f, id);
    press(&mut f);
    assert!(is_fill(&mut f, &a), "precondition: marked in place");
    assert!(
        off_centre_by(&mut f, &a, 100.0),
        "precondition: centring would pick another view"
    );

    f.state().execute_action(&Action::ToggleFullscreen);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    f.state().execute_action(&Action::ToggleFullscreen);
    f.double_roundtrip(id);
    commit_cells(&mut f, id, &surface);
    settle(&mut f);

    assert_eq!(pos(&mut f, &a), (624, 12));
    assert!(is_fill(&mut f, &a), "still filled");
    park_view(&mut f, Point::from((4000.0, 3000.0)), 1.0);
    center_window_and_settle(&mut f, &a);
    assert_view(&mut f, origin(), 1.0);
}

#[test]
fn a_window_pinned_panned_and_unpinned_never_jumps_back_to_where_it_was_marked() {
    let (mut f, id) = fixture();
    let (a, _) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (12, 12), (1896, 1056)),
    );
    press(&mut f);
    assert!(is_fill(&mut f, &a), "precondition: marked in place");

    f.state().execute_action(&Action::TogglePinToScreen);
    park_view(&mut f, Point::from((4000.0, 3000.0)), 1.0);
    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(!f.state().is_pinned(&a), "precondition: unpinned");
    assert_eq!(
        pos(&mut f, &a),
        (4012, 3012),
        "precondition: the unpin moved it to the new view"
    );
    assert!(is_fill(&mut f, &a), "precondition: it kept its fill");

    for press_no in 1..=2 {
        press(&mut f);
        assert_eq!(
            (pos(&mut f, &a), is_fill(&mut f, &a)),
            ((4012, 3012), true),
            "press {press_no}"
        );
    }
}

#[test]
fn a_window_unpinned_zoomed_out_grows_then_unfills_to_where_it_was_unpinned() {
    let (mut f, id) = fixture();
    let (a, surface) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (12, 12), (1896, 1056)),
    );
    press(&mut f);
    assert!(is_fill(&mut f, &a), "precondition: marked in place");

    f.state().execute_action(&Action::TogglePinToScreen);
    park_view(&mut f, Point::from((4000.0, 3000.0)), 0.5);
    f.state().execute_action(&Action::TogglePinToScreen);
    assert_eq!(
        pos(&mut f, &a),
        (4024, 3024),
        "precondition: moved by the unpin"
    );
    assert!(is_fill(&mut f, &a), "precondition: it kept its fill");

    press_and_adopt(&mut f, id, &surface);
    assert_eq!(
        (pos(&mut f, &a), drawn(&a)),
        ((4012, 3012), (3816, 2136)),
        "precondition: the larger view makes it grow"
    );
    press_and_adopt(&mut f, id, &surface);

    assert_eq!((pos(&mut f, &a), drawn(&a)), ((4024, 3024), (1896, 1056)));
}

#[test]
fn a_second_press_before_the_client_answers_a_fill_that_grew_down_and_right_unfills() {
    let (mut f, id) = fixture();
    let (a, surface) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (12, 12), (800, 600)),
    );

    press(&mut f);
    f.double_roundtrip(id);
    assert_eq!(
        last_configured(&mut f, id, &surface),
        (1896, 1056),
        "precondition: the fill asked for more"
    );
    assert_eq!(
        pos(&mut f, &a),
        (12, 12),
        "precondition: only right and down"
    );

    press(&mut f);

    assert_eq!(
        (is_fill(&mut f, &a), last_configured(&mut f, id, &surface)),
        (false, (800, 600))
    );
}

#[test]
fn the_view_saved_by_an_in_place_fill_is_the_pointer_displays() {
    let mut f = Fixture::with_config(config("[snap]\nouter_gap = 10.0\ngap = 10.0\n"));
    let first = f.add_output(1, (1920, 1080));
    let second = f.add_output(2, (1280, 720));
    f.skip_baseline_check();
    let id = f.add_client();
    set_output_view(&second, origin(), 0.5);
    set_output_view(&first, origin(), 1.0);
    map_window(&mut f, id, "a", (2540, 1420));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(a.clone(), (10, 10), false);
    focus(&mut f, &a);
    f.state().focused_output = Some(second.clone());

    press(&mut f);
    assert!(is_fill(&mut f, &a), "precondition: marked in place");

    set_output_view(&second, Point::from((30_000.0, 30_000.0)), 1.0);
    center_window_and_settle(&mut f, &a);

    let (camera, zoom) = {
        let os = crate::state::output_state(&second);
        (os.camera, os.zoom)
    };
    assert!(
        camera.x.abs() < 1e-6 && camera.y.abs() < 1e-6 && (zoom - 0.5).abs() < 1e-9,
        "the second display went back to its own view: ({camera:?}, {zoom})"
    );
}

#[test]
fn a_fill_during_an_owed_unfill_leaves_a_stand_in_the_size_of_the_window() {
    let tmp = TempDir::new();
    std::fs::write(
        tmp.path().join("a.desktop"),
        "[Desktop Entry]\nType=Application\nName=a\nExec=a\n",
    )
    .unwrap();
    let mut f = Fixture::with_config(config(
        "[snap]\nouter_gap = 12.0\ngap = 12.0\n[session]\nsuspend_on_close = true\n",
    ));
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    f.state().desktop_entry_cache = Some(DesktopEntryCache::new(vec![tmp.path().to_path_buf()]));
    let id = f.add_client();
    let (a, surface) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (12, 12), (1896, 1056)),
    );
    f.state().touch_young_window(&a);
    press(&mut f);
    park_view(&mut f, origin(), 0.5);
    press_and_adopt(&mut f, id, &surface);
    assert_eq!(drawn(&a), (3816, 2136), "precondition: grown");

    press(&mut f);
    f.double_roundtrip(id);
    park_view(&mut f, origin(), 1.0);
    press(&mut f);
    adopt_last_configure(&mut f, id, &surface);
    assert_eq!(drawn(&a), (1896, 1056), "precondition: back at its size");

    f.client(id).window(&surface).destroy();
    f.roundtrip(id);
    f.dispatch();

    let stand_in = f
        .state()
        .stage
        .windows()
        .find_map(|w| w.suspended().map(|s| s.id))
        .expect("the close left a stand-in");
    assert_eq!(
        f.state().find_suspended(stand_in).unwrap().size.get(),
        Size::from((1896, 1031))
    );
}

#[test]
fn ipc_mode_is_fill_after_an_in_place_fill() {
    let (mut f, id) = fixture();
    let (_, _) = scene(
        &mut f,
        id,
        (origin(), 1.0),
        &[],
        ("a", (12, 12), (1896, 1056)),
    );

    press(&mut f);

    let mode = f
        .state()
        .window_inventory()
        .into_iter()
        .find(|w| w.app_id == "a")
        .unwrap()
        .mode;
    assert_eq!(mode, crate::ipc::protocol::WindowMode::Fill);
}
