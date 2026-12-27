use smithay::{
    desktop::Window,
    output::Output,
    reexports::wayland_server::Resource,
    utils::{Logical, Point, Size},
    wayland::seat::WaylandFocus,
};

use super::{AsciiWm, StageWindow, output_state};
use crate::grabs::SizeConstraints;
use asciiwm::canvas::{CanvasLoc, NATIVE_ZOOM, NATIVE_ZOOM_NOISE, ScreenPos, screen_to_canvas};
use asciiwm::config;
use asciiwm::layout::snap::SnapRect;
use asciiwm::stage::FillSaved;

struct FillGeometry {
    new_loc: CanvasLoc,
    new_size: Size<i32, Logical>,
    in_place: bool,
    frame: SnapRect,
    viewport_bounds: SnapRect,
    viewport_output: String,
}

impl AsciiWm {
    pub(super) fn usable_canvas_bounds(&self, output: &Output) -> SnapRect {
        let usable = self.usable_area_on(output);
        let (camera, zoom) = {
            let os = output_state(output);
            (os.camera, os.zoom)
        };
        let top_left = screen_to_canvas(
            ScreenPos(Point::from((usable.loc.x as f64, usable.loc.y as f64))),
            camera,
            zoom,
        )
        .0;
        let bottom_right = screen_to_canvas(
            ScreenPos(Point::from((
                (usable.loc.x + usable.size.w) as f64,
                (usable.loc.y + usable.size.h) as f64,
            ))),
            camera,
            zoom,
        )
        .0;
        SnapRect {
            x_low: top_left.x,
            x_high: bottom_right.x,
            y_low: top_left.y,
            y_high: bottom_right.y,
        }
    }

    fn compute_fill_geometry(&self, window: &Window) -> Option<FillGeometry> {
        let surface = window.wl_surface()?;
        let output = self.output_for_window(window)?;
        let bounds = self.usable_canvas_bounds(&output);

        #[allow(clippy::mutable_key_type)]
        let obstacles: Vec<SnapRect> = self
            .all_windows_with_snap_rects()
            .into_iter()
            .filter(|(w, _)| w != window)
            .map(|(_, r)| r)
            .collect();

        let bar = self.window_ssd_bar(window);
        let bw = self.window_border_width(&surface);

        let cur_size = super::configured_window_size(window);
        let cur_loc = self.stage.position_of(window)?;
        let current = super::fit::snap_rect_at(cur_loc, cur_size, bar, bw);
        let (output, bounds) = self
            .active_output()
            .map(|o| {
                let bounds = self.usable_canvas_bounds(&o);
                (o, bounds)
            })
            .filter(|(o, bounds)| {
                let inset = self.config.outer_frame_inset(&o.name(), bw);
                current.overlaps(&bounds.inset(inset))
            })
            .unwrap_or((output, bounds));
        let inflate = |v: i32, extra: i32| -> f64 { if v > 0 { (v + extra) as f64 } else { 0.0 } };
        let constraints = SizeConstraints::for_window(window);
        let min_size = (
            inflate(constraints.min.w, 2 * bw),
            inflate(constraints.min.h, 2 * bw + bar),
        );
        let max_size = (
            inflate(constraints.max.w, 2 * bw),
            inflate(constraints.max.h, 2 * bw + bar),
        );

        let inset = self.config.outer_frame_inset(&output.name(), bw);
        let room = match self.fence_bounds() {
            Some(rect)
                if self.frame_fits(
                    cur_loc,
                    super::fence::frame_of(self.element_chrome(window), cur_size),
                ) =>
            {
                SnapRect {
                    x_low: bounds.x_low.max(rect.left - inset),
                    x_high: bounds.x_high.min(rect.right + inset),
                    y_low: bounds.y_low.max(rect.top - inset),
                    y_high: bounds.y_high.min(rect.bottom + inset),
                }
            }
            _ => bounds,
        };
        let place = |max_size| {
            let filled = asciiwm::layout::fill::fill_rect(
                current,
                &obstacles,
                room,
                inset,
                self.config.snap_gap,
                min_size,
                max_size,
            )?;

            let bw = bw as f64;
            let bar = bar as f64;
            let new_size = Size::from((
                ((filled.x_high - filled.x_low - 2.0 * bw).round() as i32).max(1),
                ((filled.y_high - filled.y_low - 2.0 * bw - bar).round() as i32).max(1),
            ));
            let new_loc =
                CanvasLoc::rounded(Point::from((filled.x_low + bw, filled.y_low + bar + bw)));
            Some((filled, new_loc, new_size))
        };
        let (filled, new_loc, new_size) = place(max_size)?;

        let in_place = new_size == cur_size && new_loc == cur_loc;
        let held_back =
            || place((0.0, 0.0)).is_none_or(|(_, loc, size)| (loc, size) != (new_loc, new_size));
        if in_place && (self.stage.is_fit(window) || held_back()) {
            return None;
        }
        Some(FillGeometry {
            new_loc,
            new_size,
            in_place,
            frame: filled,
            viewport_bounds: bounds,
            viewport_output: output.name(),
        })
    }

    pub fn fill_window(&mut self, window: &Window) {
        let Some(wl_surface) = window.wl_surface() else {
            return;
        };
        if self.is_pinned(window)
            || config::applied_rule(&wl_surface).is_some_and(|r| r.is_widget())
        {
            return;
        }

        let Some(FillGeometry {
            new_loc,
            new_size,
            in_place,
            frame,
            viewport_bounds,
            viewport_output,
        }) = self.compute_fill_geometry(window)
        else {
            return;
        };

        let Some(saved_pos) = self.stage.position_of(window) else {
            return;
        };
        let (saved_pos, saved_size) = if in_place || self.stage.is_fill(window) {
            (saved_pos, super::configured_window_size(window))
        } else {
            let saved_size = self.own_size(window);
            let pre_fit = self.stage.fit_saved(window);
            let saved_pos = if let Some(pre_fit) = pre_fit {
                let bar = self.window_ssd_bar(window);
                let center = super::visual_frame_center(
                    saved_pos,
                    super::configured_window_size(window),
                    bar as f64,
                ) - pre_fit.shift;
                super::frame_loc_for_center(center, saved_size, bar)
            } else {
                saved_pos
            };
            (saved_pos, saved_size)
        };

        self.record_drawn_size(window);
        let settling = self.pending_recenter.contains_key(&wl_surface.id());
        self.drop_owed_recenter(window);

        if !in_place {
            self.animate_window_geometry(window, new_size, None);
            self.send_size_configure(window, new_size);
            self.map_window(window.clone(), new_loc, false);
        }
        self.stage.set_fill(
            window,
            saved_size,
            FillSaved {
                pre_fill_position: saved_pos,
                filled_size: new_size,
                viewport_bounds,
                viewport_output,
                filled_at: new_loc,
            },
        );
        if !in_place || settling {
            self.stable_snap_rects.insert(wl_surface.id(), frame);
        }
    }

    pub fn unfill_window(&mut self, window: &Window) {
        if window.wl_surface().is_none() {
            return;
        }
        let Some(FillSaved {
            pre_fill_position, ..
        }) = self.stage.take_fill_saved(window)
        else {
            return;
        };

        let pre_fill_size = self.own_size(window);
        self.animate_window_geometry(window, pre_fill_size, None);
        self.send_size_configure(window, pre_fill_size);

        self.establish_exit_placement(
            &StageWindow::Client(window.clone()),
            pre_fill_position,
            pre_fill_size,
            None,
            true,
        );
    }

    pub fn toggle_fill_window(&mut self, window: &Window) {
        if self.fill_changed_rect(window) {
            self.unfill_window(window);
        } else {
            self.fill_window(window);
        }
    }

    fn fill_changed_rect(&self, window: &Window) -> bool {
        self.stage.fill_saved(window).is_some_and(|saved| {
            saved.pre_fill_position != saved.filled_at
                || self.stage.own_size(window) != Some(super::configured_window_size(window))
        })
    }

    pub(super) fn fill_restore_view(
        &self,
        window: &Window,
        output: &Output,
    ) -> Option<(Point<f64, Logical>, f64)> {
        let saved = self.stage.fill_saved(window)?;

        if saved.viewport_output != output.name() {
            return None;
        }

        if self.stage.position_of(window) != Some(saved.filled_at) {
            return None;
        }

        let bounds_w = saved.viewport_bounds.x_high - saved.viewport_bounds.x_low;
        let bounds_h = saved.viewport_bounds.y_high - saved.viewport_bounds.y_low;
        if !(bounds_w > 0.0 && bounds_h > 0.0 && bounds_w.is_finite() && bounds_h.is_finite()) {
            return None;
        }

        let usable = self.usable_area_on(output);
        if usable.size.w <= 0 || usable.size.h <= 0 {
            return None;
        }
        let max_zoom = self.config.zoom_max;
        let zoom_x = usable.size.w as f64 / bounds_w;
        let zoom_y = usable.size.h as f64 / bounds_h;
        if (zoom_x - zoom_y).abs() > 1e-6 * zoom_x.max(zoom_y) {
            return None;
        }
        if zoom_x > max_zoom + 1e-9 {
            return None;
        }
        let zoom = if zoom_x <= NATIVE_ZOOM + NATIVE_ZOOM_NOISE {
            zoom_x.min(NATIVE_ZOOM)
        } else {
            zoom_x.min(max_zoom)
        };

        Some((
            Point::from((
                saved.viewport_bounds.x_low - usable.loc.x as f64 / zoom,
                saved.viewport_bounds.y_low - usable.loc.y as f64 / zoom,
            )),
            zoom,
        ))
    }
}
