use asciiwm::config::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, BindingContext, Config};
use asciiwm::stage::PinnedSite;
use smithay::desktop::Window;
use smithay::input::pointer::{CursorIcon, CursorImageStatus};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Anchor;

use crate::decorations::DecorationHit;
use crate::state::{FocusIntent, FocusTarget, PointerOver, StageWindow};

use super::client::{ClientId, LayerConfigureProps};
use super::input_backend::{
    FakeDevice, click, key_press, key_release, pointer_relative_motion, pointer_to,
    pointer_to_screen, press, release, touch_down, touch_motion, touch_up, trackpad_scroll,
};
use super::popups::open_grabbed_popup;
use super::{
    Fixture, config, give_ssd, is_activated, keyboard_focus, map_window, park_view, pointer_focus,
    resizing_edge, server_surface, to_canvas, window_by_app_id, window_position,
};

const KEY_LEFTALT: u32 = 56;

const BORDER_4: &str = "[decorations]\nborder_width = 4\n";
const BORDER_12: &str = "[decorations]\nborder_width = 12\n";
const FFM_BORDER_4: &str = "focus_follows_mouse = true\n[decorations]\nborder_width = 4\n";

const ONE_FINGER_TAP: &str = "[touch.anywhere]\n\"1-finger-tap\" = \"center-window\"\n";

const PIN: &str = r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]
"#;

const PIN_BORDER_4: &str = r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [408, 308]
border_width = 4
"#;

fn pt(x: f64, y: f64) -> Point<f64, Logical> {
    Point::from((x, y))
}

fn ring_config(on: bool, toml: &str) -> Config {
    config(&format!("{toml}\n[mouse]\nresize_on_border = {on}\n"))
}

fn fixture(config: Config) -> Fixture {
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    f
}

fn window_at(f: &mut Fixture, app_id: &str, pos: (i32, i32)) -> (ClientId, Window) {
    let id = f.add_client();
    map_window(f, id, app_id, (400, 300));
    let window = window_by_app_id(f, app_id).unwrap();
    f.state()
        .map_window(StageWindow::Client(window.clone()), pos, false);
    (id, window)
}

fn map_pin(f: &mut Fixture, app_id: &str) -> Window {
    let id = f.add_client();
    map_window(f, id, app_id, (400, 300));
    window_by_app_id(f, app_id).unwrap()
}

fn pin_site(f: &mut Fixture, pin: &Window) -> Point<i32, Logical> {
    f.state().stage.pin_of(pin).expect("pinned").screen_pos
}

fn move_pin(f: &mut Fixture, pin: &Window, screen_pos: (i32, i32)) {
    let output = f.state().stage.pin_of(pin).expect("pinned").output.clone();
    f.state().stage.set_pin(
        pin,
        PinnedSite {
            output,
            screen_pos: Point::from(screen_pos),
        },
    );
}

fn origin_view(f: &mut Fixture) {
    park_view(f, pt(0.0, 0.0), 1.0);
}

fn focus(f: &mut Fixture, window: &Window) {
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(window, serial);
}

fn focus_in_place(f: &mut Fixture, window: &Window) {
    let serial = SERIAL_COUNTER.next_serial();
    f.state()
        .set_window_focus(Some(FocusTarget(server_surface(window))), serial);
    f.state()
        .set_activated_exclusive(&StageWindow::Client(window.clone()));
}

fn top_of_stage(f: &mut Fixture) -> Option<StageWindow> {
    f.state().stage.windows().last().cloned()
}

fn stand_in_focused(f: &mut Fixture, sid: crate::state::SuspendedId) -> bool {
    matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid)
}

fn left_drag_pans(f: &mut Fixture, from: Point<f64, Logical>) -> bool {
    let mouse = FakeDevice::mouse();
    pointer_to(f, &mouse, from);
    let camera = f.state().camera();
    press(f, &mouse, BTN_LEFT);
    pointer_relative_motion(f, &mouse, pt(20.0, 0.0));
    let panned = f.state().camera() != camera;
    release(f, &mouse, BTN_LEFT);
    panned
}

fn press_resizes(f: &mut Fixture, window: &Window, at: Point<f64, Logical>) -> Option<ResizeEdge> {
    let mouse = FakeDevice::mouse();
    pointer_to(f, &mouse, at);
    press(f, &mouse, BTN_LEFT);
    let edge = resizing_edge(window);
    release(f, &mouse, BTN_LEFT);
    edge
}

fn shown_resize_cursor(f: &mut Fixture) -> Option<CursorIcon> {
    match f.state().cursor.cursor_status {
        CursorImageStatus::Named(
            icon @ (CursorIcon::NResize
            | CursorIcon::SResize
            | CursorIcon::WResize
            | CursorIcon::EResize
            | CursorIcon::NwResize
            | CursorIcon::NeResize
            | CursorIcon::SwResize
            | CursorIcon::SeResize),
        ) => Some(icon),
        _ => None,
    }
}

fn resize_cursor_at(f: &mut Fixture, at: Point<f64, Logical>) -> Option<CursorIcon> {
    pointer_to(f, &FakeDevice::mouse(), at);
    shown_resize_cursor(f)
}

fn hover(f: &mut Fixture, at: Point<f64, Logical>) {
    f.state().warp_pointer(at);
    f.state().maybe_hover_focus(at);
}

fn target_beside_other(config: Config) -> (Fixture, ClientId, Window, Window) {
    let mut f = fixture(config);
    let (id, target) = window_at(&mut f, "target", (500, 400));
    let (_, other) = window_at(&mut f, "other", (1100, 400));
    focus(&mut f, &other);
    origin_view(&mut f);
    (f, id, target, other)
}

fn left_of_target(out: f64) -> Point<f64, Logical> {
    pt(500.0 - out, 550.0)
}

fn stacked_pair(config: Config) -> (Fixture, Window, Window) {
    let mut f = fixture(config);
    let (_, lower) = window_at(&mut f, "lower", (400, 300));
    let (_, upper) = window_at(&mut f, "upper", (600, 400));
    focus(&mut f, &upper);
    origin_view(&mut f);
    (f, lower, upper)
}

fn pin_over_window(config: Config, out: f64) -> (Fixture, Window, Window, Point<f64, Logical>) {
    let mut f = fixture(config);
    let pin = map_pin(&mut f, "pin");
    origin_view(&mut f);
    let site = pin_site(&mut f, &pin);
    let probe = to_canvas(
        &mut f,
        pt(f64::from(site.x) - out, f64::from(site.y) + 150.0),
    );
    let (_, behind) = window_at(&mut f, "behind", (probe.x as i32 - 80, probe.y as i32 - 70));
    origin_view(&mut f);
    (f, pin, behind, probe)
}

fn gap_drag_pans(on: bool) -> bool {
    let mut f = fixture(ring_config(on, ""));
    window_at(&mut f, "left", (100, 100));
    window_at(&mut f, "right", (512, 100));
    origin_view(&mut f);
    left_drag_pans(&mut f, pt(506.0, 250.0))
}

#[test]
fn a_drag_in_the_gap_between_snapped_windows_pans_only_without_resize_on_border() {
    assert_eq!((gap_drag_pans(false), gap_drag_pans(true)), (true, false));
}

fn drag_beside_pin_pans(on: bool) -> bool {
    let mut f = fixture(ring_config(on, PIN));
    let pin = map_pin(&mut f, "pin");
    origin_view(&mut f);
    let site = pin_site(&mut f, &pin);
    let beside = to_canvas(
        &mut f,
        pt(f64::from(site.x) - 4.0, f64::from(site.y) + 150.0),
    );
    left_drag_pans(&mut f, beside)
}

#[test]
fn a_drag_beside_a_pin_pans_only_without_resize_on_border() {
    assert_eq!(
        (drag_beside_pin_pans(false), drag_beside_pin_pans(true)),
        (true, false)
    );
}

fn map_bottom_layer(f: &mut Fixture) {
    let id = f.add_client();
    let created = f.client(id).create_layer(None, Layer::Bottom, "desktop");
    let surface = created.surface.clone();
    created.set_configure_props(LayerConfigureProps {
        size: Some((400, 300)),
        anchor: None,
        exclusive_zone: Some(0),
        ..Default::default()
    });
    created.commit();
    f.roundtrip(id);

    let mapped = f.client(id).layer(&surface);
    mapped.set_size(400, 300);
    mapped.attach_new_buffer();
    mapped.ack_last_and_commit();
    f.double_roundtrip(id);
}

fn pointer_lands_on(
    f: &mut Fixture,
    screen: Point<f64, Logical>,
) -> (Option<WlSurface>, PointerOver) {
    pointer_to_screen(f, &FakeDevice::mouse(), screen);
    (pointer_focus(f), f.state().pointer_over)
}

fn beside_a_window_lands_as_on_the_layer(on: bool) -> bool {
    let mut f = fixture(ring_config(on, ""));
    map_bottom_layer(&mut f);
    window_at(&mut f, "w", (400, 400));
    origin_view(&mut f);
    let clear = pointer_lands_on(&mut f, pt(1100.0, 540.0));
    assert_eq!(
        clear.1,
        PointerOver::Layer,
        "setup: the layer is under the clear point"
    );
    pointer_lands_on(&mut f, pt(804.0, 540.0)) == clear
}

#[test]
fn beside_a_window_over_a_bottom_layer_the_layer_answers_only_without_resize_on_border() {
    assert_eq!(
        (
            beside_a_window_lands_as_on_the_layer(false),
            beside_a_window_lands_as_on_the_layer(true)
        ),
        (true, false)
    );
}

fn drag_beside_stand_in_pans(on: bool) -> bool {
    let mut f = fixture(ring_config(on, ""));
    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 400), Size::from((400, 300)), "s", "S");
    origin_view(&mut f);
    let pans = left_drag_pans(&mut f, pt(496.0, 550.0));
    f.state().dismiss_suspended(sid);
    pans
}

#[test]
fn a_drag_beside_a_stand_in_pans_only_without_resize_on_border() {
    assert_eq!(
        (
            drag_beside_stand_in_pans(false),
            drag_beside_stand_in_pans(true)
        ),
        (true, false)
    );
}

fn scroll_beside_a_window_pans(on: bool) -> bool {
    let mut f = fixture(ring_config(on, ""));
    window_at(&mut f, "w", (500, 400));
    origin_view(&mut f);
    let touchpad = FakeDevice::touchpad();
    pointer_to(&mut f, &touchpad, pt(496.0, 550.0));
    let camera = f.state().camera();
    trackpad_scroll(&mut f, &touchpad);
    f.state().camera() != camera
}

#[test]
fn a_scroll_beside_a_window_runs_the_canvas_binding_only_without_resize_on_border() {
    assert_eq!(
        (
            scroll_beside_a_window_pans(false),
            scroll_beside_a_window_pans(true)
        ),
        (true, false)
    );
}

fn finger_beside_upper_focuses_lower(on: bool) -> bool {
    let (mut f, lower, _) = stacked_pair(ring_config(on, ""));
    touch_down(&mut f, pt(596.0, 550.0), 0);
    touch_up(&mut f, 0);
    is_activated(&lower)
}

#[test]
fn a_finger_beside_a_window_reaches_the_window_drawn_there_only_without_resize_on_border() {
    assert_eq!(
        (
            finger_beside_upper_focuses_lower(false),
            finger_beside_upper_focuses_lower(true)
        ),
        (true, false)
    );
}

fn finger_beside_pin_focuses_behind(on: bool) -> bool {
    let (mut f, pin, behind, probe) = pin_over_window(ring_config(on, PIN), 4.0);
    focus(&mut f, &pin);
    touch_down(&mut f, probe, 0);
    touch_up(&mut f, 0);
    is_activated(&behind)
}

#[test]
fn a_finger_beside_a_pin_reaches_the_window_drawn_behind_only_without_resize_on_border() {
    assert_eq!(
        (
            finger_beside_pin_focuses_behind(false),
            finger_beside_pin_focuses_behind(true)
        ),
        (true, false)
    );
}

#[test]
fn without_resize_on_border_hover_beside_an_upper_window_focuses_the_lower_one_drawn_there() {
    let (mut f, lower, upper) = stacked_pair(ring_config(false, "focus_follows_mouse = true\n"));
    hover(&mut f, pt(596.0, 550.0));
    assert_eq!((is_activated(&lower), is_activated(&upper)), (true, false));
}

#[test]
fn without_resize_on_border_hover_beside_a_pin_focuses_the_canvas_window_behind() {
    let (mut f, pin, behind, probe) = pin_over_window(
        ring_config(false, &format!("focus_follows_mouse = true\n{PIN}")),
        4.0,
    );
    focus(&mut f, &pin);
    hover(&mut f, probe);
    assert_eq!((is_activated(&behind), is_activated(&pin)), (true, false));
}

#[test]
fn without_resize_on_border_a_border_binds_as_window_and_past_it_as_canvas() {
    let (mut f, ..) = target_beside_other(ring_config(false, BORDER_4));
    assert_eq!(
        (
            f.state().pointer_context(left_of_target(2.0)),
            f.state().pointer_context(left_of_target(6.0))
        ),
        (BindingContext::OnWindow, BindingContext::OnCanvas)
    );
}

#[test]
fn without_resize_on_border_a_click_on_a_border_raises_and_focuses_its_window() {
    let (mut f, _, target, _) = target_beside_other(ring_config(false, BORDER_4));
    click(&mut f, &FakeDevice::mouse(), left_of_target(2.0), BTN_LEFT);
    assert_eq!(
        (is_activated(&target), top_of_stage(&mut f)),
        (true, Some(StageWindow::Client(target.clone())))
    );
}

#[test]
fn without_resize_on_border_a_right_click_on_a_border_over_canvas_raises_and_focuses_its_window() {
    let (mut f, _, target, _) = target_beside_other(ring_config(false, BORDER_4));
    click(&mut f, &FakeDevice::mouse(), left_of_target(2.0), BTN_RIGHT);
    assert_eq!(
        (is_activated(&target), top_of_stage(&mut f)),
        (true, Some(StageWindow::Client(target.clone())))
    );
}

#[test]
fn a_right_click_on_a_windows_content_raises_and_focuses_it_and_reaches_its_client() {
    for on in [false, true] {
        let (mut f, id, target, _) = target_beside_other(ring_config(on, BORDER_4));
        click(&mut f, &FakeDevice::mouse(), pt(700.0, 550.0), BTN_RIGHT);
        f.double_roundtrip(id);
        assert_eq!(
            (
                is_activated(&target),
                top_of_stage(&mut f),
                f.client(id).state.pointer_buttons.clone()
            ),
            (
                true,
                Some(StageWindow::Client(target.clone())),
                vec![(BTN_RIGHT, 1), (BTN_RIGHT, 0)]
            ),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn without_resize_on_border_a_click_on_a_border_sends_its_window_no_button() {
    let (mut f, id, ..) = target_beside_other(ring_config(false, BORDER_4));
    click(&mut f, &FakeDevice::mouse(), left_of_target(2.0), BTN_LEFT);
    f.double_roundtrip(id);
    assert_eq!(f.client(id).state.pointer_buttons, Vec::<(u32, u32)>::new());
}

#[test]
fn without_resize_on_border_a_drag_on_a_border_neither_pans_moves_nor_resizes() {
    let (mut f, _, target, _) = target_beside_other(ring_config(false, BORDER_4));
    let camera = f.state().camera();
    let mouse = FakeDevice::mouse();
    pointer_to(&mut f, &mouse, left_of_target(2.0));
    press(&mut f, &mouse, BTN_LEFT);
    pointer_relative_motion(&mut f, &mouse, pt(-20.0, 0.0));
    let after = (
        f.state().camera(),
        window_position(&mut f, &target),
        resizing_edge(&target),
    );
    release(&mut f, &mouse, BTN_LEFT);
    assert_eq!(after, (camera, Point::from((500, 400)), None));
}

#[test]
fn without_resize_on_border_a_border_shows_the_default_cursor() {
    let (mut f, ..) = target_beside_other(ring_config(false, BORDER_4));
    pointer_to(&mut f, &FakeDevice::mouse(), left_of_target(2.0));
    assert!(matches!(
        f.state().cursor.cursor_status,
        CursorImageStatus::Named(CursorIcon::Default)
    ));
}

#[test]
fn without_resize_on_border_a_drag_just_past_a_border_pans() {
    let (mut f, ..) = target_beside_other(ring_config(false, BORDER_4));
    assert!(left_drag_pans(&mut f, left_of_target(6.0)));
}

#[test]
fn with_resize_on_border_a_drag_on_a_border_resizes_under_a_resize_cursor() {
    let (mut f, _, target, _) = target_beside_other(ring_config(true, BORDER_4));
    let cursor = resize_cursor_at(&mut f, left_of_target(2.0));
    let edge = press_resizes(&mut f, &target, left_of_target(2.0));
    assert_eq!(
        (cursor, edge),
        (Some(CursorIcon::WResize), Some(ResizeEdge::Left))
    );
}

#[test]
fn with_resize_on_border_the_band_past_a_narrower_border_resizes() {
    let (mut f, _, target, _) = target_beside_other(ring_config(true, BORDER_4));
    assert_eq!(
        press_resizes(&mut f, &target, left_of_target(6.0)),
        Some(ResizeEdge::Left)
    );
}

#[test]
fn with_resize_on_border_a_drag_past_the_band_pans() {
    let (mut f, ..) = target_beside_other(ring_config(true, BORDER_4));
    assert!(left_drag_pans(&mut f, left_of_target(9.0)));
}

fn ring_part(f: &mut Fixture, at: Point<f64, Logical>) -> &'static str {
    match f.state().decoration_under(at).map(|(_, hit)| hit) {
        Some(DecorationHit::Border(Some(_))) => "border, resizing",
        Some(DecorationHit::Border(None)) => "border",
        Some(DecorationHit::ResizeBorder(_)) => "band",
        Some(_) => "other chrome",
        None => "nothing",
    }
}

#[test]
fn the_drawn_part_of_a_ring_is_the_border_and_the_rest_the_band() {
    for (on, parts) in [
        (true, ("border, resizing", "band")),
        (false, ("border", "nothing")),
    ] {
        let (mut f, ..) = target_beside_other(ring_config(on, BORDER_4));
        assert_eq!(
            (
                ring_part(&mut f, left_of_target(2.0)),
                ring_part(&mut f, left_of_target(6.0))
            ),
            parts,
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn a_rules_border_width_rings_only_its_window() {
    let mut f = fixture(ring_config(
        false,
        "[[window_rules]]\napp_id = \"ringed\"\nborder_width = 6\n",
    ));
    window_at(&mut f, "ringed", (500, 400));
    window_at(&mut f, "plain", (1100, 400));
    origin_view(&mut f);
    assert_eq!(
        (
            f.state().pointer_context(pt(497.0, 550.0)),
            f.state().pointer_context(pt(1097.0, 550.0))
        ),
        (BindingContext::OnWindow, BindingContext::OnCanvas)
    );
}

#[test]
fn decoration_none_leaves_a_window_no_ring_under_a_global_border() {
    let mut f = fixture(ring_config(
        false,
        "[decorations]\nborder_width = 6\n\n[[window_rules]]\napp_id = \"bare\"\ndecoration = \"none\"\n",
    ));
    window_at(&mut f, "bare", (500, 400));
    window_at(&mut f, "framed", (1100, 400));
    origin_view(&mut f);
    assert_eq!(
        (
            f.state().pointer_context(pt(497.0, 550.0)),
            f.state().pointer_context(pt(1097.0, 550.0))
        ),
        (BindingContext::OnCanvas, BindingContext::OnWindow)
    );
}

#[test]
fn with_resize_on_border_a_wide_border_resizes_all_the_way_out() {
    let (mut f, _, target, _) = target_beside_other(ring_config(true, BORDER_12));
    assert_eq!(
        press_resizes(&mut f, &target, left_of_target(10.0)),
        Some(ResizeEdge::Left)
    );
}

#[test]
fn without_resize_on_border_a_click_far_out_on_a_wide_border_focuses_its_window() {
    let (mut f, _, target, _) = target_beside_other(ring_config(false, BORDER_12));
    click(&mut f, &FakeDevice::mouse(), left_of_target(10.0), BTN_LEFT);
    assert!(is_activated(&target));
}

#[test]
fn past_a_wide_border_lies_the_canvas_in_both_modes() {
    for on in [false, true] {
        let (mut f, ..) = target_beside_other(ring_config(on, BORDER_12));
        assert!(
            left_drag_pans(&mut f, left_of_target(13.0)),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn zoomed_in_a_border_wider_than_the_band_resizes_all_the_way_out() {
    let mut f = fixture(ring_config(true, "[decorations]\nborder_width = 3\n"));
    let (_, window) = window_at(&mut f, "w", (500, 400));
    park_view(&mut f, pt(450.0, 350.0), 4.0);
    assert_eq!(
        press_resizes(&mut f, &window, pt(497.5, 550.0)),
        Some(ResizeEdge::Left)
    );
}

fn band_cursor_beside(toml: &str, zoom: f64, out: f64) -> Option<CursorIcon> {
    let mut f = fixture(ring_config(true, toml));
    window_at(&mut f, "w", (500, 100));
    park_view(&mut f, pt(0.0, 0.0), zoom);
    resize_cursor_at(&mut f, pt(500.0 - out, 250.0))
}

#[test]
fn the_band_is_eight_screen_px_at_zoom_one_and_two() {
    for zoom in [1.0, 2.0] {
        assert_eq!(
            band_cursor_beside("", zoom, 7.0 / zoom),
            Some(CursorIcon::WResize),
            "7 screen px out at zoom {zoom}"
        );
        assert_eq!(
            band_cursor_beside("", zoom, 9.0 / zoom),
            None,
            "9 screen px out at zoom {zoom}"
        );
    }
}

#[test]
fn a_border_narrower_than_the_band_leaves_it_eight_screen_px() {
    let border_2 = "[decorations]\nborder_width = 2\n";
    for zoom in [1.0, 2.0] {
        assert_eq!(
            band_cursor_beside(border_2, zoom, 7.0 / zoom),
            Some(CursorIcon::WResize),
            "7 screen px out at zoom {zoom}"
        );
        assert_eq!(
            band_cursor_beside(border_2, zoom, 9.0 / zoom),
            None,
            "9 screen px out at zoom {zoom}"
        );
    }
}

fn hover_beside_target_focuses_it(out: f64) -> bool {
    let (mut f, _, target, _) = target_beside_other(ring_config(
        true,
        "focus_follows_mouse = true\n[decorations]\nborder_width = 2\n",
    ));
    hover(&mut f, left_of_target(out));
    is_activated(&target)
}

#[test]
fn hover_takes_a_narrow_border_but_not_the_band_past_it() {
    assert_eq!(
        (
            hover_beside_target_focuses_it(1.0),
            hover_beside_target_focuses_it(5.0)
        ),
        (true, false)
    );
}

const WIDE_RULE_OVER_GLOBAL_2: &str =
    "[decorations]\nborder_width = 2\n\n[[window_rules]]\napp_id = \"wide\"\nborder_width = 12\n";

#[test]
fn a_rule_border_wider_than_the_global_one_is_the_windows_all_the_way_out() {
    let mut f = fixture(ring_config(false, WIDE_RULE_OVER_GLOBAL_2));
    window_at(&mut f, "wide", (500, 400));
    origin_view(&mut f);
    assert_eq!(
        f.state().pointer_context(pt(490.0, 550.0)),
        BindingContext::OnWindow
    );
}

#[test]
fn a_window_mapped_under_a_wide_rule_keeps_its_whole_ring_after_a_reload_drops_the_rule() {
    let mut f = fixture(ring_config(false, WIDE_RULE_OVER_GLOBAL_2));
    window_at(&mut f, "wide", (500, 400));
    origin_view(&mut f);
    f.state().reload_config_from_contents(
        "[decorations]\nborder_width = 2\n\n[mouse]\nresize_on_border = false\n",
    );
    f.state().pending_mode_changes.clear();
    assert!(
        f.state().config.window_rules.is_empty(),
        "setup: the reload dropped the rule"
    );
    assert_eq!(
        f.state().pointer_context(pt(490.0, 550.0)),
        BindingContext::OnWindow
    );
}

fn gap_owner(toml: &str, x: f64, left_on_top: bool) -> Option<&'static str> {
    let mut f = fixture(ring_config(false, toml));
    let (_, left) = window_at(&mut f, "left", (100, 100));
    let (_, right) = window_at(&mut f, "right", (512, 100));
    let (_, elsewhere) = window_at(&mut f, "elsewhere", (1000, 600));
    f.state()
        .raise_window(if left_on_top { &left } else { &right }, false);
    focus(&mut f, &elsewhere);
    origin_view(&mut f);
    click(&mut f, &FakeDevice::mouse(), pt(x, 250.0), BTN_LEFT);
    match (is_activated(&left), is_activated(&right)) {
        (true, false) => Some("left"),
        (false, true) => Some("right"),
        (false, false) => None,
        (true, true) => panic!("a point with two owners"),
    }
}

const BORDER_8: &str = "[decorations]\nborder_width = 8\n";

#[test]
fn without_resize_on_border_where_two_borders_cross_in_a_gap_the_upper_window_takes_the_point() {
    for left_on_top in [true, false] {
        let upper = if left_on_top { "left" } else { "right" };
        for (x, owner) in [
            (500.5, "left"),
            (503.0, "left"),
            (505.0, upper),
            (507.0, upper),
            (509.0, "right"),
            (511.5, "right"),
        ] {
            assert_eq!(
                gap_owner(BORDER_8, x, left_on_top),
                Some(owner),
                "x = {x}, left on top: {left_on_top}"
            );
        }
    }
}

#[test]
fn without_resize_on_border_the_middle_of_a_gap_between_borders_goes_to_the_higher_window() {
    assert_eq!(
        (
            gap_owner(BORDER_8, 506.0, true),
            gap_owner(BORDER_8, 506.0, false)
        ),
        (Some("left"), Some("right"))
    );
}

#[test]
fn without_resize_on_border_narrow_borders_leave_the_middle_of_their_gap_to_the_canvas() {
    let border_2 = "[decorations]\nborder_width = 2\n";
    assert_eq!(gap_owner(border_2, 501.5, true), Some("left"));
    for x in [502.0, 506.0, 509.5] {
        assert_eq!(gap_owner(border_2, x, true), None, "x = {x}");
    }
    assert_eq!(gap_owner(border_2, 510.0, true), Some("right"));
}

#[test]
fn a_border_keeps_a_point_its_borderless_neighbour_is_nearer() {
    let left_border_8 = "[[window_rules]]\napp_id = \"left\"\nborder_width = 8\n";
    for left_on_top in [true, false] {
        assert_eq!(
            gap_owner(left_border_8, 507.0, left_on_top),
            Some("left"),
            "left on top: {left_on_top}"
        );
    }
}

fn unequal_gap_press(x: f64, left_on_top: bool) -> (Option<ResizeEdge>, Option<ResizeEdge>) {
    let mut f = fixture(ring_config(
        true,
        "[[window_rules]]\napp_id = \"left\"\nborder_width = 12\n",
    ));
    let (_, left) = window_at(&mut f, "left", (100, 100));
    let (_, right) = window_at(&mut f, "right", (520, 100));
    f.state()
        .raise_window(if left_on_top { &left } else { &right }, false);
    origin_view(&mut f);
    let mouse = FakeDevice::mouse();
    pointer_to(&mut f, &mouse, pt(x, 250.0));
    press(&mut f, &mouse, BTN_LEFT);
    let edges = (resizing_edge(&left), resizing_edge(&right));
    release(&mut f, &mouse, BTN_LEFT);
    edges
}

#[test]
fn a_wide_border_keeps_a_point_a_nearer_neighbours_band_does_not_reach() {
    for left_on_top in [true, false] {
        assert_eq!(
            unequal_gap_press(511.0, left_on_top),
            (Some(ResizeEdge::Right), None),
            "left on top: {left_on_top}"
        );
    }
}

#[test]
fn past_a_wide_border_a_nearer_neighbours_band_takes_the_point() {
    for left_on_top in [true, false] {
        assert_eq!(
            unequal_gap_press(514.0, left_on_top),
            (None, Some(ResizeEdge::Left)),
            "left on top: {left_on_top}"
        );
    }
}

#[test]
fn at_an_exact_tie_on_the_higher_rings_open_edge_the_lower_window_keeps_the_point() {
    let mut f = fixture(ring_config(true, ""));
    let (_, higher) = window_at(&mut f, "higher", (100, 100));
    let (_, lower) = window_at(&mut f, "lower", (516, 100));
    f.state().raise_window(&higher, false);
    origin_view(&mut f);
    let tie = pt(508.0, 250.0);
    let cursor = resize_cursor_at(&mut f, tie);
    let mouse = FakeDevice::mouse();
    press(&mut f, &mouse, BTN_LEFT);
    let edges = (resizing_edge(&higher), resizing_edge(&lower));
    release(&mut f, &mouse, BTN_LEFT);
    assert_eq!(
        (cursor, edges),
        (Some(CursorIcon::WResize), (None, Some(ResizeEdge::Left)))
    );
}

#[test]
fn hover_on_a_border_focuses_its_window() {
    for on in [false, true] {
        let (mut f, _, target, other) = target_beside_other(ring_config(on, FFM_BORDER_4));
        hover(&mut f, left_of_target(2.0));
        assert_eq!(
            (is_activated(&target), is_activated(&other)),
            (true, false),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn hover_on_a_border_over_a_lower_window_focuses_the_borders_window() {
    for on in [false, true] {
        let (mut f, lower, upper) = stacked_pair(ring_config(on, FFM_BORDER_4));
        focus_in_place(&mut f, &lower);
        hover(&mut f, pt(598.0, 550.0));
        assert_eq!(
            (is_activated(&upper), is_activated(&lower)),
            (true, false),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn hover_on_a_pins_border_focuses_the_pin_not_the_window_behind() {
    for on in [false, true] {
        let (mut f, pin, behind, probe) = pin_over_window(
            ring_config(on, &format!("focus_follows_mouse = true\n{PIN_BORDER_4}")),
            2.0,
        );
        focus(&mut f, &behind);
        hover(&mut f, probe);
        assert_eq!(
            (is_activated(&pin), is_activated(&behind)),
            (true, false),
            "resize_on_border = {on}"
        );
    }
}

const TWO_MOVABLE_WIDGETS_BORDER_4: &str = r#"
[decorations]
border_width = 4

[[window_rules]]
app_id = "low"
widget = "movable"

[[window_rules]]
app_id = "high"
widget = "movable"
"#;

#[test]
fn without_resize_on_border_a_click_on_a_movable_widgets_border_focuses_it_without_a_raise() {
    let mut f = fixture(ring_config(false, TWO_MOVABLE_WIDGETS_BORDER_4));
    let (_, low) = window_at(&mut f, "low", (500, 400));
    window_at(&mut f, "high", (1100, 400));
    let (_, other) = window_at(&mut f, "other", (500, 800));
    focus(&mut f, &other);
    origin_view(&mut f);
    let order: Vec<StageWindow> = f.state().stage.windows().cloned().collect();

    click(&mut f, &FakeDevice::mouse(), pt(498.0, 550.0), BTN_LEFT);

    let after: Vec<StageWindow> = f.state().stage.windows().cloned().collect();
    assert_eq!(
        (keyboard_focus(&mut f), after),
        (Some(server_surface(&low)), order)
    );
}

#[test]
fn a_right_click_on_a_movable_widgets_border_focuses_it_without_a_raise() {
    for on in [false, true] {
        let mut f = fixture(ring_config(on, TWO_MOVABLE_WIDGETS_BORDER_4));
        let (_, low) = window_at(&mut f, "low", (500, 400));
        window_at(&mut f, "high", (1100, 400));
        let (_, other) = window_at(&mut f, "other", (500, 800));
        focus(&mut f, &other);
        origin_view(&mut f);
        let order: Vec<StageWindow> = f.state().stage.windows().cloned().collect();

        click(&mut f, &FakeDevice::mouse(), pt(498.0, 550.0), BTN_RIGHT);

        let after: Vec<StageWindow> = f.state().stage.windows().cloned().collect();
        assert_eq!(
            (keyboard_focus(&mut f), after),
            (Some(server_surface(&low)), order),
            "resize_on_border = {on}"
        );
    }
}

const TWO_PINS_BORDER_4: &str = r#"
[[window_rules]]
app_id = "low"
pinned_to_screen = true
size = [408, 308]
border_width = 4

[[window_rules]]
app_id = "high"
pinned_to_screen = true
size = [408, 308]
border_width = 4
"#;

#[test]
fn without_resize_on_border_a_click_on_a_pins_border_raises_and_focuses_it() {
    let mut f = fixture(ring_config(false, TWO_PINS_BORDER_4));
    let low = map_pin(&mut f, "low");
    let high = map_pin(&mut f, "high");
    move_pin(&mut f, &low, (200, 300));
    move_pin(&mut f, &high, (1300, 100));
    focus(&mut f, &high);
    origin_view(&mut f);
    let border = to_canvas(&mut f, pt(198.0, 450.0));

    click(&mut f, &FakeDevice::mouse(), border, BTN_LEFT);

    assert_eq!(
        (is_activated(&low), top_of_stage(&mut f)),
        (true, Some(StageWindow::Client(low.clone())))
    );
}

#[test]
fn alt_left_from_a_border_moves_its_window_not_the_one_beneath() {
    for on in [false, true] {
        let (mut f, lower, upper) = stacked_pair(ring_config(on, BORDER_4));
        let mouse = FakeDevice::mouse();
        pointer_to(&mut f, &mouse, pt(598.0, 550.0));
        key_press(&mut f, KEY_LEFTALT);
        press(&mut f, &mouse, BTN_LEFT);
        pointer_relative_motion(&mut f, &mouse, pt(20.0, 0.0));
        release(&mut f, &mouse, BTN_LEFT);
        key_release(&mut f, KEY_LEFTALT);
        assert_eq!(
            (
                window_position(&mut f, &upper),
                window_position(&mut f, &lower)
            ),
            (Point::from((620, 400)), Point::from((400, 300))),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn alt_right_from_a_border_resizes_its_window_not_the_one_beneath() {
    for on in [false, true] {
        let (mut f, lower, upper) = stacked_pair(ring_config(on, BORDER_4));
        let mouse = FakeDevice::mouse();
        pointer_to(&mut f, &mouse, pt(598.0, 550.0));
        key_press(&mut f, KEY_LEFTALT);
        press(&mut f, &mouse, BTN_RIGHT);
        let resizing = (
            resizing_edge(&upper).is_some(),
            resizing_edge(&lower).is_some(),
        );
        release(&mut f, &mouse, BTN_RIGHT);
        key_release(&mut f, KEY_LEFTALT);
        assert_eq!(resizing, (true, false), "resize_on_border = {on}");
    }
}

const PICK_MODE_BORDER_8: &str = r#"
[zoom]
interact_min = 0.5

[decorations]
border_width = 8

[[window_rules]]
app_id = "gadget"
widget = "movable"
"#;

fn pick_mode_border_context(on: bool, app_id: &str) -> BindingContext {
    let mut f = fixture(ring_config(on, PICK_MODE_BORDER_8));
    window_at(&mut f, app_id, (500, 400));
    park_view(&mut f, pt(0.0, 0.0), 0.3);
    assert!(
        f.state().pick_mode(),
        "setup: the zoom sits below interact_min"
    );
    f.state().pointer_context(pt(496.0, 550.0))
}

#[test]
fn in_pick_mode_a_windows_border_is_not_its_own_but_a_movable_widgets_is() {
    for on in [false, true] {
        assert_eq!(
            (
                pick_mode_border_context(on, "w"),
                pick_mode_border_context(on, "gadget")
            ),
            (BindingContext::OnCanvas, BindingContext::OnWindow),
            "resize_on_border = {on}"
        );
    }
}

fn pick_edge_past_the_input_region(on: bool) -> (Option<CursorIcon>, BindingContext) {
    let mut f = fixture(ring_config(on, "[zoom]\ninteract_min = 0.5\n"));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "w", (400, 300));
    f.client(id)
        .set_input_region(&surface, &[(40, 0, 360, 300)]);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);
    let window = window_by_app_id(&mut f, "w").unwrap();
    f.state()
        .map_window(StageWindow::Client(window), (500, 400), false);
    park_view(&mut f, pt(0.0, 0.0), 0.25);
    assert!(
        f.state().pick_mode(),
        "setup: the zoom sits below interact_min"
    );
    let probe = pt(510.0, 550.0);
    (
        resize_cursor_at(&mut f, probe),
        f.state().pointer_context(probe),
    )
}

#[test]
fn in_pick_mode_the_inward_band_exists_only_with_resize_on_border() {
    assert_eq!(
        pick_edge_past_the_input_region(true),
        (Some(CursorIcon::WResize), BindingContext::OnWindow)
    );
    assert_eq!(
        pick_edge_past_the_input_region(false),
        (None, BindingContext::OnCanvas)
    );
}

const PIN_BORDER_6: &str = r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [412, 312]
border_width = 6
"#;

fn zoomed_pin(on: bool) -> (Fixture, impl Fn(f64) -> Point<f64, Logical>) {
    let mut f = fixture(ring_config(on, PIN_BORDER_6));
    let pin = map_pin(&mut f, "pin");
    park_view(&mut f, pt(0.0, 0.0), 2.0);
    let site = pin_site(&mut f, &pin);
    (f, move |out| {
        pt(f64::from(site.x) - out, f64::from(site.y) + 150.0)
    })
}

#[test]
fn with_resize_on_border_a_pins_ring_is_eight_screen_px_at_zoom_two() {
    let (mut f, beside) = zoomed_pin(true);
    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, beside(7.0));
    let seven = shown_resize_cursor(&mut f);
    pointer_to_screen(&mut f, &mouse, beside(9.0));
    let nine = shown_resize_cursor(&mut f);
    assert_eq!((seven, nine), (Some(CursorIcon::WResize), None));
}

#[test]
fn without_resize_on_border_a_pins_ring_is_its_border_in_screen_px_at_zoom_two() {
    let (mut f, beside) = zoomed_pin(false);
    let four = to_canvas(&mut f, beside(4.0));
    let seven = to_canvas(&mut f, beside(7.0));
    assert_eq!(
        (
            f.state().pointer_context(four),
            f.state().pointer_context(seven)
        ),
        (BindingContext::OnWindow, BindingContext::OnCanvas)
    );
}

const BORDER_6: &str = "[decorations]\nborder_width = 6\n";

#[test]
fn without_resize_on_border_a_stand_ins_ring_is_the_global_border() {
    let mut f = fixture(ring_config(false, BORDER_6));
    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 400), Size::from((400, 300)), "s", "S");
    origin_view(&mut f);
    let contexts = (
        f.state().pointer_context(pt(497.0, 550.0)),
        f.state().pointer_context(pt(493.0, 550.0)),
    );
    f.state().dismiss_suspended(sid);
    assert_eq!(
        contexts,
        (BindingContext::OnWindow, BindingContext::OnCanvas)
    );
}

#[test]
fn without_resize_on_border_a_click_on_a_stand_ins_border_focuses_it() {
    let mut f = fixture(ring_config(false, BORDER_6));
    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 400), Size::from((400, 300)), "s", "S");
    let (_, other) = window_at(&mut f, "other", (1100, 400));
    focus(&mut f, &other);
    origin_view(&mut f);
    click(&mut f, &FakeDevice::mouse(), pt(497.0, 550.0), BTN_LEFT);
    let focused = stand_in_focused(&mut f, sid);
    f.state().dismiss_suspended(sid);
    assert!(focused);
}

#[test]
fn a_rule_border_for_a_stand_ins_app_gives_it_no_ring() {
    let mut f = fixture(ring_config(
        false,
        "[[window_rules]]\napp_id = \"s\"\nborder_width = 6\n",
    ));
    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 400), Size::from((400, 300)), "s", "S");
    origin_view(&mut f);
    let context = f.state().pointer_context(pt(497.0, 550.0));
    f.state().dismiss_suspended(sid);
    assert_eq!(context, BindingContext::OnCanvas);
}

fn tap_left_of_target(on: bool, out: f64) -> (bool, bool, bool) {
    let (mut f, _, target, other) =
        target_beside_other(ring_config(on, &format!("{BORDER_4}{ONE_FINGER_TAP}")));
    touch_down(&mut f, left_of_target(out), 0);
    touch_up(&mut f, 0);
    (
        f.state().touch_state.last_three_finger_tap.is_some(),
        is_activated(&target),
        is_activated(&other),
    )
}

#[test]
fn a_tap_on_a_canvas_windows_drawn_border_focuses_it_while_the_band_runs_the_tap_binding() {
    assert_eq!(
        tap_left_of_target(true, 6.0),
        (true, false, true),
        "the band"
    );
    for on in [false, true] {
        assert_eq!(
            tap_left_of_target(on, 2.0),
            (false, true, false),
            "the border, resize_on_border = {on}"
        );
    }
}

#[test]
fn a_tap_on_a_pins_drawn_border_raises_and_focuses_the_pin_and_runs_no_tap_binding() {
    for on in [false, true] {
        let (mut f, pin, behind, probe) = pin_over_window(
            ring_config(on, &format!("{PIN_BORDER_4}{ONE_FINGER_TAP}")),
            2.0,
        );
        focus(&mut f, &behind);
        touch_down(&mut f, probe, 0);
        touch_up(&mut f, 0);
        assert_eq!(
            (
                f.state().touch_state.last_three_finger_tap.is_some(),
                is_activated(&pin),
                is_activated(&behind),
                top_of_stage(&mut f)
            ),
            (false, true, false, Some(StageWindow::Client(pin.clone()))),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn a_touch_on_a_stand_ins_drawn_border_focuses_it_as_on_the_resize_band() {
    for on in [false, true] {
        let mut f = fixture(ring_config(on, BORDER_4));
        let sid =
            f.state()
                .insert_suspended_for_test(1, (500, 400), Size::from((400, 300)), "s", "S");
        let (_, other) = window_at(&mut f, "other", (1100, 400));
        focus(&mut f, &other);
        origin_view(&mut f);
        touch_down(&mut f, pt(498.0, 550.0), 0);
        touch_up(&mut f, 0);
        let focused = stand_in_focused(&mut f, sid);
        f.state().dismiss_suspended(sid);
        assert!(focused, "resize_on_border = {on}");
    }
}

const RIGHT_BORDER_10: &str = "[[window_rules]]\napp_id = \"right\"\nborder_width = 10\n";
const LEFT_BORDER_10: &str = "[[window_rules]]\napp_id = \"left\"\nborder_width = 10\n";
const LEFT_WIDGET: &str = "[[window_rules]]\napp_id = \"left\"\nwidget = true\n";
const BORDER_10: &str = "[decorations]\nborder_width = 10\n";

fn neighbours(
    on: bool,
    toml: &str,
    left_on_top: bool,
) -> (Fixture, (ClientId, Window), (ClientId, Window)) {
    let mut f = fixture(ring_config(on, toml));
    let left = window_at(&mut f, "left", (100, 100));
    let right = window_at(&mut f, "right", (504, 100));
    let (_, elsewhere) = window_at(&mut f, "elsewhere", (1000, 600));
    f.state()
        .raise_window(if left_on_top { &left.1 } else { &right.1 }, false);
    focus(&mut f, &elsewhere);
    origin_view(&mut f);
    (f, left, right)
}

fn neighbour_owner(on: bool, toml: &str, x: f64, left_on_top: bool) -> Option<&'static str> {
    let (mut f, (_, left), (_, right)) = neighbours(on, toml, left_on_top);
    click(&mut f, &FakeDevice::mouse(), pt(x, 250.0), BTN_LEFT);
    match (is_activated(&left), is_activated(&right)) {
        (true, false) => Some("left"),
        (false, true) => Some("right"),
        (false, false) => None,
        (true, true) => panic!("a point with two owners"),
    }
}

#[test]
fn a_click_on_a_border_drawn_over_a_lower_neighbours_content_is_the_borders() {
    for (left_toml, left_is) in [("", "a window"), (LEFT_WIDGET, "a widget")] {
        for on in [false, true] {
            let (mut f, (left_id, left), (_, right)) =
                neighbours(on, &format!("{RIGHT_BORDER_10}{left_toml}"), false);
            click(&mut f, &FakeDevice::mouse(), pt(497.0, 250.0), BTN_LEFT);
            f.double_roundtrip(left_id);
            assert_eq!(
                (
                    is_activated(&right),
                    is_activated(&left),
                    f.client(left_id).state.pointer_buttons.clone()
                ),
                (true, false, Vec::new()),
                "left is {left_is}, resize_on_border = {on}"
            );
        }
    }
}

#[test]
fn a_border_drawn_over_a_lower_neighbours_content_binds_on_window_with_no_client_pointer_focus() {
    for (left_toml, left_is) in [("", "a window"), (LEFT_WIDGET, "a widget")] {
        for on in [false, true] {
            let (mut f, ..) = neighbours(on, &format!("{RIGHT_BORDER_10}{left_toml}"), false);
            pointer_to(&mut f, &FakeDevice::mouse(), pt(497.0, 250.0));
            assert_eq!(
                (
                    pointer_focus(&mut f),
                    f.state().pointer_context(pt(497.0, 250.0))
                ),
                (None, BindingContext::OnWindow),
                "left is {left_is}, resize_on_border = {on}"
            );
        }
    }
}

#[test]
fn hover_on_a_border_drawn_over_a_lower_neighbours_content_focuses_the_borders_window() {
    for (left_toml, left_is) in [("", "a window"), (LEFT_WIDGET, "a widget")] {
        for on in [false, true] {
            let toml = format!("focus_follows_mouse = true\n{RIGHT_BORDER_10}{left_toml}");
            let (mut f, (_, left), (_, right)) = neighbours(on, &toml, false);
            hover(&mut f, pt(497.0, 250.0));
            assert_eq!(
                (is_activated(&right), is_activated(&left)),
                (true, false),
                "left is {left_is}, resize_on_border = {on}"
            );
        }
    }
}

fn click_on_a_border_over_left(on: bool, button: u32) -> (bool, bool, bool, Vec<(u32, u32)>) {
    let (mut f, (left_id, left), (_, right)) = neighbours(on, RIGHT_BORDER_10, false);
    click(&mut f, &FakeDevice::mouse(), pt(497.0, 250.0), button);
    f.double_roundtrip(left_id);
    (
        is_activated(&right),
        is_activated(&left),
        top_of_stage(&mut f) == Some(StageWindow::Client(right)),
        f.client(left_id).state.pointer_buttons.clone(),
    )
}

#[test]
fn a_right_click_on_a_border_over_a_lower_neighbour_raises_and_focuses_the_borders_window() {
    for on in [false, true] {
        assert_eq!(
            click_on_a_border_over_left(on, BTN_RIGHT),
            (true, false, true, Vec::new()),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn a_middle_click_on_a_border_over_a_lower_neighbour_raises_and_focuses_the_borders_window() {
    assert_eq!(
        click_on_a_border_over_left(false, BTN_MIDDLE),
        (true, false, true, Vec::new())
    );
}

const LEFT_MOVABLE_WIDGET_BORDER_10: &str =
    "[[window_rules]]\napp_id = \"left\"\nwidget = \"movable\"\nborder_width = 10\n";

#[test]
fn a_border_between_a_widget_and_a_window_follows_the_paint_order_not_the_stage() {
    for (toml, probe, owners) in [
        (
            format!("{RIGHT_BORDER_10}{LEFT_WIDGET}"),
            497.0,
            vec!["right"],
        ),
        (LEFT_MOVABLE_WIDGET_BORDER_10.to_owned(), 507.0, vec![]),
    ] {
        let (mut f, (_, left), _) = neighbours(false, &toml, false);
        let left = StageWindow::Client(left);
        f.state().raise_window(left.client().unwrap(), false);
        assert_eq!(
            top_of_stage(&mut f).as_ref(),
            Some(&left),
            "setup: the widget is above the window in the stage"
        );
        let named: Vec<&str> = f
            .state()
            .ring_owners_at(pt(probe, 250.0))
            .iter()
            .map(|owner| if *owner == left { "left" } else { "right" })
            .collect();
        assert_eq!(named, owners, "x = {probe}");
    }
}

fn neighbour_press_edges(toml: &str, x: f64, left_on_top: bool) -> [Option<ResizeEdge>; 2] {
    let (mut f, (_, left), (_, right)) = neighbours(true, toml, left_on_top);
    let mouse = FakeDevice::mouse();
    pointer_to(&mut f, &mouse, pt(x, 250.0));
    press(&mut f, &mouse, BTN_LEFT);
    let edges = [resizing_edge(&left), resizing_edge(&right)];
    release(&mut f, &mouse, BTN_LEFT);
    edges
}

#[test]
fn with_resize_on_border_a_nearer_neighbours_band_never_takes_a_border_from_either_side() {
    for left_on_top in [false, true] {
        assert_eq!(
            neighbour_press_edges(RIGHT_BORDER_10, 501.0, left_on_top),
            [None, Some(ResizeEdge::Left)],
            "right bordered, left on top: {left_on_top}"
        );
        assert_eq!(
            neighbour_press_edges(LEFT_BORDER_10, 503.0, left_on_top),
            [Some(ResizeEdge::Right), None],
            "left bordered, left on top: {left_on_top}"
        );
    }
}

#[test]
fn with_resize_on_border_hover_on_a_border_inside_a_nearer_neighbours_band_focuses_the_borders_window()
 {
    let toml = format!("focus_follows_mouse = true\n{RIGHT_BORDER_10}");
    let (mut f, (_, left), (_, right)) = neighbours(true, &toml, false);
    hover(&mut f, pt(501.0, 250.0));
    assert_eq!((is_activated(&right), is_activated(&left)), (true, false));
}

#[test]
fn where_two_borders_cross_the_window_painted_above_owns_each_point_from_either_side() {
    for on in [false, true] {
        for left_on_top in [false, true] {
            let upper = if left_on_top { "left" } else { "right" };
            for x in [497.0, 502.0, 507.0] {
                assert_eq!(
                    neighbour_owner(on, BORDER_10, x, left_on_top),
                    Some(upper),
                    "resize_on_border = {on}, left on top: {left_on_top}, x = {x}"
                );
            }
        }
    }
}

#[test]
fn every_point_across_a_gap_between_neighbours_has_at_most_one_ring_owner() {
    for on in [false, true] {
        for toml in [BORDER_10, RIGHT_BORDER_10, LEFT_BORDER_10] {
            for left_on_top in [false, true] {
                let (mut f, (_, left), (_, right)) = neighbours(on, toml, left_on_top);
                let (upper, upper_border) = if left_on_top {
                    (left, 500.0..510.0)
                } else {
                    (right, 494.0..504.0)
                };
                for step in 0..=80 {
                    let x = 480.0 + f64::from(step) * 0.5;
                    let owners = f.state().ring_owners_at(pt(x, 250.0));
                    let case = format!(
                        "{toml:?}, resize_on_border = {on}, left on top: {left_on_top}, x = {x}"
                    );
                    assert!(owners.len() <= 1, "two owners: {case}");
                    if toml == BORDER_10 && upper_border.contains(&x) {
                        assert_eq!(owners, vec![StageWindow::Client(upper.clone())], "{case}");
                    }
                }
            }
        }
    }
}

fn alt_middle_fits(
    f: &mut Fixture,
    target: &Window,
    other: &Window,
    at: Point<f64, Logical>,
) -> (bool, bool) {
    let mouse = FakeDevice::mouse();
    pointer_to(f, &mouse, at);
    key_press(f, KEY_LEFTALT);
    press(f, &mouse, BTN_MIDDLE);
    let fits = (
        f.state().stage.is_fit(target),
        f.state().stage.is_fit(other),
    );
    release(f, &mouse, BTN_MIDDLE);
    key_release(f, KEY_LEFTALT);
    fits
}

#[test]
fn an_action_binding_on_a_windows_title_bar_border_or_band_acts_on_that_window() {
    let (mut f, _, target, other) = target_beside_other(ring_config(true, ""));
    give_ssd(&mut f, &target);
    let bar = f64::from(f.state().config.decorations.title_bar_height);
    assert_eq!(
        alt_middle_fits(&mut f, &target, &other, pt(600.0, 400.0 - bar / 2.0)),
        (true, false),
        "the title bar"
    );
    for on in [false, true] {
        let (mut f, _, target, other) = target_beside_other(ring_config(on, BORDER_4));
        assert_eq!(
            alt_middle_fits(&mut f, &target, &other, left_of_target(2.0)),
            (true, false),
            "the drawn border, resize_on_border = {on}"
        );
    }
    let (mut f, _, target, other) = target_beside_other(ring_config(true, ""));
    assert_eq!(
        alt_middle_fits(&mut f, &target, &other, left_of_target(4.0)),
        (true, false),
        "the band"
    );
}

#[test]
fn a_right_click_on_a_title_bar_over_a_lower_window_raises_and_focuses_the_bars_window() {
    for on in [false, true] {
        let (mut f, lower, upper) = stacked_pair(ring_config(on, ""));
        give_ssd(&mut f, &upper);
        focus_in_place(&mut f, &lower);
        let bar = f64::from(f.state().config.decorations.title_bar_height);
        click(
            &mut f,
            &FakeDevice::mouse(),
            pt(700.0, 400.0 - bar / 2.0),
            BTN_RIGHT,
        );
        assert_eq!(
            (
                is_activated(&upper),
                is_activated(&lower),
                top_of_stage(&mut f)
            ),
            (true, false, Some(StageWindow::Client(upper.clone()))),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn without_resize_on_border_a_press_on_a_windows_border_closes_the_menu_open_on_it() {
    let mut f = fixture(ring_config(false, BORDER_4));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "target", (400, 300));
    let target = window_by_app_id(&mut f, "target").unwrap();
    f.state()
        .map_window(StageWindow::Client(target.clone()), (500, 400), false);
    focus(&mut f, &target);
    origin_view(&mut f);
    let menu = open_grabbed_popup(&mut f, id, &surface, 1);
    assert!(
        f.state().popup_grab.is_some(),
        "setup: the menu holds a grab"
    );

    click(&mut f, &FakeDevice::mouse(), left_of_target(2.0), BTN_LEFT);
    f.double_roundtrip(id);

    assert!(f.client(id).popup(&menu).popup_done);
}

#[test]
fn without_resize_on_border_a_right_press_on_a_windows_border_closes_the_menu_open_on_it() {
    let mut f = fixture(ring_config(false, BORDER_4));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "target", (400, 300));
    let target = window_by_app_id(&mut f, "target").unwrap();
    f.state()
        .map_window(StageWindow::Client(target.clone()), (500, 400), false);
    focus(&mut f, &target);
    origin_view(&mut f);
    let menu = open_grabbed_popup(&mut f, id, &surface, 1);
    assert!(
        f.state().popup_grab.is_some(),
        "setup: the menu holds a grab"
    );

    click(&mut f, &FakeDevice::mouse(), left_of_target(2.0), BTN_RIGHT);
    f.double_roundtrip(id);

    assert!(f.client(id).popup(&menu).popup_done);
}

#[test]
fn without_resize_on_border_a_press_on_a_windows_border_closes_a_bars_pointer_only_menu() {
    let (mut f, ..) = target_beside_other(ring_config(false, BORDER_4));
    let bid = f.add_client();
    let created = f.client(bid).create_layer(None, Layer::Top, "bar");
    let bar = created.surface.clone();
    created.set_configure_props(LayerConfigureProps {
        size: Some((300, 40)),
        anchor: Some(Anchor::Top),
        ..Default::default()
    });
    created.commit();
    f.roundtrip(bid);
    let layer = f.client(bid).layer(&bar);
    layer.set_size(300, 40);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(bid);

    let mouse = FakeDevice::mouse();
    pointer_to_screen(&mut f, &mouse, pt(900.0, 8.0));
    press(&mut f, &mouse, BTN_RIGHT);
    release(&mut f, &mouse, BTN_RIGHT);
    f.double_roundtrip(bid);
    let popup = f.client(bid).create_layer_popup(&bar);
    let menu = popup.surface.clone();
    popup.commit();
    f.roundtrip(bid);
    let popup = f.client(bid).popup(&menu);
    popup.grab(1);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(bid);
    assert!(
        f.state().popup_grab.is_some() && !f.state().seat.get_keyboard().unwrap().is_grabbed(),
        "setup: the menu holds the pointer only"
    );

    click(&mut f, &mouse, left_of_target(2.0), BTN_LEFT);
    f.double_roundtrip(bid);

    assert!(f.client(bid).popup(&menu).popup_done);
}

const AUTO_NAVIGATE_BORDER_4: &str =
    "[navigation]\nauto_navigate_on_click = true\n\n[decorations]\nborder_width = 4\n";

#[test]
fn without_resize_on_border_a_click_on_a_border_navigates_to_its_window() {
    let mut f = fixture(ring_config(false, AUTO_NAVIGATE_BORDER_4));
    let (_, window) = window_at(&mut f, "w", (1700, 400));
    let (_, other) = window_at(&mut f, "other", (500, 400));
    focus(&mut f, &other);
    origin_view(&mut f);
    assert!(
        !f.state().window_fully_in_viewport(&window),
        "setup: the window hangs off the output"
    );

    click(&mut f, &FakeDevice::mouse(), pt(1698.0, 550.0), BTN_LEFT);

    assert!(f.state().camera_target().is_some());
}

fn finger_drag_pans(f: &mut Fixture, from: Point<f64, Logical>) -> bool {
    let camera = f.state().camera();
    touch_down(f, from, 0);
    for step in 1..=3 {
        touch_motion(f, from + pt(20.0 * f64::from(step), 0.0), 0);
    }
    let panned = f.state().camera() != camera;
    touch_up(f, 0);
    panned
}

#[test]
fn a_touch_on_a_canvas_windows_drawn_border_raises_and_focuses_it() {
    for on in [false, true] {
        let (mut f, _, target, other) = target_beside_other(ring_config(on, BORDER_4));
        touch_down(&mut f, left_of_target(2.0), 0);
        touch_up(&mut f, 0);
        assert_eq!(
            (
                is_activated(&target),
                is_activated(&other),
                top_of_stage(&mut f)
            ),
            (true, false, Some(StageWindow::Client(target.clone()))),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn a_finger_drag_from_a_canvas_windows_drawn_border_pans_moves_and_resizes_nothing() {
    for on in [false, true] {
        let (mut f, _, target, _) = target_beside_other(ring_config(on, BORDER_4));
        let panned = finger_drag_pans(&mut f, left_of_target(2.0));
        assert_eq!(
            (
                panned,
                window_position(&mut f, &target),
                resizing_edge(&target)
            ),
            (false, Point::from((500, 400)), None),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn a_finger_drag_from_a_pins_drawn_border_does_not_pan() {
    for on in [false, true] {
        let (mut f, _, _, probe) = pin_over_window(ring_config(on, PIN_BORDER_4), 2.0);
        assert!(!finger_drag_pans(&mut f, probe), "resize_on_border = {on}");
    }
}

#[test]
fn a_finger_drag_from_a_stand_ins_drawn_border_does_not_pan() {
    for on in [false, true] {
        let mut f = fixture(ring_config(on, BORDER_4));
        let sid =
            f.state()
                .insert_suspended_for_test(1, (500, 400), Size::from((400, 300)), "s", "S");
        origin_view(&mut f);
        let panned = finger_drag_pans(&mut f, pt(498.0, 550.0));
        f.state().dismiss_suspended(sid);
        assert!(!panned, "resize_on_border = {on}");
    }
}

#[test]
fn a_finger_drag_from_the_invisible_band_still_pans() {
    let (mut f, ..) = target_beside_other(ring_config(true, BORDER_4));
    assert!(
        finger_drag_pans(&mut f, left_of_target(6.0)),
        "a canvas window"
    );
    let (mut f, _, _, probe) = pin_over_window(ring_config(true, PIN_BORDER_4), 6.0);
    assert!(finger_drag_pans(&mut f, probe), "a pin");
}

#[test]
fn a_touch_on_a_movable_widgets_border_focuses_it_without_a_raise() {
    for on in [false, true] {
        let mut f = fixture(ring_config(on, TWO_MOVABLE_WIDGETS_BORDER_4));
        let (_, low) = window_at(&mut f, "low", (500, 400));
        window_at(&mut f, "high", (1100, 400));
        let (_, other) = window_at(&mut f, "other", (500, 800));
        focus(&mut f, &other);
        origin_view(&mut f);
        let order: Vec<StageWindow> = f.state().stage.windows().cloned().collect();

        touch_down(&mut f, pt(498.0, 550.0), 0);
        touch_up(&mut f, 0);

        let after: Vec<StageWindow> = f.state().stage.windows().cloned().collect();
        assert_eq!(
            (keyboard_focus(&mut f), after),
            (Some(server_surface(&low)), order.clone()),
            "resize_on_border = {on}"
        );
    }
}

#[test]
fn a_three_finger_tap_centred_on_a_border_focuses_the_borders_window() {
    for on in [false, true] {
        let (mut f, lower, upper) = stacked_pair(ring_config(on, BORDER_4));
        focus_in_place(&mut f, &lower);
        for (slot, at) in [
            (0, pt(300.0, 550.0)),
            (1, pt(700.0, 500.0)),
            (2, pt(794.0, 600.0)),
        ] {
            touch_down(&mut f, at, slot);
        }
        for slot in 0..3 {
            touch_up(&mut f, slot);
        }
        assert_eq!(
            (is_activated(&upper), is_activated(&lower)),
            (true, false),
            "resize_on_border = {on}"
        );
    }
}
