use asciiwm::config::{Action, BTN_LEFT, Direction};
use smithay::backend::input::{ButtonState, InputTime};
use smithay::desktop::Window;
use smithay::input::pointer::{ButtonEvent, MotionEvent};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use crate::decorations::DecorationHit;
use crate::input::DecoTarget;
use crate::ipc::protocol::Request;
use crate::state::FocusTarget;

use super::client::ClientId;
use super::input_backend::{
    FakeDevice, click, key_press, key_release, pointer_to, press, release, touch_down,
    touch_motion, touch_up, trackpad_swipe,
};
use super::{
    Fixture, adopt_last_configure, config, give_ssd, last_configured, map_window, motion,
    park_view, server_surface, settle, tick_until_settled, window_by_app_id, window_position,
};

type Surface = wayland_client::protocol::wl_surface::WlSurface;
type ServerSurface = smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

type Placed<'a> = (&'a str, (i32, i32), (u16, u16));

const VIEW: (f64, f64) = (1000.0, 1000.0);
const START: (i32, i32) = (1300, 1300);
const ORIGINAL: (i32, i32) = (800, 600);
const CHOSEN: (i32, i32) = (900, 600);
const FILLED_AT: (i32, i32) = (1012, 1012);
const FILLED: (i32, i32) = (1896, 1056);
const LOST: (i32, i32) = (3, 7);

const KEY_LEFTALT: u32 = 56;
const KEY_LEFTSHIFT: u32 = 42;

const MOVE_BINDINGS: &str = r#"
[snap]
outer_gap = 12.0
gap = 12.0

[gestures.on-window]
"3-finger-swipe" = "move-window"
"#;

fn pt(x: f64, y: f64) -> Point<f64, Logical> {
    Point::from((x, y))
}

fn adopt(f: &mut Fixture, id: ClientId, surface: &Surface) {
    adopt_last_configure(f, id, surface);
    tick_until_settled(f);
}

fn cells(f: &mut Fixture, id: ClientId, surface: &Surface) {
    let (w, h) = last_configured(f, id, surface);
    super::ack_with_size(f, id, surface, ((w - LOST.0) as u16, (h - LOST.1) as u16));
    tick_until_settled(f);
}

fn fixture(extra: &str) -> (Fixture, ClientId) {
    let mut f = Fixture::with_config(config(&format!("{MOVE_BINDINGS}{extra}")));
    f.add_output(1, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    (f, id)
}

fn scene(f: &mut Fixture, id: ClientId, others: &[Placed]) -> (Window, Surface) {
    for &(name, loc, size) in others {
        map_window(f, id, name, size);
        let other = window_by_app_id(f, name).unwrap();
        f.state().map_window(other, loc, false);
    }
    let surface = map_window(f, id, "a", (ORIGINAL.0 as u16, ORIGINAL.1 as u16));
    let a = window_by_app_id(f, "a").unwrap();
    f.state().map_window(a.clone(), START, false);
    park_view(f, pt(VIEW.0, VIEW.1), 1.0);
    tick_until_settled(f);
    f.state().raise_and_focus(&a, SERIAL_COUNTER.next_serial());
    assert!(!is_fill(f, &a), "precondition: not filled");
    (a, surface)
}

fn fill_press(f: &mut Fixture) {
    f.state().execute_action(&Action::FillWindow);
}

fn fill_and_adopt(f: &mut Fixture, id: ClientId, surface: &Surface) {
    fill_press(f);
    f.double_roundtrip(id);
    adopt(f, id, surface);
}

fn filled(f: &mut Fixture, id: ClientId) -> (Window, Surface) {
    let (a, surface) = scene(f, id, &[]);
    fill_and_adopt(f, id, &surface);
    assert!(is_fill(f, &a), "precondition: filled");
    assert_eq!(pos(f, &a), FILLED_AT, "precondition: at the fill rect");
    assert_eq!(drawn(&a), FILLED, "precondition: at the filled size");
    (a, surface)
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

fn nudge(f: &mut Fixture) {
    f.state()
        .execute_action(&Action::NudgeWindow(Direction::Right));
    tick_until_settled(f);
}

fn nudge_out_of_fill(f: &mut Fixture, window: &Window) {
    let before = pos(f, window);
    nudge(f);
    assert_ne!(pos(f, window), before, "precondition: it moved");
    assert!(!is_fill(f, window), "precondition: the move ended the fill");
}

fn fit_toggle(
    f: &mut Fixture,
    id: ClientId,
    surface: &Surface,
    answer: fn(&mut Fixture, ClientId, &Surface),
) -> (i32, i32) {
    f.state().execute_action(&Action::FitWindow);
    let asked = last_configured(f, id, surface);
    answer(f, id, surface);
    settle(f);
    asked
}

fn fit_unfit(
    f: &mut Fixture,
    id: ClientId,
    surface: &Surface,
    answer: fn(&mut Fixture, ClientId, &Surface),
) -> (i32, i32) {
    let fit = fit_toggle(f, id, surface, answer);
    let unfit = fit_toggle(f, id, surface, answer);
    assert_ne!(fit, unfit, "precondition: the fit asked for another size");
    unfit
}

fn fullscreen_round(f: &mut Fixture, id: ClientId, surface: &Surface) -> (i32, i32) {
    f.state().execute_action(&Action::ToggleFullscreen);
    f.double_roundtrip(id);
    adopt(f, id, surface);
    settle(f);
    f.state().execute_action(&Action::ToggleFullscreen);
    let asked = last_configured(f, id, surface);
    adopt(f, id, surface);
    settle(f);
    asked
}

fn assert_moved_out_of_fill(f: &mut Fixture, id: ClientId, surface: &Surface, a: &Window) {
    assert!(!is_fill(f, a), "the move ended the fill");
    assert_eq!(fit_unfit(f, id, surface, adopt), FILLED);
    assert_eq!(drawn(a), FILLED);
}

fn body(f: &mut Fixture, a: &Window) -> Point<f64, Logical> {
    let p = window_position(f, a);
    pt(p.x as f64 + 300.0, p.y as f64 + 300.0)
}

fn title_bar(f: &mut Fixture, a: &Window) -> Point<f64, Logical> {
    give_ssd(f, a);
    let p = window_position(f, a);
    let bar = pt(p.x as f64 + 300.0, p.y as f64 - 6.0);
    assert!(
        matches!(
            f.state().decoration_under(bar),
            Some((DecoTarget::Client(_), DecorationHit::TitleBar))
        ),
        "precondition: the point is on the title bar"
    );
    bar
}

fn mouse() -> FakeDevice {
    FakeDevice::mouse()
}

fn client_press(f: &mut Fixture, surface: &ServerSurface, at: Point<f64, Logical>) {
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

fn client_release(f: &mut Fixture) {
    let pointer = f.state().seat.get_pointer().unwrap();
    pointer.button(
        f.state(),
        &ButtonEvent {
            button: BTN_LEFT,
            state: ButtonState::Released,
            serial: SERIAL_COUNTER.next_serial(),
            time: InputTime::from_millis(0),
        },
    );
}

#[test]
fn a_moved_filled_window_fills_zoomed_out_and_unfills_to_the_filled_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    nudge_out_of_fill(&mut f, &a);

    park_view(&mut f, pt(VIEW.0, VIEW.1), 0.5);
    fill_and_adopt(&mut f, id, &surface);
    assert_eq!(drawn(&a), (3816, 2136), "precondition: it grew");
    fill_press(&mut f);
    f.double_roundtrip(id);
    let asked = last_configured(&mut f, id, &surface);
    adopt(&mut f, id, &surface);

    assert_eq!((asked, drawn(&a)), (FILLED, FILLED));
}

#[test]
fn a_moved_filled_window_fits_and_unfits_to_the_filled_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    nudge_out_of_fill(&mut f, &a);

    assert_eq!(fit_unfit(&mut f, id, &surface, adopt), FILLED);
    assert_eq!(drawn(&a), FILLED);
}

#[test]
fn a_moved_filled_window_leaves_fullscreen_at_the_filled_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    nudge_out_of_fill(&mut f, &a);

    assert_eq!(fullscreen_round(&mut f, id, &surface), FILLED);
    assert_eq!(drawn(&a), FILLED);
}

#[test]
fn a_title_bar_drag_ends_the_fill_and_leaves_the_filled_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let bar = title_bar(&mut f, &a);
    let before = pos(&mut f, &a);

    pointer_to(&mut f, &mouse(), bar);
    press(&mut f, &mouse(), BTN_LEFT);
    pointer_to(&mut f, &mouse(), bar + pt(60.0, 40.0));
    release(&mut f, &mouse(), BTN_LEFT);

    assert_ne!(pos(&mut f, &a), before, "precondition: it moved");
    assert_moved_out_of_fill(&mut f, id, &surface, &a);
}

#[test]
fn a_mod_drag_ends_the_fill_and_leaves_the_filled_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let grab = body(&mut f, &a);
    let before = pos(&mut f, &a);

    pointer_to(&mut f, &mouse(), grab);
    key_press(&mut f, KEY_LEFTALT);
    press(&mut f, &mouse(), BTN_LEFT);
    pointer_to(&mut f, &mouse(), grab + pt(60.0, 40.0));
    release(&mut f, &mouse(), BTN_LEFT);
    key_release(&mut f, KEY_LEFTALT);

    assert_ne!(pos(&mut f, &a), before, "precondition: it moved");
    assert_moved_out_of_fill(&mut f, id, &surface, &a);
}

#[test]
fn a_filled_member_dragged_along_by_its_neighbour_leaves_its_fill() {
    let (mut f, id) = fixture("");
    let (a, surface) = scene(&mut f, id, &[("b", (1012, 1012), (600, 1056))]);
    fill_and_adopt(&mut f, id, &surface);
    assert!(is_fill(&mut f, &a), "precondition: filled");
    assert_eq!(
        (pos(&mut f, &a), drawn(&a)),
        ((1624, 1012), (1284, 1056)),
        "precondition: the slot beside the neighbour"
    );
    let b = window_by_app_id(&mut f, "b").unwrap();
    let grab = body(&mut f, &b);

    pointer_to(&mut f, &mouse(), grab);
    key_press(&mut f, KEY_LEFTALT);
    key_press(&mut f, KEY_LEFTSHIFT);
    press(&mut f, &mouse(), BTN_LEFT);
    pointer_to(&mut f, &mouse(), grab + pt(30.0, 40.0));
    release(&mut f, &mouse(), BTN_LEFT);
    key_release(&mut f, KEY_LEFTSHIFT);
    key_release(&mut f, KEY_LEFTALT);

    assert_eq!(
        pos(&mut f, &a),
        (1654, 1052),
        "precondition: the member rode along"
    );
    assert!(!is_fill(&mut f, &a), "the ride ended the member's fill");
    f.state().raise_and_focus(&a, SERIAL_COUNTER.next_serial());
    assert_eq!(fit_unfit(&mut f, id, &surface, adopt), (1284, 1056));
}

#[test]
fn a_touch_drag_ends_the_fill_and_leaves_the_filled_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let bar = title_bar(&mut f, &a);
    let before = pos(&mut f, &a);

    touch_down(&mut f, bar, 0);
    touch_motion(&mut f, bar + pt(60.0, 40.0), 0);
    touch_up(&mut f, 0);

    assert_ne!(pos(&mut f, &a), before, "precondition: it moved");
    assert_moved_out_of_fill(&mut f, id, &surface, &a);
}

#[test]
fn a_swipe_move_gesture_ends_the_fill_and_leaves_the_filled_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let grab = body(&mut f, &a);
    let before = pos(&mut f, &a);

    pointer_to(&mut f, &mouse(), grab);
    trackpad_swipe(&mut f, 3, pt(120.0, 60.0), 4);

    assert_ne!(pos(&mut f, &a), before, "precondition: it moved");
    assert_moved_out_of_fill(&mut f, id, &surface, &a);
}

#[test]
fn a_client_move_request_ends_the_fill_and_leaves_the_filled_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let grab = body(&mut f, &a);
    let before = pos(&mut f, &a);

    client_press(&mut f, &server_surface(&a), grab);
    f.client(id).window(&surface).move_(1);
    f.double_roundtrip(id);
    motion(&mut f, grab + pt(60.0, 40.0));
    client_release(&mut f);

    assert_ne!(pos(&mut f, &a), before, "precondition: it moved");
    assert_moved_out_of_fill(&mut f, id, &surface, &a);
}

#[test]
fn an_ipc_move_ends_the_fill_and_leaves_the_filled_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let before = pos(&mut f, &a);

    let reply = crate::ipc::dispatch(
        Request::Move {
            window: None,
            to: Some((1500, 1500)),
        },
        f.state(),
    );
    tick_until_settled(&mut f);

    assert!(reply.is_ok(), "precondition: the move was accepted");
    assert_ne!(pos(&mut f, &a), before, "precondition: it moved");
    assert_moved_out_of_fill(&mut f, id, &surface, &a);
}

#[test]
fn send_to_output_ends_the_fill_and_leaves_the_filled_size() {
    let mut f = Fixture::with_config(config(MOVE_BINDINGS));
    f.add_output(1, (1920, 1080));
    f.add_output(2, (1920, 1080));
    f.skip_baseline_check();
    let id = f.add_client();
    let (a, surface) = scene(&mut f, id, &[]);
    fill_and_adopt(&mut f, id, &surface);
    assert!(is_fill(&mut f, &a), "precondition: filled");
    let before = pos(&mut f, &a);

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));
    tick_until_settled(&mut f);

    assert_ne!(pos(&mut f, &a), before, "precondition: it moved");
    assert!(!is_fill(&mut f, &a), "the send ended the fill");
    assert_eq!(fit_unfit(&mut f, id, &surface, adopt), FILLED);
}

#[test]
fn a_title_bar_click_keeps_the_fill_and_the_next_press_unfills() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let bar = title_bar(&mut f, &a);

    click(&mut f, &mouse(), bar, BTN_LEFT);

    assert!(is_fill(&mut f, &a), "still filled");
    fill_press(&mut f);
    f.double_roundtrip(id);
    adopt(&mut f, id, &surface);
    assert_eq!((pos(&mut f, &a), drawn(&a)), (START, ORIGINAL));
}

#[test]
fn a_title_bar_press_with_motion_that_moves_nothing_keeps_the_fill() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let bar = title_bar(&mut f, &a);

    pointer_to(&mut f, &mouse(), bar);
    press(&mut f, &mouse(), BTN_LEFT);
    pointer_to(&mut f, &mouse(), bar);
    release(&mut f, &mouse(), BTN_LEFT);

    assert!(is_fill(&mut f, &a), "still filled");
    fill_press(&mut f);
    f.double_roundtrip(id);
    adopt(&mut f, id, &surface);
    assert_eq!((pos(&mut f, &a), drawn(&a)), (START, ORIGINAL));
}

#[test]
fn a_mod_click_keeps_the_fill_and_the_next_press_unfills() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let grab = body(&mut f, &a);

    pointer_to(&mut f, &mouse(), grab);
    key_press(&mut f, KEY_LEFTALT);
    press(&mut f, &mouse(), BTN_LEFT);
    release(&mut f, &mouse(), BTN_LEFT);
    key_release(&mut f, KEY_LEFTALT);

    assert!(is_fill(&mut f, &a), "still filled");
    fill_press(&mut f);
    f.double_roundtrip(id);
    adopt(&mut f, id, &surface);
    assert_eq!((pos(&mut f, &a), drawn(&a)), (START, ORIGINAL));
}

#[test]
fn a_touch_tap_on_the_title_bar_keeps_the_fill_and_the_next_press_unfills() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let bar = title_bar(&mut f, &a);

    touch_down(&mut f, bar, 0);
    touch_up(&mut f, 0);

    assert!(is_fill(&mut f, &a), "still filled");
    fill_press(&mut f);
    f.double_roundtrip(id);
    adopt(&mut f, id, &surface);
    assert_eq!((pos(&mut f, &a), drawn(&a)), (START, ORIGINAL));
}

#[test]
fn a_client_move_request_that_moves_nothing_keeps_the_fill() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    let grab = body(&mut f, &a);

    client_press(&mut f, &server_surface(&a), grab);
    f.client(id).window(&surface).move_(1);
    f.double_roundtrip(id);
    client_release(&mut f);

    assert!(is_fill(&mut f, &a), "still filled");
}

#[test]
fn double_clicking_the_title_bar_of_a_filled_window_fits_and_unfits_to_the_pre_fill_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);

    let bar = title_bar(&mut f, &a);
    click(&mut f, &mouse(), bar, BTN_LEFT);
    click(&mut f, &mouse(), bar, BTN_LEFT);
    let fit = last_configured(&mut f, id, &surface);
    assert_ne!(fit, ORIGINAL, "precondition: the double-click fitted");
    adopt(&mut f, id, &surface);
    settle(&mut f);

    let bar = title_bar(&mut f, &a);
    click(&mut f, &mouse(), bar, BTN_LEFT);
    click(&mut f, &mouse(), bar, BTN_LEFT);
    let asked = last_configured(&mut f, id, &surface);
    adopt(&mut f, id, &surface);

    assert_eq!((asked, drawn(&a)), (ORIGINAL, ORIGINAL));
}

#[test]
fn fit_and_unfit_twice_straight_after_a_fill_hand_back_the_pre_fill_size_both_times() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);

    let first = fit_unfit(&mut f, id, &surface, adopt);
    let second = fit_unfit(&mut f, id, &surface, adopt);

    assert_eq!((first, second, drawn(&a)), (ORIGINAL, ORIGINAL, ORIGINAL));
}

#[test]
fn a_fill_and_unfill_leave_fullscreen_at_the_original_size() {
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    fill_press(&mut f);
    f.double_roundtrip(id);
    adopt(&mut f, id, &surface);
    assert!(!is_fill(&mut f, &a), "precondition: unfilled");

    assert_eq!(fullscreen_round(&mut f, id, &surface), ORIGINAL);
    assert_eq!(drawn(&a), ORIGINAL);
}

#[test]
fn a_filled_window_leaves_fullscreen_at_the_filled_size_after_a_resize_press_that_changed_nothing()
{
    let (mut f, id) = fixture("");
    let (a, surface) = filled(&mut f, id);
    give_ssd(&mut f, &a);
    let p = window_position(&mut f, &a);
    let edge = pt(f64::from(p.x) + 1896.0 + 3.0, f64::from(p.y) + 300.0);
    assert!(
        matches!(
            f.state().decoration_under(edge),
            Some((DecoTarget::Client(_), DecorationHit::ResizeBorder(_)))
        ),
        "precondition: the point is on the resize border"
    );

    pointer_to(&mut f, &mouse(), edge);
    press(&mut f, &mouse(), BTN_LEFT);
    release(&mut f, &mouse(), BTN_LEFT);

    assert_eq!(fullscreen_round(&mut f, id, &surface), FILLED);
    assert_eq!(drawn(&a), FILLED);
}

#[test]
fn a_late_answer_to_a_resize_does_not_replace_the_size_of_the_fill_after_it() {
    let (mut f, id) = fixture("");
    let (a, surface) = scene(&mut f, id, &[]);
    give_ssd(&mut f, &a);
    let edge = pt(f64::from(START.0 + ORIGINAL.0) + 3.0, 1500.0);
    assert!(
        matches!(
            f.state().decoration_under(edge),
            Some((DecoTarget::Client(_), DecorationHit::ResizeBorder(_)))
        ),
        "precondition: the point is on the resize border"
    );
    pointer_to(&mut f, &mouse(), edge);
    press(&mut f, &mouse(), BTN_LEFT);
    pointer_to(&mut f, &mouse(), edge + pt(100.0, 0.0));
    release(&mut f, &mouse(), BTN_LEFT);
    f.double_roundtrip(id);
    let resized = last_configured(&mut f, id, &surface);
    assert_eq!(resized, (900, 600), "precondition: a resize was asked for");

    fill_press(&mut f);
    f.double_roundtrip(id);
    let filled = last_configured(&mut f, id, &surface);
    assert!(is_fill(&mut f, &a), "precondition: filled");
    let window = f.client(id).window(&surface);
    window.set_size(resized.0 as u16, resized.1 as u16);
    window.attach_new_buffer();
    window.commit();
    f.double_roundtrip(id);
    assert_eq!(drawn(&a), resized, "precondition: the late answer");
    adopt(&mut f, id, &surface);
    assert_eq!(drawn(&a), filled, "precondition: at the filled size");
    nudge_out_of_fill(&mut f, &a);

    assert_eq!(fit_unfit(&mut f, id, &surface, adopt), filled);
}

fn release_a_resize(f: &mut Fixture, id: ClientId, a: &Window, surface: &Surface) {
    drag_the_right_edge(f, a, &[100.0]);
    assert_eq!(
        last_configured(f, id, surface),
        CHOSEN,
        "precondition: a resize was asked for"
    );
}

fn drag_the_right_edge(f: &mut Fixture, a: &Window, offsets: &[f64]) {
    give_ssd(f, a);
    let edge = pt(f64::from(START.0 + ORIGINAL.0) + 3.0, 1500.0);
    assert!(
        matches!(
            f.state().decoration_under(edge),
            Some((DecoTarget::Client(_), DecorationHit::ResizeBorder(_)))
        ),
        "precondition: the point is on the resize border"
    );
    pointer_to(f, &mouse(), edge);
    press(f, &mouse(), BTN_LEFT);
    for &dx in offsets {
        pointer_to(f, &mouse(), edge + pt(dx, 0.0));
    }
    release(f, &mouse(), BTN_LEFT);
}

#[test]
fn a_size_chosen_by_hand_comes_back_after_a_fit_the_client_answered_first() {
    let (mut f, id) = fixture("");
    let (a, surface) = scene(&mut f, id, &[]);
    release_a_resize(&mut f, id, &a, &surface);

    let fit = fit_toggle(&mut f, id, &surface, adopt);
    assert_eq!(drawn(&a), fit, "precondition: the late answer");
    let unfit = fit_toggle(&mut f, id, &surface, adopt);

    assert_eq!((unfit, drawn(&a)), (CHOSEN, CHOSEN));
    assert_eq!(fullscreen_round(&mut f, id, &surface), CHOSEN);
}

#[test]
fn a_size_chosen_by_hand_comes_back_after_a_fullscreen_the_client_answered_first() {
    let (mut f, id) = fixture("");
    let (a, surface) = scene(&mut f, id, &[]);
    release_a_resize(&mut f, id, &a, &surface);

    assert_eq!(fullscreen_round(&mut f, id, &surface), CHOSEN);
    assert_eq!(drawn(&a), CHOSEN);
    assert_eq!(fit_unfit(&mut f, id, &surface, adopt), CHOSEN);
}

#[test]
fn a_size_chosen_by_hand_comes_back_after_a_fill_the_client_answered_first() {
    let (mut f, id) = fixture("");
    let (a, surface) = scene(&mut f, id, &[]);
    release_a_resize(&mut f, id, &a, &surface);

    fill_and_adopt(&mut f, id, &surface);
    assert!(is_fill(&mut f, &a), "precondition: filled");
    fill_press(&mut f);
    let unfilled = last_configured(&mut f, id, &surface);
    adopt(&mut f, id, &surface);

    assert_eq!((unfilled, drawn(&a)), (CHOSEN, CHOSEN));
}

#[test]
fn a_fit_answered_after_its_unfit_does_not_become_the_size_after_a_resize_that_changed_nothing() {
    let (mut f, id) = fixture("");
    let (a, surface) = scene(&mut f, id, &[]);
    drag_the_right_edge(&mut f, &a, &[100.0, 0.0]);
    assert_eq!(
        last_configured(&mut f, id, &surface),
        ORIGINAL,
        "precondition: the resize ended where it began"
    );
    f.state().execute_action(&Action::FitWindow);
    let fit = last_configured(&mut f, id, &surface);
    let fit_serial = f
        .client(id)
        .window(&surface)
        .configures_received
        .last()
        .unwrap()
        .0;
    f.state().execute_action(&Action::FitWindow);
    assert_eq!(
        last_configured(&mut f, id, &surface),
        ORIGINAL,
        "precondition: unfit before the client drew anything"
    );

    let window = f.client(id).window(&surface);
    window.set_size(fit.0 as u16, fit.1 as u16);
    window.attach_new_buffer();
    window.xdg_surface.ack_configure(fit_serial);
    window.commit();
    f.double_roundtrip(id);
    assert_eq!(drawn(&a), fit, "precondition: the fit's answer");
    adopt(&mut f, id, &surface);
    assert_eq!(drawn(&a), ORIGINAL, "precondition: the unfit's answer");

    fit_toggle(&mut f, id, &surface, adopt);
    assert_eq!(fit_toggle(&mut f, id, &surface, adopt), ORIGINAL);
}

#[test]
fn a_maximize_request_while_fit_keeps_the_size_from_before_the_fit() {
    let (mut f, id) = fixture("");
    let (a, surface) = scene(&mut f, id, &[]);
    release_a_resize(&mut f, id, &a, &surface);
    fit_toggle(&mut f, id, &surface, adopt);
    assert!(f.state().stage.is_fit(&a), "precondition: fit");

    f.client(id).window(&surface).set_maximized();
    f.double_roundtrip(id);
    adopt(&mut f, id, &surface);
    f.client(id).window(&surface).unset_maximized();
    f.double_roundtrip(id);
    let asked = last_configured(&mut f, id, &surface);
    adopt(&mut f, id, &surface);

    assert_eq!((asked, drawn(&a)), (CHOSEN, CHOSEN));
}

#[test]
fn a_window_that_was_never_filled_keeps_its_own_size_through_a_move_and_a_fit() {
    let (mut f, id) = fixture("");
    let (a, surface) = scene(&mut f, id, &[]);
    let before = pos(&mut f, &a);
    nudge(&mut f);
    assert_ne!(pos(&mut f, &a), before, "precondition: it moved");

    assert_eq!(fit_unfit(&mut f, id, &surface, adopt), ORIGINAL);
    assert_eq!(drawn(&a), ORIGINAL);
}

#[test]
fn a_cell_snapping_client_filled_and_moved_does_not_creep_through_fits() {
    let (mut f, id) = fixture("");
    let (a, surface) = scene(&mut f, id, &[]);
    fill_press(&mut f);
    f.double_roundtrip(id);
    cells(&mut f, id, &surface);
    assert!(is_fill(&mut f, &a), "precondition: filled");
    assert_eq!(
        drawn(&a),
        (FILLED.0 - LOST.0, FILLED.1 - LOST.1),
        "precondition: the client came short of the fill"
    );
    nudge_out_of_fill(&mut f, &a);

    let asked: Vec<_> = (0..4)
        .map(|_| fit_unfit(&mut f, id, &surface, cells))
        .collect();

    assert_eq!(asked, vec![FILLED; 4]);
    assert_eq!(drawn(&a), (FILLED.0 - LOST.0, FILLED.1 - LOST.1));
}
