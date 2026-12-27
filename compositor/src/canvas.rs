use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::ops::{Add, AddAssign, Sub, SubAssign};
use std::time::{Duration, Instant};

use smithay::utils::{Logical, Point, Rectangle, Size};

use crate::config::Direction;
use crate::layout::snap::SnapRect;

pub const MIN_ZOOM_FLOOR: f64 = 0.001;

pub const ZOOM_OUT_BEYOND_FIT: f64 = 0.5;
pub const NATIVE_ZOOM: f64 = 1.0;
pub const ZOOM_MAX_LIMIT: f64 = 8.0;
pub const ZOOM_SNAP_BAND: f64 = 0.05;

#[derive(Debug, Clone, Copy)]
pub struct ScreenPos(pub Point<f64, Logical>);

#[derive(Debug, Clone, Copy)]
pub struct CanvasPos(pub Point<f64, Logical>);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanvasLoc {
    x: f64,
    y: f64,
}

impl CanvasLoc {
    fn new(x: f64, y: f64) -> Self {
        fn sanitise(v: f64) -> f64 {
            if v.is_nan() {
                0.0
            } else if v == f64::INFINITY {
                f64::MAX
            } else if v == f64::NEG_INFINITY {
                -f64::MAX
            } else {
                v + 0.0
            }
        }
        Self {
            x: sanitise(x),
            y: sanitise(y),
        }
    }

    pub fn x(self) -> f64 {
        self.x
    }

    pub fn y(self) -> f64 {
        self.y
    }

    pub fn rounded(p: Point<f64, Logical>) -> Self {
        Self::new(p.x.round(), p.y.round())
    }

    pub fn truncated(p: Point<f64, Logical>) -> Self {
        Self::new(p.x.trunc(), p.y.trunc())
    }

    pub fn to_f64(self) -> Point<f64, Logical> {
        Point::from((self.x, self.y))
    }

    pub fn moved_by(self, delta: Point<f64, Logical>) -> Self {
        if !delta.x.is_finite() || !delta.y.is_finite() {
            return self;
        }
        Self::rounded(self.to_f64() + delta)
    }
}

impl From<(i32, i32)> for CanvasLoc {
    fn from((x, y): (i32, i32)) -> Self {
        Self::new(x as f64, y as f64)
    }
}

impl Add<Point<i32, Logical>> for CanvasLoc {
    type Output = CanvasLoc;
    fn add(self, rhs: Point<i32, Logical>) -> CanvasLoc {
        Self::new(self.x + rhs.x as f64, self.y + rhs.y as f64)
    }
}

impl Sub<Point<i32, Logical>> for CanvasLoc {
    type Output = CanvasLoc;
    fn sub(self, rhs: Point<i32, Logical>) -> CanvasLoc {
        Self::new(self.x - rhs.x as f64, self.y - rhs.y as f64)
    }
}

impl AddAssign<Point<i32, Logical>> for CanvasLoc {
    fn add_assign(&mut self, rhs: Point<i32, Logical>) {
        *self = *self + rhs;
    }
}

impl SubAssign<Point<i32, Logical>> for CanvasLoc {
    fn sub_assign(&mut self, rhs: Point<i32, Logical>) {
        *self = *self - rhs;
    }
}

impl Sub<CanvasLoc> for CanvasLoc {
    type Output = Point<f64, Logical>;
    fn sub(self, rhs: CanvasLoc) -> Point<f64, Logical> {
        Point::from((self.x - rhs.x, self.y - rhs.y))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasRect {
    pub loc: CanvasLoc,
    pub size: Size<i32, Logical>,
}

impl CanvasRect {
    pub fn new(loc: CanvasLoc, size: Size<i32, Logical>) -> Self {
        Self { loc, size }
    }

    pub fn to_f64(self) -> Rectangle<f64, Logical> {
        Rectangle::new(self.loc.to_f64(), self.size.to_f64())
    }
}

pub const REL_I32_BOUND: f64 = (i32::MAX - (1 << 24)) as f64;

pub fn rel_i32(v: f64) -> i32 {
    v.clamp(-REL_I32_BOUND, REL_I32_BOUND) as i32
}

pub fn is_finite_point(p: Point<f64, Logical>) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

pub fn grid_step(v: f64) -> f64 {
    if !v.is_finite() {
        return f64::INFINITY;
    }
    let a = v.abs();
    a.next_up() - a
}

#[inline]
pub fn screen_to_canvas(screen: ScreenPos, camera: Point<f64, Logical>, zoom: f64) -> CanvasPos {
    CanvasPos(Point::from((
        screen.0.x / zoom + camera.x,
        screen.0.y / zoom + camera.y,
    )))
}

#[inline]
pub fn canvas_to_screen(canvas: CanvasPos, camera: Point<f64, Logical>, zoom: f64) -> ScreenPos {
    ScreenPos(Point::from((
        (canvas.0.x - camera.x) * zoom,
        (canvas.0.y - camera.y) * zoom,
    )))
}

#[inline]
pub fn clamp_to_output(pos: ScreenPos, size: Size<i32, Logical>) -> ScreenPos {
    ScreenPos(Point::from((
        pos.0.x.clamp(0.0, size.w as f64 - 1.0),
        pos.0.y.clamp(0.0, size.h as f64 - 1.0),
    )))
}

#[inline]
pub fn screen_space_focus_loc(
    origin: ScreenPos,
    canvas: CanvasPos,
    screen: ScreenPos,
) -> Point<f64, Logical> {
    origin.0 + (canvas.0 - screen.0)
}

#[inline]
pub fn screen_space_origin(
    focus_loc: Point<f64, Logical>,
    canvas: CanvasPos,
    screen: ScreenPos,
) -> ScreenPos {
    ScreenPos(focus_loc - (canvas.0 - screen.0))
}

pub const CAMERA_LIMIT: f64 = 9e15;

pub const POSITION_LIMIT: i64 = 9_007_000_000_000_000;

fn top_left_to_rule(x: i64, y: i64, size: Size<i32, Logical>) -> (i64, i64) {
    (
        x.saturating_add(i64::from(size.w / 2)),
        y.saturating_add(i64::from(size.h / 2)).saturating_neg(),
    )
}

fn rule_to_top_left(x: i64, y: i64, size: Size<i32, Logical>) -> (i64, i64) {
    (
        x.saturating_sub(i64::from(size.w / 2)),
        y.saturating_neg().saturating_sub(i64::from(size.h / 2)),
    )
}

#[inline]
pub fn internal_to_rule(loc: CanvasLoc, size: Size<i32, Logical>) -> (i64, i64) {
    top_left_to_rule(loc.x() as i64, loc.y() as i64, size)
}

#[inline]
pub fn rule_to_internal(x: i64, y: i64, size: Size<i32, Logical>) -> CanvasLoc {
    let (left, top) = rule_to_top_left(x, y, size);
    CanvasLoc::new(left as f64, top as f64)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chrome {
    pub bar: i32,
    pub border: i32,
}

impl Chrome {
    pub const NONE: Chrome = Chrome { bar: 0, border: 0 };

    #[inline]
    pub fn frame_size(self, size: Size<i32, Logical>) -> Size<i32, Logical> {
        Size::from((
            size.w + 2 * self.border,
            size.h + self.bar + 2 * self.border,
        ))
    }

    #[inline]
    pub fn content_size(self, frame: Size<i32, Logical>) -> Size<i32, Logical> {
        Size::from((
            (frame.w - 2 * self.border).max(1),
            (frame.h - self.bar - 2 * self.border).max(1),
        ))
    }

    #[inline]
    pub fn frame_loc<P: Sub<Point<i32, Logical>, Output = P>>(self, loc: P) -> P {
        loc - self.frame_offset()
    }

    #[inline]
    pub fn content_loc<P: Add<Point<i32, Logical>, Output = P>>(self, frame_loc: P) -> P {
        frame_loc + self.frame_offset()
    }

    fn frame_offset(self) -> Point<i32, Logical> {
        Point::from((self.border, self.bar + self.border))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    None,
    Exact,
    Overhang,
}

pub fn coverage(
    frame: Rectangle<f64, Logical>,
    usable: Rectangle<i32, Logical>,
    noise: f64,
) -> Coverage {
    const FLOOR: f64 = 1e-6;
    let noise = FLOOR.max(noise);
    let usable = usable.to_f64();
    let shortfall = [
        frame.loc.x - usable.loc.x,
        frame.loc.y - usable.loc.y,
        (usable.loc.x + usable.size.w) - (frame.loc.x + frame.size.w),
        (usable.loc.y + usable.size.h) - (frame.loc.y + frame.size.h),
    ];
    if !shortfall.iter().all(|d| *d <= noise) {
        return Coverage::None;
    }
    if shortfall.iter().any(|d| *d < -noise) {
        return Coverage::Overhang;
    }
    Coverage::Exact
}

#[inline]
pub fn content_to_rule(loc: CanvasLoc, size: Size<i32, Logical>, chrome: Chrome) -> (i64, i64) {
    internal_to_rule(chrome.frame_loc(loc), chrome.frame_size(size))
}

#[inline]
pub fn rule_to_content(x: i64, y: i64, size: Size<i32, Logical>, chrome: Chrome) -> CanvasLoc {
    chrome.content_loc(rule_to_internal(x, y, chrome.frame_size(size)))
}

pub fn inward(lo: f64, hi: f64, cur: f64, want: f64) -> f64 {
    let hi = hi.max(lo);
    want.clamp(lo.min(cur), hi.max(cur))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasBounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl CanvasBounds {
    pub fn fixed(w: f64, h: f64) -> Self {
        let left = -(w / 2.0).floor();
        let top = -(h / 2.0).floor();
        Self {
            left,
            top,
            right: left + w,
            bottom: top + h,
        }
    }

    pub fn whole_pixel_rect(point: Point<f64, Logical>) -> Rectangle<f64, Logical> {
        let (left, top) = (point.x.floor(), point.y.floor());
        Rectangle::new(
            (left, top).into(),
            (point.x.ceil() - left, point.y.ceil() - top).into(),
        )
    }

    pub fn around(
        frames: impl IntoIterator<Item = Rectangle<f64, Logical>>,
        min: Size<f64, Logical>,
        home: Point<f64, Logical>,
    ) -> Self {
        let union = frames
            .into_iter()
            .map(|r| Self {
                left: r.loc.x,
                top: r.loc.y,
                right: r.loc.x + r.size.w,
                bottom: r.loc.y + r.size.h,
            })
            .reduce(Self::union)
            .unwrap_or(Self {
                left: home.x,
                top: home.y,
                right: home.x,
                bottom: home.y,
            });
        let grow = |lo: f64, hi: f64, min: f64| {
            let short = min - (hi - lo);
            if short > 0.0 {
                let before = (short / 2.0).floor();
                (lo - before, hi + short - before)
            } else {
                (lo, hi)
            }
        };
        let (left, right) = grow(union.left, union.right, min.w);
        let (top, bottom) = grow(union.top, union.bottom, min.h);
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    pub fn contains(self, p: Point<f64, Logical>) -> bool {
        (self.left..=self.right).contains(&p.x) && (self.top..=self.bottom).contains(&p.y)
    }

    pub fn nearest_inside(self, p: Point<f64, Logical>) -> Point<f64, Logical> {
        Point::from((
            p.x.clamp(self.left, self.right),
            p.y.clamp(self.top, self.bottom),
        ))
    }

    pub fn inward_frame(
        self,
        cur: Point<f64, Logical>,
        want: Point<f64, Logical>,
        size: Size<f64, Logical>,
    ) -> Point<f64, Logical> {
        Point::from((
            inward(self.left, self.right - size.w, cur.x, want.x),
            inward(self.top, self.bottom - size.h, cur.y, want.y),
        ))
    }

    pub fn to_rule(self) -> ([i64; 2], [i64; 2]) {
        let (left, top) = (self.left as i64, self.top as i64);
        let (w, h) = (
            (self.right - self.left) as i64,
            (self.bottom - self.top) as i64,
        );
        (
            [
                left.saturating_add(w / 2),
                top.saturating_add(h / 2).saturating_neg(),
            ],
            [w, h],
        )
    }
}

fn saturate_i32(v: i64) -> i32 {
    v.clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

#[inline]
pub fn rule_to_screen_top_left(
    x: i64,
    y: i64,
    size: Size<i32, Logical>,
    output_size: Size<i32, Logical>,
) -> Point<i32, Logical> {
    let (left, top) = rule_to_top_left(x, y, size);
    let left = left.saturating_add(i64::from(output_size.w / 2));
    let top = top.saturating_add(i64::from(output_size.h / 2));
    Point::from((rel_i32(left as f64), rel_i32(top as f64)))
}

#[inline]
pub fn screen_top_left_to_rule(
    screen_pos: Point<i32, Logical>,
    size: Size<i32, Logical>,
    output_size: Size<i32, Logical>,
) -> (i32, i32) {
    let (x, y) = top_left_to_rule(
        i64::from(screen_pos.x) - i64::from(output_size.w / 2),
        i64::from(screen_pos.y) - i64::from(output_size.h / 2),
        size,
    );
    (saturate_i32(x), saturate_i32(y))
}

#[inline]
pub fn viewport_center(
    camera: Point<f64, Logical>,
    zoom: f64,
    viewport: Size<i32, Logical>,
) -> (f64, f64) {
    (
        camera.x + viewport.w as f64 / (2.0 * zoom),
        -(camera.y + viewport.h as f64 / (2.0 * zoom)),
    )
}

#[inline]
pub fn camera_for_center(
    x: f64,
    y: f64,
    zoom: f64,
    viewport: Size<i32, Logical>,
) -> Point<f64, Logical> {
    Point::from((
        x - viewport.w as f64 / (2.0 * zoom),
        -y - viewport.h as f64 / (2.0 * zoom),
    ))
}

pub fn visible_fraction(
    rect_loc: CanvasLoc,
    rect_size: Size<i32, Logical>,
    camera: Point<f64, Logical>,
    viewport_size: Size<i32, Logical>,
    zoom: f64,
) -> f64 {
    let area = rect_size.w as f64 * rect_size.h as f64;
    if area <= 0.0 {
        return 0.0;
    }

    let vw = viewport_size.w as f64 / zoom;
    let vh = viewport_size.h as f64 / zoom;

    let ix_min = rect_loc.x().max(camera.x);
    let ix_max = (rect_loc.x() + rect_size.w as f64).min(camera.x + vw);
    let iy_min = rect_loc.y().max(camera.y);
    let iy_max = (rect_loc.y() + rect_size.h as f64).min(camera.y + vh);

    let iw = (ix_max - ix_min).max(0.0);
    let ih = (iy_max - iy_min).max(0.0);

    (iw * ih) / area
}

pub fn is_point_visible(
    point: Point<f64, Logical>,
    camera: Point<f64, Logical>,
    viewport_size: Size<i32, Logical>,
    zoom: f64,
) -> bool {
    let visible_w = viewport_size.w as f64 / zoom;
    let visible_h = viewport_size.h as f64 / zoom;
    camera.x <= point.x
        && point.x <= camera.x + visible_w
        && camera.y <= point.y
        && point.y <= camera.y + visible_h
}

const ACTIVE_BOOKMARK_HYSTERESIS: f64 = 0.9;

pub fn active_bookmark(
    bookmarks: &BTreeMap<String, [f64; 2]>,
    camera: Point<f64, Logical>,
    viewport_size: Size<i32, Logical>,
    zoom: f64,
    usable_center: Point<f64, Logical>,
    incumbent: Option<&str>,
) -> Option<String> {
    let target = Point::<f64, Logical>::from((
        camera.x + usable_center.x / zoom,
        camera.y + usable_center.y / zoom,
    ));

    let mut best: Option<(&str, f64)> = None;
    let mut incumbent_dist: Option<f64> = None;
    for (name, &[x, y]) in bookmarks {
        let point = Point::from((x, -y));
        if !is_point_visible(point, camera, viewport_size, zoom) {
            continue;
        }
        let dx = point.x - target.x;
        let dy = point.y - target.y;
        let dist = (dx * dx + dy * dy).sqrt();
        if incumbent == Some(name.as_str()) {
            incumbent_dist = Some(dist);
        }
        if best.is_none_or(|(_, d)| dist < d) {
            best = Some((name.as_str(), dist));
        }
    }

    let (best_name, best_dist) = best?;
    if let (Some(inc), Some(inc_dist)) = (incumbent, incumbent_dist) {
        if best_name != inc && best_dist < ACTIVE_BOOKMARK_HYSTERESIS * inc_dist {
            return Some(best_name.to_owned());
        }
        return Some(inc.to_owned());
    }
    Some(best_name.to_owned())
}

pub fn visible_canvas_rect(
    camera: Point<f64, Logical>,
    viewport_size: Size<i32, Logical>,
    zoom: f64,
) -> Rectangle<f64, Logical> {
    let w = (viewport_size.w as f64 / zoom).ceil() + 2.0;
    let h = (viewport_size.h as f64 / zoom).ceil() + 2.0;
    let origin = if zoom > 1.0 {
        Point::from((camera.x.floor(), camera.y.floor()))
    } else {
        Point::from((camera.x.round(), camera.y.round()))
    };
    Rectangle::new(origin, Size::from((w, h)))
}

pub fn round_loc_and_size(mut r: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
    r.loc.x = r.loc.x.round();
    r.loc.y = r.loc.y.round();
    r.size.w = r.size.w.round();
    r.size.h = r.size.h.round();
    r
}

pub fn all_windows_bbox(
    windows: impl Iterator<Item = (CanvasLoc, Size<i32, Logical>)>,
) -> Option<Rectangle<f64, Logical>> {
    let mut bounds: Option<(f64, f64, f64, f64)> = None;
    for (loc, size) in windows {
        let (x_high, y_high) = (loc.x() + size.w as f64, loc.y() + size.h as f64);
        bounds = Some(match bounds {
            None => (loc.x(), loc.y(), x_high, y_high),
            Some((min_x, min_y, max_x, max_y)) => (
                min_x.min(loc.x()),
                min_y.min(loc.y()),
                max_x.max(x_high),
                max_y.max(y_high),
            ),
        });
    }
    bounds.map(|(min_x, min_y, max_x, max_y)| {
        Rectangle::new((min_x, min_y).into(), (max_x - min_x, max_y - min_y).into())
    })
}

pub fn zoom_to_fit(
    bbox: Rectangle<f64, Logical>,
    viewport_size: Size<i32, Logical>,
    padding: f64,
) -> f64 {
    let avail_w = (viewport_size.w as f64 - padding * 2.0).max(1.0);
    let avail_h = (viewport_size.h as f64 - padding * 2.0).max(1.0);
    let zoom_x = avail_w / bbox.size.w.max(1.0);
    let zoom_y = avail_h / bbox.size.h.max(1.0);
    zoom_x.min(zoom_y).clamp(MIN_ZOOM_FLOOR, NATIVE_ZOOM)
}

pub fn dynamic_min_zoom(
    windows: impl Iterator<Item = (CanvasLoc, Size<i32, Logical>)>,
    viewport_size: Size<i32, Logical>,
    padding: f64,
) -> f64 {
    let bbox = all_windows_bbox(windows)
        .unwrap_or_else(|| Rectangle::new((-2.0, -2.0).into(), (5.0, 5.0).into()));
    let fit = zoom_to_fit(bbox, viewport_size, padding);
    (fit * ZOOM_OUT_BEYOND_FIT).max(MIN_ZOOM_FLOOR)
}

pub fn zoom_anchor_camera(
    anchor_canvas: Point<f64, Logical>,
    anchor_screen: Point<f64, Logical>,
    new_zoom: f64,
) -> Point<f64, Logical> {
    Point::from((
        anchor_canvas.x - anchor_screen.x / new_zoom,
        anchor_canvas.y - anchor_screen.y / new_zoom,
    ))
}

pub fn minimal_reveal_camera(
    frame: &SnapRect,
    camera: Point<f64, Logical>,
    zoom: f64,
    usable: Rectangle<i32, Logical>,
    inset: f64,
) -> Point<f64, Logical> {
    let axis = |camera: f64, low: f64, high: f64, usable_low: i32, usable_span: i32| {
        let (usable_low, usable_span) = (usable_low as f64 / zoom, usable_span as f64 / zoom);
        if high - low + 2.0 * inset > usable_span {
            return (low + high) / 2.0 - (usable_low + usable_span / 2.0);
        }
        let short_of_low = camera + usable_low + inset - low;
        let past_high = high - (camera + usable_low + usable_span - inset);
        if short_of_low > 0.0 {
            camera - short_of_low
        } else if past_high > 0.0 {
            camera + past_high
        } else {
            camera
        }
    };
    Point::from((
        axis(
            camera.x,
            frame.x_low,
            frame.x_high,
            usable.loc.x,
            usable.size.w,
        ),
        axis(
            camera.y,
            frame.y_low,
            frame.y_high,
            usable.loc.y,
            usable.size.h,
        ),
    ))
}

pub fn leading_edge_camera(
    frame: &SnapRect,
    camera: Point<f64, Logical>,
    zoom: f64,
    usable: Rectangle<i32, Logical>,
    inset: f64,
    horizontal: bool,
    forward: bool,
) -> Point<f64, Logical> {
    let (along, low, high) = if horizontal {
        (camera.x, frame.x_low, frame.x_high)
    } else {
        (camera.y, frame.y_low, frame.y_high)
    };
    let (usable_low, usable_span) = if horizontal {
        (usable.loc.x, usable.size.w)
    } else {
        (usable.loc.y, usable.size.h)
    };
    let (usable_low, usable_span) = (usable_low as f64 / zoom, usable_span as f64 / zoom);
    let along = if forward {
        along.max(high - (usable_low + usable_span - inset))
    } else {
        along.min(low - (usable_low + inset))
    };
    if horizontal {
        Point::from((along, camera.y))
    } else {
        Point::from((camera.x, along))
    }
}

pub fn snap_zoom(z: f64) -> f64 {
    if (z - 1.0).abs() < ZOOM_SNAP_BAND {
        1.0
    } else {
        z
    }
}

pub fn snap_zoom_toward_native(base: f64, z: f64) -> f64 {
    let near = (z - NATIVE_ZOOM).abs();
    if near < ZOOM_SNAP_BAND && near < (base - NATIVE_ZOOM).abs() {
        NATIVE_ZOOM
    } else {
        z
    }
}

pub const NATIVE_ZOOM_NOISE: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetentSide {
    Below,
    Above,
}

impl DetentSide {
    fn of(zoom: f64) -> Option<Self> {
        if zoom < NATIVE_ZOOM - NATIVE_ZOOM_NOISE {
            Some(Self::Below)
        } else if zoom > NATIVE_ZOOM + NATIVE_ZOOM_NOISE {
            Some(Self::Above)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoomDetent {
    side: Option<DetentSide>,
}

impl ZoomDetent {
    pub fn starting_at(zoom: f64) -> Self {
        Self {
            side: DetentSide::of(zoom),
        }
    }

    pub fn apply(&mut self, base: f64, proposed: f64) -> f64 {
        let stale = match self.side {
            Some(side) => DetentSide::of(base).is_some_and(|other| other != side),
            None => (base - NATIVE_ZOOM).abs() >= ZOOM_SNAP_BAND,
        };
        if stale {
            *self = Self::starting_at(base);
        }
        let zoom = match self.side {
            Some(DetentSide::Below) => proposed.min(NATIVE_ZOOM),
            Some(DetentSide::Above) => proposed.max(NATIVE_ZOOM),
            None => {
                if (proposed - NATIVE_ZOOM).abs() >= ZOOM_SNAP_BAND {
                    self.side = Some(if proposed < NATIVE_ZOOM {
                        DetentSide::Below
                    } else {
                        DetentSide::Above
                    });
                }
                proposed
            }
        };
        if zoom > NATIVE_ZOOM && zoom <= NATIVE_ZOOM + NATIVE_ZOOM_NOISE {
            NATIVE_ZOOM
        } else {
            zoom
        }
    }
}

pub fn closest_point_on_rect(
    origin: Point<f64, Logical>,
    loc: CanvasLoc,
    size: Size<i32, Logical>,
) -> Point<f64, Logical> {
    Point::from((
        origin.x.clamp(loc.x(), loc.x() + size.w as f64),
        origin.y.clamp(loc.y(), loc.y() + size.h as f64),
    ))
}

pub fn find_nearest<W: PartialEq>(
    origin: Point<f64, Logical>,
    dir: &Direction,
    items: impl Iterator<Item = (W, Point<f64, Logical>)>,
    skip: Option<&W>,
) -> Option<W> {
    let (ux, uy) = dir.to_unit_vec();
    let mut best: Option<(W, f64)> = None;

    for (item, center) in items {
        if skip.is_some_and(|s| s == &item) {
            continue;
        }
        let dx = center.x - origin.x;
        let dy = center.y - origin.y;
        let dot = dx * ux + dy * uy;
        let cross = (dx * uy - dy * ux).abs();
        if dot > 0.0 && cross <= dot {
            let dist_sq = dx * dx + dy * dy;
            let score = dist_sq / dot;
            if best.as_ref().is_none_or(|(_, d)| score < *d) {
                best = Some((item, score));
            }
        }
    }

    best.map(|(w, _)| w)
}

#[derive(Clone, Default)]
pub struct VelocityTracker {
    samples: VecDeque<(u32, Point<f64, Logical>)>,
}

const VELOCITY_WINDOW_MS: u32 = 80;

impl VelocityTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, time_ms: u32, delta: Point<f64, Logical>) {
        self.samples.push_back((time_ms, delta));
        while self
            .samples
            .front()
            .is_some_and(|(t, _)| time_ms.wrapping_sub(*t) > VELOCITY_WINDOW_MS)
        {
            self.samples.pop_front();
        }
    }

    pub fn launch_velocity(&self) -> Point<f64, Logical> {
        if self.samples.len() < 2 {
            return Point::from((0.0, 0.0));
        }
        let first_time = self.samples.front().unwrap().0;
        let last_time = self.samples.back().unwrap().0;
        let elapsed_ms = last_time.wrapping_sub(first_time);
        if elapsed_ms == 0 {
            return Point::from((0.0, 0.0));
        }
        let elapsed = elapsed_ms as f64 / 1000.0;
        let total: Point<f64, Logical> = self
            .samples
            .iter()
            .fold(Point::from((0.0, 0.0)), |acc, (_, d)| {
                Point::from((acc.x + d.x, acc.y + d.y))
            });
        Point::from((total.x / elapsed, total.y / elapsed))
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }
}

const MOMENTUM_STOP_THRESHOLD: f64 = 15.0;

#[derive(Clone)]
pub struct MomentumState {
    pub velocity: Point<f64, Logical>,
    pub tracker: VelocityTracker,
    pub drift: f64,
    pub coasting: bool,
}

impl MomentumState {
    pub fn new(drift: f64) -> Self {
        Self {
            velocity: Point::from((0.0, 0.0)),
            tracker: VelocityTracker::new(),
            drift,
            coasting: false,
        }
    }

    pub fn accumulate(&mut self, delta: Point<f64, Logical>, time_ms: u32) {
        self.tracker.push(time_ms, delta);
        self.coasting = false;
    }

    pub fn launch(&mut self) {
        let velocity = self.tracker.launch_velocity();
        self.velocity = if is_finite_point(velocity) {
            velocity
        } else {
            Point::from((0.0, 0.0))
        };
        self.coasting = true;
        self.tracker.clear();
    }

    pub fn tick(&mut self, dt: Duration) -> Option<Point<f64, Logical>> {
        if !self.coasting {
            return None;
        }
        let speed = (self.velocity.x.powi(2) + self.velocity.y.powi(2)).sqrt();
        if speed < MOMENTUM_STOP_THRESHOLD {
            self.velocity = Point::from((0.0, 0.0));
            self.coasting = false;
            return None;
        }

        let dt_secs = dt.as_secs_f64();

        let effective_drift = speed_dependent_drift(self.drift, speed);
        let decay = effective_drift.powf(dt_secs * 60.0);
        let delta = Point::from((self.velocity.x * dt_secs, self.velocity.y * dt_secs));
        self.velocity = Point::from((self.velocity.x * decay, self.velocity.y * decay));
        Some(delta)
    }

    pub fn stop(&mut self) {
        self.velocity = Point::from((0.0, 0.0));
        self.tracker.clear();
        self.coasting = false;
    }
}

fn speed_dependent_drift(drift: f64, speed: f64) -> f64 {
    if drift <= 0.0 {
        return 0.0;
    }
    const FLING_HALFLIFE_MIN: f64 = 0.05;
    const FLING_HALFLIFE_MAX: f64 = 2.3;
    const SLOW_COAST_RATIO: f64 = 0.28;
    let fling = FLING_HALFLIFE_MIN * (FLING_HALFLIFE_MAX / FLING_HALFLIFE_MIN).powf(drift.min(1.0));
    let reference_speed = 2500.0;
    let t = (speed / reference_speed).min(1.0);
    let half_life = fling * SLOW_COAST_RATIO.powf(1.0 - t);
    0.5_f64.powf(1.0 / (60.0 * half_life)).min(0.995)
}

pub const VIEW_VELOCITY_WINDOW: Duration = Duration::from_millis(50);

#[derive(Clone, Debug, Default)]
pub struct ViewVelocity {
    history: VecDeque<ViewSample>,
    camera: Point<f64, Logical>,
    zoom: f64,
}

#[derive(Clone, Copy, Debug)]
struct ViewSample {
    camera: Point<f64, Logical>,
    zoom: f64,
    parked: bool,
    at: Instant,
}

impl ViewVelocity {
    pub fn sample(
        &mut self,
        camera: Point<f64, Logical>,
        zoom: f64,
        parked: bool,
        now: Instant,
        refresh: Duration,
    ) {
        let sample = ViewSample {
            camera,
            zoom,
            parked,
            at: now,
        };
        let Some(last) = self
            .history
            .back()
            .copied()
            .filter(|last| last.parked == parked)
        else {
            self.rest_at(sample);
            return;
        };
        if !self.is_moving() {
            if camera == last.camera && zoom == last.zoom {
                self.rest_at(sample);
                return;
            }
            let gap = now.saturating_duration_since(last.at);
            if gap.is_zero() || gap > refresh {
                let Some(moved_from) = now.checked_sub(refresh) else {
                    self.rest_at(sample);
                    return;
                };
                self.history.clear();
                self.history.push_back(ViewSample {
                    at: moved_from,
                    ..last
                });
            }
        }
        self.history.push_back(sample);
        self.measure(sample);
        if !self.is_moving() {
            self.rest_at(sample);
        }
    }

    fn rest_at(&mut self, sample: ViewSample) {
        self.history.clear();
        self.history.push_back(sample);
        self.camera = Point::default();
        self.zoom = 0.0;
    }

    fn measure(&mut self, newest: ViewSample) {
        let span = newest
            .at
            .saturating_duration_since(self.history[0].at)
            .min(VIEW_VELOCITY_WINDOW);
        let (camera, zoom) = self.view_at(newest.at - span);
        let secs = span.as_secs_f64();
        self.camera = Point::from((
            (newest.camera.x - camera.x) / secs,
            (newest.camera.y - camera.y) / secs,
        ));
        self.zoom = (newest.zoom - zoom) / secs;
        while self.history.get(1).is_some_and(|next| {
            newest.at.saturating_duration_since(next.at) >= VIEW_VELOCITY_WINDOW
        }) {
            self.history.pop_front();
        }
    }

    fn view_at(&self, at: Instant) -> (Point<f64, Logical>, f64) {
        let before = self
            .history
            .iter()
            .rposition(|sample| sample.at <= at)
            .unwrap_or(0);
        let from = self.history[before];
        let Some(to) = self.history.get(before + 1) else {
            return (from.camera, from.zoom);
        };
        let f = at.saturating_duration_since(from.at).as_secs_f64()
            / to.at.saturating_duration_since(from.at).as_secs_f64();
        let lerp = |a: f64, b: f64| a + (b - a) * f;
        (
            Point::from((
                lerp(from.camera.x, to.camera.x),
                lerp(from.camera.y, to.camera.y),
            )),
            lerp(from.zoom, to.zoom),
        )
    }

    pub fn camera_velocity(&self) -> Point<f64, Logical> {
        self.camera
    }

    pub fn zoom_velocity(&self) -> f64 {
        self.zoom
    }

    pub fn is_moving(&self) -> bool {
        self.camera.x != 0.0 || self.camera.y != 0.0 || self.zoom != 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam(x: f64, y: f64) -> Point<f64, Logical> {
        Point::from((x, y))
    }
    fn vp(w: i32, h: i32) -> Size<i32, Logical> {
        Size::from((w, h))
    }

    const TIES: [f64; 8] = [-0.5, -1.5, 0.5, 1.5, 2.5, -2.5, -300.5, 300.5];
    const BIG: f64 = 9_007_000_000_000_000.0;

    fn ipt(x: i32, y: i32) -> Point<i32, Logical> {
        Point::from((x, y))
    }
    fn loc(x: f64, y: f64) -> CanvasLoc {
        CanvasLoc::rounded(pt(x, y))
    }

    #[test]
    fn rounded_ties_go_away_from_zero() {
        let expected = [-1.0, -2.0, 1.0, 2.0, 3.0, -3.0, -301.0, 301.0];
        for (t, e) in TIES.iter().zip(expected) {
            assert_eq!(CanvasLoc::rounded(pt(*t, -*t)), loc(e, -e), "tie {t}");
        }
    }

    #[test]
    fn truncated_goes_toward_zero() {
        let expected = [0.0, -1.0, 0.0, 1.0, 2.0, -2.0, -300.0, 300.0];
        for (t, e) in TIES.iter().zip(expected) {
            assert_eq!(CanvasLoc::truncated(pt(*t, -*t)), loc(e, -e), "tie {t}");
        }
    }

    #[test]
    fn constructors_agree_with_i32_conversions() {
        for t in TIES.into_iter().chain([0.3, -0.3, 7.9, -7.9, 1e6 + 0.5]) {
            let p = pt(t, -t);
            let r = p.to_i32_round::<i32>();
            assert_eq!(CanvasLoc::rounded(p), CanvasLoc::from((r.x, r.y)), "{t}");
            let (tx, ty) = (t as i32, -t as i32);
            assert_eq!(CanvasLoc::truncated(p), CanvasLoc::from((tx, ty)), "{t}");
        }
    }

    #[test]
    fn non_finite_and_negative_zero_are_sanitised_everywhere() {
        let weird = pt(f64::NAN, f64::INFINITY);
        let r = CanvasLoc::rounded(weird);
        assert_eq!((r.x(), r.y()), (0.0, f64::MAX));
        let t = CanvasLoc::truncated(pt(f64::NEG_INFINITY, -0.0));
        assert_eq!((t.x(), t.y()), (-f64::MAX, 0.0));
        assert!(t.y().is_sign_positive());

        let top = CanvasLoc::rounded(pt(f64::MAX, f64::MAX));
        let added = top + ipt(1, 0);
        assert!(added.x().is_finite() && added.y().is_finite());
        let sub = CanvasLoc::rounded(pt(-f64::MAX, 0.0)) - ipt(i32::MAX, 0);
        assert!(sub.x().is_finite());

        let zero = CanvasLoc::from((5, 5)) - ipt(5, 5);
        assert!(zero.x().is_sign_positive() && zero.y().is_sign_positive());

        let m = CanvasLoc::from((1, 1)).moved_by(pt(-1.0, -1.0));
        assert!(m.x().is_sign_positive() && m.y().is_sign_positive());
    }

    #[test]
    fn locations_differing_only_by_zero_sign_are_equal() {
        assert_eq!(
            CanvasLoc::rounded(pt(-0.0, -0.0)),
            CanvasLoc::rounded(pt(0.0, 0.0))
        );
        assert_eq!(CanvasLoc::rounded(pt(-0.4, 0.4)), CanvasLoc::default());
    }

    #[test]
    fn arithmetic_is_exact_at_large_whole_values() {
        for base in [BIG, -BIG] {
            let a = loc(base, base);
            assert_eq!(a + ipt(7, -3), loc(base + 7.0, base - 3.0));
            assert_eq!(a - ipt(7, -3), loc(base - 7.0, base + 3.0));
            let mut c = a;
            c += ipt(1000, 1000);
            c -= ipt(1, 2);
            assert_eq!(c, loc(base + 999.0, base + 998.0));
            assert_eq!(a.moved_by(pt(12.0, -34.0)), loc(base + 12.0, base - 34.0));
            let b = loc(base - 5.0, base + 9.0);
            assert_eq!(a - b, pt(5.0, -9.0));
        }
    }

    #[test]
    fn moved_by_whole_fractional_and_non_finite() {
        let a = CanvasLoc::from((10, -10));
        assert_eq!(a.moved_by(pt(3.0, -4.0)), CanvasLoc::from((13, -14)));
        assert_eq!(a.moved_by(pt(0.4, 0.6)), CanvasLoc::from((10, -9)));
        assert_eq!(a.moved_by(pt(-0.5, -0.5)), CanvasLoc::from((10, -11)));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(a.moved_by(pt(bad, 1.0)), a);
            assert_eq!(a.moved_by(pt(1.0, bad)), a);
        }
    }

    #[test]
    fn from_i32_pair_is_exact_at_extremes() {
        for (x, y) in [(i32::MAX, i32::MIN), (i32::MIN, i32::MAX), (0, -1)] {
            let l = CanvasLoc::from((x, y));
            assert_eq!((l.x(), l.y()), (x as f64, y as f64));
            assert_eq!(l.to_f64(), pt(x as f64, y as f64));
        }
    }

    #[test]
    fn canvas_rect_to_f64() {
        let r = CanvasRect::new(CanvasLoc::from((-5, 7)), vp(30, 40));
        assert_eq!(
            r.to_f64(),
            Rectangle::new(pt(-5.0, 7.0), Size::from((30.0, 40.0)))
        );
    }

    #[test]
    fn canvas_rect_to_f64_carries_a_negative_size() {
        let mut size = vp(0, 0);
        (size.w, size.h) = (-30, -40);
        let r = CanvasRect::new(CanvasLoc::from((-5, 7)), size).to_f64();
        assert_eq!(r.loc, pt(-5.0, 7.0));
        assert_eq!((r.size.w, r.size.h), (-30.0, -40.0));
    }

    #[test]
    fn rel_i32_passes_in_range_and_clamps_past_the_bound() {
        let bound = i32::MAX - (1 << 24);
        for v in [0, 1, -1, 2_100_000_000, -2_100_000_000, bound, -bound] {
            assert_eq!(rel_i32(v as f64), v);
        }
        assert_eq!(rel_i32(bound as f64 + 1.0), bound);
        assert_eq!(rel_i32(-(bound as f64) - 1.0), -bound);
        assert_eq!(rel_i32(1e18), bound);
        assert_eq!(rel_i32(f64::NEG_INFINITY), -bound);
        assert_eq!(rel_i32(f64::NAN), 0);
        assert!(bound.checked_add(1 << 24).is_some());
    }

    #[test]
    fn a_point_is_finite_only_when_both_coordinates_are() {
        assert!(is_finite_point(pt(f64::MAX, -f64::MAX)));
        assert!(is_finite_point(pt(-0.0, 1e-308)));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!is_finite_point(pt(bad, 0.0)), "x = {bad}");
            assert!(!is_finite_point(pt(0.0, bad)), "y = {bad}");
        }
    }

    #[test]
    fn grid_step_is_the_gap_to_the_next_float() {
        let p52 = 2f64.powi(52);
        assert_eq!(grid_step(p52), 1.0);
        assert_eq!(grid_step(-p52), 1.0);
        assert_eq!(grid_step(2.0 * p52), 2.0);
        assert_eq!(grid_step(-2.0 * p52), 2.0);
        assert_eq!(grid_step(p52 / 2.0), 0.5);
        assert_eq!(grid_step(-p52 / 2.0), 0.5);
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(grid_step(v), f64::INFINITY);
        }
    }

    #[test]
    fn round_loc_and_size_matches_smithays_integer_rounding() {
        for t in TIES.into_iter().chain([0.3, -0.7, 7.9]) {
            let r = Rectangle::new(pt(t, -t), Size::from((t.abs() + 0.5, t.abs() + 0.2)));
            assert_eq!(
                round_loc_and_size(r),
                r.to_i32_round::<i32>().to_f64(),
                "{t}"
            );
        }
    }

    #[test]
    fn rule_coords_round_trip() {
        for (loc, size) in [
            ((0, 0), (100, 100)),
            ((200, -300), (640, 480)),
            ((-15, 7), (101, 51)),
        ] {
            let loc = CanvasLoc::from(loc);
            let size = vp(size.0, size.1);
            let (rx, ry) = internal_to_rule(loc, size);
            assert_eq!(rule_to_internal(rx, ry, size), loc);
        }
    }

    #[test]
    fn rule_coords_center_y_up() {
        assert_eq!(internal_to_rule((0, 0).into(), vp(100, 100)), (50, -50));
    }

    #[test]
    fn internal_to_rule_halves_odd_sizes_as_whole_numbers() {
        let size = vp(101, 51);
        assert_eq!(
            [
                internal_to_rule((-115, -107).into(), size),
                internal_to_rule((15, 7).into(), size),
            ],
            [(-65, 82), (65, -32)]
        );
    }

    #[test]
    fn rule_to_internal_halves_odd_sizes_as_whole_numbers() {
        let size = vp(101, 51);
        assert_eq!(
            [
                rule_to_internal(-65, 82, size),
                rule_to_internal(65, -32, size)
            ],
            [CanvasLoc::from((-115, -107)), CanvasLoc::from((15, 7))]
        );
    }

    #[test]
    fn content_rule_coords_round_trip() {
        for (loc, size) in [
            ((0, 0), (100, 100)),
            ((200, -300), (640, 480)),
            ((-15, 7), (101, 51)),
        ] {
            for chrome in [
                Chrome::NONE,
                Chrome { bar: 25, border: 0 },
                Chrome { bar: 0, border: 4 },
                Chrome { bar: 25, border: 3 },
                Chrome { bar: 7, border: 1 },
            ] {
                let loc = CanvasLoc::from(loc);
                let size = vp(size.0, size.1);
                let (rx, ry) = content_to_rule(loc, size, chrome);
                assert_eq!(
                    rule_to_content(rx, ry, size, chrome),
                    loc,
                    "{chrome:?} at {loc:?} {size:?}"
                );
            }
        }
    }

    #[test]
    fn a_border_cancels_out_of_the_frame_center() {
        let loc = CanvasLoc::from((200, -300));
        let size = vp(640, 480);
        let bare = content_to_rule(loc, size, Chrome { bar: 25, border: 0 });
        for border in [1, 2, 4, 17] {
            assert_eq!(
                content_to_rule(loc, size, Chrome { bar: 25, border }),
                bare,
                "border {border} moved the center"
            );
        }
    }

    #[test]
    fn an_undecorated_window_keeps_the_bare_rule_coords() {
        let loc = CanvasLoc::from((-15, 7));
        let size = vp(101, 51);
        assert_eq!(
            content_to_rule(loc, size, Chrome::NONE),
            internal_to_rule(loc, size)
        );
    }

    #[test]
    fn a_bar_lifts_the_reported_center_by_half_its_height() {
        let loc = CanvasLoc::from((0, 0));
        let size = vp(100, 100);
        let (_, bare_y) = content_to_rule(loc, size, Chrome::NONE);
        let (_, barred_y) = content_to_rule(loc, size, Chrome { bar: 24, border: 0 });
        assert_eq!(barred_y - bare_y, 12);
    }

    #[test]
    fn a_frame_smaller_than_its_chrome_floors_at_one_pixel() {
        let chrome = Chrome { bar: 25, border: 4 };
        assert_eq!(chrome.content_size(vp(4, 20)), vp(1, 1));
        assert_eq!(
            chrome.content_size(chrome.frame_size(vp(800, 600))),
            vp(800, 600)
        );
    }

    #[test]
    fn pinned_rule_screen_round_trip() {
        for (rule, size, out) in [
            ((0, 0), (320, 240), (1920, 1080)),
            ((200, -150), (640, 480), (1920, 1080)),
            ((-37, 61), (101, 51), (1365, 767)),
            ((450, 320), (100, 100), (801, 601)),
        ] {
            let size = vp(size.0, size.1);
            let out = vp(out.0, out.1);
            let screen = rule_to_screen_top_left(rule.0.into(), rule.1.into(), size, out);
            assert_eq!(screen_top_left_to_rule(screen, size, out), rule);
        }
    }

    #[test]
    fn viewport_center_round_trip() {
        let viewport = vp(1920, 1080);
        for (camera, zoom) in [
            (cam(0.0, 0.0), 1.0),
            (cam(-960.0, -540.0), 1.0),
            (cam(123.0, -45.0), 0.5),
            (cam(-200.0, 300.0), 2.0),
        ] {
            let (x, y) = viewport_center(camera, zoom, viewport);
            let back = camera_for_center(x, y, zoom, viewport);
            assert!((back.x - camera.x).abs() < 1e-9 && (back.y - camera.y).abs() < 1e-9);
        }
    }

    #[test]
    fn camera_for_center_centers_origin() {
        let viewport = vp(1000, 800);
        let camera = camera_for_center(0.0, 0.0, 1.0, viewport);
        assert_eq!(viewport_center(camera, 1.0, viewport), (0.0, 0.0));
    }

    #[test]
    fn fully_visible() {
        let f = visible_fraction(
            (200, 200).into(),
            (100, 100).into(),
            cam(0.0, 0.0),
            vp(1000, 1000),
            1.0,
        );
        assert!((f - 1.0).abs() < 1e-9);
    }

    #[test]
    fn fully_off_screen() {
        let f = visible_fraction(
            (2000, 0).into(),
            (100, 100).into(),
            cam(0.0, 0.0),
            vp(1000, 1000),
            1.0,
        );
        assert!((f - 0.0).abs() < 1e-9);
    }

    #[test]
    fn half_off_right_edge() {
        let f = visible_fraction(
            (950, 0).into(),
            (100, 100).into(),
            cam(0.0, 0.0),
            vp(1000, 1000),
            1.0,
        );
        assert!((f - 0.5).abs() < 1e-9);
    }

    #[test]
    fn zero_area_window() {
        let f = visible_fraction(
            (0, 0).into(),
            (0, 100).into(),
            cam(0.0, 0.0),
            vp(1000, 1000),
            1.0,
        );
        assert!((f - 0.0).abs() < 1e-9);
    }

    #[test]
    fn zoom_affects_viewport() {
        let f = visible_fraction(
            (1500, 0).into(),
            (100, 100).into(),
            cam(0.0, 0.0),
            vp(1000, 1000),
            0.5,
        );
        assert!((f - 1.0).abs() < 1e-9);

        let f = visible_fraction(
            (1500, 0).into(),
            (100, 100).into(),
            cam(0.0, 0.0),
            vp(1000, 1000),
            1.0,
        );
        assert!((f - 0.0).abs() < 1e-9);
    }

    #[test]
    fn screen_canvas_round_trip_zoom_1() {
        let camera = cam(100.0, 200.0);
        let original = ScreenPos(Point::from((400.0, 300.0)));
        let canvas = screen_to_canvas(original, camera, 1.0);
        let back = canvas_to_screen(canvas, camera, 1.0);
        assert!((back.0.x - original.0.x).abs() < 1e-9);
        assert!((back.0.y - original.0.y).abs() < 1e-9);
    }

    #[test]
    fn screen_canvas_round_trip_zoomed_out() {
        let camera = cam(-500.0, -300.0);
        let zoom = 0.25;
        let original = ScreenPos(Point::from((640.0, 480.0)));
        let canvas = screen_to_canvas(original, camera, zoom);
        let back = canvas_to_screen(canvas, camera, zoom);
        assert!((back.0.x - original.0.x).abs() < 1e-9);
        assert!((back.0.y - original.0.y).abs() < 1e-9);
    }

    #[test]
    fn screen_to_canvas_math() {
        let canvas = screen_to_canvas(ScreenPos(Point::from((100.0, 50.0))), cam(10.0, 20.0), 0.5);
        assert!((canvas.0.x - 210.0).abs() < 1e-9);
        assert!((canvas.0.y - 120.0).abs() < 1e-9);
    }

    #[test]
    fn canvas_to_screen_math() {
        let screen = canvas_to_screen(CanvasPos(Point::from((210.0, 120.0))), cam(10.0, 20.0), 0.5);
        assert!((screen.0.x - 100.0).abs() < 1e-9);
        assert!((screen.0.y - 50.0).abs() < 1e-9);
    }

    fn pt(x: f64, y: f64) -> Point<f64, Logical> {
        Point::from((x, y))
    }

    #[test]
    fn find_nearest_right() {
        let origin = pt(0.0, 0.0);
        let items = vec![
            ("a", pt(100.0, 0.0)),
            ("b", pt(-100.0, 0.0)),
            ("c", pt(200.0, 0.0)),
        ];
        let result = find_nearest(origin, &Direction::Right, items.into_iter(), None::<&&str>);
        assert_eq!(result, Some("a"));
    }

    #[test]
    fn find_nearest_up() {
        let origin = pt(0.0, 0.0);
        let items = vec![("above", pt(0.0, -100.0)), ("below", pt(0.0, 100.0))];
        let result = find_nearest(origin, &Direction::Up, items.into_iter(), None::<&&str>);
        assert_eq!(result, Some("above"));
    }

    #[test]
    fn find_nearest_down() {
        let origin = pt(0.0, 0.0);
        let items = vec![("above", pt(0.0, -100.0)), ("below", pt(0.0, 100.0))];
        let result = find_nearest(origin, &Direction::Down, items.into_iter(), None::<&&str>);
        assert_eq!(result, Some("below"));
    }

    #[test]
    fn find_nearest_left() {
        let origin = pt(0.0, 0.0);
        let items = vec![("left", pt(-100.0, 0.0)), ("right", pt(100.0, 0.0))];
        let result = find_nearest(origin, &Direction::Left, items.into_iter(), None::<&&str>);
        assert_eq!(result, Some("left"));
    }

    #[test]
    fn find_nearest_outside_cone() {
        let origin = pt(0.0, 0.0);
        let items = vec![("diagonal", pt(50.0, 100.0))];
        let result = find_nearest(origin, &Direction::Right, items.into_iter(), None::<&&str>);
        assert_eq!(result, None);
    }

    #[test]
    fn find_nearest_skips_self() {
        let origin = pt(0.0, 0.0);
        let items = vec![("self", pt(10.0, 0.0)), ("other", pt(20.0, 0.0))];
        let result = find_nearest(origin, &Direction::Right, items.into_iter(), Some(&"self"));
        assert_eq!(result, Some("other"));
    }

    #[test]
    fn find_nearest_empty() {
        let origin = pt(0.0, 0.0);
        let items: Vec<(&str, Point<f64, Logical>)> = vec![];
        let result = find_nearest(origin, &Direction::Right, items.into_iter(), None::<&&str>);
        assert_eq!(result, None);
    }

    #[test]
    fn closest_point_on_a_rect_whose_far_edge_passes_i32_max() {
        let loc = CanvasLoc::from((1_000, -1_000));
        let size = Size::from((i32::MAX, i32::MAX));
        let far = pt(1e12, 1e12);
        assert_eq!(
            closest_point_on_rect(far, loc, size),
            pt(1_000.0 + i32::MAX as f64, -1_000.0 + i32::MAX as f64)
        );
    }

    fn bookmarks(entries: &[(&str, f64, f64)]) -> BTreeMap<String, [f64; 2]> {
        entries
            .iter()
            .map(|&(name, x, y)| (name.to_owned(), [x, y]))
            .collect()
    }

    #[test]
    fn point_visibility_inclusive_and_zoom_aware() {
        let viewport = vp(1000, 1000);
        assert!(is_point_visible(pt(0.0, 0.0), cam(0.0, 0.0), viewport, 1.0));
        assert!(!is_point_visible(
            pt(1001.0, 0.0),
            cam(0.0, 0.0),
            viewport,
            1.0
        ));
        assert!(is_point_visible(
            pt(1001.0, 0.0),
            cam(0.0, 0.0),
            viewport,
            0.5
        ));
    }

    #[test]
    fn active_bookmark_none_when_empty() {
        let bms = bookmarks(&[]);
        assert_eq!(
            active_bookmark(
                &bms,
                cam(0.0, 0.0),
                vp(1000, 1000),
                1.0,
                pt(500.0, 500.0),
                None
            ),
            None
        );
    }

    #[test]
    fn active_bookmark_none_when_all_off_screen() {
        let bms = bookmarks(&[("far", 5000.0, -5000.0)]);
        assert_eq!(
            active_bookmark(
                &bms,
                cam(0.0, 0.0),
                vp(1000, 1000),
                1.0,
                pt(500.0, 500.0),
                None
            ),
            None
        );
    }

    #[test]
    fn active_bookmark_nearest_wins() {
        let bms = bookmarks(&[("near", 450.0, -450.0), ("far", 100.0, -100.0)]);
        assert_eq!(
            active_bookmark(
                &bms,
                cam(0.0, 0.0),
                vp(1000, 1000),
                1.0,
                pt(500.0, 500.0),
                None
            ),
            Some("near".to_owned())
        );
    }

    #[test]
    fn active_bookmark_y_flip() {
        let bms = bookmarks(&[("up", 0.0, 400.0)]);
        assert_eq!(
            active_bookmark(
                &bms,
                cam(-500.0, -900.0),
                vp(1000, 1000),
                1.0,
                pt(500.0, 500.0),
                None,
            ),
            Some("up".to_owned())
        );
        assert_eq!(
            active_bookmark(
                &bms,
                cam(-500.0, 100.0),
                vp(1000, 1000),
                1.0,
                pt(500.0, 500.0),
                None,
            ),
            None
        );
    }

    #[test]
    fn active_bookmark_hysteresis_holds_incumbent() {
        let bms = bookmarks(&[("a", 445.0, -500.0), ("b", 550.0, -500.0)]);
        let held = active_bookmark(
            &bms,
            cam(0.0, 0.0),
            vp(1000, 1000),
            1.0,
            pt(500.0, 500.0),
            Some("a"),
        );
        assert_eq!(held, Some("a".to_owned()));
    }

    #[test]
    fn active_bookmark_hysteresis_yields_to_decisive_rival() {
        let bms = bookmarks(&[("a", 300.0, -500.0), ("b", 550.0, -500.0)]);
        let flipped = active_bookmark(
            &bms,
            cam(0.0, 0.0),
            vp(1000, 1000),
            1.0,
            pt(500.0, 500.0),
            Some("a"),
        );
        assert_eq!(flipped, Some("b".to_owned()));
    }

    #[test]
    fn active_bookmark_incumbent_left_rect_falls_back_to_nearest() {
        let bms = bookmarks(&[("here", 450.0, -450.0)]);
        let result = active_bookmark(
            &bms,
            cam(0.0, 0.0),
            vp(1000, 1000),
            1.0,
            pt(500.0, 500.0),
            Some("gone"),
        );
        assert_eq!(result, Some("here".to_owned()));
    }

    #[test]
    fn active_bookmark_tie_break_by_name() {
        let bms = bookmarks(&[("b", 500.0, -550.0), ("a", 500.0, -450.0)]);
        assert_eq!(
            active_bookmark(
                &bms,
                cam(0.0, 0.0),
                vp(1000, 1000),
                1.0,
                pt(500.0, 500.0),
                None
            ),
            Some("a".to_owned())
        );
    }

    #[test]
    fn active_bookmark_midpoint_pan_does_not_flip() {
        let bms = bookmarks(&[("a", 200.0, -500.0), ("b", 800.0, -500.0)]);
        let cam_near_b = cam(20.0, 0.0);
        assert_eq!(
            active_bookmark(
                &bms,
                cam_near_b,
                vp(1000, 1000),
                1.0,
                pt(500.0, 500.0),
                Some("a")
            ),
            Some("b".to_owned())
        );
        let cam_slight = cam(5.0, 0.0);
        assert_eq!(
            active_bookmark(
                &bms,
                cam_slight,
                vp(1000, 1000),
                1.0,
                pt(500.0, 500.0),
                Some("a")
            ),
            Some("a".to_owned())
        );
    }

    fn usable_rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new(Point::from((x, y)), Size::from((w, h)))
    }

    fn frame_rect(x: f64, y: f64, w: f64, h: f64) -> Rectangle<f64, Logical> {
        Rectangle::new(Point::from((x, y)), Size::from((w, h)))
    }

    #[test]
    fn coverage_is_exact_at_exact_equality() {
        assert_eq!(
            coverage(
                frame_rect(0.0, 0.0, 1920.0, 1080.0),
                usable_rect(0, 0, 1920, 1080),
                0.0
            ),
            Coverage::Exact
        );
    }

    #[test]
    fn coverage_is_overhang_when_oversize() {
        assert_eq!(
            coverage(
                frame_rect(-10.0, -10.0, 1940.0, 1100.0),
                usable_rect(0, 0, 1920, 1080),
                0.0
            ),
            Coverage::Overhang
        );
    }

    #[test]
    fn coverage_is_exact_with_negligible_float_noise() {
        let usable = usable_rect(0, 0, 1920, 1080);
        assert_eq!(
            coverage(frame_rect(1e-9, 0.0, 1920.0 - 1e-9, 1080.0), usable, 0.0),
            Coverage::Exact,
            "a hair short is still flush"
        );
        assert_eq!(
            coverage(frame_rect(-1e-9, 0.0, 1920.0 + 2e-9, 1080.0), usable, 0.0),
            Coverage::Exact,
            "a hair over is still flush"
        );
    }

    #[test]
    fn coverage_is_overhang_half_a_pixel_past_one_edge() {
        assert_eq!(
            coverage(
                frame_rect(-0.5, 0.0, 1920.5, 1080.0),
                usable_rect(0, 0, 1920, 1080),
                0.0
            ),
            Coverage::Overhang
        );
    }

    #[test]
    fn coverage_is_none_half_a_pixel_short_on_one_edge() {
        assert_eq!(
            coverage(
                frame_rect(0.5, 0.0, 1919.5, 1080.0),
                usable_rect(0, 0, 1920, 1080),
                0.0
            ),
            Coverage::None
        );
    }

    #[test]
    fn coverage_is_none_when_exactly_one_pixel_short_on_each_edge() {
        let usable = usable_rect(0, 0, 1920, 1080);
        assert_eq!(
            coverage(frame_rect(1.0, 0.0, 1919.0, 1080.0), usable, 0.0),
            Coverage::None,
            "left edge a pixel short"
        );
        assert_eq!(
            coverage(frame_rect(0.0, 1.0, 1920.0, 1079.0), usable, 0.0),
            Coverage::None,
            "top edge a pixel short"
        );
        assert_eq!(
            coverage(frame_rect(0.0, 0.0, 1919.0, 1080.0), usable, 0.0),
            Coverage::None,
            "right edge a pixel short"
        );
        assert_eq!(
            coverage(frame_rect(0.0, 0.0, 1920.0, 1079.0), usable, 0.0),
            Coverage::None,
            "bottom edge a pixel short"
        );
    }

    #[test]
    fn coverage_is_none_when_short_on_one_edge_and_past_another() {
        assert_eq!(
            coverage(
                frame_rect(-10.0, 0.0, 1925.0, 1080.0),
                usable_rect(0, 0, 1920, 1080),
                0.0
            ),
            Coverage::None
        );
    }

    #[test]
    fn coverage_tolerates_the_noise_it_is_given_and_nothing_wider() {
        let usable = usable_rect(0, 0, 1920, 1080);
        assert_eq!(
            coverage(frame_rect(5.0, 0.0, 1915.0, 1080.0), usable, 0.0),
            Coverage::None,
            "test setup bug: five px short is a sliver"
        );
        assert_eq!(
            coverage(frame_rect(5.0, 0.0, 1915.0, 1080.0), usable, 64.0),
            Coverage::Exact,
            "within the noise it is flush"
        );
        assert_eq!(
            coverage(frame_rect(-9.0, 5.0, 1929.0, 1075.0), usable, 64.0),
            Coverage::Exact,
            "and so is a reach past an edge within it"
        );
        assert_eq!(
            coverage(frame_rect(65.0, 0.0, 1855.0, 1080.0), usable, 64.0),
            Coverage::None,
            "past it the sliver shows"
        );
    }

    #[test]
    fn coverage_noise_below_the_floor_changes_nothing() {
        let usable = usable_rect(0, 0, 1920, 1080);
        assert_eq!(
            coverage(
                frame_rect(1e-5, 0.0, 1920.0 - 1e-5, 1080.0),
                usable,
                4.77e-7
            ),
            Coverage::None
        );
        assert_eq!(
            coverage(
                frame_rect(-1e-5, 0.0, 1920.0 + 2e-5, 1080.0),
                usable,
                4.77e-7
            ),
            Coverage::Overhang
        );
    }

    #[test]
    fn coverage_is_none_when_far_away() {
        assert_eq!(
            coverage(
                frame_rect(5000.0, 5000.0, 1920.0, 1080.0),
                usable_rect(0, 0, 1920, 1080),
                0.0
            ),
            Coverage::None
        );
    }

    fn snap_rect(x: f64, y: f64, w: f64, h: f64) -> SnapRect {
        SnapRect {
            x_low: x,
            x_high: x + w,
            y_low: y,
            y_high: y + h,
        }
    }

    #[test]
    fn minimal_reveal_holds_a_frame_already_clear_of_the_inset() {
        let frame = snap_rect(100.0, 100.0, 300.0, 200.0);
        let usable = usable_rect(0, 0, 1920, 1080);
        assert_eq!(
            minimal_reveal_camera(&frame, cam(0.0, 0.0), 1.0, usable, 20.0),
            cam(0.0, 0.0)
        );
    }

    #[test]
    fn minimal_reveal_pans_each_clipped_edge_to_the_inset() {
        let usable = usable_rect(0, 40, 1920, 1040);
        let frame = snap_rect(1750.0, 30.0, 300.0, 200.0);
        let camera = minimal_reveal_camera(&frame, cam(0.0, 0.0), 1.0, usable, 20.0);
        assert_eq!(camera, cam(2050.0 - 1900.0, 30.0 - 60.0));
    }

    #[test]
    fn minimal_reveal_centers_an_axis_the_frame_and_insets_overflow() {
        let usable = usable_rect(0, 0, 1920, 1080);
        let frame = snap_rect(1750.0, 0.0, 300.0, 1050.0);
        let camera = minimal_reveal_camera(&frame, cam(0.0, 0.0), 1.0, usable, 20.0);
        assert_eq!(camera, cam(2050.0 - 1900.0, 525.0 - 540.0));
    }

    #[test]
    fn minimal_reveal_measures_the_inset_in_canvas_px() {
        let usable = usable_rect(0, 0, 1920, 1080);
        let frame = snap_rect(3700.0, 100.0, 300.0, 200.0);
        let camera = minimal_reveal_camera(&frame, cam(0.0, 0.0), 0.5, usable, 20.0);
        assert_eq!(camera, cam(4000.0 - 3820.0, 0.0));
    }

    #[test]
    fn leading_edge_holds_an_edge_short_of_its_line_in_canvas_px() {
        let usable = usable_rect(0, 0, 1920, 1080);
        let frame = snap_rect(-1185.0, 100.0, 5000.0, 200.0);
        let camera = leading_edge_camera(&frame, cam(0.0, 0.0), 0.5, usable, 20.0, true, true);
        assert_eq!(camera, cam(0.0, 0.0));
    }

    #[test]
    fn leading_edge_puts_each_leading_edge_on_its_line() {
        let usable = usable_rect(0, 40, 1920, 1040);
        let frame = snap_rect(-100.0, 0.0, 2200.0, 1200.0);
        for (horizontal, forward, expected) in [
            (true, true, cam(2100.0 - 1900.0, 0.0)),
            (true, false, cam(-100.0 - 20.0, 0.0)),
            (false, true, cam(0.0, 1200.0 - 1060.0)),
            (false, false, cam(0.0, 0.0 - 60.0)),
        ] {
            let camera = leading_edge_camera(
                &frame,
                cam(0.0, 0.0),
                1.0,
                usable,
                20.0,
                horizontal,
                forward,
            );
            assert_eq!(
                camera, expected,
                "horizontal {horizontal}, forward {forward}"
            );
        }
    }

    fn every(rate_hz: f64) -> Duration {
        Duration::from_secs_f64(1.0 / rate_hz)
    }

    fn reads_zero(v: &ViewVelocity) -> bool {
        v.camera_velocity() == cam(0.0, 0.0) && v.zoom_velocity() == 0.0 && !v.is_moving()
    }

    #[test]
    fn view_velocity_first_sample_reads_zero() {
        let mut v = ViewVelocity::default();
        v.sample(cam(300.0, -200.0), 0.5, false, Instant::now(), every(60.0));
        assert!(reads_zero(&v));
    }

    #[test]
    fn view_velocity_still_view_reads_exactly_zero() {
        let refresh = every(60.0);
        let start = Instant::now();
        let mut v = ViewVelocity::default();
        for frame in 0..5 {
            v.sample(
                cam(10.0, 20.0),
                0.75,
                false,
                start + refresh * frame,
                refresh,
            );
            assert!(reads_zero(&v), "frame {frame}");
        }
    }

    #[test]
    fn view_velocity_reads_the_same_speed_at_60_and_144_hz() {
        for rate in [60.0, 144.0] {
            let refresh = every(rate);
            let start = Instant::now();
            let mut v = ViewVelocity::default();
            for frame in 0..20 {
                let t = (refresh * frame).as_secs_f64();
                let camera = cam(600.0 * t, -300.0 * t);
                v.sample(
                    camera,
                    1.0 - 0.5 * t,
                    false,
                    start + refresh * frame,
                    refresh,
                );
                if frame == 0 {
                    continue;
                }
                let camera = v.camera_velocity();
                assert!(
                    (camera.x - 600.0).abs() < 1e-6,
                    "{rate} Hz, frame {frame}: {camera:?}"
                );
                assert!(
                    (camera.y + 300.0).abs() < 1e-6,
                    "{rate} Hz, frame {frame}: {camera:?}"
                );
                assert!(
                    (v.zoom_velocity() + 0.5).abs() < 1e-9,
                    "{rate} Hz, frame {frame}"
                );
            }
        }
    }

    #[test]
    fn view_velocity_reads_a_move_after_a_rest_from_its_first_frame() {
        for rate in [60.0, 144.0] {
            let refresh = every(rate);
            for rest in [
                refresh * 2,
                refresh * 3,
                Duration::from_millis(45),
                Duration::from_secs(2),
            ] {
                let start = Instant::now();
                let mut v = ViewVelocity::default();
                v.sample(cam(0.0, 0.0), 1.0, false, start, refresh);
                let first = start + rest;
                for frame in 0..20 {
                    let t = (refresh * (frame + 1)).as_secs_f64();
                    v.sample(
                        cam(600.0 * t, 0.0),
                        1.0,
                        false,
                        first + refresh * frame,
                        refresh,
                    );
                    let camera = v.camera_velocity();
                    assert!(
                        (camera.x - 600.0).abs() < 1e-6,
                        "{rate} Hz after {rest:?} at rest, moving frame {frame}: {camera:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn view_velocity_reads_input_steps_at_their_speed_on_any_panel() {
        const STEP: f64 = 8.0;
        for panel in [60.0, 144.0] {
            let refresh = every(panel);
            for input in [90.0, 125.0] {
                let event = every(input);
                let speed = STEP / event.as_secs_f64();
                for phase in 0..8 {
                    let start = Instant::now();
                    let first_event = start + refresh * 10 + event * phase / 8;
                    let mut next_event = first_event;
                    let mut x = 0.0;
                    let mut v = ViewVelocity::default();
                    for frame in 0..60 {
                        let now = start + refresh * frame;
                        while next_event <= now {
                            x += STEP;
                            next_event += event;
                        }
                        v.sample(cam(x, 0.0), 1.0, false, now, refresh);
                        if now >= first_event + VIEW_VELOCITY_WINDOW {
                            let ratio = v.camera_velocity().x / speed;
                            assert!(
                                (ratio - 1.0).abs() < 0.2,
                                "{input} Hz input, {panel} Hz panel, phase {phase}/8, \
                                 frame {frame}: {ratio}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn view_velocity_sign_follows_the_direction() {
        let refresh = every(60.0);
        let start = Instant::now();
        for (to, zoom_to) in [(cam(10.0, -10.0), 1.1), (cam(-10.0, 10.0), 0.9)] {
            let mut v = ViewVelocity::default();
            v.sample(cam(0.0, 0.0), 1.0, false, start, refresh);
            v.sample(to, zoom_to, false, start + refresh, refresh);
            let camera = v.camera_velocity();
            assert_eq!(camera.x.signum(), to.x.signum());
            assert_eq!(camera.y.signum(), to.y.signum());
            assert_eq!(v.zoom_velocity().signum(), (zoom_to - 1.0).signum());
        }
    }

    #[test]
    fn view_velocity_dips_by_its_share_of_the_window_on_a_frame_with_no_new_motion() {
        let refresh = every(144.0);
        let start = Instant::now();
        let mut v = ViewVelocity::default();
        for frame in 0..=20 {
            let x = 10.0 * f64::from(frame);
            v.sample(cam(x, 0.0), 1.0, false, start + refresh * frame, refresh);
        }
        let speed = 10.0 / refresh.as_secs_f64();
        assert!((v.camera_velocity().x - speed).abs() < 1e-6);

        v.sample(cam(200.0, 0.0), 1.0, false, start + refresh * 21, refresh);
        let dipped = speed * (1.0 - refresh.as_secs_f64() / VIEW_VELOCITY_WINDOW.as_secs_f64());
        assert!(
            (v.camera_velocity().x - dipped).abs() < 1e-6,
            "{} against {dipped}",
            v.camera_velocity().x
        );

        v.sample(cam(220.0, 0.0), 1.0, false, start + refresh * 22, refresh);
        assert!((v.camera_velocity().x - speed).abs() < 1e-6);
    }

    #[test]
    fn view_velocity_falls_each_frame_then_reads_exactly_zero_once_the_move_leaves_the_window() {
        const LAST_MOVE: u32 = 10;
        for rate in [60.0, 144.0] {
            let refresh = every(rate);
            let start = Instant::now();
            let last_move = start + refresh * LAST_MOVE;
            let mut v = ViewVelocity::default();
            let mut previous = (cam(0.0, 0.0), 0.0_f64);
            let mut falling = 0;
            let mut settled = false;
            for frame in 0..40 {
                let now = start + refresh * frame;
                let t = (refresh * frame.min(LAST_MOVE)).as_secs_f64();
                v.sample(
                    cam(600.0 * t, -300.0 * t),
                    1.0 - 0.5 * t,
                    false,
                    now,
                    refresh,
                );
                let reading = (v.camera_velocity(), v.zoom_velocity());
                if frame > LAST_MOVE {
                    if now >= last_move + VIEW_VELOCITY_WINDOW {
                        assert!(reads_zero(&v), "{rate} Hz, frame {frame}: {reading:?}");
                        settled = true;
                        break;
                    }
                    let ((camera, zoom), (was, was_zoom)) = (reading, previous);
                    assert!(
                        camera.x.abs() < was.x.abs()
                            && camera.y.abs() < was.y.abs()
                            && zoom.abs() < was_zoom.abs(),
                        "{rate} Hz, frame {frame}: {reading:?} after {previous:?}"
                    );
                    assert!(v.is_moving(), "{rate} Hz, frame {frame}");
                    falling += 1;
                }
                previous = reading;
            }
            assert!(settled, "{rate} Hz: the reading settles");
            assert!(
                falling > 0,
                "{rate} Hz: the reading falls before it settles"
            );
        }
    }

    #[test]
    fn view_velocity_settles_to_exactly_zero_past_the_pause_window() {
        let refresh = every(60.0);
        let start = Instant::now();
        let mut v = ViewVelocity::default();
        v.sample(cam(0.0, 0.0), 1.0, false, start, refresh);
        v.sample(cam(10.0, 0.0), 1.5, false, start + refresh, refresh);

        v.sample(cam(10.0, 0.0), 1.5, false, start + refresh * 3, refresh);
        assert!(v.is_moving(), "two refreshes is inside the window");

        v.sample(cam(10.0, 0.0), 1.5, false, start + refresh * 6, refresh);
        assert!(reads_zero(&v));
    }

    #[test]
    fn view_velocity_pause_window_is_never_shorter_than_a_slow_touchpad_gap() {
        let refresh = every(144.0);
        let start = Instant::now();
        let mut v = ViewVelocity::default();
        v.sample(cam(0.0, 0.0), 1.0, false, start, refresh);
        v.sample(cam(10.0, 0.0), 1.0, false, start + refresh, refresh);
        let at = start + refresh + Duration::from_millis(40);
        v.sample(cam(10.0, 0.0), 1.0, false, at, refresh);
        assert!(v.is_moving());
    }

    #[test]
    fn view_velocity_after_a_pause_measures_over_one_refresh() {
        let refresh = every(60.0);
        let start = Instant::now();
        let mut v = ViewVelocity::default();
        v.sample(cam(0.0, 0.0), 1.0, false, start, refresh);
        v.sample(
            cam(10.0, 0.0),
            1.0,
            false,
            start + Duration::from_secs(2),
            refresh,
        );
        let one_frame = 10.0 / refresh.as_secs_f64();
        assert!((v.camera_velocity().x - one_frame).abs() < 1e-6);
    }

    #[test]
    fn view_velocity_out_of_a_recent_rest_frame_measures_over_its_gap() {
        let refresh = every(60.0);
        let start = Instant::now();
        let mut v = ViewVelocity::default();
        v.sample(cam(0.0, 0.0), 1.0, false, start, refresh);
        v.sample(
            cam(3.0, 0.0),
            1.0,
            false,
            start + Duration::from_millis(5),
            refresh,
        );
        assert!((v.camera_velocity().x - 600.0).abs() < 1e-6);
    }

    #[test]
    fn view_velocity_measures_a_stall_mid_motion_over_its_whole_gap() {
        let refresh = every(60.0);
        let start = Instant::now();
        let mut v = ViewVelocity::default();
        for frame in 0..4 {
            let at = refresh * frame;
            v.sample(
                cam(600.0 * at.as_secs_f64(), 0.0),
                1.0,
                false,
                start + at,
                refresh,
            );
        }
        let at = refresh * 3 + Duration::from_millis(120);
        v.sample(
            cam(600.0 * at.as_secs_f64(), 0.0),
            1.0,
            false,
            start + at,
            refresh,
        );
        let camera = v.camera_velocity();
        assert!((camera.x - 600.0).abs() < 1e-6, "{camera:?}");
    }

    #[test]
    fn view_velocity_restarts_when_the_park_flips() {
        let refresh = every(60.0);
        let start = Instant::now();
        let mut v = ViewVelocity::default();
        v.sample(cam(0.0, 0.0), 0.5, false, start, refresh);
        v.sample(cam(10.0, 0.0), 0.5, false, start + refresh, refresh);
        assert!(v.is_moving());

        v.sample(
            cam(5000.0, -3000.0),
            1.0,
            true,
            start + refresh * 2,
            refresh,
        );
        assert!(reads_zero(&v));

        v.sample(
            cam(5010.0, -3000.0),
            1.0,
            true,
            start + refresh * 3,
            refresh,
        );
        let one_frame = 10.0 / refresh.as_secs_f64();
        assert!((v.camera_velocity().x - one_frame).abs() < 1e-6);
    }

    type DetentStep = (f64, f64, f64);

    #[test]
    fn zoom_detent_holds_a_gesture_on_its_side_of_native() {
        let cases: &[(f64, &[DetentStep])] = &[
            (0.6, &[(0.6, 1.8, 1.0), (0.6, 0.6, 0.6), (0.6, 0.3, 0.3)]),
            (2.0, &[(2.0, 0.5, 1.0), (2.0, 3.0, 3.0)]),
            (
                1.0,
                &[
                    (1.0, 1.04, 1.04),
                    (1.0, 0.97, 0.97),
                    (1.0, 1.5, 1.5),
                    (1.0, 0.5, 1.0),
                ],
            ),
            (1.0, &[(1.0, 0.9, 0.9), (1.0, 1.2, 1.0)]),
            (0.6, &[(0.6, 1.8, 1.0), (1.0, 1.1, 1.0)]),
            (0.6, &[(2.0, 0.5, 1.0)]),
            (2.0, &[(0.6, 1.8, 1.0)]),
            (1.0, &[(0.6, 2.0, 1.0)]),
            (1.0, &[(1.5, 0.5, 1.0)]),
            (1.0, &[(0.97, 1.455, 1.455), (1.455, 0.5, 1.0)]),
            (1.0 + 2e-16, &[(1.0 + 2e-16, 0.9, 0.9)]),
            (1.0 - 2e-16, &[(1.0 - 2e-16, 1.2, 1.2)]),
            (0.6, &[(0.6, 1.8, 1.0), (1.0 + 2e-16, 1.1, 1.0)]),
            (
                1.0,
                &[(1.0, 1.0 + 2e-16, 1.0), (1.0, 1.0 - 2e-16, 1.0 - 2e-16)],
            ),
            (0.6, &[(0.6, 1.0 - 2e-16, 1.0 - 2e-16)]),
        ];
        for &(start, steps) in cases {
            let mut detent = ZoomDetent::starting_at(start);
            for &(base, proposed, want) in steps {
                assert_eq!(
                    detent.apply(base, proposed),
                    want,
                    "from {start}: apply({base}, {proposed})"
                );
            }
        }
    }

    #[test]
    fn zoom_detent_takes_a_proposal_already_clamped_to_the_range() {
        let max = 1.0;
        let mut clamped_first = ZoomDetent::starting_at(1.0);
        assert_eq!(clamped_first.apply(1.0, 1.3_f64.min(max)), 1.0);
        assert_eq!(clamped_first.apply(1.0, 0.8), 0.8, "the gesture zooms out");

        let mut clamped_after = ZoomDetent::starting_at(1.0);
        assert_eq!(clamped_after.apply(1.0, 1.3).min(max), 1.0);
        assert_eq!(
            clamped_after.apply(1.0, 0.8).min(max),
            1.0,
            "unclamped, the spread picks the side above and the way out stops"
        );
    }

    #[test]
    fn a_step_snaps_to_native_only_on_its_way_toward_it() {
        let cases = [
            (0.9, 0.99, 1.0),
            (1.1, 1.01, 1.0),
            (0.96, 1.03, 1.0),
            (1.04, 1.04 / 1.02, 1.0),
            (1.0, 1.0 / 1.05, 1.0 / 1.05),
            (1.0, 1.02, 1.02),
            (1.02, 1.04, 1.04),
            (0.97, 0.97, 0.97),
            (0.5, 0.94, 0.94),
            (0.9, 0.95, 0.95),
            (1.2, 1.05, 1.05),
        ];
        for (base, z, want) in cases {
            assert_eq!(snap_zoom_toward_native(base, z), want, "{base} -> {z}");
        }
    }

    mod bounds {
        use super::*;
        use proptest::prelude::*;

        fn edges(b: CanvasBounds) -> [f64; 4] {
            [b.left, b.top, b.right, b.bottom]
        }

        fn distance_out(v: f64, lo: f64, hi: f64) -> f64 {
            (lo - v).max(v - hi).max(0.0)
        }

        fn coord() -> impl Strategy<Value = f64> {
            prop_oneof![(-40i32..40).prop_map(f64::from), -9.1e15..9.1e15f64]
        }

        proptest! {
            #[test]
            fn the_inward_rule_never_moves_out_and_never_jumps(
                lo in coord(),
                hi in coord(),
                cur in coord(),
                want in coord(),
            ) {
                let got = inward(lo, hi, cur, want);
                let hi = hi.max(lo);
                let (from, to) = (distance_out(cur, lo, hi), distance_out(got, lo, hi));
                prop_assert!(to <= from, "{got} is farther out than {cur}");
                if from == 0.0 {
                    prop_assert_eq!(to, 0.0, "an inside value left the interval");
                }
                if distance_out(want, lo, hi) == 0.0 {
                    prop_assert_eq!(got, want, "an inside want was altered");
                }
                prop_assert!(
                    cur.min(want) <= got && got <= cur.max(want),
                    "{got} is not between {cur} and {want}"
                );
            }

            #[test]
            fn an_empty_interval_is_the_point_lo_from_every_cur(
                lo in coord(),
                gap in prop_oneof![(1i32..40).prop_map(f64::from), 1.0..1e15f64],
                cur in coord(),
                want in coord(),
            ) {
                prop_assert_eq!(inward(lo, lo - gap, cur, want), inward(lo, lo, cur, want));
            }
        }

        fn rect(x: f64, y: f64, w: f64, h: f64) -> Rectangle<f64, Logical> {
            Rectangle::new(pt(x, y), Size::from((w, h)))
        }

        fn whole_rect() -> impl Strategy<Value = Rectangle<f64, Logical>> {
            (-5000i32..5000, -5000i32..5000, 0i32..3000, 0i32..3000).prop_map(|(x, y, w, h)| {
                rect(f64::from(x), f64::from(y), f64::from(w), f64::from(h))
            })
        }

        proptest! {
            #[test]
            fn the_box_round_frames_holds_them_reaches_the_minimum_and_grows_evenly(
                frames in prop::collection::vec(whole_rect(), 1..6),
                min_w in 0i32..4000,
                min_h in 0i32..4000,
            ) {
                let b = CanvasBounds::around(frames.clone(), Size::from((f64::from(min_w), f64::from(min_h))), pt(0.0, 0.0));
                let union = frames.iter().fold(None, |acc: Option<[f64; 4]>, r| {
                    let e = [r.loc.x, r.loc.y, r.loc.x + r.size.w, r.loc.y + r.size.h];
                    Some(acc.map_or(e, |a| [a[0].min(e[0]), a[1].min(e[1]), a[2].max(e[2]), a[3].max(e[3])]))
                }).unwrap();
                for (lo, hi, u_lo, u_hi, min) in [
                    (b.left, b.right, union[0], union[2], f64::from(min_w)),
                    (b.top, b.bottom, union[1], union[3], f64::from(min_h)),
                ] {
                    prop_assert!(lo <= u_lo && hi >= u_hi, "{b:?} does not hold {union:?}");
                    prop_assert_eq!(hi - lo, (u_hi - u_lo).max(min));
                    let (before, after) = (u_lo - lo, hi - u_hi);
                    prop_assert!(after == before || after == before + 1.0, "{before} before, {after} after");
                    prop_assert!(lo.fract() == 0.0 && hi.fract() == 0.0, "{b:?} has a half-pixel edge");
                }
            }
        }

        #[test]
        fn the_box_of_no_frame_is_the_minimum_round_home() {
            assert_eq!(
                edges(CanvasBounds::around(
                    [],
                    Size::from((1920.0, 1080.0)),
                    pt(3000.0, -500.0)
                )),
                [2040.0, -1040.0, 3960.0, 40.0]
            );
            assert_eq!(
                edges(CanvasBounds::around(
                    [],
                    Size::from((5.0, 3.0)),
                    pt(0.0, 0.0)
                )),
                edges(CanvasBounds::fixed(5.0, 3.0))
            );
        }

        #[test]
        fn a_box_grows_only_on_the_axis_short_of_the_minimum() {
            let wide = rect(-1500.0, 0.0, 3000.0, 300.0);
            assert_eq!(
                edges(CanvasBounds::around(
                    [wide],
                    Size::from((1920.0, 1080.0)),
                    pt(0.0, 0.0)
                )),
                [-1500.0, -390.0, 1500.0, 690.0]
            );
            let apart = [
                rect(-3000.0, -2000.0, 10.0, 10.0),
                rect(2990.0, 1990.0, 10.0, 10.0),
            ];
            assert_eq!(
                edges(CanvasBounds::around(
                    apart,
                    Size::from((1920.0, 1080.0)),
                    pt(0.0, 0.0)
                )),
                [-3000.0, -2000.0, 3000.0, 2000.0]
            );
        }

        #[test]
        fn a_point_counts_as_the_smallest_whole_pixel_rect_holding_it() {
            let whole_rect_of = |x, y| {
                let r = CanvasBounds::whole_pixel_rect(pt(x, y));
                [r.loc.x, r.loc.y, r.loc.x + r.size.w, r.loc.y + r.size.h]
            };

            assert_eq!(whole_rect_of(2.4, 7.6), [2.0, 7.0, 3.0, 8.0]);
            assert_eq!(whole_rect_of(-2.4, -7.6), [-3.0, -8.0, -2.0, -7.0]);
            assert_eq!(whole_rect_of(5.0, -3.0), [5.0, -3.0, 5.0, -3.0]);
        }

        #[test]
        fn a_union_holds_both() {
            let a = CanvasBounds::fixed(100.0, 100.0);
            let b = CanvasBounds::around(
                [rect(500.0, -20.0, 10.0, 10.0)],
                Size::default(),
                pt(0.0, 0.0),
            );
            assert_eq!(edges(a.union(b)), [-50.0, -50.0, 510.0, 50.0]);
            assert_eq!(a.union(b), b.union(a));
        }

        #[test]
        fn a_fixed_canvas_lies_around_the_origin_with_an_odd_pixel_right_and_down() {
            assert_eq!(
                edges(CanvasBounds::fixed(4000.0, 3000.0)),
                [-2000.0, -1500.0, 2000.0, 1500.0]
            );
            assert_eq!(edges(CanvasBounds::fixed(5.0, 3.0)), [-2.0, -1.0, 3.0, 2.0]);
            assert_eq!(edges(CanvasBounds::fixed(1.0, 1.0)), [0.0, 0.0, 1.0, 1.0]);
        }

        #[test]
        fn a_canvas_near_the_position_limit_keeps_whole_edges_and_stops_exactly() {
            let odd = 8_999_999_999_999_999.0;
            let b = CanvasBounds::fixed(odd, 9e15);
            assert_eq!(
                edges(b),
                [-4_499_999_999_999_999.0, -4.5e15, 4.5e15, 4.5e15]
            );
            assert_eq!(inward(b.left, b.right, 4.5e15 - 10.0, 4.6e15), 4.5e15);
            assert_eq!(inward(b.top, b.bottom, 0.0, -4.6e15), -4.5e15);
            assert_eq!(
                b.inward_frame(
                    pt(4.5e15 - 5000.0, 0.0),
                    pt(4.5e15, 0.0),
                    Size::from((1000.0, 600.0))
                ),
                pt(4.5e15 - 1000.0, 0.0)
            );
        }

        #[test]
        fn a_point_stops_on_the_edge_and_one_outside_moves_only_inward() {
            let b = CanvasBounds::fixed(4000.0, 3000.0);
            assert_eq!(inward(b.left, b.right, 0.0, 5000.0), 2000.0);
            assert_eq!(inward(b.top, b.bottom, 0.0, -9000.0), -1500.0);
            let outside = 3000.0;
            assert_eq!(inward(b.left, b.right, outside, 3500.0), outside);
            assert_eq!(inward(b.left, b.right, outside, 2500.0), 2500.0);
            assert_eq!(inward(b.left, b.right, outside, -5000.0), -2000.0);
        }

        #[test]
        fn a_frame_stops_flush_and_one_wider_than_the_canvas_keeps_its_left_edge() {
            let b = CanvasBounds::fixed(4000.0, 3000.0);
            let frame = Size::from((800.0, 600.0));
            assert_eq!(
                b.inward_frame(pt(0.0, 0.0), pt(5000.0, 5000.0), frame),
                pt(1200.0, 900.0)
            );
            assert_eq!(
                b.inward_frame(pt(0.0, 0.0), pt(-5000.0, -5000.0), frame),
                pt(-2000.0, -1500.0)
            );

            let wide = Size::from((5000.0, 600.0));
            for want in [-3000.0, -1000.0, 0.0, 3000.0] {
                assert_eq!(
                    b.inward_frame(pt(-2000.0, 0.0), pt(want, 0.0), wide).x,
                    -2000.0,
                    "want {want}"
                );
            }
            assert_eq!(
                b.inward_frame(pt(500.0, 0.0), pt(600.0, 0.0), wide).x,
                500.0
            );
            assert_eq!(
                b.inward_frame(pt(500.0, 0.0), pt(-3000.0, 0.0), wide).x,
                -2000.0
            );
            assert_eq!(
                b.inward_frame(pt(-2500.0, 0.0), pt(0.0, 0.0), wide).x,
                -2000.0
            );
        }

        #[test]
        fn the_edges_are_inside_and_an_outside_point_has_a_nearest_inside_one() {
            let b = CanvasBounds::fixed(4000.0, 3000.0);
            assert!(b.contains(pt(-2000.0, 1500.0)));
            assert!(b.contains(pt(2000.0, -1500.0)));
            assert!(!b.contains(pt(2000.5, 0.0)));
            assert!(!b.contains(pt(0.0, -1501.0)));
            assert_eq!(b.nearest_inside(pt(9000.0, 100.0)), pt(2000.0, 100.0));
            assert_eq!(b.nearest_inside(pt(-9000.0, -9000.0)), pt(-2000.0, -1500.0));
            assert_eq!(b.nearest_inside(pt(10.0, 20.0)), pt(10.0, 20.0));
        }

        #[test]
        fn the_rule_form_is_a_windows_centre_y_up_and_size() {
            assert_eq!(
                CanvasBounds::fixed(4000.0, 3000.0).to_rule(),
                ([0, 0], [4000, 3000])
            );
            assert_eq!(CanvasBounds::fixed(5.0, 3.0).to_rule(), ([0, 0], [5, 3]));
            let off_centre = CanvasBounds {
                left: 100.0,
                top: -300.0,
                right: 401.0,
                bottom: -100.0,
            };
            let window = internal_to_rule(loc(100.0, -300.0), Size::from((301, 200)));
            assert_eq!(off_centre.to_rule(), ([window.0, window.1], [301, 200]));
            assert_eq!(window, (250, 200));
            let far = CanvasBounds::fixed(9e15, 9e15).to_rule();
            assert_eq!(
                far,
                ([0, 0], [9_000_000_000_000_000, 9_000_000_000_000_000])
            );
        }
    }
}
