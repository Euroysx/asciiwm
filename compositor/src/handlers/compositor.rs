use std::cell::RefCell;
use std::sync::atomic::Ordering;

use crate::decorations::DecorationKey;
use crate::grabs::{ResizeState, has_left, has_top};
use crate::handlers::LockRoleMarker;
use crate::handlers::layer_shell::LayerDestroyedMarker;
use crate::state::{ClientState, AsciiWm, NavZoom, PendingRecenter, StageWindow};
use asciiwm::protocols::image_copy_capture::PendingCaptureKind;
use smithay::backend::renderer::utils::RendererSurfaceStateUserData;
use smithay::desktop::layer_map_for_output;
use smithay::utils::{Rectangle, SERIAL_COUNTER};
use smithay::wayland::session_lock::{LockSurfaceConfigure, LockSurfaceData, LockSurfaceState};
use smithay::wayland::shell::wlr_layer::{Anchor, LayerSurfaceCachedState};
use smithay::{
    reexports::{
        calloop::Interest,
        wayland_server::{Client, Resource, protocol::wl_buffer::WlBuffer},
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{
            BufferAssignment, CompositorClientState, CompositorHandler, CompositorState,
            RectangleKind, SurfaceAttributes, TraversalAction, add_blocker, add_pre_commit_hook,
            get_parent, is_sync_subsurface, with_states, with_surface_tree_upward,
        },
        dmabuf::get_dmabuf,
        seat::WaylandFocus,
        shell::xdg::XdgToplevelSurfaceData,
        shm::{ShmHandler, ShmState},
    },
};

const MAX_OPAQUE_REGION_RECTS: usize = 64;

impl CompositorHandler for AsciiWm {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientState>()
            .expect("client has no ClientState")
            .compositor_state
    }

    fn destroyed(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        if let Some(window) = self.window_for_surface(surface) {
            let fs_output = self.find_fullscreen_output_for_surface(surface);
            let fullscreen_centre = self.fullscreen_centre_of(fs_output.as_ref());
            self.snapshot_closing_window(
                &window,
                surface,
                fs_output.as_ref(),
                fullscreen_centre,
                false,
            );
        }
        self.cleanup_surface_state(surface);
        self.lock_surfaces
            .retain(|_, ls| ls.wl_surface() != surface);
        self.stage
            .remove_from_history_matching(|w| w.wl_surface().as_deref() == Some(surface));
        self.reap_dead_fullscreen();
    }

    fn new_surface(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        add_pre_commit_hook::<AsciiWm, _>(surface, |_state, _dh, surface| {
            with_states(surface, |states| {
                if states
                    .data_map
                    .get::<LayerDestroyedMarker>()
                    .is_some_and(|m| m.0.load(std::sync::atomic::Ordering::Relaxed))
                {
                    let mut guard = states.cached_state.get::<LayerSurfaceCachedState>();
                    guard.pending().anchor =
                        Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT;
                    drop(guard);
                    let discarded = states
                        .cached_state
                        .get::<SurfaceAttributes>()
                        .pending()
                        .buffer
                        .replace(BufferAssignment::Removed);
                    if let Some(BufferAssignment::NewBuffer(buffer)) = discarded {
                        let held_by_renderer = states
                            .data_map
                            .get::<RendererSurfaceStateUserData>()
                            .is_some_and(|data| {
                                data.lock().unwrap().buffer().is_some_and(|b| b == buffer)
                            });
                        if !held_by_renderer {
                            buffer.release();
                        }
                    }
                }

                neutralise_orphaned_lock_commit(states);
            });
        });

        add_pre_commit_hook::<AsciiWm, _>(surface, |state, _dh, surface| {
            state.capture_unmap_snapshot(surface);
            state.capture_close_pixels_on_unmap(surface);
            state.stash_resize_content(surface);
        });

        add_pre_commit_hook::<AsciiWm, _>(surface, |state, _dh, surface| {
            let maybe_dmabuf = with_states(surface, |surface_data| {
                surface_data
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .pending()
                    .buffer
                    .as_ref()
                    .and_then(|assignment| match assignment {
                        BufferAssignment::NewBuffer(buffer) => get_dmabuf(buffer).cloned().ok(),
                        _ => None,
                    })
            });
            let Some(dmabuf) = maybe_dmabuf else { return };
            let Ok((blocker, source)) = dmabuf.generate_blocker(Interest::READ) else {
                return;
            };
            let Some(client) = surface.client() else {
                return;
            };
            let inserted = state
                .loop_handle
                .insert_source(source, move |_, _, data: &mut AsciiWm| {
                    if let Some(client_state) = client.get_data::<ClientState>() {
                        let dh = data.display_handle.clone();
                        client_state.compositor_state.blocker_cleared(data, &dh);
                    }
                    Ok(())
                })
                .is_ok();
            if inserted {
                add_blocker(surface, blocker);
            }
        });
    }

    fn commit(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        self.commits_since_render = self.commits_since_render.wrapping_add(1);

        self.mark_dirty_for_surface(surface);

        if !self
            .decorations
            .contains_key(&DecorationKey::Surface(surface.id()))
        {
            with_states(surface, |states| {
                if states.data_map.get::<XdgToplevelSurfaceData>().is_none() {
                    return;
                }
                let applied = states
                    .data_map
                    .get::<std::sync::Mutex<asciiwm::config::AppliedWindowRule>>()
                    .and_then(|m| m.lock().ok())
                    .map(|guard| guard.clone());
                let mode = asciiwm::config::effective_decoration_mode(
                    applied.as_ref().and_then(|r| r.decoration.as_ref()),
                    &self.config.decorations.default_mode,
                );
                if matches!(mode, asciiwm::config::DecorationMode::None) {
                    return;
                }
                let corner_radius = asciiwm::config::effective_corner_radius(
                    applied.as_ref(),
                    mode,
                    &self.config.decorations,
                );
                let mut guard = states.cached_state.get::<SurfaceAttributes>();
                let attrs = guard.current();
                if let Some(ref mut region) = attrs.opaque_region {
                    let Some(bounds) = region
                        .rects
                        .iter()
                        .filter(|(k, _)| matches!(k, RectangleKind::Add))
                        .map(|(_, r)| *r)
                        .reduce(|a, b| a.merge(b))
                    else {
                        return;
                    };
                    let r = corner_radius + 2;
                    if bounds.size.w > 2 * r && bounds.size.h > 2 * r {
                        let (x, y, w, h) =
                            (bounds.loc.x, bounds.loc.y, bounds.size.w, bounds.size.h);
                        for corner in [
                            Rectangle::new((x, y).into(), (r, r).into()),
                            Rectangle::new((x + w - r, y).into(), (r, r).into()),
                            Rectangle::new((x + w - r, y + h - r).into(), (r, r).into()),
                            Rectangle::new((x, y + h - r).into(), (r, r).into()),
                        ] {
                            region.rects.push((RectangleKind::Subtract, corner));
                        }
                    }
                }
            });
        }

        if !is_sync_subsurface(surface) {
            with_surface_tree_upward(
                surface,
                (),
                |_, _, _| TraversalAction::DoChildren(()),
                |_, states, _| {
                    let mut guard = states.cached_state.get::<SurfaceAttributes>();
                    let attrs = guard.current();
                    if attrs
                        .opaque_region
                        .as_ref()
                        .is_some_and(|region| region.rects.len() > MAX_OPAQUE_REGION_RECTS)
                    {
                        attrs.opaque_region = None;
                    }
                },
                |_, _, _| true,
            );
        }

        smithay::backend::renderer::utils::on_commit_buffer_handler::<AsciiWm>(surface);

        if matches!(&self.dnd_icon, Some(icon) if &icon.surface == surface) {
            let dnd_icon = self.dnd_icon.as_mut().unwrap();
            with_states(&dnd_icon.surface, |states| {
                let buffer_delta = states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .current()
                    .buffer_delta
                    .take()
                    .unwrap_or_default();
                dnd_icon.offset += buffer_delta;
            });
        }

        if let crate::state::SessionLock::Pending {
            ref mut ready_outputs,
            ..
        } = self.session_lock
            && let Some(output) = self
                .lock_surfaces
                .iter()
                .find(|(_, ls)| ls.wl_surface() == surface)
                .map(|(o, _)| o.clone())
        {
            ready_outputs.insert(output);

            let all_ready = self.lock_surfaces.keys().all(|o| ready_outputs.contains(o));
            if all_ready {
                self.cancel_pending_deadline();
                let old =
                    std::mem::replace(&mut self.session_lock, crate::state::SessionLock::Unlocked);
                if let crate::state::SessionLock::Pending { locker, .. } = old {
                    self.enter_locked(locker);
                }
            }
            return;
        }

        if self.session_lock.is_locked()
            && self
                .lock_surfaces
                .values()
                .any(|ls| ls.wl_surface() == surface)
        {
            self.focus_lock_surface();
        }

        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            let window = self.window_for_surface(&root);
            if let Some(window) = window {
                window.on_commit();
                self.resolve_window_animation_commit(&window);

                self.place_if_pending(&window, &root);

                self.handle_resize_commit(&window, &root);

                if let Some(&PendingRecenter { pre_exit_size, .. }) =
                    self.pending_recenter.get(&root.id())
                {
                    let geo = window.geometry();
                    if geo.size.w > 0
                        && geo.size.h > 0
                        && geo.size != pre_exit_size
                        && let Some(new_loc) = self.owed_loc(&window, geo.size)
                    {
                        self.stage
                            .set_position(&StageWindow::Client(window.clone()), new_loc);
                        self.refresh_stable_snap_rect(&StageWindow::Client(window.clone()));
                        self.pending_recenter.remove(&root.id());
                        self.session_store_mark_dirty();
                    }
                }

                self.recentre_fullscreen_window(&window);

                self.front_window_committed(&window, &root);

                self.settle_adopted_stable_rect(&window, &root);

                self.reflow_grown_snapped_window(&window, &root);

                if self
                    .image_copy_capture_state
                    .has_parked_toplevel_frame(&root)
                {
                    super::wake_capture_output(self, &PendingCaptureKind::Toplevel(root.clone()));
                }
            }
        }

        if self.handle_canvas_layer_commit(surface) {
            return;
        }

        if self.handle_layer_commit(surface) {
            self.popups.commit(surface);
            return;
        }

        self.popups.commit(surface);

        ensure_initial_configure(surface, self);
    }
}

fn ensure_initial_configure(
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    state: &AsciiWm,
) {
    if let Some(window) = state
        .stage
        .windows()
        .find(|w| w.wl_surface().as_deref() == Some(surface))
    {
        let Some(toplevel) = window.toplevel() else {
            return;
        };
        let initial_configure_sent =
            smithay::wayland::compositor::with_states(toplevel.wl_surface(), |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .unwrap()
                    .lock()
                    .unwrap()
                    .initial_configure_sent
            });
        if !initial_configure_sent {
            toplevel.send_configure();
        }
    }
}

fn neutralise_orphaned_lock_commit(states: &smithay::wayland::compositor::SurfaceData) {
    let Some(marker) = states.data_map.get::<LockRoleMarker>() else {
        return;
    };
    if !marker.configured.load(Ordering::Relaxed) {
        return;
    }
    let Some(attributes) = states.data_map.get::<LockSurfaceData>() else {
        return;
    };

    let mut attributes = attributes.lock().unwrap();
    let orphaned = marker.role_destroyed(&attributes);
    if !orphaned {
        return;
    }
    marker.orphaned.store(true, Ordering::Relaxed);

    if attributes.last_acked.is_none() {
        attributes.last_acked = Some(LockSurfaceConfigure {
            state: LockSurfaceState::default(),
            serial: SERIAL_COUNTER.next_serial(),
        });
    }
    drop(attributes);

    let discarded = states
        .cached_state
        .get::<SurfaceAttributes>()
        .pending()
        .buffer
        .take();
    if let Some(BufferAssignment::NewBuffer(buffer)) = discarded {
        let held_by_renderer = states
            .data_map
            .get::<RendererSurfaceStateUserData>()
            .is_some_and(|data| data.lock().unwrap().buffer().is_some_and(|b| b == buffer));
        if !held_by_renderer {
            buffer.release();
        }
    }
}

impl AsciiWm {
    fn handle_canvas_layer_commit(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) -> bool {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }

        let idx = self
            .canvas_layers
            .iter()
            .position(|cl| cl.surface.wl_surface() == &root);
        let Some(idx) = idx else {
            return false;
        };

        crate::state::layer_just_mapped(&self.canvas_layers[idx].surface);

        if self.canvas_layers[idx].position.is_none() {
            let geo = self.canvas_layers[idx].surface.bbox();
            if geo.size.w > 0 && geo.size.h > 0 {
                let (rx, ry) = self.canvas_layers[idx].rule_position;
                let chrome = self.canvas_layer_chrome(idx);
                self.canvas_layers[idx].position =
                    Some(asciiwm::canvas::rule_to_content(rx, ry, geo.size, chrome));
            }
        }

        let requested = with_states(&root, |states| {
            let mut guard = states.cached_state.get::<LayerSurfaceCachedState>();
            guard.current().size
        });
        let output_size = crate::state::output_logical_size(&self.canvas_layers[idx].output);
        let fill = |requested: i32, output: i32| if requested > 0 { requested } else { output };
        let size = smithay::utils::Size::from((
            fill(requested.w, output_size.w),
            fill(requested.h, output_size.h),
        ));
        if !crate::state::layer_awaits_initial_commit(&self.canvas_layers[idx].surface)
            && (crate::state::layer_owes_initial_configure(&root)
                || self.canvas_layers[idx].configured_size != Some(size))
        {
            let layer = self.canvas_layers[idx].surface.layer_surface();
            layer.with_pending_state(|state| state.size = Some(size));
            layer.send_configure();
            self.canvas_layers[idx].configured_size = Some(size);
        }

        if self.canvas_layers[idx].position.is_none() {
            crate::handlers::layer_shell::send_layer_preferred_scale(
                &self.canvas_layers[idx].surface,
                &self.canvas_layers[idx].output,
            );
        }

        let layer = self.canvas_layers[idx].surface.clone();
        self.drop_unmapped_layer_claims(&layer);
        self.update_keyboard_focus(smithay::utils::SERIAL_COUNTER.next_serial());

        self.popups.commit(surface);
        true
    }

    fn handle_layer_commit(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) -> bool {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }

        let output = self.space.outputs().cloned().collect::<Vec<_>>();
        let mut found_output = None;
        for o in &output {
            let map = layer_map_for_output(o);
            if map
                .layer_for_surface(&root, smithay::desktop::WindowSurfaceType::ALL)
                .is_some()
            {
                found_output = Some(o.clone());
                break;
            }
        }

        let Some(output) = found_output else {
            return false;
        };

        let mut map = layer_map_for_output(&output);
        map.arrange();

        let desktop_layer = map
            .layer_for_surface(&root, smithay::desktop::WindowSurfaceType::ALL)
            .cloned();
        if let Some(desktop_layer) = &desktop_layer {
            crate::handlers::layer_shell::send_layer_preferred_scale(desktop_layer, &output);
        }

        drop(map);

        if let Some(desktop_layer) = desktop_layer {
            let just_mapped = crate::state::layer_just_mapped(&desktop_layer);
            self.drop_unmapped_layer_claims(&desktop_layer);
            if just_mapped {
                self.claim_on_demand_layer_at_map(&desktop_layer);
            }
            if crate::state::layer_owes_initial_configure(&root)
                && !crate::state::layer_awaits_initial_commit(&desktop_layer)
            {
                desktop_layer.layer_surface().send_configure();
            }
            self.update_keyboard_focus(smithay::utils::SERIAL_COUNTER.next_serial());
        }

        true
    }

    fn handle_resize_commit(
        &mut self,
        window: &smithay::desktop::Window,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        let resize_state = with_states(surface, |states| {
            *states
                .data_map
                .get_or_insert(|| RefCell::new(ResizeState::Idle))
                .borrow()
        });

        let (edges, initial_screen_pos, last_committed_size) = match resize_state {
            ResizeState::Resizing {
                edges,
                initial_screen_pos,
                last_committed_size,
            }
            | ResizeState::WaitingForLastCommit {
                edges,
                initial_screen_pos,
                last_committed_size,
            } => (edges, initial_screen_pos, last_committed_size),
            ResizeState::Idle => {
                if self
                    .pending_resizes
                    .get(&surface.id())
                    .is_some_and(|r| r.is_live(window))
                {
                    self.session_store_mark_dirty();
                }
                return;
            }
        };

        let current_geo = window.geometry();

        let placement_owns_size = self.placement_owns_size(window);

        if initial_screen_pos.is_some() {
            if let Some(site) = self.stage.pin_of(window).cloned() {
                let mut new_sp = site.screen_pos;
                if !placement_owns_size {
                    if has_top(edges) {
                        new_sp.y = site.screen_pos.y + (last_committed_size.h - current_geo.size.h);
                    }
                    if has_left(edges) {
                        new_sp.x = site.screen_pos.x + (last_committed_size.w - current_geo.size.w);
                    }
                }
                self.stage.set_pin(
                    window,
                    asciiwm::stage::PinnedSite {
                        output: site.output.clone(),
                        screen_pos: new_sp,
                    },
                );
                if let Some(output) = self.output_by_name(&site.output) {
                    let (camera, zoom) = {
                        let os = crate::state::output_state(&output);
                        (os.camera, os.zoom)
                    };
                    let canvas = asciiwm::canvas::CanvasLoc::rounded(
                        asciiwm::canvas::screen_to_canvas(
                            asciiwm::canvas::ScreenPos(new_sp.to_f64()),
                            camera,
                            zoom,
                        )
                        .0,
                    );
                    self.map_window(window.clone(), canvas, false);
                }
            }
        } else if let Some(current_pos) = self.stage.position_of(window) {
            let mut shift = smithay::utils::Point::<i32, smithay::utils::Logical>::default();
            if !placement_owns_size {
                if has_top(edges) {
                    shift.y = last_committed_size.h - current_geo.size.h;
                }
                if has_left(edges) {
                    shift.x = last_committed_size.w - current_geo.size.w;
                }
            }
            self.map_window(window.clone(), current_pos + shift, false);
        }

        let size_changed = current_geo.size != last_committed_size;
        if size_changed {
            self.render.blur_geometry_generation += 1;
        }

        if matches!(resize_state, ResizeState::WaitingForLastCommit { .. }) {
            if !self.stage.is_fit(window)
                && !self.stage.is_fill(window)
                && !self.stage.is_fullscreen(window)
                && crate::state::answered_configured_size(window)
            {
                self.stage.set_restore_size(window, current_geo.size);
            }
            with_states(surface, |states| {
                states
                    .data_map
                    .get_or_insert(|| RefCell::new(ResizeState::Idle))
                    .replace(ResizeState::Idle);
            });
            self.refresh_stable_snap_rect(&StageWindow::Client(window.clone()));
            self.schedule_deferred_adoptions();
        } else if size_changed {
            with_states(surface, |states| {
                states
                    .data_map
                    .get_or_insert(|| RefCell::new(ResizeState::Idle))
                    .replace(ResizeState::Resizing {
                        edges,
                        initial_screen_pos,
                        last_committed_size: current_geo.size,
                    });
            });
        }
    }

    fn settle_adopted_stable_rect(
        &mut self,
        window: &smithay::desktop::Window,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        let Some(&adopt_size) = self.pending_adopt_settle.get(&surface.id()) else {
            return;
        };
        const EPS: i32 = 1;
        let size = window.geometry().size;
        if (size.w - adopt_size.w).abs() > EPS || (size.h - adopt_size.h).abs() > EPS {
            return;
        }
        let client = StageWindow::Client(window.clone());
        if self.snap_rect_for(&client).is_none() {
            return;
        }
        self.pending_adopt_settle.remove(&surface.id());
        self.refresh_stable_snap_rect(&client);
    }

    fn reflow_grown_snapped_window(
        &mut self,
        window: &smithay::desktop::Window,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        let resize_state = with_states(surface, |states| {
            *states
                .data_map
                .get_or_insert(|| RefCell::new(ResizeState::Idle))
                .borrow()
        });
        if !matches!(resize_state, ResizeState::Idle) {
            return;
        }
        if self.is_window_fullscreen(window)
            || self.stage.is_fit(window)
            || self.stage.is_fill(window)
        {
            return;
        }

        let Some(&stable) = self.stable_snap_rects.get(&surface.id()) else {
            return;
        };
        let Some(current) = self.snap_rect_for(&StageWindow::Client(window.clone())) else {
            return;
        };

        const EPS: f64 = 1.0;
        let grew = (current.x_high - current.x_low) > (stable.x_high - stable.x_low) + EPS
            || (current.y_high - current.y_low) > (stable.y_high - stable.y_low) + EPS;
        if !grew {
            return;
        }

        if self.pending_recenter.contains_key(&surface.id()) {
            return;
        }

        if crate::state::owes_a_configured_size(window) {
            return;
        }

        let gap = self.config.snap_gap;
        let own_place = self.place_behind(window);
        let others: Vec<(StageWindow, asciiwm::layout::snap::SnapRect)> = self
            .stage
            .windows()
            .filter_map(|w| {
                if w == window {
                    return None;
                }
                let rect = self.snap_rect_for(w)?;
                let place = w.client().and_then(|w| self.place_behind(w));
                let place_rect = match place {
                    Some(place) if place == *window => Some(stable),
                    Some(place) => self.snap_rect_for(&place),
                    None => (own_place.as_ref() == Some(w)).then_some(stable),
                };
                if place_rect.is_some_and(|place| place.overlaps(&rect)) {
                    return None;
                }
                Some((w.clone(), rect))
            })
            .collect();

        let anchor = others
            .iter()
            .find(|(_, r)| asciiwm::layout::cluster::adjacent_side(&stable, r, gap).is_some())
            .map(|(w, _)| w.clone());
        let Some(anchor) = anchor else {
            return;
        };

        if !others.iter().any(|(_, r)| current.overlaps(r)) {
            return;
        }

        let content_size = window.geometry().size;
        let chrome = self.element_chrome(window);
        let Some(new_loc) = self.reflow_adjacent_to(&anchor, window, content_size, chrome) else {
            return;
        };
        if self.stage.position_of(window) == Some(new_loc) {
            return;
        }
        self.map_window(window.clone(), new_loc, false);
        self.refresh_stable_snap_rect(&StageWindow::Client(window.clone()));

        const FULLY_VISIBLE: f64 = 0.999;
        if self.focused_window().as_ref() == Some(window)
            && !self.window_visible_at_least(window, FULLY_VISIBLE)
        {
            self.navigate_to_window(window, NavZoom::Keep);
        }
    }
}

impl BufferHandler for AsciiWm {
    fn buffer_destroyed(&mut self, _buffer: &WlBuffer) {}
}

impl ShmHandler for AsciiWm {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}
