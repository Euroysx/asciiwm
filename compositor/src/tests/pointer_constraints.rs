use asciiwm::canvas::{CanvasPos, canvas_to_screen};
use smithay::backend::input::InputTime;
use smithay::utils::{Logical, Point};
use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_confined_pointer_v1::ZwpConfinedPointerV1;
use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_locked_pointer_v1::ZwpLockedPointerV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1;

use super::client::{ClientId, ConstraintEvent};
use super::input_backend::{
    FakeDevice, key_press, key_release, pointer_relative_motion, pointer_to, trackpad_scroll,
};
use super::{Fixture, PositionOfI32, TICK, config, map_top_layer, map_window, window_by_app_id};
use crate::state::{PointerOver, StageWindow};

const SHADOW: Point<i32, Logical> = Point::new(26, 23);
const GEOMETRY: (i32, i32) = (800, 600);
const GEOMETRY_U16: (u16, u16) = (GEOMETRY.0 as u16, GEOMETRY.1 as u16);

const CENTER_IN_SURFACE: (i32, i32) = (GEOMETRY.0 / 2 + SHADOW.x, GEOMETRY.1 / 2 + SHADOW.y);

fn shadowed_window(f: &mut Fixture, id: ClientId) -> (WlSurface, Point<f64, Logical>) {
    let surface = map_window(
        f,
        id,
        "game",
        (
            (GEOMETRY.0 + SHADOW.x * 2) as u16,
            (GEOMETRY.1 + SHADOW.y * 2) as u16,
        ),
    );
    f.client(id)
        .window(&surface)
        .set_geometry(SHADOW.x, SHADOW.y, GEOMETRY.0, GEOMETRY.1);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);

    let window = window_by_app_id(f, "game").unwrap();
    assert_eq!(
        window.geometry().loc,
        SHADOW,
        "the window must carry the shadow offset, or this scenario tests nothing"
    );
    let position = f.state().stage.position_of_i32(&window).unwrap();
    (surface, (position - SHADOW).to_f64())
}

fn point_at_window_center(f: &mut Fixture, id: ClientId) {
    let window = window_by_app_id(f, "game").unwrap();
    let position = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    pointer_to(
        f,
        &FakeDevice::mouse(),
        position + Point::from((GEOMETRY.0 as f64 / 2.0, GEOMETRY.1 as f64 / 2.0)),
    );
    f.roundtrip(id);
}

fn lock_pointer_over(f: &mut Fixture, id: ClientId, surface: &WlSurface) -> ZwpLockedPointerV1 {
    point_at_window_center(f, id);

    let lock = f.client(id).lock_pointer(surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active(),
        "the lock must activate with the pointer over its surface, or this \
         scenario tests nothing"
    );
    lock
}

fn confine_pointer_over(
    f: &mut Fixture,
    id: ClientId,
    surface: &WlSurface,
) -> ZwpConfinedPointerV1 {
    point_at_window_center(f, id);

    let confine = f.client(id).confine_pointer(surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active() && !f.state().pointer_constraint_locked(),
        "the confine must activate with the pointer over its surface and must \
         not read as a lock, or this scenario tests nothing"
    );
    confine
}

#[test]
fn cursor_position_hint_lands_at_the_surface_origin() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, surface_origin) = shadowed_window(&mut f, id);
    let lock = lock_pointer_over(&mut f, id, &surface);

    lock.set_cursor_position_hint(400.0, 300.0);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        surface_origin + Point::from((400.0, 300.0)),
        "a surface-local hint must be measured from the surface origin"
    );
}

#[test]
fn relocking_does_not_replay_the_hint_as_motion() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    let lock = lock_pointer_over(&mut f, id, &surface);

    lock.set_cursor_position_hint(400.0, 300.0);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);

    f.client(id).state.pointer_positions.clear();
    lock.destroy();
    let _relock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "tearing the lock down and putting it back must not deliver absolute \
         motion — the pointer is frozen and the client moved its own cursor"
    );
}

#[test]
fn a_layer_dying_elsewhere_sends_the_locked_client_nothing() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    let _lock = lock_pointer_over(&mut f, id, &surface);

    let layer_surface = map_top_layer(
        &mut f,
        id,
        "notification",
        (300, 100),
        Some(zwlr_layer_surface_v1::Anchor::Top),
    );

    f.client(id).state.pointer_positions.clear();
    f.client(id).layer(&layer_surface).layer_surface.destroy();
    f.client(id).layer(&layer_surface).surface.destroy();
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "a layer teardown elsewhere on screen must not reach a locked client"
    );
}

#[test]
fn fullscreening_a_locked_game_leaves_its_lock_untouched() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    let _lock = lock_pointer_over(&mut f, id, &surface);

    f.client(id).state.pointer_positions.clear();

    let window = window_by_app_id(&mut f, "game").unwrap();
    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);

    assert!(
        f.state().pointer_constraint_locked(),
        "the game's lock must survive the fullscreen entry"
    );
    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "fullscreening must not hand the locked client an absolute jump"
    );
}

#[test]
fn fullscreening_a_locked_game_still_relocates_its_cursor() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    f.state().set_zoom(0.5);
    let panned = f.state().camera() + Point::from((100.0, 50.0));
    f.state().set_camera(panned);
    let _lock = lock_pointer_over(&mut f, id, &surface);

    let camera_before = f.state().camera();
    let zoom_before = f.state().zoom();
    let frozen = f.state().seat.get_pointer().unwrap().current_location();
    let on_screen = canvas_to_screen(CanvasPos(frozen), camera_before, zoom_before).0;

    let window = window_by_app_id(&mut f, "game").unwrap();
    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);

    let relocated = f.state().seat.get_pointer().unwrap().current_location();
    let camera_after = f.state().camera();
    let zoom_after = f.state().zoom();
    assert_ne!(
        relocated, frozen,
        "the entry rescales the viewport, so the cursor's canvas position has \
         to move with it"
    );
    assert_eq!(
        canvas_to_screen(CanvasPos(relocated), camera_after, zoom_after).0,
        on_screen,
        "a locked cursor must come out of the entry on the screen pixel it went \
         in on"
    );
}

#[test]
fn fullscreening_a_confined_client_sends_it_the_motion() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    let _confine = confine_pointer_over(&mut f, id, &surface);

    f.client(id).state.pointer_positions.clear();

    let window = window_by_app_id(&mut f, "game").unwrap();
    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);

    assert!(
        !f.client(id).state.pointer_positions.is_empty(),
        "a confined cursor moves with the viewport, so the entry owes the \
         client the motion — nothing re-seats it afterwards"
    );
    assert!(
        f.state().pointer_constraint_active(),
        "and the confine must be back in force once the motion is out"
    );
}

#[test]
fn a_csd_client_dropping_its_shadow_on_fullscreen_is_corrected_on_its_own_commit() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    point_at_window_center(&mut f, id);

    let window = window_by_app_id(&mut f, "game").unwrap();
    assert_eq!(
        window.geometry().loc,
        SHADOW,
        "the window must still carry the shadow offset going into \
         fullscreen, or this scenario tests nothing"
    );

    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);

    let stale_delivery = f.state().last_pointer_delivery.clone();

    f.client(id)
        .window(&surface)
        .set_geometry(0, 0, GEOMETRY.0, GEOMETRY.1);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);

    assert_eq!(
        window.geometry().loc,
        Point::from((0, 0)),
        "the shadow inset must actually be gone, or this scenario tests nothing"
    );

    let true_origin =
        (f.state().stage.position_of_i32(&window).unwrap() - window.geometry().loc).to_f64();
    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    let expected_local = cursor - true_origin;

    assert_eq!(
        f.client(id).state.pointer_positions.last(),
        Some(&(expected_local.x, expected_local.y)),
        "the commit that drops the shadow must itself correct the client's \
         surface-local coordinate, without waiting for an unrelated refresh \
         to run"
    );
    assert_ne!(
        f.state().last_pointer_delivery,
        stale_delivery,
        "the correction must actually differ from the stale, pre-commit \
         delivery, or this scenario tests nothing"
    );
}

#[test]
fn a_panel_over_a_locked_cursor_takes_the_pointer() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let game_id = f.add_client();
    let panel_id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, game_id);
    let _lock = lock_pointer_over(&mut f, game_id, &surface);

    f.client(panel_id).state.pointer_positions.clear();
    let _panel = map_top_layer(&mut f, panel_id, "panel", (1920, 1080), None);
    f.double_roundtrip(game_id);
    f.double_roundtrip(panel_id);

    assert!(
        !f.state().pointer_constraint_locked(),
        "a lock must not outlive the cursor's surface being covered — the \
         cursor would freeze on a window it is no longer over"
    );
    assert!(
        !f.client(panel_id).state.pointer_positions.is_empty(),
        "the surface that took the cursor must get the motion"
    );
}

#[test]
fn a_lock_recreated_after_the_cursor_left_does_not_arm() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    let lock = lock_pointer_over(&mut f, id, &surface);

    let window = window_by_app_id(&mut f, "game").unwrap();
    let above_left = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    f.state()
        .warp_pointer(above_left - Point::from((100.0, 100.0)));
    assert!(
        !f.state().pointer_constraint_active(),
        "the warp must drop the lock it left behind, or this scenario tests \
         nothing"
    );

    lock.destroy();
    let _relock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);

    assert!(
        !f.state().pointer_constraint_active(),
        "a lock must not arm on a window the cursor has already left"
    );

    let before = f.state().seat.get_pointer().unwrap().current_location();
    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((40.0, 25.0)));
    assert_ne!(
        f.state().seat.get_pointer().unwrap().current_location(),
        before,
        "the cursor must still be free to move"
    );
}

#[test]
fn destroying_a_defunct_oneshot_lock_leaves_its_replacement_to_arm() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (surface, _) = shadowed_window(&mut f, id);
    point_at_window_center(&mut f, id);
    let defunct = f.client(id).lock_pointer_oneshot(&surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active(),
        "the lock must arm, or this scenario tests nothing"
    );
    let window = window_by_app_id(&mut f, "game").unwrap();
    let origin = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    f.state().warp_pointer(origin - Point::from((100.0, 100.0)));
    f.roundtrip(id);
    assert_eq!(
        f.client(id).state.constraint_events.last(),
        Some(&ConstraintEvent::Unlocked),
        "the lock must end, or this scenario tests nothing"
    );
    let _replacement = f.client(id).lock_pointer_oneshot(&surface);
    f.double_roundtrip(id);

    defunct.destroy();
    f.double_roundtrip(id);
    point_at_window_center(&mut f, id);
    f.double_roundtrip(id);

    assert!(f.state().pointer_constraint_active());
    assert_eq!(
        f.client(id).state.constraint_events.last(),
        Some(&ConstraintEvent::Locked),
        "the replacement must tell its client it is locked"
    );
}

#[test]
fn a_locked_pointer_neither_moves_nor_reports_absolute_motion() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    let _lock = lock_pointer_over(&mut f, id, &surface);

    let frozen = f.state().seat.get_pointer().unwrap().current_location();
    f.client(id).state.pointer_positions.clear();

    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((40.0, 25.0)));
    f.double_roundtrip(id);

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        frozen,
        "a locked pointer must not move"
    );
    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "a locked client must see relative motion only"
    );
}

#[test]
fn a_region_around_the_pointer_arms_the_lock() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    point_at_window_center(&mut f, id);

    let _lock = f.client(id).lock_pointer_with_region(
        &surface,
        &[(
            CENTER_IN_SURFACE.0 - SHADOW.x + 1,
            CENTER_IN_SURFACE.1 - SHADOW.y + 1,
            SHADOW.x * 2 - 2,
            SHADOW.y * 2 - 2,
        )],
    );
    f.double_roundtrip(id);

    assert!(
        f.state().pointer_constraint_active(),
        "a lock whose region covers the pointer must arm"
    );
}

#[test]
fn a_lock_stays_disarmed_until_the_pointer_enters_its_region() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, surface_origin) = shadowed_window(&mut f, id);
    point_at_window_center(&mut f, id);

    let region = (30, 30, SHADOW.x * 2 - 2, SHADOW.y * 2 - 2);
    let _lock = f.client(id).lock_pointer_with_region(&surface, &[region]);
    f.double_roundtrip(id);

    assert!(
        !f.state().pointer_constraint_active(),
        "a lock must not arm with the pointer outside its region"
    );

    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        surface_origin
            + Point::from((
                (region.0 + region.2 / 2) as f64,
                (region.1 + region.3 / 2) as f64,
            )),
    );
    f.double_roundtrip(id);

    assert!(
        f.state().pointer_constraint_active(),
        "the lock must arm once the pointer moves inside its region"
    );
}

#[test]
fn a_confine_with_a_region_holds_the_cursor_inside_it() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    point_at_window_center(&mut f, id);

    let region = (
        CENTER_IN_SURFACE.0 - SHADOW.x + 1,
        CENTER_IN_SURFACE.1 - SHADOW.y + 1,
        SHADOW.x * 2 - 2,
        SHADOW.y * 2 - 2,
    );
    let _confine = f
        .client(id)
        .confine_pointer_with_region(&surface, &[region]);
    f.double_roundtrip(id);

    assert!(
        f.state().pointer_constraint_active() && !f.state().pointer_constraint_locked(),
        "a confine whose region covers the pointer must arm and must not read \
         as a lock, or this scenario tests nothing"
    );

    let out_of_region = Point::from((40.0, 0.0));
    assert!(
        f64::from(CENTER_IN_SURFACE.0) + out_of_region.x > f64::from(region.0 + region.2)
            && f64::from(CENTER_IN_SURFACE.0) + out_of_region.x < f64::from(SHADOW.x + GEOMETRY.0),
        "the refused destination must land outside the region but still inside \
         the window, or this scenario tests nothing"
    );

    let start = f.state().seat.get_pointer().unwrap().current_location();
    pointer_relative_motion(&mut f, &FakeDevice::mouse(), out_of_region);
    f.double_roundtrip(id);

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        start,
        "a move out of the confine's region must be refused outright, not \
         clamped to the region's edge"
    );

    let in_region = Point::from((10.0, 10.0));
    pointer_relative_motion(&mut f, &FakeDevice::mouse(), in_region);
    f.double_roundtrip(id);

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        start + in_region,
        "a move that stays inside the region must go through untouched"
    );
}

#[test]
fn a_locked_window_with_subsurface_delivers_relative_motion_only() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, surface_origin) = shadowed_window(&mut f, id);

    let sub_surf = f
        .client(id)
        .create_subsurface(&surface, (100, 100), (400, 300));
    f.double_roundtrip(id);

    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        surface_origin + Point::from((150.0, 150.0)),
    );
    f.double_roundtrip(id);

    use smithay::reexports::wayland_server::Resource as _;
    use wayland_client::Proxy as _;
    let current_focus = f
        .state()
        .seat
        .get_pointer()
        .unwrap()
        .current_focus()
        .map(|f| f.0);
    assert_eq!(
        current_focus.as_ref().map(|s| s.id().protocol_id()),
        Some(sub_surf.id().protocol_id()),
        "pointer focus must be on the subsurface"
    );

    let _lock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);

    assert!(
        f.state().pointer_constraint_locked(),
        "a lock on the toplevel window must arm when focus is on a subsurface"
    );

    let frozen = f.state().seat.get_pointer().unwrap().current_location();
    f.client(id).state.pointer_positions.clear();

    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((20.0, 15.0)));
    f.double_roundtrip(id);

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        frozen,
        "a locked pointer must not move even when focused on a subsurface"
    );
    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "a locked subsurface client must see relative motion only, never absolute motion"
    );
    assert!(
        f.state().pointer_constraint_locked(),
        "the lock must remain active after relative motion"
    );

    _lock.set_cursor_position_hint(50.0, 50.0);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        surface_origin + Point::from((50.0, 50.0)),
        "cursor hint must update location relative to surface origin"
    );
    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "cursor position hint must not replay as absolute motion"
    );
    assert!(
        f.state().pointer_constraint_locked(),
        "the lock must survive cursor position hints"
    );

    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((10.0, 5.0)));
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "further motion must remain strictly relative"
    );
}

fn lock_over_a_subsurface(
    f: &mut Fixture,
    id: ClientId,
    surface: &WlSurface,
) -> ZwpLockedPointerV1 {
    use smithay::reexports::wayland_server::Resource as _;
    use wayland_client::Proxy as _;

    let size = (
        (GEOMETRY.0 + SHADOW.x * 2) as u16,
        (GEOMETRY.1 + SHADOW.y * 2) as u16,
    );
    let sub_surf = f.client(id).create_subsurface(surface, (0, 0), size);
    f.double_roundtrip(id);
    point_at_window_center(f, id);
    let focus = f.state().seat.get_pointer().unwrap().current_focus();
    assert_eq!(
        focus.map(|focus| focus.0.id().protocol_id()),
        Some(sub_surf.id().protocol_id()),
        "the cursor must be over the subsurface, or this scenario tests nothing"
    );

    let lock = f.client(id).lock_pointer(surface);
    f.double_roundtrip(id);
    assert_eq!(
        f.client(id).state.constraint_events.last(),
        Some(&ConstraintEvent::Locked),
        "the lock must arm over the subsurface, or this scenario tests nothing"
    );
    lock
}

#[test]
fn fullscreening_another_window_releases_a_lock_held_over_a_subsurface() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let other_id = f.add_client();
    let game_id = f.add_client();

    map_window(&mut f, other_id, "other", (400, 300));
    let (surface, _) = shadowed_window(&mut f, game_id);
    let _lock = lock_over_a_subsurface(&mut f, game_id, &surface);

    let other = window_by_app_id(&mut f, "other").unwrap();
    f.state().enter_fullscreen(&other, Some(output));
    f.double_roundtrip(game_id);
    f.double_roundtrip(other_id);

    assert_eq!(
        f.client(game_id).state.constraint_events.last(),
        Some(&ConstraintEvent::Unlocked),
        "the game must be told its lock ended once another window takes the cursor"
    );
}

#[test]
fn locking_the_session_releases_a_lock_held_over_a_subsurface() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let game_id = f.add_client();
    let locker_id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, game_id);
    let _lock = lock_over_a_subsurface(&mut f, game_id, &surface);

    f.client(locker_id).lock_session();
    f.roundtrip(locker_id);
    f.double_roundtrip(game_id);
    assert!(
        f.state().session_lock.is_locked(),
        "the session must lock, or this scenario tests nothing"
    );

    assert_eq!(
        f.client(game_id).state.constraint_events.last(),
        Some(&ConstraintEvent::Unlocked),
        "the game must be told its lock ended once the session lock takes the cursor"
    );
}

#[test]
fn panning_off_a_game_releases_a_lock_held_over_a_subsurface() {
    let mut f = Fixture::with_config(super::config(
        "[mouse.on-window]\n\"trackpad-scroll\" = \"pan-viewport\"\n",
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    let lock = lock_over_a_subsurface(&mut f, id, &surface);

    let trackpad = FakeDevice::touchpad();
    for _ in 0..80 {
        trackpad_scroll(&mut f, &trackpad);
        f.double_roundtrip(id);
    }
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .current_focus()
            .is_none(),
        "the pan must carry the cursor off the game, or this scenario tests nothing"
    );
    assert_eq!(
        f.client(id).state.constraint_events.last(),
        Some(&ConstraintEvent::Unlocked),
        "a pan that carries the cursor off the game must end its lock"
    );

    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    lock.set_cursor_position_hint(5.0, 5.0);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        cursor,
        "an ended lock's cursor hint must not move the cursor"
    );
}

const KEY_LEFTMETA: u32 = 125;
const KEY_LEFTALT: u32 = 56;

#[test]
fn a_scroll_pan_under_a_lock_sends_the_locked_client_no_motion() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    let _lock = lock_pointer_over(&mut f, id, &surface);
    key_press(&mut f, KEY_LEFTMETA);
    f.double_roundtrip(id);
    let camera = f.state().camera();
    let constraint_events = f.client(id).state.constraint_events.len();
    f.client(id).state.pointer_positions.clear();

    trackpad_scroll(&mut f, &FakeDevice::touchpad());
    f.double_roundtrip(id);

    assert_ne!(
        f.state().camera(),
        camera,
        "the scroll must pan the camera, or this scenario tests nothing"
    );
    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "a pan under a lock must not reach the locked client as motion"
    );
    assert!(
        f.state().pointer_constraint_locked(),
        "the cursor is still over the game, so its lock must hold"
    );
    assert_eq!(
        f.client(id).state.constraint_events[constraint_events..],
        [],
        "the lock must hold through the pan without a release"
    );

    key_release(&mut f, KEY_LEFTMETA);
}

fn locked_pinned_game(f: &mut Fixture, id: ClientId) -> ZwpLockedPointerV1 {
    let (surface, _) = shadowed_window(f, id);
    let window = window_by_app_id(f, "game").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (400, 200), false);
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
    });
    f.state().pin_window(&window).unwrap();
    f.double_roundtrip(id);
    let lock = lock_pointer_over(f, id, &surface);
    assert_eq!(
        f.state().pointer_over,
        PointerOver::Pinned,
        "test setup bug: the pointer must rest on the pin"
    );
    lock
}

#[test]
fn a_scroll_pan_over_a_locked_pinned_window_keeps_the_lock_and_sends_no_motion() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _lock = locked_pinned_game(&mut f, id);
    key_press(&mut f, KEY_LEFTMETA);
    f.double_roundtrip(id);
    let camera = f.state().camera();
    let constraint_events = f.client(id).state.constraint_events.len();
    f.client(id).state.pointer_positions.clear();

    trackpad_scroll(&mut f, &FakeDevice::touchpad());
    f.double_roundtrip(id);

    assert_ne!(
        f.state().camera(),
        camera,
        "the scroll must pan the camera, or this scenario tests nothing"
    );
    assert_eq!(
        f.client(id).state.pointer_positions,
        Vec::new(),
        "a pan under a lock must not reach the locked client as motion"
    );
    assert!(
        f.state().pointer_constraint_locked(),
        "the cursor is still over the pin, so its lock must hold"
    );
    assert_eq!(
        f.client(id).state.constraint_events[constraint_events..],
        [],
        "the lock must hold through the pan without a release"
    );

    key_release(&mut f, KEY_LEFTMETA);
}

#[test]
fn a_camera_flight_under_a_locked_pinned_window_keeps_the_lock() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _lock = locked_pinned_game(&mut f, id);
    let constraint_events = f.client(id).state.constraint_events.len();

    f.state()
        .with_output_state(|os| os.camera_target = Some(Point::from((600.0, 400.0))));
    for _ in 0..20 {
        f.state().tick_viewports(TICK);
    }
    f.double_roundtrip(id);

    assert!(
        f.state().camera().x > 300.0,
        "the flight must carry the camera far, or this scenario tests nothing"
    );
    assert!(
        f.state().pointer_constraint_locked(),
        "the cursor is still over the pin, so its lock must hold"
    );
    assert_eq!(
        f.client(id).state.constraint_events[constraint_events..],
        [],
        "the lock must hold through the flight without a release"
    );
}

#[test]
fn a_confine_held_over_a_subsurface_survives_crossing_onto_the_toplevel() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (surface, surface_origin) = shadowed_window(&mut f, id);
    f.client(id)
        .create_subsurface(&surface, (100, 100), (400, 300));
    f.double_roundtrip(id);
    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        surface_origin + Point::from((150.0, 150.0)),
    );
    f.double_roundtrip(id);
    let _confine = f.client(id).confine_pointer(&surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active(),
        "the confine must arm over the subsurface, or this scenario tests nothing"
    );

    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((-100.0, -100.0)));
    f.double_roundtrip(id);

    use smithay::reexports::wayland_server::Resource as _;
    use wayland_client::Proxy as _;
    let focus = f.state().seat.get_pointer().unwrap().current_focus();
    assert_eq!(
        focus.map(|focus| focus.0.id().protocol_id()),
        Some(surface.id().protocol_id()),
        "the cursor must have crossed onto the toplevel, or this scenario tests nothing"
    );
    assert_eq!(
        f.client(id).state.constraint_events,
        vec![ConstraintEvent::Confined],
        "the confine must hold across the window's own surfaces"
    );
}

#[test]
fn a_grab_released_over_a_confined_subsurface_reenters_it_at_its_own_coordinates() {
    use super::input_backend::{press, release};

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (surface, surface_origin) = shadowed_window(&mut f, id);
    f.client(id)
        .create_subsurface(&surface, (100, 100), (400, 300));
    f.double_roundtrip(id);
    let mouse = FakeDevice::mouse();
    let held_at = surface_origin + Point::from((150.0, 150.0));
    pointer_to(&mut f, &mouse, held_at);
    f.double_roundtrip(id);
    let _confine = f.client(id).confine_pointer(&surface);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_active(),
        "test setup bug: the confine must arm over the subsurface"
    );

    pointer_relative_motion(&mut f, &mouse, Point::from((-1000.0, 0.0)));
    f.double_roundtrip(id);
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        held_at,
        "test setup bug: the confine must reject a motion out of the window"
    );

    f.client(id).state.pointer_positions.clear();
    key_press(&mut f, KEY_LEFTALT);
    press(&mut f, &mouse, asciiwm::config::BTN_LEFT);
    f.double_roundtrip(id);
    release(&mut f, &mouse, asciiwm::config::BTN_LEFT);
    f.double_roundtrip(id);
    key_release(&mut f, KEY_LEFTALT);
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).state.pointer_positions.last(),
        Some(&(50.0, 50.0)),
        "the release must re-enter the subsurface at its own coordinates"
    );
}

#[test]
fn destroying_the_subsurface_under_a_locked_cursor_releases_the_lock() {
    use smithay::reexports::wayland_server::Resource as _;
    use wayland_client::Proxy as _;

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "game", (800, 600));
    let window = window_by_app_id(&mut f, "game").unwrap();
    let sub_surf = f
        .client(id)
        .create_subsurface(&surface, (700, 100), (300, 100));
    f.double_roundtrip(id);
    let position = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        position + Point::from((850.0, 150.0)),
    );
    f.double_roundtrip(id);
    let focus = f.state().seat.get_pointer().unwrap().current_focus();
    assert_eq!(
        focus.map(|focus| focus.0.id().protocol_id()),
        Some(sub_surf.id().protocol_id()),
        "the cursor must be over the overhanging subsurface, or this scenario \
         tests nothing"
    );
    let lock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);
    assert_eq!(
        f.client(id).state.constraint_events.last(),
        Some(&ConstraintEvent::Locked),
        "the lock must arm over the subsurface, or this scenario tests nothing"
    );

    sub_surf.destroy();
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .current_focus()
            .is_none(),
        "the cursor must be left over bare canvas, or this scenario tests nothing"
    );
    assert_eq!(
        f.client(id).state.constraint_events.last(),
        Some(&ConstraintEvent::Unlocked),
        "the lock must end once the cursor is off the window"
    );

    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    lock.set_cursor_position_hint(5.0, 5.0);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        cursor,
        "an ended lock's cursor hint must not move the cursor"
    );
}

#[test]
fn destroying_a_subsurface_inside_a_locked_window_keeps_the_lock() {
    use smithay::reexports::wayland_server::Resource as _;
    use wayland_client::Proxy as _;

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (surface, surface_origin) = shadowed_window(&mut f, id);
    let sub_surf = f
        .client(id)
        .create_subsurface(&surface, (100, 100), (400, 300));
    f.double_roundtrip(id);
    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        surface_origin + Point::from((150.0, 150.0)),
    );
    f.double_roundtrip(id);
    let _lock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);
    assert_eq!(
        f.client(id).state.constraint_events,
        vec![ConstraintEvent::Locked],
        "the lock must arm over the subsurface, or this scenario tests nothing"
    );

    sub_surf.destroy();
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);
    let focus = f.state().seat.get_pointer().unwrap().current_focus();
    assert_eq!(
        focus.map(|focus| focus.0.id().protocol_id()),
        Some(surface.id().protocol_id()),
        "the cursor must be left over the toplevel, or this scenario tests nothing"
    );
    assert_eq!(
        f.client(id).state.constraint_events,
        vec![ConstraintEvent::Locked],
        "the cursor never left the window, so the lock must not be released"
    );
}

#[test]
fn every_nested_lock_ends_once_the_cursor_leaves_the_window() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (surface, surface_origin) = shadowed_window(&mut f, id);
    let sub_surf = f
        .client(id)
        .create_subsurface(&surface, (100, 100), (400, 300));
    f.double_roundtrip(id);
    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        surface_origin + Point::from((150.0, 150.0)),
    );
    f.double_roundtrip(id);
    let _window_lock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);
    let _sub_lock = f.client(id).lock_pointer(&sub_surf);
    f.double_roundtrip(id);
    assert!(
        f.state().pointer_constraint_locked(),
        "the locks must arm, or this scenario tests nothing"
    );

    f.state()
        .warp_pointer(surface_origin - Point::from((100.0, 100.0)));
    f.double_roundtrip(id);
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .current_focus()
            .is_none(),
        "the cursor must be off the window, or this scenario tests nothing"
    );

    let events = &f.client(id).state.constraint_events;
    let count = |kind| events.iter().filter(|&&event| event == kind).count();
    assert_eq!(
        count(ConstraintEvent::Unlocked),
        count(ConstraintEvent::Locked),
        "every lock that armed must have ended ({events:?})"
    );
}

#[test]
fn a_held_click_over_a_detached_subsurface_keeps_the_lock() {
    use super::input_backend::{press, release};
    use smithay::reexports::wayland_server::Resource as _;
    use wayland_client::Proxy as _;

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (surface, _) = shadowed_window(&mut f, id);
    let size = (
        (GEOMETRY.0 + SHADOW.x * 2) as u16,
        (GEOMETRY.1 + SHADOW.y * 2) as u16,
    );
    let (sub_surf, role) = f
        .client(id)
        .create_subsurface_with_role(&surface, (0, 0), size);
    f.double_roundtrip(id);
    point_at_window_center(&mut f, id);
    let focus = f.state().seat.get_pointer().unwrap().current_focus();
    assert_eq!(
        focus.map(|focus| focus.0.id().protocol_id()),
        Some(sub_surf.id().protocol_id()),
        "the cursor must be over the subsurface, or this scenario tests nothing"
    );
    let _lock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);

    let mouse = FakeDevice::mouse();
    press(&mut f, &mouse, asciiwm::config::BTN_LEFT);
    f.double_roundtrip(id);
    role.destroy();
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);
    let during_click = f.client(id).state.constraint_events.clone();
    release(&mut f, &mouse, asciiwm::config::BTN_LEFT);
    f.double_roundtrip(id);

    assert_eq!(
        during_click,
        vec![ConstraintEvent::Locked],
        "the lock must hold while the click pins the cursor inside the window"
    );
}

#[test]
fn a_hint_arriving_before_the_pull_does_not_move_a_released_cursor() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (surface, _) = shadowed_window(&mut f, id);
    let lock = lock_over_a_subsurface(&mut f, id, &surface);

    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state()
        .dispatch_pointer_motion(None, cursor, serial, InputTime::from_millis(0));
    let pointer = f.state().seat.get_pointer().unwrap();
    pointer.frame(f.state());

    lock.set_cursor_position_hint(5.0, 5.0);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        cursor,
        "a hint from a lock the cursor has left must not move the cursor"
    );
}

#[test]
fn a_hint_batched_with_destroying_an_inner_subsurface_applies() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (surface, surface_origin) = shadowed_window(&mut f, id);
    let sub_surf = f
        .client(id)
        .create_subsurface(&surface, (100, 100), (400, 300));
    f.double_roundtrip(id);
    pointer_to(
        &mut f,
        &FakeDevice::mouse(),
        surface_origin + Point::from((150.0, 150.0)),
    );
    f.double_roundtrip(id);
    let lock = f.client(id).lock_pointer(&surface);
    f.double_roundtrip(id);
    assert_eq!(
        f.client(id).state.constraint_events,
        vec![ConstraintEvent::Locked],
        "the lock must arm over the subsurface, or this scenario tests nothing"
    );

    sub_surf.destroy();
    lock.set_cursor_position_hint(300.0, 200.0);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        surface_origin + Point::from((300.0, 200.0)),
        "a lock that still holds must take its hint"
    );
}

#[test]
fn a_click_racing_the_session_lock_does_not_keep_the_game_lock() {
    use super::input_backend::{press, release};

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let game_id = f.add_client();
    let locker_id = f.add_client();
    let (surface, _) = shadowed_window(&mut f, game_id);
    let lock = lock_over_a_subsurface(&mut f, game_id, &surface);

    f.client(locker_id).lock_session();
    f.client(locker_id).flush();
    f.state.server.dispatch_clients();
    assert!(
        f.state().session_lock.is_locked(),
        "the session must lock before the press, or this scenario tests nothing"
    );
    let mouse = FakeDevice::mouse();
    press(&mut f, &mouse, asciiwm::config::BTN_LEFT);
    f.double_roundtrip(game_id);

    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    lock.set_cursor_position_hint(5.0, 5.0);
    f.client(game_id).window(&surface).commit();
    f.double_roundtrip(game_id);

    assert_eq!(
        f.client(game_id).state.constraint_events.last(),
        Some(&ConstraintEvent::Unlocked),
        "the lock screen must take the game's lock even under a held click"
    );
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        cursor,
        "the game's hint must not move the lock screen's cursor"
    );
    release(&mut f, &mouse, asciiwm::config::BTN_LEFT);
}

#[test]
fn relative_motion_under_a_lock_held_over_a_subsurface_marks_no_output_dirty() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(output);
    let id = f.add_client();

    let (surface, _) = shadowed_window(&mut f, id);
    let _lock = lock_over_a_subsurface(&mut f, id, &surface);

    f.state().redraws_needed.clear();
    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((40.0, 25.0)));

    assert!(
        f.state().redraws_needed.is_empty(),
        "relative motion under a lock must not mark the outputs dirty"
    );
}

fn confine_game_at(f: &mut Fixture, id: ClientId, x: i32, y: i32) -> Point<f64, Logical> {
    let surface = map_window(f, id, "game", GEOMETRY_U16);
    let window = window_by_app_id(f, "game").unwrap();
    f.state()
        .map_window(StageWindow::Client(window), (x, y), false);
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
    });
    let _confine = confine_pointer_over(f, id, &surface);
    let center = f.state().seat.get_pointer().unwrap().current_location();
    assert_eq!(
        center,
        Point::from((f64::from(x) + 400.0, f64::from(y) + 300.0)),
        "precondition: under the identity view the pointer rests at the window centre"
    );
    assert_eq!(
        f.state().pointer_over,
        PointerOver::Canvas,
        "precondition: a pointer on a plain canvas window reads as over the canvas"
    );
    center
}

#[test]
fn a_rejected_confined_move_onto_a_pinned_window_leaves_what_the_pointer_is_over_as_it_was() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    let center = confine_game_at(
        &mut f,
        id,
        site.x - GEOMETRY.0,
        site.y + 150 - GEOMETRY.1 / 2,
    );
    let delta = Point::from((400.0 + 50.0, 0.0));
    assert!(
        f.state().pinned_element_under(center + delta).is_some(),
        "precondition: the move lands on the pinned window"
    );

    pointer_relative_motion(&mut f, &FakeDevice::mouse(), delta);

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        center,
        "sanity: the move was rejected and the cursor stayed put"
    );
    assert_eq!(
        f.state().pointer_over,
        PointerOver::Canvas,
        "the cursor is still on the confined canvas window, not the pin it was refused onto"
    );
}

#[test]
fn a_rejected_confined_move_onto_a_layer_bar_leaves_what_the_pointer_is_over_as_it_was() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_top_layer(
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

    let center = confine_game_at(&mut f, id, 500, 400);
    let delta = Point::from((0.0, 300.0 + 60.0));
    assert!(
        f.state()
            .layer_surface_under(center + delta, center + delta, &[WlrLayer::Top])
            .is_some(),
        "precondition: the move lands on the bar"
    );

    pointer_relative_motion(&mut f, &FakeDevice::mouse(), delta);

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        center,
        "sanity: the move was rejected and the cursor stayed put"
    );
    assert_eq!(
        f.state().pointer_over,
        PointerOver::Canvas,
        "the cursor is still on the confined canvas window, not the bar it was refused onto"
    );
}
