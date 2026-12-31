use smithay::desktop::Window;
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point};

use super::{AsciiWm, output_logical_size, output_state};

impl AsciiWm {
    pub fn mark_all_dirty(&mut self) {
        self.redraws_needed.clone_from(&self.active_outputs);
    }

    pub fn mark_dirty_for_surface(&mut self, surface: &WlSurface) {
        use smithay::desktop::{WindowSurfaceType, layer_map_for_output};
        use smithay::wayland::compositor::get_parent;

        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }

        if let Some(window) = self.window_for_surface(&root)
            && let Some(win_bbox) = self.window_bbox_with_popups(&window)
        {
            let margin = f64::from(
                self.config.decorations.title_bar_height
                    + asciiwm::config::DecorationConfig::SHADOW_RADIUS.ceil() as i32,
            );
            let mut chrome_bbox = win_bbox;
            chrome_bbox.loc.x -= margin;
            chrome_bbox.loc.y -= margin;
            chrome_bbox.size.w += 2.0 * margin;
            chrome_bbox.size.h += 2.0 * margin;
            for output in self.space.outputs() {
                let (cam, zoom) = {
                    let os = output_state(output);
                    (os.camera, os.zoom)
                };
                let viewport = output_logical_size(output);
                let visible = asciiwm::canvas::visible_canvas_rect(cam, viewport, zoom);
                if visible.overlaps(chrome_bbox) {
                    self.redraws_needed.insert(output.clone());
                }
            }
            return;
        }

        let widget_bbox = self
            .canvas_layers
            .iter()
            .find(|cl| cl.surface.wl_surface() == &root)
            .and_then(|cl| {
                let pos = cl.position?;
                let mut bbox = cl.surface.bbox_with_popups().to_f64();
                bbox.loc += pos.to_f64();
                Some(bbox)
            });
        if let Some(widget_bbox) = widget_bbox {
            for output in self.space.outputs() {
                let (cam, zoom) = {
                    let os = output_state(output);
                    (os.camera, os.zoom)
                };
                let viewport = output_logical_size(output);
                let visible = asciiwm::canvas::visible_canvas_rect(cam, viewport, zoom);
                if visible.overlaps(widget_bbox) {
                    self.redraws_needed.insert(output.clone());
                }
            }
            return;
        }

        for output in self.space.outputs() {
            let hit = layer_map_for_output(output)
                .layer_for_surface(&root, WindowSurfaceType::ALL)
                .is_some();
            if hit {
                self.redraws_needed.insert(output.clone());
                return;
            }
        }

        if let Some(output) = self
            .lock_surfaces
            .iter()
            .find(|(_, ls)| ls.wl_surface() == &root)
            .map(|(o, _)| o.clone())
        {
            self.redraws_needed.insert(output);
            return;
        }

        self.mark_all_dirty();
    }

    pub fn output_has_active_animations(&self, output: &Output) -> bool {
        let (camera_active, view_moving, camera, zoom) = {
            let os = output_state(output);
            (
                os.camera_target.is_some()
                    || os.zoom_target.is_some()
                    || os.edge_pan_velocity.is_some()
                    || (os.momentum.coasting
                        && !os.panning
                        && os.momentum.velocity != Point::from((0.0, 0.0))),
                os.view_velocity.is_moving(),
                os.camera,
                os.zoom,
            )
        };
        let velocity_settling = view_moving
            && self.render.background_uses_velocity
            && !self.dpms_off_outputs.contains(output)
            && !self.disconnected_outputs.contains(&output.name());
        camera_active
            || velocity_settling
            || self.output_shows_window_animations(output, camera, zoom, None)
            || (self.title_glow.alive
                && (self.title_glow.beat.alive() || self.active_output().as_ref() == Some(output)))
    }

    pub fn background_animation_due(&self, output_name: &str) -> bool {
        if !self.render.background_is_animated {
            return false;
        }
        let fps = self.config.background.animate_fps;
        if fps == 0 {
            return true;
        }
        self.render
            .background_last_animate
            .get(output_name)
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs_f64(1.0 / fps as f64))
    }

    pub(crate) fn background_render_eligible_outputs(&self) -> impl Iterator<Item = &Output> {
        self.active_outputs.iter().filter(|o| {
            !self.fullscreen_conceals_canvas(o)
                && !self.dpms_off_outputs.contains(o)
                && !self.session_lock.renders_lock_frame()
        })
    }

    pub fn background_render_eligible_output_names(&self) -> impl Iterator<Item = String> + '_ {
        self.background_render_eligible_outputs().map(|o| o.name())
    }

    pub fn background_animation_due_any(&self) -> bool {
        self.background_render_eligible_outputs()
            .any(|o| self.background_animation_due(&o.name()))
    }

    pub fn has_active_animations(&self) -> bool {
        self.space
            .outputs()
            .any(|o| self.output_has_active_animations(o))
            || self.held_action.is_some()
            || self.cursor.exec_cursor_show_at.is_some()
            || self.cursor.exec_cursor_deadline.is_some()
            || self.cursor.is_animated()
            || self.window_animations.is_active()
            || !self.closing_snapshots.is_empty()
            || !self.standin_fades.is_empty()
            || !self.resize_crossfades.is_empty()
    }

    pub(crate) fn window_bbox_with_popups(
        &self,
        window: &Window,
    ) -> Option<smithay::utils::Rectangle<f64, Logical>> {
        let pos = self.stage.position_of(window)?;
        let mut bbox = window.bbox_with_popups().to_f64();
        bbox.loc += (pos - window.geometry().loc).to_f64();
        Some(bbox)
    }
}
