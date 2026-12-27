use std::collections::HashMap;

use smithay::{
    desktop::Window,
    reexports::wayland_server::Resource,
    utils::{Logical, Point, Size},
    wayland::seat::WaylandFocus,
};

use super::fence::frame_of;
use super::{AsciiWm, PendingView, StageWindow, ZoomAnimationAnchor, output_state};
use asciiwm::canvas::CanvasLoc;
use asciiwm::config;
use asciiwm::stage::{ElementId, FitPush, FitSaved};
use asciiwm::window_ext::WindowExt;

pub(super) fn snap_rect_at(
    loc: CanvasLoc,
    size: Size<i32, Logical>,
    bar: i32,
    border_width: i32,
) -> asciiwm::layout::snap::SnapRect {
    let bw = border_width as f64;
    asciiwm::layout::snap::SnapRect {
        x_low: loc.x() - bw,
        x_high: loc.x() + size.w as f64 + bw,
        y_low: loc.y() - bar as f64 - bw,
        y_high: loc.y() + size.h as f64 + bw,
    }
}

fn edge_deltas(
    from: asciiwm::layout::snap::SnapRect,
    to: asciiwm::layout::snap::SnapRect,
) -> Option<(i32, i32, i32, i32)> {
    let deltas = (
        (to.x_low - from.x_low) as i32,
        (to.y_low - from.y_low) as i32,
        (to.x_high - from.x_high) as i32,
        (to.y_high - from.y_high) as i32,
    );
    (deltas != (0, 0, 0, 0)).then_some(deltas)
}

struct FitGeometry {
    new_loc: CanvasLoc,
    target_size: Size<i32, Logical>,
    target_camera: Point<f64, Logical>,
    anchor_canvas: Point<f64, Logical>,
    shift: Point<f64, Logical>,
}

impl AsciiWm {
    fn canvas_size_for_fit(&self, window: &Window) -> Size<i32, Logical> {
        let committed = window.geometry().size;
        if !self.stage.is_fit(window)
            && !self.stage.is_fill(window)
            && self.stage.restore_size(window) == Some(committed)
        {
            committed
        } else {
            super::configured_window_size(window)
        }
    }

    pub(super) fn own_size(&self, window: &Window) -> Size<i32, Logical> {
        self.stage
            .own_size(window)
            .unwrap_or_else(|| window.geometry().size)
    }

    fn compute_fit_geometry(&self, window: &Window) -> FitGeometry {
        let usable = self.get_usable_area();
        let chrome = self.element_chrome(window);
        let border = chrome.border;
        let target_size = chrome.content_size(Size::from((
            usable.size.w + 2 * border,
            usable.size.h + 2 * border,
        )));
        let usable_center_x = usable.loc.x as f64 + usable.size.w as f64 / 2.0;
        let usable_center_y = usable.loc.y as f64 + usable.size.h as f64 / 2.0;
        let bar = f64::from(chrome.bar);
        let own_size = self.canvas_size_for_fit(window);
        let position = self.stage.position_of(window);
        let visual_center = position
            .map(|loc| super::visual_frame_center(loc, own_size, bar))
            .unwrap_or_default();
        let mut target_camera = Point::from((
            (visual_center.x - usable_center_x).round(),
            (visual_center.y - usable_center_y).round(),
        ));
        let fit_loc = |camera: Point<f64, Logical>| {
            chrome.content_loc(
                CanvasLoc::rounded(camera)
                    + Point::from((usable.loc.x - border, usable.loc.y - border)),
            )
        };
        let inside = position.is_some_and(|loc| self.frame_fits(loc, frame_of(chrome, own_size)));
        let want = fit_loc(target_camera);
        let fence_shift = if inside {
            self.fenced_new(want, frame_of(chrome, target_size)) - want
        } else {
            Point::default()
        };
        if fence_shift != Point::default() {
            target_camera += fence_shift;
        }
        let new_loc = fit_loc(target_camera);
        FitGeometry {
            new_loc,
            target_size,
            target_camera,
            anchor_canvas: Point::from((
                target_camera.x + usable_center_x,
                target_camera.y + usable_center_y,
            )),
            shift: super::visual_frame_center(new_loc, target_size, bar) - visual_center,
        }
    }

    pub fn fit_window(&mut self, window: &Window) {
        let Some(wl_surface) = window.wl_surface() else {
            return;
        };
        if self.is_pinned(window)
            || config::applied_rule(&wl_surface).is_some_and(|r| r.is_widget())
        {
            return;
        }
        self.record_drawn_size(window);

        let current_size = self.own_size(window);

        let FitGeometry {
            new_loc,
            target_size,
            target_camera,
            anchor_canvas,
            shift,
        } = self.compute_fit_geometry(window);
        let shift = shift
            + self
                .stage
                .fit_saved(window)
                .map_or_else(Point::default, |s| s.shift);

        self.drop_owed_recenter(window);

        let generation_before = self
            .stage
            .id_of(window)
            .and_then(|id| self.window_animations.generation_of(id));

        self.animate_window_geometry(window, target_size, Some(new_loc));
        window.enter_fit_configure(target_size);
        self.map_window(window.clone(), new_loc, false);
        self.stage.set_fit(
            window,
            FitSaved {
                size: current_size,
                shift,
            },
        );

        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        self.raise_and_focus(window, serial);
        self.hover_follows_camera = false;
        self.set_overview_return(None);
        let anchor = ZoomAnimationAnchor {
            canvas: anchor_canvas,
            screen: self.usable_center_screen(),
        };
        let frozen = self.stage.id_of(window).filter(|id| {
            self.window_animations.generation_of(*id) != generation_before
                && self.window_animations.start_held(*id)
        });
        let Some(output) = self.active_output() else {
            return;
        };
        self.window_animations.drop_pending_views_on(&output.name());
        self.deferred_views.remove(&output.name());
        let Some(id) = frozen else {
            let mut os = output_state(&output);
            os.momentum.stop();
            os.zoom_animation_anchor = Some(anchor);
            os.camera_target = Some(target_camera);
            os.zoom_target = Some(1.0);
            return;
        };
        self.cancel_animations_on(&output);
        let (staged_camera, staged_zoom) = {
            let os = output_state(&output);
            (os.camera, os.zoom)
        };
        self.window_animations.stage_pending_view(
            id,
            PendingView {
                output: output.name(),
                camera: target_camera,
                zoom: 1.0,
                anchor,
                staged_camera,
                staged_zoom,
            },
        );
    }

    pub fn unfit_window(&mut self, window: &Window) {
        if window.wl_surface().is_none() {
            return;
        }

        let Some(FitSaved {
            size: saved_size,
            shift,
        }) = self.stage.take_fit_saved(window)
        else {
            return;
        };

        let center = self.window_visual_center(window).unwrap_or_default() - shift;
        let bar = self.window_ssd_bar(window);
        let new_loc = super::frame_loc_for_center(center, saved_size, bar);

        self.animate_window_geometry(window, saved_size, None);
        window.exit_fit_configure(saved_size);
        self.establish_exit_placement(
            &StageWindow::Client(window.clone()),
            new_loc,
            saved_size,
            Some(center),
            true,
        );
    }

    pub fn toggle_fit_window(&mut self, window: &Window) {
        if self.stage.is_fit(window) {
            self.unfit_window(window);
        } else {
            self.fit_window(window);
        }
    }

    #[allow(clippy::mutable_key_type)]
    fn snap_rects_with_primary(
        &self,
        primary: &StageWindow,
        rect: asciiwm::layout::snap::SnapRect,
    ) -> Vec<(StageWindow, asciiwm::layout::snap::SnapRect)> {
        let mut rects = self.all_windows_with_snap_rects();
        if let Some((_, r)) = rects.iter_mut().find(|(w, _)| w == primary) {
            *r = rect;
        }
        rects
    }

    fn shift_cluster_around_primary(
        &mut self,
        primary: &Window,
        old_rect: asciiwm::layout::snap::SnapRect,
        new_rect: asciiwm::layout::snap::SnapRect,
    ) {
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;

        let Some((dx_left, dy_top, dx_right, dy_bottom)) = edge_deltas(old_rect, new_rect) else {
            return;
        };

        let primary = StageWindow::Client(primary.clone());

        let old_size = Size::from((
            (old_rect.x_high - old_rect.x_low) as i32,
            (old_rect.y_high - old_rect.y_low) as i32,
        ));
        let gap = self.config.snap_gap;


        let mut br = self.cluster_snapshot_for_resize_with_rects(
            &primary,
            xdg_toplevel::ResizeEdge::BottomRight,
            &self.snap_rects_with_primary(&primary, old_rect),
        );
        br.apply_member_shifts(
            &mut self.stage,
            &mut self.pending_recenter,
            &primary,
            old_size,
            old_size.w + dx_right,
            old_size.h + dy_bottom,
            gap,
        );

        let mut tl = self.cluster_snapshot_for_resize_with_rects(
            &primary,
            xdg_toplevel::ResizeEdge::TopLeft,
            &self.snap_rects_with_primary(&primary, old_rect),
        );
        tl.apply_member_shifts(
            &mut self.stage,
            &mut self.pending_recenter,
            &primary,
            old_size,
            old_size.w - dx_left,
            old_size.h - dy_top,
            gap,
        );
        self.raise_covered_front_windows();
    }

    #[allow(clippy::mutable_key_type)]
    pub(super) fn cluster_shift_plan(
        &self,
        window: &Window,
        from: asciiwm::layout::snap::SnapRect,
        to: asciiwm::layout::snap::SnapRect,
        layout: &mut Vec<(StageWindow, asciiwm::layout::snap::SnapRect)>,
    ) -> HashMap<StageWindow, Point<i32, Logical>> {
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge;

        let primary = StageWindow::Client(window.clone());
        let framed = match layout.iter_mut().find(|(w, _)| *w == primary) {
            Some((_, r)) => {
                *r = from;
                true
            }
            None => {
                layout.push((primary.clone(), from));
                false
            }
        };
        let mut plan: HashMap<StageWindow, Point<i32, Logical>> = HashMap::new();
        if let Some((dx_left, dy_top, dx_right, dy_bottom)) = edge_deltas(from, to) {
            let gap = self.config.snap_gap;
            for (edge, width_delta, height_delta) in [
                (ResizeEdge::BottomRight, dx_right, dy_bottom),
                (ResizeEdge::TopLeft, -dx_left, -dy_top),
            ] {
                let mut snapshot =
                    self.cluster_snapshot_for_resize_with_rects(&primary, edge, layout);
                let shifts = snapshot.compute_shifts(&self.stage, width_delta, height_delta, gap);
                for (i, (dx, dy)) in shifts {
                    let Some(member) = snapshot.members[i].window.resolve(&self.stage) else {
                        continue;
                    };
                    if let Some((_, r)) = layout.iter_mut().find(|(w, _)| *w == member) {
                        r.x_low += dx as f64;
                        r.x_high += dx as f64;
                        r.y_low += dy as f64;
                        r.y_high += dy as f64;
                    }
                    *plan.entry(member).or_default() += Point::from((dx, dy));
                }
            }
        }
        if framed {
            if let Some((_, r)) = layout.iter_mut().find(|(w, _)| *w == primary) {
                *r = to;
            }
        } else {
            layout.retain(|(w, _)| *w != primary);
        }
        plan.retain(|_, shift| *shift != Point::default());
        plan
    }

    pub fn fit_window_snapped(&mut self, window: &Window) {
        let Some(wl_surface) = window.wl_surface() else {
            return;
        };
        if self.is_pinned(window)
            || config::applied_rule(&wl_surface).is_some_and(|r| r.is_widget())
        {
            return;
        }
        let Some(old_loc) = self.stage.position_of(window) else {
            return;
        };
        let old_size = self.canvas_size_for_fit(window);
        let bar = self.window_ssd_bar(window);
        let bw = self.window_border_width(&wl_surface);
        let fit = self.compute_fit_geometry(window);
        let old_rect = snap_rect_at(old_loc, old_size, bar, bw);
        let new_rect = snap_rect_at(fit.new_loc, fit.target_size, bar, bw);
        if !self.cluster_push_fits(window, old_rect, new_rect) {
            self.fit_window(window);
            return;
        }
        let primary_id = self.stage.id_of(window);
        let pushed = self.shift_fit_cluster(window, old_rect, new_rect, primary_id);
        self.fit_window(window);
        if pushed {
            self.stage.set_fit_push(
                window,
                FitPush {
                    fitted: new_rect,
                    home: old_rect,
                },
            );
        }
        self.stable_snap_rects.insert(wl_surface.id(), new_rect);
    }

    pub fn unfit_window_snapped(&mut self, window: &Window) {
        let Some(wl_surface) = window.wl_surface() else {
            return;
        };
        let Some(FitSaved {
            size: saved_size,
            shift,
        }) = self.stage.fit_saved(window)
        else {
            return;
        };
        let Some(old_loc) = self.stage.position_of(window) else {
            return;
        };
        let old_size = super::configured_window_size(window);
        let bar = self.window_ssd_bar(window);
        let bw = self.window_border_width(&wl_surface);
        let center = self.window_visual_center(window).unwrap_or_default() - shift;
        let new_loc = super::frame_loc_for_center(center, saved_size, bar);
        let old_rect = snap_rect_at(old_loc, old_size, bar, bw);
        let new_rect = snap_rect_at(new_loc, saved_size, bar, bw);
        let primary_id = self.stage.id_of(window);
        self.shift_fit_cluster(window, old_rect, new_rect, primary_id);
        self.unfit_window(window);
    }

    pub(crate) fn release_fit_push(&mut self, window: &Window) {
        if let Some(push) = self.stage.fit_push(window) {
            self.shift_fit_cluster(window, push.fitted, push.home, None);
        }
    }

    pub(crate) fn shift_fit_cluster(
        &mut self,
        window: &Window,
        from: asciiwm::layout::snap::SnapRect,
        to: asciiwm::layout::snap::SnapRect,
        waits_for: Option<ElementId>,
    ) -> bool {
        let primary = StageWindow::Client(window.clone());
        #[allow(clippy::mutable_key_type)]
        let cluster_members: Vec<StageWindow> = {
            let rects = self.snap_rects_with_primary(&primary, from);
            asciiwm::layout::cluster::cluster_of(&primary, &rects, self.config.snap_gap)
                .into_iter()
                .filter(|w| w != window)
                .collect()
        };
        let old_member_locs = self.cluster_member_positions(&cluster_members);
        self.shift_cluster_around_primary(window, from, to);
        let pushed = old_member_locs
            .iter()
            .any(|(member, old_loc)| self.stage.position_of(member) != Some(*old_loc));
        self.animate_cluster_shift(old_member_locs, waits_for);
        for member in &cluster_members {
            self.refresh_stable_snap_rect(member);
        }
        pushed
    }

    fn cluster_member_positions(&self, members: &[StageWindow]) -> Vec<(StageWindow, CanvasLoc)> {
        members
            .iter()
            .filter_map(|m| Some((m.clone(), self.stage.position_of(m)?)))
            .collect()
    }

    fn animate_cluster_shift(
        &mut self,
        old_locs: Vec<(StageWindow, CanvasLoc)>,
        primary: Option<ElementId>,
    ) {
        for (member, old_loc) in old_locs {
            if self.stage.position_of(&member) != Some(old_loc) {
                self.animate_element_move_from(&member, old_loc, primary);
            }
        }
    }

    pub fn toggle_fit_window_snapped(&mut self, window: &Window) {
        if self.stage.is_fit(window) {
            self.unfit_window_snapped(window);
        } else {
            self.fit_window_snapped(window);
        }
    }

    pub fn decoration_toggle_fit(&mut self, window: &Window) {
        if self.config.decoration_fit_snapped {
            self.toggle_fit_window_snapped(window);
        } else {
            self.toggle_fit_window(window);
        }
    }

    pub fn decoration_fit(&mut self, window: &Window) {
        if self.is_window_fullscreen(window) {
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_configure();
            }
            return;
        }
        if self.config.decoration_fit_snapped {
            self.fit_window_snapped(window);
        } else {
            self.fit_window(window);
        }
    }

    pub fn decoration_unfit(&mut self, window: &Window) {
        if self.is_window_fullscreen(window) {
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_configure();
            }
            return;
        }
        if self.config.decoration_fit_snapped {
            self.unfit_window_snapped(window);
        } else {
            self.unfit_window(window);
        }
    }
}
