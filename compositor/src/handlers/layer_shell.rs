use smithay::{
    desktop::{self, PopupKind, layer_map_for_output},
    input::pointer::CursorImageStatus,
    reexports::wayland_server::{Resource, protocol::wl_output::WlOutput},
    utils::SERIAL_COUNTER,
    wayland::{
        compositor::with_states,
        shell::{
            wlr_layer::{
                Anchor, Layer, LayerSurface, LayerSurfaceCachedState, WlrLayerShellHandler,
                WlrLayerShellState,
            },
            xdg::PopupSurface,
        },
    },
};

use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) struct LayerDestroyedMarker(pub AtomicBool);

use crate::state::{CanvasLayer, AsciiWm};

pub(crate) fn send_layer_preferred_scale(
    surface: &desktop::LayerSurface,
    output: &smithay::output::Output,
) {
    let scale = output.current_scale().fractional_scale();
    surface.with_surfaces(|_surface, states| {
        smithay::wayland::fractional_scale::with_fractional_scale(states, |fractional| {
            fractional.set_preferred_scale(scale);
        });
    });
}

impl WlrLayerShellHandler for AsciiWm {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: LayerSurface,
        output: Option<WlOutput>,
        _layer: Layer,
        namespace: String,
    ) {
        tracing::info!("New layer surface: {namespace}");

        if self.cursor.exec_cursor_deadline.take().is_some() {
            self.cursor.exec_cursor_show_at = None;
            self.cursor.cursor_status = CursorImageStatus::default_named();
        }

        with_states(surface.wl_surface(), |states| {
            let was_set = states
                .data_map
                .get::<LayerDestroyedMarker>()
                .is_some_and(|marker| marker.0.swap(false, Ordering::Relaxed));
            if was_set {
                let mut guard = states.cached_state.get::<LayerSurfaceCachedState>();
                guard.pending().anchor = Anchor::empty();
                guard.current().anchor = Anchor::empty();
            }
        });
        crate::state::reset_layer_map_record(surface.wl_surface());

        let resolved_output = output
            .as_ref()
            .and_then(|wl_out| {
                let client = wl_out.client()?;
                self.space
                    .outputs()
                    .find(|o| o.client_outputs(&client).any(|co| co == *wl_out))
            })
            .cloned()
            .or_else(|| self.active_output());

        let Some(resolved_output) = resolved_output else {
            tracing::warn!("No output available for layer surface, closing");
            surface.send_close();
            return;
        };

        let existing_count = self
            .canvas_layers
            .iter()
            .filter(|cl| cl.namespace == namespace)
            .count();
        let rule = self
            .config
            .match_window_rule_nth(&namespace, "", existing_count)
            .cloned();
        if let Some(ref rule) = rule
            && let Some((rx, ry)) = rule.position
        {
            let desktop_surface = desktop::LayerSurface::new(surface, namespace.clone());

            if !self.disconnected_outputs.contains(&resolved_output.name()) {
                resolved_output.enter(desktop_surface.wl_surface());
            }

            self.canvas_layers.push(CanvasLayer {
                surface: desktop_surface,
                rule_position: (rx, ry),
                position: None,
                namespace,
                output: resolved_output,
                configured_size: None,
            });
            return;
        }

        if self.disconnected_outputs.contains(&resolved_output.name()) {
            tracing::debug!("No monitor attached for layer surface, closing");
            surface.send_close();
            return;
        }

        let desktop_surface = desktop::LayerSurface::new(surface, namespace);

        let mut map = layer_map_for_output(&resolved_output);
        if let Err(e) = map.map_layer(&desktop_surface) {
            tracing::warn!("Failed to map layer surface: {e}");
        }
    }

    fn layer_destroyed(&mut self, surface: LayerSurface) {
        tracing::info!("Layer surface destroyed");

        let mut unmapped_from = None;
        for output in self.space.outputs() {
            let mut map = layer_map_for_output(output);
            let mapped = map
                .layers()
                .find(|l| l.layer_surface().shell_surface() == surface.shell_surface())
                .cloned();
            if let Some(layer) = mapped {
                map.unmap_layer(&layer);
                unmapped_from = Some(output.clone());
                break;
            }
        }

        if let Some(output) = unmapped_from {
            self.redraws_needed.insert(output);
        }

        let surface_id = crate::decorations::DecorationKey::Surface(surface.wl_surface().id());
        self.render.border_cache.remove(&surface_id);
        self.render.shadow_cache.remove(&surface_id);

        if let Some(cl) = self
            .canvas_layers
            .iter()
            .find(|cl| cl.surface.wl_surface() == surface.wl_surface())
        {
            crate::state::send_layer_output_leaves(&cl.surface, self.space.outputs());
        }

        self.canvas_layers
            .retain(|cl| cl.surface.wl_surface() != surface.wl_surface());

        with_states(surface.wl_surface(), |states| {
            states
                .data_map
                .insert_if_missing_threadsafe(|| LayerDestroyedMarker(AtomicBool::new(false)));
            states
                .data_map
                .get::<LayerDestroyedMarker>()
                .unwrap()
                .0
                .store(true, Ordering::Relaxed);
        });

        if self.on_demand_layer.as_ref() == Some(surface.wl_surface()) {
            self.on_demand_layer = None;
        }
        self.update_keyboard_focus(SERIAL_COUNTER.next_serial());
    }

    fn new_popup(&mut self, _parent: LayerSurface, popup: PopupSurface) {
        let popup = PopupKind::Xdg(popup);
        self.unconstrain_popup(&popup);
    }
}
