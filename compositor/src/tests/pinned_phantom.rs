use asciiwm::canvas::{CanvasPos, canvas_to_screen};
use asciiwm::config::{BTN_LEFT, BTN_RIGHT, BindingContext};
use asciiwm::stage::PinnedSite;
use smithay::desktop::Window;
use smithay::input::keyboard::ModifiersState;
use smithay::input::pointer::{CursorIcon, CursorImageStatus};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use smithay::wayland::compositor::get_parent;
use wayland_client::protocol::wl_surface::WlSurface;

use crate::decorations::DecorationHit;
use crate::input::PinnedChrome;
use crate::state::StageWindow;

use super::client::ClientId;
use super::input_backend::{
    FakeDevice, click, key_press, key_release, pointer_to, press, release, touch_down,
    touch_motion, touch_up,
};
use super::popups::grow_popup;
use super::{
    Fixture, PositionOfI32, adopt_last_configure, canvas_loc, config, end_grab, give_ssd,
    is_activated, map_popup, map_window, motion, server_surface, to_canvas, window_by_app_id,
};

const W: f64 = 400.0;
const H: f64 = 300.0;

const PIN_RULE: &str = r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]
"#;

const PIN_RULE_WITH_TAP: &str = r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]

[touch.anywhere]
"1-finger-tap" = "center-window"
"#;

const PIN_RULE_WITH_TOUCH_MOVE: &str = r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]

[touch.on-canvas]
"1-finger-swipe" = "move-window"
"#;

const KEY_LEFTALT: u32 = 56;

const PIN_RULE_NO_BORDER_RESIZE: &str = r#"
[mouse]
resize_on_border = false

[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]
"#;

const PIN_RULE_NO_BORDER_RESIZE_BORDERED: &str = r#"
[mouse]
resize_on_border = false

[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [416, 316]
border_width = 8

[[window_rules]]
app_id = "canvas"
border_width = 8
"#;

const PIN_RULE_SMALL: &str = r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [200, 150]
"#;

fn pt(x: f64, y: f64) -> Point<f64, Logical> {
    Point::from((x, y))
}

fn in_rect(origin: Point<i32, Logical>, p: Point<f64, Logical>) -> bool {
    p.x >= origin.x as f64
        && p.x < origin.x as f64 + W
        && p.y >= origin.y as f64
        && p.y < origin.y as f64 + H
}

fn to_screen(f: &mut Fixture, canvas: Point<f64, Logical>) -> Point<f64, Logical> {
    let (camera, zoom) = (f.state().camera(), f.state().zoom());
    canvas_to_screen(CanvasPos(canvas), camera, zoom).0
}

fn pin_then_zoom(
    f: &mut Fixture,
    id: ClientId,
) -> (Window, Point<i32, Logical>, Point<i32, Logical>) {
    map_window(f, id, "pin", (400, 300));
    let pin = window_by_app_id(f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;
    let phantom = f.state().stage.position_of_i32(&pin).unwrap();
    f.state().with_output_state(|os| os.zoom = 2.0);
    (pin, site, phantom)
}

fn resync_pins(f: &mut Fixture) {
    let camera = f.state().camera();
    f.state()
        .with_output_state(|os| os.camera = camera + pt(1000.0, 1000.0));
    f.state().update_output_from_camera();
    f.state().with_output_state(|os| os.camera = camera);
    f.state().update_output_from_camera();
}

fn assert_phantom_band(
    f: &mut Fixture,
    site: Point<i32, Logical>,
    phantom: Point<i32, Logical>,
    canvas: Point<f64, Logical>,
) {
    assert!(
        in_rect(phantom, canvas),
        "precondition: {canvas:?} must fall inside the phantom rect at {phantom:?}"
    );
    let screen = to_screen(f, canvas);
    assert!(
        !in_rect(site, screen),
        "precondition: {screen:?} must fall outside the pin as drawn, at {site:?}"
    );
}

fn margin_contexts(rules: &str) -> (BindingContext, BindingContext) {
    let mut f = Fixture::with_config(config(rules));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    map_window(&mut f, id, "canvas", (400, 300));
    let canvas = window_by_app_id(&mut f, "canvas").unwrap();
    let origin = Point::from((5000, 5000));
    f.state().map_window(
        StageWindow::Client(canvas.clone()),
        canvas_loc(origin),
        false,
    );

    let pinned = to_canvas(&mut f, pt(site.x as f64 - 4.0, site.y as f64 + 150.0));
    let unpinned = pt(origin.x as f64 - 4.0, origin.y as f64 + 150.0);
    (
        f.state().pointer_context(pinned),
        f.state().pointer_context(unpinned),
    )
}

fn margin_takes_pointer_focus(rules: &str) -> (bool, bool) {
    let mut f = Fixture::with_config(config(rules));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    map_window(&mut f, id, "canvas", (400, 300));
    let canvas = window_by_app_id(&mut f, "canvas").unwrap();
    let origin = Point::from((5000, 5000));
    f.state().map_window(
        StageWindow::Client(canvas.clone()),
        canvas_loc(origin),
        false,
    );

    let pinned_screen = pt(site.x as f64 - 4.0, site.y as f64 + 150.0);
    let pinned_canvas = to_canvas(&mut f, pinned_screen);
    let unpinned_canvas = pt(origin.x as f64 - 4.0, origin.y as f64 + 150.0);
    let unpinned_screen = to_screen(&mut f, unpinned_canvas);
    let pinned = f
        .state()
        .pointer_focus_under(pinned_screen, pinned_canvas)
        .is_some();
    let unpinned = f
        .state()
        .pointer_focus_under(unpinned_screen, unpinned_canvas)
        .is_some();
    (pinned, unpinned)
}

fn ssd_margin_context(rules: &str) -> BindingContext {
    let mut f = Fixture::with_config(config(rules));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "canvas", (400, 300));
    let window = window_by_app_id(&mut f, "canvas").unwrap();
    give_ssd(&mut f, &window);
    let origin = Point::from((5000, 5000));
    f.state()
        .map_window(StageWindow::Client(window), canvas_loc(origin), false);

    let bar = f.state().config.decorations.title_bar_height as f64;
    f.state()
        .pointer_context(pt(origin.x as f64 + 200.0, origin.y as f64 - bar - 4.0))
}

fn margin_press_starts_resize(rules: &str) -> bool {
    use crate::grabs::ResizeState;
    use smithay::wayland::compositor::with_states;
    use std::cell::RefCell;

    let mut f = Fixture::with_config(config(rules));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "canvas", (400, 300));
    let window = window_by_app_id(&mut f, "canvas").unwrap();
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = pt(0.0, 0.0);
    });
    let origin = Point::from((500, 400));
    f.state().map_window(
        StageWindow::Client(window.clone()),
        canvas_loc(origin),
        false,
    );

    let mouse = FakeDevice::mouse();
    pointer_to(
        &mut f,
        &mouse,
        pt(origin.x as f64 - 4.0, origin.y as f64 + 150.0),
    );
    press(&mut f, &mouse, BTN_LEFT);
    let resizing = with_states(&server_surface(&window), |states| {
        states
            .data_map
            .get::<RefCell<ResizeState>>()
            .is_some_and(|s| matches!(*s.borrow(), ResizeState::Resizing { .. }))
    });
    release(&mut f, &mouse, BTN_LEFT);
    resizing
}

#[test]
fn the_resize_margin_takes_no_pointer_focus_whether_or_not_it_resizes() {
    assert_eq!(
        margin_takes_pointer_focus(PIN_RULE),
        (false, false),
        "a grabbable border is compositor chrome, so no client surface takes pointer focus"
    );
    assert_eq!(
        margin_takes_pointer_focus(PIN_RULE_NO_BORDER_RESIZE_BORDERED),
        (false, false),
        "a drawn border is compositor chrome, so no client surface takes pointer focus"
    );
}

#[test]
fn without_resize_on_border_the_window_behind_a_borderless_margin_takes_pointer_focus() {
    let mut f = Fixture::with_config(config(PIN_RULE_NO_BORDER_RESIZE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;
    map_window(&mut f, id, "behind-pin", (400, 300));
    let behind_pin = window_by_app_id(&mut f, "behind-pin").unwrap();
    map_window(&mut f, id, "behind-canvas", (400, 300));
    let behind_canvas = window_by_app_id(&mut f, "behind-canvas").unwrap();
    map_window(&mut f, id, "canvas", (400, 300));
    let canvas = window_by_app_id(&mut f, "canvas").unwrap();

    let origin = Point::from((5000, 5000));
    let pinned_screen = pt(site.x as f64 - 4.0, site.y as f64 + 150.0);
    let pinned_canvas = to_canvas(&mut f, pinned_screen);
    let unpinned_canvas = pt(origin.x as f64 - 4.0, origin.y as f64 + 150.0);
    let unpinned_screen = to_screen(&mut f, unpinned_canvas);
    for (window, probe) in [
        (&behind_pin, pinned_canvas),
        (&behind_canvas, unpinned_canvas),
    ] {
        let at = Point::from((probe.x as i32 - 80, probe.y as i32 - 70));
        f.state()
            .map_window(StageWindow::Client(window.clone()), canvas_loc(at), false);
        assert!(
            in_rect(at, probe),
            "precondition: the window behind covers its probe"
        );
    }
    f.state().map_window(
        StageWindow::Client(canvas.clone()),
        canvas_loc(origin),
        false,
    );

    assert_eq!(
        f.state()
            .pointer_focus_under(pinned_screen, pinned_canvas)
            .map(|(t, _)| t.0),
        Some(server_surface(&behind_pin)),
        "beside a borderless pin the canvas window drawn behind takes pointer focus"
    );
    assert_eq!(
        f.state()
            .pointer_focus_under(unpinned_screen, unpinned_canvas)
            .map(|(t, _)| t.0),
        Some(server_surface(&behind_canvas)),
        "beside a borderless window the lower window drawn there takes pointer focus"
    );
}

#[test]
fn the_live_resize_margin_binds_as_window_pinned_or_not() {
    assert_eq!(
        margin_contexts(PIN_RULE),
        (BindingContext::OnWindow, BindingContext::OnWindow),
        "the invisible resize border is chrome, and chrome binds on-window"
    );
}

#[test]
fn without_resize_on_border_a_borderless_margin_binds_as_canvas_pinned_or_not() {
    assert_eq!(
        margin_contexts(PIN_RULE_NO_BORDER_RESIZE),
        (BindingContext::OnCanvas, BindingContext::OnCanvas),
        "nothing of either window is drawn at its probe, so both bind on-canvas"
    );
}

#[test]
fn a_drawn_border_binds_as_window_pinned_or_not() {
    assert_eq!(
        margin_contexts(PIN_RULE_NO_BORDER_RESIZE_BORDERED),
        (BindingContext::OnWindow, BindingContext::OnWindow),
        "a drawn border is the window's, so the same ring binds on-window either side"
    );
}

#[test]
fn a_resize_margin_above_a_server_frame_binds_as_window_either_way() {
    assert_eq!(
        (
            ssd_margin_context(PIN_RULE),
            ssd_margin_context(PIN_RULE_NO_BORDER_RESIZE_BORDERED)
        ),
        (BindingContext::OnWindow, BindingContext::OnWindow),
        "the strip above an SSD title bar is the window's whether it resizes or not"
    );
}

#[test]
fn a_drawn_border_starts_no_resize() {
    assert!(
        margin_press_starts_resize(PIN_RULE),
        "control: with the option on, a press in the margin drags the edge"
    );
    assert!(
        !margin_press_starts_resize(PIN_RULE_NO_BORDER_RESIZE_BORDERED),
        "with the option off a press on the border resizes nothing, whatever it binds as"
    );
}

#[test]
fn without_resize_on_border_the_strip_above_a_borderless_server_frame_binds_as_canvas() {
    assert_eq!(
        ssd_margin_context(PIN_RULE_NO_BORDER_RESIZE),
        BindingContext::OnCanvas,
        "nothing of the window is drawn above its bar, so the strip binds on-canvas"
    );
}

#[test]
fn binding_context_in_the_phantom_band_is_on_canvas() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (_pin, site, phantom) = pin_then_zoom(&mut f, id);

    let band = pt(phantom.x as f64 + 100.0, phantom.y as f64 + 60.0);
    assert_phantom_band(&mut f, site, phantom, band);

    assert_eq!(
        f.state().pointer_context(band),
        BindingContext::OnCanvas,
        "empty canvas inside the pin's phantom rect must bind as canvas"
    );
}

#[test]
fn binding_context_in_the_phantom_band_is_on_canvas_after_a_resync() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (pin, site, _) = pin_then_zoom(&mut f, id);
    resync_pins(&mut f);
    let phantom = f.state().stage.position_of_i32(&pin).unwrap();

    let band = pt(phantom.x as f64 + 300.0, phantom.y as f64 + 225.0);
    assert_phantom_band(&mut f, site, phantom, band);

    assert_eq!(
        f.state().pointer_context(band),
        BindingContext::OnCanvas,
        "the phantom rect's outer band is empty canvas, not the pinned window"
    );
}

#[test]
fn binding_context_on_a_pinned_window_as_drawn_is_on_window() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (_pin, site, phantom) = pin_then_zoom(&mut f, id);

    let on_pin = to_canvas(&mut f, pt(site.x as f64 + 200.0, site.y as f64 + 150.0));
    assert!(
        !in_rect(phantom, on_pin),
        "precondition: the phantom rect must not cover the pin as drawn, or the \
         canvas walk would answer this by accident"
    );

    assert_eq!(
        f.state().pointer_context(on_pin),
        BindingContext::OnWindow,
        "the pinned window is really drawn here, so bindings apply on-window"
    );
}

#[test]
fn a_click_in_the_phantom_band_focuses_the_window_really_there() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (pin, site, phantom) = pin_then_zoom(&mut f, id);

    map_window(&mut f, id, "under", (400, 300));
    let under = window_by_app_id(&mut f, "under").unwrap();
    f.state().map_window(
        StageWindow::Client(under.clone()),
        canvas_loc(phantom),
        false,
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&pin, serial);
    assert!(is_activated(&pin), "precondition: the pin starts focused");

    let band = pt(phantom.x as f64 + 100.0, phantom.y as f64 + 60.0);
    assert_phantom_band(&mut f, site, phantom, band);

    click(&mut f, &FakeDevice::mouse(), band, BTN_LEFT);
    f.double_roundtrip(id);

    assert!(
        is_activated(&under),
        "the click belongs to the window drawn under the pointer"
    );
    assert!(!is_activated(&pin));
}

#[test]
fn a_click_in_the_phantom_band_focuses_the_window_really_there_after_a_resync() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (pin, site, _) = pin_then_zoom(&mut f, id);
    resync_pins(&mut f);
    let phantom = f.state().stage.position_of_i32(&pin).unwrap();

    map_window(&mut f, id, "under", (400, 300));
    let under = window_by_app_id(&mut f, "under").unwrap();
    f.state().map_window(
        StageWindow::Client(under.clone()),
        canvas_loc(phantom),
        false,
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&pin, serial);
    assert!(is_activated(&pin), "precondition: the pin starts focused");

    let band = pt(phantom.x as f64 + 300.0, phantom.y as f64 + 225.0);
    assert_phantom_band(&mut f, site, phantom, band);

    click(&mut f, &FakeDevice::mouse(), band, BTN_LEFT);
    f.double_roundtrip(id);

    assert!(
        is_activated(&under),
        "the click belongs to the window drawn under the pointer"
    );
    assert!(!is_activated(&pin));
}

#[test]
fn a_click_on_a_pinned_window_as_drawn_targets_it() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (pin, site, phantom) = pin_then_zoom(&mut f, id);

    let on_pin = to_canvas(&mut f, pt(site.x as f64 + 200.0, site.y as f64 + 150.0));
    assert!(
        !in_rect(phantom, on_pin),
        "precondition: the phantom rect must not cover the pin as drawn"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((on_pin.x as i32 - 80, on_pin.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, on_pin),
        "precondition: the canvas window covers the click point"
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&beneath, serial);
    assert!(
        !is_activated(&pin),
        "precondition: the pin starts unfocused, so a focus change is the click's"
    );

    click(&mut f, &FakeDevice::mouse(), on_pin, BTN_LEFT);
    f.double_roundtrip(id);

    assert!(
        is_activated(&pin),
        "the click belongs to the pinned window drawn under the pointer"
    );
    assert!(!is_activated(&beneath));
}

#[test]
fn a_click_in_a_pinned_windows_drawn_border_targets_the_pin() {
    let mut f = Fixture::with_config(config(PIN_RULE_NO_BORDER_RESIZE_BORDERED));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    let margin_screen = pt(site.x as f64 - 4.0, site.y as f64 + 150.0);
    let margin_canvas = to_canvas(&mut f, margin_screen);
    assert!(
        f.state()
            .pointer_focus_under(margin_screen, margin_canvas)
            .is_none(),
        "precondition: the drawn border is chrome, so it yields no client pointer focus"
    );
    assert_eq!(
        f.state().pointer_context(margin_canvas),
        BindingContext::OnWindow,
        "precondition: the border still belongs to the pin"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((margin_canvas.x as i32 - 80, margin_canvas.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, margin_canvas),
        "precondition: the canvas window covers the click point"
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&beneath, serial);
    assert!(
        !is_activated(&pin),
        "precondition: the pin starts unfocused, so a focus change is the click's"
    );

    click(&mut f, &FakeDevice::mouse(), margin_canvas, BTN_LEFT);
    f.double_roundtrip(id);

    assert!(
        is_activated(&pin),
        "a click in the pin's own drawn border belongs to the pin"
    );
    assert!(!is_activated(&beneath));
}

#[test]
fn without_resize_on_border_a_click_beside_a_borderless_pin_reaches_the_window_behind() {
    let mut f = Fixture::with_config(config(PIN_RULE_NO_BORDER_RESIZE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    let margin_screen = pt(site.x as f64 - 4.0, site.y as f64 + 150.0);
    let margin_canvas = to_canvas(&mut f, margin_screen);
    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((margin_canvas.x as i32 - 80, margin_canvas.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, margin_canvas),
        "precondition: the canvas window covers the click point"
    );
    assert_eq!(
        f.state()
            .pointer_focus_under(margin_screen, margin_canvas)
            .map(|(t, _)| t.0),
        Some(server_surface(&beneath)),
        "precondition: the window behind takes pointer focus beside the pin"
    );
    assert_eq!(
        f.state().pointer_context(margin_canvas),
        BindingContext::OnWindow,
        "precondition: the window behind's content binds on-window"
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&pin, serial);
    assert!(is_activated(&pin), "precondition: the pin starts focused");

    click(&mut f, &FakeDevice::mouse(), margin_canvas, BTN_LEFT);
    f.double_roundtrip(id);

    assert!(
        is_activated(&beneath),
        "the click belongs to the window drawn behind the pin"
    );
    assert!(!is_activated(&pin));
}

#[test]
fn a_right_press_on_a_pinned_windows_border_targets_the_pin() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    let margin_screen = pt(site.x as f64 - 4.0, site.y as f64 + 150.0);
    let margin_canvas = to_canvas(&mut f, margin_screen);
    assert!(
        matches!(
            f.state().pinned_decoration_under(margin_screen),
            PinnedChrome::Hit(_, DecorationHit::ResizeBorder(_))
        ),
        "precondition: the probe point must land on the pin's live resize border"
    );
    assert!(
        f.state()
            .config
            .mouse_button_lookup_ctx(
                &ModifiersState::default(),
                BTN_RIGHT,
                BindingContext::OnWindow
            )
            .is_none(),
        "precondition: no default binding claims a bare right press on-window, \
         or this scenario would be exercising that binding instead"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((margin_canvas.x as i32 - 80, margin_canvas.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, margin_canvas),
        "precondition: the canvas window covers the click point"
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&beneath, serial);
    assert!(
        !is_activated(&pin),
        "precondition: the pin starts unfocused, so a focus change is the click's"
    );

    click(&mut f, &FakeDevice::mouse(), margin_canvas, BTN_RIGHT);
    f.double_roundtrip(id);

    assert!(
        is_activated(&pin),
        "a right press on the pin's own border belongs to the pin"
    );
    assert!(!is_activated(&beneath));
}

#[test]
fn alt_left_on_a_pins_title_bar_moves_the_pin_not_the_window_behind() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    give_ssd(&mut f, &pin);
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    let bar = f.state().config.decorations.title_bar_height as f64;
    let bar_screen = pt(site.x as f64 + 200.0, site.y as f64 - bar / 2.0);
    let bar_canvas = to_canvas(&mut f, bar_screen);
    assert!(
        matches!(
            f.state().pinned_decoration_under(bar_screen),
            PinnedChrome::Hit(_, DecorationHit::TitleBar)
        ),
        "precondition: the probe point must land on the pin's title bar"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((bar_canvas.x as i32 - 80, bar_canvas.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, bar_canvas),
        "precondition: the canvas window covers the press point"
    );

    let mouse = FakeDevice::mouse();
    key_press(&mut f, KEY_LEFTALT);
    pointer_to(&mut f, &mouse, bar_canvas);
    press(&mut f, &mouse, BTN_LEFT);
    pointer_to(&mut f, &mouse, bar_canvas + pt(60.0, 40.0));
    release(&mut f, &mouse, BTN_LEFT);
    key_release(&mut f, KEY_LEFTALT);

    assert_ne!(
        f.state().stage.pin_of(&pin).unwrap().screen_pos,
        site,
        "alt+left on the pin's own title bar drags the pin"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&beneath),
        Some(origin),
        "the window drawn behind the pin stays put"
    );
}

#[test]
fn a_click_on_a_pins_subsurface_targets_the_pin() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let pin_surface = map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;
    f.client(id)
        .create_subsurface(&pin_surface, (100, 80), (120, 90));
    f.double_roundtrip(id);

    let child_screen = pt(site.x as f64 + 150.0, site.y as f64 + 120.0);
    let child_canvas = to_canvas(&mut f, child_screen);
    let focus = f
        .state()
        .pointer_focus_under(child_screen, child_canvas)
        .map(|(t, _)| t.0);
    assert!(
        focus
            .as_ref()
            .is_some_and(|s| *s != server_surface(&pin) && get_parent(s).is_some()),
        "precondition: the probe point must land on the pin's subsurface, got {focus:?}"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((child_canvas.x as i32 - 80, child_canvas.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, child_canvas),
        "precondition: the canvas window covers the click point"
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&beneath, serial);
    assert!(
        !is_activated(&pin),
        "precondition: the pin starts unfocused, so a focus change is the click's"
    );

    click(&mut f, &FakeDevice::mouse(), child_canvas, BTN_LEFT);
    f.double_roundtrip(id);

    assert!(
        is_activated(&pin),
        "a click on the pin's subsurface belongs to the pin"
    );
    assert!(!is_activated(&beneath));
}

#[test]
fn a_tap_in_the_phantom_band_does_not_take_the_pinned_window() {
    let mut f = Fixture::with_config(config(PIN_RULE_WITH_TAP));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (pin, site, phantom) = pin_then_zoom(&mut f, id);

    map_window(&mut f, id, "other", (400, 300));
    let other = window_by_app_id(&mut f, "other").unwrap();
    f.state()
        .map_window(StageWindow::Client(other.clone()), (0, 0), false);
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&other, serial);

    let band = pt(phantom.x as f64 + 100.0, phantom.y as f64 + 60.0);
    assert_phantom_band(&mut f, site, phantom, band);
    assert!(
        !in_rect(Point::from((0, 0)), band),
        "precondition: nothing but the phantom rect covers the tap point"
    );

    assert!(
        f.state().touch_state.last_three_finger_tap.is_none(),
        "precondition: no tap has been recorded yet"
    );
    touch_down(&mut f, band, 0);
    touch_up(&mut f, 0);
    f.double_roundtrip(id);

    assert!(
        f.state().touch_state.last_three_finger_tap.is_some(),
        "control: the finger's down/up must have been recognized as a tap"
    );
    assert!(
        is_activated(&other),
        "a tap on empty canvas must not move focus"
    );
    assert!(!is_activated(&pin));
}

#[test]
fn a_tap_on_a_pinned_window_as_drawn_targets_it() {
    let mut f = Fixture::with_config(config(PIN_RULE_WITH_TAP));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (pin, site, phantom) = pin_then_zoom(&mut f, id);

    let on_pin = to_canvas(&mut f, pt(site.x as f64 + 200.0, site.y as f64 + 150.0));
    assert!(
        !in_rect(phantom, on_pin),
        "precondition: the phantom rect must not cover the pin as drawn"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((on_pin.x as i32 - 80, on_pin.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, on_pin),
        "precondition: the canvas window covers the tap point"
    );

    assert!(
        f.state().touch_state.last_three_finger_tap.is_none(),
        "precondition: no tap has been recorded yet"
    );
    touch_down(&mut f, on_pin, 0);
    touch_up(&mut f, 0);
    f.double_roundtrip(id);

    assert!(
        f.state().touch_state.last_three_finger_tap.is_some(),
        "control: the finger's down/up must have been recognized as a tap"
    );
    assert!(
        is_activated(&pin),
        "the tap belongs to the pinned window drawn under the finger"
    );
    assert!(!is_activated(&beneath));
}

#[test]
fn a_tap_on_a_pins_border_targets_the_pin_not_the_window_behind() {
    let mut f = Fixture::with_config(config(PIN_RULE_WITH_TAP));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    let border_screen = pt(site.x as f64 - 4.0, site.y as f64 + 150.0);
    let border_canvas = to_canvas(&mut f, border_screen);
    assert!(
        matches!(
            f.state().pinned_decoration_under(border_screen),
            PinnedChrome::Hit(_, DecorationHit::ResizeBorder(_))
        ),
        "precondition: the probe point must land on the pin's resize border"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((border_canvas.x as i32 - 80, border_canvas.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, border_canvas),
        "precondition: the canvas window covers the tap point"
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&beneath, serial);
    assert!(
        !is_activated(&pin),
        "precondition: the pin starts unfocused, so a focus change is the tap's"
    );

    assert!(
        f.state().touch_state.last_three_finger_tap.is_none(),
        "precondition: no tap has been recorded yet"
    );
    touch_down(&mut f, border_canvas, 0);
    touch_up(&mut f, 0);
    f.double_roundtrip(id);

    assert!(
        f.state().touch_state.last_three_finger_tap.is_some(),
        "control: the finger's down/up must have been recognized as a tap"
    );
    assert!(
        is_activated(&pin),
        "the tap belongs to the pin whose border is under the finger"
    );
    assert!(!is_activated(&beneath));
}

#[test]
fn a_touch_move_from_a_pins_border_moves_the_pin_not_the_window_behind() {
    let mut f = Fixture::with_config(config(PIN_RULE_WITH_TOUCH_MOVE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    let start_screen = pt(site.x as f64 - 4.0, site.y as f64 + 100.0);
    let along_screen = start_screen + pt(0.0, 40.0);
    for probe in [start_screen, along_screen] {
        assert!(
            matches!(
                f.state().pinned_decoration_under(probe),
                PinnedChrome::Hit(_, DecorationHit::ResizeBorder(_))
            ),
            "precondition: {probe:?} must land on the pin's resize border"
        );
    }
    let start = to_canvas(&mut f, start_screen);
    let along = to_canvas(&mut f, along_screen);

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((start.x as i32 - 80, start.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, start) && in_rect(origin, along),
        "precondition: the canvas window covers the whole drag"
    );

    touch_down(&mut f, start, 0);
    touch_motion(&mut f, along, 0);
    touch_motion(&mut f, along + pt(60.0, 0.0), 0);
    touch_up(&mut f, 0);

    assert_ne!(
        f.state().stage.pin_of(&pin).unwrap().screen_pos,
        site,
        "the drag began on the pin's own border, so the pin moves"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&beneath),
        Some(origin),
        "the window drawn behind the pin stays put"
    );
}

#[test]
fn a_touch_move_of_a_pin_follows_the_finger_by_its_exact_screen_travel() {
    let mut f = Fixture::with_config(config(PIN_RULE_WITH_TOUCH_MOVE));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;
    f.state().with_output_state(|os| {
        os.zoom = 2.0;
        os.camera = Point::from((300.0, 200.0));
    });

    let start_screen = pt(site.x as f64 - 4.0, site.y as f64 + 100.0);
    let start = to_canvas(&mut f, start_screen);
    touch_down(&mut f, start, 0);
    let along = to_canvas(&mut f, start_screen + pt(0.0, 40.0));
    let end = to_canvas(&mut f, start_screen + pt(60.0, 40.0));
    touch_motion(&mut f, along, 0);
    touch_motion(&mut f, end, 0);
    touch_up(&mut f, 0);

    assert_eq!(
        f.state().stage.pin_of(&pin).unwrap().screen_pos,
        site + Point::from((60, 0)),
    );
}

fn map_small_pin(f: &mut Fixture, id: ClientId) -> (WlSurface, Point<i32, Logical>) {
    let client_surface = map_window(f, id, "pin", (200, 150));
    let pin = window_by_app_id(f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;
    (client_surface, site)
}

fn window_beneath(
    f: &mut Fixture,
    id: ClientId,
    probe: Point<f64, Logical>,
) -> Point<f64, Logical> {
    let canvas_probe = to_canvas(f, probe);
    map_window(f, id, "beneath", (100, 100));
    let window = window_by_app_id(f, "beneath").unwrap();
    let origin = (
        (canvas_probe.x + 4.0) as i32,
        (canvas_probe.y - 50.0) as i32,
    );
    f.state()
        .map_window(StageWindow::Client(window), origin, false);
    canvas_probe
}

#[test]
fn pinned_content_does_not_fall_through_to_the_window_beneath() {
    let mut f = Fixture::with_config(config(PIN_RULE_SMALL));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (_client_surface, site) = map_small_pin(&mut f, id);

    let probe = pt(site.x as f64 + 96.0, site.y as f64 + 75.0);
    let canvas_probe = window_beneath(&mut f, id, probe);

    assert!(
        matches!(
            f.state().decoration_under(canvas_probe).map(|(_, h)| h),
            Some(DecorationHit::ResizeBorder(xdg_toplevel::ResizeEdge::Left))
        ),
        "test setup bug: the canvas walk must have a wrong answer ready here"
    );

    assert!(
        matches!(
            f.state().pinned_decoration_under(probe),
            PinnedChrome::Covered
        ),
        "the pin's own content owns this point; the walk must stop, not fall through"
    );

    let band = to_canvas(&mut f, pt(site.x as f64 - 4.0, site.y as f64 + 75.0));
    f.state().update_decoration_cursor(band);
    assert!(
        f.state().cursor.decoration_cursor,
        "test setup bug: the pin's own resize band must latch a decoration cursor"
    );

    f.state().update_decoration_cursor(canvas_probe);
    assert!(
        !f.state().cursor.decoration_cursor,
        "no chrome answered, so the decoration-cursor latch must clear"
    );
    assert_eq!(
        f.state().cursor.cursor_status,
        CursorImageStatus::Named(CursorIcon::Default),
        "the pin's content must silence the resize cursor the window beneath would show"
    );
}

#[test]
fn a_popup_over_a_pinned_band_does_not_fall_through_either() {
    let mut f = Fixture::with_config(config(PIN_RULE_SMALL));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (client_surface, site) = map_small_pin(&mut f, id);

    let popup_surface = map_popup(&mut f, id, &client_surface);
    grow_popup(&mut f, id, &popup_surface, (200, 100));

    let probe = pt(site.x as f64 - 4.0, site.y as f64 + 10.0);
    let canvas_probe = window_beneath(&mut f, id, probe);

    assert!(
        matches!(
            f.state().decoration_under(canvas_probe).map(|(_, h)| h),
            Some(DecorationHit::ResizeBorder(xdg_toplevel::ResizeEdge::Left))
        ),
        "test setup bug: the canvas walk must have a wrong answer ready here"
    );

    assert!(
        matches!(
            f.state().pinned_decoration_under(probe),
            PinnedChrome::Covered
        ),
        "the pin's own popup owns this point; the walk must stop, not fall through"
    );

    let band = to_canvas(&mut f, pt(site.x as f64 - 4.0, site.y as f64 + 75.0));
    f.state().update_decoration_cursor(band);
    assert!(
        f.state().cursor.decoration_cursor,
        "test setup bug: the pin's uncovered resize band must latch a decoration cursor"
    );

    f.state().update_decoration_cursor(canvas_probe);
    assert!(
        !f.state().cursor.decoration_cursor,
        "no chrome answered, so the decoration-cursor latch must clear"
    );
    assert_eq!(
        f.state().cursor.cursor_status,
        CursorImageStatus::Named(CursorIcon::Default),
        "the pin's popup must silence the resize cursor the window beneath would show"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn a_swipe_move_from_a_pins_popup_moves_the_pin_not_the_window_behind() {
    let mut f = Fixture::with_config(config(PIN_RULE_SMALL));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (client_surface, site) = map_small_pin(&mut f, id);
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let popup_surface = map_popup(&mut f, id, &client_surface);
    grow_popup(&mut f, id, &popup_surface, (200, 100));

    let probe = pt(site.x as f64 - 50.0, site.y as f64 - 20.0);
    let canvas_probe = to_canvas(&mut f, probe);

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((canvas_probe.x as i32 - 80, canvas_probe.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        in_rect(origin, canvas_probe),
        "precondition: the canvas window covers the swipe point"
    );
    let focus = f
        .state()
        .pointer_focus_under(probe, canvas_probe)
        .map(|(t, _)| t.0);
    assert!(
        focus
            .as_ref()
            .is_some_and(|s| *s != server_surface(&pin) && get_parent(s).is_none()),
        "precondition: the probe point must land on the pin's popup, got {focus:?}"
    );

    assert!(
        f.state().try_start_gesture_move(canvas_probe, false),
        "the swipe found something to drag"
    );
    motion(&mut f, canvas_probe + pt(50.0, 30.0));
    end_grab(&mut f);

    assert_ne!(
        f.state().stage.pin_of(&pin).unwrap().screen_pos,
        site,
        "the swipe started on the pin's own popup, so the pin moves"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&beneath),
        Some(origin),
        "the window drawn behind the popup stays put"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn alt_left_on_a_pins_drawn_border_over_a_lower_pins_bar_moves_the_upper_pin() {
    let mut f = Fixture::with_config(config(
        r#"
[mouse]
resize_on_border = false

[[window_rules]]
app_id = "lower"
pinned_to_screen = true
size = [400, 300]

[[window_rules]]
app_id = "upper"
pinned_to_screen = true
size = [416, 316]
border_width = 8
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "lower", (400, 300));
    let lower = window_by_app_id(&mut f, "lower").unwrap();
    give_ssd(&mut f, &lower);

    let bar = f.state().config.decorations.title_bar_height;
    let lower_site = f.state().stage.pin_of(&lower).unwrap().clone();
    let probe = pt(
        lower_site.screen_pos.x as f64 + 100.0,
        (lower_site.screen_pos.y - bar) as f64 + 4.0,
    );
    assert!(
        matches!(
            f.state().pinned_decoration_under(probe),
            PinnedChrome::Hit(ref w, DecorationHit::TitleBar) if *w == lower
        ),
        "precondition: the lower pin's title bar must lie under the probe point"
    );

    map_window(&mut f, id, "upper", (400, 300));
    let upper = window_by_app_id(&mut f, "upper").unwrap();
    let upper_site = PinnedSite {
        output: lower_site.output.clone(),
        screen_pos: lower_site.screen_pos - Point::from((0, bar + 300)),
    };
    f.state().stage.set_pin(&upper, upper_site.clone());

    let canvas_probe = to_canvas(&mut f, probe);
    assert!(
        matches!(
            f.state().pinned_decoration_under(probe),
            PinnedChrome::Hit(ref w, DecorationHit::Border(None)) if *w == upper
        ),
        "precondition: the upper pin's drawn border must cover the probe point"
    );

    let mouse = FakeDevice::mouse();
    key_press(&mut f, KEY_LEFTALT);
    pointer_to(&mut f, &mouse, canvas_probe);
    press(&mut f, &mouse, BTN_LEFT);
    pointer_to(&mut f, &mouse, canvas_probe + pt(60.0, -40.0));
    release(&mut f, &mouse, BTN_LEFT);
    key_release(&mut f, KEY_LEFTALT);

    assert_ne!(
        f.state().stage.pin_of(&upper).unwrap().screen_pos,
        upper_site.screen_pos,
        "the border is the upper pin's, so the drag moves it"
    );
    assert_eq!(
        f.state().stage.pin_of(&lower).unwrap().screen_pos,
        lower_site.screen_pos,
        "the lower pin stays put"
    );
}

#[test]
fn without_resize_on_border_alt_left_beside_a_borderless_pin_drags_the_lower_pin_drawn_there() {
    let mut f = Fixture::with_config(config(
        r#"
[mouse]
resize_on_border = false

[[window_rules]]
app_id = "lower"
pinned_to_screen = true
size = [400, 300]

[[window_rules]]
app_id = "upper"
pinned_to_screen = true
size = [400, 300]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "lower", (400, 300));
    let lower = window_by_app_id(&mut f, "lower").unwrap();
    give_ssd(&mut f, &lower);
    map_window(&mut f, id, "upper", (400, 300));
    let upper = window_by_app_id(&mut f, "upper").unwrap();

    let bar = f.state().config.decorations.title_bar_height;
    let lower_site = f.state().stage.pin_of(&lower).unwrap().clone();
    let upper_site = PinnedSite {
        output: lower_site.output.clone(),
        screen_pos: lower_site.screen_pos - Point::from((0, bar + 300)),
    };
    f.state().stage.set_pin(&upper, upper_site.clone());

    let probe = pt(
        lower_site.screen_pos.x as f64 + 100.0,
        (lower_site.screen_pos.y - bar) as f64 + 4.0,
    );
    let canvas_probe = to_canvas(&mut f, probe);
    assert!(
        matches!(
            f.state().pinned_decoration_under(probe),
            PinnedChrome::Hit(ref w, DecorationHit::TitleBar) if *w == lower
        ),
        "precondition: the lower pin's title bar must be what is drawn here"
    );
    assert_eq!(
        f.state().pinned_resize_margin_under(probe),
        None,
        "precondition: nothing of the upper pin covers the probe point"
    );

    let mouse = FakeDevice::mouse();
    key_press(&mut f, KEY_LEFTALT);
    pointer_to(&mut f, &mouse, canvas_probe);
    press(&mut f, &mouse, BTN_LEFT);
    pointer_to(&mut f, &mouse, canvas_probe + pt(60.0, -40.0));
    release(&mut f, &mouse, BTN_LEFT);
    key_release(&mut f, KEY_LEFTALT);

    assert_ne!(
        f.state().stage.pin_of(&lower).unwrap().screen_pos,
        lower_site.screen_pos,
        "the bar is the lower pin's, so the drag moves it"
    );
    assert_eq!(
        f.state().stage.pin_of(&upper).unwrap().screen_pos,
        upper_site.screen_pos,
        "the upper pin stays put"
    );
}

#[test]
fn chrome_beside_every_pin_still_answers_from_the_canvas() {
    let mut f = Fixture::with_config(config(PIN_RULE_SMALL));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (_client_surface, _site) = map_small_pin(&mut f, id);

    map_window(&mut f, id, "canvas", (400, 300));
    let window = window_by_app_id(&mut f, "canvas").unwrap();
    let origin = Point::from((5000, 5000));
    f.state()
        .map_window(StageWindow::Client(window), canvas_loc(origin), false);

    let probe = pt(origin.x as f64 - 4.0, origin.y as f64 + 150.0);

    f.state().update_decoration_cursor(probe);
    assert!(
        f.state().cursor.decoration_cursor,
        "a pin elsewhere on the output must not swallow chrome the canvas walk owns"
    );
    assert_eq!(
        f.state().cursor.cursor_status,
        CursorImageStatus::Named(CursorIcon::WResize),
        "the canvas window's own resize cursor must still show"
    );
}

#[test]
fn a_tap_on_a_pinned_resize_band_does_not_move_the_window_beneath() {
    let mut f = Fixture::with_config(config(PIN_RULE_SMALL));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (_client_surface, site) = map_small_pin(&mut f, id);

    let probe = pt(site.x as f64 - 4.0, site.y as f64 + 75.0);
    let canvas_probe = to_canvas(&mut f, probe);

    map_window(&mut f, id, "beneath", (100, 100));
    let window = window_by_app_id(&mut f, "beneath").unwrap();
    give_ssd(&mut f, &window);
    let origin = (
        (canvas_probe.x - 50.0) as i32,
        (canvas_probe.y + 12.0) as i32,
    );
    f.state()
        .map_window(StageWindow::Client(window.clone()), origin, false);

    assert!(
        matches!(
            f.state().decoration_under(canvas_probe).map(|(_, h)| h),
            Some(DecorationHit::TitleBar)
        ),
        "test setup bug: the canvas walk must have a drag-start answer ready here"
    );

    let before = f.state().stage.position_of_i32(&window).unwrap();

    touch_down(&mut f, canvas_probe, 0);
    touch_motion(&mut f, pt(canvas_probe.x + 40.0, canvas_probe.y + 40.0), 0);

    assert_eq!(
        f.state().stage.position_of_i32(&window).unwrap(),
        before,
        "the pin's resize band must not start a touch move on the window beneath"
    );

    touch_up(&mut f, 0);
}

#[test]
fn pinned_bar_right_pad_strip_is_chrome() {
    let mut f = Fixture::with_config(config(PIN_RULE_SMALL));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let (_client_surface, site) = map_small_pin(&mut f, id);
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    give_ssd(&mut f, &pin);

    let strip = pt(site.x as f64 + 200.0 - 4.0, site.y as f64 - 13.0);

    assert!(
        matches!(
            f.state().pinned_decoration_under(strip),
            PinnedChrome::Hit(_, DecorationHit::TitleBar)
        ),
        "the right-pad strip of a pinned SSD window's bar is chrome, not a hole"
    );
}

#[test]
fn a_pins_resize_margin_does_not_punch_through_a_fullscreen_window() {
    let mut f = Fixture::with_config(config(PIN_RULE));
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    let fs_surface = map_window(&mut f, id, "fs", (400, 300));
    let fs = window_by_app_id(&mut f, "fs").unwrap();
    f.state().enter_fullscreen(&fs, Some(output));
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &fs_surface);

    let content_screen = pt(site.x as f64 + 200.0, site.y as f64 + 150.0);
    let content_canvas = to_canvas(&mut f, content_screen);
    assert_eq!(
        f.state()
            .pointer_focus_under(content_screen, content_canvas)
            .map(|(t, _)| t.0),
        Some(server_surface(&fs)),
        "precondition: the fullscreen window's surface must cover the pin, \
         or this scenario proves nothing"
    );

    let margin_screen = pt(site.x as f64 - 4.0, site.y as f64 + 150.0);
    let margin_canvas = to_canvas(&mut f, margin_screen);
    assert_eq!(
        f.state()
            .pointer_focus_under(margin_screen, margin_canvas)
            .map(|(t, _)| t.0),
        Some(server_surface(&fs)),
        "a pin's resize margin must not punch a hole through a fullscreen \
         window covering it"
    );
}
