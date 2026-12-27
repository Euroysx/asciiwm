use smithay::desktop::Window;
use smithay::utils::{Logical, Point, Rectangle, Size};

use asciiwm::canvas::{CanvasBounds, CanvasLoc, Chrome, content_to_rule, inward, rule_to_content};
use asciiwm::config::CanvasSize;
use asciiwm::layout::snap::SnapRect;

use super::{AsciiWm, StageWindow, resize_constraints};

pub(crate) fn frame_of(chrome: Chrome, size: Size<i32, Logical>) -> Rectangle<f64, Logical> {
    Rectangle::new(
        Point::<i32, Logical>::from((-chrome.border, -(chrome.bar + chrome.border))).to_f64(),
        chrome.frame_size(size).to_f64(),
    )
}

fn inward_loc(
    rect: CanvasBounds,
    cur: Point<f64, Logical>,
    want: CanvasLoc,
    frame: Rectangle<f64, Logical>,
) -> CanvasLoc {
    CanvasLoc::rounded(rect.inward_frame(cur, want.to_f64() + frame.loc, frame.size) - frame.loc)
}

impl AsciiWm {
    pub(crate) fn fence_bounds(&self) -> Option<CanvasBounds> {
        match self.config.canvas_size {
            CanvasSize::Fixed(rect) => Some(rect),
            CanvasSize::Infinite | CanvasSize::Windows => None,
        }
    }

    pub(crate) fn fenced(
        &self,
        cur: CanvasLoc,
        want: CanvasLoc,
        frame: Rectangle<f64, Logical>,
    ) -> CanvasLoc {
        match self.fence_bounds() {
            Some(rect) => inward_loc(rect, cur.to_f64() + frame.loc, want, frame),
            None => want,
        }
    }

    pub(crate) fn fenced_new(&self, want: CanvasLoc, frame: Rectangle<f64, Logical>) -> CanvasLoc {
        match self.fence_bounds() {
            Some(rect) => inward_loc(rect, Point::from((rect.left, rect.top)), want, frame),
            None => want,
        }
    }

    pub(crate) fn frame_fits(&self, loc: CanvasLoc, frame: Rectangle<f64, Logical>) -> bool {
        self.fenced_new(loc, frame) == loc
    }

    pub(crate) fn fenced_rule_point(
        &self,
        cur: Option<CanvasLoc>,
        (x, y): (i64, i64),
        size: Size<i32, Logical>,
        chrome: Chrome,
    ) -> (CanvasLoc, (i64, i64)) {
        let want = rule_to_content(x, y, size, chrome);
        let loc = cur.map_or(want, |cur| self.fenced(cur, want, frame_of(chrome, size)));
        let point = if loc == want {
            (x, y)
        } else {
            content_to_rule(loc, size, chrome)
        };
        (loc, point)
    }

    pub(crate) fn element_frame(
        &self,
        element: &StageWindow,
        size: Size<i32, Logical>,
    ) -> Rectangle<f64, Logical> {
        frame_of(self.element_chrome(element), size)
    }

    pub(crate) fn fenced_drag(
        &self,
        primary: &StageWindow,
        members: &[(StageWindow, Point<f64, Logical>)],
        want: CanvasLoc,
    ) -> CanvasLoc {
        let Some(cur) = self
            .fence_bounds()
            .and_then(|_| self.stage.position_of(primary))
        else {
            return want;
        };
        let frame = members.iter().fold(
            self.element_frame(primary, primary.geometry().size),
            |frame, (member, offset)| {
                let mut member_frame = self.element_frame(member, member.geometry().size);
                member_frame.loc += *offset;
                frame.merge(member_frame)
            },
        );
        self.fenced(cur, want, frame)
    }

    pub(crate) fn fenced_resize(
        &self,
        element: &StageWindow,
        previous: Size<i32, Logical>,
        size: Size<i32, Logical>,
        loc: CanvasLoc,
    ) -> (Size<i32, Logical>, CanvasLoc) {
        let (Some(rect), Some(cur)) = (self.fence_bounds(), self.stage.position_of(element)) else {
            return (size, loc);
        };
        let chrome = self.element_chrome(element);
        let edges = |loc: CanvasLoc, size| {
            let frame = frame_of(chrome, size);
            let tl = loc.to_f64() + frame.loc;
            (tl.x, tl.y, tl.x + frame.size.w, tl.y + frame.size.h)
        };
        let (l0, t0, r0, b0) = edges(cur, previous);
        let (l1, t1, r1, b1) = edges(loc, size);
        let (l, r) = (
            inward(rect.left, rect.right, l0, l1),
            inward(rect.left, rect.right, r0, r1),
        );
        let (t, b) = (
            inward(rect.top, rect.bottom, t0, t1),
            inward(rect.top, rect.bottom, b0, b1),
        );
        if (l, t, r, b) == (l1, t1, r1, b1) {
            return (size, loc);
        }
        let min = resize_constraints(element, chrome).min;
        let fenced = chrome.content_size(Size::from(((r - l) as i32, (b - t) as i32)));
        let size = Size::from((
            if (l, r) == (l1, r1) {
                size.w
            } else {
                fenced.w.max(min.w).max(1)
            },
            if (t, b) == (t1, b1) {
                size.h
            } else {
                fenced.h.max(min.h).max(1)
            },
        ));
        (
            size,
            chrome.content_loc(CanvasLoc::rounded(Point::from((l, t)))),
        )
    }

    pub(crate) fn cluster_push_fits(&self, window: &Window, from: SnapRect, to: SnapRect) -> bool {
        let Some(rect) = self.fence_bounds() else {
            return true;
        };
        let mut layout = self.all_windows_with_snap_rects();
        #[allow(clippy::mutable_key_type)]
        let plan = self.cluster_shift_plan(window, from, to, &mut layout);
        layout.iter().all(|(member, moved)| {
            let Some(shift) = plan.get(member) else {
                return true;
            };
            let want = Point::from((moved.x_low, moved.y_low));
            let size = Size::from((moved.x_high - moved.x_low, moved.y_high - moved.y_low));
            rect.inward_frame(want - shift.to_f64(), want, size) == want
        })
    }
}
