use asciiwm::canvas::CanvasLoc;
use asciiwm::config::AppliedWindowRule;
use asciiwm::window_ext::WindowExt;
use smithay::desktop::Window;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::seat::WaylandFocus;

use super::{AsciiWm, RevealCause, StageWindow};

impl AsciiWm {
    pub fn enforce_below_windows(&mut self) {
        self.render.blur_geometry_generation += 1;
        self.stage.enforce_stacking();
    }

    pub fn raise_with_children(&mut self, window: &StageWindow) {
        if let Some(top) = self.stage.raise_with_children(window).last().cloned() {
            self.set_activated_exclusive(&top);
        }
    }

    pub fn map_window(
        &mut self,
        window: impl Into<StageWindow>,
        pos: impl Into<CanvasLoc>,
        activate: bool,
    ) {
        let window = window.into();
        self.stage.map(window.clone(), pos);
        if window.suspended().is_some() {
            self.raise_covered_front_windows();
        }
        if activate {
            self.set_activated_exclusive(&window);
        }
    }

    pub fn raise_window(&mut self, window: &Window, activate: bool) {
        self.stage.raise(window);
        if activate {
            self.set_activated_exclusive(window);
        }
    }

    pub fn unmap_window(&mut self, window: &Window) {
        if let Some(id) = self.stage.id_of(window) {
            self.window_animations.remove(id);
            self.drop_resize_crossfade(id);
        }
        self.stage.remove(window);
        super::membership::send_output_leaves(window);
    }

    pub fn cleanup_surface_state(&mut self, surface: &WlSurface) {
        let id = surface.id();
        self.decorations
            .remove(&crate::decorations::DecorationKey::Surface(id.clone()));
        self.pending_ssd.remove(&id);
        self.pending_recenter.remove(&id);
        self.stable_snap_rects.remove(&id);
        self.pending_adopt_settle.remove(&id);
        self.pending_resizes.remove(&id);
        self.unmap_snapshots.remove(&id);
        self.close_pixels.remove(&id);
        self.map_pending.remove(surface);
        self.pending_fit.remove(surface);
        self.pending_fullscreen.remove(surface);
        self.render.blur_cache.retain(|(_, sid), _| sid != &id);
        self.render
            .shadow_cache
            .remove(&crate::decorations::DecorationKey::Surface(id.clone()));
        self.render
            .border_cache
            .remove(&crate::decorations::DecorationKey::Surface(id.clone()));
        self.render
            .capture_state
            .remove(&format!("cap-tl:{:?}", id));
        self.image_copy_capture_state.remove_toplevel(surface);
        if let Some(idx) = self
            .deferred_adoptions
            .iter()
            .position(|d| d.root == *surface)
        {
            let entry = self.deferred_adoptions.remove(idx);
            self.reveal_deferred_adopt(&entry.root, entry.origin, RevealCause::Abandoned);
        }
        let left_behind = self.anchor_left_behind(surface);
        for pending in self.map_pending.values_mut() {
            if pending
                .anchor
                .as_ref()
                .is_some_and(|w| w.wl_surface().is_some_and(|s| &*s == surface))
            {
                pending.anchor = left_behind.clone();
            }
        }
    }

    pub fn refresh_and_flush_clients(&mut self) {
        self.stage.retain_alive();
        let stage = &self.stage;
        self.window_animations
            .retain_ids(|id| stage.window_by_id(id).is_some());
        self.resize_captures
            .retain_ids(|id| stage.window_by_id(id).is_some());
        self.resize_crossfades
            .retain(|id, _| stage.window_by_id(*id).is_some());
        self.refresh_window_outputs();
        self.popups.cleanup();
        self.sweep_deferred_adoptions();
        self.refresh_pointer_focus();
        self.display_handle.flush_clients().ok();
    }

    pub fn window_for_surface(&self, surface: &WlSurface) -> Option<Window> {
        self.stage
            .windows()
            .find(|w| w.wl_surface().as_deref() == Some(surface))
            .and_then(|w| w.client())
            .cloned()
    }

    pub(crate) fn live_rule_for(&self, window: &Window) -> Option<AppliedWindowRule> {
        let app_id = window.app_id_or_class().unwrap_or_default();
        let title = window.window_title().unwrap_or_default();
        self.config.resolve_window_rules(&app_id, &title)
    }

    pub(crate) fn window_for_surface_root(&self, surface: &WlSurface) -> Option<Window> {
        let mut root = surface.clone();
        while let Some(parent) = smithay::wayland::compositor::get_parent(&root) {
            root = parent;
        }
        if let Some(kind) = self.popups.find_popup(&root) {
            root = smithay::desktop::find_popup_root_surface(&kind).ok()?;
        }
        self.window_for_surface(&root)
    }

    pub(crate) fn ancestors(&self, window: &Window) -> Vec<Window> {
        let mut chain = Vec::new();
        let mut next = window.parent_surface();
        while let Some(surface) = next.take()
            && chain.len() < 10
            && let Some(parent) = self.window_for_surface(&surface)
        {
            next = parent.parent_surface();
            chain.push(parent);
        }
        chain
    }
}
