use smithay::desktop::Window;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Size};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::decorations::DecorationHit;
use crate::input::DecoTarget;
use crate::ipc::dispatch;
use crate::ipc::protocol::{Reply, Request, Response, WindowSelector};
use crate::state::{NavZoom, StageWindow};
use asciiwm::config::{Action, BTN_LEFT};
use asciiwm::window_ext::WindowExt;

use super::input_backend::{
    FakeDevice, key_press, key_release, pointer_to, press, release, touch_down, touch_motion,
    touch_up,
};
use super::{
    Fixture, PositionOfI32, adopt_last_configure, assert_widget_below, canvas_loc, config,
    end_grab, is_activated, map_window, motion, settle, window_by_app_id,
};

const KEY_LEFTALT: u32 = 56;

fn mv(f: &mut Fixture, window: Option<WindowSelector>, to: Option<(i64, i64)>) -> Reply {
    dispatch(Request::Move { window, to }, f.state())
}

fn resize(f: &mut Fixture, window: Option<WindowSelector>, to: Option<(i32, i32)>) -> Reply {
    dispatch(Request::Resize { window, to }, f.state())
}

fn origin_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });
}

#[test]
fn window_inventory_reports_the_visual_frame() {
    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4

[[window_rules]]
app_id = "term"
decoration = "server"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    f.state().map_window(window.clone(), (100, 200), false);

    let inv = f.state().window_inventory();
    let w = inv.iter().find(|w| w.app_id == "term").unwrap();
    assert_eq!(
        w.size,
        [408, 333],
        "size must be content plus bar and border"
    );
    assert_eq!(
        w.position,
        [300, -337],
        "position must be the frame's center, half a bar above the content's"
    );
}

#[test]
fn msg_move_read_then_write_is_a_no_op_under_ssd() {
    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4

[[window_rules]]
app_id = "term"
decoration = "server"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    f.state().map_window(window.clone(), (100, 200), false);
    let before = f.state().stage.position_of_i32(&window);

    assert_eq!(
        mv(&mut f, None, None),
        Ok(Response::Position { x: 300, y: -337 })
    );

    assert_eq!(
        mv(&mut f, None, Some((300, -337))),
        Ok(Response::Position { x: 300, y: -337 })
    );
    assert_eq!(
        f.state().stage.position_of_i32(&window),
        before,
        "writing back exactly what was read must not move the window"
    );
}

#[test]
fn msg_move_and_navigate_to_window_agree_on_the_frame_center() {
    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4
title_bar_height = 24

[[window_rules]]
app_id = "term"
decoration = "server"
"#,
    ));
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    f.state().map_window(window.clone(), (100, 200), false);

    let Ok(Response::Position { x, y }) = mv(&mut f, None, None) else {
        panic!("expected a position reply");
    };
    let reported_center: Point<f64, Logical> = Point::from((x as f64, -y as f64));

    f.state().navigate_to_window(&window, NavZoom::Reset);
    settle(&mut f);
    let landed = f.state().viewport_center_canvas();

    assert!(
        (landed.x - reported_center.x).abs() < 1e-6 && (landed.y - reported_center.y).abs() < 1e-6,
        "navigate_to_window landed on {landed:?}, msg move reported {reported_center:?}"
    );
}

#[test]
fn fullscreen_window_reads_report_no_chrome() {
    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4

[[window_rules]]
app_id = "term"
decoration = "server"
"#,
    ));
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    assert_eq!(
        window.geometry().size,
        Size::from((1920, 1080)),
        "precondition: the client committed the fullscreen viewport"
    );

    assert_eq!(
        resize(&mut f, None, None),
        Ok(Response::Size {
            width: 1920,
            height: 1080
        }),
        "a fullscreen window wears no chrome — the read must not inflate the viewport size"
    );
    assert_eq!(
        mv(&mut f, None, None),
        Ok(Response::Position { x: 960, y: -540 }),
        "nor shift the reported center by half a bar"
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn a_window_screenshot_frames_its_chrome_unless_it_is_fullscreen() {
    use crate::ipc::protocol::ScreenshotTarget;
    use asciiwm::canvas::CanvasRect;

    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4
shadow = true
title_bar_height = 25

[[window_rules]]
app_id = "term"
decoration = "server"
"#,
    ));
    f.skip_baseline_check();
    let output = f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    let surface = map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let target = ScreenshotTarget::Window { window: None };

    let loc = f.state().stage.position_of_i32(&window).unwrap();
    let reach = 4 + asciiwm::config::DecorationConfig::SHADOW_RADIUS.ceil() as i32;
    let (region, _) = crate::ipc::resolve_screenshot_region(&target, f.state()).unwrap();
    assert_eq!(
        region,
        CanvasRect::new(
            (loc.x - reach, loc.y - 25 - reach).into(),
            (400 + 2 * reach, 300 + 25 + 2 * reach).into()
        )
    );

    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.double_roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    let loc = f.state().stage.position_of_i32(&window).unwrap();
    let (region, _) = crate::ipc::resolve_screenshot_region(&target, f.state()).unwrap();
    assert_eq!(
        region,
        CanvasRect::new((loc.x, loc.y).into(), (1920, 1080).into())
    );

    f.state().exit_fullscreen_on(&output);
}

#[test]
fn canvas_layer_inventory_reports_the_border_inflated_frame() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
position = [0, 0]
border_width = 6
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

    let (_layers, canvas_layers) = f.state().layer_inventory();
    assert_eq!(canvas_layers.len(), 1);
    assert_eq!(
        canvas_layers[0].position,
        [0, 0],
        "a border is symmetric and cancels out of the center"
    );
    assert_eq!(
        canvas_layers[0].size,
        [212, 162],
        "the border adds 2×6 to each axis: 200+12, 150+12"
    );
}

#[test]
fn canvas_layer_configure_echoes_a_requested_size() {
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
    let surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((320, 240)),
        ..Default::default()
    });
    layer.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&surface);
    assert_eq!(
        layer
            .recent_configures()
            .map(|c| c.size)
            .collect::<Vec<_>>(),
        vec![(320, 240)],
    );
}

#[test]
fn canvas_layer_configure_fills_an_anchored_axis_and_reconfigures_on_change() {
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
    let surface = layer.surface.clone();
    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((0, 240)),
        anchor: Some(zwlr_layer_surface_v1::Anchor::Left | zwlr_layer_surface_v1::Anchor::Right),
        ..Default::default()
    });
    layer.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&surface);
    assert_eq!(
        layer
            .recent_configures()
            .map(|c| c.size)
            .collect::<Vec<_>>(),
        vec![(1920, 240)],
        "width fills from the output; the requested height is echoed"
    );

    layer.set_configure_props(super::client::LayerConfigureProps {
        size: Some((0, 300)),
        anchor: Some(zwlr_layer_surface_v1::Anchor::Left | zwlr_layer_surface_v1::Anchor::Right),
        ..Default::default()
    });
    layer.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&surface);
    assert_eq!(
        layer
            .recent_configures()
            .map(|c| c.size)
            .collect::<Vec<_>>(),
        vec![(1920, 300)],
        "a changed request gets a second configure"
    );
    assert_eq!(
        layer.configures_received.len(),
        2,
        "exactly two configures total"
    );
}

fn stand_in_element(f: &mut Fixture, sid: crate::state::SuspendedId) -> StageWindow {
    StageWindow::Suspended(f.state().find_suspended(sid).expect("stand-in"))
}

#[test]
fn move_to_bookmark_and_msg_move_agree_for_a_client_window() {
    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4

[[window_rules]]
app_id = "term"
decoration = "server"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "term", (400, 300));
    let window = window_by_app_id(&mut f, "term").unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);

    f.state()
        .bookmarks
        .insert("spot".to_string(), [1000.0, -500.0]);
    f.state()
        .execute_action(&Action::MoveToBookmark("spot".to_string()));

    assert_eq!(
        mv(&mut f, None, None),
        Ok(Response::Position { x: 1000, y: -500 }),
        "msg move reads back exactly where move-to-bookmark put the window"
    );
}

#[test]
fn move_to_bookmark_and_msg_move_agree_for_a_stand_in() {
    let mut f = Fixture::with_config(config("[decorations]\nborder_width = 4\n"));
    f.add_output(1, (1920, 1080));
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
    let serial = SERIAL_COUNTER.next_serial();
    f.state().set_suspended_focus(sid, serial);

    f.state()
        .bookmarks
        .insert("spot".to_string(), [1000.0, -500.0]);
    f.state()
        .execute_action(&Action::MoveToBookmark("spot".to_string()));

    let element = stand_in_element(&mut f, sid);
    let window_id = f.state().stage.id_of(&element).unwrap().0;
    assert_eq!(
        mv(&mut f, Some(WindowSelector::Id(window_id)), None),
        Ok(Response::Position { x: 1000, y: -500 }),
        "msg move reads back exactly where move-to-bookmark put the stand-in"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn an_immovable_widget_is_moved_by_ipc_but_not_by_hand() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
widget = true
position = [550, -225]

[[window_rules]]
app_id = "normal"
"#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();

    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    f.state()
        .map_window(StageWindow::Client(normal.clone()), (500, 250), false);

    map_window(&mut f, id, "widget", (200, 100));
    let widget = window_by_app_id(&mut f, "widget").unwrap();
    assert_widget_below(&mut f, &widget, &normal, "before the move");

    let widget_id = f.state().stage.id_of(&widget).unwrap().0;
    let placed = f.state().stage.position_of_i32(&widget).unwrap();

    let clear = Point::from((placed.x as f64 + 10.0, placed.y as f64 + 10.0));
    assert!(
        f.state().draggable_element_under(clear).is_none(),
        "draggable_element_under declines widgets"
    );
    assert!(
        !f.state().try_start_gesture_move(clear, false),
        "gesture move declines widgets"
    );

    assert_eq!(
        mv(
            &mut f,
            Some(WindowSelector::Id(widget_id)),
            Some((500, -250))
        ),
        Ok(Response::Position { x: 500, y: -250 })
    );

    assert_eq!(
        mv(&mut f, Some(WindowSelector::Id(widget_id)), None),
        Ok(Response::Position { x: 500, y: -250 })
    );

    assert_eq!(
        f.state().stage.position_of_i32(&widget),
        Some(Point::from((400, 200))),
        "the move landed the widget on the requested point"
    );
    assert_widget_below(&mut f, &widget, &normal, "after the move");

    let resized = resize(
        &mut f,
        Some(WindowSelector::Id(widget_id)),
        Some((400, 200)),
    );
    assert!(
        resized.is_err(),
        "an immovable widget refuses `msg resize`: {resized:?}"
    );
    assert!(
        resize(&mut f, Some(WindowSelector::Id(widget_id)), None).is_ok(),
        "`msg resize` still reads its size"
    );
}

#[test]
fn a_movable_widget_takes_geometry_back_but_keeps_its_class() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
widget = "movable"
position = [400, -250]

[[window_rules]]
app_id = "normal"
"#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();

    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    f.state()
        .map_window(StageWindow::Client(normal.clone()), (400, 250), false);

    let wsurface = map_window(&mut f, id, "widget", (200, 100));
    let widget = window_by_app_id(&mut f, "widget").unwrap();
    let widget_element = StageWindow::Client(widget.clone());
    let widget_id = f.state().stage.id_of(&widget).unwrap().0;

    assert!(widget.is_widget(), "the widget flag is untouched");
    assert!(
        !f.state().stage.focus_history().iter().any(|w| w == &widget),
        "a movable widget stays out of the focus chain"
    );

    assert_eq!(
        resize(
            &mut f,
            Some(WindowSelector::Id(widget_id)),
            Some((400, 200))
        ),
        Ok(Response::Size {
            width: 400,
            height: 200
        }),
        "a movable widget has a canvas size to set"
    );
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &wsurface);
    assert_widget_below(&mut f, &widget, &normal, "after `msg resize`");
    assert_eq!(
        mv(
            &mut f,
            Some(WindowSelector::Id(widget_id)),
            Some((500, -250))
        ),
        Ok(Response::Position { x: 500, y: -250 }),
        "a movable widget has a canvas position to set"
    );
    assert_eq!(
        mv(&mut f, Some(WindowSelector::Id(widget_id)), None),
        Ok(Response::Position { x: 500, y: -250 }),
        "and reads back the point it was given"
    );
    assert_widget_below(&mut f, &widget, &normal, "after `msg move`");

    let loc = f.state().stage.position_of_i32(&widget_element).unwrap();
    let clear = Point::from((loc.x as f64 + 10.0, loc.y as f64 + 10.0));
    assert_eq!(
        f.state().draggable_element_under(clear),
        Some(widget_element.clone()),
        "draggable_element_under offers the movable widget"
    );
    assert!(
        f.state().try_start_gesture_move(clear, false),
        "gesture move accepts it"
    );
    motion(&mut f, clear + Point::from((20.0, 10.0)));
    end_grab(&mut f);
    assert_eq!(
        f.state().stage.position_of_i32(&widget_element),
        Some(loc + Point::from((20, 10))),
        "the drag moved the widget"
    );
    assert_widget_below(&mut f, &widget, &normal, "after the drag");
}

fn right_band(f: &mut Fixture, w: &Window) -> Point<f64, Logical> {
    let loc = f.state().stage.position_of_i32(w).unwrap();
    let size = w.geometry().size;
    Point::from((
        loc.x as f64 + size.w as f64 + 4.0,
        loc.y as f64 + size.h as f64 / 2.0,
    ))
}

#[test]
fn a_movable_widget_answers_to_its_resize_margin() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "movable"
widget = "movable"

[[window_rules]]
app_id = "nailed"
widget = true
"#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();

    map_window(&mut f, id, "movable", (200, 100));
    let movable = window_by_app_id(&mut f, "movable").unwrap();
    map_window(&mut f, id, "nailed", (200, 100));
    let nailed = window_by_app_id(&mut f, "nailed").unwrap();
    f.state()
        .map_window(StageWindow::Client(movable.clone()), (0, 0), false);
    f.state()
        .map_window(StageWindow::Client(nailed.clone()), (1000, 0), false);

    let movable_band = right_band(&mut f, &movable);
    let nailed_band = right_band(&mut f, &nailed);

    assert!(
        matches!(
            f.state().decoration_under(movable_band),
            Some((DecoTarget::Client(w), DecorationHit::ResizeBorder(_))) if w == movable
        ),
        "the band outside a movable widget is chrome the pointer can drag"
    );
    assert!(
        !matches!(
            f.state().decoration_under(nailed_band),
            Some((DecoTarget::Client(w), DecorationHit::ResizeBorder(_))) if w == nailed
        ),
        "the same band outside an immovable widget stays inert"
    );
}

#[test]
fn a_finger_drags_a_movable_widgets_title_bar_and_not_an_immovable_ones() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "movable"
widget = "movable"
decoration = "server"

[[window_rules]]
app_id = "nailed"
widget = true
decoration = "server"
"#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();

    map_window(&mut f, id, "movable", (200, 100));
    let movable = window_by_app_id(&mut f, "movable").unwrap();
    map_window(&mut f, id, "nailed", (200, 100));
    let nailed = window_by_app_id(&mut f, "nailed").unwrap();
    let movable_at = Point::from((300, 400));
    let nailed_at = Point::from((1200, 400));
    f.state().map_window(
        StageWindow::Client(movable.clone()),
        canvas_loc(movable_at),
        false,
    );
    f.state().map_window(
        StageWindow::Client(nailed.clone()),
        canvas_loc(nailed_at),
        false,
    );

    let title_bar = |f: &mut Fixture, w: &Window| {
        let loc = f.state().stage.position_of_i32(w).unwrap();
        Point::from((loc.x as f64 + 40.0, loc.y as f64 - 6.0))
    };
    let movable_bar = title_bar(&mut f, &movable);
    let nailed_bar = title_bar(&mut f, &nailed);
    assert!(
        matches!(
            f.state().decoration_under(movable_bar),
            Some((DecoTarget::Client(w), DecorationHit::TitleBar)) if w == movable
        ),
        "setup: the probe sits on the widget's own title bar"
    );

    for start in [movable_bar, nailed_bar] {
        touch_down(&mut f, start, 0);
        touch_motion(&mut f, Point::from((start.x + 120.0, start.y + 60.0)), 0);
        touch_up(&mut f, 0);
        f.double_roundtrip(id);
    }

    assert_ne!(
        f.state().stage.position_of_i32(&movable),
        Some(movable_at),
        "a movable widget follows the finger"
    );
    assert_eq!(
        f.state().stage.position_of_i32(&nailed),
        Some(nailed_at),
        "an immovable widget stays where its rule put it"
    );
}

#[test]
fn dragging_a_movable_widget_leaves_the_activated_hint_where_it_was() {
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

    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    map_window(&mut f, id, "widget", (200, 100));
    let widget = window_by_app_id(&mut f, "widget").unwrap();
    let widget_at = Point::from((1000, 400));
    f.state()
        .map_window(StageWindow::Client(normal.clone()), (100, 400), false);
    f.state().map_window(
        StageWindow::Client(widget.clone()),
        canvas_loc(widget_at),
        false,
    );
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom_target = None;
    });
    assert!(
        is_activated(&normal) && !is_activated(&widget),
        "setup: the normal window holds the hint"
    );

    let mouse = FakeDevice::mouse();
    key_press(&mut f, KEY_LEFTALT);
    pointer_to(&mut f, &mouse, Point::from((1100.0, 450.0)));
    press(&mut f, &mouse, BTN_LEFT);
    pointer_to(&mut f, &mouse, Point::from((1200.0, 500.0)));
    release(&mut f, &mouse, BTN_LEFT);
    key_release(&mut f, KEY_LEFTALT);
    let dragged = f.state().stage.position_of_i32(&widget).unwrap();
    assert_ne!(dragged, widget_at, "setup: alt+left dragged the widget");
    assert!(
        !is_activated(&widget),
        "the alt+left drag left the widget unactivated"
    );
    assert!(
        is_activated(&normal),
        "the alt+left drag left the hint on the normal window"
    );

    let bar = Point::from((dragged.x as f64 + 40.0, dragged.y as f64 - 6.0));
    touch_down(&mut f, bar, 0);
    touch_motion(&mut f, Point::from((bar.x + 120.0, bar.y + 60.0)), 0);
    touch_up(&mut f, 0);
    assert_ne!(
        f.state().stage.position_of_i32(&widget),
        Some(dragged),
        "setup: the finger dragged the widget's title bar"
    );
    assert!(
        !is_activated(&widget),
        "the title-bar drag left the widget unactivated"
    );
    assert!(
        is_activated(&normal),
        "the title-bar drag left the hint on the normal window"
    );
}
