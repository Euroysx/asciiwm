use asciiwm::canvas::{
    CanvasLoc, MIN_ZOOM_FLOOR, all_windows_bbox, is_point_visible, snap_zoom, visible_canvas_rect,
    zoom_anchor_camera, zoom_to_fit,
};
use smithay::utils::{Logical, Point, Rectangle, Size};

fn vp(w: i32, h: i32) -> Size<i32, Logical> {
    Size::from((w, h))
}

fn cam(x: f64, y: f64) -> Point<f64, Logical> {
    Point::from((x, y))
}

fn origin() -> Point<f64, Logical> {
    Point::from((0.0, 0.0))
}

#[test]
fn a_point_away_from_the_origin_is_judged_against_the_viewport() {
    let point = cam(4000.0, -1500.0);
    assert!(is_point_visible(
        point,
        cam(3000.0, -2000.0),
        vp(1920, 1080),
        1.0
    ));
    assert!(!is_point_visible(
        point,
        cam(-960.0, -540.0),
        vp(1920, 1080),
        1.0
    ));
    assert!(!is_point_visible(
        point,
        cam(3000.0, -500.0),
        vp(1920, 1080),
        1.0
    ));
}

#[test]
fn origin_visible_when_camera_centers_on_origin() {
    assert!(is_point_visible(
        origin(),
        cam(-960.0, -540.0),
        vp(1920, 1080),
        1.0
    ));
}

#[test]
fn origin_visible_at_camera_zero() {
    assert!(is_point_visible(
        origin(),
        cam(0.0, 0.0),
        vp(1920, 1080),
        1.0
    ));
}

#[test]
fn origin_not_visible_when_scrolled_far_right() {
    assert!(!is_point_visible(
        origin(),
        cam(500.0, 0.0),
        vp(1920, 1080),
        1.0
    ));
}

#[test]
fn origin_not_visible_when_scrolled_far_left() {
    assert!(!is_point_visible(
        origin(),
        cam(-2000.0, 0.0),
        vp(1920, 1080),
        1.0
    ));
}

#[test]
fn origin_not_visible_when_scrolled_far_down() {
    assert!(!is_point_visible(
        origin(),
        cam(0.0, 500.0),
        vp(1920, 1080),
        1.0
    ));
}

#[test]
fn origin_visible_at_bottom_right_edge() {
    assert!(is_point_visible(
        origin(),
        cam(-1920.0, -1080.0),
        vp(1920, 1080),
        1.0
    ));
}

#[test]
fn origin_not_visible_just_past_edge() {
    assert!(!is_point_visible(
        origin(),
        cam(-1920.1, -1080.0),
        vp(1920, 1080),
        1.0
    ));
}

#[test]
fn origin_visible_with_zoom_half_extends_visible_area() {
    assert!(is_point_visible(
        origin(),
        cam(-2000.0, 0.0),
        vp(1920, 1080),
        0.5
    ));
}

#[test]
fn origin_not_visible_at_zoom_half_when_too_far() {
    assert!(!is_point_visible(
        origin(),
        cam(-4000.0, 0.0),
        vp(1920, 1080),
        0.5
    ));
}

#[test]
fn zoom_anchor_preserves_canvas_point() {
    let anchor_canvas = Point::<f64, Logical>::from((500.0, 300.0));
    let anchor_screen = Point::<f64, Logical>::from((100.0, 50.0));
    let new_zoom = 0.5;

    let new_camera = zoom_anchor_camera(anchor_canvas, anchor_screen, new_zoom);

    let verify_x = (anchor_canvas.x - new_camera.x) * new_zoom;
    let verify_y = (anchor_canvas.y - new_camera.y) * new_zoom;
    assert!((verify_x - anchor_screen.x).abs() < 1e-10);
    assert!((verify_y - anchor_screen.y).abs() < 1e-10);
}

#[test]
fn zoom_anchor_at_origin() {
    let anchor_canvas = Point::<f64, Logical>::from((0.0, 0.0));
    let anchor_screen = Point::<f64, Logical>::from((960.0, 540.0));
    let new_zoom = 0.5;

    let new_camera = zoom_anchor_camera(anchor_canvas, anchor_screen, new_zoom);
    assert!((new_camera.x - (-1920.0)).abs() < 1e-10);
    assert!((new_camera.y - (-1080.0)).abs() < 1e-10);
}

#[test]
fn zoom_anchor_at_zoom_one() {
    let anchor_canvas = Point::<f64, Logical>::from((100.0, 200.0));
    let anchor_screen = Point::<f64, Logical>::from((50.0, 100.0));
    let camera = zoom_anchor_camera(anchor_canvas, anchor_screen, 1.0);
    assert!((camera.x - 50.0).abs() < 1e-10);
    assert!((camera.y - 100.0).abs() < 1e-10);
}

#[test]
fn snap_zoom_within_dead_zone() {
    assert_eq!(snap_zoom(0.96), 1.0);
    assert_eq!(snap_zoom(1.04), 1.0);
    assert_eq!(snap_zoom(0.951), 1.0);
    assert_eq!(snap_zoom(1.049), 1.0);
}

#[test]
fn snap_zoom_outside_dead_zone() {
    assert_eq!(snap_zoom(0.94), 0.94);
    assert_eq!(snap_zoom(1.06), 1.06);
    assert_eq!(snap_zoom(0.5), 0.5);
    assert_eq!(snap_zoom(0.05), 0.05);
}

#[test]
fn snap_zoom_exactly_at_boundary() {
    assert_eq!(snap_zoom(0.95), 0.95);
    assert_eq!(snap_zoom(1.05), 1.05);
}

#[test]
fn zoom_to_fit_single_small_window() {
    let bbox = Rectangle::<f64, Logical>::new((0.0, 0.0).into(), (200.0, 200.0).into());
    let viewport = Size::<i32, Logical>::from((1920, 1080));
    assert_eq!(zoom_to_fit(bbox, viewport, 100.0), 1.0);
}

#[test]
fn zoom_to_fit_windows_wider_than_viewport() {
    let bbox = Rectangle::<f64, Logical>::new((0.0, 0.0).into(), (4000.0, 200.0).into());
    let viewport = Size::<i32, Logical>::from((1920, 1080));
    let z = zoom_to_fit(bbox, viewport, 100.0);
    assert!((z - 1720.0 / 4000.0).abs() < 1e-10);
}

#[test]
fn zoom_to_fit_clamps_to_min_zoom() {
    let bbox = Rectangle::<f64, Logical>::new((0.0, 0.0).into(), (100000.0, 100000.0).into());
    let viewport = Size::<i32, Logical>::from((1920, 1080));
    let z = zoom_to_fit(bbox, viewport, 100.0);
    assert!(z > MIN_ZOOM_FLOOR);
    assert!(z < 0.02);
}

#[test]
fn zoom_to_fit_spread_windows() {
    let bbox = Rectangle::<f64, Logical>::new((-500.0, -500.0).into(), (3000.0, 2000.0).into());
    let viewport = Size::<i32, Logical>::from((1920, 1080));
    let z = zoom_to_fit(bbox, viewport, 100.0);
    let expected = (880.0 / 2000.0_f64).min(1720.0 / 3000.0);
    assert!((z - expected).abs() < 1e-10);
}

#[test]
fn zoom_to_fit_padding_is_viewport_px_not_canvas_px() {
    let bbox = Rectangle::<f64, Logical>::new((0.0, 0.0).into(), (4000.0, 4000.0).into());
    let viewport = Size::<i32, Logical>::from((1000, 1000));
    let z = zoom_to_fit(bbox, viewport, 100.0);
    assert!((z - 0.2).abs() < 1e-10);
    let rendered = bbox.size.w * z;
    let gutter = (viewport.w as f64 - rendered) / 2.0;
    assert!((gutter - 100.0).abs() < 1e-9);
}

#[test]
fn visible_canvas_rect_at_zoom_one() {
    let camera = Point::<f64, Logical>::from((100.0, 200.0));
    let viewport = Size::<i32, Logical>::from((1920, 1080));
    let rect = visible_canvas_rect(camera, viewport, 1.0);
    assert_eq!(rect.loc.x, 100.0);
    assert_eq!(rect.loc.y, 200.0);
    assert_eq!(rect.size.w, 1922.0);
    assert_eq!(rect.size.h, 1082.0);
}

#[test]
fn visible_canvas_rect_at_zoom_half() {
    let camera = Point::<f64, Logical>::from((0.0, 0.0));
    let viewport = Size::<i32, Logical>::from((1920, 1080));
    let rect = visible_canvas_rect(camera, viewport, 0.5);
    assert_eq!(rect.loc.x, 0.0);
    assert_eq!(rect.loc.y, 0.0);
    assert_eq!(rect.size.w, 3842.0);
    assert_eq!(rect.size.h, 2162.0);
}

#[test]
fn visible_canvas_rect_far_out_is_the_near_rect_translated() {
    let viewport = Size::<i32, Logical>::from((1920, 1080));
    let shift = 1e12;
    let near = visible_canvas_rect(cam(100.5, -200.5), viewport, 0.7);
    let far = visible_canvas_rect(cam(shift + 100.5, -shift - 200.5), viewport, 0.7);
    assert_eq!(near.loc, cam(101.0, -201.0));
    assert_eq!(far.loc, cam(shift + 101.0, -shift - 201.0));
    assert_eq!(far.size, near.size);
}

#[test]
fn all_windows_bbox_empty() {
    let result = all_windows_bbox(std::iter::empty());
    assert!(result.is_none());
}

#[test]
fn all_windows_bbox_single_window() {
    let windows = vec![(
        CanvasLoc::from((100, 200)),
        Size::<i32, Logical>::from((300, 400)),
    )];
    let bbox = all_windows_bbox(windows.into_iter()).unwrap();
    assert_eq!(bbox.loc.x, 100.0);
    assert_eq!(bbox.loc.y, 200.0);
    assert_eq!(bbox.size.w, 300.0);
    assert_eq!(bbox.size.h, 400.0);
}

#[test]
fn all_windows_bbox_multiple_windows() {
    let windows = vec![
        (
            CanvasLoc::from((-100, -200)),
            Size::<i32, Logical>::from((200, 200)),
        ),
        (
            CanvasLoc::from((500, 300)),
            Size::<i32, Logical>::from((100, 100)),
        ),
    ];
    let bbox = all_windows_bbox(windows.into_iter()).unwrap();
    assert_eq!(bbox.loc.x, -100.0);
    assert_eq!(bbox.loc.y, -200.0);
    assert_eq!(bbox.size.w, 700.0);
    assert_eq!(bbox.size.h, 600.0);
}

#[test]
fn visible_canvas_rect_above_zoom_one_starts_at_the_floored_camera() {
    let viewport = Size::<i32, Logical>::from((1920, 1080));
    let rect = visible_canvas_rect(cam(100.6, -200.4), viewport, 8.0);
    assert_eq!(rect.loc, cam(100.0, -201.0));
}
