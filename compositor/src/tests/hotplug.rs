use smithay::desktop::layer_map_for_output;
use smithay::output::Output;
use smithay::utils::{Logical, Point};
use wayland_client::protocol::wl_surface::WlSurface as ClientSurface;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use super::client::{ClientId, LayerConfigureProps};
use super::input_backend::{key_press, key_release};
use super::{
    Fixture, PositionOfI32, TICK, config, keyboard_focus, map_window, server_surface,
    window_by_app_id,
};

#[test]
fn window_survives_output_removal() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();

    map_window(&mut f, id, "app", (400, 300));
    let window = window_by_app_id(&mut f, "app").unwrap();
    assert_eq!(f.state().stage.windows().count(), 1);

    f.remove_output(&out2);

    assert_eq!(f.state().stage.windows().count(), 1);
    assert!(window_by_app_id(&mut f, "app").is_some());
    assert!(f.state().stage.position_of_i32(&window).is_some());
    assert_eq!(
        f.state().output_for_window(&window).map(|o| o.name()),
        Some(out1.name())
    );
}

#[test]
fn fullscreen_on_removed_output_exits_to_survivor() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "fs"
output = "HEADLESS-2"
"#,
    ));
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-2")
    );

    let _ = f.client(id).window(&surface).format_recent_configures();

    f.remove_output(&out2);
    f.double_roundtrip(id);

    assert!(!f.state().stage.has_fullscreen());
    assert!(f.state().stage.fullscreen_output_of(&window).is_none());

    let post = f.client(id).window(&surface).format_recent_configures();
    assert!(
        !post.is_empty(),
        "expected an exit configure after the output was removed"
    );
    assert!(
        !post.contains("Fullscreen"),
        "exit configure must not carry Fullscreen, got:\n{post}"
    );

    assert_eq!(
        f.state().output_for_window(&window).map(|o| o.name()),
        Some(out1.name())
    );
}

#[test]
fn pinned_on_removed_output_reassigns() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [320, 240]
"#,
    ));
    let out2 = f.add_output(2, (1920, 1080));
    let _out1 = f.add_output(1, (800, 600));
    let id = f.add_client();

    map_window(&mut f, id, "pin", (320, 240));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(site.output, "HEADLESS-2");
    assert_eq!(site.screen_pos, Point::from((800, 420)));

    f.remove_output(&out2);

    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(site.output, "HEADLESS-1");
    assert_eq!(site.screen_pos, Point::from((480, 360)));
}

#[test]
fn last_output_removal_leaves_placeholder() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "app", (400, 300));
    let window = window_by_app_id(&mut f, "app").unwrap();
    let pos_before = f.state().stage.position_of_i32(&window).unwrap();

    f.remove_output(&out1);

    assert!(f.state().disconnected_outputs.contains("HEADLESS-1"));
    assert!(f.state().active_output().is_some());
    assert_eq!(f.state().stage.windows().count(), 1);
    assert_eq!(f.state().stage.position_of_i32(&window), Some(pos_before));

    let out2 = f.add_output(2, (1280, 720));
    f.roundtrip(id);

    assert!(f.state().disconnected_outputs.is_empty());
    assert_eq!(f.state().stage.windows().count(), 1);
    assert_eq!(
        f.state().output_for_window(&window).map(|o| o.name()),
        Some(out2.name())
    );
}

#[test]
fn fullscreen_survives_unplug_replug_without_leak() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "app", (800, 600));
    let window = window_by_app_id(&mut f, "app").unwrap();

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    f.client(id).window(&surface).ack_last_and_commit();
    f.double_roundtrip(id);
    assert!(f.state().stage.has_fullscreen());

    f.remove_output(&out1);
    assert!(!f.state().stage.has_fullscreen());
    assert!(f.state().disconnected_outputs.contains("HEADLESS-1"));

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert!(f.state().stage.has_fullscreen());
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-1")
    );

    let out2 = f.add_output(2, (1280, 720));
    assert!(f.state().disconnected_outputs.is_empty());
    assert!(!f.state().stage.has_fullscreen());
    assert!(f.state().stage.fullscreen_output_of(&window).is_none());
    for output in f.state().space.outputs().cloned().collect::<Vec<_>>() {
        assert!(
            crate::state::output_state(&output)
                .fullscreen_return
                .is_none()
        );
    }
    assert_eq!(
        f.state().output_for_window(&window).map(|o| o.name()),
        Some(out2.name())
    );
}

#[test]
fn focus_and_pointer_move_to_survivor() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));

    f.state().focused_output = Some(out2.clone());
    f.state().warp_pointer((2400.0, 300.0).into());
    assert_eq!(
        f.state().active_output().map(|o| o.name()),
        Some(out2.name())
    );

    f.remove_output(&out2);

    assert_eq!(
        f.state().focused_output.as_ref().map(|o| o.name()),
        Some(out1.name())
    );
    let pointer = f.state().seat.get_pointer().unwrap().current_location();
    assert_eq!((pointer.x, pointer.y), (0.0, 0.0));
}

#[test]
fn a_fullscreen_suspended_pin_rebinds_with_its_whole_frame_on_screen() {
    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4

[[window_rules]]
app_id = "pin"
pinned_to_screen = true
decoration = "server"
"#,
    ));
    let out1 = f.add_output(1, (1920, 1080));
    let _out2 = f.add_output(2, (800, 600));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "pin", (320, 240));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    let chrome = f.state().element_chrome(&window);
    assert_eq!(
        (chrome.bar, chrome.border),
        (25, 4),
        "precondition: the pin wears a bar and a border"
    );
    assert_eq!(
        f.state().stage.pin_of(&window).unwrap().output,
        "HEADLESS-1"
    );

    let target = f.client(id).output("HEADLESS-2");
    f.client(id).window(&surface).set_fullscreen(Some(&target));
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-2")
    );
    assert!(
        f.state().stage.pin_of(&window).is_none(),
        "precondition: the fullscreen suspended the pin"
    );

    f.remove_output(&out1);

    let survivor = f.state().space.outputs().next().cloned().unwrap();
    let saved = crate::state::output_state(&survivor)
        .fullscreen_return
        .as_ref()
        .and_then(|r| r.pinned.clone())
        .expect("the suspended pin survives the unplug");
    assert_eq!(saved.output, "HEADLESS-2");

    let frame = chrome.frame_loc(saved.screen_pos);
    let frame_size = chrome.frame_size(smithay::utils::Size::from((320, 240)));
    assert!(
        frame.x >= 0 && frame.y >= 0,
        "the frame's top-left stays on the survivor, got {frame:?}"
    );
    assert_eq!(
        (frame.x + frame_size.w, frame.y + frame_size.h),
        (800, 600),
        "the whole frame stays inside the survivor"
    );
}

#[test]
fn window_shown_on_a_sharper_output_is_told_the_new_scale() {
    let mut f = Fixture::new();
    let coarse = f.add_output_scaled(1, (1920, 1080), 1.0);
    let fine = f.add_output_scaled(2, (2880, 1800), 1.5);
    crate::state::output_state(&fine).camera = Point::from((5000.0, 5000.0));
    f.state().update_output_from_camera();
    let id = f.add_client();

    let surface = map_window(&mut f, id, "app", (400, 300));
    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);

    let window = window_by_app_id(&mut f, "app").unwrap();
    assert_eq!(
        f.state().output_for_window(&window).map(|o| o.name()),
        Some(coarse.name()),
        "the window opens on the coarse output"
    );
    let on_coarse = f.client(id).preferred_scales_for(&surface);
    assert_eq!(
        on_coarse,
        vec![120],
        "and is told to render 1:1 for it, once"
    );

    f.remove_output(&coarse);
    f.double_roundtrip(id);
    assert_eq!(
        f.client(id).preferred_scales_for(&surface),
        on_coarse,
        "off every viewport, the client is left alone rather than handed a \
         scale for an output that does not show it"
    );

    crate::state::output_state(&fine).camera = Point::from((-960.0, -600.0));
    f.state().update_output_from_camera();
    f.state().refresh_window_outputs();
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).preferred_scales_for(&surface),
        vec![120, 180],
        "shown at 1.5, the client is told 1.5, once and not once per frame"
    );
}

fn sharp_output_shows_the_window_coarse_one_is_active(f: &mut Fixture) {
    f.add_output_scaled(1, (2880, 1800), 2.0);
    let coarse = f.add_output_scaled(2, (1920, 1080), 1.0);
    f.state().focused_output = Some(coarse);
}

#[test]
fn late_fractional_scale_object_hears_only_the_scale_of_the_output_showing_the_window() {
    let mut f = Fixture::new();
    sharp_output_shows_the_window_coarse_one_is_active(&mut f);
    let id = f.add_client();

    let surface = map_window(&mut f, id, "app", (400, 300));
    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);

    assert_eq!(f.client(id).preferred_scales_for(&surface), vec![240]);
}

#[test]
fn scale_object_bound_before_the_first_commit_hears_the_active_output_then_the_showing_one() {
    let mut f = Fixture::new();
    sharp_output_shows_the_window_coarse_one_is_active(&mut f);
    let id = f.add_client();

    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id("app");
    f.client(id).get_fractional_scale(&surface);
    f.roundtrip(id);

    let window = f.client(id).window(&surface);
    window.commit();
    f.roundtrip(id);

    let window = f.client(id).window(&surface);
    window.set_size(400, 300);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);

    assert_eq!(f.client(id).preferred_scales_for(&surface), vec![120, 240]);
}

#[test]
fn late_fractional_scale_object_on_a_subsurface_hears_only_the_stored_scale() {
    let mut f = Fixture::new();
    sharp_output_shows_the_window_coarse_one_is_active(&mut f);
    let id = f.add_client();
    let parent = map_window(&mut f, id, "app", (400, 300));
    let sub = f
        .client(id)
        .create_subsurface(&parent, (50, 50), (100, 100));
    f.double_roundtrip(id);

    f.client(id).get_fractional_scale(&sub);
    f.double_roundtrip(id);

    assert_eq!(f.client(id).preferred_scales_for(&sub), vec![240]);
}

#[test]
fn fractional_scale_object_on_a_fresh_subsurface_hears_the_active_output_then_the_showing_one() {
    let mut f = Fixture::new();
    sharp_output_shows_the_window_coarse_one_is_active(&mut f);
    let id = f.add_client();
    let parent = map_window(&mut f, id, "app", (400, 300));
    let sub = f
        .client(id)
        .create_subsurface(&parent, (50, 50), (100, 100));
    f.client(id).get_fractional_scale(&sub);
    f.double_roundtrip(id);

    assert_eq!(f.client(id).preferred_scales_for(&sub), vec![120, 240]);
}

#[test]
fn layer_asking_for_the_scale_last_still_gets_its_own_output() {
    let mut f = Fixture::new();
    let _coarse = f.add_output_scaled(1, (1920, 1080), 1.0);
    let fine = f.add_output_scaled(2, (2880, 1800), 1.5);
    let id = f.add_client();
    f.roundtrip(id);
    assert_eq!(
        f.state().active_output().map(|o| o.name()),
        Some("HEADLESS-1".to_owned()),
        "the test needs the coarse output active to be able to tell the two apart"
    );

    let wl_output = f.client(id).output(&fine.name());
    let layer = f.client(id).create_layer(
        Some(&wl_output),
        wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer::Overlay,
        "panel",
    );
    let surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((400, 300)),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);

    f.client(id).get_fractional_scale(&surface);
    let layer = f.client(id).layer(&surface);
    layer.set_size(400, 300);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    assert_eq!(
        f.client(id).preferred_scales_for(&surface),
        vec![180],
        "the bar renders for its own 1.5 output, not the active 1.0 one"
    );
}

#[test]
fn canvas_layer_is_told_its_own_output_scale() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
position = [0, 0]
"#,
    ));
    let _coarse = f.add_output_scaled(1, (1920, 1080), 1.0);
    let fine = f.add_output_scaled(2, (2880, 1800), 1.5);
    let id = f.add_client();
    f.roundtrip(id);
    assert_eq!(
        f.state().active_output().map(|o| o.name()),
        Some("HEADLESS-1".to_owned()),
        "the test needs the coarse output active to be able to tell the two apart"
    );

    let wl_output = f.client(id).output(&fine.name());
    let layer = f.client(id).create_layer(
        Some(&wl_output),
        wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer::Overlay,
        "widget",
    );
    let surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((400, 300)),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);

    f.client(id).get_fractional_scale(&surface);
    let layer = f.client(id).layer(&surface);
    layer.set_size(400, 300);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    assert_eq!(
        f.state().canvas_layers.len(),
        1,
        "the rule put it on the canvas, not in a layer map"
    );
    assert_eq!(
        f.client(id).preferred_scales_for(&surface),
        vec![180],
        "the widget renders for its own 1.5 output"
    );
}

type View = (Point<f64, Logical>, f64);
const PANNED: View = (Point::new(-1234.0, -5678.0), 0.5);

fn park(output: &Output, (camera, zoom): View) {
    let mut os = crate::state::output_state(output);
    os.camera = camera;
    os.camera_target = None;
    os.zoom = zoom;
    os.zoom_target = None;
}

fn view(output: &Output) -> View {
    let os = crate::state::output_state(output);
    (os.camera, os.zoom)
}

#[test]
fn a_second_monitor_plugged_back_in_gets_its_view_back() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    park(&out2, PANNED);

    f.remove_output(&out2);
    let back = f.hotplug_output(2, (1920, 1080));

    assert_eq!(view(&back), PANNED);
}

#[test]
fn the_last_monitor_plugged_back_in_gets_its_view_back() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    park(&out1, PANNED);

    f.remove_output(&out1);
    let back = f.hotplug_output(1, (1920, 1080));

    assert_eq!(view(&back), PANNED);
}

#[test]
fn the_last_monitor_comes_back_at_the_view_its_placeholder_reached() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    park(&out1, PANNED);
    f.remove_output(&out1);
    let moved: View = (Point::from((2048.0, 512.0)), 0.25);
    park(&out1, moved);

    let back = f.hotplug_output(1, (1920, 1080));

    assert_eq!(view(&back), moved);
}

#[test]
fn the_last_monitor_comes_back_where_a_window_mapped_while_away_moved_its_view() {
    let mut f = Fixture::with_config(config(
        r#"
[zoom]
reset_on_new_window = true
"#,
    ));
    let out1 = f.add_output(1, (1920, 1080));
    park(&out1, PANNED);
    f.remove_output(&out1);
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let moved = f.state().landing_view_on(&out1);
    assert_ne!(
        moved, PANNED,
        "precondition: the map moved the placeholder's view"
    );

    let back = f.hotplug_output(1, (1920, 1080));

    assert_eq!(view(&back), moved);
}

#[test]
fn a_monitor_never_seen_before_starts_at_the_default_view() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    park(&out2, PANNED);
    f.remove_output(&out2);

    let fresh = f.hotplug_output(3, (1920, 1080));

    assert_eq!(view(&fresh), (Point::from((-960.0, -540.0)), 1.0));
}

#[test]
fn a_monitor_unplugged_again_comes_back_at_its_latest_view() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    park(&out2, PANNED);
    f.remove_output(&out2);
    let back = f.hotplug_output(2, (1920, 1080));

    let later: View = (Point::from((2048.0, 512.0)), 0.25);
    park(&back, later);
    f.remove_output(&back);
    let again = f.hotplug_output(2, (1920, 1080));

    assert_eq!(view(&again), later);
}

#[test]
fn a_monitor_unplugged_in_fullscreen_comes_back_at_the_view_before_it() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "fs"
output = "HEADLESS-2"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();
    park(&out2, PANNED);
    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-2")
    );
    assert_ne!(
        view(&out2),
        PANNED,
        "precondition: the fullscreen parked the view elsewhere"
    );

    f.remove_output(&out2);
    let back = f.hotplug_output(2, (1920, 1080));

    assert_eq!(view(&back), PANNED);
}

fn tick_into_flight(f: &mut Fixture, output: &Output, landing: View) {
    f.state().tick_viewports(TICK);
    let now = view(output);
    assert!(
        now != PANNED && now != landing,
        "precondition: the flight is under way, at {now:?}"
    );
}

#[test]
fn a_monitor_unplugged_mid_pan_comes_back_at_the_pans_target() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    park(&out2, PANNED);
    let landing: View = (Point::from((2048.0, 512.0)), PANNED.1);
    crate::state::output_state(&out2).camera_target = Some(landing.0);
    tick_into_flight(&mut f, &out2, landing);

    f.remove_output(&out2);
    let back = f.hotplug_output(2, (1920, 1080));

    assert_eq!(view(&back), landing);
}

#[test]
fn a_monitor_unplugged_mid_zoom_comes_back_at_the_zooms_landing() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    park(&out2, PANNED);
    let landing: View = (Point::from((-2840.0, -160.0)), 0.25);
    f.state().set_camera_anchor(
        &out2,
        Point::from((1000.0, 2000.0)),
        Point::from((960.0, 540.0)),
        landing.1,
    );
    tick_into_flight(&mut f, &out2, landing);

    f.remove_output(&out2);
    let back = f.hotplug_output(2, (1920, 1080));

    assert_eq!(view(&back), landing);
}

fn mapped_layers(f: &mut Fixture) -> usize {
    let outputs: Vec<Output> = f.state().space.outputs().cloned().collect();
    outputs
        .iter()
        .map(|o| layer_map_for_output(o).layers().count())
        .sum()
}

fn create_bar(f: &mut Fixture, id: ClientId, kb: KeyboardInteractivity) -> ClientSurface {
    let layer = f.client(id).create_layer(None, Layer::Top, "bar");
    let surface = layer.surface.clone();
    layer.set_configure_props(LayerConfigureProps {
        size: Some((300, 40)),
        anchor: Some(Anchor::Top),
        kb_interactivity: Some(kb),
        ..Default::default()
    });
    layer.commit();
    f.roundtrip(id);
    if !f.client(id).layer(&surface).configures_received.is_empty() {
        let layer = f.client(id).layer(&surface);
        layer.set_size(300, 40);
        layer.attach_new_buffer();
        layer.ack_last_and_commit();
        f.double_roundtrip(id);
    }
    surface
}

#[test]
fn a_bar_created_with_no_monitor_attached_is_closed() {
    let mut f = Fixture::new();
    let out = f.add_output(1, (1920, 1080));
    f.remove_output(&out);
    let id = f.add_client();

    let bar = create_bar(&mut f, id, KeyboardInteractivity::None);

    assert!(
        f.client(id).layer(&bar).close_requested,
        "the bar must be closed"
    );
    assert_eq!(mapped_layers(&mut f), 0, "no layer map may hold the bar");
    f.hotplug_output(1, (1920, 1080));
}

#[test]
fn a_launcher_created_with_no_monitor_attached_does_not_take_the_keyboard() {
    let mut f = Fixture::new();
    let out = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.remove_output(&out);

    let launcher = create_bar(&mut f, id, KeyboardInteractivity::Exclusive);

    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&window)),
        "the launcher must not take the keyboard"
    );
    assert!(f.client(id).layer(&launcher).close_requested);

    f.hotplug_output(1, (1920, 1080));
    f.double_roundtrip(id);
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&window)));
}

#[test]
fn a_bar_created_with_a_monitor_attached_maps() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let bar = create_bar(&mut f, id, KeyboardInteractivity::None);

    assert!(!f.client(id).layer(&bar).close_requested);
    assert_eq!(mapped_layers(&mut f), 1);
}

#[test]
fn a_bar_created_after_the_monitor_is_plugged_back_in_maps() {
    let mut f = Fixture::new();
    let out = f.add_output(1, (1920, 1080));
    f.remove_output(&out);
    f.hotplug_output(1, (1920, 1080));
    let id = f.add_client();

    let bar = create_bar(&mut f, id, KeyboardInteractivity::None);

    assert!(!f.client(id).layer(&bar).close_requested);
    assert_eq!(mapped_layers(&mut f), 1);
}

const KEY_Z: u32 = 44;

#[test]
fn unplugging_a_monitor_dismisses_an_open_menu() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    let id = f.add_client();
    let parent = map_window(&mut f, id, "parent", (400, 300));
    let window = window_by_app_id(&mut f, "parent").unwrap();
    let popup = f.client(id).create_popup(&parent);
    let menu = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);
    let popup = f.client(id).popup(&menu);
    popup.grab(1);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);
    assert!(
        f.state().popup_grab.is_some(),
        "precondition: the menu holds a popup grab"
    );
    key_press(&mut f, KEY_Z);
    key_release(&mut f, KEY_Z);
    assert_ne!(
        keyboard_focus(&mut f),
        Some(server_surface(&window)),
        "precondition: the keyboard is on the menu"
    );

    f.remove_output(&out2);
    f.roundtrip(id);

    assert!(
        f.client(id).popup(&menu).popup_done,
        "the menu must be dismissed"
    );
    assert!(
        f.state().popup_grab.is_none(),
        "the popup grab must be released"
    );
    assert!(
        !f.state().seat.get_pointer().unwrap().is_grabbed(),
        "the pointer must not stay grabbed"
    );
    assert_eq!(
        keyboard_focus(&mut f),
        Some(server_surface(&window)),
        "the keyboard must go back to the menu's window"
    );
}
