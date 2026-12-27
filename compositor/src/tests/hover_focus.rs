use asciiwm::config::{Action, Direction};
use asciiwm::stage::PinnedSite;
use smithay::desktop::Window;
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Size};
use smithay::wayland::compositor::get_parent;

use crate::decorations::DecorationHit;
use crate::input::PinnedChrome;
use crate::state::{FocusIntent, FocusTarget, StageWindow};

use super::client::ClientId;
use super::input_backend::{
    FakeDevice, key_press, key_release, pointer_to, touch_down, touch_down_screen_at, touch_motion,
    touch_motion_screen_at, touch_up, trackpad_scroll, wheel_notch_down,
};
use super::{
    Fixture, MAX_TICKS, PositionOfI32, TICK, adopt_last_configure, canvas_loc, config, give_ssd,
    is_activated, keyboard_focus, map_window, server_surface, settle, to_canvas, window_by_app_id,
};

const KEY_LEFTMETA: u32 = 125;

fn place(f: &mut Fixture, window: &Window, pos: (i32, i32)) {
    f.state()
        .map_window(StageWindow::Client(window.clone()), pos, false);
}

fn window_center(f: &mut Fixture, window: &Window) -> Point<f64, Logical> {
    let pos = f.state().stage.position_of_i32(window).unwrap();
    let size = window.geometry().size;
    Point::from((
        pos.x as f64 + size.w as f64 / 2.0,
        pos.y as f64 + size.h as f64 / 2.0,
    ))
}

#[test]
fn hover_flips_activated_hint_on_the_wire() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 0));
    let b_surface = map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (2000, 0));

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.double_roundtrip(id);
    assert!(is_activated(&a));
    f.client(id).window(&a_surface).format_recent_configures();
    f.client(id).window(&b_surface).format_recent_configures();

    let b_center = window_center(&mut f, &b);
    f.state().warp_pointer(b_center);
    f.state().maybe_hover_focus(b_center);
    f.double_roundtrip(id);

    assert!(is_activated(&b));
    assert!(!is_activated(&a));

    let b_configures = f.client(id).window(&b_surface).format_recent_configures();
    assert!(
        b_configures.contains("Activated"),
        "hover must flush an Activated configure to the newly-focused window, got:\n{b_configures}"
    );
    let a_configures = f.client(id).window(&a_surface).format_recent_configures();
    assert!(
        !a_configures.is_empty() && !a_configures.contains("Activated"),
        "hover must flush a deactivate configure to the window it took focus from, got:\n{a_configures}"
    );
}

#[test]
fn hover_focus_does_not_raise_the_window() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 0));
    map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (2000, 0));

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    let before: Vec<StageWindow> = f.state().stage.windows().cloned().collect();
    assert_eq!(
        before.last(),
        Some(&StageWindow::Client(a.clone())),
        "the click raises a to the top"
    );

    let b_center = window_center(&mut f, &b);
    f.state().warp_pointer(b_center);
    f.state().maybe_hover_focus(b_center);

    assert!(
        is_activated(&b),
        "hover reaches b despite it sitting below a"
    );
    let after: Vec<StageWindow> = f.state().stage.windows().cloned().collect();
    assert_eq!(before, after, "hover-focus must not reorder the z-order");
}

#[test]
fn hover_is_a_no_op_with_focus_follows_mouse_off() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 0));
    let b_surface = map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (2000, 0));

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.double_roundtrip(id);
    f.client(id).window(&b_surface).format_recent_configures();

    let b_center = window_center(&mut f, &b);
    f.state().warp_pointer(b_center);
    f.state().maybe_hover_focus(b_center);
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&a)));
    assert!(!is_activated(&b));
    let b_configures = f.client(id).window(&b_surface).format_recent_configures();
    assert!(
        b_configures.is_empty(),
        "focus_follows_mouse=false must leave the hovered window untouched, got:\n{b_configures}"
    );
}

#[test]
fn hover_over_widget_does_not_steal_activation() {
    let mut f = Fixture::with_config(config(
        r#"
focus_follows_mouse = true

[[window_rules]]
app_id = "widget"
widget = true
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    place(&mut f, &normal, (0, 0));
    map_window(&mut f, id, "widget", (200, 100));
    let widget = window_by_app_id(&mut f, "widget").unwrap();
    place(&mut f, &widget, (2000, 0));
    assert!(is_activated(&normal));

    let widget_center = window_center(&mut f, &widget);
    f.state().warp_pointer(widget_center);
    f.state().maybe_hover_focus(widget_center);

    assert!(is_activated(&normal));
    assert!(!is_activated(&widget));
}

#[test]
fn hover_on_an_ssd_title_bar_focuses_its_window() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 0));
    map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (2000, 0));
    give_ssd(&mut f, &b);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    assert!(is_activated(&a));

    let bar = Point::from((2010.0, -10.0));
    f.state().warp_pointer(bar);
    f.state().maybe_hover_focus(bar);

    assert!(
        is_activated(&b),
        "hovering the SSD title bar must focus its window"
    );
}

#[test]
fn hover_on_an_ssd_close_button_focuses_its_window() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 0));
    map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (2000, 0));
    give_ssd(&mut f, &b);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    assert!(is_activated(&a));

    let close = Point::from((2000.0 + 400.0 - 20.0, -12.0));
    f.state().warp_pointer(close);
    f.state().maybe_hover_focus(close);

    assert!(
        is_activated(&b),
        "hovering the close button must still focus the window, not swallow the hover"
    );
}

#[test]
fn hover_on_the_csd_resize_margin_over_empty_canvas_does_not_focus() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 0));
    let b_surface = map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (2000, 0));

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&b, serial);
    f.double_roundtrip(id);
    assert!(is_activated(&b));
    f.client(id).window(&b_surface).format_recent_configures();

    let margin = Point::from((-4.0, 150.0));
    f.state().warp_pointer(margin);
    f.state().maybe_hover_focus(margin);
    f.double_roundtrip(id);

    assert!(
        is_activated(&b),
        "hovering a's resize margin over empty canvas must not steal focus"
    );
    let configures = f.client(id).window(&b_surface).format_recent_configures();
    assert!(
        configures.is_empty(),
        "hovering the resize margin over empty canvas must not touch focus, got:\n{configures}"
    );
}

#[test]
fn hover_on_a_resize_margin_overhanging_another_window_focuses_that_window() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (0, 0));
    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (400, 0));

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    assert!(is_activated(&a));

    let overhang = Point::from((396.0, 150.0));
    f.state().warp_pointer(overhang);
    f.state().maybe_hover_focus(overhang);

    assert!(
        is_activated(&b),
        "the margin over a neighbour's frame is the neighbour's"
    );
    assert!(!is_activated(&a));
}

#[test]
fn hover_on_a_higher_windows_title_bar_over_a_lower_windows_content_focuses_the_higher_window() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (0, 0));
    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 25));
    give_ssd(&mut f, &a);

    let serial = SERIAL_COUNTER.next_serial();
    f.state()
        .set_window_focus(Some(FocusTarget(server_surface(&b))), serial);
    f.state()
        .set_activated_exclusive(&StageWindow::Client(b.clone()));
    assert!(is_activated(&b));

    let bar = Point::from((100.0, 10.0));
    f.state().warp_pointer(bar);
    f.state().maybe_hover_focus(bar);

    assert!(
        is_activated(&a),
        "a point on the topmost window's title bar must resolve to it, not the content beneath"
    );
    assert!(!is_activated(&b));
}

#[test]
fn hover_on_a_pinned_windows_phantom_rect_focuses_the_window_really_there() {
    let mut f = Fixture::with_config(config(
        r#"
focus_follows_mouse = true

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

    map_window(&mut f, id, "under", (400, 300));
    let under = window_by_app_id(&mut f, "under").unwrap();
    f.state()
        .map_window(StageWindow::Client(under.clone()), canvas_loc(site), false);
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&pin, serial);
    assert!(is_activated(&pin));

    f.state().with_output_state(|os| os.zoom = 2.0);

    let point = Point::from((site.x as f64 + 350.0, site.y as f64 + 250.0));
    f.state().warp_pointer(point);
    f.state().maybe_hover_focus(point);

    assert!(
        is_activated(&under),
        "hovering the pin's phantom rect must reach the window really drawn there"
    );
    assert!(!is_activated(&pin));
}

#[test]
fn hover_on_a_pinned_windows_title_bar_focuses_the_pin_not_the_window_beneath() {
    let mut f = Fixture::with_config(config(
        r#"
focus_follows_mouse = true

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
    give_ssd(&mut f, &pin);
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;

    let bar = f.state().config.decorations.title_bar_height as f64;
    let screen = Point::from((site.x as f64 + 200.0, site.y as f64 - bar / 2.0));
    let canvas = to_canvas(&mut f, screen);
    assert!(
        matches!(
            f.state().pinned_decoration_under(screen),
            PinnedChrome::Hit(_, DecorationHit::TitleBar)
        ),
        "precondition: the probe point must land on the pin's title bar"
    );
    assert!(
        f.state().pointer_focus_under(screen, canvas).is_none(),
        "precondition: chrome yields no client pointer focus"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    let origin = Point::from((canvas.x as i32 - 80, canvas.y as i32 - 70));
    f.state().map_window(
        StageWindow::Client(beneath.clone()),
        canvas_loc(origin),
        false,
    );
    assert!(
        canvas.x >= origin.x as f64
            && canvas.x < origin.x as f64 + 400.0
            && canvas.y >= origin.y as f64
            && canvas.y < origin.y as f64 + 300.0,
        "precondition: the canvas window must cover the hover point"
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&beneath, serial);
    assert!(
        !is_activated(&pin),
        "precondition: the pin starts unfocused"
    );

    f.state().warp_pointer(canvas);
    f.state().maybe_hover_focus(canvas);

    assert!(
        is_activated(&pin),
        "hovering the pin's title bar must focus the pin drawn under the pointer"
    );
    assert!(!is_activated(&beneath));
}

#[test]
fn hover_on_a_pins_resize_band_over_a_lower_pin_focuses_the_lower_pin() {
    let mut f = Fixture::with_config(config(
        r#"
focus_follows_mouse = true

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
    map_window(&mut f, id, "upper", (400, 300));
    let upper = window_by_app_id(&mut f, "upper").unwrap();

    let lower_site = f.state().stage.pin_of(&lower).unwrap().clone();
    let upper_site = PinnedSite {
        output: lower_site.output.clone(),
        screen_pos: lower_site.screen_pos + Point::from((200, 0)),
    };
    f.state().stage.set_pin(&upper, upper_site.clone());

    let screen = Point::from((
        upper_site.screen_pos.x as f64 - 4.0,
        upper_site.screen_pos.y as f64 + 150.0,
    ));
    let canvas = to_canvas(&mut f, screen);
    assert!(
        matches!(
            f.state().pinned_decoration_under(screen),
            PinnedChrome::Hit(ref w, DecorationHit::ResizeBorder(_)) if *w == upper
        ),
        "precondition: the probe point must land on the upper pin's resize band"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    place(
        &mut f,
        &beneath,
        (canvas.x as i32 - 80, canvas.y as i32 - 70),
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&beneath, serial);
    assert!(
        !is_activated(&lower),
        "precondition: the lower pin starts unfocused"
    );

    f.state().warp_pointer(canvas);
    f.state().maybe_hover_focus(canvas);

    assert!(
        is_activated(&lower),
        "the lower pin is what is drawn under the upper pin's invisible band"
    );
    assert!(!is_activated(&beneath));
    assert!(!is_activated(&upper));
}

#[test]
fn hover_on_a_pins_subsurface_focuses_the_pin() {
    let mut f = Fixture::with_config(config(
        r#"
focus_follows_mouse = true

[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let pin_surface = map_window(&mut f, id, "pin", (400, 300));
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&pin).unwrap().screen_pos;
    f.client(id)
        .create_subsurface(&pin_surface, (100, 80), (120, 90));
    f.double_roundtrip(id);

    let screen = Point::from((site.x as f64 + 150.0, site.y as f64 + 120.0));
    let canvas = to_canvas(&mut f, screen);
    let focus = f
        .state()
        .pointer_focus_under(screen, canvas)
        .map(|(t, _)| t.0);
    assert!(
        focus
            .as_ref()
            .is_some_and(|s| *s != server_surface(&pin) && get_parent(s).is_some()),
        "precondition: the probe point must land on the pin's subsurface, got {focus:?}"
    );

    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    place(
        &mut f,
        &beneath,
        (canvas.x as i32 - 80, canvas.y as i32 - 70),
    );
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&beneath, serial);
    assert!(
        !is_activated(&pin),
        "precondition: the pin starts unfocused"
    );

    f.state().warp_pointer(canvas);
    f.state().maybe_hover_focus(canvas);

    assert!(
        is_activated(&pin),
        "hovering the pin's subsurface must focus the pin"
    );
    assert!(!is_activated(&beneath));
}

#[test]
fn hover_outside_window_edges_yields_no_pointer_motion() {
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let _surface = map_window(&mut f, id, "w", (400, 300));
    let w = window_by_app_id(&mut f, "w").unwrap();
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });
    place(&mut f, &w, (500, 400));

    let mouse = super::input_backend::FakeDevice::mouse();
    f.client(id).state.pointer_positions.clear();

    let top_outside = Point::from((700.0, 396.0));
    let left_outside = Point::from((496.0, 550.0));
    let right_outside = Point::from((904.0, 550.0));
    let bottom_outside = Point::from((700.0, 704.0));

    for (name, pt) in [
        ("top", top_outside),
        ("left", left_outside),
        ("right", right_outside),
        ("bottom", bottom_outside),
    ] {
        assert!(
            f.state().pointer_focus_under(pt, pt).is_none(),
            "{name} margin must yield no pointer focus"
        );

        super::input_backend::pointer_to(&mut f, &mouse, pt);
        f.double_roundtrip(id);

        assert!(
            f.client(id).state.pointer_positions.is_empty(),
            "{name} margin must deliver no pointer motion to the client, but got: {:?}",
            f.client(id).state.pointer_positions
        );
        assert!(
            f.state()
                .seat
                .get_pointer()
                .unwrap()
                .current_focus()
                .is_none(),
            "{name} margin must leave current pointer focus None"
        );
    }

    let inside = Point::from((700.0, 550.0));
    super::input_backend::pointer_to(&mut f, &mouse, inside);
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).state.pointer_positions.last(),
        Some(&(200.0, 150.0)),
        "pointer inside the window must deliver local coordinates to the client"
    );
    assert_eq!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .current_focus()
            .as_ref()
            .map(|t| &t.0),
        Some(&server_surface(&w)),
    );

    super::input_backend::pointer_to(&mut f, &mouse, left_outside);
    f.double_roundtrip(id);

    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .current_focus()
            .is_none(),
        "moving outside must drop pointer focus"
    );
}

#[test]
fn hover_on_ssd_chrome_yields_no_pointer_motion_to_client() {
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let _surface = map_window(&mut f, id, "w", (400, 300));
    let w = window_by_app_id(&mut f, "w").unwrap();
    give_ssd(&mut f, &w);
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });
    place(&mut f, &w, (500, 400));

    let mouse = super::input_backend::FakeDevice::mouse();
    f.client(id).state.pointer_positions.clear();

    let bar_pt = Point::from((700.0, 385.0));
    let margin_above_bar = Point::from((700.0, 370.0));

    for (name, pt) in [
        ("title bar", bar_pt),
        ("margin above bar", margin_above_bar),
    ] {
        assert!(
            f.state().pointer_focus_under(pt, pt).is_none(),
            "{name} must yield no pointer focus"
        );

        super::input_backend::pointer_to(&mut f, &mouse, pt);
        f.double_roundtrip(id);

        assert!(
            f.client(id).state.pointer_positions.is_empty(),
            "{name} must deliver no pointer motion to the client, but got: {:?}",
            f.client(id).state.pointer_positions
        );
    }
}

fn origin_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
    });
}

fn pan_viewport(f: &mut Fixture, delta: Point<f64, Logical>) {
    let applied = f.state().drift_pan(delta, 0);
    let pos = f.state().seat.get_pointer().unwrap().current_location();
    f.state().warp_pointer(pos + applied);
}

#[test]
fn a_trackpad_pan_under_a_resting_cursor_moves_sloppy_focus() {
    let mut f = Fixture::with_config(config(
        r#"
focus_follows_mouse = true

[navigation]
trackpad_speed = 100.0
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 2300));
    let b_surface = map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (0, 3800));
    origin_view(&mut f);

    let trackpad = FakeDevice::touchpad();
    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((200.0, 950.0)));
    f.double_roundtrip(id);
    assert!(
        !is_activated(&a),
        "test setup bug: neither window is under the resting cursor yet"
    );

    trackpad_scroll(&mut f, &trackpad);
    f.double_roundtrip(id);
    assert!(
        is_activated(&a),
        "test setup bug: the first notch puts a under the resting cursor, so a takes focus"
    );
    f.client(id).window(&b_surface).format_recent_configures();

    trackpad_scroll(&mut f, &trackpad);
    f.double_roundtrip(id);

    assert!(
        is_activated(&b) && !is_activated(&a),
        "a viewport move must carry sloppy focus onto the window now under the \
         cursor, got a={} b={}",
        is_activated(&a),
        is_activated(&b)
    );
    let b_configures = f.client(id).window(&b_surface).format_recent_configures();
    assert!(
        b_configures.contains("Activated"),
        "the pan must flush an Activated configure to the window it focused, got:\n{b_configures}"
    );
}

#[test]
fn a_viewport_move_alone_leaves_focus_alone_with_sloppy_focus_off() {
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 0));
    map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (0, 1500));
    origin_view(&mut f);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.double_roundtrip(id);
    assert!(is_activated(&a));

    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((200.0, 150.0)));
    f.double_roundtrip(id);
    pan_viewport(&mut f, Point::from((0.0, 1500.0)));
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&a)),
        "focus_follows_mouse=false must leave the keyboard on the clicked window"
    );
    assert!(!is_activated(&b));
}

#[test]
fn a_pan_that_keeps_the_same_window_under_the_cursor_sends_no_focus_change() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 0));
    map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (2000, 0));
    origin_view(&mut f);

    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((200.0, 150.0)));
    f.double_roundtrip(id);
    assert!(is_activated(&a));
    f.client(id).window(&a_surface).format_recent_configures();

    pan_viewport(&mut f, Point::from((0.0, 40.0)));
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&a)));
    assert!(!is_activated(&b));
    let configures = f.client(id).window(&a_surface).format_recent_configures();
    assert!(
        configures.is_empty(),
        "a pan that leaves focus where it was must not re-activate anything, got:\n{configures}"
    );
}

#[test]
fn a_pan_onto_a_suspended_window_moves_sloppy_focus_onto_it() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 0));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (0, 1500), Size::from((400, 300)), "s", "S");

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.double_roundtrip(id);
    assert!(is_activated(&a));

    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((200.0, 150.0)));
    f.double_roundtrip(id);
    pan_viewport(&mut f, Point::from((0.0, 1500.0)));
    f.double_roundtrip(id);

    let intent = f.state().window_focus.clone();
    assert!(
        matches!(intent, Some(FocusIntent::Suspended(s)) if s == sid),
        "a pan onto a stand-in must set the Suspended focus intent, got: {intent:?}"
    );
    assert!(
        !is_activated(&a),
        "the window the pan carried away must lose the Activated hint"
    );

    f.state().dismiss_suspended(sid);
}

fn park_for_navigation(f: &mut Fixture, id: ClientId) -> (Window, Window) {
    map_window(f, id, "a", (400, 300));
    let a = window_by_app_id(f, "a").unwrap();
    place(f, &a, (0, 600));
    map_window(f, id, "b", (400, 300));
    let b = window_by_app_id(f, "b").unwrap();
    place(f, &b, (4000, 600));
    origin_view(f);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(f), Some(server_surface(&a)));

    pointer_to(f, &FakeDevice::mouse(), Point::from((100.0, 150.0)));
    f.double_roundtrip(id);
    (a, b)
}

fn place_decoy_under_the_parked_cursor(f: &mut Fixture, id: ClientId) -> Window {
    map_window(f, id, "decoy", (400, 300));
    let decoy = window_by_app_id(f, "decoy").unwrap();
    place(f, &decoy, (3200, 250));
    origin_view(f);
    decoy
}

#[test]
fn an_activation_that_panned_keeps_the_keyboard_under_a_resting_cursor() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (_a, b) = park_for_navigation(&mut f, id);
    let decoy = place_decoy_under_the_parked_cursor(&mut f, id);

    f.state().activate_window_output_local(&b);
    settle(&mut f);
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&b)));

    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&b)),
        "a navigation's own camera move must not hand its keyboard to the window \
         it slid under the resting cursor"
    );
    assert!(is_activated(&b) && !is_activated(&decoy));
}

#[test]
fn a_pan_after_a_navigation_hands_the_keyboard_to_the_cursor() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (_a, b) = park_for_navigation(&mut f, id);
    let decoy = place_decoy_under_the_parked_cursor(&mut f, id);

    f.state().activate_window_output_local(&b);
    settle(&mut f);
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&b)));

    pan_viewport(&mut f, Point::from((50.0, 0.0)));
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&decoy)),
        "once the user pans, the viewport is theirs again and sloppy focus owes \
         the keyboard to whatever rests under the cursor"
    );
    assert!(is_activated(&decoy) && !is_activated(&b));
}

#[test]
fn a_centering_navigation_to_a_stand_in_keeps_the_focus_intent() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 600));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (4000, 600), Size::from((400, 300)), "s", "S");
    let decoy = place_decoy_under_the_parked_cursor(&mut f, id);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.double_roundtrip(id);
    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((100.0, 150.0)));
    f.double_roundtrip(id);

    f.state().center_on_suspended(sid, true);
    settle(&mut f);
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    let intent = f.state().window_focus.clone();
    assert!(
        matches!(intent, Some(FocusIntent::Suspended(s)) if s == sid),
        "a pan to a stand-in must keep its focus intent out of the window it slid \
         under the cursor, got: {intent:?}"
    );
    assert!(!is_activated(&decoy));

    f.state().dismiss_suspended(sid);
}

fn step_onto_a_clipped_window_past_a_decoy(f: &mut Fixture, id: ClientId) -> (Window, Window) {
    let gap = f.state().config.snap_gap as i32;
    map_window(f, id, "a", (300, 200));
    let a = window_by_app_id(f, "a").unwrap();
    place(f, &a, (1700 - gap - 300, 800));
    map_window(f, id, "b", (400, 200));
    let b = window_by_app_id(f, "b").unwrap();
    place(f, &b, (1700, 800));
    map_window(f, id, "decoy", (300, 240));
    let decoy = window_by_app_id(f, "decoy").unwrap();
    place(f, &decoy, (200, -200));
    origin_view(f);
    f.state()
        .with_output_state(|os| os.zoom_animation_anchor = None);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.double_roundtrip(id);
    pointer_to(f, &FakeDevice::mouse(), Point::from((100.0, 20.0)));
    f.double_roundtrip(id);
    pan_viewport(f, Point::from((0.0, -40.0)));
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(f), Some(server_surface(&a)));

    f.state()
        .execute_action(&Action::FocusNearest(Direction::Right));
    assert_eq!(
        f.state().focused_window(),
        Some(b.clone()),
        "test setup bug: the step must pick b, not the decoy"
    );
    settle(f);
    f.double_roundtrip(id);
    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    assert!(
        Rectangle::new(Point::from((200.0, -200.0)), Size::from((300.0, 240.0))).contains(cursor),
        "test setup bug: the step's pan must leave the cursor on the decoy, got {cursor:?}"
    );
    (b, decoy)
}

#[test]
fn a_focus_nearest_step_that_panned_keeps_the_keyboard_under_a_resting_cursor() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (b, decoy) = step_onto_a_clipped_window_past_a_decoy(&mut f, id);

    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&b)),
        "a focus-nearest step's own pan must not hand its keyboard to the window \
         it slid under the resting cursor"
    );
    assert!(is_activated(&b) && !is_activated(&decoy));
}

#[test]
fn a_pan_after_a_focus_nearest_step_hands_the_keyboard_to_the_cursor() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (b, decoy) = step_onto_a_clipped_window_past_a_decoy(&mut f, id);

    pan_viewport(&mut f, Point::from((50.0, 0.0)));
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&decoy)));
    assert!(is_activated(&decoy) && !is_activated(&b));
}

#[test]
fn a_wheel_zoom_after_a_navigation_hands_the_keyboard_to_the_cursor() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (_a, b) = park_for_navigation(&mut f, id);
    let decoy = place_decoy_under_the_parked_cursor(&mut f, id);

    f.state().activate_window_output_local(&b);
    settle(&mut f);
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&b)));

    key_press(&mut f, KEY_LEFTMETA);
    wheel_notch_down(&mut f, &FakeDevice::mouse());
    key_release(&mut f, KEY_LEFTMETA);
    assert!(
        f.state().zoom_target().is_some_and(|z| z < 1.0),
        "test setup bug: mod+wheel must arm a zoom-out"
    );
    settle(&mut f);
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&decoy)));
    assert!(is_activated(&decoy) && !is_activated(&b));
}

#[test]
fn a_touch_pinch_after_a_navigation_keeps_the_keyboard_on_its_window() {
    let mut f = Fixture::with_config(config(
        r#"
focus_follows_mouse = true

[touch.on-canvas]
"2-finger-swipe" = "none"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (_a, b) = park_for_navigation(&mut f, id);
    let decoy = place_decoy_under_the_parked_cursor(&mut f, id);

    f.state().activate_window_output_local(&b);
    settle(&mut f);
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&b)));

    touch_down(&mut f, Point::from((3540.0, 1110.0)), 0);
    touch_down(&mut f, Point::from((4140.0, 1110.0)), 1);
    for step in 1..=3 {
        let inset = 60.0 * f64::from(step);
        touch_motion(&mut f, Point::from((3540.0 + inset, 1110.0)), 0);
        touch_motion(&mut f, Point::from((4140.0 - inset, 1110.0)), 1);
    }
    touch_up(&mut f, 0);
    touch_up(&mut f, 1);
    assert!(
        f.state().zoom() < 1.0,
        "test setup bug: the pinch must zoom out"
    );
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&b)),
        "a touch pinch must leave the keyboard where the navigation put it, \
         not on the window under the parked cursor"
    );
    assert!(
        is_activated(&b) && !is_activated(&decoy),
        "the decoy under the parked cursor must stay unactivated, got \
         b={} decoy={}",
        is_activated(&b),
        is_activated(&decoy)
    );
}

#[test]
fn a_touch_pan_under_a_parked_cursor_leaves_sloppy_focus_alone() {
    let mut f = Fixture::with_config(config(
        r#"
focus_follows_mouse = true

[navigation]
touch_speed = 3.0
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (0, 600));
    map_window(&mut f, id, "b", (400, 300));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (0, 1300));
    map_window(&mut f, id, "c", (300, 200));
    let c = window_by_app_id(&mut f, "c").unwrap();
    place(&mut f, &c, (1000, 400));
    origin_view(&mut f);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.double_roundtrip(id);
    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((100.0, 150.0)));
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&a)));
    assert!(
        !is_activated(&b),
        "test setup bug: b starts below the viewport"
    );

    let lane = 700.0;
    touch_down_screen_at(&mut f, Point::from((lane, 950.0)), 0, 0);
    for (y, t) in [
        (940.0, 16),
        (820.0, 32),
        (720.0, 48),
        (650.0, 64),
        (610.0, 80),
        (590.0, 96),
    ] {
        touch_motion_screen_at(&mut f, Point::from((lane, y)), 0, t);
    }
    touch_up(&mut f, 0);
    f.double_roundtrip(id);

    let mut on_b = false;
    for _ in 0..MAX_TICKS {
        f.state().tick_viewports(TICK);
        f.state().refresh_pointer_focus();
        let y = f.state().seat.get_pointer().unwrap().current_location().y;
        if (1300.0..=1600.0).contains(&y) {
            on_b = true;
            break;
        }
    }
    assert!(
        on_b,
        "test setup bug: the coast must carry the parked cursor onto b, got \
         cursor at canvas {:?}",
        f.state().seat.get_pointer().unwrap().current_location()
    );
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&a)),
        "a touch pan must not hand the keyboard to the window under the \
         parked cursor"
    );
    assert!(
        is_activated(&a) && !is_activated(&b),
        "the window slid under the parked cursor must stay unactivated, got \
         a={} b={}",
        is_activated(&a),
        is_activated(&b)
    );

    origin_view(&mut f);
    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((1100.0, 500.0)));
    f.double_roundtrip(id);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&c)),
        "real pointer motion must hover focus at the cursor"
    );
    assert!(is_activated(&c));

    pan_viewport(&mut f, Point::from((-900.0, 250.0)));
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&a)),
        "real pointer motion must clear the touch-hidden flag, so a pan that \
         slides a window under the cursor hands it the keyboard again"
    );
    assert!(is_activated(&a) && !is_activated(&c));
}

#[test]
fn a_fit_window_flight_keeps_the_keyboard_under_a_resting_cursor() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let a_surface = map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    place(&mut f, &a, (2000, 400));
    map_window(&mut f, id, "b", (300, 250));
    let b = window_by_app_id(&mut f, "b").unwrap();
    place(&mut f, &b, (700, 0));
    origin_view(&mut f);
    f.state()
        .with_output_state(|os| os.zoom_animation_anchor = None);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    f.double_roundtrip(id);
    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((100.0, 140.0)));
    f.double_roundtrip(id);
    pan_viewport(&mut f, Point::from((0.0, -40.0)));
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&a)));

    f.state().execute_action(&Action::FitWindow);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &a_surface);
    let b_rect = Rectangle::new(Point::from((700.0, 0.0)), Size::from((300.0, 250.0)));
    let mut over_b = false;
    for _ in 0..MAX_TICKS {
        f.state().tick_window_animations(TICK);
        f.state().tick_viewports(TICK);
        let cursor = f.state().seat.get_pointer().unwrap().current_location();
        if b_rect.contains(cursor) {
            over_b = true;
            break;
        }
    }
    assert!(
        over_b,
        "test setup bug: the flight must carry the cursor across b"
    );
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&a)),
        "a fit's own camera flight must not hand the keyboard to a window it \
         sweeps under the resting cursor"
    );
    assert!(is_activated(&a) && !is_activated(&b));
}

#[test]
fn a_finger_lift_after_a_navigation_leaves_its_flight_alone() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (_a, b) = park_for_navigation(&mut f, id);
    let decoy = place_decoy_under_the_parked_cursor(&mut f, id);

    f.state().activate_window_output_local(&b);
    f.state().launch_momentum();
    settle(&mut f);
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&b)));
    assert!(is_activated(&b) && !is_activated(&decoy));
}

#[test]
fn a_restore_that_moves_nothing_keeps_a_navigations_focus() {
    let mut f = Fixture::with_config(config("focus_follows_mouse = true\n"));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (_a, b) = park_for_navigation(&mut f, id);
    let decoy = place_decoy_under_the_parked_cursor(&mut f, id);

    f.state().activate_window_output_local(&b);
    settle(&mut f);
    f.double_roundtrip(id);
    let view = (f.state().camera(), f.state().zoom());

    f.state().execute_action(&Action::ZoomReset);
    settle(&mut f);
    assert_eq!(
        (f.state().camera(), f.state().zoom()),
        view,
        "test setup bug: zoom-reset at 1.0 must leave the view put"
    );
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&b)));
    assert!(is_activated(&b) && !is_activated(&decoy));
}

const ZOOM_OUT_CONFIG: &str = r#"
focus_follows_mouse = true

[zoom]
step = 1.5
"#;

fn map_past_a_decoy(f: &mut Fixture, id: ClientId) -> (Window, Window, Window) {
    map_window(f, id, "a", (300, 200));
    let a = window_by_app_id(f, "a").unwrap();
    place(f, &a, (0, 600));
    map_window(f, id, "b", (300, 200));
    let b = window_by_app_id(f, "b").unwrap();
    place(f, &b, (1500, 600));
    map_window(f, id, "decoy", (300, 200));
    let decoy = window_by_app_id(f, "decoy").unwrap();
    place(f, &decoy, (-450, -350));
    (a, b, decoy)
}

fn rest_and_zoom_out(f: &mut Fixture, id: ClientId, focused: &Window) {
    origin_view(f);
    f.state()
        .with_output_state(|os| os.zoom_animation_anchor = None);

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(focused, serial);
    f.double_roundtrip(id);
    pointer_to(f, &FakeDevice::mouse(), Point::from((100.0, 20.0)));
    f.double_roundtrip(id);
    pan_viewport(f, Point::from((0.0, -40.0)));
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(f), Some(server_surface(focused)));

    let resting = f.state().zoom_target();
    f.state().execute_action(&Action::ZoomOut);
    assert_ne!(
        f.state().zoom_target(),
        resting,
        "test setup bug: zoom-out must arm a flight"
    );
}

fn zoom_out_past_a_decoy(f: &mut Fixture, id: ClientId) -> (Window, Window) {
    let (a, b, decoy) = map_past_a_decoy(f, id);
    rest_and_zoom_out(f, id, &a);
    (b, decoy)
}

fn land_the_zoom_on(f: &mut Fixture, id: ClientId, decoy: &Window) {
    settle(f);
    f.double_roundtrip(id);
    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    let decoy_rect = Rectangle::new(
        f.state().stage.position_of_i32(decoy).unwrap().to_f64(),
        decoy.geometry().size.to_f64(),
    );
    assert!(
        decoy_rect.contains(cursor),
        "test setup bug: the zoom must land the cursor on the decoy, got {cursor:?}"
    );
}

#[test]
fn a_focus_nearest_step_with_no_pan_keeps_the_keyboard_through_a_zoom() {
    let mut f = Fixture::with_config(config(ZOOM_OUT_CONFIG));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (b, decoy) = zoom_out_past_a_decoy(&mut f, id);

    f.state()
        .execute_action(&Action::FocusNearest(Direction::Right));
    assert_eq!(
        f.state().focused_window(),
        Some(b.clone()),
        "test setup bug: the step must pick b, not the decoy"
    );
    land_the_zoom_on(&mut f, id, &decoy);
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&b)),
        "a zoom still under way must not hand a focus-nearest step's keyboard \
         to the window it lands under the resting cursor"
    );
    assert!(is_activated(&b) && !is_activated(&decoy));
}

#[test]
fn a_pan_after_a_zoom_a_focus_nearest_step_rode_hands_the_keyboard_to_the_cursor() {
    let mut f = Fixture::with_config(config(ZOOM_OUT_CONFIG));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (b, decoy) = zoom_out_past_a_decoy(&mut f, id);

    f.state()
        .execute_action(&Action::FocusNearest(Direction::Right));
    assert_eq!(f.state().focused_window(), Some(b.clone()));
    land_the_zoom_on(&mut f, id, &decoy);
    pan_viewport(&mut f, Point::from((50.0, 0.0)));
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&decoy)));
    assert!(is_activated(&decoy) && !is_activated(&b));
}

#[test]
fn a_visible_activation_keeps_the_keyboard_through_a_zoom() {
    let mut f = Fixture::with_config(config(ZOOM_OUT_CONFIG));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (b, decoy) = zoom_out_past_a_decoy(&mut f, id);

    f.state().activate_window_output_local(&b);
    assert_eq!(f.state().focused_window(), Some(b.clone()));
    land_the_zoom_on(&mut f, id, &decoy);
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&b)));
    assert!(is_activated(&b) && !is_activated(&decoy));
}

fn close_during_a_zoom_out(f: &mut Fixture, id: ClientId, c_pos: (i32, i32)) -> (Window, Window) {
    let (_a, b, decoy) = map_past_a_decoy(f, id);
    let c_surface = map_window(f, id, "c", (100, 100));
    let c = window_by_app_id(f, "c").unwrap();
    place(f, &c, c_pos);
    f.state()
        .refresh_stable_snap_rect(&StageWindow::Client(c.clone()));
    rest_and_zoom_out(f, id, &c);

    f.client(id).window(&c_surface).destroy();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().focused_window(),
        Some(b.clone()),
        "test setup bug: close-follow must land on b"
    );
    (b, decoy)
}

#[test]
fn a_close_following_onto_a_window_in_view_keeps_the_keyboard_through_a_zoom() {
    let mut f = Fixture::with_config(config(ZOOM_OUT_CONFIG));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (b, decoy) = close_during_a_zoom_out(&mut f, id, (1550, 650));
    land_the_zoom_on(&mut f, id, &decoy);
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&b)));
    assert!(is_activated(&b) && !is_activated(&decoy));
}

#[test]
fn a_close_falling_back_to_the_nearest_window_keeps_the_keyboard_through_a_zoom() {
    let mut f = Fixture::with_config(config(ZOOM_OUT_CONFIG));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let (b, decoy) = close_during_a_zoom_out(&mut f, id, (1100, 300));
    land_the_zoom_on(&mut f, id, &decoy);
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&b)));
    assert!(is_activated(&b) && !is_activated(&decoy));
}

#[test]
fn focus_center_on_a_pins_resize_band_keeps_the_pin_through_a_zoom() {
    let mut f = Fixture::with_config(config(
        r#"
focus_follows_mouse = true

[zoom]
step = 1.5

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
    map_window(&mut f, id, "beneath", (600, 500));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    place(&mut f, &beneath, (500, 300));
    origin_view(&mut f);
    f.state()
        .with_output_state(|os| os.zoom_animation_anchor = None);
    let output = f.state().stage.pin_of(&pin).unwrap().output.clone();
    f.state().stage.set_pin(
        &pin,
        PinnedSite {
            output,
            screen_pos: Point::from((800, 400)),
        },
    );

    let band = Point::from((796.0, 550.0));
    assert!(
        matches!(
            f.state().pinned_decoration_under(band),
            PinnedChrome::Hit(ref w, DecorationHit::ResizeBorder(_)) if *w == pin
        ),
        "test setup bug: the cursor must rest on the pin's resize band"
    );
    let canvas = to_canvas(&mut f, band);
    pointer_to(&mut f, &FakeDevice::mouse(), canvas);
    f.double_roundtrip(id);

    f.state().execute_action(&Action::ZoomOut);
    f.state().execute_action(&Action::FocusCenter);
    assert_eq!(
        f.state().focused_window(),
        Some(pin.clone()),
        "test setup bug: focus-center must pick the pin"
    );
    settle(&mut f);
    f.double_roundtrip(id);
    let cursor = f.state().seat.get_pointer().unwrap().current_location();
    assert!(
        Rectangle::new(Point::from((500.0, 300.0)), Size::from((600.0, 500.0))).contains(cursor),
        "test setup bug: the zoom must land the cursor over beneath, got {cursor:?}"
    );
    f.state().refresh_pointer_focus();
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&pin)));
    assert!(is_activated(&pin) && !is_activated(&beneath));
}
