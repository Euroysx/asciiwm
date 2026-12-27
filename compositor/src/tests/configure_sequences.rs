use asciiwm::canvas::{CanvasLoc, Chrome};
use asciiwm::config::{Action, BTN_LEFT, Config, DecorationMode, Direction};
use smithay::backend::input::{AxisSource, InputTime};
use smithay::input::pointer::MotionEvent;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Size};
use smithay::wayland::shell::wlr_layer::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1;

use crate::ipc::protocol::{Request, Response, WindowSelector};
use crate::state::StageWindow;

use super::input_backend::{FakeDevice, axis_at, key_press, key_release, pointer_to};
use super::{
    Fixture, PositionOfI32, TICK, adopt_last_configure, canvas_loc, client_sees_maximized, config,
    map_top_panel, park_view, settle, window_by_app_id,
};

fn config_outer_gap() -> Config {
    config("[snap]\nouter_gap = 12.0\n")
}

fn config_no_outer_gap() -> Config {
    config("[snap]\nouter_gap = 0.0\n")
}

fn map_settled(
    f: &mut Fixture,
    id: super::client::ClientId,
    app_id: &str,
    size: (u16, u16),
) -> wayland_client::protocol::wl_surface::WlSurface {
    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id(app_id);
    window.commit();
    f.roundtrip(id);

    let window = f.client(id).window(&surface);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
    f.client(id).window(&surface).format_recent_configures();
    surface
}

fn origin_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });
}

fn screen_pos_of(
    loc: Point<f64, Logical>,
    camera: Point<f64, Logical>,
    zoom: f64,
) -> Point<f64, Logical> {
    Point::from(((loc.x - camera.x) * zoom, (loc.y - camera.y) * zoom))
}

fn center_screen_of(
    f: &mut Fixture,
    window: &smithay::desktop::Window,
    camera: Point<f64, Logical>,
    zoom: f64,
) -> Point<f64, Logical> {
    let loc = f.state().stage.position_of_i32(window).unwrap();
    let size = window.geometry().size;
    screen_pos_of(
        Point::from((
            loc.x as f64 + size.w as f64 / 2.0,
            loc.y as f64 + size.h as f64 / 2.0,
        )),
        camera,
        zoom,
    )
}

fn pt(x: f64, y: f64) -> Point<f64, Logical> {
    Point::from((x, y))
}

fn motion(f: &mut Fixture, loc: Point<f64, Logical>) {
    let pointer = f.state().seat.get_pointer().unwrap();
    let event = MotionEvent {
        location: loc,
        serial: SERIAL_COUNTER.next_serial(),
        time: InputTime::from_millis(0),
    };
    pointer.motion(f.state(), None, &event);
}

fn end_swipe(f: &mut Fixture) {
    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    pointer.unset_grab(f.state(), serial, InputTime::from_millis(0));
}

#[test]
fn grow_reflows_off_a_stand_in_neighbor() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let a_elem = StageWindow::Client(a.clone());
    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state().map_window(a.clone(), (400, 300), false);
    f.state().refresh_stable_snap_rect(&a_elem);

    let a_frame = f.state().visual_frame_rect(&a_elem).unwrap();
    let gap = f.state().config.snap_gap as i32;
    let bw = f.state().default_border_width();
    let sx = a_frame.x_high as i32 + gap + bw;
    let sid = f
        .state()
        .insert_suspended_for_test(1, (sx, 300), Size::from((300, 400)), "s", "S");
    let standin = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let standin_frame = f.state().visual_frame_rect(&standin).unwrap();

    let before = f.state().stage.position_of_i32(&a_elem).unwrap();

    let win = f.client(id).window(&a_surface);
    win.set_size(1000, 600);
    win.attach_new_buffer();
    win.commit();
    f.double_roundtrip(id);

    let after = f.state().stage.position_of_i32(&a_elem).unwrap();
    assert_ne!(after, before, "the grown window relocated off the stand-in");
    let a_after = f.state().visual_frame_rect(&a_elem).unwrap();
    let overlaps = a_after.x_low < standin_frame.x_high
        && standin_frame.x_low < a_after.x_high
        && a_after.y_low < standin_frame.y_high
        && standin_frame.y_low < a_after.y_high;
    assert!(!overlaps, "and no longer overlaps the stand-in frame");

    f.state().dismiss_suspended(sid);
}

#[test]
fn initial_burst_is_a_single_configure() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.commit();
    f.double_roundtrip(id);

    let window = f.client(id).window(&surface);
    assert_eq!(window.recent_configures().count(), 1);
}

#[test]
fn fullscreen_reassert_is_idempotent() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fs", (800, 600));
    let window = f.client(id).window(&surface);
    window.set_fullscreen(None);
    f.double_roundtrip(id);
    f.client(id).window(&surface).ack_last_and_commit();
    f.double_roundtrip(id);
    f.client(id).window(&surface).format_recent_configures();

    let window = f.client(id).window(&surface);
    window.set_fullscreen(None);
    f.double_roundtrip(id);

    let window = f.client(id).window(&surface);
    let configures = window.format_recent_configures();
    for line in configures.lines() {
        assert!(
            line.contains("size: 1920 × 1080") && line.contains("Fullscreen"),
            "re-assert must only repeat the fullscreen configure, got:\n{configures}"
        );
    }
}

fn map_fs(
    f: &mut Fixture,
    id: super::client::ClientId,
) -> (
    wayland_client::protocol::wl_surface::WlSurface,
    smithay::desktop::Window,
) {
    let surface = map_settled(f, id, "fs", (800, 600));
    let window = window_by_app_id(f, "fs").unwrap();
    (surface, window)
}

fn enter_fullscreen(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    window: &smithay::desktop::Window,
) {
    f.client(id).window(surface).set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(f, id, surface);
    f.double_roundtrip(id);
    assert!(
        f.state().stage.is_fullscreen(window),
        "test setup bug: the window must be fullscreen"
    );
    f.client(id).window(surface).format_recent_configures();
}

fn leave_fullscreen(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) {
    f.client(id).window(surface).unset_fullscreen();
    f.double_roundtrip(id);
    adopt_last_configure(f, id, surface);
    f.double_roundtrip(id);
}

fn answer_to(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    request: fn(&super::client::Window),
) -> (
    Vec<wayland_protocols::xdg::shell::client::xdg_toplevel::State>,
    Vec<Vec<wayland_protocols::xdg::shell::client::xdg_toplevel::State>>,
) {
    let window = f.client(id).window(surface);
    let seen = window.configures_received.len();
    let before = window.configures_received.last().unwrap().1.states.clone();
    request(window);
    f.double_roundtrip(id);
    let answers = f.client(id).window(surface).configures_received[seen..]
        .iter()
        .map(|(_, configure)| configure.states.clone())
        .collect();
    (before, answers)
}

#[test]
fn a_maximize_request_on_a_fullscreen_window_is_ignored() {
    use wayland_protocols::xdg::shell::client::xdg_toplevel::State;

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (surface, window) = map_fs(&mut f, id);
    enter_fullscreen(&mut f, id, &surface, &window);
    let parked = f.state().stage.position_of_i32(&window);

    let (before, answers) = answer_to(&mut f, id, &surface, |w| w.set_maximized());

    assert!(
        !answers.is_empty(),
        "the request must be answered with a configure"
    );
    assert!(
        answers.iter().all(|states| *states == before
            && states.contains(&State::Fullscreen)
            && !states.contains(&State::Maximized)),
        "the answer must leave the states as they were (fullscreen, not maximized): \
         before {before:?}, got {answers:?}"
    );
    assert!(
        !f.state().stage.is_fit(&window),
        "no fit may run under the fullscreen"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        parked,
        "the parked window must not move"
    );

    leave_fullscreen(&mut f, id, &surface);
    assert!(
        !f.state().stage.is_fullscreen(&window) && !f.state().stage.is_fit(&window),
        "the exit must land the window windowed"
    );
    assert!(
        !client_sees_maximized(&mut f, id, &surface),
        "the exit must not configure the window maximized"
    );
}

#[test]
fn an_unmaximize_request_on_a_fullscreen_fit_window_is_ignored() {
    use wayland_protocols::xdg::shell::client::xdg_toplevel::State;

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (surface, window) = map_fs(&mut f, id);
    fit_and_settle(&mut f, &window, id, &surface);
    assert!(
        f.state().stage.is_fit(&window),
        "test setup bug: the window must be fit"
    );
    enter_fullscreen(&mut f, id, &surface, &window);
    let parked = f.state().stage.position_of_i32(&window);

    let (before, answers) = answer_to(&mut f, id, &surface, |w| w.unset_maximized());

    assert!(
        !answers.is_empty(),
        "the request must be answered with a configure"
    );
    assert!(
        answers
            .iter()
            .all(|states| *states == before && states.contains(&State::Fullscreen)),
        "the answer must leave the states as they were: before {before:?}, got {answers:?}"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        parked,
        "the parked window must not move"
    );
    assert!(
        f.state().stage.is_fullscreen(&window),
        "the window must stay fullscreen"
    );

    leave_fullscreen(&mut f, id, &surface);
    assert!(
        f.state().stage.is_fit(&window),
        "the exit must return the window to its fit"
    );
}

#[test]
fn second_fullscreen_displaces_first() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let first = map_settled(&mut f, id, "first", (800, 600));
    let second = map_settled(&mut f, id, "second", (400, 300));

    let window = f.client(id).window(&first);
    window.set_fullscreen(None);
    f.double_roundtrip(id);
    f.client(id).window(&first).ack_last_and_commit();
    f.double_roundtrip(id);
    f.client(id).window(&first).format_recent_configures();

    let window = f.client(id).window(&second);
    window.set_fullscreen(None);
    f.double_roundtrip(id);

    let first_configures = f.client(id).window(&first).format_recent_configures();
    assert!(
        first_configures.contains("size: 800 × 600") && !first_configures.contains("Fullscreen"),
        "displaced window must get its windowed configure back, got:\n{first_configures}"
    );
    assert_eq!(
        first_configures.lines().count(),
        1,
        "displaced window must get exactly one configure, got:\n{first_configures}"
    );
    assert!(
        !first_configures.contains("Activated"),
        "displaced window's exit configure must carry the deactivate, got:\n{first_configures}"
    );
    let second_configures = f.client(id).window(&second).format_recent_configures();
    assert!(
        second_configures.contains("size: 1920 × 1080") && second_configures.contains("Fullscreen"),
        "takeover window must get the fullscreen configure, got:\n{second_configures}"
    );
    let mapped = window_by_app_id(&mut f, "second").unwrap();
    assert_eq!(
        f.state().stage.fullscreen_output_of(&mapped),
        Some("HEADLESS-1")
    );
}

#[test]
fn fit_round_trip_restores_exact_size() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fit", (800, 600));
    let window = window_by_app_id(&mut f, "fit").unwrap();

    f.state().toggle_fit_window(&window);
    f.double_roundtrip(id);
    let client_window = f.client(id).window(&surface);
    let fit_configures = client_window.format_recent_configures();
    assert!(
        fit_configures.contains("size:") && !fit_configures.contains("size: 800 × 600"),
        "fit must configure a new (viewport-fitted) size, got:\n{fit_configures}"
    );
    let (w, h) = client_window.configures_received.last().unwrap().1.size;
    let client_window = f.client(id).window(&surface);
    client_window.set_size(w as u16, h as u16);
    client_window.ack_last_and_commit();
    f.double_roundtrip(id);

    f.state().toggle_fit_window(&window);
    f.double_roundtrip(id);
    let configures = f.client(id).window(&surface).format_recent_configures();
    assert!(
        configures.contains("size: 800 × 600"),
        "fit exit must restore the exact pre-fit size, got:\n{configures}"
    );
    assert!(!f.state().stage.is_fit(&window));
}

#[test]
fn fast_fit_unfit_does_not_teleport_window_on_next_resize() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (800, 600));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (400, 300), false);

    f.state().toggle_fit_window(&window);
    f.state().toggle_fit_window(&window);
    assert!(!f.state().stage.is_fit(&window));
    f.double_roundtrip(id);

    adopt_last_configure(&mut f, id, &surface);

    let pos = f.state().stage.position_of_i32(&window).unwrap();
    let center = pt(pos.x as f64 + 400.0, pos.y as f64 + 300.0);
    assert!(f.state().try_start_gesture_move(center, false));
    motion(&mut f, center + pt(100.0, 30.0));
    end_swipe(&mut f);
    let dragged_to = f.state().stage.position_of_i32(&window).unwrap();
    assert_eq!(
        dragged_to,
        pos + Point::from((100, 30)),
        "precondition: the drag landed at its natural destination"
    );

    let grab_at = pt(dragged_to.x as f64 + 700.0, dragged_to.y as f64 + 300.0);
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    motion(&mut f, grab_at + pt(100.0, 0.0));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    end_swipe(&mut f);

    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(dragged_to),
        "the resize must not teleport the window back toward the unfit's center"
    );
}

#[test]
fn unfit_after_fullscreen_exit_drops_the_stale_recenter_so_the_next_resize_does_not_teleport() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();
    map_top_panel(&mut f, id, 100);

    let surface = map_settled(&mut f, id, "a", (1920, 1080));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (0, 0), false);

    f.state().toggle_fit_window(&window);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    assert!(f.state().stage.is_fit(&window), "precondition: fit");

    let cw = f.client(id).window(&surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    assert!(
        f.state().stage.is_fullscreen(&window),
        "precondition: fullscreen"
    );

    let cw = f.client(id).window(&surface);
    cw.unset_fullscreen();
    f.double_roundtrip(id);
    let root = super::server_surface(&window);
    assert!(
        f.state().pending_recenter.contains_key(&root.id()),
        "precondition: the fullscreen exit left a recenter owed"
    );
    assert!(
        f.state().stage.is_fit(&window),
        "precondition: fit membership survives fullscreen"
    );

    f.state().toggle_fit_window(&window);
    assert!(!f.state().stage.is_fit(&window));
    assert!(
        !f.state().pending_recenter.contains_key(&root.id()),
        "the equal-size branch settles in place, so it must drop the owed recenter"
    );
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    let pos = f.state().stage.position_of_i32(&window).unwrap();
    let center = pt(pos.x as f64 + 960.0, pos.y as f64 + 540.0);
    assert!(f.state().try_start_gesture_move(center, false));
    motion(&mut f, center + pt(100.0, 30.0));
    end_swipe(&mut f);
    let dragged_to = f.state().stage.position_of_i32(&window).unwrap();
    assert_eq!(
        dragged_to,
        pos + Point::from((100, 30)),
        "precondition: the drag landed at its natural destination"
    );

    let grab_at = pt(dragged_to.x as f64 + 1900.0, dragged_to.y as f64 + 540.0);
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    motion(&mut f, grab_at + pt(100.0, 0.0));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    end_swipe(&mut f);

    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(dragged_to),
        "the resize must not teleport the window back toward the fullscreen exit's stale center"
    );
}

#[test]
fn unfill_after_fullscreen_exit_drops_the_stale_recenter_so_the_next_resize_does_not_teleport() {
    let mut f = Fixture::with_config(config_outer_gap());
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (1920, 1080));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (0, 0), false);

    let grab_at = pt(1900.0, 540.0);
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    motion(&mut f, grab_at + pt(-100.0, 0.0));
    motion(&mut f, grab_at);
    end_swipe(&mut f);

    f.state().toggle_fill_window(&window);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: the fill ran"
    );

    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    assert_eq!(
        f.state().stage.restore_size(&window),
        Some(Size::from((1896, 1056))),
        "precondition: the settle re-anchored restore_size to the filled size"
    );

    let cw = f.client(id).window(&surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    assert!(
        f.state().stage.is_fullscreen(&window),
        "precondition: fullscreen"
    );
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: fill membership survives fullscreen"
    );

    let cw = f.client(id).window(&surface);
    cw.unset_fullscreen();
    f.double_roundtrip(id);
    let root = super::server_surface(&window);
    assert!(
        f.state().pending_recenter.contains_key(&root.id()),
        "precondition: the fullscreen exit left a recenter owed"
    );

    f.state().toggle_fill_window(&window);
    assert!(!f.state().stage.is_fill(&window));
    assert!(
        !f.state().pending_recenter.contains_key(&root.id()),
        "the equal-size branch settles in place, so it must drop the owed recenter"
    );
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    let pos = f.state().stage.position_of_i32(&window).unwrap();
    let center = pt(pos.x as f64 + 960.0, pos.y as f64 + 540.0);
    assert!(f.state().try_start_gesture_move(center, false));
    motion(&mut f, center + pt(100.0, 30.0));
    end_swipe(&mut f);
    let dragged_to = f.state().stage.position_of_i32(&window).unwrap();
    assert_eq!(
        dragged_to,
        pos + Point::from((100, 30)),
        "precondition: the drag landed at its natural destination"
    );

    let grab_at = pt(dragged_to.x as f64 + 1900.0, dragged_to.y as f64 + 540.0);
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    motion(&mut f, grab_at + pt(100.0, 0.0));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    end_swipe(&mut f);

    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(dragged_to),
        "the resize must not teleport the window back toward the fullscreen exit's stale center"
    );
}

#[test]
fn a_fill_between_a_resize_release_and_its_settle_keeps_its_placement() {
    let mut f = Fixture::with_config(config_outer_gap());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (1920, 1080));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (0, 0), false);

    let grab_at = pt(1900.0, 540.0);
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    motion(&mut f, grab_at + pt(-100.0, 0.0));
    end_swipe(&mut f);

    f.state().toggle_fill_window(&window);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: the fill ran"
    );

    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    let filled = Point::from((12, 12));
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(filled),
        "the settle must compensate from the filled position, not restore the grab start"
    );
    let root = super::server_surface(&window);
    let cached = *f.state().stable_snap_rects.get(&root.id()).unwrap();
    assert_eq!(
        (cached.x_low, cached.y_low, cached.x_high, cached.y_high),
        (12.0, 12.0, 1908.0, 1068.0),
        "and the refreshed snap rect is the fill's frame"
    );
}

#[test]
fn a_fill_between_a_top_left_resize_release_and_its_settle_keeps_its_placement() {
    let mut f = Fixture::with_config(config_outer_gap());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (500, 400));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (300, 200), false);

    let grab_at = pt(320.0, 220.0);
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    motion(&mut f, grab_at + pt(-100.0, -100.0));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(Point::from((200, 100))),
        "precondition: the drag held the bottom-right corner still"
    );
    end_swipe(&mut f);

    f.state().toggle_fill_window(&window);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: the fill ran"
    );

    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    let filled = Point::from((12, 12));
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(filled),
        "the fill owns both the size and the position, so the settle compensates \
         for nothing"
    );
    let root = super::server_surface(&window);
    let cached = *f.state().stable_snap_rects.get(&root.id()).unwrap();
    assert_eq!(
        (cached.x_low, cached.y_low, cached.x_high, cached.y_high),
        (12.0, 12.0, 1908.0, 1068.0),
        "and the refreshed snap rect is the fill's frame"
    );
}

#[test]
fn a_fullscreen_between_a_resize_release_and_its_settle_stays_on_its_output() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (500, 400));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (300, 200), false);

    let grab_at = pt(320.0, 220.0);
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    motion(&mut f, grab_at + pt(-100.0, -100.0));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    end_swipe(&mut f);

    let cw = f.client(id).window(&surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(Point::from((0, 0))),
        "precondition: the fullscreen placed the window on the output origin"
    );

    adopt_last_configure(&mut f, id, &surface);
    assert!(
        f.state().stage.is_fullscreen(&window),
        "precondition: the client adopted the fullscreen configure"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(Point::from((0, 0))),
        "the fullscreen owns the geometry, so the settle leaves the window on \
         the output instead of shifting it by the viewport's size"
    );
}

#[test]
fn unfill_after_a_plain_fullscreen_exit_drops_the_stale_recenter() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (400, 80));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (0, 0), false);

    f.state().toggle_fill_window(&window);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: the fill ran"
    );

    let cw = f.client(id).window(&surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    assert!(
        f.state().stage.is_fullscreen(&window),
        "precondition: fullscreen"
    );
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: fill membership survives fullscreen"
    );

    let cw = f.client(id).window(&surface);
    cw.unset_fullscreen();
    f.double_roundtrip(id);
    let root = super::server_surface(&window);
    assert!(
        f.state().pending_recenter.contains_key(&root.id()),
        "precondition: the fullscreen exit left a recenter owed"
    );

    f.state().toggle_fill_window(&window);
    assert!(!f.state().stage.is_fill(&window));
    assert!(
        !f.state().pending_recenter.contains_key(&root.id()),
        "the equal-size branch settles in place, so it must drop the owed recenter"
    );
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    let pos = f.state().stage.position_of_i32(&window).unwrap();
    let center = pt(pos.x as f64 + 200.0, pos.y as f64 + 40.0);
    assert!(f.state().try_start_gesture_move(center, false));
    motion(&mut f, center + pt(100.0, 30.0));
    end_swipe(&mut f);
    let dragged_to = f.state().stage.position_of_i32(&window).unwrap();
    assert_eq!(
        dragged_to,
        pos + Point::from((100, 30)),
        "precondition: the drag landed at its natural destination"
    );

    let grab_at = pt(dragged_to.x as f64 + 390.0, dragged_to.y as f64 + 40.0);
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    motion(&mut f, grab_at + pt(100.0, 0.0));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    end_swipe(&mut f);

    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(dragged_to),
        "the resize must not teleport the window back toward the fullscreen exit's stale center"
    );
}

#[test]
fn fullscreen_exit_drops_the_stale_recenter_so_the_next_resize_does_not_teleport() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (800, 600));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (400, 300), false);

    f.state().toggle_fit_window(&window);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    assert!(f.state().stage.is_fit(&window), "precondition: fit");

    let cw = f.client(id).window(&surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    assert!(
        f.state().stage.is_fullscreen(&window),
        "precondition: fullscreen"
    );

    f.state().unfit_window(&window);
    f.double_roundtrip(id);
    let root = super::server_surface(&window);
    assert!(
        !f.state().stage.is_fit(&window),
        "precondition: the unfit ran"
    );
    assert!(
        f.state().pending_recenter.contains_key(&root.id()),
        "precondition: the unfit left a recenter owed"
    );

    let cw = f.client(id).window(&surface);
    cw.unset_fullscreen();
    f.double_roundtrip(id);
    assert!(!f.state().stage.is_fullscreen(&window));
    assert!(
        !f.state().pending_recenter.contains_key(&root.id()),
        "the exit restored the window's position outright, so it must drop the \
         recenter that would later undo it"
    );
    adopt_last_configure(&mut f, id, &surface);

    let pos = f.state().stage.position_of_i32(&window).unwrap();
    let center = pt(pos.x as f64 + 948.0, pos.y as f64 + 528.0);
    assert!(f.state().try_start_gesture_move(center, false));
    motion(&mut f, center + pt(100.0, 30.0));
    end_swipe(&mut f);
    let dragged_to = f.state().stage.position_of_i32(&window).unwrap();
    assert_eq!(
        dragged_to,
        pos + Point::from((100, 30)),
        "precondition: the drag landed at its natural destination"
    );

    let grab_at = pt(dragged_to.x as f64 + 1890.0, dragged_to.y as f64 + 528.0);
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    motion(&mut f, grab_at + pt(100.0, 0.0));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    end_swipe(&mut f);

    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(dragged_to),
        "the resize must not teleport the window back toward the unfit's stale center"
    );
}

#[test]
fn fullscreen_exit_leaves_the_cached_snap_rect_alone() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    let root = super::server_surface(&window);

    f.state().map_window(window.clone(), (700, 500), false);
    let cached = *f.state().stable_snap_rects.get(&root.id()).unwrap();
    let live = f
        .state()
        .visual_frame_rect(&StageWindow::Client(window.clone()))
        .unwrap();
    assert_ne!(
        (cached.x_low, cached.y_low),
        (live.x_low, live.y_low),
        "precondition: the cached rect is stale against the live position"
    );

    let cw = f.client(id).window(&surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    assert!(
        f.state().stage.is_fullscreen(&window),
        "precondition: fullscreen"
    );
    let cw = f.client(id).window(&surface);
    cw.unset_fullscreen();
    f.double_roundtrip(id);
    assert!(!f.state().stage.is_fullscreen(&window));

    let after = *f.state().stable_snap_rects.get(&root.id()).unwrap();
    assert_eq!(
        (after.x_low, after.y_low, after.x_high, after.y_high),
        (cached.x_low, cached.y_low, cached.x_high, cached.y_high),
        "the fullscreen exit must leave the cached snap rect as it found it"
    );
}

#[test]
fn unfit_refreshes_the_snap_rect_its_fit_cached() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let _surface = map_settled(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    let root = super::server_surface(&window);
    let element = StageWindow::Client(window.clone());

    f.state().fit_window_snapped(&window);
    let cached = *f.state().stable_snap_rects.get(&root.id()).unwrap();
    let live = f.state().visual_frame_rect(&element).unwrap();
    assert_ne!(
        (cached.x_high - cached.x_low, cached.y_high - cached.y_low),
        (live.x_high - live.x_low, live.y_high - live.y_low),
        "precondition: the fit cached a rect of its own"
    );

    f.state().unfit_window_snapped(&window);

    let after = *f.state().stable_snap_rects.get(&root.id()).unwrap();
    let live = f.state().visual_frame_rect(&element).unwrap();
    assert_eq!(
        (after.x_low, after.y_low, after.x_high, after.y_high),
        (live.x_low, live.y_low, live.x_high, live.y_high),
        "the fit exit must leave the cached rect agreeing with the restored window"
    );
}

#[test]
fn unfit_settles_on_the_untruncated_center() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (801, 600));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (400, 300), false);

    f.state().toggle_fit_window(&window);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    let fit_pos = f.state().stage.position_of_i32(&window).unwrap();
    let (fit_w, fit_h) = f
        .client(id)
        .window(&surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    let center_x = fit_pos.x as f64 + fit_w as f64 / 2.0;
    let center_y = fit_pos.y as f64 + fit_h as f64 / 2.0;

    f.state().toggle_fit_window(&window);
    f.double_roundtrip(id);
    let cw = f.client(id).window(&surface);
    cw.set_size(800, 600);
    cw.attach_new_buffer();
    cw.ack_last_and_commit();
    f.double_roundtrip(id);

    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(Point::from((
            (center_x - 400.0) as i32,
            (center_y - 300.0) as i32
        ))),
        "the settle must land on the center the unfit recorded, not on the one \
         its truncated restore location describes"
    );
}

#[test]
fn fullscreen_exit_restores_the_filled_rect_and_unfill_still_goes_home() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (800, 600));
    let window = window_by_app_id(&mut f, "a").unwrap();
    let pre_fill_loc = Point::from((200, 150));
    f.state()
        .map_window(window.clone(), canvas_loc(pre_fill_loc), false);
    origin_view(&mut f);
    let pre_fill = (pre_fill_loc, Size::from((800, 600)));

    f.state().toggle_fill_window(&window);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: the fill ran"
    );
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    let filled = (
        f.state().stage.position_of_i32(&window).unwrap(),
        window.geometry().size,
    );
    assert_ne!(
        filled, pre_fill,
        "precondition: the fill both moved and grew the window"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: fill membership survives fullscreen"
    );

    f.state().exit_fullscreen_on(&output);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    assert_eq!(
        (
            f.state().stage.position_of_i32(&window).unwrap(),
            window.geometry().size
        ),
        filled,
        "the exit restores the whole filled rect, not a pre-fill size at the filled corner"
    );
    assert!(
        f.state().stage.is_fill(&window),
        "and the window is still filled"
    );

    f.state().toggle_fill_window(&window);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    assert!(!f.state().stage.is_fill(&window));
    assert_eq!(
        (
            f.state().stage.position_of_i32(&window).unwrap(),
            window.geometry().size
        ),
        pre_fill,
        "unfill restores the pre-fill position and size"
    );
}

#[test]
fn fullscreen_exit_restores_the_filled_rect_when_it_beats_the_fill_ack() {
    let mut f = Fixture::with_config(config_outer_gap());
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (800, 600));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (200, 150), false);
    origin_view(&mut f);

    f.state().toggle_fill_window(&window);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: the fill ran"
    );
    let filled_loc = f.state().stage.position_of_i32(&window).unwrap();
    assert_eq!(
        window.geometry().size,
        Size::from((800, 600)),
        "precondition: the client has not acked the fill configure yet"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    f.state().exit_fullscreen_on(&output);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    assert_eq!(
        (
            f.state().stage.position_of_i32(&window).unwrap(),
            window.geometry().size
        ),
        (filled_loc, Size::from((1896, 1056))),
        "the exit restores the filled rect the fill configured, not the size the client still had"
    );
    assert!(
        f.state().stage.is_fill(&window),
        "and the window is still filled"
    );
}

#[test]
fn fullscreen_exit_restores_the_fit_rect_when_it_beats_the_fit_ack() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    map_top_panel(&mut f, id, 100);

    let surface = map_settled(&mut f, id, "a", (800, 600));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (200, 150), false);
    origin_view(&mut f);

    f.state().fit_window(&window);
    assert!(f.state().stage.is_fit(&window), "precondition: the fit ran");
    let fit_loc = f.state().stage.position_of_i32(&window).unwrap();
    assert_eq!(
        window.geometry().size,
        Size::from((800, 600)),
        "precondition: the client has not acked the fit configure yet"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    f.state().exit_fullscreen_on(&output);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    assert_eq!(
        (
            f.state().stage.position_of_i32(&window).unwrap(),
            window.geometry().size
        ),
        (fit_loc, Size::from((1920, 980))),
        "the exit restores the fit rect the fit configured, not the size the client still had"
    );
    assert!(
        f.state().stage.is_fit(&window),
        "and the window is still fit"
    );
}

#[test]
fn fill_grows_to_usable_minus_outer_gap() {
    let mut f = Fixture::with_config(config_outer_gap());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fill", (800, 600));
    let window = window_by_app_id(&mut f, "fill").unwrap();

    f.state().toggle_fill_window(&window);
    f.double_roundtrip(id);

    let configures = f.client(id).window(&surface).format_recent_configures();
    assert!(
        configures.contains("size: 1896 × 1056"),
        "fill must configure the free-space size, got:\n{configures}"
    );
    assert!(f.state().stage.is_fill(&window));
}

#[test]
fn fill_round_trip_restores_size_and_position() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fill", (800, 600));
    let window = window_by_app_id(&mut f, "fill").unwrap();
    let pre_pos = f.state().stage.position_of_i32(&window).unwrap();
    let pre_size = window.geometry().size;

    f.state().toggle_fill_window(&window);
    f.double_roundtrip(id);
    let cw = f.client(id).window(&surface);
    let (w, h) = cw.configures_received.last().unwrap().1.size;
    cw.set_size(w as u16, h as u16);
    cw.ack_last_and_commit();
    f.double_roundtrip(id);
    f.client(id).window(&surface).format_recent_configures();
    assert!(f.state().stage.is_fill(&window));

    f.state().toggle_fill_window(&window);
    f.double_roundtrip(id);
    let configures = f.client(id).window(&surface).format_recent_configures();
    assert!(
        configures.contains(&format!("size: {} × {}", pre_size.w, pre_size.h)),
        "unfill must restore the exact pre-fill size, got:\n{configures}"
    );
    let cw = f.client(id).window(&surface);
    let (w, h) = cw.configures_received.last().unwrap().1.size;
    cw.set_size(w as u16, h as u16);
    cw.ack_last_and_commit();
    f.double_roundtrip(id);

    assert!(!f.state().stage.is_fill(&window));
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(pre_pos),
        "unfill must restore the exact pre-fill position"
    );
}

#[test]
fn fill_stops_at_neighbor() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let _b_surface = map_settled(&mut f, id, "b", (400, 1056));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let b = window_by_app_id(&mut f, "b").unwrap();

    f.state().map_window(b.clone(), (500, -528), false);
    let b_loc = f.state().stage.position_of_i32(&b).unwrap();

    f.state().toggle_fill_window(&a);
    f.double_roundtrip(id);

    let gap = f.state().config.snap_gap as i32;
    let a_loc = f.state().stage.position_of_i32(&a).unwrap();
    let (w, _h) = f
        .client(id)
        .window(&a_surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    assert_eq!(a_loc.x + w, b_loc.x - gap);
    assert!(f.state().stage.is_fill(&a));
}

#[test]
fn fill_shrinks_out_of_overlap_with_neighbor() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let _b_surface = map_settled(&mut f, id, "b", (400, 1056));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let b = window_by_app_id(&mut f, "b").unwrap();

    f.state().map_window(b.clone(), (500, -528), false);
    f.state().map_window(a.clone(), (300, 0), false);
    let b_loc = f.state().stage.position_of_i32(&b).unwrap();

    f.state().toggle_fill_window(&a);
    f.double_roundtrip(id);

    let gap = f.state().config.snap_gap as i32;
    let a_loc = f.state().stage.position_of_i32(&a).unwrap();
    let (w, _h) = f
        .client(id)
        .window(&a_surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    assert_eq!(a_loc.x + w, b_loc.x - gap);
    assert!(f.state().stage.is_fill(&a));
}

fn fit_and_settle(
    f: &mut Fixture,
    window: &smithay::desktop::Window,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) {
    f.state().fit_window(window);
    f.double_roundtrip(id);
    adopt_last_configure(f, id, surface);
    f.double_roundtrip(id);
    f.state().tick_window_animations(TICK);
    settle(f);
}

#[test]
fn fill_on_fit_window_with_a_neighbor_fires() {
    let mut f = Fixture::with_config(config_no_outer_gap());
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(a.clone(), (400, 300), false);

    fit_and_settle(&mut f, &a, id, &a_surface);
    assert!(f.state().stage.is_fit(&a), "precondition: fit");
    assert!(
        client_sees_maximized(&mut f, id, &a_surface),
        "precondition: the fit told the client it is maximized"
    );
    let fit_loc = f.state().stage.position_of_i32(&a).unwrap();
    let fit_size = crate::state::configured_window_size(&a);

    let _b_surface = map_settled(&mut f, id, "b", (300, 800));
    let b = window_by_app_id(&mut f, "b").unwrap();
    f.state()
        .map_window(b.clone(), (fit_loc.x + 200, fit_loc.y + 100), false);

    f.state().fill_window(&a);
    f.double_roundtrip(id);

    let gap = f.state().config.snap_gap as i32;
    let a_loc = f.state().stage.position_of_i32(&a).unwrap();
    let b_loc = f.state().stage.position_of_i32(&b).unwrap();
    let b_w = b.geometry().size.w;
    let (w, _h) = f
        .client(id)
        .window(&a_surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    assert_eq!(a_loc.x, b_loc.x + b_w + gap);
    assert_eq!(a_loc.x + w, fit_loc.x + fit_size.w);
    assert!(!f.state().stage.is_fit(&a));
    assert!(f.state().stage.is_fill(&a));
    assert!(
        !client_sees_maximized(&mut f, id, &a_surface),
        "fill must clear the client's Maximized state"
    );
}

#[test]
fn fill_on_lone_fit_window_with_settled_camera_is_inert() {
    let mut f = Fixture::with_config(config_no_outer_gap());
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (800, 600));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (400, 300), false);

    fit_and_settle(&mut f, &window, id, &surface);
    assert!(f.state().stage.is_fit(&window), "precondition: fit");
    assert!(
        client_sees_maximized(&mut f, id, &surface),
        "precondition: the fit told the client it is maximized"
    );
    let before_loc = f.state().stage.position_of_i32(&window).unwrap();
    let before_size = crate::state::configured_window_size(&window);

    f.state().fill_window(&window);
    f.double_roundtrip(id);

    assert_eq!(f.state().stage.position_of_i32(&window), Some(before_loc));
    assert_eq!(crate::state::configured_window_size(&window), before_size);
    assert!(
        f.state().stage.is_fit(&window),
        "an inert fill must leave fit membership alone"
    );
    assert!(!f.state().stage.is_fill(&window));
    assert!(
        client_sees_maximized(&mut f, id, &surface),
        "an inert fill must not touch the client's Maximized state"
    );
}

#[test]
fn fill_on_lone_odd_fit_window_with_settled_camera_is_inert() {
    let mut f = Fixture::with_config(config_no_outer_gap());
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "a", (801, 601));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(window.clone(), (400, 300), false);

    fit_and_settle(&mut f, &window, id, &surface);
    assert!(f.state().stage.is_fit(&window), "precondition: fit");
    let before_loc = f.state().stage.position_of_i32(&window).unwrap();
    let before_size = crate::state::configured_window_size(&window);

    f.state().fill_window(&window);
    f.double_roundtrip(id);

    assert_eq!(f.state().stage.position_of_i32(&window), Some(before_loc));
    assert_eq!(crate::state::configured_window_size(&window), before_size);
    assert!(
        f.state().stage.is_fit(&window),
        "an inert fill must leave fit membership alone"
    );
    assert!(!f.state().stage.is_fill(&window));
}

#[test]
fn unfill_after_fill_on_fit_restores_the_pre_fit_rect() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state().map_window(a.clone(), (400, 300), false);
    let pre_fit_loc = f.state().stage.position_of_i32(&a).unwrap();

    fit_and_settle(&mut f, &a, id, &a_surface);
    let fit_loc = f.state().stage.position_of_i32(&a).unwrap();
    f.client(id).window(&a_surface).format_recent_configures();

    let _b_surface = map_settled(&mut f, id, "b", (300, 800));
    let b = window_by_app_id(&mut f, "b").unwrap();
    f.state()
        .map_window(b.clone(), (fit_loc.x + 200, fit_loc.y + 100), false);

    f.state().fill_window(&a);
    assert!(
        f.state().stage.is_fill(&a),
        "precondition: the fill on the fit window ran"
    );
    adopt_last_configure(&mut f, id, &a_surface);
    f.client(id).window(&a_surface).format_recent_configures();

    f.state().toggle_fill_window(&a);
    f.double_roundtrip(id);
    let configures = f.client(id).window(&a_surface).format_recent_configures();
    adopt_last_configure(&mut f, id, &a_surface);

    assert!(!f.state().stage.is_fill(&a));
    assert!(
        !f.state().stage.is_fit(&a),
        "the fill dropped fit membership and the unfill must not resurrect it"
    );
    assert!(
        configures.contains("size: 800 × 600"),
        "unfill must restore the pre-fit size, not the fit's viewport-spanning \
         size, got:\n{configures}"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(pre_fit_loc),
        "and the pre-fit position, not the fit rect's corner"
    );
    assert!(
        !client_sees_maximized(&mut f, id, &a_surface),
        "a restored window is not maximized"
    );
}

#[test]
fn fill_on_pinned_window_is_noop() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let _surface = map_settled(&mut f, id, "pin", (800, 600));
    let window = window_by_app_id(&mut f, "pin").unwrap();

    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(
        f.state().is_pinned(&window),
        "precondition: window is pinned"
    );

    f.state().execute_action(&Action::FillWindow);
    assert!(!f.state().stage.is_fill(&window));
}

#[test]
fn fill_already_filling_marks_the_window_filled() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fill", (800, 600));
    let window = window_by_app_id(&mut f, "fill").unwrap();

    f.state().toggle_fill_window(&window);
    f.double_roundtrip(id);
    let cw = f.client(id).window(&surface);
    let (w, h) = cw.configures_received.last().unwrap().1.size;
    cw.set_size(w as u16, h as u16);
    cw.ack_last_and_commit();
    f.double_roundtrip(id);

    f.state().stage.clear_fill(&window);
    f.state().fill_window(&window);
    assert!(f.state().stage.is_fill(&window));
}

#[test]
fn fill_at_zoom_and_pan_uses_canvas_space_usable_area() {
    let mut f = Fixture::with_config(config_outer_gap());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fill", (800, 600));
    let window = window_by_app_id(&mut f, "fill").unwrap();

    f.state().set_zoom(0.5);
    f.state().set_camera(Point::from((5000.0, 5000.0)));
    f.state().map_window(window.clone(), (6000, 6000), false);

    f.state().toggle_fill_window(&window);
    f.double_roundtrip(id);

    let configures = f.client(id).window(&surface).format_recent_configures();
    assert!(
        configures.contains("size: 3816 × 2136"),
        "fill must configure the canvas-space free size, got:\n{configures}"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(Point::from((5012, 5012))),
        "fill must map the window at the gap-inset canvas top-left"
    );
    assert!(f.state().stage.is_fill(&window));
}

fn config_ssd() -> Config {
    let mut config = config("[snap]\nouter_gap = 12.0\n");
    config.decorations.default_mode = DecorationMode::Server;
    config.decorations.border_width = 5;
    config
}

#[test]
fn fill_on_ssd_window_round_trips_bar_and_border() {
    let mut f = Fixture::with_config(config_ssd());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fill", (800, 600));
    let window = window_by_app_id(&mut f, "fill").unwrap();
    assert_eq!(f.state().window_ssd_bar(&window), 25);

    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state().map_window(window.clone(), (400, 300), false);

    f.state().toggle_fill_window(&window);
    f.double_roundtrip(id);

    let configures = f.client(id).window(&surface).format_recent_configures();
    assert!(
        configures.contains("size: 1896 × 1031"),
        "fill must deflate the frame by border and bar, got:\n{configures}"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(Point::from((12, 37))),
        "fill loc must offset the content by border and bar"
    );
    assert!(f.state().stage.is_fill(&window));
}

#[test]
fn fit_on_ssd_window_subtracts_the_border_from_the_target_size() {
    let mut f = Fixture::with_config(config_ssd());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fit", (800, 600));
    let window = window_by_app_id(&mut f, "fit").unwrap();
    assert_eq!(f.state().window_ssd_bar(&window), 25);

    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state().map_window(window.clone(), (400, 300), false);

    f.state().fit_window(&window);
    f.double_roundtrip(id);

    let configures = f.client(id).window(&surface).format_recent_configures();
    assert!(
        configures.contains("size: 1920 × 1055"),
        "fit must deflate the target by border and bar, got:\n{configures}"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(Point::from((-160, 73))),
        "fit loc must offset the content by border and bar"
    );
}

#[test]
fn fill_records_settled_footprint() {
    let mut f = Fixture::with_config(config_outer_gap());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let _b_surface = map_settled(&mut f, id, "b", (400, 1056));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let b = window_by_app_id(&mut f, "b").unwrap();

    let gap = f.state().config.snap_gap as i32;
    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state().map_window(a.clone(), (400, 300), false);
    f.state()
        .refresh_stable_snap_rect(&crate::state::StageWindow::Client(a.clone()));
    f.state().map_window(b.clone(), (1200 + gap, 300), false);

    f.state().toggle_fill_window(&a);
    assert!(f.state().stage.is_fill(&a), "fill must not silently no-op");
    f.double_roundtrip(id);
    let (w, h) = f
        .client(id)
        .window(&a_surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    let win = f.client(id).window(&a_surface);
    win.set_size(w as u16, h as u16);
    win.attach_new_buffer();
    win.ack_last_and_commit();
    f.double_roundtrip(id);
    let filled_loc = f.state().stage.position_of_i32(&a).unwrap();

    let a_id = super::server_surface(&a).id();
    let stable = f.state().stable_snap_rects.get(&a_id).copied().unwrap();
    assert_eq!(
        (stable.x_low, stable.y_low, stable.x_high, stable.y_high),
        (12.0, 12.0, 1200.0, 1068.0),
        "fill must cache its target rect as the settled footprint"
    );

    f.state().stage.clear_fill(&a);
    let win = f.client(id).window(&a_surface);
    win.attach_new_buffer();
    win.commit();
    f.double_roundtrip(id);

    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(filled_loc),
        "a redraw commit after clear_fill must not translate the filled window"
    );
}

fn fill_beside_left_neighbor(
    f: &mut Fixture,
    id: super::client::ClientId,
) -> (
    smithay::desktop::Window,
    wayland_client::protocol::wl_surface::WlSurface,
    Point<f64, Logical>,
    f64,
) {
    let a_surface = map_settled(f, id, "a", (800, 600));
    let _b_surface = map_settled(f, id, "b", (400, 1056));
    let a = window_by_app_id(f, "a").unwrap();
    let b = window_by_app_id(f, "b").unwrap();

    park_view(f, Point::from((0.0, 0.0)), 1.0);
    let gap = f.state().config.snap_gap as i32;
    f.state().map_window(b, (gap, gap), false);
    f.state().map_window(a.clone(), (800, 300), false);

    f.state().toggle_fill_window(&a);
    assert!(f.state().stage.is_fill(&a), "precondition: the fill ran");
    f.double_roundtrip(id);
    adopt_last_configure(f, id, &a_surface);
    let camera = f.state().camera();
    let zoom = f.state().zoom();
    (a, a_surface, camera, zoom)
}

fn center_window_and_settle(f: &mut Fixture, window: &smithay::desktop::Window) {
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(window, serial);
    f.state().execute_action(&Action::CenterWindow);
    settle(f);
}

fn assert_centered(f: &mut Fixture, window: &smithay::desktop::Window) {
    let camera = f.state().camera();
    let zoom = f.state().zoom();
    let center = center_screen_of(f, window, camera, zoom);
    let vc = f.state().usable_center_screen();
    assert!(
        (center.x - vc.x).abs() < 1e-6 && (center.y - vc.y).abs() < 1e-6,
        "the window settles at the viewport center: {center:?} vs {vc:?}"
    );
}

#[test]
fn center_window_restores_a_filled_windows_view() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, fill_camera, fill_zoom) = fill_beside_left_neighbor(&mut f, id);

    let filled_loc = f.state().stage.position_of_i32(&a).unwrap();
    let filled_loc = Point::from((filled_loc.x as f64, filled_loc.y as f64));
    let fill_screen = screen_pos_of(filled_loc, fill_camera, fill_zoom);

    park_view(&mut f, Point::from((4000.0, -3000.0)), 1.0);
    center_window_and_settle(&mut f, &a);

    let camera = f.state().camera();
    let zoom = f.state().zoom();
    assert!(
        (camera.x - fill_camera.x).abs() < 1e-6 && (camera.y - fill_camera.y).abs() < 1e-6,
        "the camera returned to the view the fill ran in: {camera:?} vs {fill_camera:?}"
    );
    assert!((zoom - fill_zoom).abs() < 1e-9, "and so did the zoom");
    let settled_screen = screen_pos_of(filled_loc, camera, zoom);
    assert!(
        (settled_screen.x - fill_screen.x).abs() < 1e-6
            && (settled_screen.y - fill_screen.y).abs() < 1e-6,
        "so the filled window is back where the fill left it on screen: \
         {settled_screen:?} vs {fill_screen:?}"
    );

    let center = center_screen_of(&mut f, &a, camera, zoom);
    let vc = f.state().usable_center_screen();
    assert!(
        center.x - vc.x > 100.0,
        "restoring the view is not centering the window: {center:?} vs {vc:?}"
    );
}

#[test]
fn center_window_with_nothing_focused_restores_the_nearest_filled_windows_view() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, fill_camera, fill_zoom) = fill_beside_left_neighbor(&mut f, id);

    park_view(&mut f, Point::from((4000.0, -3000.0)), 1.0);
    let serial = SERIAL_COUNTER.next_serial();
    f.state().set_window_focus(None, serial);
    assert!(
        f.state().focused_element().is_none(),
        "precondition: nothing focused, so the nearest-element arm runs"
    );

    f.state().execute_action(&Action::CenterWindow);
    settle(&mut f);

    let camera = f.state().camera();
    let zoom = f.state().zoom();
    assert!(
        (camera.x - fill_camera.x).abs() < 1e-6 && (camera.y - fill_camera.y).abs() < 1e-6,
        "the fallback arm returned to the view the fill ran in: {camera:?} vs {fill_camera:?}"
    );
    assert!((zoom - fill_zoom).abs() < 1e-9, "and so did the zoom");
    let center = center_screen_of(&mut f, &a, camera, zoom);
    let vc = f.state().usable_center_screen();
    assert!(
        center.x - vc.x > 100.0,
        "which is a different view from centering it: {center:?} vs {vc:?}"
    );
}

#[test]
fn center_window_restores_the_fill_zoom_instead_of_resetting_it() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fill", (800, 600));
    let window = window_by_app_id(&mut f, "fill").unwrap();

    park_view(&mut f, Point::from((5000.0, 5000.0)), 0.5);
    f.state().map_window(window.clone(), (6000, 6000), false);
    f.state().toggle_fill_window(&window);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: the fill ran"
    );
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    let fill_camera = f.state().camera();

    park_view(&mut f, Point::from((0.0, 0.0)), 1.0);
    center_window_and_settle(&mut f, &window);

    assert!(
        (f.state().zoom() - 0.5).abs() < 1e-9,
        "the fill zoom is restored, not reset to 1.0: {}",
        f.state().zoom()
    );
    let camera = f.state().camera();
    assert!(
        (camera.x - fill_camera.x).abs() < 1e-6 && (camera.y - fill_camera.y).abs() < 1e-6,
        "and the camera with it: {camera:?} vs {fill_camera:?}"
    );
}

#[test]
fn center_window_restores_a_fill_made_while_magnified() {
    let mut f = Fixture::with_config(config("[zoom]\nmax = 4\n"));
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fill", (400, 300));
    let window = window_by_app_id(&mut f, "fill").unwrap();

    park_view(&mut f, Point::from((5000.0, 5000.0)), 3.0);
    f.state().map_window(window.clone(), (5100, 5100), false);
    f.state().toggle_fill_window(&window);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: the fill ran"
    );
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);
    let fill_camera = f.state().camera();

    park_view(&mut f, Point::from((0.0, 0.0)), 1.0);
    center_window_and_settle(&mut f, &window);

    assert!(
        (f.state().zoom() - 3.0).abs() < 1e-9,
        "the fill zoom is restored: {}",
        f.state().zoom()
    );
    let camera = f.state().camera();
    assert!(
        (camera.x - fill_camera.x).abs() < 1e-6 && (camera.y - fill_camera.y).abs() < 1e-6,
        "and the camera with it: {camera:?} vs {fill_camera:?}"
    );
}

#[test]
fn a_fill_camera_off_the_integer_grid_still_restores() {
    let mut f = Fixture::new();
    let (a, fill_camera) = fill_at_native_zoom_off_the_integer_grid(&mut f);

    let saved = f.state().stage.fill_saved(&a).unwrap();
    let stored_w = saved.viewport_bounds.x_high - saved.viewport_bounds.x_low;
    assert!(
        1920.0 / stored_w > asciiwm::canvas::NATIVE_ZOOM,
        "precondition: the fractional camera pushed the derived zoom past \
         the default `max` — stored width {stored_w}"
    );

    park_view(&mut f, Point::from((4000.0, -3000.0)), 1.0);
    center_window_and_settle(&mut f, &a);

    let camera = f.state().camera();
    assert!(
        (camera.x - fill_camera.x).abs() < 1e-6 && (camera.y - fill_camera.y).abs() < 1e-6,
        "a sub-ulp overshoot past the default `max` still restores: {camera:?} vs {fill_camera:?}"
    );
    let zoom = f.state().zoom();
    assert!((zoom - 1.0).abs() < 1e-9);

    let center = center_screen_of(&mut f, &a, camera, zoom);
    let vc = f.state().usable_center_screen();
    assert!(
        center.x - vc.x > 100.0,
        "the restore is distinguishable from centering: {center:?} vs {vc:?}"
    );
}

fn fill_at_native_zoom_off_the_integer_grid(
    f: &mut Fixture,
) -> (smithay::desktop::Window, Point<f64, Logical>) {
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let a_surface = map_settled(f, id, "a", (800, 600));
    let _b_surface = map_settled(f, id, "b", (400, 1056));
    let a = window_by_app_id(f, "a").unwrap();
    let b = window_by_app_id(f, "b").unwrap();

    let fill_camera = Point::from((1000.008, -988.0));
    park_view(f, fill_camera, 1.0);
    let origin = Point::from((1000, -988));
    let gap = f.state().config.snap_gap as i32;
    f.state()
        .map_window(b, canvas_loc(origin + Point::from((gap, gap))), false);
    f.state().map_window(
        a.clone(),
        canvas_loc(origin + Point::from((800, 300))),
        false,
    );

    f.state().toggle_fill_window(&a);
    assert!(f.state().stage.is_fill(&a), "precondition: the fill ran");
    f.double_roundtrip(id);
    adopt_last_configure(f, id, &a_surface);
    (a, fill_camera)
}

#[test]
fn a_view_restored_from_a_fill_at_native_zoom_can_zoom_out() {
    const KEY_LEFTMETA: u32 = 125;
    let mut f = Fixture::with_config(config("[zoom]\nmax = 4\n"));
    let (a, fill_camera) = fill_at_native_zoom_off_the_integer_grid(&mut f);
    park_view(&mut f, Point::from((4000.0, -3000.0)), 1.0);
    center_window_and_settle(&mut f, &a);
    let camera = f.state().camera();
    assert!(
        (camera.x - fill_camera.x).abs() < 1e-6 && (camera.y - fill_camera.y).abs() < 1e-6,
        "precondition: the fill view restored, {camera:?} vs {fill_camera:?}"
    );
    assert_eq!(f.state().zoom(), 1.0, "the fill's own zoom, exactly");

    let mouse = FakeDevice::mouse();
    let centre = f.state().viewport_center_canvas();
    pointer_to(&mut f, &mouse, centre);
    key_press(&mut f, KEY_LEFTMETA);
    for n in 0..3 {
        axis_at(
            &mut f,
            &mouse,
            AxisSource::Wheel,
            (None, Some(15.0)),
            Some(120.0),
            1000 + n * 4,
        );
    }
    key_release(&mut f, KEY_LEFTMETA);

    let heading = f.state().landing_view().1;
    assert!(heading < 1.0, "got {heading}");
}

#[test]
fn center_window_on_an_unfilled_window_still_centers_and_resets_zoom() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let _surface = map_settled(&mut f, id, "a", (800, 600));
    let a = window_by_app_id(&mut f, "a").unwrap();
    park_view(&mut f, Point::from((0.0, 0.0)), 1.0);
    f.state().map_window(a.clone(), (3000, 2000), false);

    park_view(&mut f, Point::from((0.0, 0.0)), 0.6);
    center_window_and_settle(&mut f, &a);

    assert!(
        (f.state().zoom() - 1.0).abs() < 1e-9,
        "an ordinary center resets zoom to 1.0"
    );
    assert_centered(&mut f, &a);
}

#[test]
fn a_move_drops_the_stored_fill_view() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, _fill_camera, _fill_zoom) = fill_beside_left_neighbor(&mut f, id);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Right));
    assert!(
        !f.state().stage.is_fill(&a),
        "precondition: the move cleared fill membership"
    );

    park_view(&mut f, Point::from((4000.0, -3000.0)), 1.0);
    center_window_and_settle(&mut f, &a);

    assert!((f.state().zoom() - 1.0).abs() < 1e-9);
    assert_centered(&mut f, &a);
}

#[test]
fn a_usable_area_change_falls_back_to_centering() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, fill_camera, _fill_zoom) = fill_beside_left_neighbor(&mut f, id);
    let filled_loc = f.state().stage.position_of_i32(&a).unwrap();

    map_top_panel(&mut f, id, 100);
    assert_eq!(
        f.state().get_usable_area().size,
        Size::from((1920, 980)),
        "precondition: the panel shrank the usable area"
    );
    assert!(
        f.state().stage.is_fill(&a),
        "precondition: the window is still filled"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(filled_loc),
        "precondition: the arrange left the window where the fill did"
    );

    park_view(&mut f, Point::from((4000.0, -3000.0)), 1.0);
    center_window_and_settle(&mut f, &a);

    let camera = f.state().camera();
    assert!(
        (camera.x - fill_camera.x).abs() > 1.0 || (camera.y - fill_camera.y).abs() > 1.0,
        "the stale framing must not be restored: {camera:?} vs {fill_camera:?}"
    );
    assert_centered(&mut f, &a);
}

#[test]
fn center_nearest_still_centers_a_filled_window() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, fill_camera, _fill_zoom) = fill_beside_left_neighbor(&mut f, id);
    let b = window_by_app_id(&mut f, "b").unwrap();

    park_view(&mut f, Point::from((-100.0, -50.0)), 0.8);
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&b, serial);
    f.state()
        .execute_action(&Action::CenterNearest(Direction::Right));
    settle(&mut f);

    let camera = f.state().camera();
    assert!(
        (camera.x - fill_camera.x).abs() > 1.0 || (camera.y - fill_camera.y).abs() > 1.0,
        "the fill's framing is not what a directional step lands on: \
         {camera:?} vs {fill_camera:?}"
    );
    assert!(
        (f.state().zoom() - 0.8).abs() < 1e-9,
        "and the zoom it started from is untouched: {}",
        f.state().zoom()
    );
    assert_centered(&mut f, &a);
}

#[test]
fn a_moved_but_still_filled_window_falls_back_to_centering() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, fill_camera, _fill_zoom) = fill_beside_left_neighbor(&mut f, id);

    let filled_loc = f.state().stage.position_of_i32(&a).unwrap();
    f.state().map_window(
        a.clone(),
        canvas_loc(filled_loc + Point::from((300, 200))),
        false,
    );
    assert!(
        f.state().stage.is_fill(&a),
        "precondition: fill membership survived the move"
    );

    park_view(&mut f, Point::from((4000.0, -3000.0)), 1.0);
    center_window_and_settle(&mut f, &a);

    let camera = f.state().camera();
    assert!(
        (camera.x - fill_camera.x).abs() > 1.0 || (camera.y - fill_camera.y).abs() > 1.0,
        "the framing the window has left must not be restored: {camera:?} vs {fill_camera:?}"
    );
    assert_centered(&mut f, &a);
}

#[test]
fn a_fill_recorded_on_another_output_does_not_restore() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, fill_camera, _fill_zoom) = fill_beside_left_neighbor(&mut f, id);

    let out2 = f.add_output(2, (1920, 1080));
    assert!(
        f.state().stage.is_fill(&a),
        "precondition: the second monitor left fill membership alone"
    );
    f.state().focused_output = Some(out2);

    park_view(&mut f, Point::from((4000.0, -3000.0)), 1.0);
    center_window_and_settle(&mut f, &a);

    let camera = f.state().camera();
    assert!(
        (camera.x - fill_camera.x).abs() > 1.0 || (camera.y - fill_camera.y).abs() > 1.0,
        "another output's framing must not be replayed here: {camera:?} vs {fill_camera:?}"
    );
    assert_centered(&mut f, &a);
}

#[test]
fn focus_center_restores_a_filled_windows_view() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, fill_camera, fill_zoom) = fill_beside_left_neighbor(&mut f, id);

    park_view(&mut f, fill_camera + Point::from((300.0, 200.0)), fill_zoom);
    let loc = f.state().stage.position_of_i32(&a).unwrap();
    let size = a.geometry().size;
    f.state().warp_pointer(Point::from((
        loc.x as f64 + size.w as f64 / 2.0,
        loc.y as f64 + size.h as f64 / 2.0,
    )));
    f.state().execute_action(&Action::FocusCenter);
    settle(&mut f);

    let camera = f.state().camera();
    let zoom = f.state().zoom();
    assert!(
        (camera.x - fill_camera.x).abs() < 1e-6 && (camera.y - fill_camera.y).abs() < 1e-6,
        "focus-center returned to the view the fill ran in: {camera:?} vs {fill_camera:?}"
    );
    assert!((zoom - fill_zoom).abs() < 1e-9, "and so did the zoom");
    let center = center_screen_of(&mut f, &a, camera, zoom);
    let vc = f.state().usable_center_screen();
    assert!(
        center.x - vc.x > 100.0,
        "which is a different view from centering it: {center:?} vs {vc:?}"
    );
}

#[test]
fn a_pick_restores_a_filled_windows_view() {
    let mut config = Config::default();
    config.zoom_interact_min = 0.5;
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, fill_camera, fill_zoom) = fill_beside_left_neighbor(&mut f, id);
    let filled_loc = f.state().stage.position_of_i32(&a).unwrap();

    park_view(&mut f, Point::from((4000.0, -3000.0)), 0.3);
    let press = Point::from((filled_loc.x as f64 + 10.0, filled_loc.y as f64 + 10.0));
    f.state().arm_pick(
        crate::state::PickTarget::Client(a.clone()),
        press,
        BTN_LEFT,
        None,
    );
    f.state().resolve_pick(BTN_LEFT);
    settle(&mut f);

    let camera = f.state().camera();
    let zoom = f.state().zoom();
    assert!(
        (camera.x - fill_camera.x).abs() < 1e-6 && (camera.y - fill_camera.y).abs() < 1e-6,
        "the pick returned to the view the fill ran in: {camera:?} vs {fill_camera:?}"
    );
    assert!(
        (zoom - fill_zoom).abs() < 1e-9,
        "carrying the viewport back above the threshold at the fill's own zoom"
    );
    let center = center_screen_of(&mut f, &a, camera, zoom);
    let vc = f.state().usable_center_screen();
    assert!(
        center.x - vc.x > 100.0,
        "which is a different view from centering it: {center:?} vs {vc:?}"
    );
}

#[test]
fn a_pick_onto_a_sub_threshold_fill_still_leaves_pick_mode() {
    let mut config = Config::default();
    config.zoom_interact_min = 0.8;
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fill", (800, 600));
    let window = window_by_app_id(&mut f, "fill").unwrap();

    park_view(&mut f, Point::from((5000.0, 5000.0)), 0.5);
    f.state().map_window(window.clone(), (6000, 6000), false);
    f.state().toggle_fill_window(&window);
    assert!(
        f.state().stage.is_fill(&window),
        "precondition: the fill ran"
    );
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    park_view(&mut f, Point::from((4000.0, -3000.0)), 0.3);
    let filled_loc = f.state().stage.position_of_i32(&window).unwrap();
    assert_eq!(
        f.state().stage.fill_saved(&window).map(|s| s.filled_at),
        Some(CanvasLoc::from((filled_loc.x, filled_loc.y))),
        "precondition: the window is still filled, and where the fill put it"
    );
    let press = Point::from((filled_loc.x as f64 + 10.0, filled_loc.y as f64 + 10.0));
    f.state().arm_pick(
        crate::state::PickTarget::Client(window.clone()),
        press,
        BTN_LEFT,
        None,
    );
    f.state().resolve_pick(BTN_LEFT);
    settle(&mut f);

    assert!(
        !f.state().pick_mode(),
        "the pick carried the viewport back above zoom_interact_min: zoom {} vs {}",
        f.state().zoom(),
        f.state().config.zoom_interact_min
    );
    assert_centered(&mut f, &window);
}

#[test]
fn the_deferred_touch_center_restores_a_filled_windows_view() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, _a_surface, fill_camera, fill_zoom) = fill_beside_left_neighbor(&mut f, id);

    park_view(&mut f, Point::from((4000.0, -3000.0)), 1.0);
    f.state()
        .schedule_pending_center(a.clone(), std::time::Duration::from_millis(10));
    std::thread::sleep(std::time::Duration::from_millis(50));
    f.pump(5);
    settle(&mut f);

    let camera = f.state().camera();
    let zoom = f.state().zoom();
    assert!(
        (camera.x - fill_camera.x).abs() < 1e-6 && (camera.y - fill_camera.y).abs() < 1e-6,
        "the tap returned to the view the fill ran in: {camera:?} vs {fill_camera:?}"
    );
    assert!((zoom - fill_zoom).abs() < 1e-9, "and so did the zoom");
    let center = center_screen_of(&mut f, &a, camera, zoom);
    let vc = f.state().usable_center_screen();
    assert!(
        center.x - vc.x > 100.0,
        "which is a different view from centering it: {center:?} vs {vc:?}"
    );
}

#[test]
fn fullscreen_round_trip_restores_position() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_settled(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let pre_pos = f.state().stage.position_of_i32(&window).unwrap();

    let cw = f.client(id).window(&surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    let cw = f.client(id).window(&surface);
    cw.unset_fullscreen();
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &surface);

    assert!(!f.state().stage.is_fullscreen(&window));
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(pre_pos),
        "fullscreen round-trip must restore the exact pre-fullscreen position"
    );
}

#[test]
fn fullscreen_exit_straggler_keeps_position() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let _b_surface = map_settled(&mut f, id, "b", (400, 1056));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let b = window_by_app_id(&mut f, "b").unwrap();

    let gap = f.state().config.snap_gap as i32;
    f.state().map_window(a.clone(), (400, 300), false);
    f.state()
        .refresh_stable_snap_rect(&StageWindow::Client(a.clone()));
    f.state().map_window(b.clone(), (1200 + gap, 300), false);
    let pre_pos = f.state().stage.position_of_i32(&a).unwrap();

    let window = f.client(id).window(&a_surface);
    window.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);

    let window = f.client(id).window(&a_surface);
    window.unset_fullscreen();
    f.double_roundtrip(id);

    let window = f.client(id).window(&a_surface);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(id);

    adopt_last_configure(&mut f, id, &a_surface);

    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(pre_pos),
        "a straggler fullscreen-sized commit must not relocate the exiting window"
    );
}

#[test]
fn fullscreen_exit_early_ack_straggler_keeps_position() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let _b_surface = map_settled(&mut f, id, "b", (400, 1056));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let b = window_by_app_id(&mut f, "b").unwrap();

    let gap = f.state().config.snap_gap as i32;
    f.state().map_window(a.clone(), (400, 300), false);
    f.state()
        .refresh_stable_snap_rect(&StageWindow::Client(a.clone()));
    f.state().map_window(b.clone(), (1200 + gap, 300), false);
    let pre_pos = f.state().stage.position_of_i32(&a).unwrap();

    let window = f.client(id).window(&a_surface);
    window.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);

    let window = f.client(id).window(&a_surface);
    window.unset_fullscreen();
    f.double_roundtrip(id);

    let window = f.client(id).window(&a_surface);
    window.ack_last();

    let window = f.client(id).window(&a_surface);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(id);

    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(pre_pos),
        "a stale-sized frame committed after an early ack must not relocate the exiting window"
    );

    let (w, h) = f
        .client(id)
        .window(&a_surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    let window = f.client(id).window(&a_surface);
    window.set_size(w as u16, h as u16);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(id);

    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(pre_pos),
        "the exiting window must settle back at its pre-fullscreen position"
    );
}

#[test]
fn fullscreen_exit_settles_at_client_chosen_size_recentered() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let _b_surface = map_settled(&mut f, id, "b", (400, 1056));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let b = window_by_app_id(&mut f, "b").unwrap();

    let gap = f.state().config.snap_gap as i32;
    f.state().map_window(a.clone(), (400, 300), false);
    f.state()
        .refresh_stable_snap_rect(&StageWindow::Client(a.clone()));
    f.state().map_window(b.clone(), (1200 + gap, 300), false);
    let pre_pos = f.state().stage.position_of_i32(&a).unwrap();

    let window = f.client(id).window(&a_surface);
    window.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);

    let window = f.client(id).window(&a_surface);
    window.unset_fullscreen();
    f.double_roundtrip(id);

    let window = f.client(id).window(&a_surface);
    window.ack_last();

    let window = f.client(id).window(&a_surface);
    window.set_size(700, 500);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(id);

    let pre_exit_center = (pre_pos.x as f64 + 400.0, pre_pos.y as f64 + 300.0);
    let settled_pos = f.state().stage.position_of_i32(&a).unwrap();
    let settled_center = (settled_pos.x as f64 + 350.0, settled_pos.y as f64 + 250.0);
    assert!(
        (settled_center.0 - pre_exit_center.0).abs() <= 2.0
            && (settled_center.1 - pre_exit_center.1).abs() <= 2.0,
        "client-chosen settle size must recenter on the pre-fullscreen center, \
         got {settled_center:?}, want {pre_exit_center:?}"
    );

    let window = f.client(id).window(&a_surface);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(settled_pos),
        "a repeat commit at the settled size must leave the position unchanged"
    );
}

#[test]
fn refullscreen_during_exit_settle_keeps_return_position() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let _b_surface = map_settled(&mut f, id, "b", (400, 1056));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let b = window_by_app_id(&mut f, "b").unwrap();

    let gap = f.state().config.snap_gap as i32;
    f.state().map_window(a.clone(), (400, 300), false);
    f.state()
        .refresh_stable_snap_rect(&StageWindow::Client(a.clone()));
    f.state().map_window(b.clone(), (1200 + gap, 300), false);
    let pre_pos = f.state().stage.position_of_i32(&a).unwrap();

    let window = f.client(id).window(&a_surface);
    window.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);

    let window = f.client(id).window(&a_surface);
    window.unset_fullscreen();
    f.double_roundtrip(id);

    let window = f.client(id).window(&a_surface);
    window.ack_last();

    let window = f.client(id).window(&a_surface);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(id);

    let window = f.client(id).window(&a_surface);
    window.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);

    assert!(
        f.state().stage.is_fullscreen(&a),
        "the re-fullscreen request must take effect despite the outstanding settle"
    );

    let window = f.client(id).window(&a_surface);
    window.unset_fullscreen();
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);

    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(pre_pos),
        "the mid-settle re-fullscreen must not corrupt the saved return position"
    );
}

#[test]
fn fullscreen_during_fill_exit_settle_stays_at_camera_origin() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let _b_surface = map_settled(&mut f, id, "b", (400, 1056));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let b = window_by_app_id(&mut f, "b").unwrap();

    let gap = f.state().config.snap_gap as i32;
    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state().map_window(a.clone(), (400, 300), false);
    f.state()
        .refresh_stable_snap_rect(&StageWindow::Client(a.clone()));
    f.state().map_window(b.clone(), (1200 + gap, 300), false);

    f.state().toggle_fill_window(&a);
    assert!(f.state().stage.is_fill(&a), "fill must not silently no-op");
    f.double_roundtrip(id);
    let (w, h) = f
        .client(id)
        .window(&a_surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    let cw = f.client(id).window(&a_surface);
    cw.set_size(w as u16, h as u16);
    cw.ack_last_and_commit();
    f.double_roundtrip(id);

    f.state().toggle_fill_window(&a);
    f.double_roundtrip(id);
    let a_id = super::server_surface(&a).id();
    assert!(
        f.state().pending_recenter.contains_key(&a_id),
        "unfill must register a settle to complete later"
    );

    let cw = f.client(id).window(&a_surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);

    assert!(f.state().stage.is_fullscreen(&a));
    let origin = f.state().camera().to_i32_round();
    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(origin),
        "a fullscreen window must stay parked at its camera origin, not be \
         recentered by a leftover fill-exit settle"
    );
    assert!(
        !f.state().pending_recenter.contains_key(&a_id),
        "entering fullscreen must drop the outstanding fill-exit recenter"
    );
}

#[test]
fn background_window_fullscreen_configure_is_activated() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (800, 600));
    let cw = f.client(id).window(&a_surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);

    let b = f.client(id).create_window();
    let b_surface = b.surface.clone();
    b.set_app_id("b");
    b.set_fullscreen(None);
    b.commit();
    f.roundtrip(id);
    let b = f.client(id).window(&b_surface);
    b.set_size(400, 300);
    b.attach_new_buffer();
    b.ack_last_and_commit();
    f.double_roundtrip(id);

    let mapped = window_by_app_id(&mut f, "b").unwrap();
    assert_eq!(
        f.state().stage.fullscreen_output_of(&mapped),
        Some("HEADLESS-1"),
        "b must have taken over fullscreen via the deferred path"
    );
    let configures = f.client(id).window(&b_surface).format_recent_configures();
    let fs_line = configures
        .lines()
        .find(|l| l.contains("Fullscreen"))
        .unwrap_or("");
    assert!(
        fs_line.contains("Activated"),
        "b's fullscreen configure must carry Activated, got:\n{configures}"
    );
}

fn owe_an_exit_recenter(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    window: &smithay::desktop::Window,
) -> smithay::reexports::wayland_server::backend::ObjectId {
    f.client(id).window(surface).set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(f, id, surface);
    f.client(id).window(surface).unset_fullscreen();
    f.double_roundtrip(id);

    let key = super::server_surface(window).id();
    assert!(
        f.state().pending_recenter.contains_key(&key),
        "precondition: the fullscreen exit left a recenter owed"
    );
    key
}

fn two_owed_recenters(
    f: &mut Fixture,
    id: super::client::ClientId,
) -> (
    smithay::desktop::Window,
    smithay::reexports::wayland_server::backend::ObjectId,
    smithay::reexports::wayland_server::backend::ObjectId,
) {
    let a_surface = map_settled(f, id, "a", (400, 300));
    let b_surface = map_settled(f, id, "b", (400, 300));
    let a = window_by_app_id(f, "a").unwrap();
    let b = window_by_app_id(f, "b").unwrap();

    let a_key = owe_an_exit_recenter(f, id, &a_surface, &a);
    let b_key = owe_an_exit_recenter(f, id, &b_surface, &b);
    assert!(
        f.state().pending_recenter.contains_key(&a_key),
        "precondition: a's entry survived b's fullscreen round-trip"
    );

    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state().map_window(a.clone(), (0, 0), false);
    f.state().map_window(b.clone(), (4000, 4000), false);
    (a, a_key, b_key)
}

#[test]
fn fit_drops_the_fitted_windows_owed_recenter_alone() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();
    let (a, a_key, b_key) = two_owed_recenters(&mut f, id);

    f.state().fit_window(&a);

    assert!(
        !f.state().pending_recenter.contains_key(&a_key),
        "the fit dropped the recenter that would have yanked it off the fit"
    );
    assert!(
        f.state().pending_recenter.contains_key(&b_key),
        "the other window's owed recenter is none of the fit's business"
    );
}

#[test]
fn fill_drops_the_filled_windows_owed_recenter_alone() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();
    let (a, a_key, b_key) = two_owed_recenters(&mut f, id);

    f.state().fill_window(&a);
    assert!(f.state().stage.is_fill(&a), "precondition: the fill ran");

    assert!(
        !f.state().pending_recenter.contains_key(&a_key),
        "the fill dropped the recenter that would have dragged it off the fill"
    );
    assert!(
        f.state().pending_recenter.contains_key(&b_key),
        "the other window's owed recenter is none of the fill's business"
    );
}

#[test]
fn a_nudged_window_stays_where_the_nudge_put_it_when_the_client_answers() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();
    let (a, _, b_key) = two_owed_recenters(&mut f, id);
    let a_surface = f.client(id).state.windows[0].surface.clone();
    let b_owed = f.state().pending_recenter[&b_key].target_center;

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Right));
    let nudged = f.state().stage.position_of_i32(&a);
    adopt_last_configure(&mut f, id, &a_surface);

    assert_eq!(
        f.state().stage.position_of_i32(&a),
        nudged,
        "the client answered and the window stayed where the nudge put it"
    );
    assert_eq!(
        f.state()
            .pending_recenter
            .get(&b_key)
            .map(|p| p.target_center),
        Some(b_owed),
        "the other window's owed recenter is none of the nudge's business"
    );
}

#[test]
fn move_to_bookmark_reaims_the_moved_windows_owed_recenter_alone() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();
    let (a, a_key, b_key) = two_owed_recenters(&mut f, id);

    let b_center = f.state().pending_recenter[&b_key].target_center;
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.state().bookmarks.insert("b".into(), [300.0, -200.0]);
    f.state()
        .execute_action(&Action::MoveToBookmark("b".into()));

    assert_eq!(
        f.state()
            .pending_recenter
            .get(&a_key)
            .map(|p| p.target_center),
        Some(Some(Point::from((300.0, 200.0)))),
        "the bookmark move re-aimed the owed recenter at the bookmark"
    );
    assert_eq!(
        f.state()
            .pending_recenter
            .get(&b_key)
            .map(|p| p.target_center),
        Some(b_center),
        "the other window's owed recenter is none of the bookmark move's business"
    );
}

#[test]
fn pin_toggle_drops_the_pinned_windows_owed_recenter_alone() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();
    let (a, a_key, b_key) = two_owed_recenters(&mut f, id);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(f.state().is_pinned(&a), "precondition: the pin took");

    assert!(
        !f.state().pending_recenter.contains_key(&a_key),
        "the pin dropped the recenter that would have re-placed the window"
    );
    assert!(
        f.state().pending_recenter.contains_key(&b_key),
        "the other window's owed recenter is none of the pin's business"
    );
}

fn owe_a_fit_exit_recenter(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    window: &smithay::desktop::Window,
) -> smithay::reexports::wayland_server::backend::ObjectId {
    f.state().fit_window(window);
    f.double_roundtrip(id);
    adopt_last_configure(f, id, surface);
    f.state().unfit_window(window);
    f.double_roundtrip(id);

    let key = super::server_surface(window).id();
    assert!(
        f.state().pending_recenter.contains_key(&key),
        "precondition: the fit exit left a recenter owed"
    );
    key
}

fn owe_a_fill_exit_recenter(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    window: &smithay::desktop::Window,
) -> smithay::reexports::wayland_server::backend::ObjectId {
    f.state().fill_window(window);
    assert!(
        f.state().stage.is_fill(window),
        "precondition: the fill was not a no-op"
    );
    f.double_roundtrip(id);
    adopt_last_configure(f, id, surface);
    f.state().unfill_window(window);
    f.double_roundtrip(id);

    let key = super::server_surface(window).id();
    assert!(
        f.state().pending_recenter.contains_key(&key),
        "precondition: the fill exit left a recenter owed"
    );
    key
}

fn rule_point_loc(x: i64, y: i64, size: Size<i32, Logical>, chrome: Chrome) -> CanvasLoc {
    asciiwm::canvas::rule_to_content(x, y, size, chrome)
}

fn settle_at(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    size: (u16, u16),
) {
    f.client(id).window(surface).ack_last();
    let window = f.client(id).window(surface);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(id);
}

#[test]
fn ipc_move_mid_fullscreen_exit_settle_lands_where_asked() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let key = owe_an_exit_recenter(&mut f, id, &a_surface, &a);
    assert_eq!(
        a.geometry().size,
        Size::from((1920, 1080)),
        "precondition: the client still commits the fullscreen buffer"
    );

    let ipc_id = f.state().stage.id_of(&a).unwrap().0;
    let reply = crate::ipc::dispatch(
        Request::Move {
            window: Some(WindowSelector::Id(ipc_id)),
            to: Some((1000, -500)),
        },
        f.state(),
    );
    assert!(matches!(reply, Ok(Response::Position { x: 1000, y: -500 })));
    assert_eq!(
        f.state().stage.position_of(&a),
        Some(rule_point_loc(
            1000,
            -500,
            Size::from((400, 300)),
            Chrome::NONE
        )),
        "the provisional placement already uses the size the exit configured, \
         not the fullscreen buffer the client is still committing"
    );

    settle_at(&mut f, id, &a_surface, (700, 500));
    assert_eq!(
        a.geometry().size,
        Size::from((700, 500)),
        "precondition: the settle ran against the client's own size"
    );

    assert!(
        !f.state().pending_recenter.contains_key(&key),
        "the settle consumed the re-aimed recenter"
    );
    assert_eq!(
        f.state().stage.position_of(&a),
        Some(rule_point_loc(
            1000,
            -500,
            Size::from((700, 500)),
            Chrome::NONE
        )),
        "the window landed on the point msg move asked for"
    );
}

#[test]
fn ipc_move_after_a_client_chosen_settle_uses_committed_size() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let key = owe_an_exit_recenter(&mut f, id, &a_surface, &a);
    settle_at(&mut f, id, &a_surface, (700, 500));
    assert!(
        !f.state().pending_recenter.contains_key(&key),
        "precondition: the settle completed, so nothing is owed"
    );
    assert_eq!(
        a.geometry().size,
        Size::from((700, 500)),
        "precondition: the client kept its own size over the configured 400x300"
    );

    let ipc_id = f.state().stage.id_of(&a).unwrap().0;
    let reply = crate::ipc::dispatch(
        Request::Move {
            window: Some(WindowSelector::Id(ipc_id)),
            to: Some((1000, -500)),
        },
        f.state(),
    );
    assert!(matches!(reply, Ok(Response::Position { x: 1000, y: -500 })));

    assert_eq!(
        f.state().stage.position_of(&a),
        Some(rule_point_loc(
            1000,
            -500,
            Size::from((700, 500)),
            Chrome::NONE
        )),
        "the move centered the window on the size it actually committed"
    );
}

#[test]
fn ipc_move_mid_settle_lands_where_asked_with_ssd() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    super::give_ssd(&mut f, &a);
    let bar = f.state().window_ssd_bar(&a);
    assert!(bar > 0, "precondition: the window carries a title bar");

    owe_an_exit_recenter(&mut f, id, &a_surface, &a);

    let ipc_id = f.state().stage.id_of(&a).unwrap().0;
    let reply = crate::ipc::dispatch(
        Request::Move {
            window: Some(WindowSelector::Id(ipc_id)),
            to: Some((1000, -500)),
        },
        f.state(),
    );
    assert!(matches!(reply, Ok(Response::Position { x: 1000, y: -500 })));
    settle_at(&mut f, id, &a_surface, (700, 500));

    let chrome = f.state().element_chrome(&a);
    assert_eq!(
        chrome.bar, bar,
        "the settle used the same bar this test read"
    );
    let expected = rule_point_loc(1000, -500, Size::from((700, 500)), chrome);
    let landed = f.state().stage.position_of(&a).unwrap();
    assert_eq!(landed.x(), expected.x());
    assert!(
        (landed.y() - expected.y()).abs() <= 1.0,
        "landed {landed:?}, the direct map says {expected:?}"
    );
}

#[test]
fn move_to_bookmark_mid_fit_exit_settle_lands_where_asked() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let key = owe_a_fit_exit_recenter(&mut f, id, &a_surface, &a);
    assert_ne!(
        a.geometry().size,
        Size::from((400, 300)),
        "precondition: the client still commits the fit-sized buffer"
    );

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.state().bookmarks.insert("b".into(), [1000.0, -500.0]);
    f.state()
        .execute_action(&Action::MoveToBookmark("b".into()));

    settle_at(&mut f, id, &a_surface, (700, 500));

    assert!(
        !f.state().pending_recenter.contains_key(&key),
        "the settle consumed the re-aimed recenter"
    );
    assert_eq!(
        f.state().stage.position_of(&a),
        Some(rule_point_loc(
            1000,
            -500,
            Size::from((700, 500)),
            Chrome::NONE
        )),
        "the window landed on the bookmark it was moved to"
    );
}

#[test]
fn move_to_bookmark_mid_fill_exit_settle_lands_where_asked() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    let key = owe_a_fill_exit_recenter(&mut f, id, &a_surface, &a);
    assert_ne!(
        a.geometry().size,
        Size::from((400, 300)),
        "precondition: the client still commits the filled buffer"
    );

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.state().bookmarks.insert("b".into(), [1000.0, -500.0]);
    f.state()
        .execute_action(&Action::MoveToBookmark("b".into()));

    settle_at(&mut f, id, &a_surface, (700, 500));

    assert!(
        !f.state().pending_recenter.contains_key(&key),
        "the settle consumed the re-aimed recenter"
    );
    assert_eq!(
        f.state().stage.position_of(&a),
        Some(rule_point_loc(
            1000,
            -500,
            Size::from((700, 500)),
            Chrome::NONE
        )),
        "the window landed on the bookmark it was moved to"
    );
}

#[test]
fn ipc_move_clears_the_fill_restore_point() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state().fill_window(&a);
    assert!(f.state().stage.is_fill(&a), "precondition: the fill took");
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);

    let ipc_id = f.state().stage.id_of(&a).unwrap().0;
    let reply = crate::ipc::dispatch(
        Request::Move {
            window: Some(WindowSelector::Id(ipc_id)),
            to: Some((1000, -500)),
        },
        f.state(),
    );
    assert!(matches!(reply, Ok(Response::Position { x: 1000, y: -500 })));
    assert!(
        !f.state().stage.is_fill(&a),
        "the move dropped the fill restore point it invalidated"
    );
}

#[test]
fn ipc_move_refuses_pinned_and_fullscreen_windows() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    origin_view(&mut f);
    let id = f.add_client();

    let a_surface = map_settled(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state().map_window(a.clone(), (100, 100), false);
    let ipc_id = f.state().stage.id_of(&a).unwrap().0;
    let move_it = |f: &mut Fixture| {
        crate::ipc::dispatch(
            Request::Move {
                window: Some(WindowSelector::Id(ipc_id)),
                to: Some((1000, -500)),
            },
            f.state(),
        )
    };

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(f.state().is_pinned(&a), "precondition: the pin took");
    assert!(move_it(&mut f).is_err(), "a pinned window refuses the move");

    f.state().execute_action(&Action::TogglePinToScreen);
    let cw = f.client(id).window(&a_surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);
    assert!(
        f.state().stage.is_fullscreen(&a),
        "precondition: fullscreen"
    );
    let parked = f.state().stage.position_of_i32(&a);

    assert!(
        move_it(&mut f).is_err(),
        "a fullscreen window refuses the move"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&a),
        parked,
        "and stays parked at its camera origin"
    );
}

#[test]
fn ipc_move_refuses_a_window_that_is_not_placed_yet() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    let move_it = |f: &mut Fixture| {
        crate::ipc::dispatch(
            Request::Move {
                window: Some(WindowSelector::AppId("early".into())),
                to: Some((640, 480)),
            },
            f.state(),
        )
    };

    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id("early");
    window.commit();
    f.roundtrip(id);
    assert!(
        window_by_app_id(&mut f, "early").is_some(),
        "precondition: the window is selectable before its first buffer"
    );
    assert!(
        move_it(&mut f).is_err(),
        "a window with no placement yet refuses the move"
    );

    let window = f.client(id).window(&surface);
    window.set_size(400, 300);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
    assert!(matches!(
        move_it(&mut f),
        Ok(Response::Position { x: 640, y: 480 })
    ));
    let early = window_by_app_id(&mut f, "early").unwrap();
    assert_eq!(
        f.state().stage.position_of(&early),
        Some(rule_point_loc(
            640,
            480,
            Size::from((400, 300)),
            Chrome::NONE
        )),
        "once placed, the move applies"
    );
}

#[test]
fn a_recreated_layer_role_gets_its_own_initial_configure() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let layer = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Overlay, "panel");
    let surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((400, 300)),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);

    let layer = f.client(id).layer(&surface);
    layer.set_size(400, 300);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    let layer =
        f.client(id)
            .recreate_layer(&surface, None, zwlr_layer_shell_v1::Layer::Overlay, "panel");
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((400, 300)),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);

    let configures = f.client(id).layer(&surface).format_recent_configures();
    assert!(
        configures.contains("size: 400 × 300"),
        "the recreated role must be configured in its own right, got:\n{configures}"
    );
    assert_eq!(
        f.state().layers_on_sorted(&output, Layer::Overlay).len(),
        1,
        "and the dead role must not linger in the map, where it would still \
         claim an exclusive zone and sit above the live one for focus"
    );
}

#[test]
fn an_orphaned_layer_commit_with_a_buffer_does_not_kill_the_client() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let layer = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Overlay, "panel");
    let surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((400, 300)),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);

    let layer = f.client(id).layer(&surface);
    layer.set_size(400, 300);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    f.client(id).layer(&surface).layer_surface.destroy();
    f.double_roundtrip(id);

    let layer = f.client(id).layer(&surface);
    layer.attach_new_buffer();
    layer.commit();
    f.double_roundtrip(id);

    map_settled(&mut f, id, "still-alive", (400, 300));
    assert!(
        window_by_app_id(&mut f, "still-alive").is_some(),
        "the client must survive the orphaned buffered commit"
    );
}

#[test]
fn a_role_recreated_after_an_orphaned_buffered_commit_does_not_inherit_its_forced_anchors() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let layer = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Overlay, "panel");
    let surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((400, 300)),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);

    let layer = f.client(id).layer(&surface);
    layer.set_size(400, 300);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    f.client(id).layer(&surface).layer_surface.destroy();
    f.double_roundtrip(id);
    let layer = f.client(id).layer(&surface);
    layer.attach_new_buffer();
    layer.commit();
    f.double_roundtrip(id);

    let layer =
        f.client(id)
            .recreate_layer(&surface, None, zwlr_layer_shell_v1::Layer::Overlay, "panel");
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((400, 300)),
        margin: Some(super::client::LayerMargin {
            left: 100,
            ..Default::default()
        }),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);

    let configures = f.client(id).layer(&surface).format_recent_configures();
    assert!(
        configures.contains("size: 400 × 300"),
        "the recreated role must be configured at its own requested size, got:\n{configures}"
    );
    let output = f.state().space.outputs().next().cloned().unwrap();
    let map = smithay::desktop::layer_map_for_output(&output);
    let geometry = map
        .layers()
        .next()
        .and_then(|layer| map.layer_geometry(layer))
        .expect("the recreated role is on the layer map");
    assert_eq!(
        geometry.loc.x,
        (1920 - 400) / 2,
        "an unanchored role is centred and takes no margin: the full anchors the \
         orphaned commit wrote must not survive into it"
    );
}

#[test]
fn a_layer_surface_with_no_output_is_closed() {
    let mut f = Fixture::new();
    let id = f.add_client();

    let layer = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Overlay, "panel");
    let surface = layer.surface.clone();
    f.double_roundtrip(id);

    let layer = f.client(id).layer(&surface);
    assert!(
        layer.close_requested,
        "an unhostable layer surface must be told to close"
    );
    assert!(
        layer.configures_received.is_empty(),
        "and must not be configured for an output it was never given"
    );
}

#[test]
fn a_layer_anchored_to_opposite_edges_with_a_size_is_configured_with_that_size() {
    use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Anchor;

    for (anchor, size) in [
        (Anchor::Left | Anchor::Right, (600, 100)),
        (Anchor::Top | Anchor::Bottom, (100, 500)),
    ] {
        let mut f = Fixture::new();
        f.add_output(1, (1920, 1080));
        let id = f.add_client();

        let props = super::client::LayerConfigureProps {
            size: Some(size),
            anchor: Some(anchor),
            layer: Some(zwlr_layer_shell_v1::Layer::Top),
            ..Default::default()
        };
        let surface = super::layer_hide_focus::create_layer(&mut f, id, "panel", props);

        let configured = f
            .client(id)
            .layer(&surface)
            .configures_received
            .last()
            .map(|(_, c)| c.size);
        assert_eq!(configured, Some(size), "anchored {anchor:?}");
    }
}
