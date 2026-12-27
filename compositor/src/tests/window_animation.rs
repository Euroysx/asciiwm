use std::time::{Duration, Instant};

use smithay::utils::{Logical, Point, Rectangle, Size};

use asciiwm::config::{Action, BTN_LEFT, Direction};
use asciiwm::desktop_entry::DesktopEntryCache;
use asciiwm::stage::ElementId;

use smithay::desktop::Window;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use wayland_client::protocol::wl_surface::WlSurface as ClientSurface;

use crate::state::window_animation::AnimSpace;
use crate::state::{StageWindow, SuspendedId};

use super::client::ClientId;
use super::real::TempDir;
use super::{
    Fixture, PositionOfI32, canvas_loc, config, end_grab, map_window, motion, tick_until_settled,
    ticks_to_settle, window_by_app_id,
};

const TICK: Duration = Duration::from_millis(16);
const MAX_TICKS: usize = 600;
const PAST_HOLD: Duration = Duration::from_millis(600);

fn dist(a: Point<f64, Logical>, b: Point<f64, Logical>) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt()
}

fn reset_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.zoom = 1.0;
        os.camera_target = None;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
        os.overview_return = None;
        os.edge_pan_velocity = None;
        os.momentum.stop();
    });
    f.state().update_output_from_camera();
}

fn chrome_alpha(f: &mut Fixture, window: &Window) -> f32 {
    let id = f.state().stage.id_of(window);
    f.state().chrome_alpha_of(id, window)
}

fn element_id(f: &mut Fixture, window: &Window) -> ElementId {
    f.state()
        .stage
        .id_of(window)
        .expect("window is stage-mapped")
}

fn standin_element(f: &mut Fixture, sid: SuspendedId) -> StageWindow {
    f.state()
        .stage
        .windows()
        .find(|w| w.suspended().is_some_and(|s| s.id == sid))
        .cloned()
        .expect("the stand-in is on the stage")
}

fn standin_element_id(f: &mut Fixture, sid: SuspendedId) -> ElementId {
    let element = standin_element(f, sid);
    f.state().stage.id_of(&element).expect("and carries an id")
}

fn seed_resize_capture(f: &mut Fixture, id: ElementId) {
    let generation = f
        .state()
        .window_animations
        .generation_of(id)
        .unwrap_or_default();
    f.state().resize_captures.stash(
        id,
        crate::render::ClosePixels::empty(Rectangle::from_size(Size::from((400, 300)))),
        crate::render::BakeChrome {
            bare: true,
            corner_radius: [0.0; 4],
            ink: None,
        },
        generation,
    );
    assert_eq!(
        f.state().debug_counters()["resize_captures"],
        1,
        "the seeded capture is in the map, so the drop below has something to do"
    );
}

fn arrange_pending_relaunch(
    f: &mut Fixture,
    tmp: &TempDir,
) -> (SuspendedId, ClientId, ClientSurface) {
    std::fs::write(
        tmp.path().join("myapp.desktop"),
        "[Desktop Entry]\nType=Application\nName=myapp\nExec=myapp\n",
    )
    .unwrap();
    f.state().desktop_entry_cache = Some(DesktopEntryCache::new(vec![tmp.path().to_path_buf()]));

    let sid = f.state().insert_suspended_for_test(
        1,
        (500, 500),
        Size::from((600, 400)),
        "myapp",
        "myapp",
    );
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    let cid = f.add_client();
    let win = f.client(cid).create_window();
    let surface = win.surface.clone();
    win.set_app_id("myapp");
    win.commit();
    f.roundtrip(cid);

    f.client(cid).state.activation_token = Some(token);
    f.client(cid).activate(&surface);
    f.roundtrip(cid);

    (sid, cid, surface)
}

fn adopt_relaunched(f: &mut Fixture, tmp: &TempDir) -> (ClientId, ClientSurface) {
    let (_sid, cid, surface) = arrange_pending_relaunch(f, tmp);

    let w = f.client(cid).window(&surface);
    w.set_size(300, 200);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(cid);

    (cid, surface)
}

#[test]
fn open_entry_appears_on_first_sized_commit() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "solo", (400, 300));
    let window = window_by_app_id(&mut f, "solo").unwrap();
    let eid = element_id(&mut f, &window);

    assert_eq!(
        f.state().window_animations.len(),
        1,
        "mapping starts exactly one animation"
    );
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_none(),
        "a fresh map is an open entry, not a geometry chase"
    );

    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let size = window.geometry().size.to_f64();
    let v = f.state().animated_visual(eid, loc, size);
    assert_eq!(v.alpha, 0.0, "the open fade starts fully transparent");
    assert!(
        v.size.w < size.w && v.size.h < size.h,
        "the window scales in from below its live size"
    );

    tick_until_settled(&mut f);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the open entry pruned"
    );
}

#[test]
fn open_is_suppressed_for_an_adopted_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let (_cid, _surface) = adopt_relaunched(&mut f, &tmp);
    let adopted = window_by_app_id(&mut f, "myapp").expect("the window adopted the slot");
    let eid = element_id(&mut f, &adopted);

    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_some(),
        "an adopted window gets a geometry hold, not an open scale+fade"
    );
    let loc = f.state().stage.position_of_i32(&adopted).unwrap().to_f64();
    let size = adopted.geometry().size.to_f64();
    assert_eq!(
        f.state().animated_visual(eid, loc, size).alpha,
        1.0,
        "the adopted window renders opaque — no fade in flight"
    );
}

#[test]
fn a_second_action_mid_flight_keeps_the_visual_path_continuous() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().map_window(window.clone(), (900, 300), false);
    f.state()
        .animate_window_move_from(&window, asciiwm::canvas::CanvasLoc::from((400, 300)), None);

    let continuous_tick = |f: &mut Fixture| {
        let target = f.state().stage.position_of_i32(&window).unwrap().to_f64();
        let before = f
            .state()
            .window_animations
            .geometry_visual_rect(eid)
            .expect("geometry entry in flight")
            .loc;
        let remaining = dist(before, target);
        f.state().tick_window_animations(TICK);
        let after = f
            .state()
            .window_animations
            .geometry_visual_rect(eid)
            .map(|r| r.loc)
            .unwrap_or(target);
        assert!(
            dist(after, before) <= remaining + 1e-6,
            "the visual jumped {:.3} with only {:.3} left to the target — discontinuous",
            dist(after, before),
            remaining
        );
    };

    for _ in 0..4 {
        continuous_tick(&mut f);
    }

    f.state().map_window(window.clone(), (200, 700), false);
    f.state()
        .animate_window_move_from(&window, asciiwm::canvas::CanvasLoc::from((900, 300)), None);

    for _ in 0..MAX_TICKS {
        if !f.state().window_animations.is_active() {
            return;
        }
        continuous_tick(&mut f);
    }
    panic!("the interrupted animation never converged");
}

#[test]
fn mid_flight_map_window_retargets_without_snapping() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().map_window(window.clone(), (900, 300), false);
    f.state()
        .animate_window_move_from(&window, asciiwm::canvas::CanvasLoc::from((400, 300)), None);
    for _ in 0..3 {
        f.state().tick_window_animations(TICK);
    }
    let before = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap()
        .loc;
    assert!(
        before.x > 400.0 && before.x < 900.0,
        "mid-flight, the visual sits between start and target"
    );

    f.state().map_window(window.clone(), (100, 300), false);
    f.state().tick_window_animations(TICK);
    let after = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap()
        .loc;
    assert!(
        after.x < before.x,
        "the path bent toward the new (lower-x) target"
    );
    assert!(
        after.x > 101.0,
        "it lerped a fraction of the way, it did not snap to the target"
    );

    tick_until_settled(&mut f);
}

#[test]
fn geometry_settles_in_the_same_time_regardless_of_distance() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);

    f.state().map_window(window.clone(), (100, 300), false);
    f.state().start_window_open_animation(&window);
    let open_ticks = ticks_to_settle(&mut f);
    assert!(open_ticks > 2, "the open animation should take real time");

    let mut move_ticks = Vec::new();
    for (from, to) in [((100, 300), (120, 300)), ((100, 300), (1300, 300))] {
        f.state().map_window(window.clone(), from, false);
        tick_until_settled(&mut f);
        f.state().map_window(window.clone(), to, false);
        f.state()
            .animate_window_move_from(&window, asciiwm::canvas::CanvasLoc::from(from), None);
        assert!(
            f.state().window_animations.is_active(),
            "the move started a chase"
        );
        move_ticks.push(ticks_to_settle(&mut f));
    }

    assert_eq!(
        move_ticks[0], move_ticks[1],
        "a 20px and a 1200px move must take the same number of ticks, got {move_ticks:?}"
    );
    assert!(
        move_ticks[0].abs_diff(open_ticks) <= 2,
        "geometry ({}) and open ({open_ticks}) should settle in the same time",
        move_ticks[0],
    );
}

#[test]
fn size_request_equal_to_committed_never_holds() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let committed = window.geometry().size;
    f.state().animate_window_geometry(&window, committed, None);
    f.state().map_window(window.clone(), (700, 300), false);
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_some(),
        "the move started a geometry chase"
    );

    tick_until_settled(&mut f);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "an equal-size request settled instead of holding at the endpoint"
    );
}

#[test]
fn an_unacked_request_is_bounded_by_both_deadlines() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let committed = window.geometry().size;
    let bigger = Size::from((committed.w + 300, committed.h + 300));
    let seed = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    f.state().animate_window_geometry(&window, bigger, None);
    f.state().map_window(window.clone(), (700, 300), false);

    let base = Instant::now();
    for _ in 0..60 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(f.state().window_animations.start_held(eid), "still frozen");
    assert!(
        f.state().has_active_animations(),
        "a start hold counts as an active animation"
    );
    let held = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();
    assert!(
        dist(held.loc, seed) <= 0.5,
        "nothing moved while frozen ({held:?})"
    );

    let after_start = base + PAST_HOLD;
    for _ in 0..MAX_TICKS {
        f.state().tick_window_animations_at(TICK, after_start);
        if !f.state().window_animations.start_held(eid) {
            break;
        }
    }
    assert!(
        !f.state().window_animations.start_held(eid),
        "the start budget expired"
    );
    for _ in 0..60 {
        f.state().tick_window_animations_at(TICK, after_start);
    }
    let parked = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("the endpoint hold keeps it alive");
    assert!(
        (parked.size.w - bigger.w as f64).abs() <= 0.5,
        "the leg ran to the requested endpoint ({parked:?})"
    );

    let after_endpoint = after_start + PAST_HOLD;
    for _ in 0..MAX_TICKS {
        if !f.state().window_animations.is_active() {
            break;
        }
        f.state().tick_window_animations_at(TICK, after_endpoint);
    }
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "both deadlines fired, so the entry pruned"
    );
}

#[test]
fn a_commit_resolves_the_outstanding_request() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (800, 600));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let committed = window.geometry().size;
    let requested = Size::from((committed.w + 100, committed.h + 100));
    f.state().animate_window_geometry(&window, requested, None);
    let base = Instant::now();
    for _ in 0..60 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(
        f.state().window_animations.is_active(),
        "the entry is frozen, waiting for the client to redraw"
    );
    seed_resize_capture(&mut f, eid);

    let w = f.client(id).window(&surface);
    w.set_size(requested.w as u16, requested.h as u16);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(id);
    let counters = f.state().debug_counters();
    assert_eq!(
        counters["resize_captures"], 0,
        "the resolve consumed the stashed old picture — the one moment old and \
         new content both exist"
    );
    assert_eq!(
        counters["resize_crossfades"], 0,
        "the overlay it would have become needs a renderer, so only the consume \
         side is pinned headless"
    );
    tick_until_settled(&mut f);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the commit resolved the request and the chase pruned"
    );
}

#[test]
fn a_client_chosen_size_also_resolves_the_request() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (800, 600));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let committed = window.geometry().size;
    let requested = Size::from((committed.w + 200, committed.h + 200));
    f.state().animate_window_geometry(&window, requested, None);
    let base = Instant::now();
    for _ in 0..60 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(
        f.state().window_animations.is_active(),
        "the request is outstanding, so the entry is still frozen"
    );
    seed_resize_capture(&mut f, eid);

    let chosen: Size<i32, Logical> = Size::from((committed.w + 50, committed.h + 50));
    let w = f.client(id).window(&surface);
    w.set_size(chosen.w as u16, chosen.h as u16);
    w.attach_new_buffer();
    w.commit();
    f.double_roundtrip(id);
    let counters = f.state().debug_counters();
    assert_eq!(
        counters["resize_captures"], 0,
        "a client-chosen size resolves the freeze too, consuming the old picture"
    );
    assert_eq!(counters["resize_crossfades"], 0, "overlay is backend-gated");
    tick_until_settled(&mut f);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the client-chosen size resolved the request and the chase pruned"
    );
}

#[test]
fn pinned_entry_chases_in_screen_space_and_survives_a_pan() {
    let mut f = Fixture::with_config(config(
        "[[window_rules]]\napp_id = \"p\"\npinned_to_screen = true\n",
    ));
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "p", (400, 300));
    let window = window_by_app_id(&mut f, "p").unwrap();
    let eid = element_id(&mut f, &window);
    assert!(f.state().is_pinned(&window), "the window pinned via rule");

    f.state().enter_fullscreen(&window, Some(output.clone()));
    assert!(
        !f.state().is_pinned(&window),
        "fullscreen unpins the window"
    );
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);

    f.state().exit_fullscreen_on(&output);
    assert!(
        f.state().is_pinned(&window),
        "exit re-pins the window to its site"
    );
    assert!(
        f.state().window_animations.is_active(),
        "the exit seated a geometry entry"
    );

    let base = Instant::now();
    for _ in 0..60 {
        f.state().tick_window_animations_at(TICK, base);
    }
    let before = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();

    f.state().set_camera(Point::from((6000.0, 6000.0)));
    f.state().update_output_from_camera();
    f.state().tick_window_animations_at(TICK, base);
    let after = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();

    assert!(
        dist(after.loc, before.loc) <= 0.5,
        "a camera pan did not churn the screen-space pinned entry ({before:?} → {after:?})"
    );
}

#[test]
fn position_only_nudge_prunes_on_convergence() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Right));
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_some(),
        "a nudge starts a position-only geometry chase"
    );

    tick_until_settled(&mut f);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the position-only chase pruned on convergence"
    );
}

#[test]
fn no_entry_starts_under_an_interactive_grab() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    tick_until_settled(&mut f);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    f.state().arm_interactive_move(&window);
    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Right));
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "no geometry entry started while the window was grabbed"
    );
    f.state().disarm_interactive_move(&window);
}

#[test]
fn output_is_visually_fullscreen_only_after_the_entry_finishes() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert!(
        f.state().is_output_fullscreen(&output),
        "the output is logically fullscreen"
    );
    assert!(
        f.state().window_animations.fullscreen_entry_active(eid),
        "a fullscreen-entry animation is in flight"
    );
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "the output is not YET visually fullscreen mid-entry"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "the output is visually fullscreen once the entry converges"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_camera_drifted_off_the_fullscreen_park_is_no_longer_visually_covered() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    reset_view(&mut f);

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "precondition: the settled entry covers the output"
    );

    f.state().with_output_state(|os| os.camera.x += 1.0);
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "a camera that drifted off the park origin covers nothing"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_subpixel_camera_drift_off_the_fullscreen_park_also_ends_coverage() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    reset_view(&mut f);

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);

    f.state().with_output_state(|os| os.camera.x += 0.001);
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "a hair of drift must not be tolerated as rounding noise"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_zoom_drifted_off_the_fullscreen_park_is_no_longer_visually_covered() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    reset_view(&mut f);

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "precondition: the settled entry covers the output"
    );

    f.state().with_output_state(|os| os.zoom += 0.001);
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "a zoom that drifted off the park's 1.0 covers nothing, even with the \
         camera still exactly parked"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn the_scene_keeps_its_view_until_the_fullscreen_entry_lands() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    reset_view(&mut f);
    f.state().with_output_state(|os| {
        os.camera = Point::from((40.0, 25.0));
        os.zoom = 0.5;
    });
    f.state().update_output_from_camera();
    let pre = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    assert_eq!(
        f.state().world_view(&output),
        pre,
        "with nothing in flight the scene is on the live viewport"
    );

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    let parked = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    assert_eq!(parked.1, 1.0, "the viewport parked at zoom 1");
    assert_ne!(parked, pre, "the park moved the live viewport");
    assert_eq!(
        f.state().world_view(&output),
        pre,
        "the scene stays on the pre-fullscreen view for the whole entry"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    assert_eq!(
        f.state().world_view(&output),
        parked,
        "the scene follows the park once the entry lands"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_camera_move_ends_a_frozen_fullscreen_cover() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    reset_view(&mut f);

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);

    f.state().exit_fullscreen_on(&output);
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "the exit's freeze still holds the fullscreen picture on the output"
    );

    f.state().with_output_state(|os| os.camera.x += 300.0);
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "a picture the camera has panned away from covers nothing"
    );
}

#[test]
fn exit_from_mid_entry_continues_from_the_current_visual() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    f.state().with_output_state(|os| os.zoom = 2.0);
    f.state().update_output_from_camera();
    f.state().map_window(window.clone(), (100, 100), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    let locked_camera = f.state().with_output_state(|os| os.camera).unwrap();
    let seed = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();
    super::adopt_last_configure(&mut f, id, &surface);
    f.state().tick_window_animations(TICK);
    f.state().tick_window_animations(TICK);
    let mid = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();
    assert!(
        mid.size.w > seed.size.w + 1.0 && mid.size.w < 1919.0,
        "the entry is genuinely mid-flight ({seed:?} -> {mid:?})"
    );
    assert!(f.state().window_animations.fullscreen_entry_active(eid));
    let mid_screen = mid.loc - locked_camera;

    f.state().exit_fullscreen_on(&output);
    assert!(
        !f.state().is_output_fullscreen(&output),
        "fullscreen is logically gone after exit"
    );
    assert!(
        !f.state().window_animations.fullscreen_entry_active(eid),
        "the fullscreen-entry role cleared on exit"
    );
    let (restored_camera, restored_zoom) = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    let after = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("the exit continues a geometry entry");
    let after_screen = Point::from((
        (after.loc.x - restored_camera.x) * restored_zoom,
        (after.loc.y - restored_camera.y) * restored_zoom,
    ));
    assert!(
        dist(after_screen, mid_screen) <= 1.5,
        "the exit stayed screen-continuous across the zoom change ({mid_screen:?} → {after_screen:?})"
    );
}

#[test]
fn conversion_drops_the_window_animation_entry() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "myapp", (400, 300));
    let window = window_by_app_id(&mut f, "myapp").unwrap();
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);
    let eid = element_id(&mut f, &window);
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "the mapped window has an open entry pre-conversion"
    );
    seed_resize_capture(&mut f, eid);

    f.state().execute_action(&Action::SuspendWindow);
    f.client(id).window(&surface).destroy();
    f.roundtrip(id);
    f.dispatch();

    assert_eq!(
        f.state().window_animations.len(),
        0,
        "conversion dropped the entry for the converted id"
    );
    let counters = f.state().debug_counters();
    assert_eq!(counters["closing_snapshots"], 0);
    assert_eq!(counters["standin_fades"], 0);
    assert_eq!(counters["close_pixels"], 0);
    assert_eq!(
        counters["resize_captures"], 0,
        "the id died with the client here, so the teardown sweep collects its \
         seeded capture (the in-place conversion is pinned below)"
    );
    assert_eq!(counters["resize_crossfades"], 0, "overlay is backend-gated");

    let sid = f
        .state()
        .stage
        .windows()
        .find_map(|w| w.suspended().map(|s| s.id));
    if let Some(sid) = sid {
        f.state().dismiss_suspended(sid);
    }
}

#[test]
fn adoption_drops_entries_and_creates_no_render_transient() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let (sid, cid, surface) = arrange_pending_relaunch(&mut f, &tmp);
    let standin_id = standin_element_id(&mut f, sid);
    seed_resize_capture(&mut f, standin_id);

    let w = f.client(cid).window(&surface);
    w.set_size(300, 200);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(cid);
    assert!(
        window_by_app_id(&mut f, "myapp").is_some(),
        "the window adopted the slot"
    );

    let adopted = window_by_app_id(&mut f, "myapp").unwrap();
    let eid = element_id(&mut f, &adopted);
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "adoption leaves only the adopted window's hold"
    );
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_some(),
        "and that entry belongs to the adopted window"
    );
    let counters = f.state().debug_counters();
    assert_eq!(
        counters["standin_fades"], 0,
        "the adoption crossfade is backend-gated — none headless"
    );
    assert_eq!(counters["closing_snapshots"], 0);
    assert_eq!(counters["close_pixels"], 0);
    assert_eq!(
        counters["resize_captures"], 0,
        "the seeded capture went at the replace, not on a sweep that cannot fire"
    );
    assert_eq!(counters["resize_crossfades"], 0, "overlay is backend-gated");
}

#[test]
fn adoption_clears_the_launching_state_the_fade_captures() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let (sid, cid, surface) = arrange_pending_relaunch(&mut f, &tmp);
    assert!(
        f.state().is_suspended_launching(sid),
        "the stand-in shows the launching label while the relaunch is pending"
    );

    let w = f.client(cid).window(&surface);
    w.set_size(300, 200);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(cid);

    assert!(
        window_by_app_id(&mut f, "myapp").is_some(),
        "the window adopted the slot"
    );
    assert!(
        !f.state().is_suspended_launching(sid),
        "adoption ended the relaunch, so a render-time lookup would read plain — \
         the fade has to have captured the launching state at creation"
    );
}

fn compose_one_frame(f: &mut Fixture, output: &smithay::output::Output) {
    let mut backend = f
        .state()
        .backend
        .take()
        .expect("the fixture has a renderer");
    crate::render::compose_frame(f.state(), backend.renderer(), output, Vec::new());
    f.state().backend = Some(backend);
}

fn tick_out_standin_fades(f: &mut Fixture) {
    for _ in 0..super::MAX_TICKS {
        if f.state().standin_fades.is_empty() {
            return;
        }
        f.state().tick_window_animations(super::TICK);
    }
    panic!("stand-in fades did not finish");
}

fn assert_fade_frame_keeps_stage_invariants(
    f: &mut Fixture,
    output: &smithay::output::Output,
    sid: SuspendedId,
) {
    assert!(
        !f.state().standin_fades.is_empty(),
        "a stand-in fade is running"
    );
    compose_one_frame(f, output);
    f.pump(1);

    tick_out_standin_fades(f);
    assert!(
        !f.state()
            .decorations
            .contains_key(&crate::decorations::DecorationKey::Suspended(sid)),
        "the fade's chrome went with it"
    );
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn a_frame_mid_adoption_crossfade_keeps_the_stage_invariants() {
    let _gl = super::gl::lock();
    let Some(renderer) = super::gl::surfaceless_renderer("adoption crossfade") else {
        return;
    };
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    super::gl::install(&mut f, renderer);

    let (sid, cid, surface) = arrange_pending_relaunch(&mut f, &tmp);
    let w = f.client(cid).window(&surface);
    w.set_size(300, 200);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(cid);
    assert!(
        window_by_app_id(&mut f, "myapp").is_some(),
        "the window adopted the slot"
    );

    assert_fade_frame_keeps_stage_invariants(&mut f, &output, sid);

    f.state().render.remove_output(&output.name());
    super::gl::uninstall(&mut f);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn a_frame_mid_dismiss_fade_keeps_the_stage_invariants() {
    let _gl = super::gl::lock();
    let Some(renderer) = super::gl::surfaceless_renderer("dismiss fade") else {
        return;
    };
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    super::gl::install(&mut f, renderer);

    let sid = f.state().insert_suspended_for_test(
        1,
        (500, 500),
        Size::from((600, 400)),
        "myapp",
        "myapp",
    );
    f.state().dismiss_suspended(sid);

    assert_fade_frame_keeps_stage_invariants(&mut f, &output, sid);

    f.state().render.remove_output(&output.name());
    super::gl::uninstall(&mut f);
}

#[test]
fn crash_path_dead_id_sweep_drains_the_map() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "crash", (400, 300));
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "the mapped window has an open entry"
    );

    f.kill_client(id);
    f.pump(5);

    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the dead-id sweep drained the animation for the crashed window"
    );
}

#[test]
fn per_output_predicate_scopes_to_the_intersecting_output() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();

    {
        let mut os = crate::state::output_state(&out1);
        os.camera = Point::from((0.0, 0.0));
        os.zoom = 1.0;
        os.camera_target = None;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
        os.overview_return = None;
        os.edge_pan_velocity = None;
        os.momentum.stop();
    }
    {
        let mut os = crate::state::output_state(&out2);
        os.camera = Point::from((10_000.0, 0.0));
        os.zoom = 1.0;
        os.camera_target = None;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
        os.overview_return = None;
        os.edge_pan_velocity = None;
        os.momentum.stop();
    }
    f.state().map_window(window.clone(), (400, 300), false);
    f.state().update_output_from_camera();

    assert!(
        f.state().window_animations.is_active(),
        "an open entry is in flight"
    );
    assert!(
        f.state().output_has_active_animations(&out1),
        "output 1 shows the animation"
    );
    assert!(
        !f.state().output_has_active_animations(&out2),
        "output 2 (far tiled region) does not"
    );
    assert!(f.state().has_active_animations());

    tick_until_settled(&mut f);
}

#[test]
fn off_screen_animations_complete_instantly() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    tick_until_settled(&mut f);

    f.state().set_camera(Point::from((100_000.0, 100_000.0)));
    f.state().update_output_from_camera();
    f.state().start_window_open_animation(&window);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "an off-screen animation never starts (completes instantly)"
    );

    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);
    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Right));
    assert!(
        f.state().window_animations.is_active(),
        "the nudge started an entry while on-screen"
    );

    f.state().set_camera(Point::from((100_000.0, 100_000.0)));
    f.state().update_output_from_camera();
    f.state().tick_window_animations(TICK);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the entry was completed instantly when it left every viewport"
    );
}

#[test]
fn an_unmapped_window_no_longer_reports_its_geometry() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "foot", (400, 300));
    let window = window_by_app_id(&mut f, "foot").unwrap();
    assert_eq!(
        window.geometry().size,
        Size::from((400, 300)),
        "a mapped window reports its size"
    );

    f.client(id).window(&surface).attach_null();
    f.client(id).window(&surface).commit();
    f.roundtrip(id);
    f.dispatch();

    let live = window.geometry().size;
    assert!(
        live.w <= 0 || live.h <= 0,
        "an unmapped window reports no usable geometry (got {live:?}) — a close \
         animation must use the rect captured at unmap, not this"
    );
}

#[test]
fn unfill_animates_straight_to_the_restored_rect() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);
    let restored_pos = f.state().stage.position_of_i32(&window).unwrap();

    f.state().fill_window(&window);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    tick_until_settled(&mut f);
    let fill_pos = f.state().stage.position_of_i32(&window).unwrap();
    let fill_size = window.geometry().size;
    assert_ne!(fill_pos, restored_pos, "the fill moved the window");

    f.state().unfill_window(&window);

    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(restored_pos),
        "unfill applies the restored position immediately, so the chase has one \
         target — not the fill position with a deferred jump"
    );
    let from = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("unfill started a geometry chase");
    assert!(
        dist(from.loc, fill_pos.to_f64()) <= 0.5,
        "the chase starts at the filled rect ({from:?} vs {fill_pos:?})"
    );

    for _ in 0..4 {
        f.state().tick_window_animations(TICK);
        let v = f
            .state()
            .window_animations
            .geometry_visual_rect(eid)
            .expect("still in flight");
        let at_target_corner = dist(v.loc, restored_pos.to_f64()) <= 0.5;
        let still_filled = (v.size.w - fill_size.w as f64).abs() <= 0.5;
        assert!(
            !(at_target_corner && still_filled),
            "visual reached the target corner while still filled-size: {v:?}"
        );
    }
}

#[test]
fn adoption_holds_the_adopted_rect_until_the_client_catches_up() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let (_sid, cid, surface) = arrange_pending_relaunch(&mut f, &tmp);
    let w = f.client(cid).window(&surface);
    w.set_size(300, 200);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(cid);

    let adopted = window_by_app_id(&mut f, "myapp").expect("the window adopted the slot");
    let eid = element_id(&mut f, &adopted);
    let pos = f.state().stage.position_of_i32(&adopted).unwrap();

    let visual = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("adoption seeded a geometry entry holding the slot");
    assert!(
        dist(visual.loc, pos.to_f64()) <= 0.5,
        "the held rect sits at the adopted position ({visual:?} vs {pos:?})"
    );
    assert!(
        (visual.size.w - 600.0).abs() <= 0.5 && (visual.size.h - 400.0).abs() <= 0.5,
        "the window is drawn at the stand-in's size, not its own 300x200 ({visual:?})"
    );

    let base = Instant::now();
    for _ in 0..30 {
        f.state().tick_window_animations_at(TICK, base);
    }
    let held = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("still holding while the client has not acked");
    assert!(
        (held.size.w - 600.0).abs() <= 0.5,
        "still filling the slot ({held:?})"
    );

    let committed = adopted.geometry().size.to_f64();
    let v = f.state().animated_visual(eid, pos.to_f64(), committed);
    let (sx, sy) = crate::state::window_animation::content_scale(v.size, committed, v.cap_content);
    assert!(
        (sx - 600.0 / committed.w).abs() < 1e-6 && (sy - 400.0 / committed.h).abs() < 1e-6,
        "the held slot stretches the stale buffer to fill it (got {sx:.2}x, {sy:.2}x)"
    );
}

#[test]
fn a_growing_resize_freezes_rather_than_magnifying() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let seed_size = window.geometry().size.to_f64();
    f.state().fit_window(&window);
    let base = Instant::now();
    for _ in 0..30 {
        f.state().tick_window_animations_at(TICK, base);
    }

    let committed = window.geometry().size.to_f64();
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let v = f.state().animated_visual(eid, loc, committed);
    assert!(
        f.state().window_animations.start_held(eid),
        "the fit waits for the client's redraw"
    );
    assert!(
        (v.size.w - seed_size.w).abs() <= 0.5,
        "the rect has not grown yet ({:?})",
        v.size
    );
    assert!(
        !v.cap_content,
        "and nothing is being capped, because nothing is stretched"
    );

    let past = base + PAST_HOLD;
    for _ in 0..12 {
        f.state().tick_window_animations_at(TICK, past);
        let v = f.state().animated_visual(eid, loc, committed);
        let (sx, sy) =
            crate::state::window_animation::content_scale(v.size, committed, v.cap_content);
        assert!(
            sx <= 1.0 && sy <= 1.0,
            "the degraded leg stays capped (got {sx:.2}x)"
        );
    }
    assert!(
        f.state().animated_visual(eid, loc, committed).cap_content,
        "the degraded leg is the capped, stale-content case"
    );
}

#[test]
fn the_hold_deadline_release_stays_capped() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    let base = Instant::now();
    f.state().tick_window_animations_at(TICK, base);

    let after_start = base + PAST_HOLD;
    for _ in 0..MAX_TICKS {
        f.state().tick_window_animations_at(TICK, after_start);
        if !f.state().window_animations.start_held(eid) {
            break;
        }
    }
    for _ in 0..60 {
        f.state().tick_window_animations_at(TICK, after_start);
    }
    let endpoint = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("the endpoint hold keeps it alive");

    let after_endpoint = after_start + PAST_HOLD;
    let committed = window.geometry().size.to_f64();
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let mut released = false;
    for _ in 0..MAX_TICKS {
        if !f.state().window_animations.is_active() {
            break;
        }
        f.state().tick_window_animations_at(TICK, after_endpoint);
        let v = f.state().animated_visual(eid, loc, committed);
        let (sx, sy) =
            crate::state::window_animation::content_scale(v.size, committed, v.cap_content);
        assert!(
            sx <= 1.0 && sy <= 1.0,
            "the release leg must stay capped — no commit ever landed (got {sx:.2}x)"
        );
        released |= v.size.w < endpoint.size.w - 1.0;
    }
    assert!(
        released,
        "the deadline dropped the request and the rect actually walked back down \
         from {endpoint:?}"
    );
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "and the release leg settled at the live size"
    );
}

#[test]
fn a_position_only_retarget_keeps_a_frozen_resize_frozen() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    let base = Instant::now();
    for _ in 0..4 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(
        f.state().window_animations.start_held(eid),
        "frozen by the fit"
    );
    let generation = f.state().window_animations.generation_of(eid);

    let from = f.state().stage.position_of_i32(&window).unwrap();
    f.state()
        .map_window(window.clone(), (from.x + 40, from.y), false);
    f.state()
        .animate_window_move_from(&window, canvas_loc(from), None);

    assert!(
        f.state().window_animations.start_held(eid),
        "a move does not cancel the wait for the client's redraw"
    );
    assert_eq!(
        f.state().window_animations.generation_of(eid),
        generation,
        "and does not invalidate the resize — no new request was made"
    );

    let past = base + crate::state::window_animation::MAX_START_HOLD + TICK;
    f.state().tick_window_animations_at(TICK, past);
    assert!(
        !f.state().window_animations.start_held(eid),
        "and the budget it was armed with still ends it"
    );
}

#[test]
fn repeated_nudges_never_extend_a_freeze() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    let base = Instant::now();
    f.state().tick_window_animations_at(TICK, base);
    assert!(
        f.state().window_animations.start_held(eid),
        "frozen by the fit"
    );

    for step in 1..=4 {
        let now = base + Duration::from_millis(50 * step);
        let from = f.state().stage.position_of_i32(&window).unwrap();
        f.state()
            .map_window(window.clone(), (from.x + 40, from.y), false);
        f.state()
            .animate_window_move_from(&window, canvas_loc(from), None);
        f.state().tick_window_animations_at(TICK, now);
        assert!(
            f.state().window_animations.start_held(eid),
            "still frozen before the original deadline (step {step})"
        );
    }

    let past = base + crate::state::window_animation::MAX_START_HOLD + TICK;
    f.state().tick_window_animations_at(TICK, past);
    assert!(
        !f.state().window_animations.start_held(eid),
        "the freeze expired on the deadline it was armed with"
    );
}

#[test]
fn repeated_nudges_never_extend_an_endpoint_hold() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    let base = Instant::now();
    f.state().tick_window_animations_at(TICK, base);

    let parked = base + PAST_HOLD;
    for _ in 0..MAX_TICKS {
        f.state().tick_window_animations_at(TICK, parked);
        if !f.state().window_animations.start_held(eid) {
            break;
        }
    }
    for _ in 0..60 {
        f.state().tick_window_animations_at(TICK, parked);
    }
    let endpoint = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("the endpoint hold keeps it alive");

    for step in 1..=4 {
        let now = parked + Duration::from_millis(100 * step);
        let from = f.state().stage.position_of_i32(&window).unwrap();
        f.state()
            .map_window(window.clone(), (from.x + 40, from.y), false);
        f.state()
            .animate_window_move_from(&window, canvas_loc(from), None);
        for _ in 0..20 {
            f.state().tick_window_animations_at(TICK, now);
        }
        let v = f
            .state()
            .window_animations
            .geometry_visual_rect(eid)
            .expect("still waiting on the request");
        assert!(
            (v.size.w - endpoint.size.w).abs() <= 0.5,
            "still holding the requested size before the original deadline \
             (step {step}, {v:?})"
        );
    }

    let past = parked + crate::state::window_animation::MAX_ENDPOINT_HOLD + TICK;
    f.state().tick_window_animations_at(TICK, past);
    f.state().tick_window_animations_at(TICK, past);
    let released = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("the release leg is still in flight");
    assert!(
        released.size.w < endpoint.size.w - 1.0,
        "the endpoint budget expired on schedule ({endpoint:?} -> {released:?})"
    );
}

#[test]
fn a_position_only_retarget_keeps_an_adopted_slot_stretching() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let (_sid, cid, surface) = arrange_pending_relaunch(&mut f, &tmp);
    let w = f.client(cid).window(&surface);
    w.set_size(300, 200);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(cid);

    let adopted = window_by_app_id(&mut f, "myapp").expect("adopted the slot");
    let eid = element_id(&mut f, &adopted);
    let from = f.state().stage.position_of_i32(&adopted).unwrap();

    f.state()
        .map_window(adopted.clone(), (from.x + 40, from.y), false);
    f.state()
        .animate_window_move_from(&adopted, canvas_loc(from), None);

    let committed = adopted.geometry().size.to_f64();
    let loc = f.state().stage.position_of_i32(&adopted).unwrap().to_f64();
    let v = f.state().animated_visual(eid, loc, committed);
    assert!(
        !v.cap_content,
        "an adopted slot keeps stretching while it slides"
    );
    let base = Instant::now();
    for _ in 0..8 {
        f.state().tick_window_animations_at(TICK, base);
        let v = f
            .state()
            .window_animations
            .geometry_visual_rect(eid)
            .expect("the hold is still in flight");
        assert!(
            (v.size.w - 600.0).abs() <= 0.5 && (v.size.h - 400.0).abs() <= 0.5,
            "the slot rect survives the slide ({v:?})"
        );
    }
}

#[test]
fn a_late_commit_after_the_deadline_clears_staleness() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    let base = Instant::now();
    f.state().tick_window_animations_at(TICK, base);

    let after_start = base + PAST_HOLD;
    for _ in 0..MAX_TICKS {
        f.state().tick_window_animations_at(TICK, after_start);
        if !f.state().window_animations.start_held(eid) {
            break;
        }
    }
    for _ in 0..60 {
        f.state().tick_window_animations_at(TICK, after_start);
    }
    let endpoint = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("the endpoint hold keeps it alive");

    let after_endpoint = after_start + PAST_HOLD;
    f.state().tick_window_animations_at(TICK, after_endpoint);
    f.state().tick_window_animations_at(TICK, after_endpoint);
    let committed = window.geometry().size.to_f64();
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let released = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();
    assert!(
        released.size.w < endpoint.size.w - 1.0,
        "the deadline dropped the request, so nothing is left for the commit \
         below to resolve ({endpoint:?} -> {released:?})"
    );
    assert!(
        f.state().animated_visual(eid, loc, committed).cap_content,
        "still stale right after the release — no commit yet"
    );

    let w = f.client(id).window(&surface);
    w.set_size(900, 700);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(id);

    assert!(
        f.state().window_animations.is_active(),
        "the release leg is still running for the late commit to land on"
    );
    let committed = window.geometry().size.to_f64();
    assert!(
        !f.state().animated_visual(eid, loc, committed).cap_content,
        "the late commit is the resolution arriving, so staleness is cleared"
    );
}


fn standin_and_window(
    f: &mut Fixture,
    pos: (i32, i32),
    win_pos: (i32, i32),
) -> (crate::state::SuspendedId, smithay::desktop::Window) {
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    map_window(f, id, "live", (400, 300));
    let window = window_by_app_id(f, "live").unwrap();
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.zoom = 1.0;
        os.camera_target = None;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
        os.overview_return = None;
        os.momentum.stop();
    });
    f.state().map_window(window.clone(), win_pos, false);
    f.state().update_output_from_camera();
    let sid = f
        .state()
        .insert_suspended_for_test(1, pos, Size::from((400, 300)), "myapp", "myapp");
    f.state()
        .set_suspended_focus(sid, smithay::utils::SERIAL_COUNTER.next_serial());
    (sid, window)
}

#[test]
fn dismissing_a_focused_stand_in_navigates_to_a_related_off_screen_window() {
    let mut f = Fixture::new();
    let (sid, _window) = standin_and_window(&mut f, (6000, 600), (6412, 600));

    f.state().dismiss_suspended(sid);

    assert!(
        f.state().camera_target().is_some(),
        "a related off-screen follow target pans, like a close does"
    );
}

#[test]
fn dismissing_an_unrelated_focused_stand_in_does_not_pan() {
    let mut f = Fixture::new();
    let (sid, _window) = standin_and_window(&mut f, (300, 300), (40000, 40000));
    let before = f.state().camera();

    f.state().dismiss_suspended(sid);

    assert_eq!(f.state().camera(), before, "the no-follow arm never pans");
    assert!(
        f.state().camera_target().is_none(),
        "and arms no camera animation"
    );
}

#[test]
fn dismissing_with_auto_navigate_off_drops_an_off_screen_follow() {
    let mut f = Fixture::with_config(config("[navigation]\nauto_navigate_on_close = false\n"));
    let (sid, _window) = standin_and_window(&mut f, (6000, 600), (6412, 600));
    let before = f.state().camera();

    f.state().dismiss_suspended(sid);

    assert_eq!(
        f.state().camera(),
        before,
        "auto_navigate_on_close = false never pans on dismiss"
    );
    assert!(f.state().camera_target().is_none());
}

#[test]
fn dismissing_an_unfocused_stand_in_changes_nothing() {
    let mut f = Fixture::new();
    let (sid, window) = standin_and_window(&mut f, (6000, 600), (6412, 600));
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);
    let before = f.state().camera();

    f.state().dismiss_suspended(sid);

    assert_eq!(f.state().camera(), before, "no camera change");
    assert!(f.state().camera_target().is_none());
    assert!(
        f.state().focused_window().is_some(),
        "the live window keeps focus"
    );
}

#[test]
fn a_frozen_resize_renders_uncapped_at_its_seed_ratio() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let committed = window.geometry().size.to_f64();
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let seed = Rectangle::new(loc, Size::from((committed.w * 2.0, committed.h * 2.0)));
    f.state().begin_geometry_animation_seeded(
        &window,
        seed,
        crate::state::window_animation::AnimSpace::Canvas,
        Some(Size::from((1896, 1056))),
        crate::state::window_animation::GeometryRole::FullscreenEntry { was_pinned: false },
        crate::state::window_animation::ContentPolicy::Cap,
        None,
    );
    let base = Instant::now();
    for _ in 0..10 {
        f.state().tick_window_animations_at(TICK, base);
    }

    assert!(f.state().window_animations.start_held(eid), "frozen");
    let v = f.state().animated_visual(eid, loc, committed);
    assert!(!v.cap_content, "a frozen window is never capped");
    let (sx, sy) = crate::state::window_animation::content_scale(v.size, committed, v.cap_content);
    assert!(
        (sx - 2.0).abs() < 1e-6 && (sy - 2.0).abs() < 1e-6,
        "it renders at the seed ratio, reproducing the pre-action look ({sx:.2}x)"
    );
}

#[test]
fn a_frozen_fullscreen_enter_keeps_its_windowed_chrome() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert!(
        f.state().window_animations.start_held(eid),
        "the enter waits for the client to redraw at the fullscreen size"
    );
    assert!(
        f.state().stage.is_fullscreen(&window),
        "the stage flipped the instant the action ran"
    );
    assert_eq!(
        chrome_alpha(&mut f, &window),
        1.0,
        "but the picture on screen is still the windowed one, chrome and all"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    assert_eq!(
        chrome_alpha(&mut f, &window),
        1.0,
        "the leg has not travelled yet, so the chrome is all still there"
    );
    f.state().tick_window_animations(TICK);
    let mid = chrome_alpha(&mut f, &window);
    assert!(
        mid > 0.0 && mid < 1.0,
        "it hands over across the leg rather than at one frame ({mid})"
    );
    tick_until_settled(&mut f);
    assert!(
        f.state().chrome_fullscreen(&window),
        "and is gone once the window fills the output"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_frozen_fullscreen_exit_keeps_its_fullscreen_chrome() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);

    f.state().exit_fullscreen_on(&output);
    f.double_roundtrip(id);
    assert!(
        f.state().window_animations.start_held(eid),
        "the exit waits for the client to redraw at its windowed size"
    );
    assert!(
        !f.state().stage.is_fullscreen(&window),
        "the stage let it go the instant the action ran"
    );
    assert_eq!(
        chrome_alpha(&mut f, &window),
        0.0,
        "but the picture on screen is still the fullscreen one, so no chrome"
    );

    let from = f.state().stage.position_of_i32(&window).unwrap();
    f.state()
        .map_window(window.clone(), (from.x + 40, from.y), false);
    f.state()
        .animate_window_move_from(&window, canvas_loc(from), None);
    assert_eq!(
        chrome_alpha(&mut f, &window),
        0.0,
        "a nudge moves the freeze, it does not redress the frozen picture"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    f.state().tick_window_animations(TICK);
    let mid = chrome_alpha(&mut f, &window);
    assert!(
        mid > 0.0 && mid < 1.0,
        "the windowed redraw brings the chrome back across the shrink ({mid})"
    );
    tick_until_settled(&mut f);
    assert_eq!(
        chrome_alpha(&mut f, &window),
        1.0,
        "and it is fully there once the window is back"
    );
}

#[test]
fn a_nudge_mid_shrink_does_not_re_fade_the_chrome() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);

    f.state().exit_fullscreen_on(&output);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.state().tick_window_animations(TICK);
    let before = chrome_alpha(&mut f, &window);
    assert!(
        before > 0.0 && before < 1.0,
        "precondition: the shrink is partway through bringing the chrome back \
         ({before})"
    );

    let from = f.state().stage.position_of_i32(&window).unwrap();
    f.state()
        .map_window(window.clone(), (from.x + 100, from.y), false);
    f.state()
        .animate_window_move_from(&window, canvas_loc(from), None);
    let after = chrome_alpha(&mut f, &window);
    assert!(
        after >= before,
        "the nudge is the same picture moving, not a second hand-over: the \
         chrome fell back from {before} to {after}"
    );

    f.state().tick_window_animations(TICK);
    let next = chrome_alpha(&mut f, &window);
    assert!(next >= after, "and it keeps arriving ({after} -> {next})");
    tick_until_settled(&mut f);
    assert_eq!(chrome_alpha(&mut f, &window), 1.0);
}

#[test]
fn an_expired_endpoint_hold_does_not_bring_the_chrome_back() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    let base = Instant::now();
    f.state().tick_window_animations_at(TICK, base);

    let degraded = base + Duration::from_millis(400);
    for _ in 0..40 {
        f.state().tick_window_animations_at(TICK, degraded);
    }
    assert!(
        !f.state().window_animations.start_held(eid),
        "the start budget expired"
    );
    assert!(
        f.state().chrome_fullscreen(&window),
        "the leg reached the output bounds and the chrome went with it"
    );

    let past = degraded + PAST_HOLD;
    for _ in 0..3 {
        f.state().tick_window_animations_at(TICK, past);
        assert!(
            f.state().chrome_fullscreen(&window),
            "a re-seeded leg is not a new picture: chrome came back at {}",
            chrome_alpha(&mut f, &window)
        );
    }

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_fit_during_a_fullscreen_exit_freeze_keeps_the_frozen_chrome() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    super::map_top_panel(&mut f, id, 100);
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);

    f.state().exit_fullscreen_on(&output);
    f.double_roundtrip(id);
    let generation = f.state().window_animations.generation_of(eid);
    assert_eq!(
        chrome_alpha(&mut f, &window),
        0.0,
        "the exit froze the fullscreen picture, which wears no chrome"
    );

    f.state().fit_window(&window);
    assert!(
        f.state().window_animations.generation_of(eid) > generation,
        "the fit superseded the exit's request"
    );
    assert!(
        f.state().window_animations.start_held(eid),
        "and waits for the client's redraw in turn"
    );
    assert_eq!(
        chrome_alpha(&mut f, &window),
        0.0,
        "the picture it is waiting on is still the fullscreen one"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    f.state().tick_window_animations(TICK);
    let mid = chrome_alpha(&mut f, &window);
    assert!(mid > 0.0 && mid < 1.0, "the chrome fades in ({mid})");
    tick_until_settled(&mut f);
    assert_eq!(chrome_alpha(&mut f, &window), 1.0);
}

#[test]
fn a_frozen_fullscreen_exit_still_covers_its_output() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    assert!(f.state().is_output_visually_fullscreen(&output));

    f.state().exit_fullscreen_on(&output);
    f.double_roundtrip(id);
    assert!(
        f.state().window_animations.start_held(eid),
        "the exit waits for the client to redraw at its windowed size"
    );
    assert!(
        !f.state().is_output_fullscreen(&output),
        "the stage let go the instant the action ran"
    );
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "but the picture covering the output has not moved yet"
    );
    assert_eq!(
        f.state().visually_fullscreen_windows_on(&output),
        vec![window.clone()],
        "and the window drawing it is the one on its way out"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "the redraw is windowed, so the output is uncovered from that frame on"
    );
    tick_until_settled(&mut f);
}

#[test]
fn a_fullscreen_handover_draws_both_the_frozen_exit_and_the_growing_entry() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let leaving = map_window(&mut f, id, "a", (800, 600));
    let arriving = map_window(&mut f, id, "b", (800, 600));
    let first = window_by_app_id(&mut f, "a").unwrap();
    let second = window_by_app_id(&mut f, "b").unwrap();
    reset_view(&mut f);
    tick_until_settled(&mut f);

    f.client(id).window(&leaving).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &leaving);
    tick_until_settled(&mut f);
    assert!(f.state().is_output_visually_fullscreen(&output));

    f.client(id).window(&arriving).set_fullscreen(None);
    f.double_roundtrip(id);
    let leaving_id = element_id(&mut f, &first);
    let arriving_id = element_id(&mut f, &second);
    assert_eq!(
        f.state().frozen_fullscreen_cover(&output),
        Some(leaving_id),
        "precondition: the displaced window's exit is frozen on its fullscreen \
         picture, and that picture is still covering the output"
    );
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "so the output stays covered — the panels must not come back over it"
    );
    let shown = f.state().visually_fullscreen_windows_on(&output);
    assert!(
        shown.contains(&first) && shown.contains(&second),
        "but both draw: the frozen picture and the window growing into it, got \
         {} of 2",
        shown.len()
    );

    super::adopt_last_configure(&mut f, id, &arriving);
    let base = Instant::now();
    for _ in 0..30 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(
        !f.state()
            .window_animations
            .fullscreen_entry_active(arriving_id),
        "precondition: the incoming window's growth has landed"
    );
    assert_eq!(
        f.state().frozen_fullscreen_cover(&output),
        Some(leaving_id),
        "precondition: the exit is still frozen after the entry landed"
    );
    assert!(
        f.state()
            .visually_fullscreen_windows_on(&output)
            .contains(&second),
        "the window that now owns the output's fullscreen still draws over the \
         frame on its way out"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_fullscreen_handover_keeps_its_cover_across_the_viewport_park() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let leaving = map_window(&mut f, id, "a", (800, 600));
    let arriving = map_window(&mut f, id, "b", (800, 600));
    let first = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().with_output_state(|os| {
        os.camera = Point::from((37.5, 21.25));
        os.zoom = 0.8;
    });
    f.state().update_output_from_camera();
    tick_until_settled(&mut f);

    f.client(id).window(&leaving).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &leaving);
    tick_until_settled(&mut f);

    f.client(id).window(&arriving).set_fullscreen(None);
    f.double_roundtrip(id);
    let leaving_id = element_id(&mut f, &first);
    assert_ne!(
        f.state().with_output_state(|os| (os.camera, os.zoom)),
        Some((Point::from((37.5, 21.25)), 0.8)),
        "precondition: the incoming entry parked the live viewport away from the \
         view the outgoing picture was frozen under"
    );
    assert_eq!(
        f.state().frozen_fullscreen_cover(&output),
        Some(leaving_id),
        "but that picture is drawn through the parked-away view, and is still \
         hiding the output"
    );
    assert!(f.state().is_output_visually_fullscreen(&output));

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_fullscreen_handover_from_a_pinned_window_does_not_bury_the_incoming_one() {
    let mut f = Fixture::with_config(config(
        "[[window_rules]]\napp_id = \"p\"\npinned_to_screen = true\n",
    ));
    let output = f.add_output(1, (1920, 1080));
    let other = f.add_output(2, (1280, 720));
    let id = f.add_client();
    let leaving = map_window(&mut f, id, "p", (400, 300));
    let arriving = map_window(&mut f, id, "b", (800, 600));
    let first = window_by_app_id(&mut f, "p").unwrap();
    let second = window_by_app_id(&mut f, "b").unwrap();
    reset_view(&mut f);
    tick_until_settled(&mut f);

    f.state().enter_fullscreen(&first, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &leaving);
    tick_until_settled(&mut f);

    f.client(id).window(&arriving).set_fullscreen(None);
    f.double_roundtrip(id);
    let leaving_id = f.state().stage.id_of(&first);
    assert!(
        f.state().pinned_picture_of(leaving_id, &first),
        "precondition: the exit re-pinned, so its frozen picture wears the pin"
    );
    let covered = f.state().is_output_visually_fullscreen(&output);
    assert!(
        covered,
        "precondition: the frozen picture still covers the output"
    );
    assert!(
        !f.state().draws_pinned_on(leaving_id, &first, covered),
        "the outgoing picture gives up the bucket that would draw it over the \
         window taking its fullscreen"
    );

    crate::state::output_state(&other).camera.x += 60.0;
    f.state().update_output_from_camera();
    assert!(
        stage_index(&mut f, &second) > stage_index(&mut f, &first),
        "and stays below it in the stage's own z-order, so the shared bucket \
         still draws the incoming window on top"
    );
    assert!(
        f.state()
            .visually_fullscreen_windows_on(&output)
            .contains(&second),
        "and the incoming window survives the cull"
    );

    f.state().exit_fullscreen_on(&output);
}

fn stage_index(f: &mut Fixture, window: &Window) -> usize {
    f.state()
        .stage
        .windows()
        .position(|w| w.client() == Some(window))
        .expect("the window is stage-mapped")
}

#[test]
fn a_re_entered_fullscreen_drops_the_exit_freeze_cover() {
    let mut f = Fixture::with_config(config(
        "[[window_rules]]\napp_id = \"p\"\npinned_to_screen = true\n",
    ));
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "p", (400, 300));
    let window = window_by_app_id(&mut f, "p").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);

    f.state().exit_fullscreen_on(&output);
    assert_eq!(
        f.state().frozen_fullscreen_cover(&output),
        Some(eid),
        "the exit's freeze holds the fullscreen picture across the output"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    assert!(
        f.state().window_animations.start_held(eid),
        "precondition: nothing released the freeze, so only the reseed can drop \
         the cover"
    );
    assert_eq!(
        f.state().frozen_fullscreen_cover(&output),
        None,
        "the picture that covered the output has been reseeded to the windowed \
         rect, so the scene behind it must draw"
    );
    assert_eq!(
        chrome_alpha(&mut f, &window),
        0.0,
        "but it is still the bare fullscreen picture it was frozen as — a bar, a \
         border and a shadow must not pop onto a frame that has not moved"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_cross_output_fullscreen_drops_the_cover_on_the_output_it_left() {
    let mut f = Fixture::new();
    let first = f.add_output(1, (1920, 1080));
    let second = f.add_output(2, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().enter_fullscreen(&window, Some(first.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    assert!(f.state().is_output_visually_fullscreen(&first));

    f.state().enter_fullscreen(&window, Some(second.clone()));
    assert!(
        f.state().window_animations.start_held(eid),
        "precondition: nothing released the freeze the teardown armed"
    );
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some(second.name().as_str()),
        "precondition: the window is fullscreen on the other monitor now"
    );
    assert_eq!(
        f.state().frozen_fullscreen_cover(&first),
        None,
        "so the monitor it left is covered by nothing and must draw its scene"
    );
    assert!(!f.state().is_output_visually_fullscreen(&first));

    f.state().exit_fullscreen_on(&second);
}

#[test]
fn a_frozen_fullscreen_enter_keeps_its_pinned_bucket() {
    let mut f = Fixture::with_config(config(
        "[[window_rules]]\napp_id = \"p\"\npinned_to_screen = true\n",
    ));
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "p", (400, 300));
    let window = window_by_app_id(&mut f, "p").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    assert!(f.state().is_pinned(&window), "the window pinned via rule");
    tick_until_settled(&mut f);

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    assert!(
        f.state().window_animations.start_held(eid),
        "the enter waits for the client to redraw fullscreen"
    );
    assert!(
        !f.state().is_pinned(&window),
        "the stage unpinned the instant the action ran"
    );
    assert!(
        f.state().pinned_picture_of(Some(eid), &window),
        "but the picture on screen is still the pinned one"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    assert!(
        !f.state().pinned_picture_of(Some(eid), &window),
        "the fullscreen redraw is not, and takes the bucket with it"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_frozen_resize_that_moves_off_screen_is_still_drawn() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (200, 200), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state()
        .animate_window_geometry(&window, Size::from((900, 700)), None);
    f.state().map_window(window.clone(), (6000, 6000), false);
    assert!(f.state().window_animations.start_held(eid), "frozen");

    let bbox = f
        .state()
        .window_bbox_with_popups(&window)
        .expect("the window is stage-mapped");
    assert!(
        !f.state().canvas_rect_drawable(bbox),
        "the live rect has left every viewport"
    );
    let culled = f.state().window_cull_rect(Some(eid), bbox);
    assert!(
        f.state().canvas_rect_drawable(culled),
        "but the picture on screen has not, so the frame must still draw it"
    );
}

#[test]
fn a_sub_threshold_resize_carries_no_request() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let committed = window.geometry().size;
    f.state().animate_window_geometry(
        &window,
        Size::from((committed.w + 10, committed.h + 3)),
        None,
    );
    assert!(
        !f.state().window_animations.start_held(eid),
        "a resize this small has nothing worth waiting for"
    );
    tick_until_settled(&mut f);

    f.state()
        .animate_window_geometry(&window, Size::from((committed.w + 11, committed.h)), None);
    assert!(
        f.state().window_animations.start_held(eid),
        "one pixel more is a real resize, and freezes like one"
    );
}

#[test]
fn a_fullscreen_exit_during_the_enter_freeze_keeps_the_windowed_chrome() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state()
        .stage
        .set_restore_size(&window, Size::from((520, 380)));

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    let generation = f.state().window_animations.generation_of(eid);
    assert!(
        f.state().window_animations.start_held(eid),
        "the enter waits for the client to redraw fullscreen"
    );
    assert!(
        !f.state().chrome_fullscreen(&window),
        "the picture on screen is still the windowed one"
    );

    f.state().exit_fullscreen_on(&output);
    assert!(
        f.state().window_animations.generation_of(eid) > generation,
        "restoring a size the client does not have is a new request"
    );
    assert!(
        !f.state().chrome_fullscreen(&window),
        "the frame never became fullscreen, so it keeps its chrome"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
}

#[test]
fn a_frozen_entry_asks_for_no_redraw_but_keeps_ticking() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    let base = Instant::now();
    f.state().tick_window_animations_at(TICK, base);
    assert!(
        f.state().window_animations.start_held(eid),
        "the fit froze the window"
    );

    f.state().redraws_needed.clear();
    f.state().tick_window_animations_at(TICK, base);
    assert!(
        f.state().redraws_needed.is_empty(),
        "a frozen tick composes nothing new"
    );
    assert!(
        f.state().output_has_active_animations(&output),
        "but the entry still keeps the loop awake, or its budget could never expire"
    );

    let past = base + PAST_HOLD;
    f.state().tick_window_animations_at(TICK, past);
    assert!(
        !f.state().redraws_needed.is_empty(),
        "the tick that unfreezes the window marks its output"
    );
}

#[test]
fn a_same_size_request_never_freezes() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let committed = window.geometry().size;
    f.state().animate_window_geometry(&window, committed, None);
    f.state().map_window(window.clone(), (700, 300), false);
    assert!(
        !f.state().window_animations.start_held(eid),
        "an already-satisfied request has nothing to wait for"
    );
    tick_until_settled(&mut f);
}

#[test]
fn a_request_carrying_retarget_refreezes_and_bumps_the_generation() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    let first = f.state().window_animations.generation_of(eid).unwrap();
    let base = Instant::now();
    for _ in 0..4 {
        f.state().tick_window_animations_at(TICK, base);
    }
    seed_resize_capture(&mut f, eid);

    f.state()
        .animate_window_geometry(&window, Size::from((900, 700)), None);
    let second = f.state().window_animations.generation_of(eid).unwrap();
    assert!(
        second > first,
        "the new request invalidates the old capture ({first} -> {second})"
    );
    assert!(
        f.state().window_animations.start_held(eid),
        "and it waits for the client's redraw of the new size"
    );
    let counters = f.state().debug_counters();
    assert_eq!(
        counters["resize_captures"], 0,
        "the superseded request's capture went with it"
    );
    assert_eq!(
        counters["resize_crossfades"], 0,
        "as would any overlay for the leg that no longer exists — that half needs \
         a renderer, so only the capture is pinned here"
    );
}

#[test]
fn an_off_screen_freeze_drops_its_entry_and_its_capture() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    let base = Instant::now();
    f.state().tick_window_animations_at(TICK, base);
    assert!(
        f.state().window_animations.start_held(eid),
        "the fit froze the window"
    );
    seed_resize_capture(&mut f, eid);

    f.state().set_camera(Point::from((100_000.0, 100_000.0)));
    f.state().update_output_from_camera();
    f.state().tick_window_animations_at(TICK, base);

    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the frozen entry instant-completed off-screen"
    );
    let counters = f.state().debug_counters();
    assert_eq!(
        counters["resize_captures"], 0,
        "nothing stays stashed for a leg that will never run"
    );
    assert_eq!(counters["resize_crossfades"], 0, "overlay is backend-gated");

    let w = f.client(id).window(&surface);
    w.set_size(1896, 1056);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the late commit revived nothing"
    );
    let counters = f.state().debug_counters();
    assert_eq!(counters["resize_captures"], 0);
    assert_eq!(counters["resize_crossfades"], 0);
}

#[test]
fn conversion_mid_freeze_drops_the_crossfade_with_the_entry() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    std::fs::write(
        tmp.path().join("myapp.desktop"),
        "[Desktop Entry]\nType=Application\nName=myapp\nExec=myapp\n",
    )
    .unwrap();
    f.state().desktop_entry_cache = Some(DesktopEntryCache::new(vec![tmp.path().to_path_buf()]));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "myapp", (400, 300));
    let window = window_by_app_id(&mut f, "myapp").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    f.state().fit_window(&window);
    f.state().tick_window_animations_at(TICK, Instant::now());
    assert!(
        f.state().window_animations.start_held(eid),
        "the fit froze the window"
    );
    seed_resize_capture(&mut f, eid);

    f.state().execute_action(&Action::SuspendWindow);
    f.client(id).window(&surface).destroy();
    f.roundtrip(id);
    f.dispatch();

    assert!(
        f.state()
            .stage
            .window_by_id(eid)
            .is_some_and(|w| w.suspended().is_some()),
        "the stand-in inherited the frozen window's id — no sweep will collect it"
    );
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the conversion dropped the frozen chase"
    );
    let counters = f.state().debug_counters();
    assert_eq!(
        counters["resize_captures"], 0,
        "and the content captured for its crossfade"
    );
    assert_eq!(counters["resize_crossfades"], 0, "overlay is backend-gated");

    let sid = f
        .state()
        .stage
        .windows()
        .find_map(|w| w.suspended().map(|s| s.id));
    if let Some(sid) = sid {
        f.state().dismiss_suspended(sid);
    }
}

#[test]
fn an_open_entry_over_a_frozen_resize_drops_the_crossfade() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    f.state().tick_window_animations_at(TICK, Instant::now());
    assert!(
        f.state().window_animations.start_held(eid),
        "the fit froze the window"
    );
    seed_resize_capture(&mut f, eid);

    f.state().start_window_open_animation(&window);
    assert!(
        !f.state().window_animations.start_held(eid),
        "the open entry replaced the frozen chase"
    );
    assert_eq!(
        f.state().debug_counters()["resize_captures"],
        0,
        "and its captured content went with it"
    );
    tick_until_settled(&mut f);
}

#[test]
fn a_resize_bake_carries_one_texel_per_drawn_pixel() {
    for scale in [1.0, 1.5, 2.0] {
        for zoom in [1.0, 0.75, 0.5, 0.2] {
            let mut f = Fixture::new();
            let output = f.add_output(1, (1920, 1080));
            output.change_current_state(
                None,
                None,
                Some(smithay::output::Scale::Fractional(scale)),
                None,
            );
            let id = f.add_client();
            let _surface = map_window(&mut f, id, "a", (800, 600));
            let window = window_by_app_id(&mut f, "a").unwrap();
            reset_view(&mut f);
            f.state().with_output_state(|os| os.zoom = zoom);
            f.state().update_output_from_camera();
            f.state().map_window(window.clone(), (100, 100), false);
            let eid = element_id(&mut f, &window);
            tick_until_settled(&mut f);

            let captured = crate::state::output_logical_size(&output);
            let seed = Rectangle::new(
                Point::from((100.0, 100.0)),
                Size::from((captured.w as f64 / zoom, captured.h as f64 / zoom)),
            );
            f.state().begin_geometry_animation_seeded(
                &window,
                seed,
                crate::state::window_animation::AnimSpace::Canvas,
                Some(Size::from((800, 600))),
                crate::state::window_animation::GeometryRole::FullscreenExit {
                    output: output.name(),
                },
                crate::state::window_animation::ContentPolicy::Cap,
                None,
            );

            let visual = f
                .state()
                .window_animations
                .geometry_visual_rect(eid)
                .expect("the exit seeded a frozen entry");
            let texels = captured.w as f64 * f.state().resize_bake_scale(&window, eid, captured);
            let drawn = visual.size.w * zoom * scale;
            assert!(
                (texels / drawn - 1.0).abs() < 1e-6,
                "scale {scale}, zoom {zoom}: baked {texels:.0} texels for {drawn:.0} \
                 drawn px"
            );
        }
    }
}

#[test]
fn a_close_bake_never_rasterizes_below_logical_resolution() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    let rect = Rectangle::new(Point::from((100, 100)), Size::from((400, 300))).to_f64();

    f.state().with_output_state(|os| os.zoom = 0.5);
    f.state().update_output_from_camera();
    assert_eq!(
        f.state().flatten_scale_for_canvas_rect(&window, rect),
        1.0,
        "zoomed out, the floor holds the bake at logical resolution"
    );

    output.change_current_state(
        None,
        None,
        Some(smithay::output::Scale::Fractional(2.0)),
        None,
    );
    f.state().with_output_state(|os| os.zoom = 1.0);
    f.state().update_output_from_camera();
    assert_eq!(
        f.state().flatten_scale_for_canvas_rect(&window, rect),
        2.0,
        "above the floor the rect's render scale is used as-is"
    );

    let off_screen =
        Rectangle::new(Point::from((100_000, 100_000)), Size::from((400, 300))).to_f64();
    assert_eq!(
        f.state().flatten_scale_for_canvas_rect(&window, off_screen),
        1.0,
        "a rect no output shows falls back to the same floor"
    );
}

#[test]
fn an_adopted_slot_is_never_frozen() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let (_sid, cid, surface) = arrange_pending_relaunch(&mut f, &tmp);
    let w = f.client(cid).window(&surface);
    w.set_size(300, 200);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(cid);

    let adopted = window_by_app_id(&mut f, "myapp").expect("adopted the slot");
    let eid = element_id(&mut f, &adopted);
    assert!(
        !f.state().window_animations.start_held(eid),
        "a Stretch entry never start-holds"
    );
}

fn fullscreen_away_from_home(f: &mut Fixture) -> (ClientId, ClientSurface, Window) {
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(f, id, "fs", (800, 600));
    let window = window_by_app_id(f, "fs").unwrap();
    reset_view(f);
    f.state().set_camera(Point::from((5000.0, 5000.0)));
    f.state().update_output_from_camera();

    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);
    super::adopt_last_configure(f, id, &surface);
    tick_until_settled(f);

    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);
    (id, surface, window)
}

#[test]
fn home_toggle_leaves_fullscreen_instantly() {
    let mut f = Fixture::new();
    let (_id, _surface, window) = fullscreen_away_from_home(&mut f);
    let eid = element_id(&mut f, &window);
    seed_resize_capture(&mut f, eid);

    f.state().execute_action(&Action::HomeToggle);

    assert!(
        !f.state().stage.is_fullscreen(&window),
        "the action left fullscreen"
    );
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "leaving no geometry entry to play out over the snapped camera"
    );
    assert_eq!(
        chrome_alpha(&mut f, &window),
        1.0,
        "so the windowed chrome is already back, with no frozen picture holding it off"
    );
    assert_eq!(
        f.state().debug_counters()["resize_captures"],
        0,
        "and no content stashed for the crossfade that never runs"
    );
    assert!(
        f.state().camera_target().is_none() && f.state().zoom_target().is_none(),
        "the camera half stays the instant snap it always was"
    );
}

#[test]
fn home_toggle_returns_to_fullscreen_instantly() {
    let mut f = Fixture::new();
    let (id, surface, window) = fullscreen_away_from_home(&mut f);

    f.state().execute_action(&Action::HomeToggle);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the trip out left nothing running"
    );

    f.state().execute_action(&Action::HomeToggle);

    assert!(
        f.state().stage.is_fullscreen(&window),
        "the saved fullscreen came back"
    );
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "without a growth leg into the locked viewport"
    );
    assert!(
        f.state().chrome_fullscreen(&window),
        "and with the fullscreen look already on screen"
    );
}

#[test]
fn home_toggle_after_a_pre_exited_fullscreen_is_instant() {
    let mut f = Fixture::new();
    let (_id, _surface, window) = fullscreen_away_from_home(&mut f);
    let output = f.state().active_output().unwrap();

    f.state().pre_exited_fullscreen = Some(window.clone());
    f.state().exit_fullscreen_on(&output);
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "the pre-exit armed a shrink leg"
    );

    f.state().execute_action(&Action::HomeToggle);

    assert_eq!(
        f.state().window_animations.len(),
        0,
        "which the snap took down with it"
    );
    assert_eq!(
        chrome_alpha(&mut f, &window),
        1.0,
        "leaving the windowed picture on screen, not a frozen fullscreen one"
    );
}

#[test]
fn toggle_fullscreen_still_animates() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (800, 600));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    tick_until_settled(&mut f);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    f.state().execute_action(&Action::ToggleFullscreen);
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "entering fullscreen animates"
    );
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);

    f.state().execute_action(&Action::ToggleFullscreen);
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "and so does leaving it"
    );
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
}

#[test]
fn send_to_output_moves_a_fullscreen_window_instantly() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let eid = element_id(&mut f, &window);

    f.state().enter_fullscreen(&window, Some(out1));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    seed_resize_capture(&mut f, eid);

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));

    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some(out2.name().as_str()),
        "the window moved monitor"
    );
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "with no geometry entry left by either half of the handover"
    );
    assert_eq!(
        f.state().debug_counters()["resize_captures"],
        0,
        "and no content stashed for a leg that never runs"
    );
    assert!(
        f.state().chrome_fullscreen(&window),
        "and no windowed chrome flashing over the move"
    );
}

#[test]
fn send_to_output_moves_a_canvas_window_instantly() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    crate::state::output_state(&out2).camera = Point::from((5000.0, 5000.0));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    tick_until_settled(&mut f);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));

    assert_eq!(
        f.state().output_for_window(&window).map(|o| o.name()),
        Some(out2.name()),
        "the window moved monitor"
    );
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "without arming a move leg"
    );
}

#[test]
fn pin_toggle_animates_the_space_flip_in_both_directions() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().with_output_state(|os| os.zoom = 0.5);
    f.state().update_output_from_camera();
    tick_until_settled(&mut f);
    let eid = element_id(&mut f, &window);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    seed_resize_capture(&mut f, eid);
    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(f.state().is_pinned(&window), "the window pinned");
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "pinning armed an entry to play the space flip over"
    );
    assert_eq!(
        f.state().debug_counters()["resize_captures"],
        0,
        "and dropped the content stashed for a resize that isn't happening"
    );
    tick_until_settled(&mut f);

    seed_resize_capture(&mut f, eid);
    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(!f.state().is_pinned(&window), "the window unpinned");
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "and unpinning armed one too"
    );
    assert_eq!(
        f.state().debug_counters()["resize_captures"],
        0,
        "with the stash dropped again"
    );
}

fn fit_target_camera(f: &mut Fixture, window: &Window) -> Point<f64, Logical> {
    let usable = f.state().get_usable_area();
    let usable_center: Point<f64, Logical> = Point::from((
        usable.loc.x as f64 + usable.size.w as f64 / 2.0,
        usable.loc.y as f64 + usable.size.h as f64 / 2.0,
    ));
    let visual_center = f.state().window_visual_center(window).unwrap();
    Point::from((
        visual_center.x - usable_center.x,
        visual_center.y - usable_center.y,
    ))
}

#[test]
fn a_fit_on_an_off_center_window_parks_its_pan_until_the_ack() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let want_camera = fit_target_camera(&mut f, &window);
    assert!(
        dist(want_camera, Point::from((0.0, 0.0))) > 50.0,
        "the fixture must actually be off-center, or a zero-length pan would \
         pass this test whether or not it ever ran"
    );

    f.state().fit_window(&window);
    assert!(
        f.state().window_animations.start_held(eid),
        "the resize is well above the sub-threshold floor, so it freezes"
    );
    assert!(
        f.state().camera_target().is_none(),
        "the pan is parked behind the freeze, not armed at the action"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    assert!(
        f.state().camera_target().is_none(),
        "the ack alone does not arm it — a window-animation tick has to see \
         the release"
    );

    f.state().tick_window_animations(TICK);
    let camera_target = f.state().camera_target();
    assert!(
        camera_target.is_some_and(|c| dist(c, want_camera) < 1e-6),
        "the released pan lands on the fit's own destination, got \
         {camera_target:?} want {want_camera:?}"
    );
}

#[test]
fn a_fit_that_is_never_acked_parks_its_pan_until_the_degrade() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let want_camera = fit_target_camera(&mut f, &window);

    f.state().fit_window(&window);
    assert!(
        f.state().camera_target().is_none(),
        "parked behind the freeze"
    );

    let base = Instant::now();
    for _ in 0..30 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(
        f.state().window_animations.start_held(eid),
        "still frozen — nothing has acked"
    );
    assert!(
        f.state().camera_target().is_none(),
        "still parked while the freeze holds"
    );

    let past = base + PAST_HOLD;
    f.state().tick_window_animations_at(TICK, past);
    assert!(
        !f.state().window_animations.start_held(eid),
        "the budget expiring degrades the leg"
    );
    let camera_target = f.state().camera_target();
    assert!(
        camera_target.is_some_and(|c| dist(c, want_camera) < 1e-6),
        "the degrade releases the parked pan too, got {camera_target:?} want \
         {want_camera:?}"
    );
}

#[test]
fn a_second_fit_supersedes_the_first_fits_parked_pan() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let first = map_window(&mut f, id, "a", (400, 300));
    let second = map_window(&mut f, id, "b", (400, 300));
    let w1 = window_by_app_id(&mut f, "a").unwrap();
    let w2 = window_by_app_id(&mut f, "b").unwrap();
    reset_view(&mut f);
    f.state().map_window(w1.clone(), (100, 100), false);
    f.state().map_window(w2.clone(), (1300, 700), false);
    tick_until_settled(&mut f);

    let superseded = fit_target_camera(&mut f, &w1);
    f.state().fit_window(&w1);
    let want_camera = fit_target_camera(&mut f, &w2);
    assert!(
        dist(superseded, want_camera) > 50.0,
        "the two fits must aim somewhere different, or the camera assertion \
         below passes whichever pan wins"
    );
    f.state().fit_window(&w2);
    let (eid1, eid2) = (element_id(&mut f, &w1), element_id(&mut f, &w2));
    assert!(
        f.state().window_animations.start_held(eid1)
            && f.state().window_animations.start_held(eid2),
        "precondition: both fits froze, so both had a pan to park"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &first);
    f.state().tick_window_animations(TICK);
    assert!(
        f.state().camera_target().is_none(),
        "the first fit's pan belongs to an action the second one superseded"
    );

    super::adopt_last_configure(&mut f, id, &second);
    f.state().tick_window_animations(TICK);
    let camera_target = f.state().camera_target();
    assert!(
        camera_target.is_some_and(|c| dist(c, want_camera) < 1e-6),
        "the camera lands on the window that was fitted last, got \
         {camera_target:?} want {want_camera:?}"
    );
}

#[test]
fn a_sub_threshold_fit_arms_its_pan_immediately() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    assert!(
        !f.state().window_animations.start_held(eid),
        "a sub-threshold resize has nothing to freeze over"
    );
    assert!(
        f.state().camera_target().is_some(),
        "with no freeze to wait on, the pan arms immediately instead of parking"
    );
}

#[test]
fn a_camera_move_during_a_fit_freeze_drops_the_parked_pan() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    assert!(
        f.state().camera_target().is_none(),
        "parked behind the freeze"
    );

    let moved_to = Point::from((123.0, 45.0));
    f.state().set_camera(moved_to);

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    f.state().tick_window_animations(TICK);

    assert!(
        f.state().camera_target().is_none(),
        "the parked pan is dropped, not applied over the user's move"
    );
    assert_eq!(
        f.state().camera(),
        moved_to,
        "and the camera is left exactly where the user put it"
    );
}

#[test]
fn fullscreen_mid_fit_freeze_supersedes_the_parked_pan() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    assert!(
        f.state().camera_target().is_none(),
        "parked behind the fit's freeze"
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    assert!(
        f.state().window_animations.start_held(eid),
        "the entry is still frozen, now on the fullscreen request"
    );

    f.state().exit_fullscreen_on(&output);
    assert!(
        !f.state().is_output_fullscreen(&output),
        "back out before ever acking either configure"
    );

    let base = Instant::now();
    for _ in 0..30 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(
        f.state().window_animations.start_held(eid),
        "still frozen — nothing has acked"
    );
    let past = base + PAST_HOLD;
    f.state().tick_window_animations_at(TICK, past);
    assert!(
        !f.state().window_animations.start_held(eid),
        "the budget expiring degrades the leg"
    );

    assert!(
        f.state().camera_target().is_none(),
        "the fit's pan never lands once fullscreen has superseded its freeze"
    );
}

#[test]
fn cancelling_a_frozen_fit_drops_its_parked_pan() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    assert!(
        f.state().camera_target().is_none(),
        "parked behind the freeze"
    );

    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(f.state().is_pinned(&window), "the toggle pinned the window");
    assert!(
        f.state().camera_target().is_none(),
        "cancelling took the geometry entry — and the pan parked on it — down \
         with it, so nothing was handed back"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    tick_until_settled(&mut f);
    assert!(
        f.state().camera_target().is_none(),
        "no late pan lands for a freeze that was cancelled, not released"
    );
}

#[test]
fn a_resize_drag_ends_the_entry_it_fights() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Right));
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "precondition: the nudge armed a chase"
    );

    let pos = f.state().stage.position_of_i32(&window).unwrap();
    let grab_at = Point::from((pos.x as f64 + 390.0, pos.y as f64 + 150.0));
    assert!(f.state().try_start_gesture_resize(grab_at, false));
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "installing the grab alone leaves the chase alone"
    );

    motion(&mut f, grab_at + Point::from((40.0, 0.0)));
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the first resizing motion ended the chase it was fighting"
    );
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_none(),
        "nothing overrides the live rect any more, so the window tracks the drag"
    );
    end_grab(&mut f);
}

#[test]
fn a_stand_in_drag_ends_the_entry_it_fights() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    reset_view(&mut f);
    f.skip_baseline_check();
    let sid = f
        .state()
        .insert_suspended_for_test(1, (200, 200), Size::from((300, 200)), "n", "N");
    let element = standin_element(&mut f, sid);

    f.state().map_window(element.clone(), (900, 200), false);
    f.state().animate_element_move_from(
        &element,
        asciiwm::canvas::CanvasLoc::from((200, 200)),
        None,
    );
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "precondition: the slide armed an entry"
    );

    let grab_at = Point::from((1000.0, 300.0));
    assert!(f.state().try_start_gesture_move(grab_at, false));
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "installing the grab alone leaves the slide alone"
    );

    motion(&mut f, grab_at + Point::from((60.0, 20.0)));
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the first moving motion ended the slide it was fighting"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&element),
        Some(Point::from((960, 220))),
        "and the stand-in tracks the finger from its stage position"
    );
    end_grab(&mut f);
}

#[test]
fn a_drag_interrupting_a_fit_still_lands_its_parked_pan() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    assert!(
        f.state().camera_target().is_none(),
        "precondition: the fit parked its pan behind the freeze"
    );

    let pos = f.state().stage.position_of_i32(&window).unwrap();
    let grab_at = Point::from((pos.x as f64 + 100.0, pos.y as f64 + 100.0));
    assert!(f.state().try_start_gesture_move(grab_at, false));
    motion(&mut f, grab_at + Point::from((50.0, 20.0)));

    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the drag ended the fit's entry"
    );
    assert!(
        f.state().camera_target().is_some(),
        "the pan parked on that entry still lands — the drag took the window \
         away from the fit, not the view"
    );
    end_grab(&mut f);
}

#[test]
fn a_fit_lands_its_parked_pan_on_a_commit_under_a_grab_on_its_own_window() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    let want_camera = fit_target_camera(&mut f, &window);
    f.state().fit_window(&window);
    assert!(
        f.state().camera_target().is_none(),
        "precondition: the fit parked its pan behind the freeze"
    );

    let pos = f.state().stage.position_of_i32(&window).unwrap();
    let grab_at = Point::from((pos.x as f64 + 100.0, pos.y as f64 + 100.0));
    assert!(f.state().try_start_gesture_move(grab_at, false));
    assert!(
        f.state().window_animations.start_held(eid),
        "precondition: a press with no motion leaves the freeze standing"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    f.state().tick_window_animations(TICK);

    let camera_target = f.state().camera_target();
    assert!(
        camera_target.is_some_and(|c| dist(c, want_camera) < 1e-6),
        "the drag holding the fitted window inherits its pan, got \
         {camera_target:?} want {want_camera:?}"
    );
    end_grab(&mut f);
}

#[test]
fn a_grab_on_another_window_holds_back_a_fits_parked_pan() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    map_window(&mut f, id, "b", (400, 300));
    let fitted = window_by_app_id(&mut f, "a").unwrap();
    let other = window_by_app_id(&mut f, "b").unwrap();
    reset_view(&mut f);
    f.state().map_window(fitted.clone(), (600, 400), false);
    f.state().map_window(other.clone(), (1300, 700), false);
    tick_until_settled(&mut f);

    let want_camera = fit_target_camera(&mut f, &fitted);
    f.state().fit_window(&fitted);
    assert!(
        f.state().camera_target().is_none(),
        "precondition: the fit parked its pan behind the freeze"
    );

    assert!(
        f.state()
            .try_start_gesture_move(Point::from((1400.0, 800.0)), false)
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);

    tick_until_settled(&mut f);
    assert!(
        f.state().camera_target().is_none(),
        "the pan is held back for as long as an unrelated window is held"
    );

    end_grab(&mut f);

    let camera_target = f.state().camera_target();
    assert!(
        camera_target.is_some_and(|c| dist(c, want_camera) < 1e-6),
        "the pan was held back, not consumed, got {camera_target:?} want \
         {want_camera:?}"
    );
}

#[test]
fn a_client_resize_grab_holds_back_a_fits_parked_pan() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    map_window(&mut f, id, "b", (400, 300));
    let fitted = window_by_app_id(&mut f, "a").unwrap();
    let other = window_by_app_id(&mut f, "b").unwrap();
    reset_view(&mut f);
    f.state().map_window(fitted.clone(), (600, 400), false);
    f.state().map_window(other.clone(), (1300, 700), false);
    tick_until_settled(&mut f);

    let want_camera = fit_target_camera(&mut f, &fitted);
    f.state().fit_window(&fitted);
    assert!(
        f.state().camera_target().is_none(),
        "precondition: the fit parked its pan behind the freeze"
    );

    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    assert!(
        f.state().start_compositor_resize_with_edge(
            &pointer,
            &other,
            Point::from((1690.0, 850.0)),
            BTN_LEFT,
            serial,
            Some(xdg_toplevel::ResizeEdge::Right),
            false,
        ),
        "precondition: the client resize grab installed"
    );
    assert!(
        f.state().interactive_move.is_empty(),
        "precondition: and left no interactive-move entry to be found by"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);

    tick_until_settled(&mut f);
    assert!(
        f.state().camera_target().is_none(),
        "the pan is held back for as long as the resize is held"
    );

    end_grab(&mut f);

    let camera_target = f.state().camera_target();
    assert!(
        camera_target.is_some_and(|c| dist(c, want_camera) < 1e-6),
        "and lands when the resize lets go, got {camera_target:?} want \
         {want_camera:?}"
    );
}

#[test]
fn a_drag_on_one_output_does_not_hold_back_a_pan_staged_for_another() {
    let mut f = Fixture::new();
    let first = f.add_output(1, (1920, 1080));
    let second = f.add_output(2, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    map_window(&mut f, id, "b", (400, 300));
    let fitted = window_by_app_id(&mut f, "a").unwrap();
    let other = window_by_app_id(&mut f, "b").unwrap();
    reset_view(&mut f);
    {
        let mut os = crate::state::output_state(&second);
        os.camera = Point::from((0.0, 0.0));
        os.zoom = 1.0;
    }
    f.state().map_window(fitted.clone(), (600, 400), false);
    f.state().map_window(other.clone(), (1300, 700), false);
    tick_until_settled(&mut f);

    let want_camera = fit_target_camera(&mut f, &fitted);
    f.state().focused_output = Some(second.clone());
    f.state().fit_window(&fitted);
    f.state().focused_output = Some(first.clone());

    assert!(
        f.state()
            .try_start_gesture_move(Point::from((1400.0, 800.0)), false)
    );
    assert_eq!(
        f.state().active_output(),
        Some(first),
        "precondition: the drag leaves the fitted output inactive"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    tick_until_settled(&mut f);

    let camera_target = crate::state::output_state(&second).camera_target;
    assert!(
        camera_target.is_some_and(|c| dist(c, want_camera) < 1e-6),
        "the other output's pan lands while the drag is still held, got \
         {camera_target:?} want {want_camera:?}"
    );
    end_grab(&mut f);
}

#[test]
fn a_move_motion_that_does_not_move_the_window_leaves_the_entry_alone() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    reset_view(&mut f);
    f.skip_baseline_check();
    let sid = f
        .state()
        .insert_suspended_for_test(1, (200, 200), Size::from((300, 200)), "n", "N");
    let element = standin_element(&mut f, sid);

    f.state().map_window(element.clone(), (900, 200), false);
    f.state().animate_element_move_from(
        &element,
        asciiwm::canvas::CanvasLoc::from((200, 200)),
        None,
    );

    let grab_at = Point::from((1000.0, 300.0));
    assert!(f.state().try_start_gesture_move(grab_at, false));

    motion(&mut f, grab_at + Point::from((0.4, 0.4)));
    assert_eq!(
        f.state().stage.position_of_i32(&element),
        Some(Point::from((900, 200))),
        "precondition: sub-pixel motion truncates back to the same position"
    );
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "a motion that moved nothing has taken nothing away from the slide"
    );

    motion(&mut f, grab_at + Point::from((60.0, 20.0)));
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the first motion that does move it ends the slide"
    );
    end_grab(&mut f);
}

#[test]
fn a_resize_motion_that_does_not_resize_the_window_leaves_the_entry_alone() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (400, 300), false);
    tick_until_settled(&mut f);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Right));
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "precondition: the nudge armed a chase"
    );

    let pos = f.state().stage.position_of_i32(&window).unwrap();
    let grab_at = Point::from((pos.x as f64 + 390.0, pos.y as f64 + 150.0));
    assert!(f.state().try_start_gesture_resize(grab_at, false));

    motion(&mut f, grab_at + Point::from((0.5, 0.0)));
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "a motion that drove no new size has taken nothing away from the chase"
    );

    motion(&mut f, grab_at + Point::from((40.0, 0.0)));
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the first motion that does drive the size ends the chase"
    );
    end_grab(&mut f);
}

#[test]
fn a_cluster_drag_ends_the_entry_a_member_fights() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    let member = StageWindow::Client(window.clone());

    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
    let gap = f.state().config.snap_gap as i32;
    f.state()
        .map_window(member.clone(), (800 + gap, 300), false);
    reset_view(&mut f);

    f.state().animate_element_move_from(
        &member,
        asciiwm::canvas::CanvasLoc::from((800 + gap, 700)),
        None,
    );
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "precondition: the member carries a chase"
    );

    let grab_at = Point::from((600.0, 450.0));
    assert!(f.state().try_start_gesture_move(grab_at, true));
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "installing the grab alone leaves the member's chase alone"
    );

    motion(&mut f, grab_at + Point::from((100.0, 50.0)));
    assert_eq!(
        f.state().stage.position_of_i32(&member),
        Some(Point::from((900 + gap, 350))),
        "precondition: the drag repositioned the member"
    );
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "a repositioned member is fought on the same terms as the primary"
    );
    end_grab(&mut f);
    f.state().dismiss_suspended(sid);
}

#[test]
fn a_cluster_resize_ends_the_entry_a_shifted_member_fights() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    let member = StageWindow::Client(window.clone());

    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
    let gap = f.state().config.snap_gap as i32;
    f.state()
        .map_window(member.clone(), (800 + gap, 300), false);
    reset_view(&mut f);

    f.state().animate_element_move_from(
        &member,
        asciiwm::canvas::CanvasLoc::from((800 + gap, 700)),
        None,
    );
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "precondition: the member carries a chase"
    );

    let grab_at = Point::from((700.0, 450.0));
    assert!(f.state().try_start_gesture_resize(grab_at, true));
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "installing the grab alone leaves the member's chase alone"
    );

    motion(&mut f, grab_at + Point::from((100.0, 0.0)));
    assert_eq!(
        f.state().stage.position_of_i32(&member),
        Some(Point::from((900 + gap, 300))),
        "precondition: the cascade shifted the member"
    );
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "a shifted member is fought on the same terms as the resized primary"
    );
    end_grab(&mut f);
    f.state().dismiss_suspended(sid);
}


struct ParkedFollower {
    pid: ClientId,
    primary: Window,
    peid: ElementId,
    fid: ClientId,
    fsurface: ClientSurface,
    follower: Window,
    feid: ElementId,
    seed: Point<i32, Logical>,
}

fn parked_follower(f: &mut Fixture) -> ParkedFollower {
    f.add_output(1, (1920, 1080));

    let pid = f.add_client();
    map_window(f, pid, "primary", (400, 300));
    let primary = window_by_app_id(f, "primary").unwrap();
    reset_view(f);
    f.state().map_window(primary.clone(), (400, 300), false);
    let peid = element_id(f, &primary);
    tick_until_settled(f);

    let fid = f.add_client();
    let fsurface = map_window(f, fid, "follower", (400, 300));
    let follower = window_by_app_id(f, "follower").unwrap();
    f.state().map_window(follower.clone(), (900, 300), false);
    let feid = element_id(f, &follower);
    tick_until_settled(f);

    let committed = primary.geometry().size;
    f.state().animate_window_geometry(
        &primary,
        Size::from((committed.w + 300, committed.h + 300)),
        None,
    );
    assert!(
        f.state().window_animations.start_held(peid),
        "precondition: the primary's resize froze it"
    );

    let seed = f.state().stage.position_of_i32(&follower).unwrap();
    f.state().map_window(follower.clone(), (1200, 300), false);
    f.state()
        .animate_window_move_from(&follower, canvas_loc(seed), Some(peid));

    ParkedFollower {
        pid,
        primary,
        peid,
        fid,
        fsurface,
        follower,
        feid,
        seed,
    }
}

#[test]
fn a_snapped_fits_pushed_neighbour_waits_for_the_fitting_windows_freeze() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let gap = f.state().config.snap_gap as i32;
    let id = f.add_client();

    let psurface = map_window(&mut f, id, "primary", (300, 300));
    let primary = window_by_app_id(&mut f, "primary").unwrap();
    reset_view(&mut f);
    f.state().map_window(primary.clone(), (400, 300), false);
    let peid = element_id(&mut f, &primary);
    tick_until_settled(&mut f);

    map_window(&mut f, id, "neighbour", (300, 300));
    let neighbour = window_by_app_id(&mut f, "neighbour").unwrap();
    f.state()
        .map_window(neighbour.clone(), (700 + gap, 300), false);
    let neid = element_id(&mut f, &neighbour);
    tick_until_settled(&mut f);

    let pre_shift = f.state().stage.position_of_i32(&neighbour).unwrap();

    f.state().fit_window_snapped(&primary);
    assert!(
        f.state().window_animations.start_held(peid),
        "the fit's resize froze the primary"
    );
    for _ in 0..10 {
        f.state().tick_window_animations(TICK);
    }
    assert_eq!(
        f.state()
            .window_animations
            .geometry_visual_rect(neid)
            .unwrap()
            .loc,
        pre_shift.to_f64(),
        "the neighbour stays put while the primary is frozen"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &psurface);
    tick_until_settled(&mut f);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "both the primary and the neighbour converged and pruned together"
    );
}

#[test]
fn an_unfits_pushed_neighbour_waits_for_the_unfitting_windows_freeze() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let gap = f.state().config.snap_gap as i32;
    let id = f.add_client();

    let psurface = map_window(&mut f, id, "primary", (300, 300));
    let primary = window_by_app_id(&mut f, "primary").unwrap();
    reset_view(&mut f);
    f.state().map_window(primary.clone(), (400, 300), false);
    let peid = element_id(&mut f, &primary);
    tick_until_settled(&mut f);

    f.state().fit_window(&primary);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &psurface);
    tick_until_settled(&mut f);
    assert!(
        f.state().stage.is_fit(&primary),
        "precondition: the primary is fit"
    );

    let fit_pos = f.state().stage.position_of_i32(&primary).unwrap();
    let fit_size = primary.geometry().size;
    map_window(&mut f, id, "neighbour", (300, 300));
    let neighbour = window_by_app_id(&mut f, "neighbour").unwrap();
    f.state().map_window(
        neighbour.clone(),
        (fit_pos.x + fit_size.w + gap, fit_pos.y),
        false,
    );
    let neid = element_id(&mut f, &neighbour);
    tick_until_settled(&mut f);

    let pre_shift = f.state().stage.position_of_i32(&neighbour).unwrap();

    f.state().unfit_window_snapped(&primary);
    assert!(
        f.state().window_animations.start_held(peid),
        "the unfit's shrink froze the primary"
    );
    for _ in 0..10 {
        f.state().tick_window_animations(TICK);
    }
    assert_eq!(
        f.state()
            .window_animations
            .geometry_visual_rect(neid)
            .unwrap()
            .loc,
        pre_shift.to_f64(),
        "the neighbour waits through the unfit's freeze too"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &psurface);
    f.double_roundtrip(id);
    tick_until_settled(&mut f);
    assert_eq!(f.state().window_animations.len(), 0);
}

#[test]
fn a_follower_releases_at_the_degrade_deadline_with_the_entry_it_waits_on() {
    let mut f = Fixture::new();
    let ParkedFollower {
        peid, feid, seed, ..
    } = parked_follower(&mut f);

    let base = Instant::now();
    for _ in 0..20 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(f.state().window_animations.start_held(peid), "still frozen");
    assert_eq!(
        f.state()
            .window_animations
            .geometry_visual_rect(feid)
            .unwrap()
            .loc,
        seed.to_f64(),
        "still parked while the primary is frozen"
    );

    let past = base + PAST_HOLD;
    f.state().tick_window_animations_at(TICK, past);
    assert!(
        !f.state().window_animations.start_held(peid),
        "the primary's budget expired"
    );
    for _ in 0..5 {
        f.state().tick_window_animations_at(TICK, past);
    }
    let after = f
        .state()
        .window_animations
        .geometry_visual_rect(feid)
        .map_or(seed.to_f64(), |r| r.loc);
    assert!(
        after.x != seed.x as f64,
        "the follower released the same tick the primary's freeze degraded"
    );
}

#[test]
fn a_frozen_follower_runs_both_budgets_concurrently() {
    let mut f = Fixture::new();
    let ParkedFollower {
        peid,
        feid,
        follower,
        seed,
        ..
    } = parked_follower(&mut f);

    let committed = follower.geometry().size;
    f.state().animate_window_geometry(
        &follower,
        Size::from((committed.w + 300, committed.h + 300)),
        None,
    );
    assert!(
        f.state().window_animations.start_held(feid),
        "precondition: the follower froze on its own resize"
    );
    f.state()
        .animate_window_move_from(&follower, canvas_loc(seed), Some(peid));
    assert!(
        f.state().window_animations.start_held(feid),
        "precondition: a position-only push leaves that freeze in place"
    );

    let base = Instant::now();
    f.state().tick_window_animations_at(TICK, base);
    let past = base + PAST_HOLD;
    f.state().tick_window_animations_at(TICK, past);
    assert!(
        !f.state().window_animations.start_held(peid),
        "the primary's budget expired"
    );
    assert!(
        !f.state().window_animations.start_held(feid),
        "and the follower's ran alongside it, rather than starting only now"
    );
}

#[test]
fn a_parked_follower_keeps_fading_in() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let pid = f.add_client();
    map_window(&mut f, pid, "primary", (400, 300));
    let primary = window_by_app_id(&mut f, "primary").unwrap();
    reset_view(&mut f);
    f.state().map_window(primary.clone(), (400, 300), false);
    let peid = element_id(&mut f, &primary);
    tick_until_settled(&mut f);

    let committed = primary.geometry().size;
    f.state().animate_window_geometry(
        &primary,
        Size::from((committed.w + 300, committed.h + 300)),
        None,
    );
    assert!(
        f.state().window_animations.start_held(peid),
        "precondition: the primary's resize froze it"
    );

    let fid = f.add_client();
    map_window(&mut f, fid, "follower", (400, 300));
    let follower = window_by_app_id(&mut f, "follower").unwrap();
    f.state().map_window(follower.clone(), (900, 300), false);
    let feid = element_id(&mut f, &follower);
    let seed = f.state().stage.position_of_i32(&follower).unwrap();
    f.state().map_window(follower.clone(), (1200, 300), false);
    f.state()
        .animate_window_move_from(&follower, canvas_loc(seed), Some(peid));

    let base = Instant::now();
    for _ in 0..4 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(
        f.state().window_animations.start_held(peid),
        "the primary is still frozen"
    );
    let visual = f
        .state()
        .window_animations
        .geometry_visual_rect(feid)
        .unwrap();
    assert_eq!(
        visual.loc,
        seed.to_f64(),
        "the follower is still parked where it was pushed from"
    );
    let size = follower.geometry().size.to_f64();
    assert!(
        f.state().animated_visual(feid, visual.loc, size).alpha > 0.0,
        "but it kept arriving while parked, rather than being held invisible"
    );
}

#[test]
fn a_follower_advances_immediately_when_the_named_entry_never_freezes() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let pid = f.add_client();
    map_window(&mut f, pid, "primary", (400, 300));
    let primary = window_by_app_id(&mut f, "primary").unwrap();
    reset_view(&mut f);
    f.state().map_window(primary.clone(), (400, 300), false);
    let peid = element_id(&mut f, &primary);
    tick_until_settled(&mut f);

    let committed = primary.geometry().size;
    f.state().animate_window_geometry(&primary, committed, None);
    assert!(
        !f.state().window_animations.start_held(peid),
        "an equal-size request never freezes"
    );

    let fid = f.add_client();
    map_window(&mut f, fid, "follower", (400, 300));
    let follower = window_by_app_id(&mut f, "follower").unwrap();
    f.state().map_window(follower.clone(), (900, 300), false);
    let feid = element_id(&mut f, &follower);
    tick_until_settled(&mut f);

    let seed = f.state().stage.position_of_i32(&follower).unwrap();
    f.state().map_window(follower.clone(), (1200, 300), false);
    f.state()
        .animate_window_move_from(&follower, canvas_loc(seed), Some(peid));

    f.state().tick_window_animations(TICK);
    let after = f
        .state()
        .window_animations
        .geometry_visual_rect(feid)
        .unwrap()
        .loc;
    assert!(
        after.x > seed.x as f64,
        "nothing to wait on, so the follower moved on the very first tick"
    );
}

#[test]
fn cancelling_the_entry_a_follower_waits_on_releases_it() {
    let mut f = Fixture::new();
    let ParkedFollower { primary, .. } = parked_follower(&mut f);

    f.state().cancel_window_animation(&primary);

    tick_until_settled(&mut f);
    assert_eq!(f.state().window_animations.len(), 0);
}

#[test]
fn a_follower_stays_parked_through_a_second_freeze_on_the_entry_it_waits_on() {
    let mut f = Fixture::new();
    let ParkedFollower {
        primary,
        peid,
        feid,
        seed,
        ..
    } = parked_follower(&mut f);

    for _ in 0..5 {
        f.state().tick_window_animations(TICK);
    }
    assert_eq!(
        f.state()
            .window_animations
            .geometry_visual_rect(feid)
            .unwrap()
            .loc,
        seed.to_f64(),
        "parked through the first freeze"
    );

    let committed = primary.geometry().size;
    f.state().animate_window_geometry(
        &primary,
        Size::from((committed.w + 400, committed.h + 400)),
        None,
    );
    assert!(
        f.state().window_animations.start_held(peid),
        "refroze on the second request"
    );

    for _ in 0..5 {
        f.state().tick_window_animations(TICK);
    }
    assert_eq!(
        f.state()
            .window_animations
            .geometry_visual_rect(feid)
            .unwrap()
            .loc,
        seed.to_f64(),
        "still parked — no early break-away across the second freeze"
    );
}

#[test]
fn a_follower_proceeds_once_start_open_overwrites_the_entry_it_waits_on() {
    let mut f = Fixture::new();
    let ParkedFollower {
        primary,
        feid,
        seed,
        ..
    } = parked_follower(&mut f);

    f.state().start_window_open_animation(&primary);
    f.state().tick_window_animations(TICK);
    let after = f
        .state()
        .window_animations
        .geometry_visual_rect(feid)
        .unwrap()
        .loc;
    assert!(
        after.x > seed.x as f64,
        "the follower released the moment the wait stopped resolving"
    );

    tick_until_settled(&mut f);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "both the remapped primary and the follower converged"
    );
}

#[test]
fn a_follower_proceeds_once_a_dead_clients_entry_is_swept() {
    let mut f = Fixture::new();
    let ParkedFollower {
        pid, feid, seed, ..
    } = parked_follower(&mut f);

    f.kill_client(pid);
    f.pump(3);

    f.state().tick_window_animations(TICK);
    let after = f
        .state()
        .window_animations
        .geometry_visual_rect(feid)
        .unwrap()
        .loc;
    assert!(
        after.x > seed.x as f64,
        "the follower released once the dead primary's entry was swept"
    );
}

#[test]
fn a_follower_that_acquires_its_own_resize_stops_waiting() {
    let mut f = Fixture::new();
    let ParkedFollower {
        peid,
        fid,
        fsurface,
        follower,
        feid,
        seed,
        ..
    } = parked_follower(&mut f);

    for _ in 0..5 {
        f.state().tick_window_animations(TICK);
    }
    assert_eq!(
        f.state()
            .window_animations
            .geometry_visual_rect(feid)
            .unwrap()
            .loc,
        seed.to_f64(),
        "parked before it has a request of its own"
    );

    let f_committed = follower.geometry().size;
    let f_bigger = Size::from((f_committed.w + 300, f_committed.h + 300));
    f.state().animate_window_geometry(&follower, f_bigger, None);
    assert!(
        f.state().window_animations.start_held(feid),
        "now frozen on its own account"
    );

    let w = f.client(fid).window(&fsurface);
    w.set_size(f_bigger.w as u16, f_bigger.h as u16);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(fid);

    for _ in 0..200 {
        f.state().tick_window_animations(TICK);
    }
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(feid)
            .is_none(),
        "converged on its own resize, independent of the primary"
    );
    assert!(
        f.state().window_animations.start_held(peid),
        "sanity: the primary is still frozen — it was never acked"
    );
}

#[test]
fn a_follower_nudged_mid_wait_stays_parked() {
    let mut f = Fixture::new();
    let ParkedFollower {
        follower,
        feid,
        seed,
        ..
    } = parked_follower(&mut f);

    for _ in 0..3 {
        f.state().tick_window_animations(TICK);
    }
    assert_eq!(
        f.state()
            .window_animations
            .geometry_visual_rect(feid)
            .unwrap()
            .loc,
        seed.to_f64()
    );

    f.state().map_window(follower.clone(), (1500, 300), false);
    f.state()
        .animate_window_move_from(&follower, canvas_loc(seed), None);

    for _ in 0..5 {
        f.state().tick_window_animations(TICK);
    }
    assert_eq!(
        f.state()
            .window_animations
            .geometry_visual_rect(feid)
            .unwrap()
            .loc,
        seed.to_f64(),
        "still parked — the nudge named nobody, so the existing wait survives"
    );
}


#[test]
fn a_snapped_fit_slides_a_stand_in_cluster_member_and_lands_it_at_its_stage_position() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let gap = f.state().config.snap_gap as i32;
    let id = f.add_client();

    let psurface = map_window(&mut f, id, "primary", (300, 300));
    let primary = window_by_app_id(&mut f, "primary").unwrap();
    reset_view(&mut f);
    f.skip_baseline_check();
    f.state().map_window(primary.clone(), (400, 300), false);
    let peid = element_id(&mut f, &primary);
    tick_until_settled(&mut f);

    let sid =
        f.state()
            .insert_suspended_for_test(1, (700 + gap, 300), Size::from((300, 300)), "n", "N");
    let element = standin_element(&mut f, sid);
    let neid = f.state().stage.id_of(&element).unwrap();
    let pre_shift = f.state().stage.position_of_i32(&element).unwrap();

    f.state().fit_window_snapped(&primary);
    assert!(
        f.state().window_animations.start_held(peid),
        "the fit froze the primary"
    );
    for _ in 0..10 {
        f.state().tick_window_animations(TICK);
    }
    assert_eq!(
        f.state()
            .window_animations
            .geometry_visual_rect(neid)
            .unwrap()
            .loc,
        pre_shift.to_f64(),
        "the stand-in waits for the primary's freeze exactly like a client member"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &psurface);
    tick_until_settled(&mut f);

    let final_pos = f.state().stage.position_of_i32(&element).unwrap();
    assert_ne!(
        final_pos, pre_shift,
        "precondition: the shift actually pushed it"
    );
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(neid)
            .is_none(),
        "the slide converged and pruned, landing on the stage position"
    );
}

#[test]
fn a_stand_ins_slide_is_not_culled_when_its_target_leaves_every_viewport() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    reset_view(&mut f);
    f.skip_baseline_check();
    let sid = f
        .state()
        .insert_suspended_for_test(1, (200, 200), Size::from((300, 200)), "n", "N");
    let element = standin_element(&mut f, sid);
    let id = f.state().stage.id_of(&element).unwrap();

    let seed = Point::from((200, 200));
    f.state().map_window(element.clone(), (60000, 60000), false);
    f.state()
        .animate_element_move_from(&element, canvas_loc(seed), None);

    let bbox = Rectangle::new(Point::from((60000, 60000)), Size::from((300, 200))).to_f64();
    assert!(
        !f.state().canvas_rect_drawable(bbox),
        "precondition: the live target has left every viewport"
    );
    let culled = f.state().window_cull_rect(Some(id), bbox);
    assert!(
        f.state().canvas_rect_drawable(culled),
        "but the picture is still on screen mid-slide, so it must still be drawn"
    );
}

#[test]
fn a_dismissed_stand_in_departs_from_its_mid_slide_picture_not_its_destination() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    reset_view(&mut f);
    f.skip_baseline_check();
    let sid = f
        .state()
        .insert_suspended_for_test(1, (200, 200), Size::from((300, 200)), "n", "N");
    let element = standin_element(&mut f, sid);

    let start = Point::from((200, 200));
    f.state().map_window(element.clone(), (1500, 200), false);
    f.state()
        .animate_element_move_from(&element, canvas_loc(start), None);
    for _ in 0..3 {
        f.state().tick_window_animations(TICK);
    }

    let midway = f
        .state()
        .departing_standin_rect(&element)
        .expect("the stand-in is still on the stage")
        .loc;
    assert!(
        midway.x > start.x as f64 && midway.x < 1500.0,
        "the departing rect is the leg's live picture, between where the slide \
         began and where it is headed: {midway:?}"
    );

    f.state().map_window(element.clone(), (60000, 60000), false);
    f.state().animate_element_move_from(
        &element,
        asciiwm::canvas::CanvasLoc::from((1500, 200)),
        None,
    );
    let destination = Rectangle::new(Point::from((60000, 60000)), Size::from((300, 200))).to_f64();
    assert!(
        !f.state().canvas_rect_drawable(destination),
        "precondition: the slide is headed off every viewport"
    );

    let departing = f
        .state()
        .departing_standin_rect(&element)
        .expect("the stand-in is still on the stage")
        .loc;
    assert_eq!(
        departing, midway,
        "the re-aim carried the picture forward instead of jumping it to either end"
    );
    assert!(
        f.state().canvas_rect_drawable(
            Rectangle::new(departing.to_i32_round::<i32>(), (300, 200).into()).to_f64()
        ),
        "so the dismiss fades it instead of skipping it as undrawable"
    );
}

#[test]
fn dismissing_a_stand_in_mid_slide_drops_its_entry() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    reset_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (200, 200), Size::from((300, 200)), "n", "N");
    let element = standin_element(&mut f, sid);

    f.state().map_window(element.clone(), (900, 200), false);
    f.state().animate_element_move_from(
        &element,
        asciiwm::canvas::CanvasLoc::from((200, 200)),
        None,
    );
    assert_eq!(
        f.state().window_animations.len(),
        1,
        "the slide armed an entry"
    );

    f.state().dismiss_suspended(sid);

    assert_eq!(
        f.state().window_animations.len(),
        0,
        "dismiss purged the entry, not just the stage slot"
    );
}

#[test]
fn no_entry_starts_on_a_stand_in_under_an_interactive_grab() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    reset_view(&mut f);
    f.skip_baseline_check();
    let sid = f
        .state()
        .insert_suspended_for_test(1, (200, 200), Size::from((300, 200)), "n", "N");
    let element = standin_element(&mut f, sid);

    f.state().arm_interactive_move(&sid);
    f.state().map_window(element.clone(), (900, 200), false);
    f.state().animate_element_move_from(
        &element,
        asciiwm::canvas::CanvasLoc::from((200, 200)),
        None,
    );
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the grab guard suppressed the start, same as it does for a client"
    );
    f.state().disarm_interactive_move(&sid);
}


#[test]
fn pinning_at_zoom_half_grows_from_the_pre_toggle_rect_to_the_pin_site() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().with_output_state(|os| os.zoom = 0.5);
    f.state().update_output_from_camera();
    tick_until_settled(&mut f);
    let eid = element_id(&mut f, &window);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    let (camera, zoom) = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    let canvas_loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let canvas_size = window.geometry().size.to_f64();
    let pre_toggle = Rectangle::new(
        Point::from((
            (canvas_loc.x - camera.x) * zoom,
            (canvas_loc.y - camera.y) * zoom,
        )),
        Size::from((canvas_size.w * zoom, canvas_size.h * zoom)),
    );

    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(f.state().is_pinned(&window), "the window pinned");
    assert!(
        !f.state().window_animations.start_held(eid),
        "a pin entry carries no request, so it never freezes"
    );
    let first_frame = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();
    assert_eq!(
        (first_frame.loc, first_frame.size),
        (pre_toggle.loc, pre_toggle.size),
        "the first frame after pinning draws exactly the pre-toggle on-screen rect"
    );
    assert_eq!(
        f.state().window_animations.geometry_space(eid),
        Some(AnimSpace::Screen(output.name())),
        "the pinned chase runs in its output's screen space"
    );

    tick_until_settled(&mut f);
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_none(),
        "the entry converged on the pin site at full size and pruned"
    );
}

#[test]
fn unpinning_at_zoom_half_shrinks_from_the_pin_site_to_the_canvas_rect() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().with_output_state(|os| os.zoom = 0.5);
    f.state().update_output_from_camera();
    tick_until_settled(&mut f);
    let eid = element_id(&mut f, &window);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(f.state().is_pinned(&window), "the window pinned");
    tick_until_settled(&mut f);

    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    let (camera, zoom) = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    let size = window.geometry().size.to_f64();
    let pre_toggle = Rectangle::new(
        Point::from((
            camera.x + site.screen_pos.x as f64 / zoom,
            camera.y + site.screen_pos.y as f64 / zoom,
        )),
        Size::from((size.w / zoom, size.h / zoom)),
    );

    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(!f.state().is_pinned(&window), "the window unpinned");
    assert!(
        !f.state().window_animations.start_held(eid),
        "a pin entry carries no request, so it never freezes"
    );
    let first_frame = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();
    assert_eq!(
        (first_frame.loc, first_frame.size),
        (pre_toggle.loc, pre_toggle.size),
        "the first frame after unpinning draws the pre-toggle rect in canvas space"
    );
    assert_eq!(
        f.state().window_animations.geometry_space(eid),
        Some(AnimSpace::Canvas),
        "the unpinned chase runs through the camera again, not the pin's screen space"
    );

    tick_until_settled(&mut f);
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_none(),
        "the entry converged on the live canvas rect at full size and pruned"
    );
}

#[test]
fn pin_toggle_at_zoom_one_is_visually_a_no_op() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    tick_until_settled(&mut f);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    let canvas_loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();

    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(f.state().is_pinned(&window), "the window pinned");
    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(
        site.screen_pos.to_f64(),
        canvas_loc,
        "at zoom 1 the pin site is exactly the pre-toggle canvas position"
    );

    tick_until_settled(&mut f);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "seed == target at zoom 1, so there was nothing to animate"
    );
}

#[test]
fn a_late_fit_ack_after_a_pin_toggle_resizes_the_pin_entry_live() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    assert!(
        f.state().window_animations.start_held(eid),
        "the fit froze the window"
    );
    let pre_fit_size = window.geometry().size;

    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(f.state().is_pinned(&window), "the toggle pinned the window");
    assert!(
        !f.state().window_animations.start_held(eid),
        "a pin entry carries no request, so it never freezes"
    );

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    assert_ne!(
        window.geometry().size,
        pre_fit_size,
        "precondition: the late ack actually changed the live size"
    );

    tick_until_settled(&mut f);
    assert_eq!(
        f.state().window_animations.len(),
        0,
        "the pin entry's target flipped to the new live size and converged \
         there, rather than stalling on the pre-fit one"
    );
}

#[test]
fn unpinning_while_the_pin_entry_lags_the_live_size_arms_an_entry() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    f.state().map_window(window.clone(), (600, 400), false);
    let eid = element_id(&mut f, &window);
    tick_until_settled(&mut f);

    f.state().fit_window(&window);
    let pre_fit_size = window.geometry().size;
    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(f.state().is_pinned(&window), "the toggle pinned the window");

    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);
    assert_ne!(
        window.geometry().size,
        pre_fit_size,
        "precondition: the late ack changed the live size under the pin entry"
    );

    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(
        !f.state().is_pinned(&window),
        "the toggle unpinned the window"
    );
    assert_eq!(
        f.state().window_animations.geometry_space(eid),
        Some(AnimSpace::Canvas),
        "the pinned picture differs from the landed rect, so an entry is armed"
    );
}


fn map_straight_into_fullscreen(
    f: &mut Fixture,
    id: ClientId,
    app_id: &str,
    first_size: (u16, u16),
) -> ClientSurface {
    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id(app_id);
    window.set_fullscreen(None);
    window.commit();
    f.roundtrip(id);

    let w = f.client(id).window(&surface);
    w.set_size(first_size.0, first_size.1);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

fn map_straight_into_fit(
    f: &mut Fixture,
    id: ClientId,
    app_id: &str,
    first_size: (u16, u16),
) -> ClientSurface {
    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id(app_id);
    window.set_maximized();
    window.commit();
    f.roundtrip(id);

    let w = f.client(id).window(&surface);
    w.set_size(first_size.0, first_size.1);
    w.attach_new_buffer();
    w.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

#[test]
fn a_window_that_opens_into_fullscreen_never_reports_the_output_visually_fullscreen_early() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_straight_into_fullscreen(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let eid = element_id(&mut f, &window);

    assert!(
        f.state().window_animations.start_held(eid),
        "frozen, waiting for the fullscreen-sized commit"
    );
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let size = window.geometry().size.to_f64();
    assert_eq!(
        f.state().animated_visual(eid, loc, size).alpha,
        0.0,
        "nothing is drawn while the fade waits"
    );
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "the output is not visually fullscreen while the fade waits"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "nor right after the freeze releases, mid-fade"
    );

    tick_until_settled(&mut f);
    assert!(
        f.state().is_output_visually_fullscreen(&output),
        "only once the fade lands"
    );
    let final_loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let final_size = window.geometry().size.to_f64();
    assert_eq!(
        f.state().animated_visual(eid, final_loc, final_size).alpha,
        1.0,
        "and it fully faded in"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn the_scene_keeps_its_pre_map_view_through_an_open_into_fullscreen_fade() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    f.state().with_output_state(|os| {
        os.camera = Point::from((40.0, 25.0));
        os.zoom = 0.5;
    });
    f.state().update_output_from_camera();
    let pre = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    assert_eq!(
        f.state().world_view(&output),
        pre,
        "with nothing mapped yet the scene is on the live viewport"
    );

    let id = f.add_client();
    let surface = map_straight_into_fullscreen(&mut f, id, "fs", (400, 300));

    let parked = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    assert_eq!(parked.1, 1.0, "the viewport parked at zoom 1");
    assert_ne!(parked, pre, "the park moved the live viewport");
    assert_eq!(
        f.state().world_view(&output),
        pre,
        "the scene stays on the pre-map view for the whole freeze"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    assert_eq!(
        f.state().world_view(&output),
        pre,
        "and still, right as the fade starts running"
    );
    tick_until_settled(&mut f);
    assert_eq!(
        f.state().world_view(&output),
        parked,
        "the scene follows the park only once the entry lands"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn no_chrome_is_drawn_over_an_open_into_fullscreen_fade() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_straight_into_fullscreen(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    assert_eq!(chrome_alpha(&mut f, &window), 0.0, "bare while frozen");

    super::adopt_last_configure(&mut f, id, &surface);
    for _ in 0..10 {
        f.state().tick_window_animations(TICK);
        assert_eq!(
            chrome_alpha(&mut f, &window),
            0.0,
            "and bare through every tick of the fade — no ring or shadow ramp"
        );
    }
    tick_until_settled(&mut f);
    assert_eq!(chrome_alpha(&mut f, &window), 0.0, "and once it lands");

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_window_mapped_already_at_output_size_fades_in_without_freezing() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_straight_into_fullscreen(&mut f, id, "fs", (1920, 1080));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let eid = element_id(&mut f, &window);

    assert!(
        !f.state().window_animations.start_held(eid),
        "the request matched what was already committed, so nothing was worth \
         freezing"
    );
    f.state().tick_window_animations(TICK);
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let size = window.geometry().size.to_f64();
    assert!(
        f.state().animated_visual(eid, loc, size).alpha > 0.0,
        "the fade is already running rather than sitting invisible"
    );

    tick_until_settled(&mut f);
    assert!(f.state().is_output_visually_fullscreen(&output));
    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_client_that_self_maximizes_during_map_fades_in_at_the_fit_rect() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_straight_into_fit(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    let eid = element_id(&mut f, &window);

    assert!(
        f.state().window_animations.start_held(eid),
        "the fit's resize froze the window"
    );
    let seeded = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();
    let fit_loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    assert_eq!(
        seeded.loc, fit_loc,
        "seeded already at the fit's destination, not the placement rect"
    );
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let size = window.geometry().size.to_f64();
    assert_eq!(
        f.state().animated_visual(eid, loc, size).alpha,
        0.0,
        "nothing is drawn while the fade waits"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    assert!(f.state().stage.is_fit(&window));
    let final_loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let final_size = window.geometry().size.to_f64();
    let settled = f.state().animated_visual(eid, final_loc, final_size);
    assert_eq!(settled.alpha, 1.0, "fully faded in");
    assert_eq!(settled.loc, final_loc, "at the fit rect");
}

#[test]
fn an_open_into_fullscreen_fade_degrades_at_the_start_hold_deadline_if_never_acked() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_straight_into_fullscreen(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let eid = element_id(&mut f, &window);

    let base = Instant::now();
    for _ in 0..10 {
        f.state().tick_window_animations_at(TICK, base);
    }
    assert!(
        f.state().window_animations.start_held(eid),
        "still frozen, nothing acked"
    );
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let size = window.geometry().size.to_f64();
    assert_eq!(
        f.state().animated_visual(eid, loc, size).alpha,
        0.0,
        "still invisible"
    );

    let past = base + PAST_HOLD;
    for _ in 0..30 {
        f.state().tick_window_animations_at(TICK, past);
    }
    assert!(
        !f.state().window_animations.start_held(eid),
        "the budget expired"
    );
    assert!(
        f.state().animated_visual(eid, loc, size).alpha > 0.0,
        "the degrade let the fade start running with stale content"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_window_fullscreened_mid_open_keeps_its_grow_leg() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);

    for _ in 0..5 {
        f.state().tick_window_animations(TICK);
    }
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let size = window.geometry().size.to_f64();
    let mid_open = f.state().animated_visual(eid, loc, size);
    assert!(
        mid_open.alpha > 0.0 && mid_open.alpha < 1.0,
        "precondition: partway through the open fade, not fresh off the map"
    );

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert!(
        f.state().window_animations.has_open_fade(eid),
        "the fade in flight carried over onto the fullscreen chase"
    );
    let seed = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .expect("the fullscreen enter armed a chase");
    assert!(
        seed.size.w < 1920.0 && seed.size.h < 1080.0,
        "the leg still grows from the windowed rect, not the fullscreen one ({seed:?})"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_settled(&mut f);
    assert!(f.state().is_output_visually_fullscreen(&output));
    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_fullscreen_enter_over_a_drawn_open_fade_hands_its_chrome_over() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);

    for _ in 0..5 {
        f.state().tick_window_animations(TICK);
    }
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let size = window.geometry().size.to_f64();
    assert!(
        f.state().animated_visual(eid, loc, size).alpha < 1.0,
        "precondition: the window has been on screen, partway through its fade"
    );

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert!(
        f.state().window_animations.has_open_fade(eid),
        "precondition: the fade rode onto the fullscreen chase"
    );
    assert_eq!(
        chrome_alpha(&mut f, &window),
        1.0,
        "the frozen picture is the windowed one the user was shown, chrome and all"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    let mut previous = chrome_alpha(&mut f, &window);
    for _ in 0..MAX_TICKS {
        if !f.state().window_animations.is_active() {
            break;
        }
        f.state().tick_window_animations(TICK);
        let now = chrome_alpha(&mut f, &window);
        assert!(
            now <= previous + 1e-6,
            "the chrome only ever leaves across the grow: it stepped back up from \
             {previous} to {now}"
        );
        previous = now;
    }
    assert!(
        f.state().chrome_fullscreen(&window),
        "and is gone once the window fills the output"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn an_inherited_open_fade_clears_when_it_lands() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);
    let from = f.state().stage.position_of_i32(&window).unwrap();

    for _ in 0..3 {
        f.state().tick_window_animations(TICK);
    }

    f.state().map_window(
        window.clone(),
        canvas_loc(from + Point::from((300, 0))),
        false,
    );
    f.state()
        .animate_window_move_from(&window, canvas_loc(from), None);
    assert!(
        f.state().window_animations.has_open_fade(eid),
        "the chase took the open fade over instead of destroying it"
    );
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let size = window.geometry().size.to_f64();
    assert!(
        f.state().animated_visual(eid, loc, size).alpha < 1.0,
        "the window is still arriving, not popped to full opacity by the move"
    );

    tick_until_fade_lands(&mut f, eid);
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_some(),
        "precondition: the chase is still running, so there is a later leg to \
         hand anything back to"
    );
    assert!(
        !f.state().window_animations.has_open_fade(eid),
        "the fade cleared once it landed"
    );
    assert_eq!(
        f.state().animated_visual(eid, loc, size).alpha,
        1.0,
        "and clearing it changed nothing on screen — it was already opaque"
    );
}

fn tick_until_fade_lands(f: &mut Fixture, id: ElementId) {
    for _ in 0..MAX_TICKS {
        let anims = &f.state().window_animations;
        if !anims.has_open_fade(id) || anims.geometry_visual_rect(id).is_none() {
            return;
        }
        f.state().tick_window_animations(TICK);
    }
}

#[test]
fn a_landed_open_fade_hands_the_chrome_ramp_back_to_the_next_leg() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);

    for _ in 0..3 {
        f.state().tick_window_animations(TICK);
    }
    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    tick_until_fade_lands(&mut f, eid);
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_some()
            && !f.state().window_animations.has_open_fade(eid),
        "precondition: the fade landed while its chase is still running"
    );

    f.state().exit_fullscreen_on(&output);
    assert_eq!(
        f.state().chrome_alpha_of(Some(eid), &window),
        0.0,
        "the exit leg starts on the bare fullscreen picture and ramps from there"
    );
}

#[test]
fn a_fullscreen_exit_mid_open_fade_stamps_no_cover() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_straight_into_fullscreen(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let eid = element_id(&mut f, &window);

    super::adopt_last_configure(&mut f, id, &surface);
    f.state().tick_window_animations(TICK);
    let loc = f.state().stage.position_of_i32(&window).unwrap().to_f64();
    let size = window.geometry().size.to_f64();
    assert!(
        f.state().animated_visual(eid, loc, size).alpha < 1.0,
        "precondition: mid-fade, so the window is still see-through"
    );

    f.state().exit_fullscreen_on(&output);
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "the scene behind stays visible under a translucent picture"
    );
}

#[test]
fn a_fullscreen_exit_under_a_running_fade_keeps_the_bare_picture_bare() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    reset_view(&mut f);
    let eid = element_id(&mut f, &window);

    for _ in 0..2 {
        f.state().tick_window_animations(TICK);
    }
    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    assert!(
        f.state().window_animations.has_open_fade(eid),
        "precondition: the fade is still running when the exit arms"
    );

    f.state().exit_fullscreen_on(&output);
    assert!(
        !f.state().is_output_visually_fullscreen(&output),
        "precondition: a see-through picture claims no cover"
    );
    assert_eq!(
        chrome_alpha(&mut f, &window),
        0.0,
        "the frozen picture is the fullscreen one, so the shrink brings the \
         chrome in rather than starting with it"
    );
}

#[test]
fn a_fullscreen_exit_mid_open_fade_seeds_from_the_undrawn_rect() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    reset_view(&mut f);
    let id = f.add_client();
    let _surface = map_straight_into_fullscreen(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let eid = element_id(&mut f, &window);

    let probe = |f: &mut Fixture| {
        f.state()
            .animated_visual(eid, Point::from((0.0, 0.0)), Size::from((0.0, 0.0)))
            .size
    };
    let before = probe(&mut f);
    assert!(
        before.w < 1920.0,
        "precondition: the fade is drawing the window smaller than its rect \
         ({before:?})"
    );

    f.state().exit_fullscreen_on(&output);
    let after = probe(&mut f);
    assert!(
        (after.w - before.w).abs() < 1.0 && (after.h - before.h).abs() < 1.0,
        "the picture is continuous across the exit: {before:?} -> {after:?}"
    );
}

#[test]
fn an_open_into_fit_still_parks_its_camera_pan_until_the_ack() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_straight_into_fit(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    let eid = element_id(&mut f, &window);

    assert!(
        f.state().window_animations.start_held(eid),
        "the fit's resize froze the window"
    );
    assert!(
        f.state().camera_target().is_none(),
        "the pan is parked behind the freeze"
    );

    super::adopt_last_configure(&mut f, id, &surface);
    f.state().tick_window_animations(TICK);
    assert!(
        f.state().camera_target().is_some(),
        "the ack releases the parked pan"
    );
}

#[test]
fn an_open_into_fullscreen_fade_seeds_at_the_fullscreen_rect_not_the_placement_rect() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_straight_into_fullscreen(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let eid = element_id(&mut f, &window);

    let camera = f.state().camera();
    let viewport = crate::state::output_logical_size(&output).to_f64();
    let seeded = f
        .state()
        .window_animations
        .geometry_visual_rect(eid)
        .unwrap();
    assert_eq!(
        (seeded.loc, seeded.size),
        (camera, viewport),
        "the very first frame is already the fullscreen rect"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn toggling_fullscreen_off_before_the_ack_does_not_pop_an_open_fade_to_full_opacity() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let _surface = map_straight_into_fullscreen(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    let eid = element_id(&mut f, &window);
    assert!(
        f.state().window_animations.start_held(eid),
        "frozen, unacked"
    );

    f.state().exit_fullscreen_on(&output);

    assert!(
        f.state().window_animations.has_open_fade(eid),
        "the open fade survives the exit's retarget"
    );
    let visual = f
        .state()
        .animated_visual(eid, Point::from((0.0, 0.0)), Size::from((0.0, 0.0)));
    assert!(
        visual.alpha < 1.0,
        "a window never drawn does not pop to full opacity mid-exit, got alpha \
         {}",
        visual.alpha
    );
}

#[test]
fn a_window_pinned_to_screen_by_rule_opens_normally_with_no_hold() {
    let mut f = Fixture::with_config(config(
        "[[window_rules]]\napp_id = \"pin\"\npinned_to_screen = true\n",
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "pin", (320, 240));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    let eid = element_id(&mut f, &window);

    assert_eq!(f.state().window_animations.len(), 1, "exactly one entry");
    assert!(
        f.state()
            .window_animations
            .geometry_visual_rect(eid)
            .is_none(),
        "an ordinary open entry, not a geometry chase"
    );
    assert!(
        !f.state().window_animations.start_held(eid),
        "no start freeze"
    );

    tick_until_settled(&mut f);
}
