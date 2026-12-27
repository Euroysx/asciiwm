use std::rc::Rc;

use smithay::utils::{IsAlive, Point, SERIAL_COUNTER};

use crate::decorations::DecorationKey;
use crate::state::{AsciiWm, NavZoom, StageWindow, SuspendedId, SuspendedWindow};

impl AsciiWm {
    pub fn find_suspended(&self, id: SuspendedId) -> Option<Rc<SuspendedWindow>> {
        self.stage
            .windows()
            .filter_map(|w| w.suspended())
            .find(|s| s.id == id)
            .cloned()
    }

    pub fn focus_and_raise_suspended(&mut self, id: SuspendedId) {
        let Some(s) = self.find_suspended(id) else {
            return;
        };
        let element = StageWindow::Suspended(s);
        self.raise_with_children(&element);
        self.raise_covered_front_windows();
        self.enforce_below_windows();
        let serial = SERIAL_COUNTER.next_serial();
        self.set_suspended_focus(id, serial);
    }

    pub fn center_on_suspended(&mut self, id: SuspendedId, reset_zoom: bool) {
        self.focus_and_raise_suspended(id);
        let Some(s) = self.find_suspended(id) else {
            return;
        };
        self.hover_follows_camera = false;
        let Some(output) = self.active_output() else {
            return;
        };
        let zoom = self.navigation_target_zoom(&output, reset_zoom);
        self.center_camera_on_suspended(&s, &output, zoom);
    }

    fn center_camera_on_suspended(
        &mut self,
        s: &Rc<SuspendedWindow>,
        output: &smithay::output::Output,
        target_zoom: f64,
    ) {
        let element = StageWindow::Suspended(s.clone());
        let center = self.nav_center(&element);
        let align = self.align_point_on(output, self.suspended_chrome(), s.size.get(), target_zoom);
        self.set_camera_anchor(output, center, align, target_zoom);
    }

    pub fn dismiss_suspended(&mut self, id: SuspendedId) {
        let Some(s) = self.find_suspended(id) else {
            return;
        };
        let launching = self.is_suspended_launching(id);
        self.cancel_pending_relaunch(id);
        let was_focused = matches!(
            self.window_focus,
            Some(crate::state::FocusIntent::Suspended(sid)) if sid == id
        );

        self.leave_relaunch_command(id);

        let element = StageWindow::Suspended(s.clone());
        let (follow, home, center) = if was_focused {
            let follow = self
                .first_spatially_related_in_history(&element)
                .filter(|t| self.config.auto_navigate_on_close || self.window_fully_in_viewport(t));
            let home = self
                .output_for_window(&element)
                .or_else(|| self.active_output());
            let center = self
                .visual_frame_rect(&element)
                .map(|r| Point::from(((r.x_low + r.x_high) / 2.0, (r.y_low + r.y_high) / 2.0)));
            (follow, home, center)
        } else {
            (None, None, None)
        };

        let loc = self
            .departing_standin_rect(&element)
            .map(|r| asciiwm::canvas::CanvasLoc::rounded(r.loc));
        if self.backend.is_some()
            && !self.has_front_window(id)
            && let Some(loc) = loc
            && self
                .canvas_rect_drawable(asciiwm::canvas::CanvasRect::new(loc, s.size.get()).to_f64())
        {
            let focused = self.gated_suspended_focus() == Some(id);
            self.standin_fades.push(crate::render::StandInFade {
                suspended: s.clone(),
                loc,
                launching,
                focused,
                shrink: self.config.effects.animation_scale,
                progress: 0.0,
            });
        }

        if let Some(eid) = self.stage.id_of(&element) {
            self.window_animations.remove(eid);
            self.drop_resize_crossfade(eid);
        }

        self.stage.remove(&element);
        self.decorations.remove(&DecorationKey::Suspended(id));
        self.render
            .border_cache
            .remove(&DecorationKey::Suspended(id));
        self.render
            .shadow_cache
            .remove(&DecorationKey::Suspended(id));

        if was_focused {
            let serial = SERIAL_COUNTER.next_serial();
            match follow {
                Some(target) if self.window_fully_in_viewport(&target) => {
                    self.raise_and_focus(&target, serial);
                    self.hover_follows_camera = false;
                }
                Some(target) => self.navigate_to_window(&target, NavZoom::Keep),
                None => {
                    let mru = self
                        .stage
                        .focus_history()
                        .iter()
                        .filter_map(|w| w.client())
                        .find(|w| w.alive())
                        .cloned();
                    let target = match (home.as_ref(), mru) {
                        (Some(out), Some(m)) if self.window_intersects_viewport_on(&m, out) => {
                            Some(m)
                        }
                        (Some(out), _) => {
                            center.and_then(|c| self.nearest_visible_window_on(c, out, None))
                        }
                        (None, _) => None,
                    };
                    match target {
                        Some(target) => {
                            self.raise_and_focus(&target, serial);
                            self.hover_follows_camera = false;
                        }
                        None => self.set_window_focus(None, serial),
                    }
                }
            }
        }
        self.session_store_mark_dirty();
    }
}

#[cfg(test)]
impl AsciiWm {
    pub fn insert_suspended_for_test(
        &mut self,
        id: u64,
        pos: impl Into<asciiwm::canvas::CanvasLoc>,
        size: smithay::utils::Size<i32, smithay::utils::Logical>,
        app_id: &str,
        display_name: &str,
    ) -> SuspendedId {
        let sid = SuspendedId(id);
        let identity = asciiwm::desktop_entry::AppIdentity {
            app_id: app_id.to_string(),
            desktop_id: app_id.to_string(),
            display_name: display_name.to_string(),
        };
        let s = Rc::new(SuspendedWindow::new(
            sid,
            size,
            identity,
            asciiwm::session::Origin::Explicit,
            false,
        ));
        self.map_window(StageWindow::Suspended(s), pos, true);
        sid
    }

    pub fn insert_suspended_csd_for_test(
        &mut self,
        id: u64,
        pos: impl Into<asciiwm::canvas::CanvasLoc>,
        size: smithay::utils::Size<i32, smithay::utils::Logical>,
        app_id: &str,
        display_name: &str,
    ) -> SuspendedId {
        let sid = SuspendedId(id);
        let identity = asciiwm::desktop_entry::AppIdentity {
            app_id: app_id.to_string(),
            desktop_id: app_id.to_string(),
            display_name: display_name.to_string(),
        };
        let s = Rc::new(SuspendedWindow::new(
            sid,
            size,
            identity,
            asciiwm::session::Origin::Explicit,
            true,
        ));
        self.map_window(StageWindow::Suspended(s), pos, true);
        sid
    }

    pub fn build_suspended_chrome_for_test(
        &self,
        id: SuspendedId,
        launching: bool,
        fonts_ready: bool,
    ) -> Option<(i32, i32, i32, bool, bool)> {
        let s = self.find_suspended(id)?;
        let size = s.size.get();
        crate::render::ensure_label(
            &s,
            size,
            self.canvas_decoration_scale,
            self.decoration_scale,
            self.texture_limit,
            launching,
            fonts_ready,
            &self.config.decorations,
        );
        s.chrome.borrow().label_key
    }
}
