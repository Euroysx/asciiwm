use super::client::Configure;
use super::{
    Fixture, PositionOfI32, config, is_activated, keyboard_focus, map_window, server_surface,
    window_by_app_id,
};

#[test]
fn widget_rule_does_not_take_focus() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
widget = true
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&normal)));

    map_window(&mut f, id, "widget", (200, 100));
    let widget = window_by_app_id(&mut f, "widget").unwrap();

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&normal)));
    assert!(!f.state().stage.focus_history().iter().any(|w| w == &widget));
}

#[test]
fn pinned_rule_pins_to_output_screen_space() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [320, 240]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "normal", (400, 300));
    map_window(&mut f, id, "pin", (320, 240));
    let window = window_by_app_id(&mut f, "pin").unwrap();

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&window)));
    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(site.output, "HEADLESS-1");
    assert_eq!(site.screen_pos, smithay::utils::Point::from((800, 420)));
}

#[test]
fn pinned_inventory_reports_rule_coords() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
position = [200, -150]
size = [320, 240]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "pin", (320, 240));

    let (_fullscreen, pinned) = f.state().screen_space_inventory();
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].output, "HEADLESS-1");
    assert_eq!(pinned[0].position, [200, -150]);
    assert_eq!(pinned[0].size, [320, 240]);
}

#[test]
fn pinned_rule_position_keeps_the_whole_frame_on_screen() {
    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4

[[window_rules]]
app_id = "pin"
pinned_to_screen = true
position = [0, 540]
size = [320, 240]
decoration = "server"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "pin", (312, 207));
    let window = window_by_app_id(&mut f, "pin").unwrap();

    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(site.screen_pos, smithay::utils::Point::from((804, 29)));
}

#[test]
fn pinned_inventory_reports_rule_coords_under_ssd_and_round_trips() {
    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4

[[window_rules]]
app_id = "pin-a"
pinned_to_screen = true
position = [200, -150]
size = [320, 240]
decoration = "server"

[[window_rules]]
app_id = "pin-b"
pinned_to_screen = true
position = [200, -150]
size = [320, 240]
decoration = "server"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "pin-a", (312, 207));
    let a = window_by_app_id(&mut f, "pin-a").unwrap();

    let (_fullscreen, pinned) = f.state().screen_space_inventory();
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].position, [200, -150]);
    assert_eq!(pinned[0].size, [320, 240]);

    map_window(&mut f, id, "pin-b", (312, 207));
    let b = window_by_app_id(&mut f, "pin-b").unwrap();

    let site_a = f.state().stage.pin_of(&a).cloned().unwrap();
    let site_b = f.state().stage.pin_of(&b).cloned().unwrap();
    assert_eq!(
        site_a.screen_pos, site_b.screen_pos,
        "two rules naming the same reported frame coords land on the same screen site"
    );
}

#[test]
fn pinned_rule_output_chooses_display() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
output = "HEADLESS-2"
size = [320, 240]
"#,
    ));
    let _out1 = f.add_output(1, (1920, 1080));
    let _out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();

    map_window(&mut f, id, "pin", (320, 240));
    let window = window_by_app_id(&mut f, "pin").unwrap();

    let (_fullscreen, pinned) = f.state().screen_space_inventory();
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].output, "HEADLESS-2");
    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(site.screen_pos, smithay::utils::Point::from((480, 240)));
}

#[test]
fn pinned_rule_unknown_output_falls_back_to_active() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
output = "DOES-NOT-EXIST"
size = [320, 240]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let _out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();

    map_window(&mut f, id, "pin", (320, 240));

    let (_fullscreen, pinned) = f.state().screen_space_inventory();
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].output, "HEADLESS-1");
}

#[test]
fn multiple_matching_rules_merge() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "merge*"
size = [500, 400]

[[window_rules]]
title = "target"
position = [0, 0]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id("merge-1");
    window.set_title("target");
    window.commit();
    f.roundtrip(id);

    let window = f.client(id).window(&surface);
    let configures = window.format_recent_configures();
    assert!(
        configures.contains("size: 500 × 400"),
        "size rule missing from initial configures:\n{configures}"
    );

    window.set_size(500, 400);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);

    let mapped = window_by_app_id(&mut f, "merge-1").unwrap();
    let pos = f.state().stage.position_of_i32(&mapped).unwrap();
    assert_eq!(pos, smithay::utils::Point::from((-250, -200)));
}

#[test]
fn output_rule_directs_fullscreen() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "fs"
output = "HEADLESS-2"
"#,
    ));
    f.add_output(1, (1920, 1080));
    f.add_output(2, (1280, 720));
    let id = f.add_client();

    let client_surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    let cw = f.client(id).window(&client_surface);
    cw.set_fullscreen(None);
    f.double_roundtrip(id);

    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-2")
    );
    let cw = f.client(id).window(&client_surface);
    let configures = cw.format_recent_configures();
    assert!(
        configures.contains("size: 1280 × 720") && configures.contains("Fullscreen"),
        "expected a HEADLESS-2-sized fullscreen configure, got:\n{configures}"
    );
}

#[test]
fn focus_on_open_false_maps_without_focus_or_navigation() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "nofocus"
focus_on_open = false
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&normal)));
    assert!(
        f.state().camera_target().is_some(),
        "the default map-time behavior navigates the camera"
    );
    f.state().with_output_state(|os| os.camera_target = None);

    map_window(&mut f, id, "nofocus", (200, 100));
    let nofocus = window_by_app_id(&mut f, "nofocus").unwrap();

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&normal)));
    assert!(f.state().camera_target().is_none());

    assert!(is_activated(&normal));
    assert!(!is_activated(&nofocus));

    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&nofocus, serial);
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&nofocus)));
}

#[test]
fn focus_on_open_false_as_first_window_takes_no_focus_or_activation() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "nofocus"
focus_on_open = false
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "nofocus", (200, 100));
    let nofocus = window_by_app_id(&mut f, "nofocus").unwrap();

    assert_eq!(keyboard_focus(&mut f), None);
    assert!(!is_activated(&nofocus));
}

#[test]
fn focus_on_open_true_focuses_and_navigates_like_default() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "explicit"
focus_on_open = true
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "explicit", (400, 300));
    let window = window_by_app_id(&mut f, "explicit").unwrap();

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&window)));
    assert!(f.state().camera_target().is_some());
    assert!(is_activated(&window));
}

#[test]
fn focus_on_open_false_with_pinned_to_screen_does_not_steal_focus() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "hud"
pinned_to_screen = true
focus_on_open = false
size = [320, 240]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&normal)));

    map_window(&mut f, id, "hud", (320, 240));
    let hud = window_by_app_id(&mut f, "hud").unwrap();

    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&normal)));
    assert!(f.state().stage.pin_of(&hud).is_some());
    assert!(is_activated(&normal));
    assert!(!is_activated(&hud));
}

#[test]
fn csd_corner_carve_uses_the_rules_own_radius() {
    use smithay::utils::Rectangle;
    use smithay::wayland::compositor::{RectangleKind, SurfaceAttributes, with_states};

    let mut f = Fixture::with_config(config(
        r#"
[decorations]
corner_radius = 8

[[window_rules]]
app_id = "rounded"
corner_radius = 40
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "rounded", (400, 300));
    f.client(id)
        .set_opaque_region(&surface, &[(0, 0, 400, 300)]);
    f.client(id).window(&surface).commit();
    f.roundtrip(id);

    let window = window_by_app_id(&mut f, "rounded").unwrap();
    let carved: Vec<Rectangle<i32, smithay::utils::Logical>> =
        with_states(&server_surface(&window), |states| {
            let mut guard = states.cached_state.get::<SurfaceAttributes>();
            guard
                .current()
                .opaque_region
                .as_ref()
                .expect("opaque region survives the carve")
                .rects
                .iter()
                .filter(|(kind, _)| matches!(kind, RectangleKind::Subtract))
                .map(|(_, r)| *r)
                .collect()
        });

    assert_eq!(carved.len(), 4, "expected one carved rect per corner");
    for rect in carved {
        assert_eq!(rect.size, (42, 42).into());
    }
}

#[test]
fn decoration_none_skips_the_csd_corner_carve() {
    use smithay::wayland::compositor::{SurfaceAttributes, with_states};

    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "plain"
decoration = "none"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "plain", (400, 300));
    f.client(id)
        .set_opaque_region(&surface, &[(0, 0, 400, 300)]);
    f.client(id).window(&surface).commit();
    f.roundtrip(id);

    let window = window_by_app_id(&mut f, "plain").unwrap();
    let rect_count = with_states(&server_surface(&window), |states| {
        let mut guard = states.cached_state.get::<SurfaceAttributes>();
        guard
            .current()
            .opaque_region
            .as_ref()
            .map(|r| r.rects.len())
            .unwrap_or(0)
    });

    assert_eq!(rect_count, 1);
}

#[test]
fn non_matching_rule_leaves_window_alone() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "other"
size = [640, 480]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id("plain");
    window.commit();
    f.roundtrip(id);

    let window = f.client(id).window(&surface);
    let configures = window.format_recent_configures();
    assert!(
        configures.starts_with("size: 0 × 0"),
        "unmatched window must not receive a rule size, got:\n{configures}"
    );
}

fn opaque_rect_count(
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
) -> Option<usize> {
    use smithay::wayland::compositor::{SurfaceAttributes, with_states};
    with_states(surface, |states| {
        states
            .cached_state
            .get::<SurfaceAttributes>()
            .current()
            .opaque_region
            .as_ref()
            .map(|r| r.rects.len())
    })
}

fn server_surface_in_tree(
    root: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    protocol_id: u32,
) -> smithay::reexports::wayland_server::protocol::wl_surface::WlSurface {
    use smithay::reexports::wayland_server::Resource;
    use smithay::wayland::compositor::{TraversalAction, with_surface_tree_downward};
    let found = std::cell::RefCell::new(None);
    with_surface_tree_downward(
        root,
        (),
        |_, _, _| TraversalAction::DoChildren(()),
        |surface, _, _| {
            if surface.id().protocol_id() == protocol_id {
                *found.borrow_mut() = Some(surface.clone());
            }
        },
        |_, _, _| true,
    );
    found.into_inner().expect("surface present in server tree")
}

#[test]
fn an_oversized_opaque_region_is_dropped() {
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "many", (400, 300));
    let rects: Vec<_> = (0..200).map(|i| (i, i, 4, 4)).collect();
    f.client(id).set_opaque_region(&surface, &rects);
    f.client(id).window(&surface).commit();
    f.roundtrip(id);

    let window = window_by_app_id(&mut f, "many").unwrap();
    assert_eq!(opaque_rect_count(&server_surface(&window)), None);
}

#[test]
fn a_small_opaque_region_keeps_its_corner_carve() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "rounded"
corner_radius = 12
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "rounded", (400, 300));
    f.client(id)
        .set_opaque_region(&surface, &[(0, 0, 400, 300)]);
    f.client(id).window(&surface).commit();
    f.roundtrip(id);

    let window = window_by_app_id(&mut f, "rounded").unwrap();
    assert_eq!(opaque_rect_count(&server_surface(&window)), Some(5));
}

#[test]
fn a_subsurfaces_opaque_region_is_capped_independently() {
    use wayland_client::Proxy;

    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "host", (400, 300));
    f.client(id)
        .set_opaque_region(&surface, &[(0, 0, 400, 300)]);
    let sub = f.client(id).create_subsurface(&surface, (0, 0), (120, 90));
    let sub_id = sub.id().protocol_id();
    let rects: Vec<_> = (0..200).map(|i| (i, i, 4, 4)).collect();
    f.client(id).set_opaque_region(&sub, &rects);
    sub.commit();
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);

    let window = window_by_app_id(&mut f, "host").unwrap();
    let root = server_surface(&window);
    assert_eq!(opaque_rect_count(&root), Some(5));
    assert_eq!(
        opaque_rect_count(&server_surface_in_tree(&root, sub_id)),
        None
    );
}

#[test]
fn fullscreen_rule_fullscreens_the_window_on_its_first_map() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "fs"
fullscreen = true
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "fs", (400, 300));

    let window = window_by_app_id(&mut f, "fs").unwrap();
    assert!(f.state().is_window_fullscreen(&window));
}

fn all_configures(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) -> String {
    f.client(id).window(surface).format_recent_configures()
}

fn collected_configures(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) -> Vec<Configure> {
    f.client(id)
        .window(surface)
        .recent_configures()
        .cloned()
        .collect()
}

fn is_tiled(configure: &Configure) -> bool {
    use wayland_protocols::xdg::shell::client::xdg_toplevel::State;
    [
        State::TiledLeft,
        State::TiledRight,
        State::TiledTop,
        State::TiledBottom,
    ]
    .iter()
    .all(|s| configure.states.contains(s))
}

fn has_any_tiled_state(configure: &Configure) -> bool {
    use wayland_protocols::xdg::shell::client::xdg_toplevel::State;
    configure.states.iter().any(|s| {
        matches!(
            s,
            State::TiledLeft | State::TiledRight | State::TiledTop | State::TiledBottom
        )
    })
}

fn map_window_titled_late(
    f: &mut Fixture,
    id: super::client::ClientId,
    app_id: &str,
    title: &str,
    size: (u16, u16),
) -> wayland_client::protocol::wl_surface::WlSurface {
    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id(app_id);
    window.commit();
    f.roundtrip(id);
    let window = f.client(id).window(&surface);
    window.set_title(title);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

#[test]
fn fixed_and_movable_widgets_are_told_they_are_tiled() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "fixed"
widget = true

[[window_rules]]
app_id = "movable"
widget = "movable"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let fixed = map_window(&mut f, id, "fixed", (200, 100));
    let movable = map_window(&mut f, id, "movable", (200, 100));

    let fixed_configures = collected_configures(&mut f, id, &fixed);
    let movable_configures = collected_configures(&mut f, id, &movable);
    assert!(
        is_tiled(fixed_configures.last().unwrap()),
        "{fixed_configures:?}"
    );
    assert!(
        is_tiled(movable_configures.last().unwrap()),
        "{movable_configures:?}"
    );
    assert!(
        is_tiled(fixed_configures.first().unwrap()),
        "{fixed_configures:?}"
    );
    assert!(
        is_tiled(movable_configures.first().unwrap()),
        "{movable_configures:?}"
    );
}

#[test]
fn sized_widget_ends_tiled_at_the_rule_size() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
widget = true
size = [320, 240]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "widget", (200, 100));
    super::adopt_last_configure(&mut f, id, &surface);
    f.double_roundtrip(id);

    let configures = collected_configures(&mut f, id, &surface);
    assert!(is_tiled(configures.last().unwrap()), "{configures:?}");
    for c in configures.iter().filter(|c| c.size != (0, 0)) {
        assert_eq!(c.size, (320, 240), "{configures:?}");
    }
    let widget = window_by_app_id(&mut f, "widget").unwrap();
    assert_eq!(widget.geometry().size, (320, 240).into());
}

#[test]
fn movable_widget_with_server_decoration_is_told_it_is_tiled() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
widget = "movable"
decoration = "server"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "widget", (200, 100));

    let configures = collected_configures(&mut f, id, &surface);
    assert!(is_tiled(configures.last().unwrap()), "{configures:?}");
}

#[test]
fn widget_matched_late_by_title_is_told_it_is_tiled() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
title = "ready"
widget = true
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window_titled_late(&mut f, id, "late", "ready", (200, 100));

    let configures = collected_configures(&mut f, id, &surface);
    assert!(is_tiled(configures.last().unwrap()), "{configures:?}");
}

#[test]
fn decoration_none_widgets_are_never_told_they_are_tiled() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "plain"
widget = true
decoration = "none"

[[window_rules]]
app_id = "sized"
widget = true
decoration = "none"
size = [320, 240]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let plain = map_window(&mut f, id, "plain", (200, 100));
    let sized = map_window(&mut f, id, "sized", (200, 100));
    super::adopt_last_configure(&mut f, id, &sized);
    f.double_roundtrip(id);

    let plain_configures = collected_configures(&mut f, id, &plain);
    let sized_configures = collected_configures(&mut f, id, &sized);
    assert!(!plain_configures.is_empty());
    assert!(!sized_configures.is_empty());
    assert!(
        !plain_configures.iter().any(has_any_tiled_state),
        "{plain_configures:?}"
    );
    assert!(
        !sized_configures.iter().any(has_any_tiled_state),
        "{sized_configures:?}"
    );
}

#[test]
fn ipc_resize_of_a_movable_widget_keeps_it_tiled() {
    use crate::ipc::dispatch;
    use crate::ipc::protocol::{Request, WindowSelector};

    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
widget = "movable"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "widget", (200, 100));
    let widget = window_by_app_id(&mut f, "widget").unwrap();
    let widget_id = f.state().stage.id_of(&widget).unwrap().0;
    let _ = collected_configures(&mut f, id, &surface);

    let reply = dispatch(
        Request::Resize {
            window: Some(WindowSelector::Id(widget_id)),
            to: Some((400, 200)),
        },
        f.state(),
    );
    f.double_roundtrip(id);

    assert!(reply.is_ok(), "{reply:?}");
    let configures = collected_configures(&mut f, id, &surface);
    let last = configures.last().expect("the resize configured the client");
    assert_eq!(last.size, (400, 200));
    assert!(is_tiled(last), "{configures:?}");
}

#[test]
fn decoration_none_window_is_never_told_it_is_tiled() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "bare"
decoration = "none"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "bare", (400, 300));

    let configures = all_configures(&mut f, id, &surface);
    assert!(
        !configures.contains("Tiled"),
        "an undecorated window must not be configured tiled, got:\n{configures}"
    );
}

#[test]
fn widget_rule_matched_at_the_first_sized_commit_maps_below_an_existing_window() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
title = "ready"
widget = true
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "normal", (400, 300));

    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id("widget");
    window.commit();
    f.roundtrip(id);
    let window = f.client(id).window(&surface);
    window.set_title("ready");
    window.set_size(200, 100);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);

    let normal = window_by_app_id(&mut f, "normal").unwrap();
    let widget = window_by_app_id(&mut f, "widget").unwrap();
    let z = |f: &mut Fixture, w: &smithay::desktop::Window| {
        f.state().stage.windows().position(|e| e == w).unwrap()
    };
    assert!(z(&mut f, &widget) < z(&mut f, &normal));
}

#[test]
fn size_rule_matched_at_the_first_sized_commit_restores_to_the_rule_size() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
title = "ready"
size = [640, 480]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id("late");
    window.commit();
    f.roundtrip(id);
    let window = f.client(id).window(&surface);
    window.set_title("ready");
    window.set_size(400, 300);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    let late = window_by_app_id(&mut f, "late").unwrap();
    assert_eq!(late.geometry().size, (640, 480).into(), "precondition");

    f.state().fit_window(&late);
    f.state().unfit_window(&late);

    assert_eq!(super::last_configured(&mut f, id, &surface), (640, 480));
}

#[test]
fn pinned_widget_rule_does_not_take_focus_or_activation() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "hud"
pinned_to_screen = true
widget = true
size = [320, 240]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    map_window(&mut f, id, "hud", (320, 240));
    let hud = window_by_app_id(&mut f, "hud").unwrap();

    assert!(f.state().stage.pin_of(&hud).is_some(), "precondition");
    assert_eq!(keyboard_focus(&mut f), Some(server_surface(&normal)));
    assert!(is_activated(&normal));
    assert!(!is_activated(&hud));
}
