use asciiwm::config::BindingContext;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::utils::{Logical, Point};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::xdg::shell::client::xdg_positioner::{
    Anchor, ConstraintAdjustment, Gravity,
};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::decorations::DecorationHit;
use crate::input::PinnedChrome;
use crate::state::output_state;

use super::client::{ClientId, PopupProps};
use super::input_backend::{key_press, key_release};
use super::{
    Fixture, PositionOfI32, config, first_popup_surface, keyboard_focus, map_layer_popup_with,
    map_popup, map_popup_with, map_top_layer, map_window, park_view, popups_tracked_on,
    server_surface, window_by_app_id,
};

fn pt(x: f64, y: f64) -> Point<f64, Logical> {
    Point::from((x, y))
}

pub(super) fn grow_popup(f: &mut Fixture, id: ClientId, surface: &WlSurface, size: (u16, u16)) {
    let popup = f.client(id).popup(surface);
    popup.set_size(size.0, size.1);
    popup.commit();
    f.double_roundtrip(id);
}

#[test]
fn popup_maps_and_is_tracked() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));
    let popup = map_popup(&mut f, id, &parent);

    let window = window_by_app_id(&mut f, "parent").unwrap();
    let root = server_surface(&window);
    assert_eq!(
        popups_tracked_on(&root),
        1,
        "compositor should track the mapped popup on its parent"
    );

    let cfgs = f.client(id).popup(&popup).format_recent_configures();
    assert!(!cfgs.is_empty(), "popup should have received a configure");
    assert!(
        !f.client(id).popup(&popup).popup_done,
        "a freshly mapped popup must not be dismissed"
    );

    f.client(id).popup(&popup).destroy();
    f.double_roundtrip(id);
}

#[test]
fn popup_orphaned_when_parent_closes_reaps_cleanly() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));
    let popup = map_popup(&mut f, id, &parent);

    let window = window_by_app_id(&mut f, "parent").unwrap();
    let root = server_surface(&window);
    let popup_server = first_popup_surface(&root).unwrap();

    f.client(id).window(&parent).destroy();
    f.double_roundtrip(id);
    f.pump(5);
    f.roundtrip(id);

    assert!(
        !f.client(id).popup(&popup).popup_done,
        "asciiwm sends no popup_done on parent close"
    );
    assert!(
        f.state().popups.find_popup(&popup_server).is_some(),
        "orphaned popup stays tracked until its own surface is destroyed"
    );

    f.client(id).popup(&popup).destroy();
    f.double_roundtrip(id);
    f.pump(3);
    assert!(
        f.state().popups.find_popup(&popup_server).is_none(),
        "popup must be reaped once its surface is destroyed"
    );
}

#[test]
fn popup_grab_with_unrecognized_serial_is_honored() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));

    let popup = f.client(id).create_popup(&parent);
    let popup_surface = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);

    let popup = f.client(id).popup(&popup_surface);
    popup.grab(999_999);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);

    assert!(
        f.state().popup_grab.is_some(),
        "grab should be installed despite the bogus serial"
    );
    assert!(
        !f.client(id).popup(&popup_surface).popup_done,
        "popup must not be dismissed for an unrecognized grab serial"
    );

    let window = window_by_app_id(&mut f, "parent").unwrap();
    let root = server_surface(&window);
    assert_eq!(popups_tracked_on(&root), 1);

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn client_crash_with_open_popup_reaps_everything() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));

    let popup = f.client(id).create_popup(&parent);
    let popup_surface = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);
    let popup = f.client(id).popup(&popup_surface);
    popup.grab(1);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);

    let window = window_by_app_id(&mut f, "parent").unwrap();
    let root = server_surface(&window);
    let popup_server = first_popup_surface(&root).unwrap();
    assert!(f.state().popup_grab.is_some());

    f.kill_client(id);
    f.pump(20);

    assert!(
        f.state().popups.find_popup(&popup_server).is_none(),
        "popup must be reaped when its client dies"
    );
    assert!(
        f.state().popup_grab.is_none(),
        "popup grab must be released when its client dies"
    );
}

pub(super) fn open_grabbed_popup(
    f: &mut Fixture,
    id: ClientId,
    parent: &WlSurface,
    serial: u32,
) -> WlSurface {
    let popup = f.client(id).create_popup(parent);
    let surface = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);
    let popup = f.client(id).popup(&surface);
    popup.grab(serial);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

const KEY_Z: u32 = 44;

#[test]
fn a_submenu_grabs_after_a_key_moved_the_focus_onto_its_menu() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));
    let root = server_surface(&window_by_app_id(&mut f, "parent").unwrap());
    assert_eq!(
        keyboard_focus(&mut f),
        Some(root.clone()),
        "test setup bug: the window must hold the keyboard"
    );

    let menu = open_grabbed_popup(&mut f, id, &parent, 1);
    key_press(&mut f, KEY_Z);
    key_release(&mut f, KEY_Z);
    assert_eq!(
        keyboard_focus(&mut f),
        first_popup_surface(&root),
        "test setup bug: a key through the grab must seat keyboard focus on the menu"
    );

    let submenu = open_grabbed_popup(&mut f, id, &menu, 2);

    assert!(
        !f.client(id).popup(&submenu).popup_done,
        "the submenu's grab must be honored, not dismissed"
    );
    assert!(
        !f.client(id).popup(&menu).popup_done,
        "the menu must stay open under its submenu"
    );
    assert!(
        f.state().popup_grab.is_some(),
        "the submenu must hold the popup grab"
    );
}

#[test]
fn a_closing_menu_ends_its_own_keyboard_grab_and_no_other() {
    use smithay::desktop::PopupKeyboardGrab;
    use smithay::wayland::input_method::InputMethodKeyboardGrab;

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let parent = map_window(&mut f, id, "parent", (400, 300));
    let keyboard = f.state().seat.get_keyboard().unwrap();
    let grab_is_popups = |f: &mut Fixture| {
        f.state()
            .seat
            .get_keyboard()
            .unwrap()
            .with_grab(|_, g| g.is::<PopupKeyboardGrab<crate::state::AsciiWm>>())
    };

    let menu = open_grabbed_popup(&mut f, id, &parent, 1);
    assert_eq!(
        grab_is_popups(&mut f),
        Some(true),
        "test setup bug: the menu must hold the keyboard grab"
    );
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    keyboard.set_grab(f.state(), InputMethodKeyboardGrab::default(), serial);
    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
    assert!(
        f.state().popup_grab.is_none(),
        "test setup bug: the menu's grab must be torn down"
    );
    assert_eq!(
        grab_is_popups(&mut f),
        Some(false),
        "the input method's keyboard grab must survive the menu's teardown"
    );
    keyboard.unset_grab(f.state());

    let menu = open_grabbed_popup(&mut f, id, &parent, 2);
    assert_eq!(
        grab_is_popups(&mut f),
        Some(true),
        "test setup bug: the second menu must hold the keyboard grab"
    );
    f.state().tear_down_popup_grab();
    assert!(
        !keyboard.is_grabbed(),
        "the menu's own keyboard grab must end with it"
    );
    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}

#[test]
fn a_popup_grab_from_a_window_without_the_keyboard_is_refused() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let behind = map_window(&mut f, id, "behind", (400, 300));
    map_window(&mut f, id, "front", (400, 300));
    let front = server_surface(&window_by_app_id(&mut f, "front").unwrap());
    assert_eq!(
        keyboard_focus(&mut f),
        Some(front.clone()),
        "test setup bug: the window mapped last must hold the keyboard"
    );

    let popup = open_grabbed_popup(&mut f, id, &behind, 1);

    assert!(
        f.client(id).popup(&popup).popup_done,
        "a window without the keyboard must have its menu dismissed"
    );
    assert!(
        f.state().popup_grab.is_none(),
        "a window without the keyboard must not hold a popup grab"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(front),
        "the focused window must keep the keyboard"
    );
}

#[test]
fn overhanging_popup_keeps_parent_hit_testable() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));
    let popup_surface = map_popup(&mut f, id, &parent);

    let window = window_by_app_id(&mut f, "parent").unwrap();
    let win_pos = f.state().stage.position_of_i32(&window).unwrap();
    let popup_pos = f.client(id).popup(&popup_surface).pending_configure.pos;

    let overhang: smithay::utils::Point<f64, smithay::utils::Logical> = (
        f64::from(win_pos.x + popup_pos.0),
        f64::from(win_pos.y + popup_pos.1),
    )
        .into();

    #[allow(clippy::disallowed_methods)]
    let mut parent_only_bbox = window.bbox();
    parent_only_bbox.loc += win_pos - window.geometry().loc;
    assert!(
        !parent_only_bbox.to_f64().contains(overhang),
        "test setup bug: overhang point {overhang:?} is inside the parent's own bbox {parent_only_bbox:?}"
    );

    let hit = f.state().element_under(overhang).map(|(w, _)| w.clone());
    assert_eq!(
        hit,
        Some(window.clone()),
        "a point over the popup's overhang must still hit-test to the parent window"
    );

    let far_away: smithay::utils::Point<f64, smithay::utils::Logical> = (
        f64::from(win_pos.x) - 10_000.0,
        f64::from(win_pos.y) - 10_000.0,
    )
        .into();
    assert!(
        f.state().element_under(far_away).is_none(),
        "a point far from both the window and the popup must hit nothing"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn popup_over_the_parents_resize_band_is_not_a_chrome_hit() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));
    let popup_surface = map_popup(&mut f, id, &parent);
    grow_popup(&mut f, id, &popup_surface, (200, 100));

    let window = window_by_app_id(&mut f, "parent").unwrap();
    let win_pos = f.state().stage.position_of_i32(&window).unwrap();
    let probe = pt(f64::from(win_pos.x) - 4.0, f64::from(win_pos.y) + 10.0);

    let popup_server = first_popup_surface(&server_surface(&window)).unwrap();
    assert_eq!(
        f.state().surface_under(probe, None).map(|(t, _)| t.0),
        Some(popup_server),
        "test setup bug: the probe must land on the popup, not just near it"
    );

    let hit = f.state().decoration_under(probe).map(|(_, hit)| hit);
    assert!(
        hit.is_none(),
        "a band point covered by the window's own popup must not be chrome, got {hit:?}"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn resize_band_uncovered_by_the_popup_still_reports_chrome() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));
    let popup_surface = map_popup(&mut f, id, &parent);
    grow_popup(&mut f, id, &popup_surface, (200, 100));

    let window = window_by_app_id(&mut f, "parent").unwrap();
    let win_pos = f.state().stage.position_of_i32(&window).unwrap();
    let probe = pt(f64::from(win_pos.x) + 404.0, f64::from(win_pos.y) + 150.0);

    let hit = f.state().decoration_under(probe).map(|(_, hit)| hit);
    assert!(
        matches!(
            hit,
            Some(DecorationHit::ResizeBorder(xdg_toplevel::ResizeEdge::Right))
        ),
        "an uncovered resize band must still report chrome, got {hit:?}"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn a_windows_own_shadow_does_not_occlude_its_resize_band() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let shadow = Point::<i32, Logical>::from((26, 23));
    let surface = map_window(
        &mut f,
        id,
        "shadowed",
        ((400 + shadow.x * 2) as u16, (300 + shadow.y * 2) as u16),
    );
    f.client(id)
        .window(&surface)
        .set_geometry(shadow.x, shadow.y, 400, 300);
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);

    let window = window_by_app_id(&mut f, "shadowed").unwrap();
    assert_eq!(
        window.geometry().loc,
        shadow,
        "test setup bug: the window must carry the shadow offset"
    );
    let win_pos = f.state().stage.position_of_i32(&window).unwrap();
    let probe = pt(f64::from(win_pos.x) - 4.0, f64::from(win_pos.y) + 10.0);

    assert!(
        f.state().element_under(probe).is_some(),
        "test setup bug: the shadow must really cover the probe"
    );

    let hit = f.state().decoration_under(probe).map(|(_, hit)| hit);
    assert!(
        matches!(
            hit,
            Some(DecorationHit::ResizeBorder(xdg_toplevel::ResizeEdge::Left))
        ),
        "the window's own shadow must not occlude its resize band, got {hit:?}"
    );
}

#[test]
fn popup_over_a_pinned_parents_resize_band_is_not_a_chrome_hit() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [200, 150]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "pin", (200, 150));
    let popup_surface = map_popup(&mut f, id, &parent);
    grow_popup(&mut f, id, &popup_surface, (200, 100));

    let window = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    let pin = site.screen_pos;

    let uncovered = pt(f64::from(pin.x) + 204.0, f64::from(pin.y) + 75.0);
    let chrome = f.state().pinned_decoration_under(uncovered);
    assert!(
        matches!(
            chrome,
            PinnedChrome::Hit(
                _,
                DecorationHit::ResizeBorder(xdg_toplevel::ResizeEdge::Right)
            )
        ),
        "test setup bug: the pinned window's uncovered band must report chrome, got {chrome:?}"
    );

    let covered = pt(f64::from(pin.x) - 4.0, f64::from(pin.y) + 10.0);
    let hit = f.state().pinned_decoration_under(covered);
    assert!(
        matches!(hit, PinnedChrome::Covered),
        "a pinned band point covered by the window's own popup must read as covered, \
         not as a point no pin reaches, got {hit:?}"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn binding_context_over_a_popup_covered_band_stays_on_window() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));
    let popup_surface = map_popup(&mut f, id, &parent);
    grow_popup(&mut f, id, &popup_surface, (200, 100));

    let window = window_by_app_id(&mut f, "parent").unwrap();
    let win_pos = f.state().stage.position_of_i32(&window).unwrap();
    let probe = pt(f64::from(win_pos.x) - 4.0, f64::from(win_pos.y) + 10.0);

    let chrome = f.state().decoration_under(probe).map(|(_, hit)| hit);
    assert!(
        chrome.is_none(),
        "test setup bug: the probe must sit where the chrome walk falls silent, got {chrome:?}"
    );
    assert_eq!(
        f.state().pointer_context(probe),
        BindingContext::OnWindow,
        "a point over a popup is on-window whether or not the chrome walk answers"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn window_for_surface_root_resolves_popups_to_their_toplevel() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));
    let menu = map_popup(&mut f, id, &parent);
    let submenu = map_popup(&mut f, id, &menu);

    let window = window_by_app_id(&mut f, "parent").unwrap();
    let root = server_surface(&window);

    let popups: Vec<_> = smithay::desktop::PopupManager::popups_for_surface(&root)
        .map(|(kind, _)| kind.wl_surface().clone())
        .collect();
    assert_eq!(
        popups.len(),
        2,
        "test setup bug: both the menu and its submenu must be tracked"
    );

    assert_eq!(
        f.state().window_for_surface(&popups[0]),
        None,
        "a popup surface is not a stage window's own surface — the gap this resolves"
    );
    for popup in &popups {
        assert_eq!(
            f.state().window_for_surface_root(popup),
            Some(window.clone()),
            "every popup in the chain must resolve to the toplevel it hangs off"
        );
    }
    assert_eq!(
        f.state().window_for_surface_root(&root),
        Some(window.clone()),
        "a toplevel's own surface still resolves to itself"
    );

    f.client(id).popup(&submenu).destroy();
    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}

#[test]
fn overhanging_popup_on_layer_widget_is_hit_testable() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
position = [0, 0]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let layer = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Top, "widget");
    let layer_surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((200, 150)),
        ..Default::default()
    });
    layer.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&layer_surface);
    layer.set_size(200, 150);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    let popup = f.client(id).create_layer_popup(&layer_surface);
    let popup_surface = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);

    let popup = f.client(id).popup(&popup_surface);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);

    let cl_pos = f.state().canvas_layers[0].position.unwrap();
    let popup_pos = f.client(id).popup(&popup_surface).pending_configure.pos;
    let overhang: smithay::utils::Point<f64, smithay::utils::Logical> = (
        cl_pos.x() + f64::from(popup_pos.0),
        cl_pos.y() + f64::from(popup_pos.1),
    )
        .into();

    let mut widget_only_bbox = f.state().canvas_layers[0].surface.bbox().to_f64();
    widget_only_bbox.loc += cl_pos.to_f64();
    assert!(
        !widget_only_bbox.contains(overhang),
        "test setup bug: overhang point {overhang:?} is inside the widget's own bbox {widget_only_bbox:?}"
    );

    let widget_root = f.state().canvas_layers[0].surface.wl_surface().clone();
    let popup_server_surface = first_popup_surface(&widget_root).unwrap();
    assert_eq!(
        popups_tracked_on(&widget_root),
        1,
        "a layer-parented popup must be tracked exactly once — a duplicate tree entry renders it twice"
    );

    let hit = f.state().canvas_layer_under(overhang).map(|(t, _)| t.0);
    assert_eq!(
        hit,
        Some(popup_server_surface),
        "a point over the popup's overhang must hit-test to the popup surface"
    );

    let far_away: smithay::utils::Point<f64, smithay::utils::Logical> =
        (cl_pos.x() - 10_000.0, cl_pos.y() - 10_000.0).into();
    assert!(
        f.state().canvas_layer_under(far_away).is_none(),
        "a point far from both the widget and the popup must hit nothing"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn activation_with_serial_moves_focus() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let target = map_window(&mut f, id, "target", (400, 300));
    let requester = map_window(&mut f, id, "requester", (400, 300));

    let requester_win = window_by_app_id(&mut f, "requester").unwrap();
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&requester_win)));

    f.client(id).request_activation_token(&requester, true);
    f.roundtrip(id);
    f.client(id).activate(&target);
    f.double_roundtrip(id);

    let target_win = window_by_app_id(&mut f, "target").unwrap();
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&target_win)),
        "activation with a valid serial must move focus to the target"
    );
}

#[test]
fn activation_without_serial_does_not_move_focus() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let target = map_window(&mut f, id, "target", (400, 300));
    let requester = map_window(&mut f, id, "requester", (400, 300));

    let requester_win = window_by_app_id(&mut f, "requester").unwrap();
    let requester_surface = server_surface(&requester_win);
    assert_eq!(keyboard_focus(&mut f), Some(requester_surface.clone()));

    f.client(id).request_activation_token(&requester, false);
    f.roundtrip(id);
    f.client(id).activate(&target);
    f.double_roundtrip(id);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(requester_surface),
        "activation without a serial must not steal focus"
    );
}

#[test]
fn activating_an_open_window_for_another_client_ends_the_launch_cursor() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let app = f.add_client();
    let target = map_window(&mut f, app, "target", (400, 300));
    let daemon = f.add_client();
    let notification = map_window(&mut f, daemon, "notification", (400, 300));

    f.client(daemon)
        .request_activation_token(&notification, true);
    f.roundtrip(daemon);
    let cursor = &f.state().cursor;
    assert!(
        cursor.exec_cursor_deadline.is_some() && cursor.exec_cursor_show_at.is_some(),
        "precondition: the token started the launch cursor"
    );

    let token = f.client(daemon).state.activation_token.clone();
    f.client(app).state.activation_token = token;
    f.client(app).activate(&target);
    f.double_roundtrip(app);

    let target_win = window_by_app_id(&mut f, "target").unwrap();
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&target_win)));
    let cursor = &f.state().cursor;
    assert!(cursor.exec_cursor_deadline.is_none());
    assert!(cursor.exec_cursor_show_at.is_none());
}

#[test]
fn activating_an_open_window_for_another_client_clears_the_wait_cursor() {
    use smithay::input::pointer::{CursorIcon, CursorImageStatus};

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let app = f.add_client();
    let target = map_window(&mut f, app, "target", (400, 300));
    let daemon = f.add_client();
    let notification = map_window(&mut f, daemon, "notification", (400, 300));

    f.client(daemon)
        .request_activation_token(&notification, true);
    f.roundtrip(daemon);
    f.state().cursor.exec_cursor_show_at = None;
    f.state().cursor.cursor_status = CursorImageStatus::Named(CursorIcon::Wait);

    let token = f.client(daemon).state.activation_token.clone();
    f.client(app).state.activation_token = token;
    f.client(app).activate(&target);
    f.double_roundtrip(app);

    assert_eq!(
        f.state().cursor.cursor_status,
        CursorImageStatus::default_named()
    );
}

#[test]
fn activating_an_open_window_keeps_a_cursor_the_client_set() {
    use smithay::input::pointer::{CursorIcon, CursorImageStatus};

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let app = f.add_client();
    let target = map_window(&mut f, app, "target", (400, 300));
    let daemon = f.add_client();
    let notification = map_window(&mut f, daemon, "notification", (400, 300));

    f.client(daemon)
        .request_activation_token(&notification, true);
    f.roundtrip(daemon);
    f.state().cursor.cursor_status = CursorImageStatus::Named(CursorIcon::Text);

    let token = f.client(daemon).state.activation_token.clone();
    f.client(app).state.activation_token = token;
    f.client(app).activate(&target);
    f.double_roundtrip(app);

    let cursor = &f.state().cursor;
    assert!(cursor.exec_cursor_deadline.is_none());
    assert!(cursor.exec_cursor_show_at.is_none());
    assert_eq!(
        cursor.cursor_status,
        CursorImageStatus::Named(CursorIcon::Text)
    );
}

#[test]
fn a_refused_activation_leaves_the_launch_cursor_pending() {
    use std::time::{Duration, Instant};

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let app = f.add_client();
    let target = map_window(&mut f, app, "target", (400, 300));
    let daemon = f.add_client();
    let notification = map_window(&mut f, daemon, "notification", (400, 300));
    let notification_win = window_by_app_id(&mut f, "notification").unwrap();

    f.client(daemon)
        .request_activation_token(&notification, false);
    f.roundtrip(daemon);
    let now = Instant::now();
    f.state().cursor.exec_cursor_show_at = Some(now + Duration::from_millis(150));
    f.state().cursor.exec_cursor_deadline = Some(now + Duration::from_secs(5));

    let token = f.client(daemon).state.activation_token.clone();
    f.client(app).state.activation_token = token;
    f.client(app).activate(&target);
    f.double_roundtrip(app);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&notification_win))
    );
    let cursor = &f.state().cursor;
    assert!(cursor.exec_cursor_deadline.is_some());
    assert!(cursor.exec_cursor_show_at.is_some());
}

pub(super) fn keyboard_enter_serial(f: &mut Fixture) -> u32 {
    let keyboard = f.state().seat.get_keyboard().unwrap();
    keyboard.last_enter().unwrap().into()
}

#[test]
fn a_sandboxed_app_holding_the_keyboard_activates_with_a_fresh_serial() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_restricted_client();
    let target = map_window(&mut f, id, "target", (400, 300));
    let requester = map_window(&mut f, id, "requester", (400, 300));
    let serial = keyboard_enter_serial(&mut f);

    f.client(id)
        .request_activation_token_with_serial(&requester, serial);
    f.roundtrip(id);
    f.client(id).activate(&target);
    f.double_roundtrip(id);

    let target_win = window_by_app_id(&mut f, "target").unwrap();
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&target_win)));
}

#[test]
fn a_sandboxed_app_raises_its_window_from_the_background() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let sandboxed = f.add_restricted_client();
    let target = map_window(&mut f, sandboxed, "target", (400, 300));
    let other = f.add_client();
    map_window(&mut f, other, "other", (400, 300));
    let other_win = window_by_app_id(&mut f, "other").unwrap();
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&other_win)),
        "precondition: another app holds the keyboard"
    );
    let stale = keyboard_enter_serial(&mut f).wrapping_sub(1);

    f.client(sandboxed)
        .request_activation_token_with_serial(&target, stale);
    f.roundtrip(sandboxed);
    f.client(sandboxed).activate(&target);
    f.double_roundtrip(sandboxed);

    let target_win = window_by_app_id(&mut f, "target").unwrap();
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&target_win)));
}

fn age_last_token(f: &mut Fixture, id: ClientId, age: std::time::Duration) {
    use smithay::wayland::xdg_activation::XdgActivationToken;
    let token = XdgActivationToken::from(f.client(id).state.activation_token.clone().unwrap());
    let state = &mut f.state().xdg_activation_state;
    let mut data = state.data_for_token(&token).unwrap().clone();
    data.timestamp = std::time::Instant::now().checked_sub(age).unwrap();
    state.remove_token(&token);
    let aged = state.create_external_token(data).0.to_string();
    f.client(id).state.activation_token = Some(aged);
}

#[test]
fn an_activation_token_expires() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let target = map_window(&mut f, id, "target", (400, 300));
    let requester = map_window(&mut f, id, "requester", (400, 300));
    let requester_win = window_by_app_id(&mut f, "requester").unwrap();

    f.client(id).request_activation_token(&requester, true);
    f.roundtrip(id);
    age_last_token(&mut f, id, std::time::Duration::from_secs(11));
    f.client(id).activate(&target);
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&requester_win)));
}

#[test]
fn an_expired_activation_token_is_dropped_once_another_is_minted() {
    use smithay::wayland::xdg_activation::XdgActivationToken;
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let requester = map_window(&mut f, id, "requester", (400, 300));
    f.client(id).request_activation_token(&requester, true);
    f.roundtrip(id);
    age_last_token(&mut f, id, std::time::Duration::from_secs(11));
    let aged = XdgActivationToken::from(f.client(id).state.activation_token.clone().unwrap());

    f.client(id).request_activation_token(&requester, true);
    f.roundtrip(id);

    assert!(
        f.state()
            .xdg_activation_state
            .data_for_token(&aged)
            .is_none()
    );
}

#[test]
fn an_activation_token_is_spent_by_the_activation_it_grants() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let target = map_window(&mut f, id, "target", (400, 300));
    let requester = map_window(&mut f, id, "requester", (400, 300));
    f.client(id).request_activation_token(&requester, true);
    f.roundtrip(id);
    f.client(id).activate(&target);
    f.double_roundtrip(id);
    let requester_win = window_by_app_id(&mut f, "requester").unwrap();
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&requester_win, serial);

    f.client(id).activate(&target);
    f.double_roundtrip(id);

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&requester_win)));
}

#[test]
fn unspent_activation_tokens_are_bounded() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let requester = map_window(&mut f, id, "requester", (400, 300));

    for _ in 0..300 {
        f.client(id).request_activation_token(&requester, true);
    }
    f.roundtrip(id);

    let held = f.state().xdg_activation_state.tokens().count();
    assert!(held <= 256, "{held} tokens held");
}

#[test]
fn a_relaunch_token_outlives_client_token_pruning() {
    use smithay::wayland::xdg_activation::XdgActivationTokenData;
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let requester = map_window(&mut f, id, "requester", (400, 300));
    let relaunch = {
        let state = &mut f.state().xdg_activation_state;
        let data = XdgActivationTokenData {
            timestamp: std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(11))
                .unwrap(),
            ..Default::default()
        };
        let (token, data) = state.create_external_token(data);
        data.user_data.insert_if_missing_threadsafe(|| {
            crate::state::RelaunchMarker(crate::state::SuspendedId(1))
        });
        token.clone()
    };

    for _ in 0..300 {
        f.client(id).request_activation_token(&requester, true);
    }
    f.roundtrip(id);

    assert!(
        f.state()
            .xdg_activation_state
            .data_for_token(&relaunch)
            .is_some()
    );
}

#[test]
fn popup_constrains_against_non_active_parent_output() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    output_state(&out2).camera = Point::from((5000.0, 5000.0));
    f.state().focused_output = Some(out1.clone());

    let id = f.add_client();
    let parent = map_window(&mut f, id, "parent", (400, 300));
    let window = window_by_app_id(&mut f, "parent").unwrap();
    f.state().stage.set_position(&window, (6000, 5000));

    let popup_surface = map_popup_with(
        &mut f,
        id,
        &parent,
        PopupProps {
            anchor_rect: (390, 140, 1, 1),
            anchor: Anchor::Right,
            gravity: Gravity::Right,
            constraint_adjustment: ConstraintAdjustment::SlideX | ConstraintAdjustment::SlideY,
            ..Default::default()
        },
    );

    assert_eq!(
        f.client(id).popup(&popup_surface).pending_configure.pos,
        (80, 90),
        "popup must slide against the parent's own output (2), not the active one (1)"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn popup_constrains_against_non_active_parent_output_zoomed() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    output_state(&out2).camera = Point::from((5000.0, 5000.0));
    output_state(&out2).zoom = 2.0;
    f.state().focused_output = Some(out1.clone());

    let id = f.add_client();
    let parent = map_window(&mut f, id, "parent", (400, 300));
    let window = window_by_app_id(&mut f, "parent").unwrap();
    f.state().stage.set_position(&window, (5400, 5100));

    let popup_surface = map_popup_with(
        &mut f,
        id,
        &parent,
        PopupProps {
            anchor_rect: (390, 140, 1, 1),
            anchor: Anchor::Right,
            gravity: Gravity::Right,
            constraint_adjustment: ConstraintAdjustment::SlideX | ConstraintAdjustment::SlideY,
            ..Default::default()
        },
    );

    assert_eq!(
        f.client(id).popup(&popup_surface).pending_configure.pos,
        (40, 90),
        "popup must slide against the parent's zoomed output (2), not the un-zoomed active one (1)"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn popup_prefers_the_active_output_when_viewports_overlap() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    f.state().focused_output = Some(out2.clone());
    assert_eq!(
        f.state().space.outputs().next().map(|o| o.name()),
        Some(out1.name()),
        "precondition: output 1 comes first, so first-match and active-first disagree"
    );

    let id = f.add_client();
    let parent = map_window(&mut f, id, "parent", (400, 300));
    let window = window_by_app_id(&mut f, "parent").unwrap();
    f.state().stage.set_position(&window, (0, 0));

    let popup_surface = map_popup_with(
        &mut f,
        id,
        &parent,
        PopupProps {
            offset: (700, 0),
            constraint_adjustment: ConstraintAdjustment::SlideX | ConstraintAdjustment::SlideY,
            ..Default::default()
        },
    );

    assert_eq!(
        f.client(id).popup(&popup_surface).pending_configure.pos,
        (440, -50),
        "overlapping viewports must be broken by the active output, not list order"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn popup_on_pinned_parent_constrains_against_pin_output() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [200, 150]
"#,
    ));
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    output_state(&out2).zoom = 2.0;
    f.state().focused_output = Some(out2.clone());

    let id = f.add_client();
    let parent = map_window(&mut f, id, "pin", (200, 150));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(site.output, out2.name(), "precondition: pinned to output 2");
    assert_eq!(site.screen_pos, Point::from((540, 285)));

    f.state().focused_output = Some(out1.clone());

    let popup_surface = map_popup_with(
        &mut f,
        id,
        &parent,
        PopupProps {
            offset: (700, 400),
            constraint_adjustment: ConstraintAdjustment::SlideX | ConstraintAdjustment::SlideY,
            ..Default::default()
        },
    );

    assert_eq!(
        f.client(id).popup(&popup_surface).pending_configure.pos,
        (540, 335),
        "popup must slide against the pin's own output (2) in screen space, not the active output (1)"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn popup_inside_single_output_viewport_is_not_slid() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let parent = map_window(&mut f, id, "parent", (400, 300));

    let popup_surface = map_popup_with(
        &mut f,
        id,
        &parent,
        PopupProps {
            constraint_adjustment: ConstraintAdjustment::SlideX | ConstraintAdjustment::SlideY,
            ..Default::default()
        },
    );

    assert_eq!(
        f.client(id).popup(&popup_surface).pending_configure.pos,
        (-100, -50),
        "a popup that already fits must not be slid"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn popup_on_layer_parent_constrains_against_the_layer_output() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    assert_eq!(
        f.state().active_output().map(|o| o.name()),
        Some(out1.name()),
        "precondition: the layer's output is not the active one"
    );

    let id = f.add_client();
    f.double_roundtrip(id);
    let out2_wl = f.client(id).output(&out2.name());

    let layer = f
        .client(id)
        .create_layer(Some(&out2_wl), zwlr_layer_shell_v1::Layer::Top, "bar");
    let layer_surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((200, 150)),
        anchor: Some(zwlr_layer_surface_v1::Anchor::Bottom | zwlr_layer_surface_v1::Anchor::Right),
        ..Default::default()
    });
    layer.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&layer_surface);
    layer.set_size(200, 150);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    let popup_surface = map_layer_popup_with(
        &mut f,
        id,
        &layer_surface,
        PopupProps {
            offset: (300, 0),
            constraint_adjustment: ConstraintAdjustment::SlideX | ConstraintAdjustment::SlideY,
            ..Default::default()
        },
    );

    assert_eq!(
        f.client(id).popup(&popup_surface).pending_configure.pos,
        (0, -50),
        "popup must constrain against the output holding its layer parent"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[test]
fn popup_on_canvas_layer_widget_constrains_against_its_output() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
position = [5600, -5300]
"#,
    ));
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    output_state(&out2).camera = Point::from((5000.0, 5000.0));
    f.state().focused_output = Some(out1.clone());

    let id = f.add_client();
    let layer = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Top, "widget");
    let layer_surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((200, 150)),
        ..Default::default()
    });
    layer.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&layer_surface);
    layer.set_size(200, 150);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    assert_eq!(
        f.state().canvas_layers[0].position,
        Some(asciiwm::canvas::CanvasLoc::from((5500, 5225))),
        "precondition: the widget sits only inside output 2's viewport"
    );

    let popup_surface = map_layer_popup_with(
        &mut f,
        id,
        &layer_surface,
        PopupProps {
            offset: (800, 0),
            constraint_adjustment: ConstraintAdjustment::SlideX | ConstraintAdjustment::SlideY,
            ..Default::default()
        },
    );

    assert_eq!(
        f.client(id).popup(&popup_surface).pending_configure.pos,
        (580, -50),
        "popup must constrain against the output showing its canvas-layer parent"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.double_roundtrip(id);
}

#[derive(Clone, Copy, Debug)]
enum ParentKind {
    Window,
    Widget,
}

const PARENT_AT: (i32, i32) = (1400, 700);
const POPUP: (i32, i32) = (200, 100);

fn parents_and_zooms() -> impl Iterator<Item = (ParentKind, f64)> {
    [ParentKind::Window, ParentKind::Widget]
        .into_iter()
        .flat_map(|parent| [1.0, 0.7].map(|zoom| (parent, zoom)))
}

fn popup_in_view(
    parent: ParentKind,
    zoom: f64,
    offset: (i32, i32),
    constraint_adjustment: ConstraintAdjustment,
) -> ((i32, i32), (i32, i32)) {
    let mut f = match parent {
        ParentKind::Window => Fixture::new(),
        ParentKind::Widget => Fixture::with_config(config(&format!(
            "[[window_rules]]\napp_id = \"widget\"\nposition = [{}, {}]\n",
            PARENT_AT.0 + 100,
            -(PARENT_AT.1 + 75),
        ))),
    };
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = match parent {
        ParentKind::Window => {
            let surface = map_window(&mut f, id, "parent", (400, 300));
            let window = window_by_app_id(&mut f, "parent").unwrap();
            f.state().stage.set_position(&window, PARENT_AT);
            surface
        }
        ParentKind::Widget => {
            let surface = map_top_layer(&mut f, id, "widget", (200, 150), None);
            assert_eq!(
                f.state().canvas_layers[0].position,
                Some(asciiwm::canvas::CanvasLoc::from(PARENT_AT)),
                "test setup bug: the rule put the widget elsewhere"
            );
            surface
        }
    };
    park_view(&mut f, pt(0.0, 0.0), zoom);

    let props = PopupProps {
        size: POPUP,
        anchor: Anchor::TopLeft,
        gravity: Gravity::BottomRight,
        offset,
        constraint_adjustment,
        ..Default::default()
    };
    let popup = match parent {
        ParentKind::Window => map_popup_with(&mut f, id, &surface, props),
        ParentKind::Widget => map_layer_popup_with(&mut f, id, &surface, props),
    };
    let placed = {
        let configure = &f.client(id).popup(&popup).pending_configure;
        (configure.pos, configure.size)
    };
    f.client(id).popup(&popup).destroy();
    f.double_roundtrip(id);
    placed
}

fn ends_on_view_edge(end: i32, view_end: f64) -> bool {
    let end = f64::from(end);
    end <= view_end && view_end - end < 1.0
}

#[test]
fn a_popup_sliding_back_from_the_right_ends_on_the_views_edge() {
    let misses: Vec<String> = parents_and_zooms()
        .filter_map(|(parent, zoom)| {
            let ((x, _), (w, _)) =
                popup_in_view(parent, zoom, (2000, 0), ConstraintAdjustment::SlideX);
            let (right, view_right) = (PARENT_AT.0 + x + w, 1920.0 / zoom);
            (!ends_on_view_edge(right, view_right)).then(|| {
                format!("{parent:?} at zoom {zoom}: ends at {right}, the view at {view_right}")
            })
        })
        .collect();
    assert!(misses.is_empty(), "{misses:#?}");
}

#[test]
fn a_popup_sliding_back_from_the_bottom_ends_on_the_views_edge() {
    let misses: Vec<String> = parents_and_zooms()
        .filter_map(|(parent, zoom)| {
            let ((_, y), (_, h)) =
                popup_in_view(parent, zoom, (0, 1000), ConstraintAdjustment::SlideY);
            let (bottom, view_bottom) = (PARENT_AT.1 + y + h, 1080.0 / zoom);
            (!ends_on_view_edge(bottom, view_bottom)).then(|| {
                format!("{parent:?} at zoom {zoom}: ends at {bottom}, the view at {view_bottom}")
            })
        })
        .collect();
    assert!(misses.is_empty(), "{misses:#?}");
}

#[test]
fn a_popup_ending_on_the_views_last_pixel_stays_where_it_asked() {
    let misses: Vec<String> = parents_and_zooms()
        .filter_map(|(parent, zoom)| {
            let ask = (
                (1920.0 / zoom).floor() as i32 - POPUP.0 - PARENT_AT.0,
                (1080.0 / zoom).floor() as i32 - POPUP.1 - PARENT_AT.1,
            );
            let placed = popup_in_view(parent, zoom, ask, ConstraintAdjustment::all());
            (placed != (ask, POPUP)).then(|| {
                format!(
                    "{parent:?} at zoom {zoom}: asked for {:?}, got {placed:?}",
                    (ask, POPUP)
                )
            })
        })
        .collect();
    assert!(misses.is_empty(), "{misses:#?}");
}
