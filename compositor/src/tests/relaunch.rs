use std::time::{Duration, Instant};

use asciiwm::config::{Action, BTN_LEFT, Config};
use asciiwm::desktop_entry::DesktopEntryCache;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::utils::{Point, Size};
use wayland_client::protocol::wl_surface::WlSurface as ClientSurface;

use asciiwm::window_ext::WindowExt;

use crate::ipc::protocol::{RelaunchCommandInfo, Reply, Request, Response, WindowSelector};
use crate::state::{ClusterResizeSnapshot, NavZoom, RelaunchCommand, StageWindow, SuspendedId};

use super::client::ClientId;
use super::input_backend::{FakeDevice, click, pointer_to};
use super::real::TempDir;
use super::{
    Fixture, PositionOfI32, adopt_last_configure, client_sees_maximized, config, end_grab,
    install_client_resize_grab, is_activated, keyboard_focus, map_window, motion, park_view,
    pointer_focus, server_surface, window_by_app_id,
};

fn mapped_client(f: &mut Fixture, app_id: &str) -> Option<smithay::desktop::Window> {
    f.state()
        .stage
        .windows()
        .filter_map(|w| w.client())
        .find(|w| w.app_id_or_class().as_deref() == Some(app_id))
        .cloned()
}

fn origin_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });
}

pub(super) fn inject_cache(f: &mut Fixture, tmp: &TempDir, stems: &[&str]) {
    for stem in stems {
        let contents = format!("[Desktop Entry]\nType=Application\nName={stem}\nExec={stem}\n");
        std::fs::write(tmp.path().join(format!("{stem}.desktop")), contents).unwrap();
    }
    f.state().desktop_entry_cache = Some(DesktopEntryCache::new(vec![tmp.path().to_path_buf()]));
}

fn insert_suspended(
    f: &mut Fixture,
    id: u64,
    app_id: &str,
    pos: (i32, i32),
    size: (i32, i32),
) -> SuspendedId {
    f.state()
        .insert_suspended_for_test(id, pos, Size::from(size), app_id, app_id)
}

pub(super) fn begin_window(f: &mut Fixture, cid: ClientId, app_id: &str) -> ClientSurface {
    let window = f.client(cid).create_window();
    let surface = window.surface.clone();
    window.set_app_id(app_id);
    window.commit();
    f.roundtrip(cid);
    surface
}

pub(super) fn finish_window(
    f: &mut Fixture,
    cid: ClientId,
    surface: &ClientSurface,
    size: (u16, u16),
) {
    let window = f.client(cid).window(surface);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(cid);
}

pub(super) fn present_token(
    f: &mut Fixture,
    cid: ClientId,
    surface: &ClientSurface,
    token: String,
) {
    f.client(cid).state.activation_token = Some(token);
    f.client(cid).activate(surface);
    f.roundtrip(cid);
}

fn settle_resize(f: &mut Fixture, cid: ClientId, surface: &ClientSurface, size: (u16, u16)) {
    let window = f.client(cid).window(surface);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(cid);
}

pub(super) fn client_close(f: &mut Fixture, cid: ClientId, surface: &ClientSurface) {
    f.client(cid).window(surface).destroy();
    f.roundtrip(cid);
    f.dispatch();
}

fn suspended_present(f: &mut Fixture) -> bool {
    f.state().stage.windows().any(|w| w.suspended().is_some())
}

fn token_count(f: &mut Fixture) -> usize {
    f.state().xdg_activation_state.tokens().count()
}

fn mru_client_order(f: &mut Fixture) -> Vec<smithay::desktop::Window> {
    f.state()
        .stage
        .focus_history()
        .iter()
        .filter_map(|w| w.client().cloned())
        .collect()
}

#[test]
fn token_adopt_pre_first_commit_preserves_slot_id_and_geometry() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (500, 500), (600, 400));
    let bg = f.add_client();
    let bg_surface = map_window(&mut f, bg, "other", (200, 200));

    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    let idx = f.state().stage.windows().position(|w| *w == susp).unwrap();

    f.state().relaunch_suspended(sid);
    assert!(
        f.state().is_suspended_launching(sid),
        "label flipped to launching"
    );
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    assert_eq!(
        f.state()
            .map_pending
            .values()
            .filter(|p| p.adoption.is_some())
            .count(),
        1,
        "the zero-size early return did not eat the marker token"
    );

    finish_window(&mut f, cid, &surface, (300, 200));

    let adopted = window_by_app_id(&mut f, "myapp").expect("relaunched window adopted the slot");
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "ElementId preserved"
    );
    assert_eq!(
        f.state().stage.windows().position(|w| *w == adopted),
        Some(idx),
        "z-slot preserved"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((500, 500))),
        "seated at the suspended position"
    );
    assert!(
        f.client(cid)
            .window(&surface)
            .configures_received
            .iter()
            .any(|(_, c)| c.size == (600, 400)),
        "configured to the body size"
    );

    assert!(!suspended_present(&mut f), "the stand-in was replaced");
    assert_eq!(f.state().debug_counters()["pending_relaunches"], 0);
    assert_eq!(
        token_count(&mut f),
        0,
        "the token was deregistered on adopt"
    );

    settle_resize(&mut f, cid, &surface, (600, 400));
    assert_eq!(
        window_by_app_id(&mut f, "myapp").unwrap().geometry().size,
        Size::from((600, 400))
    );
    assert_eq!(
        f.state().stage.windows().position(|w| *w == adopted),
        Some(idx),
        "z-slot survived the settle, not just the adopt"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
    client_close(&mut f, bg, &bg_surface);
}

#[test]
fn token_adopt_of_csd_stand_in_reassembles_full_geometry() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let bar = f.state().config.decorations.title_bar_height;
    let sid = f.state().insert_suspended_csd_for_test(
        1,
        (500, 500),
        Size::from((600, 400)),
        "myapp",
        "myapp",
    );

    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (300, 200));

    let adopted = window_by_app_id(&mut f, "myapp").expect("relaunched window adopted the slot");
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((500, 500 - bar))),
        "adopt seats the CSD window a bar above the stand-in body"
    );
    assert!(
        f.client(cid)
            .window(&surface)
            .configures_received
            .iter()
            .any(|(_, c)| c.size == (600, 400 + bar)),
        "configured to the reassembled full size (body + bar)"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn token_adopt_of_csd_stand_in_uses_bar_height_at_adopt_time() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = f.state().insert_suspended_csd_for_test(
        1,
        (500, 500),
        Size::from((600, 400)),
        "myapp",
        "myapp",
    );

    f.state().config.decorations.title_bar_height = 40;

    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (300, 200));

    let adopted = window_by_app_id(&mut f, "myapp").expect("relaunched window adopted the slot");
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((500, 500 - 40))),
        "adopt used the bar height at adopt time"
    );
    assert!(
        f.client(cid)
            .window(&surface)
            .configures_received
            .iter()
            .any(|(_, c)| c.size == (600, 400 + 40)),
        "configured to body + the current bar height, not the default"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
#[allow(clippy::mutable_key_type)]
fn adopt_seeds_the_stable_rect_when_the_client_settles() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (500, 500), (600, 400));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let standin_rect = f.state().snap_rect_for(&susp).unwrap();
    let gap = f.state().config.snap_gap as i32;

    let nb = f.add_client();
    map_window(&mut f, nb, "nb", (400, 400));
    let neighbor = window_by_app_id(&mut f, "nb").unwrap();
    f.state().map_window(
        StageWindow::Client(neighbor.clone()),
        (standin_rect.x_high as i32 + gap, 500),
        true,
    );
    let nb_elem = StageWindow::Client(neighbor.clone());
    let rects = f.state().all_windows_with_snap_rects();
    let before = asciiwm::layout::cluster::cluster_of(&nb_elem, &rects, f.state().config.snap_gap);
    assert!(
        before.contains(&susp),
        "neighbor clustered with the stand-in"
    );

    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (300, 200));
    let adopted = mapped_client(&mut f, "myapp").expect("adopted");

    let adopted_id = server_surface(&adopted).id();
    assert!(
        f.state().pending_adopt_settle.contains_key(&adopted_id),
        "the adopt owes a stable snap rect"
    );
    assert!(
        !f.state().stable_snap_rects.contains_key(&adopted_id),
        "no stable rect asserted at a size the client has not committed"
    );

    settle_resize(&mut f, cid, &surface, (600, 400));
    let seeded = f
        .state()
        .stable_snap_rects
        .get(&adopted_id)
        .copied()
        .expect("the settle seeded a stable snap rect");
    assert_eq!(seeded.x_low, 500.0);
    assert_eq!(seeded.x_high, 1100.0);
    assert_eq!(seeded.y_low, 500.0);
    assert_eq!(seeded.y_high, 900.0);
    assert!(
        !f.state().pending_adopt_settle.contains_key(&adopted_id),
        "the settle consumed the owed-rect entry"
    );

    let rects = f.state().all_windows_with_snap_rects();
    let after = asciiwm::layout::cluster::cluster_of(&nb_elem, &rects, f.state().config.snap_gap);
    assert!(
        after.contains(&StageWindow::Client(adopted)),
        "the adopted live window stayed in the cluster"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn adopt_early_ack_straggler_keeps_the_slot_beside_a_neighbor() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (500, 500), (400, 300));

    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let standin_rect = f.state().snap_rect_for(&susp).unwrap();
    let gap = f.state().config.snap_gap as i32;
    let nb = f.add_client();
    map_window(&mut f, nb, "nb", (400, 400));
    let neighbor = window_by_app_id(&mut f, "nb").unwrap();
    f.state().map_window(
        StageWindow::Client(neighbor),
        (standin_rect.x_high as i32 + gap, 500),
        true,
    );

    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (700, 500));

    let adopted = mapped_client(&mut f, "myapp").expect("adopted");
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((500, 500))),
        "precondition: the adopt seated the window in the stand-in's slot"
    );

    f.client(cid).window(&surface).ack_last();

    let window = f.client(cid).window(&surface);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(cid);

    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((500, 500))),
        "a stale pre-adopt frame must not reflow the window out of the slot"
    );

    let window = f.client(cid).window(&surface);
    window.set_size(400, 300);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(cid);

    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((500, 500))),
        "the settled window keeps the slot"
    );
    let adopted_id = server_surface(&adopted).id();
    assert!(
        !f.state().pending_adopt_settle.contains_key(&adopted_id),
        "the settle consumed the owed-rect entry"
    );
    assert!(
        f.state().stable_snap_rects.contains_key(&adopted_id),
        "and paid it off with a rect the client has actually drawn"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn adopt_early_ack_straggler_keeps_the_slot_without_a_neighbor() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (500, 500), (400, 300));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (700, 500));

    let adopted = mapped_client(&mut f, "myapp").expect("adopted");

    f.client(cid).window(&surface).ack_last();
    let window = f.client(cid).window(&surface);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(cid);

    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((500, 500))),
        "a lone adopted window rides out the straggler in its slot"
    );

    let window = f.client(cid).window(&surface);
    window.set_size(400, 300);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(cid);

    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((500, 500))),
        "and settles there"
    );
    let adopted_id = server_surface(&adopted).id();
    assert!(
        !f.state().pending_adopt_settle.contains_key(&adopted_id),
        "the settle consumed the owed-rect entry"
    );
    assert!(
        f.state().stable_snap_rects.contains_key(&adopted_id),
        "and paid it off with a rect the client has actually drawn"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn an_adopt_that_never_settles_drops_its_owed_rect_on_close() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (500, 500), (400, 300));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (700, 500));

    let adopted = mapped_client(&mut f, "myapp").expect("adopted");
    assert!(
        f.state()
            .pending_adopt_settle
            .contains_key(&server_surface(&adopted).id()),
        "precondition: the adopt left a rect owed"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
    assert_eq!(
        f.state().debug_counters()["pending_adopt_settle"],
        0,
        "the surface teardown took the owed-rect entry with it"
    );
}

#[test]
fn an_adopted_window_that_jumps_size_without_settling_keeps_the_slot() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let existing = map_window(&mut f, cid, "myapp", (300, 200));
    let win = window_by_app_id(&mut f, "myapp").unwrap();
    let placed = f
        .state()
        .snap_rect_for(&StageWindow::Client(win.clone()))
        .expect("the open window has a footprint");
    let gap = f.state().config.snap_gap as i32;

    let nb = f.add_client();
    map_window(&mut f, nb, "nb", (400, 400));
    let neighbor = window_by_app_id(&mut f, "nb").unwrap();
    f.state().map_window(
        StageWindow::Client(neighbor),
        (placed.x_high as i32 + gap, placed.y_low as i32),
        true,
    );

    let (slot_x, slot_y) = (placed.x_low as i32 - 1000, placed.y_low as i32);
    let below = f.add_client();
    map_window(&mut f, below, "below", (200, 100));
    let below_win = window_by_app_id(&mut f, "below").unwrap();
    f.state().map_window(
        StageWindow::Client(below_win),
        (slot_x + 100, slot_y + 450),
        true,
    );

    let sid = insert_suspended(&mut f, 1, "myapp", (slot_x, slot_y), (600, 400));
    f.state().relaunch_suspended(sid);
    f.state().expire_relaunch_fallback_for_test(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    present_token(&mut f, cid, &existing, token);
    assert_eq!(
        f.state().stage.position_of_i32(&win),
        Some(Point::from((slot_x, slot_y))),
        "precondition: the token adopted the open window into the stand-in's slot"
    );

    let window = f.client(cid).window(&existing);
    window.set_size(800, 600);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(cid);

    assert_eq!(
        f.state().stage.position_of_i32(&win),
        Some(Point::from((slot_x, slot_y))),
        "the jump must not drag the window back beside its pre-adopt neighbor"
    );
    assert!(
        f.state()
            .pending_adopt_settle
            .contains_key(&server_surface(&win).id()),
        "a size that isn't the adopt's leaves the rect owed"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &existing);
}

#[test]
fn a_pinned_adopt_keeps_owing_its_stable_rect() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (500, 500), (400, 300));
    f.state().focus_and_raise_suspended(sid);
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (700, 500));

    let adopted = mapped_client(&mut f, "myapp").expect("adopted");
    f.state().execute_action(&Action::TogglePinToScreen);
    assert!(
        f.state().is_pinned(&adopted),
        "precondition: the adopted window pinned before it settled"
    );

    settle_resize(&mut f, cid, &surface, (400, 300));
    assert!(
        f.state()
            .pending_adopt_settle
            .contains_key(&server_surface(&adopted).id()),
        "the debt stands while there is no footprint to record"
    );

    client_close(&mut f, cid, &surface);
}

#[test]
fn token_adopt_post_first_commit_focuses_adopted_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (700, 300), (500, 350));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();

    f.state().focus_and_raise_suspended(sid);
    assert_eq!(f.state().gated_suspended_focus(), Some(sid));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    f.state().expire_relaunch_fallback_for_test(sid);

    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (300, 200));
    present_token(&mut f, cid, &surface, token);

    let adopted = window_by_app_id(&mut f, "myapp").unwrap();
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "ElementId preserved"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((700, 300))),
        "relocated onto the suspended rect"
    );
    let server = server_surface(&adopted);
    assert_eq!(
        super::keyboard_focus(&mut f).as_ref(),
        Some(&server),
        "adopted window focused"
    );
    assert!(!suspended_present(&mut f));
    assert_eq!(token_count(&mut f), 0);

    settle_resize(&mut f, cid, &surface, (500, 350));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn already_open_same_app_window_is_adopted() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let existing = map_window(&mut f, cid, "myapp", (300, 200));

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    f.state().relaunch_suspended(sid);
    f.state().expire_relaunch_fallback_for_test(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    present_token(&mut f, cid, &existing, token);

    let adopted = window_by_app_id(&mut f, "myapp").expect("the existing window adopted the slot");
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "took the stand-in's ElementId"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((800, 500))),
        "relocated onto the stand-in rect"
    );
    assert!(
        f.client(cid)
            .window(&existing)
            .configures_received
            .iter()
            .any(|(_, c)| c.size == (400, 300)),
        "configured to the stand-in body size"
    );
    assert!(!suspended_present(&mut f), "the stand-in was consumed");
    assert_eq!(
        f.state().debug_counters()["pending_relaunches"],
        0,
        "the pending relaunch was consumed"
    );
    assert_eq!(
        token_count(&mut f),
        0,
        "the token was deregistered on adopt"
    );

    let adopted_id = server_surface(&adopted).id();
    assert!(
        !f.state().stable_snap_rects.contains_key(&adopted_id),
        "the pre-adopt placement's stable rect left with the move"
    );
    assert!(
        f.state().pending_adopt_settle.contains_key(&adopted_id),
        "the adopt owes one until the client draws the body size"
    );

    settle_resize(&mut f, cid, &existing, (400, 300));
    let seeded = f
        .state()
        .stable_snap_rects
        .get(&adopted_id)
        .copied()
        .expect("the settle seeded a stable snap rect");
    assert_eq!(
        (seeded.x_low, seeded.y_low, seeded.x_high, seeded.y_high),
        (800.0, 500.0, 1200.0, 800.0),
        "seeded at the stand-in's slot, not the window's pre-adopt footprint"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &existing);
}

#[test]
fn already_open_adopt_focuses_and_activates_the_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let existing = map_window(&mut f, cid, "myapp", (300, 200));

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    f.state().focus_and_raise_suspended(sid);
    f.state().relaunch_suspended(sid);
    f.state().expire_relaunch_fallback_for_test(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    present_token(&mut f, cid, &existing, token);

    let adopted = window_by_app_id(&mut f, "myapp").expect("the existing window adopted the slot");
    assert_eq!(
        f.state().focused_window().as_ref(),
        Some(&adopted),
        "the adopted window inherits keyboard focus"
    );
    let configs = f.client(cid).window(&existing).format_recent_configures();
    assert!(
        configs.contains("Activated"),
        "an adopted window inheriting focus must get an Activated configure, got:\n{configs}"
    );

    settle_resize(&mut f, cid, &existing, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &existing);
}

#[test]
fn adopt_of_an_already_fit_window_clears_the_client_maximized_state() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let existing = map_window(&mut f, cid, "myapp", (300, 200));
    let win = window_by_app_id(&mut f, "myapp").unwrap();

    f.state().toggle_fit_window(&win);
    f.double_roundtrip(cid);
    assert!(
        client_sees_maximized(&mut f, cid, &existing),
        "precondition: the fit told the client it is maximized"
    );

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    f.state().relaunch_suspended(sid);
    f.state().expire_relaunch_fallback_for_test(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    present_token(&mut f, cid, &existing, token);

    let adopted = window_by_app_id(&mut f, "myapp").expect("adopted");
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((800, 500))),
        "precondition: adopt seated the window at the stand-in's slot"
    );
    assert!(
        !client_sees_maximized(&mut f, cid, &existing),
        "the adopt configure told the client it is no longer maximized"
    );

    settle_resize(&mut f, cid, &existing, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &existing);
}

#[test]
fn adopt_drops_an_owed_fit_exit_recenter_so_it_cannot_pull_the_window_out_of_the_slot() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (300, 200));
    let win = window_by_app_id(&mut f, "myapp").unwrap();

    f.state().toggle_fit_window(&win);
    f.double_roundtrip(cid);
    let (fw, fh) = f
        .client(cid)
        .window(&surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    let cw = f.client(cid).window(&surface);
    cw.set_size(fw as u16, fh as u16);
    cw.attach_new_buffer();
    cw.ack_last_and_commit();
    f.double_roundtrip(cid);
    assert!(f.state().stage.is_fit(&win), "precondition: fit");

    f.state().toggle_fit_window(&win);
    let root = server_surface(&win);
    assert!(
        f.state().pending_recenter.contains_key(&root.id()),
        "precondition: an unfit-exit recenter is owed"
    );

    let sid = insert_suspended(&mut f, 1, "myapp", (1400, 900), (400, 300));
    f.state().relaunch_suspended(sid);
    f.state().expire_relaunch_fallback_for_test(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    present_token(&mut f, cid, &surface, token);

    let adopted = window_by_app_id(&mut f, "myapp").expect("adopted");
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((1400, 900))),
        "precondition: adopt seated the window at the stand-in's slot"
    );

    settle_resize(&mut f, cid, &surface, (400, 300));

    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((1400, 900))),
        "the adopt configure's own settle must not re-map the window out of the stand-in's slot"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn later_token_rehomes_an_already_adopted_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid1 = insert_suspended(&mut f, 1, "myapp", (100, 100), (400, 300));
    let sid2 = insert_suspended(&mut f, 2, "myapp", (900, 600), (500, 350));
    let susp2 = StageWindow::Suspended(f.state().find_suspended(sid2).unwrap());
    let eid2 = f.state().stage.id_of(&susp2).unwrap();

    f.state().relaunch_suspended(sid1);
    f.state().relaunch_suspended(sid2);
    let token1 = f.state().pending_relaunch_token_for_test(sid1).unwrap();
    let token2 = f.state().pending_relaunch_token_for_test(sid2).unwrap();

    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token1);
    finish_window(&mut f, cid, &surface, (300, 200));
    assert!(
        !f.state().is_suspended_launching(sid1),
        "stand-in #1's relaunch settled first"
    );

    present_token(&mut f, cid, &surface, token2);

    let adopted = window_by_app_id(&mut f, "myapp").expect("adopted");
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid2),
        "took stand-in #2's ElementId"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((900, 600))),
        "rehomed onto stand-in #2's rect"
    );
    assert!(
        f.client(cid)
            .window(&surface)
            .configures_received
            .iter()
            .any(|(_, c)| c.size == (500, 350)),
        "configured to stand-in #2's body size"
    );
    assert!(!suspended_present(&mut f), "both stand-ins were consumed");
    assert_eq!(f.state().debug_counters()["pending_relaunches"], 0);
    assert_eq!(token_count(&mut f), 0, "both tokens were deregistered");

    settle_resize(&mut f, cid, &surface, (500, 350));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn identity_fallback_adopts_fifo_within_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid1 = insert_suspended(&mut f, 1, "myapp", (100, 100), (400, 300));
    let sid2 = insert_suspended(&mut f, 2, "myapp", (900, 600), (500, 350));
    let susp1 = StageWindow::Suspended(f.state().find_suspended(sid1).unwrap());
    let e1 = f.state().stage.id_of(&susp1).unwrap();
    let susp2 = StageWindow::Suspended(f.state().find_suspended(sid2).unwrap());
    let e2 = f.state().stage.id_of(&susp2).unwrap();

    f.state().relaunch_suspended(sid1);
    f.state().relaunch_suspended(sid2);

    let cid = f.add_client();
    let s1 = map_window(&mut f, cid, "myapp", (300, 200));
    let w1 = f.state().stage.window_by_id(e1).unwrap().clone();
    assert!(w1.client().is_some(), "sid1's slot now holds a live window");
    assert_eq!(
        f.state().stage.position_of_i32(&w1),
        Some(Point::from((100, 100)))
    );

    let s2 = map_window(&mut f, cid, "myapp", (300, 200));
    let w2 = f.state().stage.window_by_id(e2).unwrap().clone();
    assert!(w2.client().is_some(), "sid2's slot now holds a live window");
    assert_eq!(
        f.state().stage.position_of_i32(&w2),
        Some(Point::from((900, 600)))
    );

    assert!(!suspended_present(&mut f), "both stand-ins were adopted");
    assert_eq!(f.state().debug_counters()["pending_relaunches"], 0);
    assert_eq!(token_count(&mut f), 0);

    settle_resize(&mut f, cid, &s1, (400, 300));
    settle_resize(&mut f, cid, &s2, (500, 350));
    f.touch_all_windows();
    client_close(&mut f, cid, &s1);
    client_close(&mut f, cid, &s2);
}

#[test]
fn identity_fallback_expiry_yields_normal_placement() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (200, 200), (400, 300));
    f.state().relaunch_suspended(sid);
    f.state().expire_relaunch_fallback_for_test(sid);

    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (300, 200));
    let mapped = mapped_client(&mut f, "myapp").expect("the window mapped");
    assert_ne!(
        f.state().stage.position_of_i32(&mapped),
        Some(Point::from((200, 200))),
        "the expired fallback did not capture the window"
    );
    assert!(suspended_present(&mut f), "the stand-in is still dormant");
    assert!(
        f.state().is_suspended_launching(sid),
        "still pending after fallback lapse"
    );

    f.state().dismiss_suspended(sid);
    assert_eq!(token_count(&mut f), 0);
    client_close(&mut f, cid, &surface);
}

#[test]
fn late_token_does_not_adopt_a_fullscreen_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);

    let sid = insert_suspended(&mut f, 1, "myapp", (400, 300), (500, 350));
    f.state().focus_and_raise_suspended(sid);
    assert!(f.state().relaunch_suspended(sid));
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    f.state().expire_relaunch_fallback_for_test(sid);

    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (300, 200));
    f.client(cid).window(&surface).set_fullscreen(None);
    f.double_roundtrip(cid);
    let window = mapped_client(&mut f, "myapp").expect("mapped");
    assert!(
        f.state().is_window_fullscreen(&window),
        "the window entered fullscreen"
    );

    present_token(&mut f, cid, &surface, token);

    assert!(
        f.state().is_window_fullscreen(&window),
        "the window stays fullscreen — not ripped out of the map"
    );
    assert!(
        !suspended_present(&mut f),
        "the obsolete stand-in was dismissed"
    );
    assert_eq!(
        f.state().debug_counters()["pending_relaunches"],
        0,
        "the pending relaunch was consumed"
    );
    assert_eq!(token_count(&mut f), 0, "the token was deregistered");

    let out_name = f
        .state()
        .stage
        .fullscreen_output_of(&window)
        .unwrap()
        .to_string();
    let output = f.state().output_by_name(&out_name).unwrap();
    f.state().exit_fullscreen_on(&output);
    assert!(
        !f.state().stage.has_fullscreen(),
        "fullscreen exited cleanly"
    );

    client_close(&mut f, cid, &surface);
}

#[test]
fn late_token_does_not_adopt_a_widget_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config(
        "[[window_rules]]\napp_id = \"myapp\"\nwidget = true\n",
    ));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let widget = map_window(&mut f, cid, "myapp", (300, 200));
    let widget_win = window_by_app_id(&mut f, "myapp").unwrap();
    let pos_before = f.state().stage.position_of_i32(&widget_win);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    present_token(&mut f, cid, &widget, token);

    assert_eq!(
        f.state().stage.position_of_i32(&widget_win),
        pos_before,
        "the widget was not relocated"
    );
    assert!(
        !suspended_present(&mut f),
        "the now-stale stand-in was dismissed"
    );
    assert_eq!(
        f.state().debug_counters()["pending_relaunches"],
        0,
        "the pending relaunch was consumed"
    );
    assert_eq!(token_count(&mut f), 0, "the token was deregistered");

    client_close(&mut f, cid, &widget);
}

#[test]
fn late_token_does_not_adopt_a_dialog() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let parent = map_window(&mut f, cid, "myapp", (300, 200));
    let parent_toplevel = f.client(cid).window(&parent).xdg_toplevel.clone();
    let dialog = f.client(cid).create_window();
    let dsurface = dialog.surface.clone();
    dialog.set_app_id("dialog");
    dialog.set_parent(Some(&parent_toplevel));
    dialog.commit();
    f.roundtrip(cid);
    let dwin = f.client(cid).window(&dsurface);
    dwin.set_size(300, 200);
    dwin.attach_new_buffer();
    dwin.ack_last_and_commit();
    f.double_roundtrip(cid);
    let dialog_win = window_by_app_id(&mut f, "dialog").unwrap();
    let pos_before = f.state().stage.position_of_i32(&dialog_win);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    present_token(&mut f, cid, &dsurface, token);

    assert_eq!(
        f.state().stage.position_of_i32(&dialog_win),
        pos_before,
        "the dialog was not relocated"
    );
    assert!(
        !suspended_present(&mut f),
        "the now-stale stand-in was dismissed"
    );
    assert_eq!(
        f.state().debug_counters()["pending_relaunches"],
        0,
        "the pending relaunch was consumed"
    );
    assert_eq!(token_count(&mut f), 0, "the token was deregistered");

    client_close(&mut f, cid, &dsurface);
    client_close(&mut f, cid, &parent);
}

#[test]
fn late_token_does_not_adopt_a_pinned_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config(
        "[[window_rules]]\napp_id = \"myapp\"\npinned_to_screen = true\n",
    ));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let win_surface = map_window(&mut f, cid, "myapp", (300, 200));
    let pinned = window_by_app_id(&mut f, "myapp").unwrap();
    assert!(f.state().is_pinned(&pinned), "the window pinned via rule");
    let site_before = f.state().stage.pin_of(&pinned).cloned();

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    present_token(&mut f, cid, &win_surface, token);

    assert!(
        f.state().is_pinned(&pinned),
        "the window stayed pinned — not adopted"
    );
    assert_eq!(
        f.state().stage.pin_of(&pinned).cloned(),
        site_before,
        "the pin site is unchanged"
    );
    assert!(
        !suspended_present(&mut f),
        "the stale stand-in was dismissed"
    );
    assert_eq!(f.state().debug_counters()["pending_relaunches"], 0);
    assert_eq!(token_count(&mut f), 0, "the token was deregistered");

    client_close(&mut f, cid, &win_surface);
}

#[test]
fn adopt_of_unfocused_window_keeps_focus_history() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let a = map_window(&mut f, cid, "myapp", (300, 200));
    let bid = f.add_client();
    let b = map_window(&mut f, bid, "other", (300, 200));
    let a_win = window_by_app_id(&mut f, "myapp").unwrap();
    let b_win = window_by_app_id(&mut f, "other").unwrap();
    assert_eq!(
        f.state().focused_window().as_ref(),
        Some(&b_win),
        "B holds focus, A is unfocused"
    );
    let order_before = mru_client_order(&mut f);
    assert_eq!(
        order_before,
        vec![b_win.clone(), a_win.clone()],
        "MRU is [B, A] before adoption — A trails B"
    );

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    present_token(&mut f, cid, &a, token);

    let adopted = window_by_app_id(&mut f, "myapp").expect("A adopted the slot");
    assert_eq!(
        f.state().focused_window().as_ref(),
        Some(&b_win),
        "focus stayed on B — the non-refocus adopt path ran"
    );
    assert_eq!(
        mru_client_order(&mut f),
        vec![b_win, adopted],
        "the adopted window kept A's exact MRU slot (behind B), not front-pushed or dropped"
    );

    settle_resize(&mut f, cid, &a, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &a);
    client_close(&mut f, bid, &b);
}

#[test]
fn mid_move_grab_defers_adoption_then_adopts_when_it_ends() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let existing = map_window(&mut f, cid, "myapp", (300, 200));
    let win = window_by_app_id(&mut f, "myapp").unwrap();
    let pos_before = f.state().stage.position_of_i32(&win);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    f.state().relaunch_suspended(sid);
    f.state().expire_relaunch_fallback_for_test(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    f.state().arm_interactive_move(&win);
    present_token(&mut f, cid, &existing, token);

    assert_eq!(
        f.state().stage.position_of_i32(&win),
        pos_before,
        "the window was not teleported out from under its grab"
    );
    assert!(
        suspended_present(&mut f),
        "the stand-in was retained, not dismissed"
    );
    assert_eq!(
        f.state().debug_counters()["pending_relaunches"],
        1,
        "the pending relaunch stays live for its TTL"
    );
    assert_eq!(token_count(&mut f), 1, "the token was not deregistered");
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "the adopt was stashed for the grab's release"
    );

    f.state().disarm_interactive_move(&win);
    f.pump(1);

    let adopted = window_by_app_id(&mut f, "myapp").expect("adopted once the grab ended");
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "took the stand-in's ElementId"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((800, 500))),
        "relocated onto the stand-in rect after the grab cleared"
    );
    assert!(
        !suspended_present(&mut f),
        "the stand-in was consumed by the adopt"
    );

    settle_resize(&mut f, cid, &existing, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &existing);
}

#[test]
fn first_commit_adopt_defers_under_a_stand_in_drag_then_lands_on_release() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    f.state().arm_interactive_move(&sid);

    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (300, 200));

    let placed = mapped_client(&mut f, "myapp").expect("the window mapped");
    assert!(
        suspended_present(&mut f),
        "the stand-in survived the commit that would have consumed it"
    );
    assert_ne!(
        f.state().stage.id_of(&placed),
        Some(eid),
        "the window was placed on its own, not seated in the dragged stand-in's slot"
    );
    assert!(
        f.state().camera_target().is_none(),
        "the placement staged no camera flight: a pan warps the pointer into the live grab"
    );
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "the adopt was stashed for the grab's release"
    );
    assert_eq!(
        f.state().debug_counters()["pending_relaunches"],
        1,
        "the pending relaunch stays live for its TTL"
    );
    assert_eq!(token_count(&mut f), 1, "the token was not deregistered");

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    let adopted = window_by_app_id(&mut f, "myapp").expect("adopted once the grab ended");
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "took the stand-in's ElementId"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((800, 500))),
        "relocated onto the stand-in rect after the grab cleared"
    );
    assert!(
        !suspended_present(&mut f),
        "the stand-in was consumed by the adopt"
    );
    assert_eq!(f.state().debug_counters()["deferred_adoptions"], 0);

    let adopted_id = server_surface(&adopted).id();
    assert!(
        !f.state().stable_snap_rects.contains_key(&adopted_id),
        "the rect the normal placement cached left with the adopt"
    );
    assert!(
        f.state().pending_adopt_settle.contains_key(&adopted_id),
        "the adopt owes one until the client draws the body size"
    );

    settle_resize(&mut f, cid, &surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn token_adopt_defers_under_a_stand_in_drag_then_lands_on_release() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let existing = map_window(&mut f, cid, "myapp", (300, 200));
    let win = window_by_app_id(&mut f, "myapp").unwrap();
    let pos_before = f.state().stage.position_of_i32(&win);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    f.state().arm_interactive_move(&sid);
    present_token(&mut f, cid, &existing, token);

    assert_eq!(
        f.state().stage.position_of_i32(&win),
        pos_before,
        "the window was not teleported into the dragged slot"
    );
    assert!(
        suspended_present(&mut f),
        "the stand-in was retained, not dismissed"
    );
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "the adopt was stashed for the grab's release"
    );
    assert_eq!(
        f.state().debug_counters()["pending_relaunches"],
        1,
        "the pending relaunch stays live for its TTL"
    );
    assert_eq!(token_count(&mut f), 1, "the token was not deregistered");

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    let adopted = window_by_app_id(&mut f, "myapp").expect("adopted once the drag ended");
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "took the stand-in's ElementId"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((800, 500))),
        "relocated onto the stand-in rect after the grab cleared"
    );
    assert!(
        !suspended_present(&mut f),
        "the stand-in was consumed by the adopt"
    );

    settle_resize(&mut f, cid, &existing, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &existing);
}

#[test]
fn an_adopt_deferred_past_the_relaunch_deadline_leaves_a_stale_stand_in() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    f.state().arm_interactive_move(&sid);
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (300, 200));
    assert_eq!(f.state().debug_counters()["deferred_adoptions"], 1);

    f.state()
        .sweep_pending_relaunches(Instant::now() + Duration::from_secs(31));
    assert_eq!(f.state().debug_counters()["pending_relaunches"], 0);

    f.pump(1);
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        0,
        "the liveness sweep drained the stash without waiting for the release"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    assert!(
        suspended_present(&mut f),
        "the stand-in stays behind as a stale duplicate"
    );
    let placed = mapped_client(&mut f, "myapp").expect("the window kept its own placement");
    assert_ne!(
        f.state().stage.id_of(&placed),
        Some(eid),
        "the expired relaunch was not revived into an adopt"
    );

    f.state().dismiss_suspended(sid);
    client_close(&mut f, cid, &surface);
}

#[test]
fn a_token_re_presented_under_the_grab_stays_one_deferred_adopt() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let existing = map_window(&mut f, cid, "myapp", (300, 200));
    let win = window_by_app_id(&mut f, "myapp").unwrap();
    let pos_before = f.state().stage.position_of_i32(&win);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    f.state().arm_interactive_move(&win);
    present_token(&mut f, cid, &existing, token.clone());
    present_token(&mut f, cid, &existing, token);

    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "the re-presented token replaced the stash rather than stacking a second entry"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&win),
        pos_before,
        "neither presentation teleported the window out from under its grab"
    );
    assert!(suspended_present(&mut f), "the stand-in was retained");
    assert_eq!(token_count(&mut f), 1, "the token was not deregistered");

    f.state().disarm_interactive_move(&win);
    f.pump(1);

    let adopted = window_by_app_id(&mut f, "myapp").expect("adopted once the grab ended");
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "took the stand-in's ElementId"
    );
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        0,
        "the single stash entry drained"
    );
    assert!(!suspended_present(&mut f));

    settle_resize(&mut f, cid, &existing, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &existing);
}

struct DeferredAdoptCase<'a> {
    rules: &'a str,
    before_first_commit: fn(&mut Fixture, ClientId, &ClientSurface),
    size_pass: Option<(u16, u16)>,
    before_size_pass: fn(&mut Fixture, ClientId, &ClientSurface),
    widget: bool,
}

impl Default for DeferredAdoptCase<'_> {
    fn default() -> Self {
        Self {
            rules: "",
            before_first_commit: |_, _, _| {},
            size_pass: None,
            before_size_pass: |_, _, _| {},
            widget: false,
        }
    }
}

fn assert_a_deferred_first_commit_adopt_wins(case: DeferredAdoptCase) {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config(case.rules));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    f.state().relaunch_suspended(sid);
    f.state().expire_relaunch_fallback_for_test(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    f.state().arm_interactive_move(&sid);

    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    (case.before_first_commit)(&mut f, cid, &surface);
    finish_window(&mut f, cid, &surface, (300, 200));
    if let Some(size) = case.size_pass {
        (case.before_size_pass)(&mut f, cid, &surface);
        settle_resize(&mut f, cid, &surface, size);
    }

    let placed = mapped_client(&mut f, "myapp").expect("the window mapped");
    assert!(
        suspended_present(&mut f),
        "the stand-in survived the commit that would have consumed it"
    );
    assert!(
        !f.state().is_window_fullscreen(&placed) && !f.state().is_pinned(&placed),
        "the membership was suppressed for the deferral, not established and then torn down"
    );
    if !case.widget {
        assert!(
            f.state().camera_target().is_none(),
            "the placement staged no camera flight: a pan warps the pointer into the live grab"
        );
    }
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "the adopt was stashed for the grab's release"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    let adopted = mapped_client(&mut f, "myapp").expect("the deferred adopt landed");
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "took the stand-in's slot — nothing dismissed it at the flush"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((800, 500))),
        "relocated onto the stand-in rect the user dragged it to"
    );
    assert!(
        !suspended_present(&mut f),
        "the stand-in was consumed by the adopt, not dismissed"
    );

    settle_resize(&mut f, cid, &surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn a_fullscreen_rule_loses_to_a_deferred_first_commit_adopt() {
    assert_a_deferred_first_commit_adopt_wins(DeferredAdoptCase {
        rules: r#"
[[window_rules]]
app_id = "myapp"
fullscreen = true
"#,
        ..Default::default()
    });
}

#[test]
fn a_pin_rule_loses_to_a_deferred_first_commit_adopt() {
    assert_a_deferred_first_commit_adopt_wins(DeferredAdoptCase {
        rules: r#"
[[window_rules]]
app_id = "myapp"
pinned_to_screen = true
"#,
        ..Default::default()
    });
}

#[test]
fn a_widget_rule_loses_to_a_deferred_first_commit_adopt() {
    assert_a_deferred_first_commit_adopt_wins(DeferredAdoptCase {
        rules: r#"
[[window_rules]]
app_id = "myapp"
widget = true
"#,
        widget: true,
        ..Default::default()
    });
}

#[test]
fn a_widget_whose_first_commit_adopt_was_deferred_stacks_below_every_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "myapp"
widget = true
"#,
    ));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let below_id = f.add_client();
    map_window(&mut f, below_id, "below", (400, 300));
    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let standin = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let slot = f.state().stage.id_of(&standin);
    assert!(
        stage_index(&mut f, "myapp") > stage_index(&mut f, "below"),
        "setup: the stand-in sits above `below`, so its slot is one a widget must leave"
    );

    let cid = f.add_client();
    hide_under_a_stand_in_drag(&mut f, cid, sid);
    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    let adopted = mapped_client(&mut f, "myapp").expect("the relaunched window mapped");
    assert_eq!(
        (adopted.is_widget(), f.state().stage.id_of(&adopted)),
        (true, slot),
        "setup: (is a widget, stage slot) of the relaunched window"
    );
    assert_every_widget_stacks_below_every_window(&mut f);
}

#[test]
fn a_pin_rule_with_a_size_loses_to_a_deferred_first_commit_adopt() {
    assert_a_deferred_first_commit_adopt_wins(DeferredAdoptCase {
        rules: r#"
[[window_rules]]
title = "ready"
pinned_to_screen = true
size = [500, 400]
"#,
        before_first_commit: name_the_window,
        size_pass: Some((500, 400)),
        ..Default::default()
    });
}

#[test]
fn a_fullscreen_rule_with_a_size_loses_to_a_deferred_first_commit_adopt() {
    assert_a_deferred_first_commit_adopt_wins(DeferredAdoptCase {
        rules: r#"
[[window_rules]]
title = "ready"
fullscreen = true
size = [500, 400]
"#,
        before_first_commit: name_the_window,
        size_pass: Some((500, 400)),
        ..Default::default()
    });
}

fn name_the_window(f: &mut Fixture, cid: ClientId, surface: &ClientSurface) {
    f.client(cid).window(surface).set_title("ready");
    f.roundtrip(cid);
}

#[test]
fn a_client_queued_fullscreen_loses_to_a_deferred_first_commit_adopt() {
    assert_a_deferred_first_commit_adopt_wins(DeferredAdoptCase {
        before_first_commit: |f, cid, surface| {
            f.client(cid).window(surface).set_fullscreen(None);
            f.roundtrip(cid);
        },
        ..Default::default()
    });
}

#[test]
fn a_fullscreen_queued_between_placement_passes_loses_to_a_deferred_adopt() {
    assert_a_deferred_first_commit_adopt_wins(DeferredAdoptCase {
        rules: r#"
[[window_rules]]
title = "ready"
size = [500, 400]
"#,
        before_first_commit: name_the_window,
        size_pass: Some((500, 400)),
        before_size_pass: |f, cid, surface| {
            f.client(cid).window(surface).set_fullscreen(None);
            f.roundtrip(cid);
        },
        ..Default::default()
    });
}

#[test]
fn a_flush_under_the_live_grab_leaves_the_dragged_stand_in_alone() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    f.state().arm_interactive_move(&sid);
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (300, 200));
    assert_eq!(f.state().debug_counters()["deferred_adoptions"], 1);

    f.client(cid).window(&surface).set_fullscreen(None);
    f.roundtrip(cid);
    let placed = mapped_client(&mut f, "myapp").unwrap();
    assert!(
        !f.state().is_window_fullscreen(&placed),
        "precondition: a hidden window takes no fullscreen membership"
    );

    let other_cid = f.add_client();
    let other_surface = map_window(&mut f, other_cid, "other", (200, 200));
    let other = window_by_app_id(&mut f, "other").unwrap();
    f.state().arm_interactive_move(&other);
    f.state().disarm_interactive_move(&other);
    f.pump(1);

    assert!(
        suspended_present(&mut f),
        "the stand-in the user is still dragging survived the flush"
    );
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "the entry deferred again instead of resolving under the live grab"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);
    assert!(
        !suspended_present(&mut f),
        "with no grab left, a window that went fullscreen drops the stand-in"
    );
    assert!(
        f.state().is_window_fullscreen(&placed),
        "the window kept the fullscreen it asked for"
    );
    assert_eq!(f.state().debug_counters()["deferred_adoptions"], 0);

    client_close(&mut f, other_cid, &other_surface);
    client_close(&mut f, cid, &surface);
}

#[test]
fn an_adopt_deferred_by_a_client_resize_lands_when_the_resize_settles() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    let out = f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let existing = map_window(&mut f, cid, "myapp", (400, 300));
    let win = window_by_app_id(&mut f, "myapp").unwrap();
    f.state()
        .map_window(StageWindow::Client(win.clone()), (400, 300), true);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    install_client_resize_grab(
        &mut f,
        &win,
        xdg_toplevel::ResizeEdge::Right,
        Point::from((800.0, 450.0)),
        out,
        ClusterResizeSnapshot::empty(),
    );
    present_token(&mut f, cid, &existing, token);

    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "the resize half of the grab check deferred the adopt"
    );
    assert!(suspended_present(&mut f), "the stand-in was retained");

    motion(&mut f, Point::from((900.0, 450.0)));
    f.double_roundtrip(cid);
    adopt_last_configure(&mut f, cid, &existing);

    end_grab(&mut f);
    f.pump(1);
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "the grab's release alone leaves it stashed — the surface is still mid-settle"
    );

    f.double_roundtrip(cid);
    adopt_last_configure(&mut f, cid, &existing);
    f.pump(1);

    let adopted = mapped_client(&mut f, "myapp").expect("the deferred adopt landed");
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "took the stand-in's ElementId once the resize settled"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((800, 500))),
        "relocated onto the stand-in rect"
    );
    assert!(!suspended_present(&mut f), "the stand-in was consumed");
    assert_eq!(f.state().debug_counters()["deferred_adoptions"], 0);

    settle_resize(&mut f, cid, &existing, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &existing);
}

#[test]
fn dismiss_in_flight_lets_late_token_map_normally() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (300, 300), (400, 300));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    f.state().dismiss_suspended(sid);
    assert!(!suspended_present(&mut f));
    assert_eq!(f.state().debug_counters()["pending_relaunches"], 0);
    assert_eq!(
        token_count(&mut f),
        0,
        "the token was deregistered on dismiss"
    );

    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    assert_eq!(
        f.state()
            .map_pending
            .values()
            .filter(|p| p.adoption.is_some())
            .count(),
        0,
        "a stale token leaves no stash"
    );
    finish_window(&mut f, cid, &surface, (300, 200));
    assert!(
        window_by_app_id(&mut f, "myapp").is_some(),
        "the window mapped normally"
    );

    client_close(&mut f, cid, &surface);
}

#[test]
fn relaunch_while_pending_is_noop() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (300, 300), (400, 300));
    f.state().take_relaunch_spawns_for_test();

    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    f.state().relaunch_suspended(sid);
    assert_eq!(
        f.state().pending_relaunch_token_for_test(sid),
        Some(token),
        "the token is unchanged (no re-mint)"
    );
    assert_eq!(f.state().debug_counters()["pending_relaunches"], 1);
    assert_eq!(
        f.state().take_relaunch_spawns_for_test().len(),
        1,
        "the app was spawned exactly once"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn a_relaunch_carries_the_session_environment() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);
    f.state().set_session_env("wayland-7");

    let sid = insert_suspended(&mut f, 1, "myapp", (300, 300), (400, 300));
    f.state().take_relaunch_spawns_for_test();
    f.state().relaunch_suspended(sid);

    let spawns = f.state().take_relaunch_spawns_for_test();
    let env = &spawns[0].1;
    assert_eq!(env["WAYLAND_DISPLAY"], "wayland-7");
    assert_eq!(env["XDG_CURRENT_DESKTOP"], "asciiwm");
    assert_eq!(env["XDG_SESSION_TYPE"], "wayland");
    assert_eq!(env["XDG_SESSION_CLASS"], "user");
    assert_eq!(env["XDG_SESSION_DESKTOP"], "asciiwm");

    f.state().dismiss_suspended(sid);
}

#[test]
fn launching_label_reverts_on_deadline() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (300, 300), (400, 300));
    assert!(!f.state().is_suspended_launching(sid));

    f.state().relaunch_suspended(sid);
    assert!(f.state().is_suspended_launching(sid));
    assert_eq!(token_count(&mut f), 1);

    f.state()
        .sweep_pending_relaunches(Instant::now() + Duration::from_secs(31));
    assert!(!f.state().is_suspended_launching(sid), "label reverted");
    assert_eq!(f.state().debug_counters()["pending_relaunches"], 0);
    assert_eq!(token_count(&mut f), 0, "the token was deregistered on GC");
    assert!(suspended_present(&mut f), "the stand-in remains dormant");

    f.state().dismiss_suspended(sid);
}

#[test]
fn relaunch_of_vanished_entry_stays_dormant() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["something-else"]);
    origin_view(&mut f);
    f.state().take_relaunch_spawns_for_test();

    let sid = insert_suspended(&mut f, 1, "myapp", (300, 300), (400, 300));
    f.state().relaunch_suspended(sid);

    assert!(
        !f.state().is_suspended_launching(sid),
        "no pending for a vanished entry"
    );
    assert_eq!(token_count(&mut f), 0);
    assert!(
        f.state().take_relaunch_spawns_for_test().is_empty(),
        "nothing spawned"
    );
    assert!(suspended_present(&mut f));

    f.state().dismiss_suspended(sid);
}

#[test]
fn ipc_relaunch_triggers_relaunch_suspended() {
    use crate::ipc::protocol::{Request, Response, WindowSelector};

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);
    f.state().take_relaunch_spawns_for_test();

    let sid = insert_suspended(&mut f, 1, "myapp", (300, 300), (400, 300));
    let element = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let ipc_id = f.state().stage.id_of(&element).unwrap().0;

    let reply = crate::ipc::dispatch(
        Request::Relaunch(Some(WindowSelector::Id(ipc_id))),
        f.state(),
    );
    assert!(matches!(reply, Ok(Response::Ok)));
    assert!(
        f.state().is_suspended_launching(sid),
        "msg relaunch started a pending relaunch"
    );
    assert_eq!(
        f.state().take_relaunch_spawns_for_test().len(),
        1,
        "the app was spawned"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn adopt_inheriting_focus_delivers_activated() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (500, 500), (600, 400));
    f.state().focus_and_raise_suspended(sid);

    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (300, 200));

    let adopted = window_by_app_id(&mut f, "myapp").expect("relaunched window adopted the slot");
    assert_eq!(
        f.state().focused_window().as_ref(),
        Some(&adopted),
        "the adopted window inherits keyboard focus"
    );
    let configs = f.client(cid).window(&surface).format_recent_configures();
    assert!(
        configs.contains("Activated"),
        "an adopted window inheriting focus must get an Activated configure, got:\n{configs}"
    );
}

fn hide_under_a_stand_in_drag(f: &mut Fixture, cid: ClientId, sid: SuspendedId) -> ClientSurface {
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    f.state().arm_interactive_move(&sid);
    let surface = begin_window(f, cid, "myapp");
    present_token(f, cid, &surface, token);
    finish_window(f, cid, &surface, (300, 200));
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "precondition: the adopt is stashed, which is what hides the window"
    );
    surface
}

fn seat_at(
    f: &mut Fixture,
    window: &smithay::desktop::Window,
    pos: impl Into<asciiwm::canvas::CanvasLoc>,
) {
    f.state()
        .map_window(StageWindow::Client(window.clone()), pos, false);
}

fn release_onto_a_dismissed_stand_in(f: &mut Fixture, sid: SuspendedId) {
    f.state().dismiss_suspended(sid);
    f.state().disarm_interactive_move(&sid);
    f.pump(1);
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        0,
        "precondition: the stash drained, so the window is revealed"
    );
}

#[test]
#[allow(clippy::mutable_key_type)]
fn a_hidden_adopt_is_no_cluster_citizen_until_it_is_revealed() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));

    let nb = f.add_client();
    let nb_surface = map_window(&mut f, nb, "nb", (400, 300));
    let neighbor = window_by_app_id(&mut f, "nb").unwrap();
    let nb_elem = StageWindow::Client(neighbor.clone());
    seat_at(&mut f, &neighbor, (1000, 1000));

    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    let hidden_elem = StageWindow::Client(hidden.clone());

    let gap = f.state().config.snap_gap as i32;
    let nb_right = f.state().snap_rect_for(&nb_elem).unwrap().x_high as i32;
    let bw = f.state().element_border_width(&hidden_elem);
    seat_at(&mut f, &hidden, (nb_right + gap + bw, 1000));

    let clustered = |f: &mut Fixture, w: &StageWindow| {
        let rects = f.state().all_windows_with_snap_rects();
        asciiwm::layout::cluster::cluster_of(&nb_elem, &rects, f.state().config.snap_gap)
            .contains(w)
    };
    assert!(
        !clustered(&mut f, &hidden_elem),
        "a window nothing is drawn for must not be in the neighbor's cluster"
    );

    release_onto_a_dismissed_stand_in(&mut f, sid);

    assert!(
        clustered(&mut f, &hidden_elem),
        "the revealed window clusters from the very rect that was ignored while it was hidden"
    );

    client_close(&mut f, cid, &surface);
    client_close(&mut f, nb, &nb_surface);
}

#[test]
fn a_hidden_adopt_takes_no_focus_or_history_until_it_is_revealed() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let other = f.add_client();
    let other_surface = map_window(&mut f, other, "other", (200, 200));
    let other_window = window_by_app_id(&mut f, "other").unwrap();

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    let hidden_elem = StageWindow::Client(hidden.clone());

    assert_eq!(
        f.state().focused_window(),
        Some(other_window),
        "focus stayed with the window the user can actually see"
    );
    assert!(
        !f.state().stage.focus_history().contains(&hidden_elem),
        "an invisible window has no business in the Alt-Tab cycle"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    let adopted = mapped_client(&mut f, "myapp").expect("the adopt landed");
    assert_eq!(
        f.state().focused_window(),
        Some(adopted.clone()),
        "the reveal hands over the focus the placement withheld"
    );
    assert!(
        f.state()
            .stage
            .focus_history()
            .contains(&StageWindow::Client(adopted)),
        "and the history entry the adopt reads to restore its slot"
    );

    settle_resize(&mut f, cid, &surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
    client_close(&mut f, other, &other_surface);
}

#[test]
fn a_hidden_adopt_is_not_activated_until_it_is_revealed() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();

    assert!(
        !is_activated(&hidden),
        "the placement staged no activation for a window it did not show"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    let adopted = mapped_client(&mut f, "myapp").expect("the adopt landed");
    assert!(
        is_activated(&adopted),
        "the reveal activates it, so the slot it lands in wears the focused chrome"
    );

    settle_resize(&mut f, cid, &surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn no_canvas_hit_test_walk_reaches_a_hidden_adopt() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));

    let under = f.add_client();
    let under_surface = map_window(&mut f, under, "under", (400, 300));
    let below = window_by_app_id(&mut f, "under").unwrap();
    seat_at(&mut f, &below, (1000, 1000));

    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    seat_at(&mut f, &hidden, (1000, 1000));
    let p = Point::from((1100.0, 1050.0));

    assert_eq!(
        f.state().element_under(p).map(|(w, _)| w.clone()),
        Some(below.clone()),
        "element_under answers with the window that is really drawn there"
    );
    assert_eq!(
        f.state().topmost_client_under(p),
        Some(below.clone()),
        "topmost_under too — a hidden window is a skip, never a stop"
    );
    assert_eq!(
        f.state().surface_under(p, None).map(|(t, _)| t.0),
        Some(server_surface(&below)),
        "and surface_under, the foundation the other two are checked against"
    );

    release_onto_a_dismissed_stand_in(&mut f, sid);

    assert_eq!(
        f.state().element_under(p).map(|(w, _)| w.clone()),
        Some(hidden.clone()),
        "revealed in the same place, it takes the point back from the window below"
    );
    assert_eq!(f.state().topmost_client_under(p), Some(hidden.clone()));
    assert_eq!(
        f.state().surface_under(p, None).map(|(t, _)| t.0),
        Some(server_surface(&hidden))
    );

    client_close(&mut f, cid, &surface);
    client_close(&mut f, under, &under_surface);
}

#[test]
fn a_hidden_adopt_does_not_swallow_a_click_on_the_chrome_beneath_it() {
    use crate::decorations::DecorationHit;
    use crate::input::DecoTarget;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));

    let under = f.add_client();
    let under_surface = map_window(&mut f, under, "under", (400, 300));
    let below = window_by_app_id(&mut f, "under").unwrap();
    seat_at(&mut f, &below, (1000, 1000));

    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    seat_at(&mut f, &hidden, (1380, 1050));
    let p = Point::from((1404.0, 1100.0));

    assert!(
        matches!(
            f.state().decoration_under(p),
            Some((DecoTarget::Client(w), DecorationHit::ResizeBorder(_))) if w == below
        ),
        "the resize margin still belongs to the window that draws it"
    );

    release_onto_a_dismissed_stand_in(&mut f, sid);

    assert!(
        f.state().decoration_under(p).is_none(),
        "revealed, its content occludes that margin — which is what makes the \
         assertion above about the hiding and not about the geometry"
    );

    client_close(&mut f, cid, &surface);
    client_close(&mut f, under, &under_surface);
}

#[test]
fn center_window_never_flies_the_camera_to_a_hidden_adopt() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();

    let vc = f.state().viewport_center_canvas();
    seat_at(&mut f, &hidden, (vc.x as i32 - 150, vc.y as i32 - 100));
    assert!(
        f.state().focused_element().is_none(),
        "precondition: nothing is focused, so the nearest-element arm answers"
    );

    f.state().execute_action(&Action::CenterWindow);

    let target = f
        .state()
        .camera_target()
        .expect("the camera flew to the stand-in, the only element it may center");
    assert!(
        target.x > 3000.0 && target.y > 3000.0,
        "the flight went to the far stand-in, not the invisible window over the \
         viewport center: {target:?}"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);
    settle_resize(&mut f, cid, &surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn auto_placement_reserves_no_ground_for_a_hidden_adopt() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));

    let anchor_cid = f.add_client();
    let anchor_surface = map_window(&mut f, anchor_cid, "anchor", (400, 300));
    let anchor = window_by_app_id(&mut f, "anchor").unwrap();
    seat_at(&mut f, &anchor, (900, 500));
    let anchor_elem = StageWindow::Client(anchor.clone());

    let placing_cid = f.add_client();
    let placing_surface = map_window(&mut f, placing_cid, "placing", (300, 200));
    let placing = window_by_app_id(&mut f, "placing").unwrap();

    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();

    let auto_pos = |f: &mut Fixture, placing: &smithay::desktop::Window| {
        let chrome = f
            .state()
            .element_chrome(&StageWindow::Client(placing.clone()));
        f.state()
            .auto_placement_pos(placing, Some(&anchor_elem), Size::from((300, 200)), chrome)
    };

    let slot = auto_pos(&mut f, &placing).expect("auto placement docks beside the anchor");
    seat_at(&mut f, &hidden, slot);
    assert_eq!(
        auto_pos(&mut f, &placing),
        Some(slot),
        "the slot is still free: nothing is drawn on it"
    );

    release_onto_a_dismissed_stand_in(&mut f, sid);

    assert_ne!(
        auto_pos(&mut f, &placing),
        Some(slot),
        "revealed, it does hold the slot — which is what makes the assertion \
         above about the hiding and not about the search order"
    );

    client_close(&mut f, cid, &surface);
    client_close(&mut f, placing_cid, &placing_surface);
    client_close(&mut f, anchor_cid, &anchor_surface);
}

#[test]
fn the_liveness_sweep_reveals_an_adopt_whose_relaunch_lapsed() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    seat_at(&mut f, &hidden, (1000, 1000));

    f.state()
        .sweep_pending_relaunches(Instant::now() + Duration::from_secs(31));
    f.pump(1);

    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        0,
        "the sweep dropped an entry no release could ever land"
    );
    let p = Point::from((1100.0, 1050.0));
    assert_eq!(
        f.state().element_under(p).map(|(w, _)| w.clone()),
        Some(hidden.clone()),
        "the window is on screen and answers for the pointer over it"
    );
    assert!(
        f.state()
            .stage
            .focus_history()
            .contains(&StageWindow::Client(hidden.clone())),
        "and is back in the Alt-Tab cycle its placement kept it out of"
    );
    assert!(
        f.state()
            .stable_snap_rects
            .contains_key(&server_surface(&hidden).id()),
        "the reveal wrote the settled rect nothing else on this path ever would"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);
    f.state().dismiss_suspended(sid);
    client_close(&mut f, cid, &surface);
}

#[test]
fn the_loser_of_a_two_window_race_is_revealed_where_it_stands() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();

    let winner_cid = f.add_client();
    let winner_surface = hide_under_a_stand_in_drag(&mut f, winner_cid, sid);
    let winner = mapped_client(&mut f, "myapp").expect("the token holder mapped");

    let loser_cid = f.add_client();
    let loser_surface = begin_window(&mut f, loser_cid, "myapp");
    finish_window(&mut f, loser_cid, &loser_surface, (300, 200));
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        2,
        "precondition: both windows are stashed against the one stand-in"
    );
    let loser = f
        .state()
        .stage
        .windows()
        .filter_map(|w| w.client())
        .find(|w| w.app_id_or_class().as_deref() == Some("myapp") && **w != winner)
        .cloned()
        .expect("the second window mapped");
    seat_at(&mut f, &loser, (2000, 2000));

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        0,
        "both entries drained on the one release"
    );
    assert_eq!(
        f.state().stage.id_of(&StageWindow::Client(winner.clone())),
        Some(eid),
        "the token holder took the stand-in's slot"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&loser),
        Some(Point::from((2000, 2000))),
        "the orphan kept the placement it was given"
    );
    assert!(
        f.state()
            .stable_snap_rects
            .contains_key(&server_surface(&loser).id()),
        "and was set up there rather than left half-initialised"
    );
    let p = Point::from((2100.0, 2050.0));
    assert_eq!(
        f.state().element_under(p).map(|(w, _)| w.clone()),
        Some(loser.clone()),
        "the orphan is on screen, not hidden for an adopt that can never come"
    );

    settle_resize(&mut f, winner_cid, &winner_surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, winner_cid, &winner_surface);
    client_close(&mut f, loser_cid, &loser_surface);
}

#[test]
fn a_hidden_adopt_cannot_fullscreen_before_it_is_revealed() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    let output = f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();

    f.client(cid).window(&surface).set_fullscreen(None);
    f.double_roundtrip(cid);

    assert!(
        !f.state().is_output_fullscreen(&output),
        "a window nothing is drawn for must never own the output's fullscreen"
    );
    assert!(
        !f.state().is_window_fullscreen(&hidden),
        "and must not be carrying the membership either"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    assert!(
        f.state().is_window_fullscreen(&hidden),
        "the flush hands over the request the hiding held back"
    );
    let restores = f
        .state()
        .stage
        .fullscreen_on(&output.name())
        .map(|fs| (fs.saved_location, fs.saved_size));
    assert_eq!(
        restores,
        Some((
            asciiwm::canvas::CanvasLoc::from((800, 500)),
            Size::from((400, 300))
        )),
        "and the rect its exit restores is the stand-in's — a fullscreen \
         entered ahead of the adopt saves the holding placement instead, and \
         then reads as policy's own, so the adopt drops the stand-in rather \
         than taking it"
    );

    client_close(&mut f, cid, &surface);
}

#[test]
fn a_hidden_adopt_cannot_fit_before_it_is_revealed() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();

    f.client(cid).window(&surface).set_maximized();
    f.double_roundtrip(cid);

    assert!(
        !f.state().stage.is_fit(&hidden),
        "a hidden window takes no fit membership"
    );

    release_onto_a_dismissed_stand_in(&mut f, sid);

    assert!(
        f.state().stage.is_fit(&hidden),
        "the reveal applies the queued fit"
    );

    client_close(&mut f, cid, &surface);
}

#[test]
fn a_second_token_on_a_hidden_window_leaves_it_hidden() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));

    let under = f.add_client();
    let under_surface = map_window(&mut f, under, "under", (400, 300));
    let below = window_by_app_id(&mut f, "under").unwrap();
    seat_at(&mut f, &below, (1000, 1000));

    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    seat_at(&mut f, &hidden, (1000, 1000));
    let p = Point::from((1100.0, 1050.0));

    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    present_token(&mut f, cid, &surface, token);

    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "the second stash superseded the first rather than piling up"
    );
    assert_eq!(
        f.state().element_under(p).map(|(w, _)| w.clone()),
        Some(below.clone()),
        "the window is still hidden: the point belongs to what is drawn there"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    let adopted = mapped_client(&mut f, "myapp").expect("the adopt landed");
    assert!(
        f.state()
            .stage
            .focus_history()
            .contains(&StageWindow::Client(adopted)),
        "and the reveal it was owed still ran, so Alt-Tab can reach it"
    );

    settle_resize(&mut f, cid, &surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
    client_close(&mut f, under, &under_surface);
}

#[test]
fn a_reveal_behind_a_fullscreen_window_does_not_take_its_focus() {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    let output = f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);

    let fs = f.add_client();
    let fs_surface = map_window(&mut f, fs, "fs", (400, 300));
    let fs_window = window_by_app_id(&mut f, "fs").unwrap();
    f.client(fs).window(&fs_surface).set_fullscreen(None);
    f.double_roundtrip(fs);
    adopt_last_configure(&mut f, fs, &fs_surface);
    assert!(
        f.state().is_output_fullscreen(&output),
        "precondition: the output is fullscreen, so the relaunch is background-placed"
    );

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    assert_eq!(
        f.state().focused_window(),
        Some(fs_window.clone()),
        "precondition: the fullscreen window still holds the keyboard"
    );

    release_onto_a_dismissed_stand_in(&mut f, sid);

    assert_eq!(
        f.state().focused_window(),
        Some(fs_window.clone()),
        "the reveal left the keyboard with the window filling the screen"
    );
    assert!(
        !is_activated(&hidden),
        "and did not hand it the focused-window chrome hint either"
    );
    let history = f.state().stage.focus_history().to_vec();
    assert_eq!(
        history.first(),
        Some(&StageWindow::Client(fs_window)),
        "precondition: the front of the cycle is still the fullscreen window"
    );
    assert_eq!(
        history.last(),
        Some(&StageWindow::Client(hidden.clone())),
        "but Alt-Tab can reach the revealed window, at the far end where a \
         window that never held focus belongs"
    );
    assert!(
        f.state()
            .stable_snap_rects
            .contains_key(&server_surface(&hidden).id()),
        "the reveal did run — only it writes this rect on a release that lands \
         no adopt — so the assertions above are about the focus, not about \
         nothing happening"
    );

    client_close(&mut f, cid, &surface);
    client_close(&mut f, fs, &fs_surface);
}

#[test]
fn the_liveness_sweep_reveal_does_not_take_focus_from_elsewhere() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let other = f.add_client();
    let other_surface = map_window(&mut f, other, "other", (200, 200));
    let other_window = window_by_app_id(&mut f, "other").unwrap();

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    seat_at(&mut f, &hidden, (1000, 1000));

    f.state()
        .sweep_pending_relaunches(Instant::now() + Duration::from_secs(31));
    f.pump(1);

    assert_eq!(
        f.state()
            .element_under(Point::from((1100.0, 1050.0)))
            .map(|(w, _)| w.clone()),
        Some(hidden.clone()),
        "precondition: the sweep did reveal it — the window is on screen"
    );
    assert_eq!(
        f.state().focused_window(),
        Some(other_window.clone()),
        "the keyboard stayed where the user left it"
    );
    let history = f.state().stage.focus_history().to_vec();
    assert_eq!(
        history.first(),
        Some(&StageWindow::Client(other_window)),
        "precondition: the window the user is working in still fronts the cycle"
    );
    assert_eq!(
        history.last(),
        Some(&StageWindow::Client(hidden)),
        "and Alt-Tab reaches the revealed window at the far end — the half the \
         reveal does owe, without jumping the queue"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);
    f.state().dismiss_suspended(sid);
    client_close(&mut f, cid, &surface);
    client_close(&mut f, other, &other_surface);
}

#[test]
fn closing_a_hidden_adopt_leaves_no_second_stand_in() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config("[session]\nsuspend_on_close = true"));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);

    client_close(&mut f, cid, &surface);

    assert_eq!(
        f.state()
            .stage
            .windows()
            .filter(|w| w.suspended().is_some())
            .count(),
        1,
        "only the stand-in the user was dragging is left"
    );
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        0,
        "and the stash went with the surface"
    );

    f.state().disarm_interactive_move(&sid);
    f.state().dismiss_suspended(sid);
}

#[test]
fn an_abandoned_reveal_does_not_take_the_fullscreen_it_was_holding() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    let output = f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let other = f.add_client();
    let other_surface = map_window(&mut f, other, "other", (200, 200));
    let other_window = window_by_app_id(&mut f, "other").unwrap();

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    seat_at(&mut f, &hidden, (1000, 1000));

    f.client(cid).window(&surface).set_fullscreen(None);
    f.double_roundtrip(cid);

    f.state()
        .sweep_pending_relaunches(Instant::now() + Duration::from_secs(31));
    f.pump(1);

    assert!(
        !f.state().is_output_fullscreen(&output),
        "the screen did not flip to an app that turned up mid-drag"
    );
    assert!(
        !f.state().is_window_fullscreen(&hidden),
        "and the window took no fullscreen membership on the way in"
    );
    assert_eq!(
        f.state().focused_window(),
        Some(other_window),
        "so the keyboard stayed where the user left it"
    );
    assert_eq!(
        f.state()
            .element_under(Point::from((1100.0, 1050.0)))
            .map(|(w, _)| w.clone()),
        Some(hidden.clone()),
        "and the sweep did reveal it where it stands, so the three assertions \
         above are about the request, not about nothing having happened"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);
    f.state().dismiss_suspended(sid);
    client_close(&mut f, cid, &surface);
    client_close(&mut f, other, &other_surface);
}

#[test]
fn a_hidden_adopt_that_unfullscreens_is_revealed_windowed() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    let output = f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let susp = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let eid = f.state().stage.id_of(&susp).unwrap();
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);

    f.client(cid).window(&surface).set_fullscreen(None);
    f.double_roundtrip(cid);
    f.client(cid).window(&surface).unset_fullscreen();
    f.double_roundtrip(cid);

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    let adopted = mapped_client(&mut f, "myapp").expect("the deferred adopt landed");
    assert!(
        !f.state().is_window_fullscreen(&adopted),
        "the retracted request is not still waiting in the queue at the reveal"
    );
    assert!(
        !f.state().is_output_fullscreen(&output),
        "and nothing owns the output"
    );
    assert_eq!(
        f.state().stage.id_of(&adopted),
        Some(eid),
        "so nothing stood between the adopt and the stand-in's slot"
    );

    settle_resize(&mut f, cid, &surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn a_reveal_mid_cycle_leaves_the_frozen_history_alone() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let others = f.add_client();
    let a_surface = map_window(&mut f, others, "a", (200, 200));
    let b_surface = map_window(&mut f, others, "b", (200, 200));

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    seat_at(&mut f, &hidden, (1000, 1000));

    let anchor = f.state().cycle_anchor();
    f.state().stage.cycle_step(false, anchor.as_ref());
    let frozen = f.state().stage.focus_history().to_vec();
    assert!(
        f.state().stage.cycle_state().is_some(),
        "precondition: a cycle is open over the list below"
    );

    f.state()
        .sweep_pending_relaunches(Instant::now() + Duration::from_secs(31));
    f.pump(1);

    assert_eq!(
        f.state()
            .element_under(Point::from((1100.0, 1050.0)))
            .map(|(w, _)| w.clone()),
        Some(hidden.clone()),
        "precondition: the sweep did reveal it — the window is on screen"
    );
    assert_eq!(
        f.state().stage.focus_history(),
        frozen.as_slice(),
        "the cycle's list is unchanged: a window appearing under it must not \
         shift what the next step lands on"
    );

    f.state().end_cycle();
    f.state().disarm_interactive_move(&sid);
    f.pump(1);
    f.state().dismiss_suspended(sid);
    client_close(&mut f, cid, &surface);
    client_close(&mut f, others, &a_surface);
    client_close(&mut f, others, &b_surface);
}

#[test]
fn a_reveal_does_not_unhide_the_entry_still_waiting_behind_it() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["one", "two"]);
    origin_view(&mut f);

    let released = insert_suspended(&mut f, 1, "one", (800, 500), (400, 300));
    let held = insert_suspended(&mut f, 2, "two", (5000, 5000), (400, 300));

    f.state().relaunch_suspended(released);
    let released_token = f.state().pending_relaunch_token_for_test(released).unwrap();
    f.state().arm_interactive_move(&released);
    let released_cid = f.add_client();
    let released_surface = begin_window(&mut f, released_cid, "one");
    present_token(&mut f, released_cid, &released_surface, released_token);
    finish_window(&mut f, released_cid, &released_surface, (300, 200));

    f.state().relaunch_suspended(held);
    let held_token = f.state().pending_relaunch_token_for_test(held).unwrap();
    f.state().arm_interactive_move(&held);
    let held_cid = f.add_client();
    let held_surface = begin_window(&mut f, held_cid, "two");
    present_token(&mut f, held_cid, &held_surface, held_token);
    finish_window(&mut f, held_cid, &held_surface, (300, 200));
    let held_window = mapped_client(&mut f, "two").unwrap();
    seat_at(&mut f, &held_window, (1400, 100));
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        2,
        "precondition: both adopts are stashed, so both windows are hidden"
    );

    motion(&mut f, Point::from((1500.0, 150.0)));

    f.state().disarm_interactive_move(&released);
    f.pump(1);

    let adopted = mapped_client(&mut f, "one").expect("the released adopt landed");
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((800, 500))),
        "precondition: the release drained its own entry into the stand-in's slot"
    );
    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        1,
        "precondition: the other entry re-deferred under the grab still holding it"
    );
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .current_focus()
            .is_none(),
        "the pointer found nothing where the still-hidden window sits, instead \
         of being handed to a window nothing is drawn for"
    );

    settle_resize(&mut f, released_cid, &released_surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, released_cid, &released_surface);
    f.state().disarm_interactive_move(&held);
    f.pump(1);
    f.state().dismiss_suspended(held);
    client_close(&mut f, held_cid, &held_surface);
}

#[test]
fn ipc_suspend_of_a_hidden_adopt_still_leaves_a_stand_in() {
    use crate::ipc::protocol::{Request, Response, WindowSelector};

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();

    let win_id = f
        .state()
        .stage
        .id_of(&StageWindow::Client(hidden))
        .unwrap()
        .0;
    let reply = crate::ipc::dispatch(
        Request::Suspend(Some(WindowSelector::Id(win_id))),
        f.state(),
    );
    assert!(matches!(reply, Ok(Response::Ok)));

    client_close(&mut f, cid, &surface);

    let stand_ins: Vec<SuspendedId> = f
        .state()
        .stage
        .windows()
        .filter_map(|w| w.suspended().map(|s| s.id))
        .collect();
    assert_eq!(
        stand_ins.len(),
        2,
        "the explicit suspend left its own stand-in beside the one being dragged"
    );

    f.state().disarm_interactive_move(&sid);
    for id in stand_ins {
        f.state().dismiss_suspended(id);
    }
}

#[test]
fn an_activation_for_a_hidden_adopt_moves_neither_the_camera_nor_the_keyboard() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    let output = f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);

    let fs = f.add_client();
    let fs_surface = map_window(&mut f, fs, "fs", (400, 300));
    let fs_window = window_by_app_id(&mut f, "fs").unwrap();
    f.client(fs).window(&fs_surface).set_fullscreen(None);
    f.double_roundtrip(fs);
    adopt_last_configure(&mut f, fs, &fs_surface);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    seat_at(&mut f, &hidden, (9000, 9000));
    f.state().set_camera_target(None);

    let self_activate = |f: &mut Fixture| {
        f.client(cid).request_activation_token(&surface, true);
        f.roundtrip(cid);
        f.client(cid).activate(&surface);
        f.double_roundtrip(cid);
    };
    self_activate(&mut f);

    assert_eq!(
        f.state().focused_window(),
        Some(fs_window.clone()),
        "the keyboard stayed with the window the user is looking at"
    );
    assert!(
        f.state().camera_target().is_none(),
        "and no flight was aimed at the holding placement"
    );
    assert!(
        f.state().is_output_fullscreen(&output),
        "and the screen was not cleared to make room for a window nobody can see"
    );

    release_onto_a_dismissed_stand_in(&mut f, sid);
    self_activate(&mut f);

    assert_eq!(
        f.state().focused_window(),
        Some(hidden.clone()),
        "the refusal above was the hiding, not a request that never arrived"
    );
    assert!(
        f.state().camera_target().is_some(),
        "and the flight it was owed lands once there is something to fly to"
    );
    assert!(
        !f.state().is_output_fullscreen(&output),
        "including the fullscreen exit the activation makes room with"
    );

    client_close(&mut f, cid, &surface);
    client_close(&mut f, fs, &fs_surface);
}

#[test]
fn the_focus_and_camera_primitives_refuse_a_hidden_adopt() {
    use crate::state::FocusTarget;
    use smithay::utils::SERIAL_COUNTER;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);
    f.skip_baseline_check();

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let other = f.add_client();
    let other_surface = map_window(&mut f, other, "other", (400, 300));
    let other_win = window_by_app_id(&mut f, "other").unwrap();

    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    seat_at(&mut f, &hidden, (9000, 9000));
    f.state()
        .raise_and_focus(&other_win, SERIAL_COUNTER.next_serial());
    f.state().set_camera_target(None);

    let topmost = |f: &mut Fixture| f.state().stage.windows().next_back().cloned();
    let on_top = StageWindow::Client(other_win.clone());

    f.state().navigate_to_window(&hidden, NavZoom::Reset);
    assert!(
        f.state().camera_target().is_none(),
        "no camera flight to a window nothing is drawn for"
    );

    f.state()
        .raise_and_focus(&hidden, SERIAL_COUNTER.next_serial());
    assert_eq!(
        topmost(&mut f),
        Some(on_top.clone()),
        "and no raise into a z-slot the adopt is about to replace outright"
    );

    f.state().set_window_focus(
        Some(FocusTarget(server_surface(&hidden))),
        SERIAL_COUNTER.next_serial(),
    );
    assert_eq!(
        f.state().focused_window(),
        Some(other_win.clone()),
        "and the keyboard stays where the user left it"
    );

    release_onto_a_dismissed_stand_in(&mut f, sid);
    f.state()
        .raise_and_focus(&other_win, SERIAL_COUNTER.next_serial());
    f.state().set_camera_target(None);
    f.state().navigate_to_window(&hidden, NavZoom::Reset);
    assert!(f.state().camera_target().is_some());
    assert_eq!(topmost(&mut f), Some(StageWindow::Client(hidden.clone())));
    assert_eq!(f.state().focused_window(), Some(hidden.clone()));

    client_close(&mut f, cid, &surface);
    client_close(&mut f, other, &other_surface);
}

#[test]
fn a_queued_fit_frames_the_slot_the_adopt_lands_in() {
    queued_fit_frames_the_adopted_slot(false);
}

#[test]
fn a_queued_snapped_fit_frames_the_slot_the_adopt_lands_in() {
    queued_fit_frames_the_adopted_slot(true);
}

fn queued_fit_frames_the_adopted_slot(snapped: bool) {
    use smithay::reexports::wayland_server::Resource;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config(&format!(
        "[mouse]\ndecoration_maximize_snapped = {snapped}\n"
    )));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);
    f.skip_baseline_check();

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();

    f.client(cid).window(&surface).set_maximized();
    f.double_roundtrip(cid);

    motion(&mut f, Point::from((4400.0, 4700.0)));

    f.state().disarm_interactive_move(&sid);
    f.pump(1);

    assert!(
        !suspended_present(&mut f),
        "precondition: the adopt took the stand-in's slot"
    );
    assert_eq!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .current_focus()
            .map(|t| t.0),
        Some(server_surface(&hidden)),
        "the pointer found it there — the reveal's pass and the adopt's both \
         ran before the fit moved the window, under a pointer that has not \
         moved since"
    );
    let target = f.state().camera_target();
    assert!(
        target.is_some_and(|t| t.x > 3000.0 && t.y > 3000.0),
        "the fit framed the slot the window landed in — a fit taken ahead of \
         the adopt frames the holding placement instead, and then loses even \
         that when the adopt drops the animation its pan was parked on: \
         {target:?}"
    );
    assert!(
        f.state().stage.is_fit(&hidden),
        "and the membership survives, which a fit taken before the adopt does \
         not — the stage surgery drops it, leaving the client told it is \
         maximized while nothing here agrees"
    );

    let root_id = server_surface(&hidden).id();
    let stable = f.state().stable_snap_rects.get(&root_id).copied();
    if snapped {
        assert!(
            stable.is_some_and(
                |r| (r.x_low, r.x_high, r.y_low, r.y_high) == (4240.0, 6160.0, 4610.0, 5690.0)
            ),
            "the settled footprint is the output-sized fit around the slot's \
             centre: {stable:?}"
        );
    } else {
        assert!(
            stable.is_some_and(
                |r| (r.x_low, r.x_high, r.y_low, r.y_high) == (5000.0, 5400.0, 5000.0, 5300.0)
            ),
            "the settled footprint is the adopted slot, not the fit rect and not \
             nothing: {stable:?}"
        );
    }
    assert!(
        !f.state().pending_adopt_settle.contains_key(&root_id),
        "and the debt is paid rather than left owing for the window's lifetime"
    );

    client_close(&mut f, cid, &surface);
}

#[test]
fn a_close_does_not_follow_into_a_hidden_adopt() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));

    let other = f.add_client();
    let other_surface = map_window(&mut f, other, "other", (400, 300));
    let other_win = window_by_app_id(&mut f, "other").unwrap();

    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);

    let dialog = begin_window(&mut f, cid, "myapp-dialog");
    let parent = f.client(cid).window(&surface).xdg_toplevel.clone();
    f.client(cid).window(&dialog).set_parent(Some(&parent));
    finish_window(&mut f, cid, &dialog, (200, 100));
    let dialog_win = window_by_app_id(&mut f, "myapp-dialog").unwrap();
    f.state()
        .raise_and_focus(&dialog_win, smithay::utils::SERIAL_COUNTER.next_serial());
    assert_eq!(
        f.state().focused_window(),
        Some(dialog_win),
        "precondition: the dialog holds the keyboard, so its close follows"
    );

    client_close(&mut f, cid, &dialog);

    assert_eq!(
        f.state().focused_element(),
        Some(StageWindow::Client(other_win.clone())),
        "the close skipped its invisible parent and landed on a window the \
         user can see"
    );
    assert_eq!(
        f.state().stage.windows().next_back().cloned(),
        Some(StageWindow::Client(other_win)),
        "and raised it — a follow into the hidden parent raises nothing, \
         leaving the focus to drift back through the history on its own"
    );

    f.state().disarm_interactive_move(&sid);
    f.pump(1);
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
    client_close(&mut f, other, &other_surface);
}

#[test]
fn ipc_focus_of_a_hidden_adopt_is_refused() {
    use crate::ipc::protocol::{Request, WindowSelector};

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let other = f.add_client();
    let other_surface = map_window(&mut f, other, "other", (400, 300));
    let other_win = window_by_app_id(&mut f, "other").unwrap();

    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();
    let win_id = f
        .state()
        .stage
        .id_of(&StageWindow::Client(hidden))
        .unwrap()
        .0;

    let reply = crate::ipc::dispatch(Request::Focus(Some(WindowSelector::Id(win_id))), f.state());
    assert!(reply.is_err(), "got {reply:?}");
    assert_eq!(
        f.state().focused_window(),
        Some(other_win),
        "and the keyboard stayed where it was"
    );

    let listed: Vec<bool> = f
        .state()
        .window_inventory()
        .iter()
        .filter(|w| w.app_id == "myapp")
        .map(|w| w.suspended)
        .collect();
    assert_eq!(
        listed,
        vec![true],
        "the app is listed once, as the stand-in — not twice, the second at a \
         placement nothing is drawn at"
    );

    release_onto_a_dismissed_stand_in(&mut f, sid);
    let reply = crate::ipc::dispatch(Request::Focus(Some(WindowSelector::Id(win_id))), f.state());
    assert!(reply.is_ok(), "got {reply:?}");

    client_close(&mut f, cid, &surface);
    client_close(&mut f, other, &other_surface);
}

#[test]
fn an_adopt_that_beats_the_flush_ends_the_hiding_itself() {
    use crate::state::AdoptOrigin;
    use smithay::utils::SERIAL_COUNTER;

    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (5000, 5000), (400, 300));
    let other = f.add_client();
    let other_surface = map_window(&mut f, other, "other", (400, 300));
    let other_win = window_by_app_id(&mut f, "other").unwrap();
    let on_top = StageWindow::Client(other_win.clone());
    f.state()
        .set_suspended_focus(sid, SERIAL_COUNTER.next_serial());

    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);
    let hidden = mapped_client(&mut f, "myapp").unwrap();

    f.state().disarm_interactive_move(&sid);
    let root = server_surface(&hidden);
    f.state()
        .resolve_placed_adopt(&hidden, &root, sid, AdoptOrigin::Activation);

    assert_eq!(
        f.state().debug_counters()["deferred_adoptions"],
        0,
        "the adopt dropped the entry that was hiding its own window"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&hidden),
        Some(Point::from((5000, 5000))),
        "precondition: it took the stand-in's slot"
    );
    assert_eq!(
        f.state().focused_window(),
        Some(hidden.clone()),
        "and its refocus landed, rather than being refused and leaving the \
         intent on a stand-in that no longer exists"
    );

    f.pump(1);

    assert_eq!(
        f.state().stage.windows().next_back().cloned(),
        Some(on_top),
        "the flush found nothing left to reveal — a reveal here raises the \
         window back out of the slot it just inherited"
    );

    settle_resize(&mut f, cid, &surface, (400, 300));
    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
    client_close(&mut f, other, &other_surface);
}

#[test]
fn ipc_relaunch_errors_on_unknown_selector() {
    use crate::ipc::protocol::{Request, WindowSelector};

    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));

    let reply = crate::ipc::dispatch(
        Request::Relaunch(Some(WindowSelector::AppId("nope".into()))),
        f.state(),
    );
    assert!(reply.is_err());
}

fn assert_an_immediate_adopt_drops_the_request(
    request: fn(&mut Fixture, ClientId, &ClientSurface),
) {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (500, 500), (600, 400));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "myapp");
    present_token(&mut f, cid, &surface, token);
    request(&mut f, cid, &surface);
    finish_window(&mut f, cid, &surface, (300, 200));

    let adopted = mapped_client(&mut f, "myapp").expect("relaunched window adopted the slot");
    assert!(
        !suspended_present(&mut f),
        "precondition: the adopt took the stand-in's slot"
    );
    assert!(!f.state().is_window_fullscreen(&adopted));
    assert!(!f.state().stage.is_fit(&adopted));
    assert_eq!(
        f.state().stage.position_of_i32(&adopted),
        Some(Point::from((500, 500))),
        "kept the stand-in's rect"
    );
    let counters = f.state().debug_counters();
    assert_eq!(
        (counters["pending_fullscreen"], counters["pending_fit"]),
        (0, 0),
        "nothing is left queued to apply against the adopted slot later"
    );

    f.touch_all_windows();
    client_close(&mut f, cid, &surface);
}

#[test]
fn an_immediate_adopt_drops_a_queued_fullscreen() {
    assert_an_immediate_adopt_drops_the_request(|f, cid, surface| {
        f.client(cid).window(surface).set_fullscreen(None);
        f.roundtrip(cid);
    });
}

#[test]
fn an_immediate_adopt_drops_a_queued_maximize() {
    assert_an_immediate_adopt_drops_the_request(|f, cid, surface| {
        f.client(cid).window(surface).set_maximized();
        f.roundtrip(cid);
    });
}

fn assert_a_revealed_window_takes_no_focus(rules: &str) {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config(rules));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let other = f.add_client();
    let other_surface = map_window(&mut f, other, "other", (200, 200));
    let other_window = window_by_app_id(&mut f, "other").unwrap();

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    let cid = f.add_client();
    let surface = hide_under_a_stand_in_drag(&mut f, cid, sid);

    release_onto_a_dismissed_stand_in(&mut f, sid);

    let revealed = mapped_client(&mut f, "myapp").unwrap();
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&other_window)),
        "the reveal left the keyboard where it was"
    );
    assert!(
        !is_activated(&revealed),
        "and the Activated hint with the window that holds it"
    );

    client_close(&mut f, cid, &surface);
    client_close(&mut f, other, &other_surface);
}

#[test]
fn a_reveal_under_focus_on_open_false_takes_no_focus() {
    assert_a_revealed_window_takes_no_focus(
        r#"
[[window_rules]]
app_id = "myapp"
focus_on_open = false
"#,
    );
}

#[test]
fn a_reveal_of_a_widget_takes_no_focus() {
    assert_a_revealed_window_takes_no_focus(
        r#"
[[window_rules]]
app_id = "myapp"
widget = true
"#,
    );
}

#[test]
fn a_reveal_of_a_parented_window_takes_focus_and_joins_the_history() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let parent_surface = map_window(&mut f, cid, "parent", (400, 300));
    let parent_toplevel = f.client(cid).window(&parent_surface).xdg_toplevel.clone();
    let other = f.add_client();
    map_window(&mut f, other, "other", (200, 200));
    let other_window = window_by_app_id(&mut f, "other").unwrap();
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&other_window)),
        "precondition: the parent is not the focused window"
    );

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    f.state().arm_interactive_move(&sid);
    let surface = begin_window(&mut f, cid, "myapp");
    f.client(cid)
        .window(&surface)
        .set_parent(Some(&parent_toplevel));
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (300, 200));
    assert_eq!(f.state().debug_counters()["deferred_adoptions"], 1);

    release_onto_a_dismissed_stand_in(&mut f, sid);

    let revealed = mapped_client(&mut f, "myapp").unwrap();
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&revealed)));
    assert!(
        f.state()
            .stage
            .focus_history()
            .contains(&StageWindow::Client(revealed))
    );

    client_close(&mut f, cid, &surface);
    client_close(&mut f, cid, &parent_surface);
}

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

fn relaunch_command(command: &[&str], label: Option<&str>) -> RelaunchCommand {
    RelaunchCommand::new(argv(command), label.map(String::from)).expect("a runnable command")
}

fn info(command: &[&str], label: Option<&str>) -> RelaunchCommandInfo {
    RelaunchCommandInfo {
        command: argv(command),
        label: label.map(String::from),
    }
}

fn relaunch_command_by_id(
    f: &mut Fixture,
    id: u64,
    command: Option<&[&str]>,
    label: Option<&str>,
    clear: bool,
) -> Reply {
    crate::ipc::dispatch(
        Request::RelaunchCommand {
            window: Some(WindowSelector::Id(id)),
            pids: Vec::new(),
            command: command.map(argv),
            label: label.map(String::from),
            clear,
        },
        f.state(),
    )
}

fn relaunch_command_of(f: &mut Fixture, id: u64) -> Option<RelaunchCommandInfo> {
    match relaunch_command_by_id(f, id, None, None, false) {
        Ok(Response::RelaunchCommand(info)) => info,
        other => panic!("expected a RelaunchCommand reply, got {other:?}"),
    }
}

const NO_WINDOWS: u32 = u32::MAX;

fn relaunch_command_by_pids(f: &mut Fixture, pids: Vec<u32>, command: &[&str]) -> Reply {
    crate::ipc::dispatch(
        Request::RelaunchCommand {
            window: None,
            pids,
            command: Some(argv(command)),
            label: None,
            clear: false,
        },
        f.state(),
    )
}

fn stage_id(f: &mut Fixture, app_id: &str) -> u64 {
    let window = mapped_client(f, app_id).unwrap();
    f.state().stage.id_of(&window).unwrap().0
}

#[test]
fn relaunch_uses_the_relaunch_command_over_the_desktop_entry() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let sid = insert_suspended(&mut f, 1, "myapp", (500, 500), (600, 400));
    *f.state()
        .find_suspended(sid)
        .unwrap()
        .relaunch_command
        .borrow_mut() = Some(relaunch_command(
        &["myapp", "--resume", "a b"],
        Some("notes"),
    ));

    assert!(f.state().relaunch_suspended(sid));

    let spawns = f.state().take_relaunch_spawns_for_test();
    assert_eq!(spawns.len(), 1);
    assert_eq!(spawns[0].0, "'myapp' '--resume' 'a b'");
    f.state().dismiss_suspended(sid);
}

#[test]
fn relaunch_command_survives_suspend_and_flows_back_onto_the_adopting_window() {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let first = map_window(&mut f, cid, "myapp", (400, 300));
    let window = mapped_client(&mut f, "myapp").unwrap();
    let command = relaunch_command(&["myapp", "--resume"], Some("notes"));
    RelaunchCommand::set(&window, Some(command.clone()));

    f.state()
        .raise_and_focus(&window, smithay::utils::SERIAL_COUNTER.next_serial());
    f.state().execute_action(&Action::SuspendWindow);
    client_close(&mut f, cid, &first);
    let sid = f
        .state()
        .stage
        .windows()
        .find_map(|w| w.suspended().map(|s| s.id))
        .expect("window was suspended");
    assert_eq!(
        *f.state()
            .find_suspended(sid)
            .unwrap()
            .relaunch_command
            .borrow(),
        Some(command.clone()),
        "the stand-in carries the command"
    );

    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid2 = f.add_client();
    let surface = begin_window(&mut f, cid2, "myapp");
    present_token(&mut f, cid2, &surface, token);
    finish_window(&mut f, cid2, &surface, (300, 200));

    let adopted = mapped_client(&mut f, "myapp").expect("relaunched window adopted the slot");
    assert_eq!(RelaunchCommand::get(&adopted), Some(command));
    f.touch_all_windows();
    client_close(&mut f, cid2, &surface);
}

#[test]
fn relaunch_command_set_over_ipc_survives_suspend_session_relaunch_and_adoption() {
    let tmp = TempDir::new();
    let session_path = tmp.path().join("session.json");
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);
    f.state().session_store.path = Some(session_path.clone());

    let cid = f.add_client();
    let first = map_window(&mut f, cid, "myapp", (400, 300));
    let live_id = stage_id(&mut f, "myapp");
    let command: &[&str] = &["myapp", "--resume", "a b"];
    assert_eq!(
        relaunch_command_by_id(&mut f, live_id, Some(command), Some("notes"), false),
        Ok(Response::Ok)
    );

    let reply = crate::ipc::dispatch(
        Request::Suspend(Some(WindowSelector::Id(live_id))),
        f.state(),
    );
    assert_eq!(reply, Ok(Response::Ok));
    client_close(&mut f, cid, &first);

    let sid = f
        .state()
        .stage
        .windows()
        .find_map(|w| w.suspended().map(|s| s.id))
        .expect("window was suspended");
    let stand_in = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let stand_in_id = f.state().stage.id_of(&stand_in).unwrap().0;
    assert_eq!(
        relaunch_command_of(&mut f, stand_in_id),
        Some(info(command, Some("notes"))),
        "the stand-in carries the command and label"
    );

    f.state().session_store_write_now();
    let envelope = asciiwm::session::read(&session_path);
    let entry = envelope
        .entries
        .iter()
        .find(|e| e.app_id == "myapp")
        .expect("the stand-in is in the session file");
    assert_eq!(
        (entry.relaunch_command.clone(), entry.relaunch_label.clone()),
        (Some(argv(command)), Some("notes".to_string())),
        "the session entry carries the command and label"
    );

    let reply = crate::ipc::dispatch(
        Request::Relaunch(Some(WindowSelector::Id(stand_in_id))),
        f.state(),
    );
    assert_eq!(reply, Ok(Response::Ok));
    let spawns = f.state().take_relaunch_spawns_for_test();
    assert_eq!(spawns.len(), 1);
    assert_eq!(
        spawns[0].0, "'myapp' '--resume' 'a b'",
        "the command runs in place of the desktop entry's Exec"
    );

    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid2 = f.add_client();
    let surface = begin_window(&mut f, cid2, "myapp");
    present_token(&mut f, cid2, &surface, token);
    finish_window(&mut f, cid2, &surface, (300, 200));

    let adopted_id = stage_id(&mut f, "myapp");
    assert_eq!(
        relaunch_command_of(&mut f, adopted_id),
        Some(info(command, Some("notes"))),
        "the adopting window inherits the command and label"
    );
    f.touch_all_windows();
    client_close(&mut f, cid2, &surface);
}

#[test]
fn an_empty_relaunch_command_is_refused_and_the_old_one_kept() {
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (400, 300));
    let id = stage_id(&mut f, "myapp");
    let kept: &[&str] = &["myapp", "--resume"];
    assert_eq!(
        relaunch_command_by_id(&mut f, id, Some(kept), None, false),
        Ok(Response::Ok)
    );

    let empties: [&[&str]; 3] = [&[], &[""], &["", "--resume"]];
    for empty in empties {
        assert!(
            relaunch_command_by_id(&mut f, id, Some(empty), None, false).is_err(),
            "{empty:?} is refused"
        );
    }
    assert_eq!(relaunch_command_of(&mut f, id), Some(info(kept, None)));
    client_close(&mut f, cid, &surface);
}

#[test]
fn relaunch_command_without_a_selector_skips_ancestors_that_own_no_window() {
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (400, 300));
    let command: &[&str] = &["myapp", "--resume"];

    assert_eq!(
        relaunch_command_by_pids(&mut f, vec![NO_WINDOWS, std::process::id()], command),
        Ok(Response::Ok)
    );
    let id = stage_id(&mut f, "myapp");
    assert_eq!(relaunch_command_of(&mut f, id), Some(info(command, None)));
    client_close(&mut f, cid, &surface);
}

#[test]
fn relaunch_command_refuses_to_guess_between_one_processs_windows() {
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    let cid = f.add_client();
    let first = map_window(&mut f, cid, "first", (400, 300));
    let second = map_window(&mut f, cid, "second", (400, 300));

    let err = relaunch_command_by_pids(&mut f, vec![std::process::id()], &["myapp"]).unwrap_err();
    assert!(err.contains("--id"), "the refusal names the way out: {err}");
    for app_id in ["first", "second"] {
        let id = stage_id(&mut f, app_id);
        assert_eq!(
            relaunch_command_of(&mut f, id),
            None,
            "{app_id} got no command"
        );
    }
    client_close(&mut f, cid, &second);
    client_close(&mut f, cid, &first);
}

#[test]
fn relaunch_command_without_a_selector_passes_over_a_dialog() {
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (400, 300));
    let dialog = begin_window(&mut f, cid, "myapp-dialog");
    let parent = f.client(cid).window(&surface).xdg_toplevel.clone();
    f.client(cid).window(&dialog).set_parent(Some(&parent));
    finish_window(&mut f, cid, &dialog, (200, 100));
    let command: &[&str] = &["myapp", "--resume"];

    assert_eq!(
        relaunch_command_by_pids(&mut f, vec![std::process::id()], command),
        Ok(Response::Ok)
    );
    let main_id = stage_id(&mut f, "myapp");
    assert_eq!(
        relaunch_command_of(&mut f, main_id),
        Some(info(command, None))
    );
    let dialog_id = stage_id(&mut f, "myapp-dialog");
    assert_eq!(relaunch_command_of(&mut f, dialog_id), None);
    client_close(&mut f, cid, &dialog);
    client_close(&mut f, cid, &surface);
}

#[test]
fn relaunch_command_without_a_selector_refuses_a_process_with_only_a_widget() {
    let mut f = Fixture::with_config(config(
        "[[window_rules]]\napp_id = \"mywidget\"\nwidget = true\n",
    ));
    f.add_output(1, (1920, 1080));
    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "mywidget", (300, 200));

    let err =
        relaunch_command_by_pids(&mut f, vec![std::process::id()], &["mywidget"]).unwrap_err();
    assert!(
        err.contains("owns no window that can be suspended") && err.contains("--id"),
        "{err}"
    );
    let id = stage_id(&mut f, "mywidget");
    assert_eq!(relaunch_command_of(&mut f, id), None);
    client_close(&mut f, cid, &surface);
}

#[test]
fn relaunch_command_without_a_selector_needs_an_ancestor_that_owns_a_window() {
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (400, 300));

    for pids in [vec![NO_WINDOWS], vec![]] {
        assert!(
            relaunch_command_by_pids(&mut f, pids.clone(), &["myapp"]).is_err(),
            "{pids:?} own no window"
        );
    }
    let id = stage_id(&mut f, "myapp");
    assert_eq!(relaunch_command_of(&mut f, id), None);
    client_close(&mut f, cid, &surface);
}

fn on_a_live_window_and_a_stand_in(check: impl Fn(&mut Fixture, u64)) {
    let mut f = Fixture::with_config(Config::default());
    f.add_output(1, (1920, 1080));
    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (400, 300));
    let live = stage_id(&mut f, "myapp");
    let sid = insert_suspended(&mut f, 1, "other", (800, 500), (400, 300));
    let stand_in = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let stand_in = f.state().stage.id_of(&stand_in).unwrap().0;

    check(&mut f, live);
    check(&mut f, stand_in);

    f.state().dismiss_suspended(sid);
    client_close(&mut f, cid, &surface);
}

#[test]
fn setting_a_relaunch_command_again_without_a_label_drops_the_old_label() {
    on_a_live_window_and_a_stand_in(|f, id| {
        let reply = relaunch_command_by_id(f, id, Some(&["kitty", "nvim"]), Some("notes"), false);
        assert_eq!(reply, Ok(Response::Ok));
        assert_eq!(
            relaunch_command_of(f, id),
            Some(info(&["kitty", "nvim"], Some("notes")))
        );

        let reply = relaunch_command_by_id(f, id, Some(&["kitty"]), None, false);
        assert_eq!(reply, Ok(Response::Ok));
        assert_eq!(relaunch_command_of(f, id), Some(info(&["kitty"], None)));
    });
}

#[test]
fn clearing_a_relaunch_command_drops_its_label() {
    on_a_live_window_and_a_stand_in(|f, id| {
        let reply = relaunch_command_by_id(f, id, Some(&["kitty"]), Some("notes"), false);
        assert_eq!(reply, Ok(Response::Ok));
        assert_eq!(
            relaunch_command_by_id(f, id, None, None, true),
            Ok(Response::Ok)
        );
        assert_eq!(relaunch_command_of(f, id), None);
    });
}

#[test]
fn a_label_without_a_command_is_refused() {
    on_a_live_window_and_a_stand_in(|f, id| {
        let reply = relaunch_command_by_id(f, id, Some(&["kitty"]), None, false);
        assert_eq!(reply, Ok(Response::Ok));

        for clear in [false, true] {
            let reply = relaunch_command_by_id(f, id, None, Some("notes"), clear);
            assert!(reply.is_err(), "refused with clear = {clear}");
        }
        assert_eq!(
            relaunch_command_of(f, id),
            Some(info(&["kitty"], None)),
            "the refused requests changed nothing"
        );

        assert_eq!(
            relaunch_command_by_id(f, id, None, Some(""), true),
            Ok(Response::Ok)
        );
        assert_eq!(relaunch_command_of(f, id), None);
    });
}

#[test]
fn an_empty_label_is_stored_as_none() {
    on_a_live_window_and_a_stand_in(|f, id| {
        let reply = relaunch_command_by_id(f, id, Some(&["kitty"]), Some(""), false);
        assert_eq!(reply, Ok(Response::Ok));
        assert_eq!(relaunch_command_of(f, id), Some(info(&["kitty"], None)));
    });
}

#[test]
fn a_label_is_trimmed_and_one_of_only_spaces_is_none() {
    on_a_live_window_and_a_stand_in(|f, id| {
        let reply = relaunch_command_by_id(f, id, Some(&["kitty"]), Some("  notes \t"), false);
        assert_eq!(reply, Ok(Response::Ok));
        assert_eq!(
            relaunch_command_of(f, id),
            Some(info(&["kitty"], Some("notes")))
        );

        let reply = relaunch_command_by_id(f, id, Some(&["kitty"]), Some("   "), false);
        assert_eq!(reply, Ok(Response::Ok));
        assert_eq!(relaunch_command_of(f, id), Some(info(&["kitty"], None)));

        assert_eq!(
            relaunch_command_by_id(f, id, None, Some("   "), true),
            Ok(Response::Ok)
        );
        assert_eq!(relaunch_command_of(f, id), None);
    });
}

fn command_after_a_relaunch_skips_the_adopt(
    own: Option<RelaunchCommand>,
) -> Option<RelaunchCommand> {
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config(
        "[[window_rules]]\napp_id = \"myapp\"\npinned_to_screen = true\n",
    ));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["myapp"]);
    origin_view(&mut f);

    let cid = f.add_client();
    let surface = map_window(&mut f, cid, "myapp", (300, 200));
    let pinned = window_by_app_id(&mut f, "myapp").unwrap();
    RelaunchCommand::set(&pinned, own);

    let sid = insert_suspended(&mut f, 1, "myapp", (800, 500), (400, 300));
    *f.state()
        .find_suspended(sid)
        .unwrap()
        .relaunch_command
        .borrow_mut() = Some(relaunch_command(&["myapp", "--resume"], Some("notes")));
    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    present_token(&mut f, cid, &surface, token);

    assert!(f.state().is_pinned(&pinned), "not adopted");
    assert!(!suspended_present(&mut f), "the stand-in was dismissed");
    let carried = RelaunchCommand::get(&pinned);
    client_close(&mut f, cid, &surface);
    carried
}

#[test]
fn a_window_that_cannot_adopt_still_inherits_the_relaunch_command() {
    assert_eq!(
        command_after_a_relaunch_skips_the_adopt(None),
        Some(relaunch_command(&["myapp", "--resume"], Some("notes")))
    );
}

#[test]
fn a_window_that_cannot_adopt_keeps_its_own_relaunch_command() {
    let own = relaunch_command(&["myapp", "--own"], None);
    assert_eq!(
        command_after_a_relaunch_skips_the_adopt(Some(own.clone())),
        Some(own)
    );
}

#[derive(Clone, Copy)]
enum FocusAtRelaunch {
    Elsewhere,
    StandIn,
}

const OVERLAP: (f64, f64) = (400.0, 300.0);

struct AdoptOverAWindow {
    f: Fixture,
    below_id: ClientId,
    below: smithay::desktop::Window,
    _tmp: TempDir,
}

fn relaunch_over_a_window(widget: bool, focus: FocusAtRelaunch) -> AdoptOverAWindow {
    let tmp = TempDir::new();
    let rules = if widget {
        "[[window_rules]]\napp_id = \"x\"\nwidget = true\n"
    } else {
        ""
    };
    let mut f = Fixture::with_config(config(rules));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &tmp, &["x"]);

    let below_id = f.add_client();
    map_window(&mut f, below_id, "below", (400, 300));
    let below = window_by_app_id(&mut f, "below").unwrap();
    seat_at(&mut f, &below, (100, 100));
    let elsewhere_id = f.add_client();
    map_window(&mut f, elsewhere_id, "elsewhere", (200, 200));
    let elsewhere = window_by_app_id(&mut f, "elsewhere").unwrap();
    seat_at(&mut f, &elsewhere, (1500, 700));

    let sid = insert_suspended(&mut f, 1, "x", (300, 200), (400, 300));
    match focus {
        FocusAtRelaunch::Elsewhere => f
            .state()
            .raise_and_focus(&elsewhere, smithay::utils::SERIAL_COUNTER.next_serial()),
        FocusAtRelaunch::StandIn => f.state().focus_and_raise_suspended(sid),
    }
    let standin = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let slot = f.state().stage.id_of(&standin);
    assert!(
        stage_index(&mut f, "x") > stage_index(&mut f, "below"),
        "setup: the stand-in sits above `below`, so its slot is one a widget must leave"
    );

    f.state().relaunch_suspended(sid);
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();
    let cid = f.add_client();
    let surface = begin_window(&mut f, cid, "x");
    present_token(&mut f, cid, &surface, token);
    finish_window(&mut f, cid, &surface, (300, 200));

    let adopted = mapped_client(&mut f, "x").expect("the relaunched window mapped");
    assert_eq!(
        (
            adopted.is_widget(),
            f.state().stage.id_of(&adopted),
            f.state().stage.position_of_i32(&adopted),
        ),
        (widget, slot, Some(Point::from((300, 200)))),
        "setup: (is a widget, stage slot, position) of the relaunched window"
    );
    assert!(
        stage_index(&mut f, "below") < stage_index(&mut f, "elsewhere"),
        "setup: nothing raised `below` after it was seated"
    );
    park_view(&mut f, Point::from((0.0, 0.0)), 1.0);
    AdoptOverAWindow {
        f,
        below_id,
        below,
        _tmp: tmp,
    }
}

fn stage_index(f: &mut Fixture, app_id: &str) -> Option<usize> {
    f.state()
        .stage
        .windows()
        .position(|w| w.app_id_or_class().as_deref() == Some(app_id))
}

fn stage_apps(f: &mut Fixture) -> Vec<String> {
    f.state()
        .stage
        .windows()
        .map(|w| w.app_id_or_class().unwrap_or_default())
        .collect()
}

fn keyboard_app(f: &mut Fixture) -> Option<String> {
    f.state().focused_window()?.app_id_or_class()
}

fn pointer_app(f: &mut Fixture) -> Option<String> {
    let surface = pointer_focus(f)?;
    f.state().window_for_surface(&surface)?.app_id_or_class()
}

fn top_of_stage_app(f: &mut Fixture) -> Option<String> {
    f.state().stage.windows().last()?.app_id_or_class()
}

fn assert_a_click_on_the_overlap_raises_and_focuses_below(focus: FocusAtRelaunch) {
    let AdoptOverAWindow {
        mut f,
        below_id,
        below,
        ..
    } = relaunch_over_a_window(true, focus);

    click(&mut f, &FakeDevice::mouse(), Point::from(OVERLAP), BTN_LEFT);
    f.double_roundtrip(below_id);

    assert_eq!(
        (
            keyboard_app(&mut f),
            is_activated(&below),
            top_of_stage_app(&mut f),
            f.client(below_id).state.pointer_buttons.clone(),
        ),
        (
            Some("below".to_string()),
            true,
            Some("below".to_string()),
            vec![(BTN_LEFT, 1), (BTN_LEFT, 0)],
        ),
        "(keyboard focus, below activated, top of the stage, below's buttons)"
    );
}

#[test]
fn a_click_on_a_window_over_a_widget_adopted_while_focus_was_elsewhere_raises_and_focuses_it() {
    assert_a_click_on_the_overlap_raises_and_focuses_below(FocusAtRelaunch::Elsewhere);
}

#[test]
fn a_click_on_a_window_over_a_widget_adopted_from_a_focused_stand_in_raises_and_focuses_it() {
    assert_a_click_on_the_overlap_raises_and_focuses_below(FocusAtRelaunch::StandIn);
}

fn assert_hover_on_the_overlap_enters_below(focus: FocusAtRelaunch) {
    let AdoptOverAWindow { mut f, .. } = relaunch_over_a_window(true, focus);

    pointer_to(&mut f, &FakeDevice::mouse(), Point::from(OVERLAP));

    assert_eq!(pointer_app(&mut f), Some("below".to_string()));
}

#[test]
fn hover_on_a_window_over_a_widget_adopted_while_focus_was_elsewhere_enters_the_window() {
    assert_hover_on_the_overlap_enters_below(FocusAtRelaunch::Elsewhere);
}

#[test]
fn hover_on_a_window_over_a_widget_adopted_from_a_focused_stand_in_enters_the_window() {
    assert_hover_on_the_overlap_enters_below(FocusAtRelaunch::StandIn);
}

fn assert_every_widget_stacks_below_every_window(f: &mut Fixture) {
    let stacking: Vec<(String, bool)> = f
        .state()
        .stage
        .windows()
        .map(|w| (w.app_id_or_class().unwrap_or_default(), w.is_widget()))
        .collect();
    let mut widgets_first = stacking.clone();
    widgets_first.sort_by_key(|(_, widget)| !widget);

    assert_eq!(
        stacking, widgets_first,
        "the stage bottom to top, as (app, is a widget)"
    );
}

fn assert_the_adopted_widget_stacks_below_every_window(focus: FocusAtRelaunch) {
    let AdoptOverAWindow { mut f, .. } = relaunch_over_a_window(true, focus);

    assert_every_widget_stacks_below_every_window(&mut f);
}

#[test]
fn a_widget_adopted_while_focus_was_elsewhere_stacks_below_every_window() {
    assert_the_adopted_widget_stacks_below_every_window(FocusAtRelaunch::Elsewhere);
}

#[test]
fn a_widget_adopted_from_a_focused_stand_in_stacks_below_every_window() {
    assert_the_adopted_widget_stacks_below_every_window(FocusAtRelaunch::StandIn);
}

fn assert_the_adopted_window_keeps_the_stand_ins_place(
    focus: FocusAtRelaunch,
    bottom_to_top: [&str; 3],
) {
    let AdoptOverAWindow { mut f, .. } = relaunch_over_a_window(false, focus);

    assert_eq!(stage_apps(&mut f), bottom_to_top, "the stage bottom to top");
}

#[test]
fn a_window_adopted_while_focus_was_elsewhere_stays_above_the_window_under_its_slot() {
    assert_the_adopted_window_keeps_the_stand_ins_place(
        FocusAtRelaunch::Elsewhere,
        ["below", "x", "elsewhere"],
    );
}

#[test]
fn a_window_adopted_from_a_focused_stand_in_stays_above_the_window_under_its_slot() {
    assert_the_adopted_window_keeps_the_stand_ins_place(
        FocusAtRelaunch::StandIn,
        ["below", "elsewhere", "x"],
    );
}
