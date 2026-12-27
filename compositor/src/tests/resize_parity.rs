use std::cell::RefCell;

use smithay::backend::input::{ButtonState, InputTime};
use smithay::desktop::Window;
use smithay::input::keyboard::ModifiersState;
use smithay::input::pointer::{ButtonEvent, CursorIcon, CursorImageStatus, MotionEvent};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Size};
use smithay::wayland::compositor::with_states;

use asciiwm::canvas::CanvasLoc;
use asciiwm::config::{BTN_LEFT, Config};
use wayland_client::protocol::wl_surface::WlSurface as WlClientSurface;

use crate::grabs::ResizeState;
use crate::state::{ClusterResizeSnapshot, FocusTarget, StageWindow};

use super::{
    FillRecord, Fixture, PositionOfI32, adopt_last_configure, assert_resize_entered,
    client_sees_maximized, config, fit_and_frame, install_client_resize_grab, map_window,
    park_view, seed_fill, seed_fit, server_surface, tick_until_settled, to_canvas,
    window_by_app_id, window_position,
};

fn pt(x: f64, y: f64) -> Point<f64, Logical> {
    Point::from((x, y))
}

fn origin_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });
}

fn config_resize_binding() -> Config {
    config(
        r#"
        [mouse.anywhere]
        "super+left" = "resize-window"
    "#,
    )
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

fn release(f: &mut Fixture) {
    let pointer = f.state().seat.get_pointer().unwrap();
    let event = ButtonEvent {
        button: BTN_LEFT,
        state: ButtonState::Released,
        serial: SERIAL_COUNTER.next_serial(),
        time: InputTime::from_millis(0),
    };
    pointer.button(f.state(), &event);
}

fn start_suspended_resize(f: &mut Fixture, click: Point<f64, Logical>) {
    let pointer = f.state().seat.get_pointer().unwrap();
    let held = ModifiersState {
        logo: true,
        ..Default::default()
    };
    let serial = SERIAL_COUNTER.next_serial();
    f.state()
        .try_suspended_button(&pointer, click, BTN_LEFT, serial, held);
}

fn resize_state(surface: &WlSurface) -> ResizeState {
    with_states(surface, |states| {
        *states
            .data_map
            .get::<RefCell<ResizeState>>()
            .expect("resize state seeded")
            .borrow()
    })
}

#[test]
fn suspended_resize_floors_at_min_size() {
    let mut f = Fixture::with_config(config_resize_binding());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");

    start_suspended_resize(&mut f, pt(700.0, 450.0));
    motion(&mut f, pt(400.0, 450.0));

    let s = f.state().find_suspended(sid).unwrap();
    assert_eq!(
        s.size.get(),
        Size::from((120, 300)),
        "a shrink past the floor clamps to MIN_SUSPENDED_SIZE"
    );

    release(&mut f);
    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_resize_floors_at_min_size_with_border() {
    let mut f = Fixture::with_config(config(
        r#"
        [decorations]
        border_width = 4
        [mouse.anywhere]
        "super+left" = "resize-window"
    "#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");

    start_suspended_resize(&mut f, pt(700.0, 450.0));
    motion(&mut f, pt(400.0, 450.0));

    let s = f.state().find_suspended(sid).unwrap();
    assert_eq!(
        s.size.get(),
        Size::from((112, 300)),
        "a shrink past the floor clamps to the border-deflated floor, not the borderless 120"
    );

    release(&mut f);
    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_top_left_corner_resize_keeps_opposite_corner_fixed() {
    let mut f = Fixture::with_config(config_resize_binding());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");

    start_suspended_resize(&mut f, pt(450.0, 350.0));
    motion(&mut f, pt(550.0, 450.0));

    let s = f.state().find_suspended(sid).unwrap();
    let pos = f
        .state()
        .stage
        .position_of_i32(&StageWindow::Suspended(s.clone()))
        .unwrap();
    let size = s.size.get();
    assert_eq!(
        (pos + Point::from((size.w, size.h))),
        Point::from((800, 600)),
        "the bottom-right corner stays fixed while the top-left edge moves"
    );

    release(&mut f);
    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_resize_release_persists_size_and_ends_grab() {
    let mut f = Fixture::with_config(config_resize_binding());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");

    start_suspended_resize(&mut f, pt(700.0, 450.0));
    motion(&mut f, pt(900.0, 450.0));
    release(&mut f);

    let s = f.state().find_suspended(sid).unwrap();
    assert_eq!(
        s.size.get(),
        Size::from((600, 300)),
        "the resized size survives release"
    );
    assert!(
        !f.state().seat.get_pointer().unwrap().is_grabbed(),
        "release tears the resize grab down"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn releasing_suspended_resize_resets_cursor() {
    let mut f = Fixture::with_config(config_resize_binding());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");

    start_suspended_resize(&mut f, pt(700.0, 450.0));
    assert!(
        matches!(
            f.state().cursor.cursor_status,
            CursorImageStatus::Named(CursorIcon::EResize)
        ) && f.state().cursor.grab_cursor,
        "precondition: a right-edge resize shows the resize cursor"
    );

    release(&mut f);

    assert!(
        matches!(
            f.state().cursor.cursor_status,
            CursorImageStatus::Named(CursorIcon::Default)
        ),
        "releasing the resize resets the cursor to the default shape"
    );
    assert!(
        !f.state().cursor.grab_cursor,
        "releasing the resize releases cursor ownership"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_resize_mid_drag_dismiss_forwards_then_release_cleans_up() {
    let mut f = Fixture::with_config(config_resize_binding());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");

    start_suspended_resize(&mut f, pt(700.0, 450.0));
    motion(&mut f, pt(800.0, 450.0));
    f.state().dismiss_suspended(sid);

    motion(&mut f, pt(900.0, 600.0));
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        pt(900.0, 600.0),
        "a dismissed resize still forwards motion so the pointer keeps tracking"
    );

    release(&mut f);
    assert!(
        !f.state().seat.get_pointer().unwrap().is_grabbed(),
        "releasing the button tears the pass-through grab down"
    );
}

#[test]
fn suspended_resize_clamps_at_output_edge() {
    let mut f = Fixture::with_config(config_resize_binding());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");

    start_suspended_resize(&mut f, pt(700.0, 450.0));
    motion(&mut f, pt(3000.0, 450.0));

    let s = f.state().find_suspended(sid).unwrap();
    assert_eq!(
        s.size.get().w,
        1619,
        "the width stops at the output-edge maximum, not the raw coordinate"
    );

    release(&mut f);
    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_resize_tick_bumps_blur_only_when_size_progresses() {
    let mut f = Fixture::with_config(config_resize_binding());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
    start_suspended_resize(&mut f, pt(700.0, 450.0));

    let gen0 = f.state().render.blur_geometry_generation;
    motion(&mut f, pt(800.0, 450.0));
    let gen1 = f.state().render.blur_geometry_generation;
    assert!(
        gen1 > gen0,
        "a size-progressing stand-in resize tick bumps the blur generation"
    );

    motion(&mut f, pt(800.0, 450.0));
    let gen2 = f.state().render.blur_geometry_generation;
    assert_eq!(
        gen2, gen1,
        "a no-op stand-in resize tick does not bump the blur generation"
    );

    release(&mut f);
    f.state().dismiss_suspended(sid);
}

#[test]
fn client_resize_tick_bumps_blur_only_when_size_progresses() {
    let mut f = Fixture::with_config(config_resize_binding());
    let out = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    map_window(&mut f, id, "c", (400, 300));
    let window = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);

    install_client_resize_grab(
        &mut f,
        &window,
        xdg_toplevel::ResizeEdge::Right,
        pt(800.0, 450.0),
        out,
        ClusterResizeSnapshot::empty(),
    );

    let gen0 = f.state().render.blur_geometry_generation;
    motion(&mut f, pt(900.0, 450.0));
    let gen1 = f.state().render.blur_geometry_generation;
    assert!(
        gen1 > gen0,
        "a size-progressing client resize tick bumps the blur generation"
    );

    motion(&mut f, pt(900.0, 450.0));
    let gen2 = f.state().render.blur_geometry_generation;
    assert_eq!(
        gen2, gen1,
        "a no-op client resize tick does not bump the blur generation"
    );

    release(&mut f);
}

#[test]
fn client_resize_commit_bumps_blur_only_on_size_change() {
    let mut f = Fixture::with_config(config_resize_binding());
    let out = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    let csurface = map_window(&mut f, id, "c", (400, 300));
    let window = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);

    install_client_resize_grab(
        &mut f,
        &window,
        xdg_toplevel::ResizeEdge::Right,
        pt(800.0, 450.0),
        out,
        ClusterResizeSnapshot::empty(),
    );

    motion(&mut f, pt(900.0, 450.0));
    f.double_roundtrip(id);

    let gen0 = f.state().render.blur_geometry_generation;
    adopt_last_configure(&mut f, id, &csurface);
    let gen1 = f.state().render.blur_geometry_generation;
    assert!(
        gen1 > gen0,
        "a size-changing resize commit bumps the blur generation"
    );

    f.client(id).window(&csurface).attach_new_buffer();
    f.client(id).window(&csurface).commit();
    f.double_roundtrip(id);
    let gen2 = f.state().render.blur_geometry_generation;
    assert_eq!(
        gen2, gen1,
        "a damage-only commit at unchanged size does not bump the blur generation"
    );

    release(&mut f);
}

#[test]
fn client_settle_commit_at_initial_size_still_bumps_blur() {
    let mut f = Fixture::with_config(config_resize_binding());
    let out = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    let csurface = map_window(&mut f, id, "c", (400, 300));
    let window = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);

    install_client_resize_grab(
        &mut f,
        &window,
        xdg_toplevel::ResizeEdge::Right,
        pt(800.0, 450.0),
        out,
        ClusterResizeSnapshot::empty(),
    );

    motion(&mut f, pt(900.0, 450.0));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &csurface);

    release(&mut f);
    f.double_roundtrip(id);

    let gen_before = f.state().render.blur_geometry_generation;
    f.client(id).window(&csurface).set_size(400, 300);
    f.client(id).window(&csurface).attach_new_buffer();
    f.client(id).window(&csurface).ack_last();
    f.client(id).window(&csurface).commit();
    f.double_roundtrip(id);
    let gen_after = f.state().render.blur_geometry_generation;

    assert!(
        gen_after > gen_before,
        "a settle commit back at the initial size still bumps blur when the \
         drag last committed at a larger size"
    );
}

#[test]
fn client_resize_configures_repositions_and_settles() {
    let mut f = Fixture::with_config(config_resize_binding());
    let out = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    let csurface = map_window(&mut f, id, "c", (400, 300));
    let window = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);
    let ssurface = server_surface(&window);

    install_client_resize_grab(
        &mut f,
        &window,
        xdg_toplevel::ResizeEdge::Left,
        pt(400.0, 450.0),
        out,
        ClusterResizeSnapshot::empty(),
    );

    motion(&mut f, pt(300.0, 450.0));
    f.double_roundtrip(id);

    let configure = f
        .client(id)
        .window(&csurface)
        .configures_received
        .last()
        .unwrap()
        .1
        .clone();
    assert_eq!(
        configure.size,
        (500, 300),
        "the motion configures the new size"
    );
    assert!(
        configure
            .states
            .contains(&wayland_protocols::xdg::shell::client::xdg_toplevel::State::Resizing),
        "the configure carries the Resizing state"
    );

    adopt_last_configure(&mut f, id, &csurface);
    assert_eq!(
        f.state()
            .stage
            .position_of_i32(&StageWindow::Client(window.clone())),
        Some(Point::from((300, 300))),
        "the ack/commit repositions the left edge so the right edge stays fixed"
    );

    release(&mut f);
    assert!(
        matches!(
            resize_state(&ssurface),
            ResizeState::WaitingForLastCommit { .. }
        ),
        "release arms the commit-time settle"
    );

    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &csurface);
    assert!(
        matches!(resize_state(&ssurface), ResizeState::Idle),
        "the final commit settles the resize back to Idle"
    );
    assert_eq!(
        f.state().stage.restore_size(&window),
        Some(Size::from((500, 300))),
        "the settle anchors the restore size to the user's final choice"
    );
}

#[test]
fn a_top_left_resize_holds_its_opposite_edges_across_every_commit() {
    let mut f = Fixture::with_config(config_resize_binding());
    let out = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    let csurface = map_window(&mut f, id, "c", (400, 300));
    let window = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);
    let ssurface = server_surface(&window);

    install_client_resize_grab(
        &mut f,
        &window,
        xdg_toplevel::ResizeEdge::TopLeft,
        pt(400.0, 300.0),
        out,
        ClusterResizeSnapshot::empty(),
    );

    for (drag_to, expected) in [
        (pt(300.0, 250.0), Point::from((300, 250))),
        (pt(250.0, 200.0), Point::from((250, 200))),
        (pt(200.0, 150.0), Point::from((200, 150))),
    ] {
        motion(&mut f, drag_to);
        f.double_roundtrip(id);
        adopt_last_configure(&mut f, id, &csurface);
        let pos = f
            .state()
            .stage
            .position_of_i32(&StageWindow::Client(window.clone()))
            .unwrap();
        assert_eq!(
            (
                pos,
                pos + Point::from((window.geometry().size.w, window.geometry().size.h))
            ),
            (expected, Point::from((800, 600))),
            "every commit moves the dragged corner and leaves the opposite one at (800, 600)"
        );
    }

    release(&mut f);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &csurface);
    assert!(
        matches!(resize_state(&ssurface), ResizeState::Idle),
        "the final commit settles the resize back to Idle"
    );
    assert_eq!(
        f.state()
            .stage
            .position_of_i32(&StageWindow::Client(window.clone())),
        Some(Point::from((200, 150))),
        "the settle commit at an unchanged size leaves the window where the drag left it"
    );
    assert_eq!(
        f.state().stage.restore_size(&window),
        Some(Size::from((600, 450))),
        "and anchors the restore size to the user's final choice"
    );
}

#[test]
fn client_dead_mid_resize_stops_cascade_and_cleans_up() {
    let mut f = Fixture::with_config(config_resize_binding());
    let out = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let gap = f.state().config.snap_gap as i32;

    let id = f.add_client();
    map_window(&mut f, id, "p", (400, 300));
    let primary = window_by_app_id(&mut f, "p").unwrap();
    f.state()
        .map_window(StageWindow::Client(primary.clone()), (400, 300), true);

    let nid =
        f.state()
            .insert_suspended_for_test(2, (800 + gap, 300), Size::from((400, 300)), "n", "N");

    let cluster = f.state().cluster_snapshot_for_resize(
        &StageWindow::Client(primary.clone()),
        xdg_toplevel::ResizeEdge::Right,
    );
    install_client_resize_grab(
        &mut f,
        &primary,
        xdg_toplevel::ResizeEdge::Right,
        pt(800.0, 450.0),
        out,
        cluster,
    );

    motion(&mut f, pt(900.0, 450.0));
    let n = f.state().find_suspended(nid).unwrap();
    let after_first = f
        .state()
        .stage
        .position_of_i32(&StageWindow::Suspended(n.clone()))
        .unwrap();
    assert_eq!(
        after_first,
        Point::from((900 + gap, 300)),
        "precondition: the live cascade shifted the neighbor"
    );

    f.kill_client(id);
    f.pump(3);

    motion(&mut f, pt(1000.0, 450.0));
    let after_death = f
        .state()
        .stage
        .position_of_i32(&StageWindow::Suspended(n.clone()))
        .unwrap();
    assert_eq!(
        after_death, after_first,
        "a dead primary stops the cascade — the neighbor no longer moves"
    );

    release(&mut f);
    assert!(
        !f.state().seat.get_pointer().unwrap().is_grabbed(),
        "release cleans up the pass-through grab"
    );

    f.state().dismiss_suspended(nid);
}

fn drag_beside_a_filled_neighbour(
    f: &mut Fixture,
) -> (
    super::client::ClientId,
    WlClientSurface,
    WlClientSurface,
    Window,
) {
    let out = f.add_output(1, (1920, 1080));
    let gap = f.state().config.snap_gap as i32;
    let id = f.add_client();
    let p_surface = map_window(f, id, "p", (400, 300));
    let p = window_by_app_id(f, "p").unwrap();
    f.state()
        .map_window(StageWindow::Client(p.clone()), (400, 300), true);
    let n_surface = map_window(f, id, "n", (300, 300));
    let n = window_by_app_id(f, "n").unwrap();
    f.state()
        .map_window(StageWindow::Client(n.clone()), (800 + gap, 300), true);
    park_view(f, pt(0.0, 0.0), 1.0);
    f.state().fill_window(&n);
    f.double_roundtrip(id);
    adopt_last_configure(f, id, &n_surface);
    tick_until_settled(f);
    assert!(f.state().stage.is_fill(&n), "precondition: filled");

    let edge = xdg_toplevel::ResizeEdge::Right;
    let cluster = f
        .state()
        .cluster_snapshot_for_resize(&StageWindow::Client(p.clone()), edge);
    install_client_resize_grab(f, &p, edge, pt(800.0, 450.0), out, cluster);
    (id, p_surface, n_surface, n)
}

fn waver_out_to_920(
    f: &mut Fixture,
    id: super::client::ClientId,
    p_surface: &WlClientSurface,
    n: &Window,
) -> Point<i32, Logical> {
    let start = window_position(f, n);
    for x in [850.0, 900.0, 880.0, 920.0] {
        motion(f, pt(x, 450.0));
    }
    release(f);
    f.double_roundtrip(id);
    adopt_last_configure(f, id, p_surface);
    let moved = window_position(f, n) - start;
    assert_eq!(moved, Point::from((120, 0)), "precondition: n followed");
    moved
}

#[test]
fn a_filled_neighbour_pushed_by_a_wavering_drag_stays_filled_where_it_landed() {
    let mut f = Fixture::new();
    let (id, p_surface, _, n) = drag_beside_a_filled_neighbour(&mut f);
    let filled = FillRecord::of(&mut f, &n).unwrap();

    let moved = waver_out_to_920(&mut f, id, &p_surface, &n);

    assert_eq!(FillRecord::of(&mut f, &n), Some(filled.moved_by(moved)));
}

#[test]
fn a_filled_neighbour_pushed_by_a_wavering_drag_unfills_where_the_push_left_it() {
    let mut f = Fixture::new();
    let (id, p_surface, n_surface, n) = drag_beside_a_filled_neighbour(&mut f);
    let filled = FillRecord::of(&mut f, &n).unwrap();
    let moved = waver_out_to_920(&mut f, id, &p_surface, &n);

    f.state().toggle_fill_window(&n);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &n_surface);

    let at = window_position(&mut f, &n);
    assert_eq!(
        (CanvasLoc::from((at.x, at.y)), n.geometry().size),
        (filled.pre_fill_position + moved, filled.pre_fill_size)
    );
}

fn fitted_client(
    f: &mut Fixture,
) -> (
    super::client::ClientId,
    WlClientSurface,
    Window,
    Point<f64, Logical>,
) {
    f.skip_baseline_check();
    origin_view(f);
    let id = f.add_client();
    let csurface = map_window(f, id, "c", (400, 300));
    let window = window_by_app_id(f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);
    let grab_at = fit_and_frame(f, &window, id);
    assert!(
        client_sees_maximized(f, id, &csurface),
        "precondition: the fit told the client it is maximized"
    );
    (id, csurface, window, grab_at)
}

#[test]
fn pointer_resize_of_a_fitted_window_clears_the_client_maximized_state() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let (id, csurface, window, grab_at) = fitted_client(&mut f);

    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    assert!(
        f.state().start_compositor_resize_with_edge(
            &pointer, &window, grab_at, BTN_LEFT, serial, None, false,
        ),
        "the pointer resize grab was installed"
    );
    motion(&mut f, grab_at + pt(100.0, 0.0));
    f.double_roundtrip(id);

    assert!(
        !client_sees_maximized(&mut f, id, &csurface),
        "the pointer resize told the client it is no longer maximized"
    );
    release(&mut f);
}

#[test]
fn client_resize_request_on_a_fitted_window_clears_the_client_maximized_state() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let (id, csurface, window, grab_at) = fitted_client(&mut f);
    let ssurface = server_surface(&window);

    let pointer = f.state().seat.get_pointer().unwrap();
    let focus = Some((FocusTarget(ssurface.clone()), Point::from((0.0, 0.0))));
    pointer.motion(
        f.state(),
        focus,
        &MotionEvent {
            location: grab_at,
            serial: SERIAL_COUNTER.next_serial(),
            time: InputTime::from_millis(0),
        },
    );
    pointer.button(
        f.state(),
        &ButtonEvent {
            button: BTN_LEFT,
            state: ButtonState::Pressed,
            serial: SERIAL_COUNTER.next_serial(),
            time: InputTime::from_millis(0),
        },
    );

    f.client(id).window(&csurface).resize(
        wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge::Right,
        1,
    );
    f.double_roundtrip(id);
    assert!(
        matches!(resize_state(&ssurface), ResizeState::Resizing { .. }),
        "precondition: the request installed the compositor's resize grab"
    );

    motion(&mut f, grab_at + pt(100.0, 0.0));
    f.double_roundtrip(id);

    assert!(
        !client_sees_maximized(&mut f, id, &csurface),
        "the client's own resize request told it it is no longer maximized"
    );
    release(&mut f);
}

fn press_on(f: &mut Fixture, surface: &WlSurface, at: Point<f64, Logical>) {
    let pointer = f.state().seat.get_pointer().unwrap();
    let focus = Some((FocusTarget(surface.clone()), Point::from((0.0, 0.0))));
    pointer.motion(
        f.state(),
        focus,
        &MotionEvent {
            location: at,
            serial: SERIAL_COUNTER.next_serial(),
            time: InputTime::from_millis(0),
        },
    );
    pointer.button(
        f.state(),
        &ButtonEvent {
            button: BTN_LEFT,
            state: ButtonState::Pressed,
            serial: SERIAL_COUNTER.next_serial(),
            time: InputTime::from_millis(0),
        },
    );
}

#[test]
fn a_repeated_resize_request_leaves_the_running_resize_alone() {
    let mut f = Fixture::with_config(config_resize_binding());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    let csurface = map_window(&mut f, id, "c", (400, 300));
    let window = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);
    let ssurface = server_surface(&window);
    press_on(&mut f, &ssurface, pt(400.0, 300.0));
    let top_left = wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge::TopLeft;
    f.client(id).window(&csurface).resize(top_left, 1);
    f.double_roundtrip(id);
    assert!(
        matches!(resize_state(&ssurface), ResizeState::Resizing { .. }),
        "precondition: the request installed the compositor's resize grab"
    );

    for (step, (drag_to, expected)) in [
        (pt(300.0, 250.0), Point::from((300, 250))),
        (pt(250.0, 200.0), Point::from((250, 200))),
        (pt(200.0, 150.0), Point::from((200, 150))),
    ]
    .into_iter()
    .enumerate()
    {
        if step == 1 {
            f.client(id).window(&csurface).resize(top_left, 1);
            f.double_roundtrip(id);
            assert!(
                matches!(resize_state(&ssurface), ResizeState::Resizing { .. }),
                "the repeated request must leave the resize running"
            );
        }
        motion(&mut f, drag_to);
        f.double_roundtrip(id);
        adopt_last_configure(&mut f, id, &csurface);
        let pos = f
            .state()
            .stage
            .position_of_i32(&StageWindow::Client(window.clone()))
            .unwrap();
        assert_eq!(
            (
                pos,
                pos + Point::from((window.geometry().size.w, window.geometry().size.h))
            ),
            (expected, Point::from((800, 600))),
            "step {step}: the dragged corner follows the pointer and the opposite one stays at (800, 600)"
        );
    }

    release(&mut f);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &csurface);
    assert_eq!(
        f.state()
            .stage
            .position_of_i32(&StageWindow::Client(window.clone())),
        Some(Point::from((200, 150))),
        "the release leaves the window where a single request's drag does"
    );
}

#[test]
fn a_repeated_move_request_moves_the_window_by_the_pointer_once() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    let csurface = map_window(&mut f, id, "c", (400, 300));
    let window = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);
    let ssurface = server_surface(&window);
    let moving = |f: &mut Fixture| {
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .with_grab(|_, g| g.is::<crate::grabs::MoveGrab>())
            .unwrap_or(false)
    };

    press_on(&mut f, &ssurface, pt(500.0, 400.0));
    f.client(id).window(&csurface).move_(1);
    f.double_roundtrip(id);
    assert!(moving(&mut f), "precondition: the request started a move");
    motion(&mut f, pt(550.0, 430.0));

    f.client(id).window(&csurface).move_(1);
    f.double_roundtrip(id);
    assert!(
        moving(&mut f),
        "the repeated request must leave the move running"
    );
    motion(&mut f, pt(600.0, 460.0));
    release(&mut f);

    assert_eq!(
        f.state()
            .stage
            .position_of_i32(&StageWindow::Client(window.clone())),
        Some(Point::from((500, 360))),
        "the window moves by the pointer's travel, once"
    );
}

#[test]
fn a_resize_that_cannot_start_touches_nothing() {
    let mut f = Fixture::new();
    let id = f.add_client();
    map_window(&mut f, id, "c", (400, 300));
    let window = window_by_app_id(&mut f, "c").expect("mapped with no output attached");
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);
    let ssurface = server_surface(&window);
    f.state().stage.set_fit(&window, Size::from((400, 300)));

    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    assert!(
        !f.state().start_compositor_resize_with_edge(
            &pointer,
            &window,
            pt(700.0, 450.0),
            BTN_LEFT,
            serial,
            None,
            false,
        ),
        "with no output there is nothing to anchor a resize against"
    );

    assert!(
        f.state().stage.is_fit(&window),
        "the fit state survives a resize that never started"
    );
    assert!(
        with_states(&ssurface, |states| states
            .data_map
            .get::<RefCell<ResizeState>>()
            .is_none_or(|cell| matches!(*cell.borrow(), ResizeState::Idle))),
        "no ResizeState was seeded"
    );
    assert!(
        !window
            .toplevel()
            .unwrap()
            .with_pending_state(|s| s.states.contains(xdg_toplevel::State::Resizing)),
        "the client was never told it is resizing"
    );
    assert!(
        !f.state().cursor.grab_cursor,
        "the cursor was not handed to a resize that never started"
    );
    assert!(
        !f.state().seat.get_pointer().unwrap().is_grabbed(),
        "no grab was installed"
    );
}

#[test]
fn a_move_of_a_dismissed_stand_in_reports_failure() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
    let element = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    f.state().dismiss_suspended(sid);

    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    let at = pt(600.0, 450.0);
    assert!(
        !f.state()
            .start_move(&pointer, &element, at, BTN_LEFT, serial, false),
        "there is nothing on the stage to move"
    );
    assert!(
        !f.state().seat.get_pointer().unwrap().is_grabbed(),
        "no grab was installed"
    );
    assert!(f.state().interactive_move.is_empty(), "nothing was armed");
}

fn press_over(f: &mut Fixture, window: &Window, loc: Point<f64, Logical>) {
    let ssurface = server_surface(window);
    let pointer = f.state().seat.get_pointer().unwrap();
    let focus = Some((FocusTarget(ssurface), Point::from((0.0, 0.0))));
    pointer.motion(
        f.state(),
        focus,
        &MotionEvent {
            location: loc,
            serial: SERIAL_COUNTER.next_serial(),
            time: InputTime::from_millis(0),
        },
    );
    pointer.button(
        f.state(),
        &ButtonEvent {
            button: BTN_LEFT,
            state: ButtonState::Pressed,
            serial: SERIAL_COUNTER.next_serial(),
            time: InputTime::from_millis(0),
        },
    );
}

fn config_pinned() -> Config {
    config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]
"#,
    )
}

#[test]
fn pointer_resize_entry_establishes_the_whole_resize_invariant() {
    for seed in [seed_fit, seed_fill] {
        let mut f = Fixture::new();
        f.add_output(1, (1920, 1080));
        origin_view(&mut f);
        let id = f.add_client();
        map_window(&mut f, id, "c", (400, 300));
        let window = window_by_app_id(&mut f, "c").unwrap();
        f.state()
            .map_window(StageWindow::Client(window.clone()), (400, 300), true);
        seed(&mut f, &window);

        let pointer = f.state().seat.get_pointer().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        assert!(f.state().start_compositor_resize_with_edge(
            &pointer,
            &window,
            pt(790.0, 450.0),
            BTN_LEFT,
            serial,
            Some(xdg_toplevel::ResizeEdge::Right),
            false,
        ));

        assert_resize_entered(
            &mut f,
            &window,
            xdg_toplevel::ResizeEdge::Right,
            Size::from((400, 300)),
            None,
        );
        release(&mut f);
    }

    for seed in [seed_fit, seed_fill] {
        let mut f = Fixture::with_config(config_pinned());
        f.add_output(1, (1920, 1080));
        origin_view(&mut f);
        let id = f.add_client();
        map_window(&mut f, id, "pin", (400, 300));
        let window = window_by_app_id(&mut f, "pin").unwrap();
        let site = f.state().stage.pin_of(&window).unwrap().screen_pos;
        seed(&mut f, &window);

        let pointer = f.state().seat.get_pointer().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        assert!(f.state().start_compositor_resize_with_edge(
            &pointer,
            &window,
            pt(site.x as f64 + 390.0, site.y as f64 + 150.0),
            BTN_LEFT,
            serial,
            Some(xdg_toplevel::ResizeEdge::Right),
            false,
        ));

        assert_resize_entered(
            &mut f,
            &window,
            xdg_toplevel::ResizeEdge::Right,
            Size::from((400, 300)),
            Some(site),
        );
        release(&mut f);
    }
}

#[test]
fn client_resize_request_establishes_the_whole_resize_invariant() {
    for seed in [seed_fit, seed_fill] {
        let mut f = Fixture::new();
        f.add_output(1, (1920, 1080));
        origin_view(&mut f);
        let id = f.add_client();
        let csurface = map_window(&mut f, id, "c", (400, 300));
        let window = window_by_app_id(&mut f, "c").unwrap();
        f.state()
            .map_window(StageWindow::Client(window.clone()), (400, 300), true);
        seed(&mut f, &window);

        press_over(&mut f, &window, pt(790.0, 450.0));
        f.client(id).window(&csurface).resize(
            wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge::Right,
            1,
        );
        f.double_roundtrip(id);

        assert_resize_entered(
            &mut f,
            &window,
            xdg_toplevel::ResizeEdge::Right,
            Size::from((400, 300)),
            None,
        );
        release(&mut f);
    }

    for seed in [seed_fit, seed_fill] {
        let mut f = Fixture::with_config(config_pinned());
        f.add_output(1, (1920, 1080));
        origin_view(&mut f);
        let id = f.add_client();
        let csurface = map_window(&mut f, id, "pin", (400, 300));
        let window = window_by_app_id(&mut f, "pin").unwrap();
        let site = f.state().stage.pin_of(&window).unwrap().screen_pos;
        seed(&mut f, &window);

        press_over(
            &mut f,
            &window,
            pt(site.x as f64 + 390.0, site.y as f64 + 150.0),
        );
        f.client(id).window(&csurface).resize(
            wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge::Right,
            1,
        );
        f.double_roundtrip(id);

        assert_resize_entered(
            &mut f,
            &window,
            xdg_toplevel::ResizeEdge::Right,
            Size::from((400, 300)),
            Some(site),
        );
        release(&mut f);
    }
}

fn panned_and_zoomed_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.zoom = 2.0;
        os.camera = Point::from((300.0, 200.0));
    });
}

#[test]
fn a_client_requested_resize_measures_the_drag_through_the_camera_and_zoom() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let csurface = map_window(&mut f, id, "c", (400, 300));
    let window = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 300), true);
    panned_and_zoomed_view(&mut f);

    let press = to_canvas(&mut f, pt(210.0, 210.0));
    let drag = to_canvas(&mut f, pt(150.0, 170.0));
    press_over(&mut f, &window, press);
    f.client(id).window(&csurface).resize(
        wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge::TopLeft,
        1,
    );
    f.double_roundtrip(id);
    motion(&mut f, drag);
    f.double_roundtrip(id);

    let configured = f
        .client(id)
        .window(&csurface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    assert_eq!(configured, (430, 320));

    adopt_last_configure(&mut f, id, &csurface);
    assert_eq!(
        f.state()
            .stage
            .position_of_i32(&StageWindow::Client(window.clone())),
        Some(Point::from((370, 280))),
    );
    release(&mut f);
}

#[test]
fn a_client_requested_resize_of_a_pin_measures_the_drag_in_screen_pixels() {
    let mut f = Fixture::with_config(config_pinned());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let csurface = map_window(&mut f, id, "pin", (400, 300));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&window).unwrap().screen_pos;
    panned_and_zoomed_view(&mut f);

    let corner = pt(site.x as f64 + 5.0, site.y as f64 + 5.0);
    let press = to_canvas(&mut f, corner);
    let drag = to_canvas(&mut f, corner - pt(30.0, 20.0));
    press_over(&mut f, &window, press);
    f.client(id).window(&csurface).resize(
        wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge::TopLeft,
        1,
    );
    f.double_roundtrip(id);
    motion(&mut f, drag);
    f.double_roundtrip(id);

    let configured = f
        .client(id)
        .window(&csurface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    assert_eq!(configured, (430, 320));

    adopt_last_configure(&mut f, id, &csurface);
    assert_eq!(
        f.state().stage.pin_of(&window).unwrap().screen_pos,
        site - Point::from((30, 20)),
    );
    release(&mut f);
}
