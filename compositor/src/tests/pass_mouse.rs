use asciiwm::config::{BTN_LEFT, BTN_RIGHT};
use smithay::desktop::Window;
use smithay::utils::{Logical, Point};

use crate::grabs::{MoveGrab, PanGrab, ResizeGrab};
use crate::state::{AsciiWm, StageWindow};

use super::client::ClientId;
use super::input_backend::{
    FakeDevice, key_press, pointer_to, press, release, trackpad_scroll, wheel_notch_down,
};
use super::{
    Fixture, PositionOfI32, canvas_loc, config, give_ssd, map_window, motion, to_canvas,
    window_by_app_id,
};

const KEY_LEFTALT: u32 = 56;
const KEY_LEFTMETA: u32 = 125;

const PRESSED: u32 = 1;
const RELEASED: u32 = 0;

const CLAIM_ALT_LEFT: &str = r#"
[[window_rules]]
app_id = "app"
pass_mouse = ["alt+left"]
"#;

const CLAIM_ALT_RIGHT: &str = r#"
[[window_rules]]
app_id = "app"
pass_mouse = ["alt+right"]
"#;

const CLAIM_EVERYTHING: &str = r#"
[[window_rules]]
app_id = "app"
pass_mouse = true
"#;

const CLAIM_WHEEL_SCROLL: &str = r#"
[[window_rules]]
app_id = "app"
pass_mouse = ["mod+wheel-scroll"]
"#;

const CLAIM_TRACKPAD_SCROLL: &str = r#"
[[window_rules]]
app_id = "app"
pass_mouse = ["mod+trackpad-scroll"]
"#;

const CLAIM_BELOW_INTERACT_MIN: &str = r#"
[zoom]
interact_min = 0.5

[[window_rules]]
app_id = "app"
pass_mouse = ["alt+left"]
"#;

const NOTCH_CLAIMED_BELOW_INTERACT_MIN: &str = r#"
[zoom]
interact_min = 0.5

[mouse.on-window]
"alt+wheel-down" = "toggle-fullscreen"

[[window_rules]]
app_id = "app"
pass_mouse = ["alt+wheel-down"]
"#;

const PIN: &str = r#"
[[window_rules]]
app_id = "app"
pinned_to_screen = true
size = [400, 300]
"#;

const PIN_AND_CLAIM: &str = r#"
[[window_rules]]
app_id = "app"
pinned_to_screen = true
size = [400, 300]
pass_mouse = ["alt+left"]
"#;

const PIN_BESIDE_CLAIM_NO_BORDER_RESIZE: &str = r#"
[mouse]
resize_on_border = false

[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]

[[window_rules]]
app_id = "app"
pass_mouse = ["alt+left"]
"#;

const BORDERED_PIN_BESIDE_CLAIM_NO_BORDER_RESIZE: &str = r#"
[mouse]
resize_on_border = false

[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [416, 316]
border_width = 8

[[window_rules]]
app_id = "app"
pass_mouse = ["alt+left"]
"#;

const PIN_AND_CLAIM_SCROLL: &str = r#"
[[window_rules]]
app_id = "app"
pinned_to_screen = true
size = [400, 300]
pass_mouse = ["mod+wheel-scroll"]
"#;

const NOTCH_FULLSCREEN: &str = r#"
[mouse.on-window]
"alt+wheel-down" = "toggle-fullscreen"
"#;

const NOTCH_FULLSCREEN_CLAIMED: &str = r#"
[mouse.on-window]
"alt+wheel-down" = "toggle-fullscreen"

[[window_rules]]
app_id = "app"
pass_mouse = ["alt+wheel-down"]
"#;

fn center_of(f: &mut Fixture, window: &Window) -> Point<f64, Logical> {
    let pos = f.state().stage.position_of_i32(window).expect("staged");
    let size = window.geometry().size;
    Point::from((
        pos.x as f64 + size.w as f64 / 2.0,
        pos.y as f64 + size.h as f64 / 2.0,
    ))
}

fn grab_is<G: smithay::input::pointer::PointerGrab<AsciiWm>>(f: &mut Fixture) -> bool {
    f.state()
        .seat
        .get_pointer()
        .unwrap()
        .with_grab(|_, g| g.is::<G>())
        .unwrap_or(false)
}

fn client_buttons(f: &mut Fixture, id: ClientId) -> Vec<(u32, u32)> {
    f.double_roundtrip(id);
    f.client(id).state.pointer_buttons.clone()
}

fn client_axes(f: &mut Fixture, id: ClientId) -> Vec<f64> {
    f.double_roundtrip(id);
    f.client(id).state.pointer_axes.clone()
}

fn mapped_window(f: &mut Fixture) -> (ClientId, Window) {
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(f, id, "app", (400, 300));
    let window = window_by_app_id(f, "app").unwrap();
    f.state().with_output_state(|os| {
        os.camera_target = None;
        os.zoom_target = None;
    });
    (id, window)
}

fn aim_and_hold(f: &mut Fixture, held: u32, at: Point<f64, Logical>) {
    key_press(f, held);
    pointer_to(f, &FakeDevice::mouse(), at);
}

fn title_bar_point(f: &mut Fixture, window: &Window) -> Point<f64, Logical> {
    let loc = f.state().stage.position_of_i32(window).expect("staged");
    let bar = f.state().config.decorations.title_bar_height as f64;
    Point::from((
        loc.x as f64 + window.geometry().size.w as f64 / 2.0,
        loc.y as f64 - bar / 2.0,
    ))
}

fn window_under_pointer(f: &mut Fixture, held: u32) -> (ClientId, Window) {
    let (id, window) = mapped_window(f);
    let target = center_of(f, &window);
    aim_and_hold(f, held, target);
    (id, window)
}

#[test]
fn a_claimed_drag_reaches_the_client_and_leaves_the_window_put() {
    let mut f = Fixture::with_config(config(CLAIM_ALT_LEFT));
    let (id, window) = window_under_pointer(&mut f, KEY_LEFTALT);
    let before = f.state().stage.position_of_i32(&window).expect("staged");

    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    let dragged = center_of(&mut f, &window) + Point::from((100.0, 0.0));
    motion(&mut f, dragged);

    assert_eq!(
        client_buttons(&mut f, id),
        vec![(BTN_LEFT, PRESSED)],
        "the app owns alt+left, so it must see the press"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&window).expect("staged"),
        before,
        "the drag belongs to the app, so the window must not move"
    );
}

#[test]
fn an_unclaimed_drag_moves_the_window_and_stays_off_the_wire() {
    let mut f = Fixture::new();
    let (id, window) = window_under_pointer(&mut f, KEY_LEFTALT);
    let before = f.state().stage.position_of_i32(&window).expect("staged");

    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    let dragged = center_of(&mut f, &window) + Point::from((100.0, 0.0));
    motion(&mut f, dragged);

    assert_ne!(
        f.state().stage.position_of_i32(&window).expect("staged"),
        before,
        "alt+left is the move binding when nothing claims it"
    );
    assert_eq!(
        client_buttons(&mut f, id),
        Vec::new(),
        "a binding the compositor ran must not also reach the app"
    );
}

#[test]
fn a_combo_outside_the_list_still_binds() {
    let mut f = Fixture::with_config(config(CLAIM_ALT_LEFT));
    window_under_pointer(&mut f, KEY_LEFTALT);

    press(&mut f, &FakeDevice::mouse(), BTN_RIGHT);

    assert!(
        grab_is::<ResizeGrab>(&mut f),
        "alt+right was never listed, so it still resizes"
    );
}

#[test]
fn passing_everything_claims_an_anywhere_binding() {
    let mut f = Fixture::with_config(config(CLAIM_EVERYTHING));
    let (id, _) = window_under_pointer(&mut f, KEY_LEFTMETA);

    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);

    assert_eq!(
        client_buttons(&mut f, id),
        vec![(BTN_LEFT, PRESSED)],
        "mod+left pans anywhere, but this window claimed it"
    );
}

#[test]
fn an_unclaimed_anywhere_binding_still_pans() {
    let mut f = Fixture::new();
    window_under_pointer(&mut f, KEY_LEFTMETA);

    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);

    assert!(grab_is::<PanGrab>(&mut f), "mod+left pans the viewport");
}

#[test]
fn a_claimed_scroll_reaches_the_client_without_zooming() {
    let mut f = Fixture::with_config(config(CLAIM_WHEEL_SCROLL));
    let (id, _) = window_under_pointer(&mut f, KEY_LEFTMETA);

    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0],
        "the app owns the wheel over its own window"
    );
    assert_eq!(
        f.state().zoom_target(),
        None,
        "a claimed scroll must leave the viewport alone"
    );
}

#[test]
fn an_unclaimed_scroll_zooms() {
    let mut f = Fixture::new();
    let (id, _) = window_under_pointer(&mut f, KEY_LEFTMETA);

    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert!(
        f.state().zoom_target().is_some(),
        "mod+wheel-scroll zooms the viewport"
    );
    assert!(
        client_axes(&mut f, id).is_empty(),
        "a scroll the zoom consumed must not also reach the app"
    );
}

#[test]
fn a_claimed_trackpad_scroll_reaches_the_client_without_panning() {
    let mut f = Fixture::with_config(config(CLAIM_TRACKPAD_SCROLL));
    let (id, _) = window_under_pointer(&mut f, KEY_LEFTMETA);
    let before = f.state().camera();

    trackpad_scroll(&mut f, &FakeDevice::touchpad());

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0],
        "the app owns the trackpad over its own window"
    );
    assert_eq!(
        f.state().camera(),
        before,
        "a claimed trackpad scroll must leave the camera alone"
    );
}

#[test]
fn an_unclaimed_trackpad_scroll_pans() {
    let mut f = Fixture::new();
    window_under_pointer(&mut f, KEY_LEFTMETA);
    let before = f.state().camera();

    trackpad_scroll(&mut f, &FakeDevice::touchpad());

    assert_ne!(
        f.state().camera(),
        before,
        "mod+trackpad-scroll pans the viewport"
    );
}

#[test]
fn a_claimed_wheel_notch_runs_no_action() {
    let mut f = Fixture::with_config(config(NOTCH_FULLSCREEN_CLAIMED));
    let (id, _) = window_under_pointer(&mut f, KEY_LEFTALT);

    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert!(
        !f.state().is_fullscreen(),
        "the window claimed the notch, so its fullscreen action must not fire"
    );
    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0],
        "the notch forwards to the app instead"
    );
}

#[test]
fn an_unclaimed_wheel_notch_runs_its_action() {
    let mut f = Fixture::with_config(config(NOTCH_FULLSCREEN));
    f.skip_baseline_check();
    window_under_pointer(&mut f, KEY_LEFTALT);

    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert!(
        f.state().is_fullscreen(),
        "a bound wheel notch runs its action"
    );
}

#[test]
fn a_reloaded_rule_applies_without_remapping_the_window() {
    let mut f = Fixture::new();
    let (id, _) = window_under_pointer(&mut f, KEY_LEFTALT);

    f.state().reload_config_from_contents(CLAIM_ALT_LEFT);
    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);

    assert_eq!(
        client_buttons(&mut f, id),
        vec![(BTN_LEFT, PRESSED)],
        "the reloaded rule must apply to a window that was already mapped"
    );

    f.state().pending_mode_changes.clear();
}

#[test]
fn a_claimed_combo_on_the_title_bar_still_resizes_the_window() {
    let mut f = Fixture::with_config(config(CLAIM_ALT_RIGHT));
    let (id, window) = mapped_window(&mut f);
    give_ssd(&mut f, &window);
    let on_bar = title_bar_point(&mut f, &window);
    aim_and_hold(&mut f, KEY_LEFTALT, on_bar);

    press(&mut f, &FakeDevice::mouse(), BTN_RIGHT);

    assert!(
        grab_is::<ResizeGrab>(&mut f),
        "the title bar stays compositor-owned for every button, not just left"
    );
    assert_eq!(
        client_buttons(&mut f, id),
        Vec::new(),
        "a chrome click is not the app's"
    );
}

#[test]
fn a_claim_below_interact_min_leaves_the_binding_alone() {
    let mut f = Fixture::with_config(config(CLAIM_BELOW_INTERACT_MIN));
    let (id, window) = mapped_window(&mut f);
    f.state().set_zoom(0.3);
    let target = center_of(&mut f, &window);
    aim_and_hold(&mut f, KEY_LEFTALT, target);

    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);

    assert!(
        grab_is::<MoveGrab>(&mut f),
        "pick mode keeps alt+left as the move binding"
    );
    assert_eq!(
        client_buttons(&mut f, id),
        Vec::new(),
        "the press the compositor ran must not also reach the app"
    );
}

#[test]
fn a_claimed_notch_below_interact_min_still_runs_its_action() {
    let mut f = Fixture::with_config(config(NOTCH_CLAIMED_BELOW_INTERACT_MIN));
    f.skip_baseline_check();
    let (_, window) = mapped_window(&mut f);
    f.state().set_zoom(0.3);
    let target = center_of(&mut f, &window);
    aim_and_hold(&mut f, KEY_LEFTALT, target);

    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert!(
        f.state().is_fullscreen(),
        "pick mode keeps alt+wheel-down as the fullscreen binding"
    );
}

#[test]
fn a_claimed_press_on_a_pinned_window_reaches_the_client_without_dragging_it() {
    let mut f = Fixture::with_config(config(PIN_AND_CLAIM));
    let (id, window) = window_under_pointer(&mut f, KEY_LEFTALT);
    let before = f.state().stage.pin_of(&window).unwrap().screen_pos;

    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    let dragged = center_of(&mut f, &window) + Point::from((100.0, 0.0));
    motion(&mut f, dragged);

    assert_eq!(
        client_buttons(&mut f, id),
        vec![(BTN_LEFT, PRESSED)],
        "a pinned window claims its combos like any other"
    );
    assert_eq!(
        f.state().stage.pin_of(&window).unwrap().screen_pos,
        before,
        "the drag belongs to the app, so the pin must not move"
    );
}

#[test]
fn an_unclaimed_press_on_a_pinned_window_drags_it() {
    let mut f = Fixture::with_config(config(PIN));
    let (_, window) = window_under_pointer(&mut f, KEY_LEFTALT);
    let before = f.state().stage.pin_of(&window).unwrap().screen_pos;

    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    let dragged = center_of(&mut f, &window) + Point::from((100.0, 0.0));
    motion(&mut f, dragged);

    assert_ne!(
        f.state().stage.pin_of(&window).unwrap().screen_pos,
        before,
        "alt+left is the pinned move binding when nothing claims it"
    );
}

#[test]
fn a_claim_behind_a_pins_drawn_border_leaves_the_binding_to_the_pin() {
    let mut f = Fixture::with_config(config(BORDERED_PIN_BESIDE_CLAIM_NO_BORDER_RESIZE));
    f.add_output(1, (1920, 1080));
    let pin_id = f.add_client();
    map_window(&mut f, pin_id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;
    let margin = to_canvas(
        &mut f,
        Point::from((site.x as f64 - 4.0, site.y as f64 + 150.0)),
    );

    let app_id = f.add_client();
    map_window(&mut f, app_id, "app", (400, 300));
    let app = window_by_app_id(&mut f, "app").unwrap();
    let origin = Point::from((margin.x as i32 - 80, margin.y as i32 - 70));
    f.state()
        .map_window(StageWindow::Client(app.clone()), canvas_loc(origin), false);
    assert!(
        f.state()
            .element_under(margin)
            .is_some_and(|(w, _)| *w == app),
        "precondition: the claiming window's content must sit behind the border"
    );

    aim_and_hold(&mut f, KEY_LEFTALT, margin);
    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    motion(&mut f, margin + Point::from((60.0, 40.0)));

    assert_ne!(
        f.state().stage.pin_of(&pin).unwrap().screen_pos,
        site,
        "alt+left on the pin's own border is the pin's move binding"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&app),
        Some(origin),
        "the window drawn behind the pin stays put"
    );
    assert_eq!(
        client_buttons(&mut f, app_id),
        Vec::new(),
        "the claiming window behind the pin never sees the press"
    );
}

#[test]
fn without_resize_on_border_a_claim_beside_a_borderless_pin_gets_the_press() {
    let mut f = Fixture::with_config(config(PIN_BESIDE_CLAIM_NO_BORDER_RESIZE));
    f.add_output(1, (1920, 1080));
    let pin_id = f.add_client();
    map_window(&mut f, pin_id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;
    let beside = to_canvas(
        &mut f,
        Point::from((site.x as f64 - 4.0, site.y as f64 + 150.0)),
    );

    let app_id = f.add_client();
    map_window(&mut f, app_id, "app", (400, 300));
    let app = window_by_app_id(&mut f, "app").unwrap();
    let origin = Point::from((beside.x as i32 - 80, beside.y as i32 - 70));
    f.state()
        .map_window(StageWindow::Client(app.clone()), canvas_loc(origin), false);
    assert!(
        f.state()
            .element_under(beside)
            .is_some_and(|(w, _)| *w == app),
        "precondition: the claiming window's content must be under the probe"
    );

    aim_and_hold(&mut f, KEY_LEFTALT, beside);
    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    motion(&mut f, beside + Point::from((60.0, 40.0)));

    assert_eq!(
        client_buttons(&mut f, app_id),
        vec![(BTN_LEFT, PRESSED)],
        "the claiming window gets the press beside the pin"
    );
    assert_eq!(
        f.state().stage.pin_of(&pin).unwrap().screen_pos,
        site,
        "the press is the app's, so the pin stays put"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&app),
        Some(origin),
        "the drag belongs to the app, so its window stays put"
    );
}

#[test]
fn a_claimed_scroll_over_a_pinned_window_does_not_zoom() {
    let mut f = Fixture::with_config(config(PIN_AND_CLAIM_SCROLL));
    let (id, _) = window_under_pointer(&mut f, KEY_LEFTMETA);

    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert_eq!(
        f.state().zoom_target(),
        None,
        "a pinned window claims its combos like any other"
    );
    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0],
        "the wheel forwards to the app instead"
    );
}

#[test]
fn a_claimed_press_on_a_fullscreen_window_reaches_the_client() {
    let mut f = Fixture::with_config(config(CLAIM_ALT_LEFT));
    f.skip_baseline_check();
    let (id, window) = mapped_window(&mut f);
    let output = f.state().active_output().unwrap();
    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);

    let target = center_of(&mut f, &window);
    aim_and_hold(&mut f, KEY_LEFTALT, target);
    press(&mut f, &FakeDevice::mouse(), BTN_LEFT);
    release(&mut f, &FakeDevice::mouse(), BTN_LEFT);

    assert_eq!(
        client_buttons(&mut f, id),
        vec![(BTN_LEFT, PRESSED), (BTN_LEFT, RELEASED)],
        "a claimed click over a fullscreen window is the app's"
    );
    assert!(
        f.state().is_fullscreen(),
        "a claimed click must not exit fullscreen"
    );
}

#[test]
fn a_claimed_scroll_on_a_fullscreen_window_reaches_the_client() {
    let mut f = Fixture::with_config(config(CLAIM_WHEEL_SCROLL));
    f.skip_baseline_check();
    let (id, window) = mapped_window(&mut f);
    let output = f.state().active_output().unwrap();
    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);

    let target = center_of(&mut f, &window);
    aim_and_hold(&mut f, KEY_LEFTMETA, target);
    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert_eq!(
        client_axes(&mut f, id),
        vec![15.0],
        "a claimed wheel over a fullscreen window is the app's"
    );
    assert!(
        f.state().is_fullscreen(),
        "a claimed scroll must not exit fullscreen to zoom"
    );
}

#[test]
fn a_claimed_notch_on_a_fullscreen_window_runs_no_action() {
    let mut f = Fixture::with_config(config(NOTCH_FULLSCREEN_CLAIMED));
    f.skip_baseline_check();
    let (id, window) = mapped_window(&mut f);
    let output = f.state().active_output().unwrap();
    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);

    let off_bbox = center_of(&mut f, &window) + Point::from((0.0, 400.0));
    aim_and_hold(&mut f, KEY_LEFTALT, off_bbox);
    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert!(
        f.state().is_fullscreen(),
        "the window claimed the notch, so its fullscreen action must not fire"
    );
}

#[test]
fn an_unclaimed_notch_on_a_fullscreen_window_runs_its_action() {
    let mut f = Fixture::with_config(config(NOTCH_FULLSCREEN));
    f.skip_baseline_check();
    let (id, window) = mapped_window(&mut f);
    let output = f.state().active_output().unwrap();
    f.state().enter_fullscreen(&window, Some(output));
    f.double_roundtrip(id);

    let off_bbox = center_of(&mut f, &window) + Point::from((0.0, 400.0));
    aim_and_hold(&mut f, KEY_LEFTALT, off_bbox);
    wheel_notch_down(&mut f, &FakeDevice::mouse());

    assert!(
        !f.state().is_fullscreen(),
        "an unclaimed notch runs its bound action"
    );
}
