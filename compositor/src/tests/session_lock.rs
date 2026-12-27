use std::time::{Duration, Instant};

use asciiwm::canvas::{CanvasPos, canvas_to_screen};
use smithay::desktop::Window;
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::Point;

use smithay::wayland::input_method::InputMethodKeyboardGrab;
use smithay::wayland::session_lock::SessionLockHandler;
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_surface_v1;
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_v1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1;

use crate::state::session_lock::PENDING_LOCK_DEADLINE;
use crate::state::{PointerOver, SessionLock, StageWindow};

use super::client::{ClientId, IdleEvent, LockEvent, TouchEvent};
use super::input_backend::{
    FakeDevice, pointer_relative_motion, pointer_to, pointer_to_screen, touch_cancel_from,
    touch_down, touch_down_screen_from, touch_motion, touch_motion_screen_from, touch_up,
    touch_up_from,
};
use super::touch_output::{left_panel, right_panel, two_panels};
use super::{
    Fixture, PositionOfI32, give_ssd, keyboard_focus, map_top_layer, map_window, pointer_focus,
    server_surface, warnings_during, window_by_app_id,
};

fn origin_view(f: &mut Fixture) {
    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });
}

fn custom_view(f: &mut Fixture, camera: Point<f64, smithay::utils::Logical>, zoom: f64) {
    f.state().set_camera(camera);
    f.state().with_output_state(move |os| {
        os.zoom = zoom;
        os.camera = camera;
    });
}

#[test]
fn lock_clears_pointer_focus_from_the_window_under_the_cursor() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    window_under_pointer(&mut f, id);

    f.client(id).lock_session();
    f.roundtrip(id);

    assert!(f.state().session_lock.is_locked(), "the lock handler ran");
    assert_eq!(
        pointer_focus(&mut f),
        None,
        "pointer focus must not survive lock() pointing at the app behind the lock screen"
    );
}

#[test]
fn lock_stops_a_settled_touch_from_reaching_the_window_it_landed_on() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    origin_view(&mut f);

    let center = center_of(&mut f, &window);
    touch_down(&mut f, center, 0);
    f.double_roundtrip(id);

    assert!(
        f.state().seat.get_touch().unwrap().is_grabbed(),
        "precondition: the finger down installed a live touch grab"
    );

    std::thread::sleep(Duration::from_millis(80));
    f.pump(5);
    f.roundtrip(id);
    assert!(
        f.client(id).state.touch_events.contains(&TouchEvent::Down),
        "precondition: the client's wl_touch saw the finger land — a live, \
         server-tracked touch, not a withheld one"
    );

    f.client(id).lock_session();
    f.roundtrip(id);

    assert!(f.state().session_lock.is_locked(), "the lock handler ran");
    assert!(
        !f.state().seat.get_touch().unwrap().is_grabbed(),
        "a touch grab from before the lock must not survive it"
    );

    let events_before_lift = f.client(id).state.touch_events.clone();
    touch_up(&mut f, 0);
    f.roundtrip(id);

    assert_eq!(
        f.client(id).state.touch_events,
        events_before_lift,
        "a lift on a slot that was already down when the session locked must not \
         reach the window it landed on"
    );
}

const TICK: Duration = Duration::from_millis(16);
const PAST_HOLD: Duration = Duration::from_millis(600);
const MAX_TICKS: usize = 600;

fn center_of(
    f: &mut Fixture,
    window: &smithay::desktop::Window,
) -> Point<f64, smithay::utils::Logical> {
    let pos = f.state().stage.position_of_i32(window).unwrap();
    let size = window.geometry().size;
    Point::from((
        pos.x as f64 + size.w as f64 / 2.0,
        pos.y as f64 + size.h as f64 / 2.0,
    ))
}

fn window_under_pointer(f: &mut Fixture, id: ClientId) -> Window {
    map_window(f, id, "a", (400, 300));
    let window = window_by_app_id(f, "a").unwrap();
    origin_view(f);

    let center = center_of(f, &window);
    pointer_to(f, &FakeDevice::mouse(), center);
    assert_eq!(
        pointer_focus(f),
        Some(server_surface(&window)),
        "precondition: the pointer is focused on the window under the cursor"
    );
    window
}

#[test]
fn lock_does_not_leave_a_deferred_camera_pan_flying() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "fit-me", (400, 300));
    let fit_target = window_by_app_id(&mut f, "fit-me").unwrap();
    f.state()
        .map_window(StageWindow::Client(fit_target.clone()), (0, 0), false);

    map_window(&mut f, id, "drag-me", (400, 300));
    let dragged = window_by_app_id(&mut f, "drag-me").unwrap();
    f.state()
        .map_window(StageWindow::Client(dragged.clone()), (5000, 0), false);

    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
    });

    let target_id = f.state().stage.id_of(&fit_target).unwrap();
    f.state().fit_window(&fit_target);
    let base = Instant::now();
    f.state().tick_window_animations_at(TICK, base);
    assert!(
        f.state().window_animations.start_held(target_id),
        "precondition: the fit is frozen, waiting on the client's redraw"
    );

    let drag_pos = center_of(&mut f, &dragged);
    assert!(
        f.state().try_start_gesture_move(drag_pos, false),
        "precondition: the move grab installed on the other window"
    );

    let past = base + PAST_HOLD;
    for _ in 0..MAX_TICKS {
        f.state().tick_window_animations_at(TICK, past);
        if !f.state().window_animations.start_held(target_id) {
            break;
        }
    }
    assert!(
        !f.state().window_animations.start_held(target_id),
        "precondition: the freeze budget expired, releasing the fit's pan"
    );
    assert!(
        !f.state().deferred_views.is_empty(),
        "precondition: the released pan is deferred behind the live grab"
    );
    assert!(
        f.state().seat.get_pointer().unwrap().is_grabbed(),
        "precondition: the move grab is still live when the session locks"
    );
    assert!(
        f.state().camera_target().is_none(),
        "precondition: nothing has landed the pan yet"
    );

    let output_name = f.state().active_output().unwrap().name();
    let pending = f.state().deferred_views.get(&output_name).unwrap().clone();
    let (camera, zoom) = f
        .state()
        .with_output_state(|os| (os.camera, os.zoom))
        .unwrap();
    assert_eq!(
        (camera, zoom),
        (pending.staged_camera, pending.staged_zoom),
        "precondition: the deferred pan's camera/zoom guard must still pass at landing time"
    );

    f.client(id).lock_session();
    f.roundtrip(id);

    assert!(f.state().session_lock.is_locked(), "the lock handler ran");
    assert!(
        f.state().camera_target().is_none(),
        "a pan the grab teardown lands during lock() must not survive as a \
         live camera flight under the lock screen"
    );
}

#[test]
fn lock_unsets_a_live_keyboard_grab() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let keyboard = f.state().seat.get_keyboard().unwrap();
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    keyboard.set_grab(f.state(), InputMethodKeyboardGrab::default(), serial);
    assert!(
        keyboard.is_grabbed(),
        "precondition: the keyboard grab is installed"
    );

    f.client(id).lock_session();
    f.roundtrip(id);

    assert!(
        !f.state().seat.get_keyboard().unwrap().is_grabbed(),
        "a live keyboard grab must not survive lock() — otherwise it would swallow \
         every keypress meant for the lock surface's password prompt"
    );
}

pub(super) fn confirm_lock(f: &mut Fixture, id: ClientId, output: &Output) -> WlSurface {
    let wl_output = f.client(id).output(&output.name());
    let surface = f.client(id).create_lock_surface(&wl_output).surface.clone();
    f.roundtrip(id);

    let lock_surface = f.client(id).lock_surface(&surface);
    let (w, h) = lock_surface.configures_received.last().unwrap().1;
    lock_surface.set_size(w, h);
    lock_surface.attach_new_buffer();
    lock_surface.ack_last_and_commit();
    f.double_roundtrip(id);

    f.state()
        .lock_surfaces
        .get(output)
        .unwrap()
        .wl_surface()
        .clone()
}

fn run_pending_deadline(f: &mut Fixture) {
    let bound = Instant::now() + PENDING_LOCK_DEADLINE * 5;
    while Instant::now() < bound {
        if !matches!(f.state().session_lock, SessionLock::Pending { .. }) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
        f.pump(1);
    }
}

fn crash_and_replace(f: &mut Fixture, dead: ClientId, output: &Output) -> (ClientId, WlSurface) {
    f.kill_client(dead);
    f.pump(10);

    let replacement = f.add_client();
    f.client(replacement).lock_session();
    f.roundtrip(replacement);
    let surface = confirm_lock(f, replacement, output);
    (replacement, surface)
}

#[test]
fn second_lock_is_refused_while_the_first_client_is_alive() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let a = f.add_client();
    let b = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);
    let a_surface = confirm_lock(&mut f, a, &output);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(a_surface.clone()),
        "precondition: the first client's lock surface holds keyboard focus"
    );

    f.client(b).lock_session();
    f.roundtrip(b);

    assert_eq!(
        f.client(b).lock_events(),
        &[LockEvent::Finished],
        "a second client must be refused outright while the first lock is alive — it \
         may only ever see `finished`, never `locked`"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(a_surface),
        "the original client's lock surface must keep keyboard focus after a refused \
         takeover attempt"
    );
}

#[test]
fn a_refused_clients_unlock_and_destroy_cannot_unlock_the_session() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let a = f.add_client();
    let b = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);
    let a_surface = confirm_lock(&mut f, a, &output);

    f.client(b).lock_session();
    f.roundtrip(b);
    assert_eq!(
        f.client(b).lock_events(),
        &[LockEvent::Finished],
        "precondition: b's lock request was refused while a's is alive"
    );

    f.client(b).unlock_session();
    f.client(b).flush();
    f.pump(10);

    assert!(
        f.state().session_lock.is_locked(),
        "a refused client's unlock_and_destroy must not end a session it never won"
    );
    assert_eq!(
        f.state()
            .lock_surfaces
            .get(&output)
            .unwrap()
            .wl_surface()
            .clone(),
        a_surface,
        "the incumbent's lock surface must survive a refused client's unlock attempt"
    );

    let error = f
        .client(b)
        .protocol_error()
        .expect("a refused client's unlock_and_destroy must be a protocol error");
    assert_eq!(
        error.code,
        ext_session_lock_v1::Error::InvalidUnlock as u32,
        "wrong error code"
    );

    f.kill_client(b);
}

#[test]
fn a_lock_whose_client_died_can_be_replaced() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let a = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);

    let (b, _surface) = crash_and_replace(&mut f, a, &output);

    assert_eq!(
        f.client(b).lock_events(),
        &[LockEvent::Locked],
        "a lock whose client died must be replaceable, and the replacement must \
         actually reach `locked`"
    );
    assert!(
        matches!(f.state().session_lock, SessionLock::Locked { .. }),
        "the session must be `Locked` again once the replacement's surface commits"
    );
}

#[test]
fn replacement_lock_surface_receives_keyboard_focus() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let a = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);

    let (_b, surface) = crash_and_replace(&mut f, a, &output);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(surface),
        "the replacement lock surface must hold keyboard focus once its commit \
         confirms the lock"
    );
}

#[test]
fn a_replacement_lock_keeps_painting_lock_frames_while_pending() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let a = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);
    confirm_lock(&mut f, a, &output);
    assert!(
        f.state().session_lock.renders_lock_frame(),
        "precondition: the incumbent's lock frames are what the outputs paint"
    );

    f.kill_client(a);
    f.pump(10);

    let b = f.add_client();
    f.client(b).lock_session();
    f.roundtrip(b);

    assert!(
        matches!(f.state().session_lock, SessionLock::Pending { .. }),
        "precondition: the replacement waits in `Pending` for its own lock \
         surface to commit"
    );
    assert!(
        f.state().session_lock.renders_lock_frame(),
        "a replacement lock must keep the outputs on lock frames while it comes \
         up — the session never stopped being locked"
    );
}

#[test]
fn a_takeover_drops_the_lock_surfaces_of_the_lock_it_replaces() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let reached = f.add_output(1, (1920, 1080));
    let unreached = f.add_output(2, (1920, 1080));
    let a = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);
    let wl_reached = f.client(a).output(&reached.name());
    f.client(a).create_lock_surface(&wl_reached);
    let wl_unreached = f.client(a).output(&unreached.name());
    f.client(a).create_lock_surface(&wl_unreached);
    f.roundtrip(a);

    let surface_on = |f: &mut Fixture, output: &Output| {
        f.state()
            .lock_surfaces
            .get(output)
            .map(|ls| ls.wl_surface().clone())
    };
    let a_reached = surface_on(&mut f, &reached);
    let a_unreached = surface_on(&mut f, &unreached);
    assert!(
        a_reached.is_some() && a_unreached.is_some(),
        "precondition: A holds a lock surface on both outputs"
    );

    f.client(a).destroy_lock_object();
    f.roundtrip(a);

    assert!(
        matches!(f.state().session_lock, SessionLock::Pending { .. }),
        "precondition: A's lock is still unconfirmed, so the `destroy` was \
         accepted without a protocol error — if the deadline beat it here, the \
         locker was consumed and A has been killed for `invalid_destroy`"
    );
    assert_eq!(
        f.state().lock_surfaces.len(),
        2,
        "precondition: A is still connected and its surfaces still alive, so \
         nothing has swept them"
    );

    let b = f.add_client();
    f.client(b).lock_session();
    f.roundtrip(b);
    assert_eq!(
        f.client(b).lock_events(),
        &[],
        "precondition: B was not refused — A's destroyed lock object let it \
         take the session over"
    );

    let wl_reached = f.client(b).output(&reached.name());
    f.client(b).create_lock_surface(&wl_reached);
    f.roundtrip(b);

    assert!(
        surface_on(&mut f, &reached).is_some_and(|s| Some(s) != a_reached),
        "precondition: B's own surface took the output it reached over from A's"
    );
    assert_eq!(
        surface_on(&mut f, &unreached),
        None,
        "a takeover must drop the replaced lock's surfaces: on an output the \
         replacement has not reached, a surface belonging to a client that \
         merely destroyed its lock would go on painting, taking locked pointer \
         input, and holding the keyboard — and its key would stall `all_ready` \
         for good"
    );
    assert_ne!(
        surface_on(&mut f, &reached),
        a_unreached,
        "sanity: A's other surface was not merely rehomed onto the output B \
         reached"
    );
}

fn lock_leaving_the_locker_unconsumed(f: &mut Fixture) -> (ClientId, WlSurface) {
    let output = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(output.clone());
    let a = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);
    let surface = confirm_lock(f, a, &output);
    (a, surface)
}

fn take_over_from(f: &mut Fixture, holder: ClientId) {
    f.client(holder).destroy_lock_object();
    f.roundtrip(holder);

    let b = f.add_client();
    f.client(b).lock_session();
    f.roundtrip(b);
    assert!(
        matches!(f.state().session_lock, SessionLock::Pending { .. }),
        "precondition: the replacement took the session over and waits in \
         `Pending` for its own lock surface"
    );
}

#[test]
fn a_takeover_takes_the_keyboard_off_the_surface_it_evicts() {
    let mut f = Fixture::new();
    let (a, a_surface) = lock_leaving_the_locker_unconsumed(&mut f);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(a_surface),
        "precondition: A's lock surface holds the keyboard"
    );

    take_over_from(&mut f, a);

    assert_eq!(
        keyboard_focus(&mut f),
        None,
        "a takeover must take the keyboard off the surface it evicts — input \
         stays locked throughout, so that surface would otherwise go on \
         receiving every key meant for the replacement's password prompt"
    );
}

#[test]
fn a_takeover_stops_an_in_flight_finger_reaching_the_surface_it_evicts() {
    let mut f = Fixture::new();
    let (a, _) = lock_leaving_the_locker_unconsumed(&mut f);

    touch_down(&mut f, Point::from((10.0, 10.0)), 0);
    f.roundtrip(a);
    assert!(
        f.client(a).state.touch_events.contains(&TouchEvent::Down),
        "precondition: the finger landed on A's lock surface, so the seat holds \
         its focus for the rest of the sequence"
    );

    take_over_from(&mut f, a);

    let events_after_takeover = f.client(a).state.touch_events.clone();
    touch_motion(&mut f, Point::from((20.0, 20.0)), 0);
    touch_up(&mut f, 0);
    f.roundtrip(a);

    assert_eq!(
        f.client(a).state.touch_events,
        events_after_takeover,
        "a takeover must disown the fingers that went down on the lock screen it \
         replaces — neither their motion nor their lift may reach it"
    );
}

#[test]
fn a_takeover_of_a_pending_still_showing_the_desktop_schedules_a_repaint() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(output.clone());
    let a = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);
    assert!(
        !f.state().session_lock.renders_lock_frame(),
        "precondition: the fresh lock left the desktop up for its wait"
    );

    f.kill_client(a);
    f.pump(10);

    let b = f.add_client();
    assert!(
        matches!(f.state().session_lock, SessionLock::Pending { .. }),
        "precondition: A's lock is still `Pending` when B takes over"
    );
    f.state().redraws_needed.clear();
    f.client(b).lock_session();
    f.roundtrip(b);

    assert!(
        f.state().session_lock.renders_lock_frame(),
        "precondition: the takeover switched the outputs to lock frames"
    );
    assert!(
        f.state().redraws_needed.contains(&output),
        "a takeover must schedule the frame that puts the lock frame on screen \
         — otherwise the desktop the replaced `Pending` was showing sits there \
         for the whole deadline"
    );
}

#[test]
fn a_lock_arriving_on_a_dark_panel_keeps_lock_frames_while_pending() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().dpms_off_outputs.insert(output.clone());
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);

    assert!(
        matches!(f.state().session_lock, SessionLock::Pending { .. }),
        "precondition: no lock surface has committed, so the lock is still `Pending`"
    );
    assert!(
        f.state().session_lock.renders_lock_frame(),
        "a lock requested while a panel is already dark must not put the \
         desktop back on it for the pending wait"
    );
}

#[test]
fn a_lock_arriving_with_a_dpms_off_still_queued_keeps_lock_frames_too() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().dpms_off_outputs.insert(output.clone());
    f.state().pending_dpms.insert(output.clone(), false);
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);

    assert!(
        matches!(f.state().session_lock, SessionLock::Pending { .. }),
        "precondition: no lock surface has committed, so the lock is still `Pending`"
    );
    assert!(
        f.state().session_lock.renders_lock_frame(),
        "an output whose DPMS-off has not drained yet must be covered too — \
         input cancels its queued off and leaves the panel lit"
    );
}

#[test]
fn an_output_going_dark_during_pending_stops_the_desktop_being_painted() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    assert!(
        matches!(f.state().session_lock, SessionLock::Pending { .. }),
        "precondition: no lock surface has committed, so the lock is still `Pending`"
    );
    assert!(
        !f.state().session_lock.renders_lock_frame(),
        "precondition: nothing was dark at lock time, so the desktop is up for \
         the wait"
    );

    f.state().dpms_off_outputs.insert(output.clone());
    f.state().keep_lock_frames_while_pending();

    assert!(
        f.state().session_lock.renders_lock_frame(),
        "an output going dark mid-wait must stop the desktop being painted — \
         the input that wakes the panel would otherwise light it straight onto \
         whatever this `Pending` is showing"
    );
}

#[test]
fn unlocking_resumes_an_idle_notification_without_any_input() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &output);

    f.client(id).get_idle_notification(1);
    f.roundtrip(id);
    std::thread::sleep(Duration::from_millis(20));
    f.pump(3);
    f.roundtrip(id);
    assert_eq!(
        f.client(id).state.idle_events,
        vec![IdleEvent::Idled],
        "precondition: the notification fired while the session sat locked"
    );

    f.client(id).unlock_session();
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).state.idle_events,
        vec![IdleEvent::Idled, IdleEvent::Resumed],
        "the unlock itself must count as activity"
    );
}

#[test]
fn new_surface_from_a_refused_client_does_not_overwrite_the_incumbent_lock_surface() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let a = f.add_client();
    let b = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);
    let a_surface = confirm_lock(&mut f, a, &output);

    f.client(b).lock_session();
    f.roundtrip(b);
    assert_eq!(
        f.client(b).lock_events(),
        &[LockEvent::Finished],
        "precondition: b's lock request was refused while a's is alive"
    );

    let wl_output = f.client(b).output(&output.name());
    f.client(b).create_lock_surface(&wl_output);
    f.roundtrip(b);

    assert_eq!(
        f.state()
            .lock_surfaces
            .get(&output)
            .unwrap()
            .wl_surface()
            .clone(),
        a_surface,
        "a refused client's get_lock_surface must not overwrite the incumbent's lock \
         surface"
    );

    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((10.0, 10.0)));
    assert_eq!(
        pointer_focus(&mut f),
        Some(a_surface),
        "locked pointer input must keep routing to the incumbent's lock surface, not \
         the refused client's"
    );
}

#[test]
fn a_pull_while_locked_does_not_restore_focus_to_the_window_behind_the_lock_screen() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    window_under_pointer(&mut f, id);

    f.client(id).lock_session();
    f.roundtrip(id);
    assert_eq!(
        pointer_focus(&mut f),
        None,
        "precondition: lock() cleared pointer focus"
    );

    f.pump(2);
    f.state().refresh_pointer_focus();

    assert_eq!(
        pointer_focus(&mut f),
        None,
        "a pull mid-lock must not restore pointer focus to the app behind the \
         lock screen"
    );
}

#[test]
fn enter_fullscreen_while_locked_does_not_focus_the_pointer_on_the_window() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let window = window_under_pointer(&mut f, id);

    f.client(id).lock_session();
    f.roundtrip(id);
    assert_eq!(
        pointer_focus(&mut f),
        None,
        "precondition: lock() cleared pointer focus"
    );

    f.state().enter_fullscreen(&window, Some(output));

    assert_eq!(
        pointer_focus(&mut f),
        None,
        "entering fullscreen while locked must not hand pointer focus to the app"
    );
}

#[test]
fn unlock_reseats_pointer_focus_without_the_pointer_moving() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let window = window_under_pointer(&mut f, id);

    f.client(id).lock_session();
    f.roundtrip(id);
    assert_eq!(
        pointer_focus(&mut f),
        None,
        "precondition: lock() cleared pointer focus"
    );

    f.state().unlock();
    f.pump(1);

    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "the pull after unlock() must restore pointer focus to the window under the cursor without \
         waiting for the pointer to move"
    );
}

#[test]
fn lock_and_unlock_convert_the_stored_pointer_location_between_screen_and_canvas_space() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();

    let canvas_center = center_of(&mut f, &window);

    let zoom = 2.0;
    let camera = Point::from((
        canvas_center.x - 1920.0 / 2.0 / zoom,
        canvas_center.y - 1080.0 / 2.0 / zoom,
    ));
    custom_view(&mut f, camera, zoom);

    pointer_to(&mut f, &FakeDevice::mouse(), canvas_center);
    assert_eq!(
        pointer_focus(&mut f),
        Some(server_surface(&window)),
        "precondition: the pointer is focused on the window under the cursor"
    );
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        canvas_center,
        "precondition: the stored location is canvas-space before the lock"
    );

    f.client(id).lock_session();
    f.roundtrip(id);

    let expected_screen = canvas_to_screen(CanvasPos(canvas_center), camera, zoom).0;
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        expected_screen,
        "the stored location must become screen coords while locked"
    );

    f.state().unlock();

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        canvas_center,
        "unlock() must convert the stored location back to canvas space"
    );
}

#[test]
fn a_touch_on_the_lock_screen_leaves_the_pointer_reading_as_over_neither_a_layer_nor_screen_space()
{
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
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
    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((1200.0, 1060.0)));

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &output);
    assert!(
        matches!(f.state().session_lock, SessionLock::Locked { .. }),
        "precondition: the session is locked, so the touch takes the lock-screen branch"
    );
    assert_eq!(
        f.state().pointer_over,
        PointerOver::Layer,
        "precondition: the bar's `Layer` from before the lock is still there to overwrite"
    );

    touch_down(&mut f, Point::from((10.0, 10.0)), 0);

    assert_eq!(
        f.state().pointer_over,
        PointerOver::Canvas,
        "the lock surface is neither a layer nor a pin, so the touch must set `Canvas`"
    );
}

#[test]
fn lock_clears_a_touch_close_armed_before_it() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();

    let surface = map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), (0, 30), false);
    give_ssd(&mut f, &window);

    let close = Point::from((400.0 - 20.0, 30.0 - 12.0));
    touch_down(&mut f, close, 0);
    f.double_roundtrip(id);

    assert!(
        f.state().touch_state.pending_close.is_some(),
        "precondition: the finger landed on the close button and armed a pending close"
    );

    f.client(id).lock_session();
    f.roundtrip(id);

    assert!(
        f.state().touch_state.pending_close.is_none(),
        "a close armed before the lock must not survive it"
    );

    f.state().unlock();
    f.pump(1);
    f.roundtrip(id);
    touch_up(&mut f, 0);
    f.roundtrip(id);

    assert!(
        !f.client(id).window(&surface).close_requested,
        "a touch-up after unlock must not close a window whose armed close predates \
         the lock"
    );
}

#[test]
fn lock_cancels_a_pending_deferred_touch_center() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();

    f.state()
        .schedule_pending_center(window.clone(), Duration::from_millis(10));
    assert!(
        f.state().touch_state.pending_center_timer.is_some(),
        "precondition: a deferred center is armed"
    );

    f.client(id).lock_session();
    f.roundtrip(id);

    assert!(
        f.state().touch_state.pending_center_timer.is_none(),
        "a deferred center armed before the lock must not survive it"
    );

    std::thread::sleep(Duration::from_millis(50));
    f.pump(5);

    assert!(
        f.state().camera_target().is_none(),
        "the cancelled timer must not later arm a camera pan mid-lock"
    );
}

#[test]
fn a_touch_cancel_mid_lock_does_not_strip_a_post_lock_touch_of_its_up() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &output);

    touch_down(&mut f, Point::from((10.0, 10.0)), 0);
    touch_down(&mut f, Point::from((300.0, 300.0)), 1);
    f.roundtrip(id);
    assert!(
        f.client(id).state.touch_events.contains(&TouchEvent::Down),
        "precondition: the post-lock finger reached the lock surface"
    );

    touch_cancel_from(&mut f, &FakeDevice::touchscreen(), 1);
    f.roundtrip(id);
    touch_up(&mut f, 0);
    f.roundtrip(id);

    assert!(
        f.client(id).state.touch_events.contains(&TouchEvent::Up),
        "a touch that began after the lock must still receive its up after a \
         hardware TouchCancel mid-lock"
    );
}

#[test]
fn a_lock_screen_finger_on_each_touchscreen_keeps_its_motion_and_up() {
    let (mut f, out1, out2) = two_panels();
    f.skip_baseline_check();
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &out1);
    confirm_lock(&mut f, id, &out2);
    let (left, right) = (left_panel(), right_panel());

    touch_down_screen_from(&mut f, &left, Point::from((10.0, 10.0)), 0, 1000);
    touch_down_screen_from(&mut f, &right, Point::from((20.0, 20.0)), 0, 1010);
    touch_up_from(&mut f, &left, 0);
    f.roundtrip(id);
    let landed: Vec<i32> = f
        .client(id)
        .state
        .touch_ids
        .iter()
        .filter(|(event, _)| *event == TouchEvent::Down)
        .map(|&(_, id)| id)
        .collect();
    let [_, right_id] = landed[..] else {
        panic!("precondition: both fingers landed on a lock surface: {landed:?}");
    };
    let before = f.client(id).state.touch_ids.len();

    touch_motion_screen_from(&mut f, &right, Point::from((30.0, 30.0)), 0, 1020);
    touch_up_from(&mut f, &right, 0);
    f.roundtrip(id);

    assert_eq!(
        f.client(id).state.touch_ids[before..],
        [(TouchEvent::Motion, right_id), (TouchEvent::Up, right_id)],
        "the other touchscreen's lock-screen finger must still get its motion \
         and its up after the first one lifts"
    );
}

#[test]
fn locking_with_no_touch_in_flight_logs_no_warning() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let warnings = warnings_during(|| {
        f.client(id).lock_session();
        f.roundtrip(id);
    });

    assert!(
        !warnings.contains("without prior events"),
        "a lock with no touch in flight must not reach smithay's cancel: {warnings}"
    );
}

#[test]
fn lock_lifts_a_pointer_hide_left_by_a_touch_before_it() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    touch_down(&mut f, Point::from((10.0, 10.0)), 0);
    assert!(
        f.state().cursor.hidden_by_touch,
        "precondition: the touch hid the pointer"
    );

    f.client(id).lock_session();
    f.roundtrip(id);

    assert!(
        !f.state().cursor.hidden_by_touch,
        "a pointer hide left by a touch before the lock must not survive it"
    );
}

#[test]
fn locked_relative_motion_clamps_at_the_top_left_of_the_output() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);

    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((5.0, 5.0)));
    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((-500.0, -500.0)));

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        Point::from((0.0, 0.0)),
        "a large negative relative delta must clamp at the output's top-left \
         corner, not carry the cursor off it"
    );
}

#[test]
fn locked_relative_motion_clamps_at_the_bottom_right_of_the_output() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);

    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((1900.0, 1070.0)));
    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((500.0, 500.0)));

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        Point::from((1919.0, 1079.0)),
        "a large positive relative delta must clamp at the output's \
         bottom-right corner, not carry the cursor off it"
    );
}

#[test]
fn locked_relative_motion_lands_exactly_when_in_bounds() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);

    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((5.0, 5.0)));
    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((10.0, 10.0)));

    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        Point::from((15.0, 15.0)),
        "an in-bounds relative delta must land exactly"
    );
}

#[test]
fn locked_touch_motion_on_a_disowned_finger_does_not_re_hide_the_pointer() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    touch_down(&mut f, Point::from((10.0, 10.0)), 0);

    f.client(id).lock_session();
    f.roundtrip(id);
    assert!(
        !f.state().cursor.hidden_by_touch,
        "precondition: lock() lifted the hide left by the pre-lock touch"
    );

    touch_motion(&mut f, Point::from((20.0, 20.0)), 0);

    assert!(
        !f.state().cursor.hidden_by_touch,
        "motion from a finger the lock disowned must not re-hide the pointer"
    );
}

#[test]
fn locked_touch_motion_on_a_finger_that_owns_its_slot_still_hides_the_pointer() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &output);

    touch_down(&mut f, Point::from((10.0, 10.0)), 0);
    f.state().cursor.hidden_by_touch = false;

    touch_motion(&mut f, Point::from((20.0, 20.0)), 0);

    assert!(
        f.state().cursor.hidden_by_touch,
        "a finger that went down on the lock screen must still hide the pointer on motion"
    );
}

#[test]
fn output_disconnect_while_locked_clamps_the_pointer_into_the_survivor() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (800, 600));
    let id = f.add_client();

    f.state().focused_output = Some(out1.clone());
    f.client(id).lock_session();
    f.roundtrip(id);

    pointer_to_screen(&mut f, &FakeDevice::mouse(), Point::from((1500.0, 900.0)));
    assert_eq!(
        f.state().seat.get_pointer().unwrap().current_location(),
        Point::from((1500.0, 900.0)),
        "precondition: the pointer sits where the disconnected output put it, \
         out of the survivor's bounds"
    );

    f.remove_output(&out1);

    assert_eq!(
        f.state().focused_output.as_ref().map(|o| o.name()),
        Some(out2.name()),
        "precondition: focus moved to the smaller survivor"
    );
    let pointer = f.state().seat.get_pointer().unwrap().current_location();
    assert_eq!(
        (pointer.x, pointer.y),
        (799.0, 599.0),
        "the disconnect must clamp the stored screen-space pointer into the \
         smaller survivor, not leave coordinates that only made sense on the \
         output that just left"
    );
}

#[test]
fn locked_arrives_on_the_lock_surfaces_first_commit_with_no_active_outputs() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &output);

    assert_eq!(
        f.client(id).lock_events(),
        &[LockEvent::Locked],
        "characterization: with no active outputs the wait set is always \
         empty, so locked still arrives on the lock surface's first commit"
    );
}

#[test]
fn locked_is_withheld_until_the_sole_active_output_presents_a_lock_frame() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(output.clone());
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &output);

    assert_eq!(
        f.client(id).lock_events(),
        &[],
        "locked must be withheld while the sole active output still owes a \
         presented lock frame"
    );

    f.state().stop_awaiting_lock_frame(&output);
    f.roundtrip(id);

    assert_eq!(
        f.client(id).lock_events(),
        &[LockEvent::Locked],
        "locked arrives once the sole awaited output reports its lock frame \
         presented"
    );
}

#[test]
fn dpms_wake_is_withheld_while_locked_is() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(output.clone());
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    assert!(
        !f.state().session_lock.confirmation_pending(),
        "precondition: no lock surface has committed, so nothing is being \
         confirmed yet"
    );

    confirm_lock(&mut f, id, &output);
    assert!(
        f.state().session_lock.confirmation_pending(),
        "while the sole active output owes a lock frame, input must not wake \
         a panel the backstop is blanking"
    );

    f.state().stop_awaiting_lock_frame(&output);
    assert!(
        !f.state().session_lock.confirmation_pending(),
        "once locked has been sent, input re-lights panels again"
    );
}

#[test]
fn locked_is_withheld_until_every_active_output_presents_a_lock_frame() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    f.state().active_outputs.insert(out1.clone());
    f.state().active_outputs.insert(out2.clone());
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &out1);

    f.state().stop_awaiting_lock_frame(&out1);
    f.roundtrip(id);
    assert_eq!(
        f.client(id).lock_events(),
        &[],
        "one of two active outputs presenting must not confirm the lock on \
         its own"
    );

    f.state().stop_awaiting_lock_frame(&out2);
    f.roundtrip(id);
    assert_eq!(
        f.client(id).lock_events(),
        &[LockEvent::Locked],
        "locked arrives only once every active output has presented a lock \
         frame"
    );
}

#[test]
fn an_animated_background_is_not_due_while_the_lock_frame_is_drawn() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(output.clone());
    f.state().render.background_is_animated = true;
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    assert!(
        !f.state().session_lock.renders_lock_frame(),
        "precondition: the pending lock still shows the desktop"
    );
    assert!(
        f.state().background_animation_due_any(),
        "the desktop a pending lock still shows keeps its background animating"
    );

    confirm_lock(&mut f, id, &output);
    assert!(
        f.state().session_lock.renders_lock_frame(),
        "precondition: the lock frame replaces the desktop"
    );
    assert!(
        !f.state().background_animation_due_any(),
        "a background the lock frame does not draw must not keep the loop rendering"
    );

    f.state().unlock();
    assert!(
        f.state().background_animation_due_any(),
        "the background animates again the moment the desktop is back"
    );
}

#[test]
fn lock_frames_turning_on_mid_pending_redraw_every_output() {
    let mut f = Fixture::new();
    let lit = f.add_output(1, (1920, 1080));
    let dark = f.add_output(2, (1920, 1080));
    f.state().active_outputs.insert(lit.clone());
    f.state().active_outputs.insert(dark.clone());
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    assert!(
        !f.state().session_lock.renders_lock_frame(),
        "precondition: the pending lock still shows the desktop"
    );
    f.state().redraws_needed.clear();

    f.state().dpms_off_outputs.insert(dark.clone());
    f.state().keep_lock_frames_while_pending();
    assert!(
        f.state().session_lock.renders_lock_frame(),
        "precondition: lock frames are on"
    );
    assert!(
        f.state().redraws_needed.contains(&lit),
        "the lit output owes a lock frame in place of the desktop it shows"
    );

    f.state().redraws_needed.clear();
    f.state().keep_lock_frames_while_pending();
    assert!(
        f.state().redraws_needed.is_empty(),
        "only the flip repaints"
    );
}

#[test]
fn disconnecting_an_awaited_output_does_not_block_confirmation_on_the_survivor() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let leaving = f.add_output(1, (1920, 1080));
    let staying = f.add_output(2, (1920, 1080));
    f.state().active_outputs.insert(leaving.clone());
    f.state().active_outputs.insert(staying.clone());
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &leaving);

    assert!(
        f.state().is_awaiting_lock_frame(&leaving) && f.state().is_awaiting_lock_frame(&staying),
        "precondition: both active outputs are in the wait set"
    );

    f.remove_output(&leaving);

    assert!(
        !f.state().is_awaiting_lock_frame(&leaving),
        "a disconnected output must drop out of the wait set immediately"
    );
    assert!(
        f.state().is_awaiting_lock_frame(&staying),
        "the surviving output must remain awaited — only its own presented \
         frame may confirm the lock"
    );

    f.state().stop_awaiting_lock_frame(&staying);
    f.roundtrip(id);

    assert_eq!(
        f.client(id).lock_events(),
        &[LockEvent::Locked],
        "the survivor's presented lock frame must confirm the lock once the \
         other awaited output has disconnected"
    );
}

#[test]
fn locked_is_entered_and_keyboard_focus_handed_over_before_confirmation() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(output.clone());
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    let surface = confirm_lock(&mut f, id, &output);

    assert!(
        matches!(f.state().session_lock, SessionLock::Locked { .. }),
        "the lock surface's first commit must enter Locked even though the \
         output hasn't presented a lock frame yet"
    );
    assert_eq!(
        f.client(id).lock_events(),
        &[],
        "precondition: locked has not been confirmed yet"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(surface),
        "the keyboard-focus handoff hangs off entering Locked, not off \
         confirmation, and must not wait for the output to present"
    );
}

#[test]
fn a_toplevel_committing_during_pending_still_gets_its_initial_configure() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    assert!(
        matches!(f.state().session_lock, SessionLock::Pending { .. }),
        "precondition: no lock surface has committed, so the lock is still Pending"
    );

    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id("late");
    window.commit();
    f.double_roundtrip(id);

    assert!(
        !f.client(id).window(&surface).configures_received.is_empty(),
        "a toplevel's first commit during a pending lock must still be answered \
         with its initial configure — without one the client hangs forever"
    );

    let window = f.client(id).window(&surface);
    window.set_size(400, 300);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);

    assert!(
        window_by_app_id(&mut f, "late").is_some(),
        "and its buffer commit must go on to map the window"
    );
}

#[test]
fn a_lock_surface_created_after_the_pending_deadline_receives_keyboard_focus() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);

    run_pending_deadline(&mut f);
    assert!(
        matches!(f.state().session_lock, SessionLock::Locked { .. }),
        "precondition: the deadline forced `Locked` with no lock surface committed"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        None,
        "precondition: there was no lock surface to hand the keyboard to when the \
         deadline fired"
    );

    let surface = confirm_lock(&mut f, id, &output);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(surface),
        "a lock surface created after the deadline forced `Locked` must still \
         receive keyboard focus on its first commit"
    );
}

#[test]
fn a_dead_clients_confirm_timer_does_not_confirm_the_replacement_lock() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(output.clone());
    let a = f.add_client();

    f.client(a).lock_session();
    f.roundtrip(a);
    confirm_lock(&mut f, a, &output);
    assert_eq!(
        f.client(a).lock_events(),
        &[],
        "precondition: A's lock is still awaiting the output's presented frame"
    );
    let a_timer = f.state().lock_confirm_timer;
    assert!(
        a_timer.is_some(),
        "precondition: A's own confirmation timer is armed"
    );

    let (b, _surface) = crash_and_replace(&mut f, a, &output);
    assert_eq!(
        f.client(b).lock_events(),
        &[],
        "precondition: B's replacement lock is likewise still awaiting a \
         presented frame"
    );
    assert_ne!(
        f.state().lock_confirm_timer,
        a_timer,
        "B's commit must arm its own confirmation timer, not leave A's \
         registered token sitting in the slot"
    );

    f.pump(10);
    assert_eq!(
        f.client(b).lock_events(),
        &[],
        "B's lock must not confirm before B's own output has presented a frame"
    );

    f.state().stop_awaiting_lock_frame(&output);
    f.roundtrip(b);
    assert_eq!(
        f.client(b).lock_events(),
        &[LockEvent::Locked],
        "B's lock must still confirm normally once its own output presents"
    );
}

#[test]
fn confirmed_dark_output_is_excluded_but_a_pending_dpms_off_output_is_still_awaited() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let dark = f.add_output(1, (1920, 1080));
    let dimming = f.add_output(2, (1920, 1080));
    f.state().active_outputs.insert(dark.clone());
    f.state().active_outputs.insert(dimming.clone());

    f.state().dpms_off_outputs.insert(dark.clone());
    f.state().dpms_off_outputs.insert(dimming.clone());
    f.state().pending_dpms.insert(dimming.clone(), false);

    let id = f.add_client();
    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &dimming);

    assert!(
        !f.state().is_awaiting_lock_frame(&dark),
        "a confirmed-dark output must be excluded from the wait set"
    );
    assert!(
        f.state().is_awaiting_lock_frame(&dimming),
        "an output whose DPMS-off is still pending (not yet drained) must \
         stay in the wait set — the panel may still be lit"
    );
}

fn confirm_and_unlock(f: &mut Fixture, id: ClientId, output: &Output) {
    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(f, id, output);

    f.client(id).unlock_session();
    f.roundtrip(id);
    assert!(
        !f.state().session_lock.is_locked(),
        "precondition: the session is unlocked before the role is torn down"
    );
}

fn orphan_the_role(f: &mut Fixture, id: ClientId, output: &Output) {
    confirm_and_unlock(f, id, output);

    f.client(id).last_lock_surface().destroy_role();
    f.double_roundtrip(id);
}

fn expect_lock_surface_error(
    f: &mut Fixture,
    id: ClientId,
    expected: ext_session_lock_surface_v1::Error,
    why: &str,
) {
    f.client(id).flush();
    f.pump(10);

    let error = f
        .client(id)
        .protocol_error()
        .unwrap_or_else(|| panic!("{why}"));
    assert_eq!(
        error.object_interface, "ext_session_lock_surface_v1",
        "{why}"
    );
    assert_eq!(error.code, expected as u32, "{why}, got: {}", error.message);

    f.kill_client(id);
}

#[test]
fn an_orphaned_lock_commit_does_not_kill_the_client() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    orphan_the_role(&mut f, id, &output);

    f.client(id).last_lock_surface().commit();
    f.double_roundtrip(id);

    map_window(&mut f, id, "still-alive", (400, 300));
    assert!(
        window_by_app_id(&mut f, "still-alive").is_some(),
        "the client must survive the orphaned lock-surface commit"
    );
}

#[test]
fn an_orphaned_lock_commit_with_a_null_buffer_does_not_kill_the_client() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    orphan_the_role(&mut f, id, &output);

    let lock_surface = f.client(id).last_lock_surface();
    lock_surface.attach_null();
    lock_surface.commit();
    f.double_roundtrip(id);

    map_window(&mut f, id, "still-alive", (400, 300));
    assert!(
        window_by_app_id(&mut f, "still-alive").is_some(),
        "the client must survive the orphaned lock-surface commit that detaches \
         its buffer"
    );
}

#[test]
fn an_orphaned_lock_commit_with_a_buffer_does_not_kill_the_client() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    orphan_the_role(&mut f, id, &output);

    let lock_surface = f.client(id).last_lock_surface();
    lock_surface.set_size(1920, 1080);
    lock_surface.attach_new_buffer();
    lock_surface.commit();
    f.double_roundtrip(id);

    map_window(&mut f, id, "still-alive", (400, 300));
    assert!(
        window_by_app_id(&mut f, "still-alive").is_some(),
        "the client must survive the orphaned lock-surface commit that carries a \
         buffer"
    );
}

#[test]
fn a_second_orphaned_lock_commit_does_not_kill_the_client_either() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    orphan_the_role(&mut f, id, &output);

    f.client(id).last_lock_surface().commit();
    f.double_roundtrip(id);

    let lock_surface = f.client(id).last_lock_surface();
    lock_surface.attach_null();
    lock_surface.commit();
    f.double_roundtrip(id);

    map_window(&mut f, id, "still-alive", (400, 300));
    assert!(
        window_by_app_id(&mut f, "still-alive").is_some(),
        "the client must survive a second orphaned commit, whose state no longer \
         looks orphaned"
    );
}

#[test]
fn an_orphaned_lock_commit_mid_lock_does_not_kill_the_client() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    confirm_lock(&mut f, id, &output);
    assert!(
        f.state().session_lock.is_locked(),
        "precondition: the session stays locked across the role's destroy"
    );

    f.client(id).last_lock_surface().destroy_role();
    f.double_roundtrip(id);

    f.client(id).last_lock_surface().commit();
    f.double_roundtrip(id);

    map_window(&mut f, id, "still-alive", (400, 300));
}

#[test]
fn a_live_lock_role_still_errors_on_a_commit_before_its_first_ack() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    f.client(id).lock_session();
    f.roundtrip(id);
    let wl_output = f.client(id).output(&output.name());
    f.client(id).create_lock_surface(&wl_output);
    f.roundtrip(id);

    f.client(id).last_lock_surface().commit();
    expect_lock_surface_error(
        &mut f,
        id,
        ext_session_lock_surface_v1::Error::CommitBeforeFirstAck,
        "a live lock role must still be told it committed before acking its \
         first configure",
    );
}

#[test]
fn a_lock_role_asciiwm_declined_to_configure_still_errors_on_a_commit() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let incumbent = f.add_client();
    let refused = f.add_client();

    f.client(incumbent).lock_session();
    f.roundtrip(incumbent);
    confirm_lock(&mut f, incumbent, &output);

    f.client(refused).lock_session();
    f.roundtrip(refused);
    let wl_output = f.client(refused).output(&output.name());
    f.client(refused).create_lock_surface(&wl_output);
    f.roundtrip(refused);
    assert!(
        f.client(refused)
            .last_lock_surface()
            .configures_received
            .is_empty(),
        "precondition: asciiwm declined to configure the refused client's role"
    );

    f.client(refused).last_lock_surface().commit();
    expect_lock_surface_error(
        &mut f,
        refused,
        ext_session_lock_surface_v1::Error::CommitBeforeFirstAck,
        "an unconfigured but live role must still get smithay's real error",
    );
}

#[test]
fn a_lock_commit_between_unlock_and_role_destroy_is_still_validated() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    confirm_and_unlock(&mut f, id, &output);

    let lock_surface = f.client(id).last_lock_surface();
    lock_surface.set_size(640, 480);
    lock_surface.attach_new_buffer();
    lock_surface.commit();
    expect_lock_surface_error(
        &mut f,
        id,
        ext_session_lock_surface_v1::Error::DimensionsMismatch,
        "the still-live role must reject a buffer that contradicts its acked size",
    );
}

#[test]
fn a_lock_role_retaken_after_an_orphaned_commit_is_configured_and_validated_afresh() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    orphan_the_role(&mut f, id, &output);

    f.client(id).last_lock_surface().commit();
    f.double_roundtrip(id);

    let surface = f.client(id).last_lock_surface().surface.clone();
    f.client(id).lock_session();
    f.roundtrip(id);
    let wl_output = f.client(id).output(&output.name());
    f.client(id).retake_lock_surface(&surface, &wl_output);
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id)
            .last_lock_surface()
            .configures_received
            .last()
            .map(|(_, size)| *size),
        Some((1920, 1080)),
        "the retaken role must get an initial configure in its own right"
    );

    f.client(id).last_lock_surface().commit();
    expect_lock_surface_error(
        &mut f,
        id,
        ext_session_lock_surface_v1::Error::CommitBeforeFirstAck,
        "the synthetic ack that answered the orphaned commit must not survive \
         into the next role, where it would mask a genuine commit-before-ack",
    );
}

#[test]
fn a_declined_lock_role_on_a_surface_configured_before_stays_dark() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    let refused = f.add_client();
    let incumbent = f.add_client();

    orphan_the_role(&mut f, refused, &output);
    let surface = f.client(refused).last_lock_surface().surface.clone();

    f.client(incumbent).lock_session();
    f.roundtrip(incumbent);
    confirm_lock(&mut f, incumbent, &output);

    f.client(refused).lock_session();
    f.roundtrip(refused);
    let wl_output = f.client(refused).output(&output.name());
    f.client(refused).retake_lock_surface(&surface, &wl_output);
    f.double_roundtrip(refused);
    assert!(
        f.client(refused)
            .last_lock_surface()
            .configures_received
            .is_empty(),
        "precondition: the refused client's role was never configured"
    );

    f.client(refused).last_lock_surface().commit();
    f.double_roundtrip(refused);

    assert!(
        f.state().session_lock.is_locked(),
        "the incumbent's lock must survive the refused client's commit"
    );
    assert_eq!(
        f.state().lock_surfaces.len(),
        1,
        "the refused client's role must never become a lock surface"
    );
    map_window(&mut f, refused, "still-alive", (400, 300));
    assert!(
        window_by_app_id(&mut f, "still-alive").is_some(),
        "the refused client survives its defused commit"
    );
}

#[test]
fn a_lock_surface_for_a_removed_output_does_not_evict_the_survivors_prompt() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let survivor = f.add_output(1, (1920, 1080));
    let leaving = f.add_output(2, (800, 600));
    let id = f.add_client();

    f.state().focused_output = Some(survivor.clone());
    f.client(id).lock_session();
    f.roundtrip(id);
    let prompt = confirm_lock(&mut f, id, &survivor);

    let stale_output = f.client(id).output(&leaving.name());
    f.remove_output(&leaving);
    let orphan = f
        .client(id)
        .create_lock_surface(&stale_output)
        .surface
        .clone();
    f.double_roundtrip(id);

    assert!(
        f.client(id)
            .lock_surface(&orphan)
            .configures_received
            .is_empty(),
        "a surface for a gone output must not be configured: there is no \
         output to size it for"
    );
    assert_eq!(
        f.state()
            .lock_surfaces
            .get(&survivor)
            .map(|ls| ls.wl_surface().clone()),
        Some(prompt),
        "the survivor must keep the prompt it already shows; a surface for a \
         gone output must be dropped, not re-homed over it"
    );
    assert_eq!(
        f.state().lock_surfaces.len(),
        1,
        "the orphaned surface must not be recorded on any output"
    );
}

#[test]
fn unplugging_the_monitor_whose_lock_surface_has_the_keyboard_moves_it_to_another() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    let locker = f.add_client();
    f.client(locker).lock_session();
    f.roundtrip(locker);
    let leaving = confirm_lock(&mut f, locker, &out2);
    let staying = confirm_lock(&mut f, locker, &out1);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(leaving),
        "precondition: the leaving monitor's lock surface has the keyboard"
    );

    f.remove_output(&out2);

    assert_eq!(keyboard_focus(&mut f), Some(staying));
}

#[test]
fn the_lock_surface_for_a_monitor_plugged_in_after_the_last_one_left_takes_the_keyboard() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let out1 = f.add_output(1, (1920, 1080));
    let locker = f.add_client();
    f.client(locker).lock_session();
    f.roundtrip(locker);
    confirm_lock(&mut f, locker, &out1);

    f.remove_output(&out1);
    let out2 = f.hotplug_output(2, (1920, 1080));
    f.roundtrip(locker);
    let new_prompt = confirm_lock(&mut f, locker, &out2);

    assert_eq!(keyboard_focus(&mut f), Some(new_prompt));
}

#[test]
fn unplugging_the_active_monitor_under_a_lock_hands_the_keyboard_to_the_next_active_one() {
    for _ in 0..8 {
        unplug_the_active_monitor_under_a_lock();
    }
}

fn unplug_the_active_monitor_under_a_lock() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    let out3 = f.add_output(3, (1920, 1080));
    f.state().focused_output = Some(out2.clone());
    let locker = f.add_client();
    f.client(locker).lock_session();
    f.roundtrip(locker);
    let leaving = confirm_lock(&mut f, locker, &out2);
    confirm_lock(&mut f, locker, &out1);
    confirm_lock(&mut f, locker, &out3);
    assert_eq!(
        f.state().active_output(),
        Some(out2.clone()),
        "precondition: the leaving monitor is the active one"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(leaving),
        "precondition: the leaving monitor's lock surface has the keyboard"
    );

    f.remove_output(&out2);

    let active = f.state().active_output().unwrap();
    let prompt = f.state().lock_surfaces[&active].wl_surface().clone();
    assert_eq!(keyboard_focus(&mut f), Some(prompt));
}

#[test]
fn an_unplug_before_the_lock_is_entered_leaves_the_keyboard_unset() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    let locker = f.add_client();
    f.client(locker).lock_session();
    f.roundtrip(locker);
    for output in [&out1, &out2] {
        let wl_output = f.client(locker).output(&output.name());
        f.client(locker).create_lock_surface(&wl_output);
    }
    f.roundtrip(locker);
    assert!(
        matches!(f.state().session_lock, SessionLock::Pending { .. }),
        "precondition: no lock surface has committed, so the lock is pending"
    );
    assert_eq!(f.state().lock_surfaces.len(), 2);
    assert_eq!(keyboard_focus(&mut f), None, "precondition");

    f.remove_output(&out2);

    assert_eq!(keyboard_focus(&mut f), None);
}
