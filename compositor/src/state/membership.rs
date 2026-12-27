use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use smithay::desktop::space::SpaceElement;
use smithay::desktop::utils::{bbox_from_surface_tree, output_update, with_surfaces_surface_tree};
use smithay::desktop::{LayerSurface, PopupKind, PopupManager, Window};
use smithay::output::Output;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{Logical, Point, Rectangle};
use smithay::wayland::compositor::{SurfaceData, with_states};
use smithay::wayland::fractional_scale::with_fractional_scale;
use smithay::wayland::seat::WaylandFocus;

use asciiwm::canvas::rel_i32;
use asciiwm::sharp_zoom::{fit_texture, sharp_scale, wanted_scale};

use super::{ClientState, AsciiWm, layer_is_mapped, output_state};

fn desired_memberships(
    bbox: Rectangle<f64, Logical>,
    outputs: &[(String, Rectangle<f64, Logical>)],
    allowed: Option<&str>,
) -> Vec<(usize, Rectangle<i32, Logical>)> {
    outputs
        .iter()
        .enumerate()
        .filter(|(_, (name, _))| allowed.is_none_or(|a| a == name.as_str()))
        .filter_map(|(i, (_, geo))| {
            geo.intersection(bbox).map(|overlap| {
                let loc = overlap.loc - bbox.loc;
                let loc = Point::from((rel_i32(loc.x), rel_i32(loc.y)));
                (i, Rectangle::new(loc, overlap.size.to_i32_round()))
            })
        })
        .collect()
}

#[derive(Default)]
struct WindowOutputs(RefCell<HashSet<Output>>);

struct LayerOutputs(RefCell<Vec<Output>>);

impl AsciiWm {
    pub fn refresh_window_outputs(&self) {
        let mut any_sharp = false;
        let candidates: Vec<Candidate> = self
            .space
            .outputs()
            .filter_map(|o| {
                let os = output_state(o);
                any_sharp |= os.sharp_rest.factor() > 1.0;
                (!self.disconnected_outputs.contains(&o.name())).then(|| Candidate {
                    output: o.clone(),
                    camera: os.synced_camera.to_f64(),
                    zoom: os.synced_zoom,
                    factor: os.sharp_rest.factor(),
                    moving: os.sharp_moving(),
                })
            })
            .collect();
        let (views, screens): (Vec<_>, Vec<_>) = candidates
            .iter()
            .map(|c| {
                let size = self
                    .space
                    .output_geometry(&c.output)
                    .map(|g| g.size.to_f64());
                let view = size.map(|s| Rectangle::new(c.camera, s / c.zoom));
                let screen = size.map(Rectangle::from_size);
                (
                    (c.output.name(), view.unwrap_or_default()),
                    (c.output.name(), screen.unwrap_or_default()),
                )
            })
            .unzip();

        let windows: Vec<Window> = self
            .stage
            .windows()
            .filter_map(|w| w.client())
            .cloned()
            .collect();
        for window in &windows {
            let Some(pos) = self.stage.position_of(window) else {
                continue;
            };
            let local = window.bbox_with_popups();
            let mut bbox = local.to_f64();

            let pin = self.stage.pin_of(window);
            let (outputs, allowed) = match pin {
                Some(site) => {
                    bbox.loc += site.screen_pos.to_f64() - window.geometry().loc.to_f64();
                    (&screens, Some(site.output.as_str()))
                }
                None => {
                    bbox.loc += (pos - window.geometry().loc).to_f64();
                    (&views, self.stage.fullscreen_output_of(window))
                }
            };

            let plain_only = allowed.is_some();
            let shown = |bbox| -> Vec<Shown> {
                desired_memberships(bbox, outputs, allowed)
                    .into_iter()
                    .map(|(i, overlap)| {
                        let candidate = &candidates[i];
                        let zoom = if pin.is_some() { 1.0 } else { candidate.zoom };
                        (candidate, overlap, zoom)
                    })
                    .collect()
            };
            let desired = shown(bbox);
            #[allow(clippy::disallowed_methods)]
            let own = Window::bbox(window);
            let weighed = (own != local).then(|| {
                let mut own = own.to_f64();
                own.loc += bbox.loc - local.loc.to_f64();
                shown(own)
            });

            let root = window.wl_surface();
            let geometry_loc = window.geometry().loc;
            let tracker = window.user_data().get_or_insert(WindowOutputs::default);
            let mut entered = tracker.0.borrow_mut();
            for (candidate, overlap, _) in &desired {
                entered.insert(candidate.output.clone());
                if let Some(root) = root.as_deref() {
                    let overlap = Rectangle::new(overlap.loc + local.loc, overlap.size);
                    tree_output_update(root, geometry_loc, &candidate.output, Some(overlap));
                }
            }
            entered.retain(|output| {
                let keep = desired.iter().any(|(c, ..)| c.output == *output);
                if !keep {
                    SpaceElement::output_leave(window, output);
                }
                keep
            });
            drop(entered);

            let told = scale_to_tell(
                window.user_data(),
                root.as_deref(),
                weighed.as_deref().unwrap_or(&desired),
                plain_only,
                self.texture_limit,
                any_sharp,
            );
            if let Some(root) = root.as_deref() {
                if let Some(scale) = told {
                    with_surfaces_surface_tree(root, |_, states| tell_scale(states, scale));
                }
                let anchor = pin.map_or(pos.to_f64(), |site| site.screen_pos.to_f64());
                tell_popup_scales(
                    root,
                    anchor,
                    shown,
                    plain_only,
                    told,
                    held_sharp(window.user_data()),
                    self.texture_limit,
                    any_sharp,
                );
            }
        }

        for cl in &self.canvas_layers {
            let Some(pos) = cl.position else {
                continue;
            };
            let root = cl.surface.wl_surface();
            if !layer_is_mapped(&cl.surface) {
                let told = scale_to_tell(
                    cl.surface.user_data(),
                    Some(root),
                    &[],
                    false,
                    self.texture_limit,
                    any_sharp,
                );
                if let Some(scale) = told {
                    with_surfaces_surface_tree(root, |_, states| tell_scale(states, scale));
                }
                tell_popup_scales(
                    root,
                    pos.to_f64(),
                    |_| Vec::new(),
                    false,
                    told,
                    held_sharp(cl.surface.user_data()),
                    self.texture_limit,
                    any_sharp,
                );
                continue;
            }
            let local = cl.surface.bbox_with_popups();
            let mut bbox = local.to_f64();
            bbox.loc += pos.to_f64();
            let desired: Vec<Shown> = desired_memberships(bbox, &views, None)
                .into_iter()
                .map(|(i, mut overlap)| {
                    overlap.loc += local.loc;
                    let candidate = &candidates[i];
                    (candidate, overlap, candidate.zoom)
                })
                .collect();

            let tracker = cl
                .surface
                .user_data()
                .get_or_insert(|| LayerOutputs(RefCell::new(vec![cl.output.clone()])));
            let mut entered = tracker.0.borrow_mut();
            for (candidate, overlap, _) in &desired {
                tree_output_update(root, Point::from((0, 0)), &candidate.output, Some(*overlap));
            }
            for output in entered.iter() {
                if !desired.iter().any(|(c, ..)| c.output == *output) {
                    tree_output_update(root, Point::from((0, 0)), output, None);
                }
            }
            *entered = desired.iter().map(|(c, ..)| c.output.clone()).collect();
            drop(entered);

            let shown = |rect| -> Vec<Shown> {
                desired_memberships(rect, &views, None)
                    .into_iter()
                    .map(|(i, overlap)| (&candidates[i], overlap, candidates[i].zoom))
                    .collect()
            };
            let own = cl.surface.bbox();
            let weighed = (own != local).then(|| {
                let mut own = own.to_f64();
                own.loc += pos.to_f64();
                shown(own)
            });
            let told = scale_to_tell(
                cl.surface.user_data(),
                Some(root),
                weighed.as_deref().unwrap_or(&desired),
                false,
                self.texture_limit,
                any_sharp,
            );
            if let Some(scale) = told {
                with_surfaces_surface_tree(root, |_, states| tell_scale(states, scale));
            }
            tell_popup_scales(
                root,
                pos.to_f64(),
                shown,
                false,
                told,
                held_sharp(cl.surface.user_data()),
                self.texture_limit,
                any_sharp,
            );
        }

        for o in self.space.outputs() {
            o.cleanup();
        }
    }
}

struct Candidate {
    output: Output,
    camera: Point<f64, Logical>,
    zoom: f64,
    factor: f64,
    moving: bool,
}

type Shown<'a> = (&'a Candidate, Rectangle<i32, Logical>, f64);

#[derive(Default)]
struct SharpHeld(Cell<Option<(f64, f64)>>);

#[derive(Default)]
struct PopupHeld(Cell<Option<Option<(f64, f64)>>>);

pub(crate) fn held_sharp_scale(window: &Window) -> Option<f64> {
    held_sharp(window.user_data()).map(|(scale, _)| scale)
}

fn held_sharp(user_data: &UserDataMap) -> Option<(f64, f64)> {
    user_data.get::<SharpHeld>()?.0.get()
}

fn plain_scale(candidate: &Candidate) -> f64 {
    candidate.output.current_scale().fractional_scale()
}

fn preferred_output<'a>(
    desired: &[Shown<'a>],
    scale: impl Fn(&Candidate) -> f64,
) -> Option<&'a Candidate> {
    let weight = |r: &Rectangle<i32, Logical>, zoom: f64| {
        (i64::from(r.size.w) * i64::from(r.size.h)) as f64 * zoom * zoom
    };
    desired
        .iter()
        .max_by(|(a_out, a, a_zoom), (b_out, b, b_zoom)| {
            weight(a, *a_zoom)
                .total_cmp(&weight(b, *b_zoom))
                .then_with(|| scale(a_out).total_cmp(&scale(b_out)))
        })
        .map(|(candidate, ..)| *candidate)
}

fn scale_to_tell(
    user_data: &UserDataMap,
    root: Option<&WlSurface>,
    desired: &[Shown],
    plain_only: bool,
    texture_limit: i32,
    any_sharp: bool,
) -> Option<f64> {
    let record = user_data.get_or_insert(SharpHeld::default);
    let (scale, held) = pick_scale(
        record.0.get(),
        root,
        desired,
        plain_only,
        texture_limit,
        any_sharp,
    );
    record.0.set(held);
    scale
}

fn pick_scale(
    held: Option<(f64, f64)>,
    root: Option<&WlSurface>,
    desired: &[Shown],
    plain_only: bool,
    texture_limit: i32,
    any_sharp: bool,
) -> (Option<f64>, Option<(f64, f64)>) {
    let Some(candidate) = preferred_output(desired, |c| sharp_scale(plain_scale(c), c.factor))
    else {
        return match held {
            Some((_, plain)) if !any_sharp => (Some(plain), None),
            _ => (None, held),
        };
    };

    let plain = plain_scale(candidate);
    let wanted = if plain_only {
        plain
    } else {
        wanted_scale(
            plain,
            candidate.factor,
            candidate.moving,
            held.map(|(scale, _)| scale),
        )
    };
    let scale = if wanted > plain && !from_x_bridge(root) {
        fit_texture(wanted, plain, own_tree_side(root), texture_limit)
    } else {
        plain
    };
    (Some(scale), (scale > plain).then_some((scale, plain)))
}

#[allow(clippy::too_many_arguments)]
fn tell_popup_scales<'a>(
    root: &WlSurface,
    anchor: Point<f64, Logical>,
    shown: impl Fn(Rectangle<f64, Logical>) -> Vec<Shown<'a>>,
    plain_only: bool,
    told: Option<f64>,
    held: Option<(f64, f64)>,
    texture_limit: i32,
    any_sharp: bool,
) {
    for (popup, location) in PopupManager::popups_for_surface(root) {
        let surface = popup.wl_surface();
        let rect = if from_x_bridge(Some(surface)) {
            None
        } else {
            popup_rect(&popup, location)
        };
        let scale = match rect {
            None => told,
            Some(rect) => {
                let mut rect = rect.to_f64();
                rect.loc += anchor;
                let own = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<PopupHeld>()
                        .and_then(|record| record.0.get())
                });
                let (scale, own) = pick_scale(
                    own.unwrap_or(held),
                    Some(surface),
                    &shown(rect),
                    plain_only,
                    texture_limit,
                    any_sharp,
                );
                if scale.is_some() {
                    with_states(surface, |states| {
                        let record = states.data_map.get_or_insert(PopupHeld::default);
                        record.0.set(Some(own));
                    });
                }
                scale
            }
        };
        if let Some(scale) = scale {
            with_surfaces_surface_tree(surface, |_, states| tell_scale(states, scale));
        }
    }
}

fn popup_rect(popup: &PopupKind, location: Point<i32, Logical>) -> Option<Rectangle<i32, Logical>> {
    let origin = location - popup.geometry().loc;
    let tree = bbox_from_surface_tree(popup.wl_surface(), origin);
    if !tree.size.is_empty() {
        return Some(tree);
    }
    let PopupKind::Xdg(xdg) = popup else {
        return None;
    };
    let committed =
        xdg.with_committed_state(|state| state.map(|s| s.geometry.loc).unwrap_or_default());
    let configured = xdg.with_pending_state(|state| state.geometry);
    (!configured.size.is_empty())
        .then(|| Rectangle::new(location - committed + configured.loc, configured.size))
}

fn own_tree_side(root: Option<&WlSurface>) -> i32 {
    root.map_or(0, |root| {
        let size = bbox_from_surface_tree(root, (0, 0)).size;
        size.w.max(size.h)
    })
}

fn from_x_bridge(root: Option<&WlSurface>) -> bool {
    root.and_then(|root| root.client()).is_some_and(|client| {
        client
            .get_data::<ClientState>()
            .is_some_and(|data| data.is_x_bridge)
    })
}

fn tell_scale(states: &SurfaceData, scale: f64) {
    with_fractional_scale(states, |fractional| {
        fractional.set_preferred_scale(scale);
    });
}

fn tree_output_update(
    root: &WlSurface,
    geometry_loc: Point<i32, Logical>,
    output: &Output,
    overlap: Option<Rectangle<i32, Logical>>,
) {
    output_update(output, overlap, root);
    for (popup, location) in PopupManager::popups_for_surface(root) {
        let origin = geometry_loc + location - popup.geometry().loc;
        let overlap = overlap.map(|o| Rectangle::new(o.loc - origin, o.size));
        output_update(output, overlap, popup.wl_surface());
    }
}

pub(crate) fn send_layer_output_leaves<'a>(
    layer: &LayerSurface,
    outputs: impl IntoIterator<Item = &'a Output>,
) {
    if !layer.wl_surface().is_alive() {
        return;
    }
    for output in outputs {
        tree_output_update(layer.wl_surface(), Point::from((0, 0)), output, None);
    }
}

pub(crate) fn end_popup_membership<'a>(
    surface: &WlSurface,
    outputs: impl IntoIterator<Item = &'a Output>,
) {
    if !surface.is_alive() {
        return;
    }
    for output in outputs {
        output_update(output, None, surface);
    }
    with_states(surface, |states| {
        if let Some(record) = states.data_map.get::<PopupHeld>() {
            record.0.set(None);
        }
    });
}

pub(crate) fn send_output_leaves(window: &Window) {
    let Some(tracker) = window.user_data().get::<WindowOutputs>() else {
        return;
    };
    let outputs: Vec<Output> = tracker.0.borrow_mut().drain().collect();
    for output in outputs {
        SpaceElement::output_leave(window, &output);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay::utils::{Point, Size};

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new(Point::from((x, y)), Size::from((w, h)))
    }

    #[test]
    fn window_spanning_two_outputs_enters_both() {
        let outputs = vec![
            ("A".to_string(), rect(0, 0, 100, 100).to_f64()),
            ("B".to_string(), rect(100, 0, 100, 100).to_f64()),
        ];
        let bbox = rect(50, 10, 100, 50).to_f64();
        let desired = desired_memberships(bbox, &outputs, None);
        assert_eq!(
            desired,
            vec![(0, rect(0, 0, 50, 50)), (1, rect(50, 0, 50, 50))]
        );
    }

    #[test]
    fn allowed_output_excludes_foreign_overlap() {
        let outputs = vec![
            ("A".to_string(), rect(0, 0, 100, 100).to_f64()),
            ("B".to_string(), rect(100, 0, 100, 100).to_f64()),
        ];
        let bbox = rect(50, 10, 100, 50).to_f64();
        let desired = desired_memberships(bbox, &outputs, Some("A"));
        assert_eq!(desired, vec![(0, rect(0, 0, 50, 50))]);
    }

    #[test]
    fn allowed_output_without_overlap_is_empty() {
        let outputs = vec![
            ("A".to_string(), rect(0, 0, 100, 100).to_f64()),
            ("B".to_string(), rect(100, 0, 100, 100).to_f64()),
        ];
        let bbox = rect(120, 0, 50, 50).to_f64();
        assert!(desired_memberships(bbox, &outputs, Some("A")).is_empty());
    }

    #[test]
    fn zero_sized_output_is_excluded() {
        let outputs = vec![("A".to_string(), rect(0, 0, 0, 0).to_f64())];
        let bbox = rect(0, 0, 50, 50).to_f64();
        assert!(desired_memberships(bbox, &outputs, None).is_empty());
    }
}
