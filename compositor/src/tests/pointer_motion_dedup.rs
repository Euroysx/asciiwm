use smithay::utils::Point;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1;

use asciiwm::canvas::{ScreenPos, screen_to_canvas};
use asciiwm::config::BTN_LEFT;

use crate::state::StageWindow;

use super::input_backend::{FakeDevice, pointer_to, pointer_to_screen, press, release};
use super::{
    Fixture, PositionOfI32, assert_click_grab, canvas_loc, map_top_layer, map_window,
    pointer_focus, server_surface, window_by_app_id,
};

#[test]
fn a_layer_map_and_destroy_elsewhere_sends_the_focused_window_nothing() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    let pos = Point::from((600, 400));
    f.state()
        .map_window(StageWindow::Client(window.clone()), canvas_loc(pos), false);

    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });

    let center = pos.to_f64() + Point::from((200.0, 150.0));
    pointer_to(&mut f, &device, center);
    f.roundtrip(id);
    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "the cursor must start focused on the window, or this scenario tests nothing"
    );

    let positions_before = f.client(id).state.pointer_positions.len();
    let frames_before = f.client(id).state.pointer_frames;

    let layer = map_top_layer(
        &mut f,
        id,
        "osd",
        (200, 100),
        Some(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left),
    );
    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "the layer must not cover the cursor, and mapping it must not itself \
         re-seat focus, or this scenario tests nothing"
    );

    f.client(id).layer(&layer).layer_surface.destroy();
    f.client(id).layer(&layer).surface.destroy();
    f.double_roundtrip(id);

    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "the window must still be the one focused after the teardown, or \
         this scenario tests nothing"
    );
    assert_eq!(
        f.client(id).state.pointer_positions.len(),
        positions_before,
        "the destroy's re-seat lands on the same window at the same local \
         point, so it must put nothing on the wire"
    );
    assert_eq!(
        f.client(id).state.pointer_frames,
        frames_before,
        "no motion means no frame either"
    );
}

#[test]
fn a_window_whose_origin_moved_behind_a_dying_layer_gets_the_corrected_point() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    let pos0 = Point::from((600, 400));
    f.state()
        .map_window(StageWindow::Client(window.clone()), canvas_loc(pos0), false);

    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });

    let center = pos0.to_f64() + Point::from((200.0, 150.0));
    pointer_to(&mut f, &device, center);
    f.roundtrip(id);
    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "the cursor must start over the window, or this scenario tests nothing"
    );

    let trigger = map_top_layer(
        &mut f,
        id,
        "trigger",
        (200, 100),
        Some(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left),
    );
    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "mapping the trigger layer must not itself re-seat focus, or this \
         scenario tests nothing"
    );

    let pos1 = Point::from((500, 350));
    f.state()
        .map_window(StageWindow::Client(window.clone()), canvas_loc(pos1), false);

    f.client(id).state.pointer_positions.clear();
    let frames_before = f.client(id).state.pointer_frames;

    f.client(id).layer(&trigger).layer_surface.destroy();
    f.client(id).layer(&trigger).surface.destroy();
    f.double_roundtrip(id);

    let expected_local = center - pos1.to_f64();
    assert_eq!(
        f.client(id).state.pointer_positions,
        vec![(expected_local.x, expected_local.y)],
        "the reveal must deliver exactly one motion, carrying the local \
         point measured from the window's new origin"
    );
    assert_eq!(
        f.client(id).state.pointer_frames,
        frames_before + 1,
        "...paired with exactly one frame"
    );
}

#[test]
fn a_window_and_cursor_carried_by_the_same_delta_still_gets_the_motion() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    let pos0 = Point::from((600, 400));
    f.state()
        .map_window(StageWindow::Client(window.clone()), canvas_loc(pos0), false);

    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });

    let local = Point::from((200.0, 150.0));
    let cursor0 = pos0.to_f64() + local;
    pointer_to(&mut f, &device, cursor0);
    f.roundtrip(id);
    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "the cursor must start over the window, or this scenario tests nothing"
    );

    let delta = Point::from((300, 200));
    let pos1 = (pos0.x + delta.x, pos0.y + delta.y);
    f.state()
        .map_window(StageWindow::Client(window.clone()), pos1, false);
    f.state().warp_pointer(cursor0 + delta.to_f64());

    f.client(id).state.pointer_positions.clear();
    let frames_before = f.client(id).state.pointer_frames;

    let trigger = map_top_layer(
        &mut f,
        id,
        "trigger",
        (200, 100),
        Some(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left),
    );
    f.client(id).layer(&trigger).layer_surface.destroy();
    f.client(id).layer(&trigger).surface.destroy();
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).state.pointer_positions,
        vec![(local.x, local.y)],
        "the origin moved even though the local point didn't — a guard keyed \
         only on (focus, local_point) would call this redundant and skip; \
         the shipped key includes the origin so it still delivers exactly \
         one motion, carrying the same numeric point as before"
    );
    assert_eq!(
        f.client(id).state.pointer_frames,
        frames_before + 1,
        "...paired with exactly one frame"
    );
}

#[test]
fn a_geometry_loc_change_on_an_unfocused_window_still_repicks_focus() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    map_window(&mut f, id, "b", (200, 200));
    let b = window_by_app_id(&mut f, "b").unwrap();
    f.state()
        .map_window(StageWindow::Client(b.clone()), (700, 400), false);

    let a_surface = map_window(&mut f, id, "a", (1100, 1100));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state()
        .map_window(StageWindow::Client(a.clone()), (0, 0), false);
    f.client(id)
        .window(&a_surface)
        .set_geometry(500, 500, 100, 100);
    f.client(id).window(&a_surface).commit();
    f.double_roundtrip(id);

    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });

    let center = Point::from((800.0, 500.0));
    pointer_to(&mut f, &device, center);
    f.roundtrip(id);
    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&b)),
        "the cursor must start focused on B, clear of A's shrunk footprint, \
         or this scenario tests nothing"
    );

    f.client(id).window(&a_surface).set_geometry(0, 0, 100, 100);
    f.client(id).window(&a_surface).commit();
    f.double_roundtrip(id);

    assert_eq!(
        a.geometry().loc,
        Point::from((0, 0)),
        "A's declared geometry must have actually moved, or this scenario \
         tests nothing"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&a),
        Some(Point::from((0, 0))),
        "A must still be at its original stage position — only its geometry \
         moved, or this scenario tests nothing"
    );

    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&a)),
        "A's own commit must re-pick focus onto itself even though the \
         pointer was resting on B, not A, when the commit landed — a focus \
         gate on the committing window would have skipped this re-seat"
    );
}

#[test]
fn a_confined_cursor_panned_by_warp_gets_the_corrected_point_on_the_next_pull() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let surface = map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    let pos = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let center = pos + Point::from((200.0, 150.0));
    pointer_to(&mut f, &device, center);
    f.roundtrip(id);

    let _confine = f.client(id).confine_pointer(&surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active() && !f.state().pointer_constraint_locked(),
        "the confine must activate over the window and must not read as a \
         lock, or this scenario tests nothing"
    );

    let panned = center + Point::from((40.0, 0.0));
    f.state().warp_pointer(panned);
    assert!(
        f.state().pointer_constraint_active(),
        "the warp must stay inside the confined surface and keep the \
         confine armed, or this scenario tests nothing"
    );

    f.client(id).state.pointer_positions.clear();
    let frames_before = f.client(id).state.pointer_frames;
    f.roundtrip(id);

    let expected_local = panned - pos;
    assert_eq!(
        f.client(id).state.pointer_positions,
        vec![(expected_local.x, expected_local.y)],
        "the pull after a confined pan must deliver exactly one motion \
         carrying the point the pan actually moved the cursor to"
    );
    assert_eq!(
        f.client(id).state.pointer_frames,
        frames_before + 1,
        "...paired with exactly one frame"
    );

    let trigger = map_top_layer(
        &mut f,
        id,
        "trigger",
        (200, 100),
        Some(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left),
    );
    f.client(id).layer(&trigger).layer_surface.destroy();
    f.client(id).layer(&trigger).surface.destroy();
    f.double_roundtrip(id);
    assert_eq!(
        f.client(id).state.pointer_positions,
        vec![(expected_local.x, expected_local.y)],
        "a later scene change must not repeat the motion"
    );
}

#[test]
fn a_screen_space_click_grab_clears_the_delivery_record() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let bar = map_top_layer(
        &mut f,
        id,
        "bar",
        (1920, 40),
        Some(
            zwlr_layer_surface_v1::Anchor::Bottom
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        ),
    );
    let over_bar = Point::from((960.0, 1060.0));
    pointer_to_screen(&mut f, &device, over_bar);
    f.roundtrip(id);

    let canvas_pos = screen_to_canvas(ScreenPos(over_bar), f.state().camera(), f.state().zoom()).0;
    let (focus, origin) = f
        .state()
        .pointer_focus_under_pick(over_bar, canvas_pos)
        .expect("the bar must be under the cursor, or this scenario tests nothing");
    let expected_local = canvas_pos - origin;
    assert_eq!(
        f.state().last_pointer_delivery,
        Some((focus, origin, expected_local)),
        "an ordinary motion over the bar must record what was actually \
         delivered, or the negative check below is vacuous"
    );

    press(&mut f, &device, BTN_LEFT);
    assert_click_grab(
        &mut f,
        "the press over the bar must install a ScreenSpaceClickGrab, or this \
         scenario tests nothing",
    );

    pointer_to_screen(&mut f, &device, over_bar + Point::from((30.0, 0.0)));

    assert!(
        f.state().last_pointer_delivery.is_none(),
        "a live grab must clear the delivery record: ScreenSpaceClickGrab \
         changes only the loc and keeps the focus target it started with, so \
         recording `under` here would describe a delivery the grab never made"
    );

    release(&mut f, &device, BTN_LEFT);
    f.client(id).layer(&bar).layer_surface.destroy();
    f.client(id).layer(&bar).surface.destroy();
    f.double_roundtrip(id);
}

#[test]
fn restore_fullscreen_view_leaves_the_client_seated_even_when_its_own_refresh_is_skipped() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let surface = map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (0, 0), false);

    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });

    let center = Point::from((200.0, 150.0));
    pointer_to(&mut f, &device, center);
    f.roundtrip(id);
    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "the cursor must start over the window, or this scenario tests nothing"
    );

    assert_eq!(
        f.state().camera(),
        Point::from((0.0, 0.0)),
        "the skip below depends on the parked camera landing back at exactly \
         this point, or this scenario tests nothing"
    );
    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);

    let positions_before = f.client(id).state.pointer_positions.len();
    let frames_before = f.client(id).state.pointer_frames;

    f.state().exit_fullscreen_on(&output);
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).state.pointer_positions.len(),
        positions_before,
        "the exit's own refresh must recognize the client already has the \
         correct point and skip — an unmoved cursor over a window that came \
         back exactly where it started delivers nothing new, or this \
         scenario doesn't exercise the guard this test is about"
    );
    assert_eq!(
        f.client(id).state.pointer_frames,
        frames_before,
        "...and send no frame either"
    );

    let true_origin =
        (f.state().stage.position_of_i32(&window).unwrap() - window.geometry().loc).to_f64();
    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    let expected_local = cursor - true_origin;
    assert_eq!(
        f.client(id).state.pointer_positions.last(),
        Some(&(expected_local.x, expected_local.y)),
        "even with nothing new sent, the client's last known point must \
         already be the correct one — a skip against a stale record would \
         pass the count check above but leave the client with a wrong \
         coordinate forever"
    );
    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "despite the skip, the pointer must still be seated on the window"
    );
}
