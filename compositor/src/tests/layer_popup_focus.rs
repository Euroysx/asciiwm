use asciiwm::config::{BTN_LEFT, BTN_RIGHT};
use smithay::utils::{Logical, Point};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use super::client::{ClientId, LayerConfigureProps, TouchEvent};
use super::input_backend::{
    FakeDevice, key_press, key_release, pointer_to_screen, press, release, touch_down, touch_up,
    wheel_notch_down,
};
use super::popups::{grow_popup, keyboard_enter_serial, open_grabbed_popup};
use super::{
    Fixture, PositionOfI32, adopt_last_configure, config, keyboard_focus, map_window,
    pointer_focus, server_surface, tick_until_settled, to_canvas, window_by_app_id,
};

const KEY_LEFTMETA: u32 = 125;

fn setup_focused_layer_with_grabbed_popup(
    f: &mut Fixture,
    id: ClientId,
    device: &FakeDevice,
) -> (
    wayland_client::protocol::wl_surface::WlSurface,
    smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland_client::protocol::wl_surface::WlSurface,
    Point<f64, smithay::utils::Logical>,
) {
    let created = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Top, "widget");
    let layer_surface = created.surface.clone();
    created.set_configure_props(LayerConfigureProps {
        size: Some((200, 150)),
        kb_interactivity: Some(zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand),
        ..Default::default()
    });
    created.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&layer_surface);
    layer.set_size(200, 150);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    let layer_topleft = Point::from((860.0, 465.0));
    let output = f.state().space.outputs().next().cloned().unwrap();
    let layer_root = smithay::desktop::layer_map_for_output(&output)
        .layers()
        .next()
        .unwrap()
        .wl_surface()
        .clone();

    pointer_to_screen(f, device, layer_topleft + Point::from((100.0, 75.0)));
    press(f, device, BTN_LEFT);
    release(f, device, BTN_LEFT);
    assert_eq!(
        keyboard_focus(f),
        Some(layer_root.clone()),
        "test setup bug: the layer must hold on-demand focus from its map"
    );

    let popup = f.client(id).create_layer_popup(&layer_surface);
    let popup_surface = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);
    let popup = f.client(id).popup(&popup_surface);
    popup.grab(1);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);
    grow_popup(f, id, &popup_surface, (200, 100));
    assert!(
        f.state().popup_grab.is_some(),
        "test setup bug: the popup grab must be installed"
    );

    (layer_surface, layer_root, popup_surface, layer_topleft)
}

#[test]
fn press_inside_a_grabbed_layer_popup_keeps_it_open() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let (layer_surface, layer_root, popup_surface, layer_topleft) =
        setup_focused_layer_with_grabbed_popup(&mut f, id, &device);

    let popup_pos = f.client(id).popup(&popup_surface).pending_configure.pos;
    let inside =
        layer_topleft + Point::from((f64::from(popup_pos.0) + 10.0, f64::from(popup_pos.1) + 10.0));
    pointer_to_screen(&mut f, &device, inside);
    press(&mut f, &device, BTN_LEFT);
    release(&mut f, &device, BTN_LEFT);
    f.double_roundtrip(id);

    assert!(
        !f.client(id).popup(&popup_surface).popup_done,
        "a press inside a layer's own grabbed popup must not dismiss it"
    );
    assert!(
        f.state().popup_grab.is_some(),
        "the popup grab must survive a press inside the popup"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(layer_root),
        "keyboard focus must stay on the on-demand layer that owns the popup"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.client(id).layer(&layer_surface).layer_surface.destroy();
    f.double_roundtrip(id);
}

#[test]
fn press_outside_a_grabbed_layer_popup_dismisses_it() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let (layer_surface, _layer_root, popup_surface, _layer_topleft) =
        setup_focused_layer_with_grabbed_popup(&mut f, id, &device);

    let outside = Point::from((100.0, 100.0));
    pointer_to_screen(&mut f, &device, outside);
    press(&mut f, &device, BTN_RIGHT);
    release(&mut f, &device, BTN_RIGHT);
    f.double_roundtrip(id);

    assert!(
        f.client(id).popup(&popup_surface).popup_done,
        "a press outside both the popup and its owning layer must dismiss it"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.client(id).layer(&layer_surface).layer_surface.destroy();
    f.double_roundtrip(id);
}

#[test]
fn an_anywhere_pan_over_a_layer_with_a_grabbed_popup_leaves_the_grab_alone() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let (layer_surface, layer_root, popup_surface, layer_topleft) =
        setup_focused_layer_with_grabbed_popup(&mut f, id, &device);

    let popup_pos = f.client(id).popup(&popup_surface).pending_configure.pos;
    assert!(
        popup_pos.1 + 100 < 145,
        "test setup bug: the popup must leave the layer's bottom row clear"
    );
    let on_layer = layer_topleft + Point::from((100.0, 145.0));
    pointer_to_screen(&mut f, &device, on_layer);
    assert_eq!(
        pointer_focus(&mut f),
        Some(layer_root),
        "test setup bug: the pointer must rest on the layer, clear of its popup"
    );
    let camera = f.state().camera();

    key_press(&mut f, KEY_LEFTMETA);
    press(&mut f, &device, BTN_LEFT);
    pointer_to_screen(&mut f, &device, on_layer - Point::from((200.0, 0.0)));
    release(&mut f, &device, BTN_LEFT);
    f.double_roundtrip(id);

    assert_eq!(
        f.state().camera(),
        camera,
        "the popup grab owns the pointer, so mod+left must not pan"
    );
    assert!(
        f.state().popup_grab.is_some() && !f.client(id).popup(&popup_surface).popup_done,
        "the press landed on the popup's own layer, so the menu stays open under its grab"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.client(id).layer(&layer_surface).layer_surface.destroy();
    f.double_roundtrip(id);
}

fn map_bar(f: &mut Fixture, id: ClientId) -> wayland_client::protocol::wl_surface::WlSurface {
    map_layer_on(f, id, None, zwlr_layer_shell_v1::Layer::Top)
}

fn map_layer_on(
    f: &mut Fixture,
    id: ClientId,
    output: Option<&wayland_client::protocol::wl_output::WlOutput>,
    layer: zwlr_layer_shell_v1::Layer,
) -> wayland_client::protocol::wl_surface::WlSurface {
    let created = f.client(id).create_layer(output, layer, "bar");
    let surface = created.surface.clone();
    created.set_configure_props(LayerConfigureProps {
        size: Some((300, 40)),
        anchor: Some(zwlr_layer_surface_v1::Anchor::Top),
        ..Default::default()
    });
    created.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&surface);
    layer.set_size(300, 40);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

#[test]
fn tray_popup_on_none_interactivity_bar_stays_open() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let bar = map_bar(&mut f, id);

    pointer_to_screen(&mut f, &device, Point::from((900.0, 8.0)));
    press(&mut f, &device, BTN_RIGHT);
    release(&mut f, &device, BTN_RIGHT);
    f.double_roundtrip(id);

    let popup = f.client(id).create_layer_popup(&bar);
    let popup_surface = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);
    let popup = f.client(id).popup(&popup_surface);
    popup.grab(1);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);

    assert!(
        f.state().popup_grab.is_some(),
        "the popup grab must install on a None-interactivity layer parent"
    );
    assert!(
        !f.client(id).popup(&popup_surface).popup_done,
        "a grabbed tray menu popup on the bar must not be dismissed"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.client(id).layer(&bar).layer_surface.destroy();
    f.double_roundtrip(id);
}

#[test]
fn tray_popup_after_bar_flip_to_on_demand_stays_open() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let bar = map_bar(&mut f, id);
    let bar_root = layer_root_on(&output);

    pointer_to_screen(&mut f, &device, Point::from((900.0, 8.0)));
    press(&mut f, &device, BTN_RIGHT);
    release(&mut f, &device, BTN_RIGHT);
    f.double_roundtrip(id);

    let layer = f.client(id).layer(&bar);
    layer.set_configure_props(LayerConfigureProps {
        kb_interactivity: Some(zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);
    assert_ne!(
        keyboard_focus(&mut f),
        Some(bar_root.clone()),
        "test setup bug: only the grab may give the bar the keyboard"
    );

    let popup = f.client(id).create_layer_popup(&bar);
    let popup_surface = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);
    let popup = f.client(id).popup(&popup_surface);
    popup.grab(1);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);

    assert!(
        f.state().popup_grab.is_some(),
        "the popup grab must install after the bar flipped to OnDemand"
    );
    assert!(
        !f.client(id).popup(&popup_surface).popup_done,
        "a grabbed tray menu popup must survive the bar's interactivity flip"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(bar_root),
        "the grab must give the bar on-demand keyboard focus"
    );

    f.client(id).popup(&popup_surface).destroy();
    f.client(id).layer(&bar).layer_surface.destroy();
    f.double_roundtrip(id);
}

#[test]
fn hiding_a_bar_ends_its_tray_menus_pointer_grab() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();
    let device = FakeDevice::mouse();

    map_window(&mut f, wid, "app", (400, 300));
    let app = server_surface(&window_by_app_id(&mut f, "app").unwrap());
    let bar = map_bar(&mut f, bid);
    pointer_to_screen(&mut f, &device, Point::from((900.0, 8.0)));
    press(&mut f, &device, BTN_RIGHT);
    release(&mut f, &device, BTN_RIGHT);
    f.double_roundtrip(bid);
    let popup = open_grabbed_layer_popup(&mut f, bid, &bar, 1);
    assert!(
        f.state().popup_grab.is_some() && f.state().seat.get_pointer().unwrap().is_grabbed(),
        "test setup bug: the tray menu must hold the pointer"
    );
    assert!(
        !f.state().seat.get_keyboard().unwrap().is_grabbed(),
        "test setup bug: a bar at None grabs the pointer only"
    );

    let layer = f.client(bid).layer(&bar);
    layer.attach_null();
    layer.commit();
    f.double_roundtrip(bid);

    assert!(
        f.client(bid).popup(&popup).popup_done,
        "hiding the bar must dismiss its menu"
    );
    assert!(
        f.state().popup_grab.is_none(),
        "hiding the bar must leave no popup grab behind"
    );
    assert!(
        !f.state().seat.get_pointer().unwrap().is_grabbed(),
        "hiding the bar must release the pointer"
    );
    pointer_to_screen(&mut f, &device, Point::from((960.0, 540.0)));
    assert_eq!(
        pointer_focus(&mut f),
        Some(app),
        "the pointer must reach the window again"
    );
}

#[test]
fn bar_flipped_to_on_demand_gains_focus_after_flip() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let bar = map_bar(&mut f, id);

    let layer = f.client(id).layer(&bar);
    layer.set_configure_props(LayerConfigureProps {
        kb_interactivity: Some(zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);

    pointer_to_screen(&mut f, &device, Point::from((900.0, 8.0)));
    press(&mut f, &device, BTN_LEFT);
    release(&mut f, &device, BTN_LEFT);
    f.double_roundtrip(id);

    let output = f.state().space.outputs().next().cloned().unwrap();
    let bar_root = smithay::desktop::layer_map_for_output(&output)
        .layers()
        .next()
        .unwrap()
        .wl_surface()
        .clone();
    assert_eq!(
        keyboard_focus(&mut f),
        Some(bar_root),
        "a clicked OnDemand layer must hold keyboard focus"
    );
}

fn layer_root_on(
    output: &smithay::output::Output,
) -> smithay::reexports::wayland_server::protocol::wl_surface::WlSurface {
    let map = smithay::desktop::layer_map_for_output(output);
    assert_eq!(
        map.layers().count(),
        1,
        "test setup bug: the output must hold just the layer the test mapped"
    );
    map.layers().next().unwrap().wl_surface().clone()
}

pub(super) fn set_interactivity(
    f: &mut Fixture,
    id: ClientId,
    bar: &wayland_client::protocol::wl_surface::WlSurface,
    interactivity: zwlr_layer_surface_v1::KeyboardInteractivity,
) {
    let layer = f.client(id).layer(bar);
    layer.set_configure_props(LayerConfigureProps {
        kb_interactivity: Some(interactivity),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);
}

fn open_grabbed_layer_popup(
    f: &mut Fixture,
    id: ClientId,
    bar: &wayland_client::protocol::wl_surface::WlSurface,
    serial: u32,
) -> wayland_client::protocol::wl_surface::WlSurface {
    let popup = f.client(id).create_layer_popup(bar);
    let popup_surface = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);
    let popup = f.client(id).popup(&popup_surface);
    popup.grab(serial);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);
    popup_surface
}

fn request_layer_popup_grab(
    f: &mut Fixture,
    id: ClientId,
    bar: &wayland_client::protocol::wl_surface::WlSurface,
    serial: u32,
) -> wayland_client::protocol::wl_surface::WlSurface {
    let popup = f.client(id).create_layer_popup(bar);
    let popup_surface = popup.surface.clone();
    popup.grab(serial);
    popup.commit();
    f.double_roundtrip(id);
    popup_surface
}

fn assert_popup_grab_refused(
    f: &mut Fixture,
    id: ClientId,
    popup: &wayland_client::protocol::wl_surface::WlSurface,
) {
    assert!(
        f.client(id).popup(popup).popup_done,
        "the refused grab must dismiss the menu"
    );
    assert!(
        f.state().popup_grab.is_none(),
        "the refused grab must leave no popup grab behind"
    );
    assert!(
        !f.state().seat.get_pointer().unwrap().is_grabbed(),
        "the refused grab must leave the pointer ungrabbed"
    );
    assert!(
        !f.state().seat.get_keyboard().unwrap().is_grabbed(),
        "the refused grab must leave the keyboard ungrabbed"
    );
}

pub(super) fn fullscreen_game(
    f: &mut Fixture,
    id: ClientId,
) -> smithay::reexports::wayland_server::protocol::wl_surface::WlSurface {
    let surface = map_window(f, id, "game", (800, 600));
    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    adopt_last_configure(f, id, &surface);
    tick_until_settled(f);
    server_surface(&window_by_app_id(f, "game").unwrap())
}

pub(super) struct TwoOutputs {
    pub(super) f: Fixture,
    pub(super) fullscreen: smithay::output::Output,
    pub(super) clear: smithay::output::Output,
    pub(super) bar_client: ClientId,
    pub(super) game: smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
}

pub(super) fn two_outputs() -> TwoOutputs {
    let mut f = Fixture::new();
    let fullscreen = f.add_output(1, (1920, 1080));
    let clear = f.add_output(2, (1920, 1080));
    let game_client = f.add_client();
    let bar_client = f.add_client();
    let game = fullscreen_game(&mut f, game_client);
    assert!(
        f.state().is_output_fullscreen(&fullscreen),
        "test setup bug: the first output must show the fullscreen window"
    );
    assert!(
        !f.state().is_output_fullscreen(&clear),
        "test setup bug: the second output must show no fullscreen window"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(game.clone()),
        "test setup bug: the fullscreen window must hold the keyboard"
    );
    f.double_roundtrip(bar_client);
    TwoOutputs {
        f,
        fullscreen,
        clear,
        bar_client,
        game,
    }
}

fn assert_a_clobbering_popup_grab_is_refused(
    open: fn(
        &mut Fixture,
        ClientId,
        &wayland_client::protocol::wl_surface::WlSurface,
        u32,
    ) -> wayland_client::protocol::wl_surface::WlSurface,
) {
    let earlier_grab_serial = u32::MAX - 1;
    let refused_grab_serial = u32::MAX;

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();
    let device = FakeDevice::mouse();

    let window = map_window(&mut f, wid, "app", (400, 300));
    let app = server_surface(&window_by_app_id(&mut f, "app").unwrap());
    assert_eq!(
        keyboard_focus(&mut f),
        Some(app.clone()),
        "test setup bug: the window must hold the keyboard"
    );

    let earlier = f.client(wid).create_popup(&window);
    let earlier_surface = earlier.surface.clone();
    earlier.commit();
    f.roundtrip(wid);
    let earlier = f.client(wid).popup(&earlier_surface);
    earlier.grab(earlier_grab_serial);
    earlier.attach_new_buffer();
    earlier.ack_last_and_commit();
    f.double_roundtrip(wid);
    assert!(
        f.state().popup_grab.is_some(),
        "test setup bug: the window's popup grab must install"
    );
    f.client(wid).popup(&earlier_surface).destroy();
    f.double_roundtrip(wid);
    pointer_to_screen(&mut f, &device, Point::from((960.0, 540.0)));
    assert!(
        f.state().popup_grab.is_none(),
        "test setup bug: the window's popup grab must end with its popup"
    );
    assert!(
        !f.state().seat.get_keyboard().unwrap().is_grabbed(),
        "test setup bug: the keyboard must be free, so only the pointer grab refuses"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(app.clone()),
        "test setup bug: the window must hold the keyboard again"
    );

    let bar = map_bar(&mut f, bid);
    set_interactivity(
        &mut f,
        bid,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(app.clone()),
        "test setup bug: the flip alone must not move the keyboard"
    );

    press(&mut f, &device, BTN_LEFT);
    assert!(
        f.state().seat.get_pointer().unwrap().is_grabbed(),
        "test setup bug: the held press must be a live pointer grab"
    );

    let popup = open(&mut f, bid, &bar, refused_grab_serial);
    assert!(
        f.client(bid).popup(&popup).popup_done,
        "the refused grab must dismiss the bar's menu"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(app),
        "a refused grab must leave keyboard focus where it was"
    );
    assert!(
        f.state().on_demand_layer.is_none(),
        "a refused grab must not record the bar as the on-demand layer"
    );

    release(&mut f, &device, BTN_LEFT);
}

#[test]
fn a_refused_popup_grab_leaves_keyboard_focus_alone() {
    assert_a_clobbering_popup_grab_is_refused(open_grabbed_layer_popup);
}

#[test]
fn a_popup_grab_refused_on_its_initial_commit_still_dismisses_the_menu() {
    assert_a_clobbering_popup_grab_is_refused(request_layer_popup_grab);
}

fn popup_grab_root(
    f: &mut Fixture,
) -> Option<smithay::reexports::wayland_server::protocol::wl_surface::WlSurface> {
    f.state().popup_grab.as_ref().map(|g| g.root.clone())
}

#[test]
fn a_bar_menu_opened_over_a_windows_menu_is_dismissed_without_killing_the_bar() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();

    let window = map_window(&mut f, wid, "app", (400, 300));
    let app = server_surface(&window_by_app_id(&mut f, "app").unwrap());
    let window_menu = open_grabbed_popup(&mut f, wid, &window, 1);
    assert_eq!(
        popup_grab_root(&mut f),
        Some(app.clone()),
        "test setup bug: the window's menu must hold the grab"
    );

    let bar = map_bar(&mut f, bid);
    let bar_menu = request_layer_popup_grab(&mut f, bid, &bar, 2);

    assert!(
        f.client(bid).popup(&bar_menu).popup_done,
        "the bar's menu must be dismissed"
    );
    assert!(
        !f.client(wid).popup(&window_menu).popup_done,
        "the window's menu must stay open"
    );
    assert_eq!(
        popup_grab_root(&mut f),
        Some(app),
        "the window's menu must keep the grab"
    );
}

#[test]
fn a_windows_menu_opened_over_a_tray_menu_is_dismissed_without_killing_the_app() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();

    let window = map_window(&mut f, wid, "app", (400, 300));
    let app = server_surface(&window_by_app_id(&mut f, "app").unwrap());
    let bar = map_bar(&mut f, bid);
    let bar_root = layer_root_on(&output);
    let tray_menu = open_grabbed_layer_popup(&mut f, bid, &bar, 1);
    assert_eq!(
        popup_grab_root(&mut f),
        Some(bar_root.clone()),
        "test setup bug: the tray menu must hold the grab"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(app),
        "test setup bug: the tray menu must leave the keyboard on the window"
    );

    let window_menu = open_grabbed_popup(&mut f, wid, &window, 2);

    assert!(
        f.client(wid).popup(&window_menu).popup_done,
        "the window's menu must be dismissed"
    );
    assert!(
        !f.client(bid).popup(&tray_menu).popup_done,
        "the tray menu must stay open"
    );
    assert_eq!(
        popup_grab_root(&mut f),
        Some(bar_root),
        "the tray menu must keep the grab"
    );
}

#[test]
fn locking_the_session_closes_an_open_menu_and_ends_its_grab() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let locker = f.add_client();

    let window = map_window(&mut f, wid, "app", (400, 300));
    let menu = open_grabbed_popup(&mut f, wid, &window, 1);
    assert!(
        f.state().popup_grab.is_some(),
        "test setup bug: the window's menu must hold the grab"
    );

    f.client(locker).lock_session();
    f.roundtrip(locker);
    f.double_roundtrip(wid);
    assert!(
        f.state().session_lock.is_locked(),
        "test setup bug: the session must lock"
    );

    assert!(
        f.client(wid).popup(&menu).popup_done,
        "the lock must close the open menu"
    );
    assert!(
        f.state().popup_grab.is_none(),
        "no popup grab may outlive the lock"
    );
    assert!(
        !f.state().seat.get_pointer().unwrap().is_grabbed()
            && !f.state().seat.get_keyboard().unwrap().is_grabbed(),
        "the lock must leave the pointer and keyboard ungrabbed"
    );
}

#[test]
fn a_tray_menu_swapped_for_another_bars_in_one_flush_is_honoured() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let bar1 = map_bar(&mut f, id);
    let bar1_root = layer_root_on(&output);
    let bar2 = map_bar(&mut f, id);
    let bar2_root = smithay::desktop::layer_map_for_output(&output)
        .layers()
        .map(|l| l.wl_surface().clone())
        .find(|s| *s != bar1_root)
        .unwrap();

    let menu1 = open_grabbed_layer_popup(&mut f, id, &bar1, 1);
    assert!(
        f.state()
            .popup_grab
            .as_ref()
            .is_some_and(|g| g.root == bar1_root && !g.has_keyboard_grab),
        "test setup bug: the first menu must hold a pointer-only grab"
    );

    f.client(id).popup(&menu1).destroy();
    let menu2 = request_layer_popup_grab(&mut f, id, &bar2, 2);

    assert!(
        !f.client(id).popup(&menu2).popup_done,
        "the second bar's menu must stay open"
    );
    assert_eq!(
        popup_grab_root(&mut f),
        Some(bar2_root),
        "the second bar's menu must take the grab"
    );
}

#[test]
fn a_keyboard_tray_menu_swapped_for_another_bars_in_one_flush_stays_open_and_closable() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let bar1 = map_bar(&mut f, id);
    let bar1_root = layer_root_on(&output);
    let bar2 = map_bar(&mut f, id);
    let bar2_root = smithay::desktop::layer_map_for_output(&output)
        .layers()
        .map(|l| l.wl_surface().clone())
        .find(|s| *s != bar1_root)
        .unwrap();
    for bar in [&bar1, &bar2] {
        set_interactivity(
            &mut f,
            id,
            bar,
            zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
        );
    }

    let menu1 = open_grabbed_layer_popup(&mut f, id, &bar1, 1);
    assert!(
        f.state()
            .popup_grab
            .as_ref()
            .is_some_and(|g| g.root == bar1_root && g.has_keyboard_grab),
        "test setup bug: the first menu must hold the keyboard too"
    );

    f.client(id).popup(&menu1).destroy();
    let menu2 = request_layer_popup_grab(&mut f, id, &bar2, 2);
    let popup = f.client(id).popup(&menu2);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);

    assert!(
        !f.client(id).popup(&menu2).popup_done,
        "the second bar's menu must stay open"
    );
    assert!(
        f.state()
            .popup_grab
            .as_ref()
            .is_some_and(|g| g.root == bar2_root && !g.grab.has_ended()),
        "the second bar's menu must hold a live grab"
    );

    pointer_to_screen(&mut f, &device, Point::from((300.0, 800.0)));
    press(&mut f, &device, BTN_RIGHT);
    release(&mut f, &device, BTN_RIGHT);
    f.double_roundtrip(id);
    assert!(
        f.client(id).popup(&menu2).popup_done,
        "a click outside must close the second bar's menu"
    );
}

#[test]
fn a_windows_menu_opened_over_a_dead_bars_live_tray_menu_is_dismissed_without_killing_the_app() {
    use smithay::utils::IsAlive;

    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();

    let window = map_window(&mut f, wid, "app", (400, 300));
    let window_menu = f.client(wid).create_popup(&window).surface.clone();
    f.client(wid).popup(&window_menu).commit();
    f.roundtrip(wid);
    let bar = map_bar(&mut f, bid);
    open_grabbed_layer_popup(&mut f, bid, &bar, 1);

    let layer = f.client(bid).layer(&bar);
    layer.layer_surface.destroy();
    layer.surface.destroy();
    f.client(bid).flush();
    f.state.server.dispatch_clients();
    assert!(
        f.state().popup_grab.as_ref().is_some_and(
            |g| !g.root.alive() && g.grab.current_grab().is_some_and(|t| t.0 != g.root)
        ),
        "test setup bug: the grab must outlive its root with the tray menu still live"
    );
    let menu = f.client(wid).popup(&window_menu);
    menu.grab(2);
    menu.attach_new_buffer();
    menu.ack_last_and_commit();
    f.client(wid).flush();
    f.state.server.dispatch_clients();
    f.double_roundtrip(wid);

    assert!(
        f.client(wid).popup(&window_menu).popup_done,
        "the window's menu must be dismissed"
    );
}

#[test]
fn a_bar_hidden_behind_a_fullscreen_window_does_not_take_the_keyboard_for_its_popup() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();
    let device = FakeDevice::mouse();

    let bar = map_bar(&mut f, bid);
    let game = fullscreen_game(&mut f, wid);
    assert!(
        f.state().is_output_fullscreen(&output),
        "test setup bug: the output must show the fullscreen window"
    );
    pointer_to_screen(&mut f, &device, Point::from((900.0, 8.0)));
    f.double_roundtrip(wid);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(game.clone()),
        "test setup bug: the fullscreen window must hold the keyboard"
    );

    set_interactivity(
        &mut f,
        bid,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
    );
    let popup = request_layer_popup_grab(&mut f, bid, &bar, 1);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(game),
        "a hidden bar's menu must not take the keyboard from the fullscreen window"
    );
    assert!(
        f.state().on_demand_layer.is_none(),
        "a hidden bar must not be recorded as the on-demand layer"
    );
    assert_popup_grab_refused(&mut f, bid, &popup);
}

#[test]
fn a_bar_hidden_behind_a_fullscreen_window_does_not_take_the_pointer_for_its_popup() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();
    let device = FakeDevice::mouse();

    let bar = map_bar(&mut f, bid);
    let game = fullscreen_game(&mut f, wid);
    assert!(
        f.state().is_output_fullscreen(&output),
        "test setup bug: the output must show the fullscreen window"
    );
    pointer_to_screen(&mut f, &device, Point::from((900.0, 8.0)));
    f.double_roundtrip(wid);
    assert_eq!(
        pointer_focus(&mut f),
        Some(game.clone()),
        "test setup bug: the fullscreen window must hold the pointer"
    );

    let popup = request_layer_popup_grab(&mut f, bid, &bar, 1);

    assert_popup_grab_refused(&mut f, bid, &popup);
    assert_eq!(
        pointer_focus(&mut f),
        Some(game.clone()),
        "the fullscreen window must keep the pointer"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(game),
        "the fullscreen window must keep the keyboard"
    );
}

#[test]
fn a_bar_hidden_by_a_null_buffer_cannot_grab_for_its_popup() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();

    map_window(&mut f, wid, "app", (400, 300));
    let app = server_surface(&window_by_app_id(&mut f, "app").unwrap());
    let bar = map_bar(&mut f, bid);
    set_interactivity(
        &mut f,
        bid,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
    );
    let layer = f.client(bid).layer(&bar);
    layer.attach_null();
    layer.commit();
    f.double_roundtrip(bid);
    let layer = f.client(bid).layer(&bar);
    layer.set_configure_props(LayerConfigureProps {
        size: Some((300, 40)),
        anchor: Some(zwlr_layer_surface_v1::Anchor::Top),
        kb_interactivity: Some(zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand),
        layer: Some(zwlr_layer_shell_v1::Layer::Top),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(bid);

    let popup = request_layer_popup_grab(&mut f, bid, &bar, 1);

    assert_popup_grab_refused(&mut f, bid, &popup);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(app),
        "the window must keep the keyboard"
    );
}

const CANVAS_WIDGET: &str = r#"
[[window_rules]]
app_id = "widget"
position = [0, 0]
"#;

fn map_canvas_widget(
    f: &mut Fixture,
    id: ClientId,
) -> wayland_client::protocol::wl_surface::WlSurface {
    let created = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Top, "widget");
    let surface = created.surface.clone();
    created.set_configure_props(LayerConfigureProps {
        size: Some((200, 150)),
        ..Default::default()
    });
    created.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&surface);
    layer.set_size(200, 150);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().canvas_layers.len(),
        1,
        "test setup bug: the rule must place the layer on the canvas"
    );
    surface
}

#[test]
fn a_shown_canvas_layer_can_grab_for_its_popup() {
    let mut f = Fixture::with_config(config(CANVAS_WIDGET));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let widget = map_canvas_widget(&mut f, id);

    let popup = request_layer_popup_grab(&mut f, id, &widget, 1);

    assert!(
        !f.client(id).popup(&popup).popup_done,
        "a shown canvas layer's menu must stay open"
    );
    assert!(
        f.state().popup_grab.is_some(),
        "a shown canvas layer's menu must hold its grab"
    );
}

#[test]
fn a_canvas_layer_hidden_by_a_null_buffer_cannot_grab_for_its_popup() {
    let mut f = Fixture::with_config(config(CANVAS_WIDGET));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let widget = map_canvas_widget(&mut f, id);
    let layer = f.client(id).layer(&widget);
    layer.attach_null();
    layer.commit();
    f.double_roundtrip(id);

    let popup = request_layer_popup_grab(&mut f, id, &widget, 1);

    assert_popup_grab_refused(&mut f, id, &popup);
}

#[test]
fn a_bar_hidden_on_its_own_output_does_not_take_the_keyboard_while_another_output_is_active() {
    let TwoOutputs {
        mut f,
        fullscreen,
        clear,
        bar_client,
        game,
    } = two_outputs();
    let device = FakeDevice::mouse();

    let fullscreen_wl = f.client(bar_client).output(&fullscreen.name());
    let bar = map_layer_on(
        &mut f,
        bar_client,
        Some(&fullscreen_wl),
        zwlr_layer_shell_v1::Layer::Top,
    );
    assert_eq!(
        smithay::desktop::layer_map_for_output(&fullscreen)
            .layers()
            .count(),
        1,
        "test setup bug: the bar must map on the fullscreen output"
    );
    f.state().focused_output = Some(clear.clone());
    pointer_to_screen(&mut f, &device, Point::from((900.0, 500.0)));
    f.double_roundtrip(bar_client);
    set_interactivity(
        &mut f,
        bar_client,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
    );
    assert!(
        !f.state().is_fullscreen(),
        "test setup bug: the active output must show no fullscreen window"
    );

    let popup = open_grabbed_layer_popup(&mut f, bar_client, &bar, 1);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(game),
        "a bar hidden on its own output must not take the keyboard"
    );
    assert_popup_grab_refused(&mut f, bar_client, &popup);
}

#[test]
fn a_bar_visible_on_its_own_output_gets_the_keyboard_while_a_fullscreen_output_is_active() {
    let TwoOutputs {
        mut f,
        fullscreen,
        clear,
        bar_client,
        ..
    } = two_outputs();
    let device = FakeDevice::mouse();

    let clear_wl = f.client(bar_client).output(&clear.name());
    let bar = map_layer_on(
        &mut f,
        bar_client,
        Some(&clear_wl),
        zwlr_layer_shell_v1::Layer::Top,
    );
    let root = layer_root_on(&clear);
    f.state().focused_output = Some(clear.clone());
    pointer_to_screen(&mut f, &device, Point::from((900.0, 8.0)));
    press(&mut f, &device, BTN_RIGHT);
    release(&mut f, &device, BTN_RIGHT);
    f.double_roundtrip(bar_client);
    set_interactivity(
        &mut f,
        bar_client,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
    );
    f.state().focused_output = Some(fullscreen.clone());
    assert!(
        f.state().is_fullscreen(),
        "test setup bug: the active output must be the fullscreen one"
    );
    assert_ne!(
        keyboard_focus(&mut f),
        Some(root.clone()),
        "test setup bug: only the grab may give the bar the keyboard"
    );

    let popup = open_grabbed_layer_popup(&mut f, bar_client, &bar, 1);

    assert!(
        !f.client(bar_client).popup(&popup).popup_done,
        "a visible bar's menu must stay open"
    );
    assert!(
        f.state().popup_grab.is_some(),
        "a visible bar's menu must keep its grab"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(root),
        "a visible bar's menu must get the keyboard"
    );
}

#[test]
fn an_overlay_layer_over_a_fullscreen_window_gets_the_keyboard_for_its_popup() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();
    let device = FakeDevice::mouse();

    fullscreen_game(&mut f, wid);
    assert!(
        f.state().is_output_fullscreen(&output),
        "test setup bug: the output must show the fullscreen window"
    );
    let overlay = map_layer_on(&mut f, bid, None, zwlr_layer_shell_v1::Layer::Overlay);
    let root = layer_root_on(&output);
    pointer_to_screen(&mut f, &device, Point::from((900.0, 8.0)));
    press(&mut f, &device, BTN_RIGHT);
    release(&mut f, &device, BTN_RIGHT);
    f.double_roundtrip(bid);
    set_interactivity(
        &mut f,
        bid,
        &overlay,
        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
    );
    assert_ne!(
        keyboard_focus(&mut f),
        Some(root.clone()),
        "test setup bug: only the grab may give the overlay the keyboard"
    );

    let popup = open_grabbed_layer_popup(&mut f, bid, &overlay, 1);

    assert!(
        !f.client(bid).popup(&popup).popup_done,
        "an overlay's menu over a fullscreen window must stay open"
    );
    assert!(
        f.state().popup_grab.is_some(),
        "an overlay's menu over a fullscreen window must keep its grab"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(root),
        "an overlay's menu over a fullscreen window must get the keyboard"
    );
}

#[test]
fn a_tray_menu_opened_by_a_touch_tap_stays_open_while_the_pointer_rests_on_another_window() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let wid = f.add_client();
    let bid = f.add_client();
    let device = FakeDevice::mouse();

    map_window(&mut f, wid, "app", (400, 300));
    let app = server_surface(&window_by_app_id(&mut f, "app").unwrap());
    let bar = map_bar(&mut f, bid);
    let root = layer_root_on(&output);
    pointer_to_screen(&mut f, &device, Point::from((960.0, 540.0)));
    f.double_roundtrip(wid);

    let tap = to_canvas(&mut f, Point::from((900.0, 8.0)));
    touch_down(&mut f, tap, 0);
    touch_up(&mut f, 0);
    f.double_roundtrip(bid);
    set_interactivity(
        &mut f,
        bid,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
    );
    assert!(
        f.client(bid).state.touch_events.contains(&TouchEvent::Down),
        "test setup bug: the tap must reach the bar"
    );
    assert_eq!(
        pointer_focus(&mut f),
        Some(app),
        "test setup bug: the pointer must rest on the other client's window"
    );
    assert_ne!(
        keyboard_focus(&mut f),
        Some(root.clone()),
        "test setup bug: only the grab may give the bar the keyboard"
    );

    let popup = open_grabbed_layer_popup(&mut f, bid, &bar, 1);

    assert!(
        !f.client(bid).popup(&popup).popup_done,
        "a touch-opened tray menu must stay open"
    );
    assert!(
        f.state().popup_grab.is_some(),
        "a touch-opened tray menu must keep its grab"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(root),
        "a touch-opened tray menu must get the keyboard"
    );
}

#[test]
fn the_grants_keyboard_enter_carries_the_compositors_own_serial_not_the_grabs() {
    let grab_serial = u32::MAX - 2;

    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();

    let bar = map_bar(&mut f, id);
    let root = layer_root_on(&output);
    pointer_to_screen(&mut f, &device, Point::from((900.0, 8.0)));
    press(&mut f, &device, BTN_RIGHT);
    release(&mut f, &device, BTN_RIGHT);
    f.double_roundtrip(id);
    set_interactivity(
        &mut f,
        id,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
    );

    open_grabbed_layer_popup(&mut f, id, &bar, grab_serial);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(root),
        "test setup bug: the grab must give the bar the keyboard"
    );

    assert_ne!(
        keyboard_enter_serial(&mut f),
        grab_serial,
        "the grant's keyboard enter must not reuse the grab's serial"
    );
}

#[test]
fn an_exclusive_bar_yields_the_keyboard_to_a_window_that_goes_fullscreen_over_it() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let bid = f.add_client();
    let gid = f.add_client();
    let bar = map_bar(&mut f, bid);
    set_interactivity(
        &mut f,
        bid,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive,
    );
    let bar_root = layer_root_on(&output);
    let game_surface = map_window(&mut f, gid, "game", (800, 600));
    let game_window = window_by_app_id(&mut f, "game").unwrap();
    let game = server_surface(&game_window);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(bar_root.clone()),
        "test setup bug: the exclusive bar must hold the keyboard"
    );

    f.client(gid).window(&game_surface).set_fullscreen(None);
    f.double_roundtrip(gid);
    adopt_last_configure(&mut f, gid, &game_surface);
    tick_until_settled(&mut f);
    assert_eq!(
        f.state().stage.fullscreen_output_of(&game_window),
        Some("HEADLESS-1"),
        "test setup bug: the window must be fullscreen over the bar"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(game),
        "the window going fullscreen over the bar must take the keyboard"
    );

    f.client(gid).window(&game_surface).unset_fullscreen();
    f.double_roundtrip(gid);
    f.double_roundtrip(bid);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(bar_root),
        "the bar must take the keyboard back once uncovered"
    );
}

#[test]
fn an_exclusive_layer_hidden_under_a_fullscreen_window_takes_the_keyboard_only_once_uncovered() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let gid = f.add_client();
    let bid = f.add_client();
    let game_surface = map_window(&mut f, gid, "game", (800, 600));
    f.client(gid).window(&game_surface).set_fullscreen(None);
    f.double_roundtrip(gid);
    adopt_last_configure(&mut f, gid, &game_surface);
    tick_until_settled(&mut f);
    let game = server_surface(&window_by_app_id(&mut f, "game").unwrap());
    assert!(
        f.state().is_fullscreen(),
        "test setup bug: the window must be fullscreen"
    );

    let bar = map_bar(&mut f, bid);
    set_interactivity(
        &mut f,
        bid,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive,
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(game),
        "a bar hidden under the fullscreen window must not take the keyboard"
    );

    f.client(gid).window(&game_surface).unset_fullscreen();
    f.double_roundtrip(gid);
    f.double_roundtrip(bid);
    let output = f.state().active_output().unwrap();
    assert_eq!(
        keyboard_focus(&mut f),
        Some(layer_root_on(&output)),
        "the fullscreen exit uncovers the exclusive bar, which takes the keyboard"
    );
}

#[test]
fn an_exclusive_layer_on_another_output_than_the_fullscreen_window_takes_the_keyboard() {
    let TwoOutputs {
        mut f,
        clear,
        bar_client,
        ..
    } = two_outputs();
    let clear_wl = f.client(bar_client).output(&clear.name());
    let bar = map_layer_on(
        &mut f,
        bar_client,
        Some(&clear_wl),
        zwlr_layer_shell_v1::Layer::Top,
    );
    set_interactivity(
        &mut f,
        bar_client,
        &bar,
        zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive,
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(layer_root_on(&clear)),
        "an exclusive bar on an output with no fullscreen window must take the keyboard"
    );
}

#[test]
fn an_exclusive_overlay_layer_over_a_fullscreen_window_takes_the_keyboard() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let gid = f.add_client();
    let bid = f.add_client();
    fullscreen_game(&mut f, gid);
    let overlay = map_layer_on(&mut f, bid, None, zwlr_layer_shell_v1::Layer::Overlay);
    set_interactivity(
        &mut f,
        bid,
        &overlay,
        zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive,
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(layer_root_on(&output)),
        "an exclusive Overlay layer over the fullscreen window must take the keyboard"
    );
}

const KEY_LEFTALT: u32 = 56;

fn open_tray_menu(
    f: &mut Fixture,
    id: ClientId,
    device: &FakeDevice,
) -> (
    wayland_client::protocol::wl_surface::WlSurface,
    wayland_client::protocol::wl_surface::WlSurface,
) {
    let bar = map_bar(f, id);
    pointer_to_screen(f, device, Point::from((900.0, 8.0)));
    press(f, device, BTN_RIGHT);
    release(f, device, BTN_RIGHT);
    f.double_roundtrip(id);
    let menu = open_grabbed_layer_popup(f, id, &bar, 1);
    assert!(
        f.state()
            .popup_grab
            .as_ref()
            .is_some_and(|g| !g.has_keyboard_grab)
            && !f.client(id).popup(&menu).popup_done,
        "test setup bug: the tray menu must hold a pointer-only grab"
    );
    (bar, menu)
}

pub(super) fn window_at_600_400(
    f: &mut Fixture,
    id: ClientId,
    app_id: &str,
) -> (
    wayland_client::protocol::wl_surface::WlSurface,
    smithay::desktop::Window,
) {
    let surface = map_window(f, id, app_id, (400, 300));
    let window = window_by_app_id(f, app_id).unwrap();
    f.state().map_window(
        crate::state::StageWindow::Client(window.clone()),
        (600, 400),
        true,
    );
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom_target = None;
    });
    f.double_roundtrip(id);
    (surface, window)
}

fn alt_drag(f: &mut Fixture, device: &FakeDevice, from: Point<f64, Logical>, by: (f64, f64)) {
    pointer_to_screen(f, device, from);
    key_press(f, KEY_LEFTALT);
    press(f, device, BTN_LEFT);
    pointer_to_screen(f, device, from + Point::from(by));
    release(f, device, BTN_LEFT);
    key_release(f, KEY_LEFTALT);
}

#[test]
fn a_canvas_pan_dismisses_an_open_tray_menu() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();
    let (bar, menu) = open_tray_menu(&mut f, id, &device);
    let camera = f.state().camera();

    pointer_to_screen(&mut f, &device, Point::from((300.0, 800.0)));
    press(&mut f, &device, BTN_LEFT);
    pointer_to_screen(&mut f, &device, Point::from((100.0, 700.0)));
    release(&mut f, &device, BTN_LEFT);
    f.double_roundtrip(id);

    assert!(
        f.client(id).popup(&menu).popup_done,
        "the pan must dismiss the menu"
    );
    assert!(
        f.state().popup_grab.is_none(),
        "the menu's grab must end with it"
    );
    assert_ne!(f.state().camera(), camera, "the drag must still pan");

    f.client(id).popup(&menu).destroy();
    f.client(id).layer(&bar).layer_surface.destroy();
    f.double_roundtrip(id);
}

#[test]
fn moving_a_window_dismisses_an_open_tray_menu() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let bid = f.add_client();
    let wid = f.add_client();
    let device = FakeDevice::mouse();
    let (_surface, window) = window_at_600_400(&mut f, wid, "app");
    let (bar, menu) = open_tray_menu(&mut f, bid, &device);

    alt_drag(&mut f, &device, Point::from((800.0, 550.0)), (100.0, 50.0));
    f.double_roundtrip(bid);

    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(Point::from((700, 450))),
        "the window must move with the drag"
    );
    assert!(
        f.client(bid).popup(&menu).popup_done && f.state().popup_grab.is_none(),
        "the move must dismiss the menu"
    );

    f.client(bid).popup(&menu).destroy();
    f.client(bid).layer(&bar).layer_surface.destroy();
    f.double_roundtrip(bid);
}

#[test]
fn moving_a_window_dismisses_its_own_menu_and_returns_it_the_keyboard() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();
    let (surface, window) = window_at_600_400(&mut f, id, "app");
    let app = server_surface(&window);
    let menu = open_grabbed_popup(&mut f, id, &surface, 1);
    assert!(
        f.state()
            .popup_grab
            .as_ref()
            .is_some_and(|g| g.has_keyboard_grab),
        "test setup bug: the window's menu must hold the keyboard too"
    );

    alt_drag(&mut f, &device, Point::from((800.0, 650.0)), (100.0, 50.0));
    f.double_roundtrip(id);

    assert_eq!(
        f.state().stage.position_of_i32(&window),
        Some(Point::from((700, 450))),
        "the window must move with the drag"
    );
    assert!(
        f.client(id).popup(&menu).popup_done && f.state().popup_grab.is_none(),
        "the move must dismiss the window's menu"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(app),
        "the keyboard must return to the window"
    );

    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}

#[test]
fn a_windows_menu_opens_after_a_pan_dismissed_a_tray_menu() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let bid = f.add_client();
    let wid = f.add_client();
    let device = FakeDevice::mouse();
    let (surface, window) = window_at_600_400(&mut f, wid, "app");
    let (bar, tray_menu) = open_tray_menu(&mut f, bid, &device);

    pointer_to_screen(&mut f, &device, Point::from((300.0, 800.0)));
    press(&mut f, &device, BTN_LEFT);
    pointer_to_screen(&mut f, &device, Point::from((250.0, 800.0)));
    release(&mut f, &device, BTN_LEFT);
    f.double_roundtrip(bid);
    f.state().with_output_state(|os| {
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
    });
    pointer_to_screen(&mut f, &device, Point::from((800.0, 550.0)));
    press(&mut f, &device, BTN_RIGHT);
    release(&mut f, &device, BTN_RIGHT);
    f.double_roundtrip(wid);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&window)),
        "test setup bug: the click must focus the window"
    );

    let menu = open_grabbed_popup(&mut f, wid, &surface, 2);
    assert!(
        !f.client(wid).popup(&menu).popup_done,
        "the window's menu must open"
    );
    assert_eq!(
        popup_grab_root(&mut f),
        Some(server_surface(&window)),
        "the window's menu must hold the grab"
    );

    f.client(wid).popup(&menu).destroy();
    f.client(bid).popup(&tray_menu).destroy();
    f.client(bid).layer(&bar).layer_surface.destroy();
    f.double_roundtrip(wid);
    f.double_roundtrip(bid);
}

const MENU_OVER_WINDOW: (f64, f64) = (650.0, 425.0);
const MENU_OVER_CANVAS: (f64, f64) = (540.0, 370.0);
const OUTSIDE: (f64, f64) = (300.0, 800.0);

pub(super) fn open_window_menu(
    f: &mut Fixture,
    id: ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) -> wayland_client::protocol::wl_surface::WlSurface {
    let menu = open_grabbed_popup(f, id, surface, 1);
    grow_popup(f, id, &menu, (200, 100));
    assert!(
        menu_open(f, id, &menu)
            && f.state()
                .popup_grab
                .as_ref()
                .is_some_and(|g| g.has_keyboard_grab)
            && f.client(id).popup(&menu).pending_configure.pos == (-100, -50),
        "test setup bug: the menu must hold the grab, centered on the window's corner"
    );
    menu
}

fn menu_open(
    f: &mut Fixture,
    id: ClientId,
    menu: &wayland_client::protocol::wl_surface::WlSurface,
) -> bool {
    !f.client(id).popup(menu).popup_done
        && f.state()
            .popup_grab
            .as_ref()
            .is_some_and(|g| !g.grab.has_ended())
}

pub(super) fn click_at(f: &mut Fixture, device: &FakeDevice, at: (f64, f64)) {
    pointer_to_screen(f, device, Point::from(at));
    press(f, device, BTN_LEFT);
    release(f, device, BTN_LEFT);
}

#[test]
fn presses_inside_a_windows_menu_keep_it_open_and_reach_its_client() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();
    let (surface, _window) = window_at_600_400(&mut f, id, "app");
    let menu = open_window_menu(&mut f, id, &surface);

    for at in [MENU_OVER_WINDOW, MENU_OVER_CANVAS] {
        f.client(id).state.pointer_buttons.clear();
        click_at(&mut f, &device, at);
        f.double_roundtrip(id);
        assert!(
            menu_open(&mut f, id, &menu),
            "a press at {at:?} inside the menu must keep it open"
        );
        assert_eq!(
            f.client(id).state.pointer_buttons,
            vec![(BTN_LEFT, 1), (BTN_LEFT, 0)],
            "the menu's client must get the button pressed at {at:?}"
        );
    }

    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}

#[test]
fn a_press_on_the_menus_parent_window_leaves_the_menu_to_its_client() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();
    let (surface, _window) = window_at_600_400(&mut f, id, "app");
    let menu = open_window_menu(&mut f, id, &surface);
    f.client(id).state.pointer_buttons.clear();

    click_at(&mut f, &device, (900.0, 600.0));
    f.double_roundtrip(id);

    assert!(
        menu_open(&mut f, id, &menu),
        "the compositor must not dismiss a menu over a press on its own parent"
    );
    assert_eq!(
        f.client(id).state.pointer_buttons,
        vec![(BTN_LEFT, 1), (BTN_LEFT, 0)],
        "the parent's client must get the button"
    );

    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}

#[test]
fn scrolling_inside_a_windows_menu_keeps_it_open() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();
    let (surface, _window) = window_at_600_400(&mut f, id, "app");
    let menu = open_window_menu(&mut f, id, &surface);

    for at in [MENU_OVER_WINDOW, MENU_OVER_CANVAS] {
        f.client(id).state.pointer_axes.clear();
        pointer_to_screen(&mut f, &device, Point::from(at));
        wheel_notch_down(&mut f, &device);
        f.double_roundtrip(id);
        assert!(
            menu_open(&mut f, id, &menu),
            "a scroll at {at:?} inside the menu must keep it open"
        );
        assert!(
            !f.client(id).state.pointer_axes.is_empty(),
            "the menu's client must get the scroll at {at:?}"
        );
    }

    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}

#[test]
fn a_submenu_opened_by_the_pointer_stays_open_until_a_press_outside_closes_both() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let device = FakeDevice::mouse();
    let (surface, _window) = window_at_600_400(&mut f, id, "app");
    let menu = open_window_menu(&mut f, id, &surface);

    click_at(&mut f, &device, MENU_OVER_WINDOW);
    f.double_roundtrip(id);
    let submenu = open_grabbed_popup(&mut f, id, &menu, 2);
    grow_popup(&mut f, id, &submenu, (200, 100));
    pointer_to_screen(&mut f, &device, Point::from((450.0, 320.0)));
    f.double_roundtrip(id);
    assert!(
        menu_open(&mut f, id, &submenu) && !f.client(id).popup(&menu).popup_done,
        "the submenu and its menu must both stay open"
    );

    click_at(&mut f, &device, OUTSIDE);
    f.double_roundtrip(id);
    assert!(
        f.client(id).popup(&submenu).popup_done && f.client(id).popup(&menu).popup_done,
        "a press outside must close the submenu and its menu"
    );
    assert!(
        f.state().popup_grab.is_none(),
        "the grab must end with them"
    );

    f.client(id).popup(&submenu).destroy();
    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}

#[test]
fn a_pinned_windows_menu_stays_open_for_a_press_inside_and_closes_for_one_outside() {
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
    let device = FakeDevice::mouse();
    let surface = map_window(&mut f, id, "pin", (200, 150));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    let pin = f.state().stage.pin_of(&window).unwrap().screen_pos.to_f64();
    let menu = open_window_menu(&mut f, id, &surface);
    let window_and_menu = smithay::utils::Rectangle::<f64, Logical>::new(
        pin - Point::from((100.0, 50.0)),
        (300.0, 200.0).into(),
    );
    assert!(
        !window_and_menu.contains(Point::from(OUTSIDE)),
        "test setup bug: the outside point must miss the pinned window and its menu"
    );
    let overhang = (pin.x - 50.0, pin.y + 25.0);
    assert!(
        overhang.0 >= 0.0 && overhang.1 >= 0.0,
        "test setup bug: the menu's overhang must be on screen, got {overhang:?}"
    );

    click_at(&mut f, &device, overhang);
    f.double_roundtrip(id);
    assert!(
        menu_open(&mut f, id, &menu),
        "a press inside the pinned window's menu must keep it open"
    );

    click_at(&mut f, &device, OUTSIDE);
    f.double_roundtrip(id);
    assert!(
        f.client(id).popup(&menu).popup_done && f.state().popup_grab.is_none(),
        "a press outside must close the pinned window's menu"
    );

    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}

#[test]
fn hovering_from_a_windows_menu_onto_another_clients_window_keeps_the_menu_open() {
    hover_from_a_windows_menu_onto_another_clients_window(Fixture::new());
}

#[test]
fn hovering_from_a_windows_menu_with_focus_follows_mouse_keeps_the_menu_open() {
    hover_from_a_windows_menu_onto_another_clients_window(Fixture::with_config(config(
        "focus_follows_mouse = true\n",
    )));
}

fn hover_from_a_windows_menu_onto_another_clients_window(mut f: Fixture) {
    f.add_output(1, (1920, 1080));
    let other_id = f.add_client();
    let id = f.add_client();
    let device = FakeDevice::mouse();
    map_window(&mut f, other_id, "other", (400, 300));
    let other = window_by_app_id(&mut f, "other").unwrap();
    let (surface, window) = window_at_600_400(&mut f, id, "app");
    f.state().map_window(
        crate::state::StageWindow::Client(other.clone()),
        (1200, 400),
        false,
    );
    f.double_roundtrip(other_id);
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&window)),
        "test setup bug: the menu's window must hold the keyboard"
    );
    let menu = open_window_menu(&mut f, id, &surface);

    pointer_to_screen(&mut f, &device, Point::from(MENU_OVER_CANVAS));
    pointer_to_screen(&mut f, &device, Point::from(MENU_OVER_WINDOW));
    pointer_to_screen(&mut f, &device, Point::from((1400.0, 550.0)));
    f.double_roundtrip(id);
    f.double_roundtrip(other_id);

    assert!(
        menu_open(&mut f, id, &menu),
        "hovering onto another client's window must leave the menu open"
    );
    assert!(
        f.state().seat.get_pointer().unwrap().is_grabbed(),
        "the menu's pointer grab must stay installed"
    );

    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}
