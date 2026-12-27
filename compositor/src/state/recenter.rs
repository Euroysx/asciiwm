use smithay::desktop::Window;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Logical, Point, Size};
use smithay::wayland::seat::WaylandFocus;

use super::{AsciiWm, PendingRecenter, StageWindow};
use asciiwm::canvas::CanvasLoc;
use asciiwm::window_ext::WindowExt;

pub(crate) enum Settle {
    Corner,
    Centre(Point<f64, Logical>),
}

impl AsciiWm {
    pub(crate) fn user_moved(&mut self, element: &StageWindow, settle: Settle) {
        self.end_fill_and_reaim(element, settle);
        self.cache_moved_snap_rect(element);
        self.session_store_mark_dirty();
    }

    pub(crate) fn end_fill_and_reaim(&mut self, element: &StageWindow, settle: Settle) {
        self.stage.clear_fill(element);
        let target_center = match settle {
            Settle::Corner => None,
            Settle::Centre(centre) => {
                let shift = element
                    .client()
                    .and_then(|window| self.window_visual_center(window))
                    .map_or_else(Point::default, |fit_centre| fit_centre - centre);
                self.stage.retarget(element, shift);
                Some(centre)
            }
        };
        if let Some(surface) = element.wl_surface()
            && let Some(owed) = self.pending_recenter.get_mut(&surface.id())
        {
            owed.target_center = target_center;
        }
    }

    pub(crate) fn drop_owed_recenter<W: WaylandFocus>(&mut self, window: &W) {
        if let Some(surface) = window.wl_surface() {
            self.pending_recenter.remove(&surface.id());
        }
    }

    pub(crate) fn record_drawn_size(&mut self, window: &Window) {
        let settling = window
            .wl_surface()
            .is_some_and(|s| self.pending_recenter.contains_key(&s.id()));
        if settling || self.stage.is_fit(window) || self.stage.is_fill(window) {
            return;
        }
        let drawn = super::answered_configured_size(window).then(|| window.geometry().size);
        self.stage.set_drawn_size(window, drawn);
    }

    pub(crate) fn owed_loc(&self, window: &Window, size: Size<i32, Logical>) -> Option<CanvasLoc> {
        let owed = self.pending_recenter.get(&window.wl_surface()?.id())?;
        match owed.target_center {
            Some(_) if self.stage.drawn_size(window) == Some(size) => {
                self.stage.position_of(window)
            }
            Some(center) => {
                let bar = self.window_ssd_bar(window);
                Some(super::frame_loc_for_center(center, size, bar))
            }
            None => self.stage.position_of(window),
        }
    }

    pub(crate) fn map_window_to_rule_point(
        &mut self,
        window: &Window,
        x: i64,
        y: i64,
        activate: bool,
    ) -> (i64, i64) {
        let owed = window
            .wl_surface()
            .is_some_and(|s| self.pending_recenter.contains_key(&s.id()));
        let size = if owed {
            super::configured_window_size(window)
        } else {
            window.geometry().size
        };
        let chrome = self.element_chrome(window);
        let cur = self
            .stage
            .position_of(window)
            .filter(|_| !window.widget_is_immovable());
        let (loc, applied) = self.fenced_rule_point(cur, (x, y), size, chrome);
        self.map_window(window.clone(), loc, activate);

        let center = if loc == asciiwm::canvas::rule_to_content(x, y, size, chrome) {
            Point::from((x as f64, -(y as f64)))
        } else {
            super::visual_frame_center(loc, size, f64::from(chrome.bar))
        };
        self.user_moved(&StageWindow::Client(window.clone()), Settle::Centre(center));
        applied
    }

    pub(crate) fn establish_exit_placement(
        &mut self,
        window: &StageWindow,
        map_loc: CanvasLoc,
        saved_size: Size<i32, Logical>,
        target_center: Option<Point<f64, Logical>>,
        refresh_snap_rect: bool,
    ) {
        let pre_exit_size = window.geometry().size;

        self.map_window(window.clone(), map_loc, false);

        if saved_size == pre_exit_size {
            self.drop_owed_recenter(window);
            if refresh_snap_rect {
                self.refresh_stable_snap_rect(window);
            }
        } else if let Some(surface) = window.wl_surface() {
            self.pending_recenter.insert(
                surface.id(),
                PendingRecenter {
                    target_center,
                    pre_exit_size,
                },
            );
        }
    }
}
