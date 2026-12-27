use asciiwm::config::BTN_RIGHT;
use smithay::utils::{Logical, Point, Size};

use crate::state::StageWindow;

use super::input_backend::{FakeDevice, key_press, key_release, pointer_to, press, release};
use super::{
    Fixture, PositionOfI32, adopt_last_configure, assert_widget_below, config, map_window,
    window_by_app_id,
};

const KEY_LEFTALT: u32 = 56;

fn pt(x: f64, y: f64) -> Point<f64, Logical> {
    Point::from((x, y))
}

fn origin_view(f: &mut Fixture) {
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
        os.camera_target = None;
        os.zoom_target = None;
    });
}

fn alt_right_drag(f: &mut Fixture, at: Point<f64, Logical>, to: Point<f64, Logical>) {
    key_press(f, KEY_LEFTALT);
    pointer_to(f, &FakeDevice::mouse(), at);
    press(f, &FakeDevice::mouse(), BTN_RIGHT);
    pointer_to(f, &FakeDevice::mouse(), to);
}

fn let_go(f: &mut Fixture) {
    release(f, &FakeDevice::mouse(), BTN_RIGHT);
    key_release(f, KEY_LEFTALT);
}

#[test]
fn a_widget_opens_beneath_the_window_it_overlaps() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
widget = true
position = [400, -300]
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    f.state()
        .map_window(StageWindow::Client(normal.clone()), (0, 0), false);

    map_window(&mut f, id, "widget", (400, 300));
    let widget = window_by_app_id(&mut f, "widget").unwrap();

    assert_widget_below(&mut f, &widget, &normal, "after the open");
}

#[test]
fn a_hand_resized_widget_stays_beneath_the_window_it_overlaps() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "widget"
widget = "movable"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let wsurface = map_window(&mut f, id, "widget", (400, 300));
    let widget = window_by_app_id(&mut f, "widget").unwrap();
    f.state()
        .map_window(StageWindow::Client(widget.clone()), (0, 0), false);
    map_window(&mut f, id, "normal", (400, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    f.state()
        .map_window(StageWindow::Client(normal.clone()), (300, 200), false);
    origin_view(&mut f);

    alt_right_drag(&mut f, pt(350.0, 150.0), pt(450.0, 150.0));
    let_go(&mut f);
    f.double_roundtrip(id);
    adopt_last_configure(&mut f, id, &wsurface);
    assert_eq!(
        widget.geometry().size,
        Size::from((500, 300)),
        "test setup bug: the resize must settle"
    );

    assert_widget_below(&mut f, &widget, &normal, "after the resize settled");
}

#[test]
fn a_snapped_widget_group_resize_keeps_both_widgets_beneath_the_window() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "dock"
widget = "movable"

[[window_rules]]
app_id = "panel"
widget = "movable"
"#,
    ));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "dock", (300, 300));
    let dock = window_by_app_id(&mut f, "dock").unwrap();
    map_window(&mut f, id, "panel", (300, 300));
    let panel = window_by_app_id(&mut f, "panel").unwrap();
    let gap = f.state().config.snap_gap as i32;
    f.state()
        .map_window(StageWindow::Client(dock.clone()), (0, 0), false);
    f.state()
        .map_window(StageWindow::Client(panel.clone()), (300 + gap, 0), false);
    map_window(&mut f, id, "normal", (600, 300));
    let normal = window_by_app_id(&mut f, "normal").unwrap();
    f.state()
        .map_window(StageWindow::Client(normal.clone()), (200, 200), false);
    origin_view(&mut f);

    alt_right_drag(&mut f, pt(250.0, 150.0), pt(350.0, 150.0));
    assert_eq!(
        f.state().stage.position_of_i32(&panel),
        Some(Point::from((400 + gap, 0))),
        "test setup bug: the resize must push the snapped widget along"
    );

    assert_widget_below(&mut f, &dock, &normal, "the resized widget");
    assert_widget_below(&mut f, &panel, &normal, "the widget it pushed");
    let_go(&mut f);
}
