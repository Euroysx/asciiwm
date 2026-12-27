use std::time::Instant;

use smithay::output::Output;
use smithay::utils::{Logical, Point, Rectangle, Size};

use asciiwm::canvas::{CanvasBounds, Chrome, inward, is_finite_point};
use asciiwm::config::{CanvasSize, FocusPlacement};
use asciiwm::stage::StageElement;

use super::{AsciiWm, OutputState, StageWindow, output_logical_size, output_state};

impl AsciiWm {
    pub fn camera(&self) -> Point<f64, Logical> {
        self.active_output()
            .map(|o| output_state(&o).camera)
            .unwrap_or_default()
    }
    pub fn set_camera(&mut self, val: Point<f64, Logical>) {
        if let Some(o) = self.active_output() {
            self.set_camera_on(&o, val);
        }
    }

    pub fn set_camera_on(&mut self, output: &Output, val: Point<f64, Logical>) {
        if self.is_output_fullscreen(output) || !is_finite_point(val) {
            return;
        }
        output_state(output).camera = val;
    }
    pub fn zoom(&self) -> f64 {
        self.active_output()
            .map(|o| output_state(&o).zoom)
            .unwrap_or(1.0)
    }
    pub fn set_zoom(&mut self, val: f64) {
        if let Some(o) = self.active_output() {
            self.set_zoom_on(&o, val);
        }
    }

    pub fn set_zoom_on(&mut self, output: &Output, val: f64) {
        if self.is_output_fullscreen(output) {
            return;
        }
        output_state(output).zoom = val;
    }
    pub fn zoom_target(&self) -> Option<f64> {
        self.active_output()
            .and_then(|o| output_state(&o).zoom_target)
    }
    pub fn set_zoom_target(&mut self, val: Option<f64>) {
        if let Some(o) = self.active_output() {
            output_state(&o).zoom_target = val;
        }
    }
    pub fn set_zoom_animation_anchor(
        &mut self,
        canvas: Point<f64, Logical>,
        screen: Point<f64, Logical>,
    ) {
        if !is_finite_point(canvas) || !is_finite_point(screen) {
            return;
        }
        if let Some(o) = self.active_output() {
            output_state(&o).zoom_animation_anchor =
                Some(super::ZoomAnimationAnchor { canvas, screen });
        }
    }
    pub fn overview_return(&self) -> Option<(Point<f64, Logical>, f64)> {
        self.active_output()
            .and_then(|o| output_state(&o).overview_return)
    }
    pub fn set_overview_return(&mut self, val: Option<(Point<f64, Logical>, f64)>) {
        if let Some(o) = self.active_output() {
            output_state(&o).overview_return = val;
        }
    }
    #[cfg(test)]
    pub fn camera_target(&self) -> Option<Point<f64, Logical>> {
        self.active_output()
            .and_then(|o| output_state(&o).camera_target)
    }
    pub fn set_camera_target(&mut self, val: Option<Point<f64, Logical>>) {
        if val.is_some_and(|target| !is_finite_point(target)) {
            return;
        }
        if let Some(o) = self.active_output() {
            output_state(&o).camera_target = val;
        }
    }
    pub fn last_scroll_pan(&self) -> Option<Instant> {
        self.active_output()
            .and_then(|o| output_state(&o).last_scroll_pan)
    }
    pub fn set_last_scroll_pan(&mut self, val: Option<Instant>) {
        if let Some(o) = self.active_output() {
            output_state(&o).last_scroll_pan = val;
        }
    }
    pub fn set_panning(&mut self, val: bool) {
        if let Some(o) = self.active_output() {
            output_state(&o).panning = val;
        }
    }

    pub fn with_output_state<R>(&mut self, f: impl FnOnce(&mut OutputState) -> R) -> Option<R> {
        let output = self.active_output()?;
        let mut guard = output_state(&output);
        Some(f(&mut guard))
    }

    pub fn get_viewport_size(&self) -> Size<i32, Logical> {
        self.active_output()
            .map(|o| output_logical_size(&o))
            .unwrap_or((1, 1).into())
    }

    pub fn get_usable_area(&self) -> Rectangle<i32, Logical> {
        self.active_output()
            .map(|o| self.usable_area_on(&o))
            .unwrap_or_else(|| Rectangle::new((0, 0).into(), (1, 1).into()))
    }

    pub fn usable_area_on(&self, output: &Output) -> Rectangle<i32, Logical> {
        smithay::desktop::layer_map_for_output(output).non_exclusive_zone()
    }

    pub fn usable_center_screen(&self) -> Point<f64, Logical> {
        self.active_output()
            .map(|o| self.usable_center_screen_on(&o))
            .unwrap_or_else(|| Point::from((0.5, 0.5)))
    }

    pub fn usable_center_screen_on(&self, output: &Output) -> Point<f64, Logical> {
        let usable = smithay::desktop::layer_map_for_output(output).non_exclusive_zone();
        Point::from((
            usable.loc.x as f64 + usable.size.w as f64 / 2.0,
            usable.loc.y as f64 + usable.size.h as f64 / 2.0,
        ))
    }

    pub fn focus_placement_on(&self, output: &Output) -> FocusPlacement {
        self.config
            .output_config(&output.name())
            .and_then(|c| c.focus_placement)
            .unwrap_or(self.config.focus_placement)
    }

    pub fn align_point_on(
        &self,
        output: &Output,
        chrome: Chrome,
        content: Size<i32, Logical>,
        zoom: f64,
    ) -> Point<f64, Logical> {
        let frame = chrome.frame_size(content);
        let usable = self.usable_area_on(output);
        let center = Point::from((
            usable.loc.x as f64 + usable.size.w as f64 / 2.0,
            usable.loc.y as f64 + usable.size.h as f64 / 2.0,
        ));
        let (pull_x, pull_y) = self.focus_placement_on(output).pull();
        if (pull_x, pull_y) == (0, 0) {
            return center;
        }
        let inset = self.config.outer_frame_inset(&output.name(), chrome.border) * zoom;
        let placed = [
            (pull_x, usable.loc.x, usable.size.w, frame.w, center.x),
            (pull_y, usable.loc.y, usable.size.h, frame.h, center.y),
        ]
        .map(|(pull, low, span, frame_extent, axis_center)| {
            let (low, span) = (low as f64, span as f64);
            let extent = frame_extent as f64 * zoom;
            if extent + 2.0 * inset > span {
                return axis_center;
            }
            match pull {
                -1 => low + inset + extent / 2.0,
                1 => low + span - inset - extent / 2.0,
                _ => axis_center,
            }
        });
        Point::from((placed[0], placed[1]))
    }

    pub(crate) fn set_camera_anchor(
        &mut self,
        output: &Output,
        anchor_canvas: Point<f64, Logical>,
        anchor_screen: Point<f64, Logical>,
        zoom: f64,
    ) {
        let target = Point::from((
            anchor_canvas.x - anchor_screen.x / zoom,
            anchor_canvas.y - anchor_screen.y / zoom,
        ));
        if ![anchor_canvas, anchor_screen, target]
            .into_iter()
            .all(is_finite_point)
        {
            return;
        }
        let mut os = crate::state::output_state(output);
        os.overview_return = None;
        os.momentum.stop();
        os.camera_target = Some(target);
        os.zoom_animation_anchor = Some(crate::state::ZoomAnimationAnchor {
            canvas: anchor_canvas,
            screen: anchor_screen,
        });
        os.zoom_target = Some(zoom);
    }

    pub(crate) fn canvas_bounds(&self) -> Option<CanvasBounds> {
        self.canvas_bounds_connecting(None)
    }

    pub(crate) fn canvas_bounds_connecting(
        &self,
        connecting: Option<Size<i32, Logical>>,
    ) -> Option<CanvasBounds> {
        match self.config.canvas_size {
            CanvasSize::Fixed(rect) => Some(rect),
            CanvasSize::Windows => Some(self.windows_box(connecting)),
            CanvasSize::Infinite => None,
        }
    }

    pub(crate) fn hand_camera(
        &self,
        from: (Point<f64, Logical>, f64),
        want: Point<f64, Logical>,
        zoom: f64,
    ) -> Point<f64, Logical> {
        match self.active_output() {
            Some(output) => self.hand_camera_on(&output, from, want, zoom),
            None => want,
        }
    }

    pub(crate) fn hand_camera_on(
        &self,
        output: &Output,
        from: (Point<f64, Logical>, f64),
        want: Point<f64, Logical>,
        zoom: f64,
    ) -> Point<f64, Logical> {
        let Some(rect) = self.canvas_bounds() else {
            return want;
        };
        let u = self.usable_center_screen_on(output);
        let (cur, from_zoom) = from;
        let axis = |lo: f64, hi: f64, u: f64, cur: f64, want: f64| {
            let shift = u / zoom;
            let cur = cur + (u / from_zoom - shift);
            inward(lo - shift, hi - shift, cur, want)
        };
        Point::from((
            axis(rect.left, rect.right, u.x, cur.x, want.x),
            axis(rect.top, rect.bottom, u.y, cur.y, want.y),
        ))
    }

    pub(crate) fn landing_view(&self) -> (Point<f64, Logical>, f64) {
        match self.active_output() {
            Some(output) => self.landing_view_on(&output),
            None => (self.camera(), self.zoom()),
        }
    }

    pub(crate) fn landing_view_on(&self, output: &Output) -> (Point<f64, Logical>, f64) {
        let os = output_state(output);
        let zoom = os.zoom_target.unwrap_or(os.zoom);
        let camera = match os.zoom_animation_anchor {
            Some(anchor) => asciiwm::canvas::zoom_anchor_camera(anchor.canvas, anchor.screen, zoom),
            None => os.camera_target.unwrap_or(os.camera),
        };
        (camera, zoom)
    }

    pub fn viewport_center_canvas(&self) -> Point<f64, Logical> {
        let vc = self.usable_center_screen();
        let camera = self.camera();
        let zoom = self.zoom();
        Point::from((camera.x + vc.x / zoom, camera.y + vc.y / zoom))
    }

    pub fn window_visible_at_least<W>(&self, window: &W, threshold: f64) -> bool
    where
        W: StageElement,
        StageWindow: PartialEq<W>,
    {
        self.active_output()
            .is_some_and(|o| self.window_visible_at_least_on(window, &o, threshold))
    }

    pub fn window_visible_at_least_at<W>(
        &self,
        window: &W,
        camera: Point<f64, Logical>,
        zoom: f64,
        threshold: f64,
    ) -> bool
    where
        W: StageElement,
        StageWindow: PartialEq<W>,
    {
        let Some(loc) = self.stage.position_of(window) else {
            return false;
        };
        asciiwm::canvas::visible_fraction(
            loc,
            StageElement::size(window),
            camera,
            self.get_viewport_size(),
            zoom,
        ) >= threshold
    }

    pub fn window_visible_at_least_on<W>(&self, window: &W, output: &Output, threshold: f64) -> bool
    where
        W: StageElement,
        StageWindow: PartialEq<W>,
    {
        let Some(loc) = self.stage.position_of(window) else {
            return false;
        };
        let os = output_state(output);
        asciiwm::canvas::visible_fraction(
            loc,
            StageElement::size(window),
            os.camera,
            output_logical_size(output),
            os.zoom,
        ) >= threshold
    }
}
