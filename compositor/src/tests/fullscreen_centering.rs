use std::time::{Duration, Instant};

use smithay::desktop::Window;
use smithay::output::Output;
use smithay::utils::{Point, Rectangle};

use super::client::ClientId;
use super::input_backend::{FakeDevice, pointer_to};
use super::{
    Fixture, PositionOfI32, adopt_last_configure, map_window, tick_until_settled, window_by_app_id,
};

const TICK: Duration = Duration::from_millis(16);

fn fullscreen_window(
    f: &mut Fixture,
    map_size: (u16, u16),
) -> (
    ClientId,
    wayland_client::protocol::wl_surface::WlSurface,
    Output,
    Window,
) {
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(f, id, "fs", map_size);
    let window = window_by_app_id(f, "fs").unwrap();
    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    (id, surface, output, window)
}

fn ack_fullscreen_at(
    f: &mut Fixture,
    id: ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    size: (u16, u16),
) {
    f.double_roundtrip(id);
    let window = f.client(id).window(surface);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
}

fn commit_at(
    f: &mut Fixture,
    id: ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    size: (u16, u16),
) {
    let window = f.client(id).window(surface);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(id);
}

#[test]
fn a_smaller_fullscreen_commit_is_centred_and_still_reads_as_covering_the_output() {
    let mut f = Fixture::new();
    let (id, surface, output, window) = fullscreen_window(&mut f, (700, 500));
    let camera = f.state().camera().to_i32_round();

    ack_fullscreen_at(&mut f, id, &surface, (800, 600));
    tick_until_settled(&mut f);

    let position = f.state().stage.position_of_i32(&window).expect("staged");
    assert_eq!(
        position - camera,
        Point::from((560, 240)),
        "an 800x600 answer on a 1920x1080 output sits half the shortfall in on each axis"
    );
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "the cull gate must still read the output as covered once the window is centred"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_pointer_at_the_output_centre_hits_the_centred_window_and_the_band_hits_nothing() {
    let mut f = Fixture::new();
    let (id, surface, output, window) = fullscreen_window(&mut f, (700, 500));
    let camera = f.state().camera();

    ack_fullscreen_at(&mut f, id, &surface, (800, 600));

    let viewport = crate::state::output_logical_size(&output).to_f64();
    let centre = Point::from((camera.x + viewport.w / 2.0, camera.y + viewport.h / 2.0));
    let hit = f.state().element_under(centre).map(|(w, _)| w.clone());
    assert_eq!(
        hit,
        Some(window.clone()),
        "the output's visual centre hits the centred window"
    );

    let band = Point::from((camera.x + 5.0, camera.y + 5.0));
    assert!(
        f.state().element_under(band).is_none(),
        "the black band the centring left uncovered hits no window"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_compliant_fullscreen_commit_keeps_the_plain_park_with_a_zero_offset() {
    let mut f = Fixture::new();
    let (id, surface, output, window) = fullscreen_window(&mut f, (800, 600));
    let camera = f.state().camera().to_i32_round();

    adopt_last_configure(&mut f, id, &surface);

    let position = f.state().stage.position_of_i32(&window).expect("staged");
    assert_eq!(
        position, camera,
        "a client that takes the offered size stays parked, not centred"
    );
    assert_eq!(
        f.state()
            .stage
            .fullscreen_on(&output.name())
            .unwrap()
            .centre_offset,
        Point::default(),
        "no offset is recorded for a client that took the offered size"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn an_unacked_fullscreen_commit_does_not_centre_the_window() {
    let mut f = Fixture::new();
    let (id, surface, output, window) = fullscreen_window(&mut f, (700, 500));
    let camera = f.state().camera().to_i32_round();

    f.double_roundtrip(id);
    commit_at(&mut f, id, &surface, (800, 600));

    assert_eq!(
        window.geometry().size,
        smithay::utils::Size::from((800, 600)),
        "precondition: the commit actually landed a new size"
    );
    let position = f.state().stage.position_of_i32(&window).expect("staged");
    assert_eq!(
        position, camera,
        "an unacked commit must not move the window off the park"
    );
    assert_eq!(
        f.state()
            .stage
            .fullscreen_on(&output.name())
            .unwrap()
            .centre_offset,
        Point::default(),
        "no offset is recorded while the fullscreen configure is unacked"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_fixed_size_client_that_re_commits_its_own_size_is_still_centred() {
    let mut f = Fixture::new();
    let (id, surface, output, window) = fullscreen_window(&mut f, (800, 600));
    let camera = f.state().camera().to_i32_round();

    ack_fullscreen_at(&mut f, id, &surface, (800, 600));

    let position = f.state().stage.position_of_i32(&window).expect("staged");
    assert_eq!(
        position - camera,
        Point::from((560, 240)),
        "a client that answers with the size it already had is centred like any other"
    );
    assert_eq!(
        f.state()
            .stage
            .fullscreen_on(&output.name())
            .unwrap()
            .centre_offset,
        Point::from((560, 240)),
        "and the move is recorded, without which the cull gate loses the output"
    );

    let base = Instant::now();
    for step in 0..200 {
        f.state()
            .tick_window_animations_at(TICK, base + TICK * step);
    }
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "the cull gate reads a centred fixed-size client as covering its output"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn centring_a_locked_game_carries_the_cursor_and_keeps_its_lock() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    let position = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        position + Point::from((20.0, 20.0)),
    );
    f.roundtrip(id);
    let _lock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active(),
        "precondition: the lock must arm, or this scenario tests nothing"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    f.client(id).state.pointer_positions.clear();
    let before = f.state().seat.get_pointer().unwrap().current_location();

    ack_fullscreen_at(&mut f, id, &surface, (400, 300));

    let centred = centred_rect(&mut f, &window);
    assert!(
        !centred.contains(before),
        "precondition: the frozen cursor must start outside the centred rect \
         (cursor {before:?}, rect {centred:?})"
    );
    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    assert!(
        centred.contains(cursor),
        "the frozen cursor is carried along with the picture it is locked to \
         (cursor {cursor:?}, rect {centred:?})"
    );
    assert!(
        f.state().pointer_constraint_locked(),
        "so the re-seat finds an unchanged focus and the lock survives it"
    );
    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "and the locked client is handed no absolute jump"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn centring_a_game_locked_over_a_subsurface_carries_the_cursor() {
    use smithay::reexports::wayland_server::Resource as _;
    use wayland_client::Proxy as _;

    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let sub_surf = f.client(id).create_subsurface(&surface, (0, 0), (100, 100));
    f.double_roundtrip(id);

    let position = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        position + Point::from((20.0, 20.0)),
    );
    f.roundtrip(id);
    let focus = f.state().seat.get_pointer().unwrap().current_focus();
    assert_eq!(
        focus.map(|focus| focus.0.id().protocol_id()),
        Some(sub_surf.id().protocol_id()),
        "precondition: the cursor must be over the subsurface"
    );
    let _lock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_locked(),
        "precondition: the lock must arm, or this scenario tests nothing"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    let before = f.state().seat.get_pointer().unwrap().current_location();

    ack_fullscreen_at(&mut f, id, &surface, (400, 300));

    let centred = centred_rect(&mut f, &window);
    assert!(
        !centred.contains(before),
        "precondition: the frozen cursor must start outside the centred rect \
         (cursor {before:?}, rect {centred:?})"
    );
    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    assert!(
        centred.contains(cursor),
        "the frozen cursor is carried along with the picture it is locked to \
         (cursor {cursor:?}, rect {centred:?})"
    );
    assert!(
        f.state().pointer_constraint_locked(),
        "so the re-seat finds an unchanged focus and the lock survives it"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn centring_a_confined_game_carries_the_cursor_and_keeps_its_confine() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    let position = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        position + Point::from((20.0, 20.0)),
    );
    f.roundtrip(id);
    let _confine = f.client(id).confine_pointer(&surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active(),
        "precondition: the confine must arm, or this scenario tests nothing"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    f.client(id).state.pointer_positions.clear();
    let before = f.state().seat.get_pointer().unwrap().current_location();

    ack_fullscreen_at(&mut f, id, &surface, (400, 300));
    f.double_roundtrip(id);

    let centred = centred_rect(&mut f, &window);
    assert!(
        !centred.contains(before),
        "precondition: the cursor must start outside the centred rect \
         (cursor {before:?}, rect {centred:?})"
    );
    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    assert!(
        centred.contains(cursor),
        "the confined cursor is carried into the window its region moved with \
         (cursor {cursor:?}, rect {centred:?})"
    );
    assert!(
        f.state().pointer_constraint_active(),
        "so the confine survives the re-seat"
    );
    let local = *f
        .client(id)
        .state
        .pointer_positions
        .last()
        .expect("a confined cursor really moved, so the client is told where to");
    assert!(
        (0.0..centred.size.w).contains(&local.0) && (0.0..centred.size.h).contains(&local.1),
        "and it is told a position on the window it committed, not the one it left \
         ({local:?} outside {:?})",
        centred.size
    );

    f.state().exit_fullscreen_on(&output);
}

const CURSOR_LOCAL: Point<f64, smithay::utils::Logical> = Point::new(200.0, 150.0);

#[test]
fn centring_a_gently_shrinking_game_holds_the_locked_cursor_on_the_same_point() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    let parked = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    pointer_to(&mut f, &FakeDevice::mouse(), parked + CURSOR_LOCAL);
    f.roundtrip(id);
    let _lock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active(),
        "precondition: the lock must arm, or this scenario tests nothing"
    );

    ack_fullscreen_at(&mut f, id, &surface, (700, 500));

    let centred = centred_rect(&mut f, &window);
    assert!(
        CURSOR_LOCAL.x < centred.size.w - 1.0 && CURSOR_LOCAL.y < centred.size.h - 1.0,
        "precondition: the carried cursor must land clear of the clamp's far \
         edge, or this asserts the same tautology the scenarios above do \
         ({CURSOR_LOCAL:?} against {:?})",
        centred.size
    );
    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    assert_eq!(
        cursor - centred.loc,
        CURSOR_LOCAL,
        "the frozen cursor holds the point on the window it was locked over"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn centring_a_gently_shrinking_game_tells_a_confined_client_the_same_point() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    let parked = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    pointer_to(&mut f, &FakeDevice::mouse(), parked + CURSOR_LOCAL);
    f.roundtrip(id);
    let _confine = f.client(id).confine_pointer(&surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active(),
        "precondition: the confine must arm, or this scenario tests nothing"
    );
    f.client(id).state.pointer_positions.clear();

    ack_fullscreen_at(&mut f, id, &surface, (700, 500));
    f.double_roundtrip(id);

    let local = *f
        .client(id)
        .state
        .pointer_positions
        .last()
        .expect("a confined cursor really moved, so the client is told where to");
    assert_eq!(
        local,
        (CURSOR_LOCAL.x, CURSOR_LOCAL.y),
        "the client is told the point its cursor was already on, not the corner \
         a dropped carry would leave the clamp to pick"
    );

    f.state().exit_fullscreen_on(&output);
}

fn centred_rect(f: &mut Fixture, window: &Window) -> Rectangle<f64, smithay::utils::Logical> {
    let origin = f.state().stage.position_of_i32(window).unwrap().to_f64();
    let size = window.geometry().size;
    Rectangle::new(origin, (size.w as f64, size.h as f64).into())
}

#[test]
fn a_second_smaller_commit_re_centres_rather_than_stacking_offsets() {
    let mut f = Fixture::new();
    let (id, surface, output, window) = fullscreen_window(&mut f, (700, 500));
    let camera = f.state().camera().to_i32_round();

    ack_fullscreen_at(&mut f, id, &surface, (800, 600));
    tick_until_settled(&mut f);
    commit_at(&mut f, id, &surface, (1000, 700));

    let position = f.state().stage.position_of_i32(&window).expect("staged");
    assert_eq!(
        position - camera,
        Point::from((460, 190)),
        "the second answer is centred from the park, not from where the first left it"
    );
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "and the cull gate survives a re-centre"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn exiting_fullscreen_from_a_centred_window_restores_the_pre_fullscreen_position() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (600, 400));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let pre = f.state().stage.position_of_i32(&window).expect("staged");

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    ack_fullscreen_at(&mut f, id, &surface, (650, 450));

    assert_ne!(
        f.state()
            .stage
            .fullscreen_on(&output.name())
            .unwrap()
            .centre_offset,
        Point::default(),
        "the scenario needs a real centring offset to prove the exit undoes it"
    );

    f.state().exit_fullscreen_on(&output);
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(pre),
        "exit restores the exact pre-fullscreen position, not the centred one"
    );
}

#[test]
fn an_oversized_fullscreen_commit_yields_a_zero_offset() {
    let mut f = Fixture::new();
    let (id, surface, output, window) = fullscreen_window(&mut f, (400, 300));
    let camera = f.state().camera().to_i32_round();

    ack_fullscreen_at(&mut f, id, &surface, (2200, 1300));

    let position = f.state().stage.position_of_i32(&window).expect("staged");
    assert_eq!(
        position, camera,
        "a commit bigger than the output is not offset at all"
    );
    assert_eq!(
        f.state()
            .stage
            .fullscreen_on(&output.name())
            .unwrap()
            .centre_offset,
        Point::default(),
        "an over-sized commit clamps to a zero offset, not a negative one"
    );

    f.state().exit_fullscreen_on(&output);
}
