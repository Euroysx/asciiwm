use std::sync::atomic::{AtomicBool, Ordering};

use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Rectangle};
use smithay::wayland::shell::wlr_layer::Anchor;

use super::AsciiWm;

fn drawn_layer_rect(
    layer: &smithay::desktop::LayerSurface,
    geo: Rectangle<i32, Logical>,
) -> Rectangle<i32, Logical> {
    let shell = layer.layer_surface();
    let configured = shell.with_pending_state(|state| state.size);
    let acked = shell.with_committed_state(|state| state.and_then(|s| s.size));
    let Some(configured) = configured.filter(|&size| Some(size) != acked) else {
        return geo;
    };
    let anchor = layer.cached_state().anchor;
    let dx = anchored_shift(
        configured.w - geo.size.w,
        anchor.contains(Anchor::LEFT),
        anchor.contains(Anchor::RIGHT),
    );
    let dy = anchored_shift(
        configured.h - geo.size.h,
        anchor.contains(Anchor::TOP),
        anchor.contains(Anchor::BOTTOM),
    );
    Rectangle::new(geo.loc + Point::from((dx, dy)), geo.size)
}

fn anchored_shift(slack: i32, near: bool, far: bool) -> i32 {
    match (near, far) {
        (true, false) => 0,
        (false, true) => slack,
        _ => slack / 2,
    }
}

pub(crate) fn layer_is_mapped(layer: &smithay::desktop::LayerSurface) -> bool {
    layer.cached_state().last_acked.is_some()
}

#[derive(Default)]
struct LayerWasMapped {
    at_last_commit: AtomicBool,
    since_role_created: AtomicBool,
}

pub(crate) fn layer_just_mapped(layer: &smithay::desktop::LayerSurface) -> bool {
    let mapped = layer_is_mapped(layer);
    let was_mapped = smithay::wayland::compositor::with_states(layer.wl_surface(), |states| {
        states
            .data_map
            .insert_if_missing_threadsafe(LayerWasMapped::default);
        let record = states.data_map.get::<LayerWasMapped>().unwrap();
        record
            .since_role_created
            .fetch_or(mapped, Ordering::Relaxed);
        record.at_last_commit.swap(mapped, Ordering::Relaxed)
    });
    mapped && !was_mapped
}

pub(crate) fn layer_counts_for_exclusive_focus(layer: &smithay::desktop::LayerSurface) -> bool {
    layer_is_mapped(layer) || layer_never_mapped(layer)
}

fn layer_never_mapped(layer: &smithay::desktop::LayerSurface) -> bool {
    smithay::wayland::compositor::with_states(layer.wl_surface(), |states| {
        !states
            .data_map
            .get::<LayerWasMapped>()
            .is_some_and(|record| record.since_role_created.load(Ordering::Relaxed))
    })
}

pub(crate) fn reset_layer_map_record(surface: &WlSurface) {
    smithay::wayland::compositor::with_states(surface, |states| {
        if let Some(record) = states.data_map.get::<LayerWasMapped>() {
            record.at_last_commit.store(false, Ordering::Relaxed);
            record.since_role_created.store(false, Ordering::Relaxed);
        }
    });
}

pub(crate) fn layer_owes_initial_configure(surface: &WlSurface) -> bool {
    smithay::wayland::compositor::with_states(surface, |states| {
        states
            .data_map
            .get::<smithay::wayland::shell::wlr_layer::LayerSurfaceData>()
            .is_some_and(|data| !data.lock().unwrap().initial_configure_sent)
    })
}

pub(crate) fn layer_awaits_initial_commit(layer: &smithay::desktop::LayerSurface) -> bool {
    let state = layer.cached_state();
    state.size.w == 0 && state.size.h == 0 && state.anchor.is_empty()
}

pub struct CanvasLayer {
    pub surface: smithay::desktop::LayerSurface,
    pub rule_position: (i64, i64),
    pub position: Option<asciiwm::canvas::CanvasLoc>,
    pub namespace: String,
    pub output: Output,
    pub configured_size: Option<smithay::utils::Size<i32, Logical>>,
}

impl AsciiWm {
    pub fn layers_on_sorted(
        &self,
        output: &Output,
        layer: smithay::wayland::shell::wlr_layer::Layer,
    ) -> Vec<(
        smithay::desktop::LayerSurface,
        smithay::utils::Rectangle<i32, smithay::utils::Logical>,
    )> {
        let map = smithay::desktop::layer_map_for_output(output);
        let has_orders = self
            .config
            .window_rules
            .iter()
            .any(|r| r.layer_order.is_some());
        let mut surfaces: Vec<_> = map
            .layers_on(layer)
            .enumerate()
            .map(|(map_idx, s)| {
                let order = if has_orders {
                    self.config
                        .resolve_window_rules(s.namespace(), "")
                        .and_then(|r| r.layer_order)
                        .unwrap_or(0)
                } else {
                    0
                };
                (
                    order,
                    map_idx,
                    s.clone(),
                    drawn_layer_rect(s, map.layer_geometry(s).unwrap_or_default()),
                )
            })
            .collect();
        surfaces.sort_by_key(|&(order, map_idx, ..)| (order, map_idx));
        surfaces.reverse();
        surfaces
            .into_iter()
            .map(|(_, _, s, geo)| (s, geo))
            .collect()
    }

    pub fn canvas_layer_applied_rule(
        &self,
        idx: usize,
    ) -> Option<asciiwm::config::AppliedWindowRule> {
        let cl = self.canvas_layers.get(idx)?;
        let instance_idx = self.canvas_layers[..idx]
            .iter()
            .filter(|other| other.namespace == cl.namespace)
            .count();
        self.config
            .resolve_window_rules_for_layer_instance(&cl.namespace, "", instance_idx)
    }

    pub fn canvas_layer_chrome(&self, idx: usize) -> asciiwm::canvas::Chrome {
        asciiwm::canvas::Chrome {
            bar: 0,
            border: self
                .canvas_layer_applied_rule(idx)
                .and_then(|r| r.border_width)
                .unwrap_or(0),
        }
    }

    pub fn canvas_layer_indices_sorted(&self) -> Vec<usize> {
        if self.canvas_layers.len() < 2 {
            return (0..self.canvas_layers.len()).collect();
        }
        let has_orders = self
            .config
            .window_rules
            .iter()
            .any(|r| r.layer_order.is_some());
        let mut indices: Vec<(i32, usize)> = self
            .canvas_layers
            .iter()
            .enumerate()
            .map(|(idx, _)| {
                let order = if has_orders {
                    self.canvas_layer_applied_rule(idx)
                        .and_then(|r| r.layer_order)
                        .unwrap_or(0)
                } else {
                    0
                };
                (order, idx)
            })
            .collect();
        indices.sort_by_key(|&(order, idx)| (std::cmp::Reverse(order), idx));
        indices.into_iter().map(|(_, idx)| idx).collect()
    }

    pub(crate) fn find_layer(&self, surface: &WlSurface) -> Option<smithay::desktop::LayerSurface> {
        if let Some(cl) = self
            .canvas_layers
            .iter()
            .find(|cl| cl.surface.wl_surface() == surface)
        {
            return Some(cl.surface.clone());
        }
        self.space.outputs().find_map(|output| {
            smithay::desktop::layer_map_for_output(output)
                .layers()
                .find(|l| l.wl_surface() == surface)
                .cloned()
        })
    }

    pub(crate) fn layer_interactivity(
        &self,
        surface: &WlSurface,
    ) -> Option<smithay::wayland::shell::wlr_layer::KeyboardInteractivity> {
        let layer = self.find_layer(surface)?;
        Some(if layer_is_mapped(&layer) {
            layer.cached_state().keyboard_interactivity
        } else {
            smithay::wayland::shell::wlr_layer::KeyboardInteractivity::None
        })
    }

    pub(crate) fn layer_hidden_by_fullscreen(&self, surface: &WlSurface) -> bool {
        self.space.outputs().any(|output| {
            self.is_output_fullscreen(output)
                && smithay::desktop::layer_map_for_output(output)
                    .layers()
                    .any(|l| {
                        l.wl_surface() == surface
                            && l.layer() != smithay::wayland::shell::wlr_layer::Layer::Overlay
                    })
        })
    }
}
