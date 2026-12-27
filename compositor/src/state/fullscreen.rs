use smithay::{
    desktop::Window,
    output::Output,
    utils::{Logical, Point, Rectangle, Size},
    wayland::seat::WaylandFocus,
};

use super::window_animation::{AnimSpace, ContentPolicy, GeometryRole};
use super::{AsciiWm, FocusTarget, StageWindow};
use crate::input::constraint::{deactivate_constraint, find_constraint};
use crate::surface_tree::focus_belongs_to_toplevel;
use asciiwm::canvas::CanvasLoc;
use asciiwm::window_ext::WindowExt;

impl AsciiWm {
    pub fn is_fullscreen(&self) -> bool {
        self.active_output()
            .is_some_and(|o| self.is_output_fullscreen(&o))
    }

    pub fn is_output_fullscreen(&self, output: &Output) -> bool {
        self.stage.fullscreen_on(&output.name()).is_some()
    }

    pub fn is_window_fullscreen<Q>(&self, window: &Q) -> bool
    where
        StageWindow: PartialEq<Q>,
    {
        self.stage.is_fullscreen(window)
    }

    pub fn fullscreen_window_on(&self, output: &Output) -> Option<Window> {
        self.stage
            .fullscreen_on(&output.name())
            .and_then(|fs| fs.window.client())
            .cloned()
    }

    pub fn active_fullscreen_window(&self) -> Option<Window> {
        self.active_output()
            .and_then(|o| self.fullscreen_window_on(&o))
    }

    pub fn resolve_fullscreen_output(
        &self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
        client_output: Option<smithay::output::Output>,
    ) -> Option<smithay::output::Output> {
        if client_output.is_none()
            && let Some(current) = self.find_fullscreen_output_for_surface(surface)
        {
            return Some(current);
        }

        asciiwm::config::applied_rule(surface)
            .and_then(|r| r.output)
            .and_then(|name| self.space.outputs().find(|o| o.name() == name).cloned())
            .or(client_output)
            .or_else(|| {
                self.window_for_surface(surface)
                    .and_then(|w| self.stage.pin_of(&w).map(|site| site.output.clone()))
                    .and_then(|name| self.output_by_name(&name))
            })
            .or_else(|| self.active_output())
    }

    pub fn enter_fullscreen(
        &mut self,
        window: &Window,
        target_output: Option<smithay::output::Output>,
    ) {
        if window
            .wl_surface()
            .as_ref()
            .and_then(|s| asciiwm::config::applied_rule(s))
            .is_some_and(|r| r.is_widget())
        {
            return;
        }
        let Some(output) = target_output
            .filter(|o| self.space.outputs().any(|x| x == o))
            .or_else(|| self.active_output())
        else {
            return;
        };

        if self
            .stage
            .fullscreen_on(&output.name())
            .is_some_and(|fs| &fs.window == window)
        {
            window.enter_fullscreen_configure(super::output_logical_size(&output));
            return;
        }

        if let Some(other) = window
            .wl_surface()
            .and_then(|s| self.find_fullscreen_output_for_surface(&s))
            && other != output
        {
            self.exit_fullscreen_on(&other);
        }

        if self.is_output_fullscreen(&output) {
            if let Some(displaced) = self
                .stage
                .fullscreen_on(&output.name())
                .map(|fs| fs.window.clone())
            {
                displaced.set_activated(false);
            }
            self.exit_fullscreen_on(&output);
        }

        self.record_drawn_size(window);
        self.drop_owed_recenter(window);

        let viewport_size = super::output_logical_size(&output);
        let saved_location = self.stage.position_of(window).unwrap_or_default();
        let windowed_size = window.geometry().size;
        let pre_pin_site = self.stage.pin_of(window).cloned();

        let saved_size = if self.stage.is_fill(window) || self.stage.is_fit(window) {
            super::configured_window_size(window)
        } else {
            self.own_size(window)
        };

        let (saved_camera, saved_zoom) = {
            let os = super::output_state(&output);
            (os.camera, os.zoom)
        };

        const MIN_RESTORE_FLOOR: i32 = 100;
        let cons = crate::grabs::SizeConstraints::for_window(window);
        let (saved_size, saved_location) = if saved_size.w < cons.min.w.max(MIN_RESTORE_FLOOR)
            || saved_size.h < cons.min.h.max(MIN_RESTORE_FLOOR)
        {
            let size = Size::from((
                (viewport_size.w / 2).max(cons.min.w),
                (viewport_size.h / 2).max(cons.min.h),
            ));
            let loc = CanvasLoc::truncated(Point::from((
                saved_camera.x + viewport_size.w as f64 / 2.0 / saved_zoom,
                saved_camera.y + viewport_size.h as f64 / 2.0 / saved_zoom,
            ))) - Point::from((size.w / 2, size.h / 2));
            self.stage.set_drawn_size(window, None);
            (size, loc)
        } else {
            (saved_size, saved_location)
        };

        let saved_pinned = self.stage.take_pin(window);

        self.stage
            .set_fullscreen(&output.name(), window.clone(), saved_location, saved_size);
        if window.geometry().size != viewport_size {
            self.stage
                .set_fullscreen_awaiting_size(&output.name(), Some(window.geometry().size));
        }
        super::output_state(&output).fullscreen_return = Some(super::FullscreenReturn {
            camera: saved_camera,
            zoom: saved_zoom,
            pinned: saved_pinned,
        });

        self.activate_riding_batch(window);
        window.enter_fullscreen_configure(viewport_size);

        {
            let mut os = super::output_state(&output);
            os.zoom = 1.0;
            os.zoom_target = None;
            os.zoom_animation_anchor = None;
            os.camera_target = None;
            os.momentum.stop();
            os.overview_return = None;
        }

        let park = CanvasLoc::rounded(super::output_state(&output).camera);
        super::output_state(&output).camera = park.to_f64();

        self.map_window(window.clone(), park, false);

        let (from_loc, from_size): (CanvasLoc, Size<i32, Logical>) =
            if let Some(site) = pre_pin_site.as_ref() {
                (
                    park + site.screen_pos,
                    Size::from((windowed_size.w.max(1), windowed_size.h.max(1))),
                )
            } else {
                (
                    park.moved_by(Point::from((
                        ((saved_location.x() - saved_camera.x) * saved_zoom).round(),
                        ((saved_location.y() - saved_camera.y) * saved_zoom).round(),
                    ))),
                    Size::from((
                        (windowed_size.w as f64 * saved_zoom).round().max(1.0) as i32,
                        (windowed_size.h as f64 * saved_zoom).round().max(1.0) as i32,
                    )),
                )
            };
        self.begin_geometry_animation_seeded(
            window,
            Rectangle::new(from_loc.to_f64(), from_size.to_f64()),
            AnimSpace::Canvas,
            Some(viewport_size),
            GeometryRole::FullscreenEntry {
                was_pinned: pre_pin_site.is_some(),
            },
            ContentPolicy::Cap,
            Some(park),
        );

        self.raise_window(window, false);
        self.enforce_below_windows();
        self.update_output_from_camera();

        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        let focus = window.wl_surface().map(|s| FocusTarget(s.into_owned()));
        self.set_window_focus(focus, serial);

        let on_active_output = self.active_output().as_ref() == Some(&output);
        if on_active_output
            && !self.session_lock.is_locked()
            && let Some(wl_surface) = window.wl_surface()
        {
            let pointer = self.seat.get_pointer().unwrap();
            let canvas_pos = pointer.current_location();
            let in_saved_view = canvas_pos.x >= saved_camera.x
                && canvas_pos.x < saved_camera.x + viewport_size.w as f64 / saved_zoom
                && canvas_pos.y >= saved_camera.y
                && canvas_pos.y < saved_camera.y + viewport_size.h as f64 / saved_zoom;
            let new_pos = if in_saved_view {
                Point::from((
                    (canvas_pos.x - saved_camera.x) * saved_zoom + park.x(),
                    (canvas_pos.y - saved_camera.y) * saved_zoom + park.y(),
                ))
            } else {
                canvas_pos
            };

            if self.locked_to(&wl_surface) {
                pointer.set_location(new_pos);
                return;
            }

            if let Some(old) = pointer.current_focus()
                && let Some((constraining, _)) = find_constraint(&old.0, &pointer)
            {
                deactivate_constraint(&constraining, &pointer);
            }
            let origin =
                crate::input::window_origin_for_surface(self, &wl_surface).unwrap_or_default();
            let time = crate::input::monotonic_time();
            self.dispatch_compositor_pointer_motion(
                Some((FocusTarget(wl_surface.into_owned()), origin)),
                new_pos,
                serial,
                time,
            );
            pointer.frame(self);
            self.maybe_activate_pointer_constraint();
        }
    }

    pub fn exit_fullscreen(&mut self) {
        let Some(output) = self.active_output() else {
            return;
        };
        self.exit_fullscreen_on(&output);
    }

    pub fn exit_fullscreen_on(&mut self, output: &smithay::output::Output) {
        let ret = super::output_state(output).fullscreen_return.take();
        let entry = self.stage.take_fullscreen(&output.name());
        debug_assert_eq!(
            ret.is_some(),
            entry.is_some(),
            "fullscreen halves diverged for {}",
            output.name()
        );
        let (Some(ret), Some(entry)) = (ret, entry) else {
            return;
        };

        let parked_camera = super::output_state(output).camera;
        let parked_zoom = super::output_state(output).zoom;
        let parked_loc = self
            .stage
            .position_of(&entry.window)
            .unwrap_or_else(|| CanvasLoc::rounded(parked_camera));
        let cur_screen: Option<(Point<f64, Logical>, Size<f64, Logical>)> =
            self.stage.id_of(&entry.window).map(|id| {
                let v = self.geometry_seed(id, parked_loc, entry.window.geometry().size);
                (
                    Point::from((
                        (v.loc.x - parked_camera.x) * parked_zoom,
                        (v.loc.y - parked_camera.y) * parked_zoom,
                    )),
                    Size::from((v.size.w * parked_zoom, v.size.h * parked_zoom)),
                )
            });

        entry.window.exit_fullscreen_configure(entry.saved_size);

        let bar = self.window_ssd_bar(&entry.window) as f64;
        let keeps_corner = self.stage.is_fill(&entry.window) || self.stage.is_fit(&entry.window);
        let target_center = (!keeps_corner)
            .then(|| super::visual_frame_center(entry.saved_location, entry.saved_size, bar));
        self.establish_exit_placement(
            &entry.window,
            entry.saved_location,
            entry.saved_size,
            target_center,
            false,
        );

        let was_pinned = ret.pinned.is_some();
        if let Some(site) = ret.pinned {
            self.stage.drop_from_focus_history(&entry.window);
            self.stage.set_pin(&entry.window, site);
        }
        self.restore_fullscreen_view(output, ret.camera, ret.zoom);
        if was_pinned {
            self.sync_pinned_locs();
        }

        if let Some((screen_loc, screen_size)) = cur_screen {
            let (seed, space) = if let Some(site) = self.stage.pin_of(&entry.window) {
                (
                    Rectangle::new(screen_loc, screen_size),
                    AnimSpace::Screen(site.output.clone()),
                )
            } else {
                let seed_loc = Point::from((
                    ret.camera.x + screen_loc.x / ret.zoom,
                    ret.camera.y + screen_loc.y / ret.zoom,
                ));
                let seed_size = Size::from((screen_size.w / ret.zoom, screen_size.h / ret.zoom));
                (Rectangle::new(seed_loc, seed_size), AnimSpace::Canvas)
            };
            if let Some(client) = entry.window.client() {
                self.begin_geometry_animation_seeded(
                    client,
                    seed,
                    space,
                    Some(entry.saved_size),
                    GeometryRole::FullscreenExit {
                        output: output.name(),
                    },
                    ContentPolicy::Cap,
                    None,
                );
            }
        }

        self.update_keyboard_focus(smithay::utils::SERIAL_COUNTER.next_serial());
    }

    pub(crate) fn fullscreen_hiding_dialog(&self, window: &Window) -> Option<(Output, bool)> {
        let chain = self.ancestors(window);
        let parent = chain.first()?;
        let fullscreen_of = |w: &Window| {
            w.wl_surface()
                .and_then(|s| self.find_fullscreen_output_for_surface(&s))
        };
        let shown_elsewhere = || {
            self.space.outputs().any(|o| {
                !self.is_output_fullscreen(o)
                    && (self.window_intersects_viewport_on(parent, o)
                        || self
                            .stage
                            .pin_of(parent)
                            .is_some_and(|pin| pin.output == o.name()))
            })
        };
        let output = fullscreen_of(parent).or_else(|| {
            (!shown_elsewhere())
                .then(|| chain.iter().find_map(fullscreen_of))
                .flatten()
        })?;
        let intent = self.window_focus_surface();
        let on_chain = chain.iter().any(|w| {
            w.wl_surface()
                .zip(intent)
                .is_some_and(|(s, t)| focus_belongs_to_toplevel(&t.0, &s))
        });
        Some((output, on_chain))
    }

    pub(crate) fn end_fullscreen_for_dialog(
        &mut self,
        output: &Output,
        dialog_takes_keyboard: bool,
    ) {
        if dialog_takes_keyboard && let Some(window) = self.fullscreen_window_on(output) {
            window.set_activated(false);
        }
        self.exit_fullscreen_on(output);
    }

    pub(crate) fn restore_fullscreen_view(
        &mut self,
        output: &smithay::output::Output,
        camera: Point<f64, Logical>,
        zoom: f64,
    ) {
        let (parked_camera, parked_zoom) = {
            let os = super::output_state(output);
            (os.camera, os.zoom)
        };
        {
            let mut os = super::output_state(output);
            os.camera = camera;
            os.zoom = zoom;
            os.sharp_rest = asciiwm::sharp_zoom::ZoomRest::seeded(zoom);
        }
        self.recompute_canvas_density();
        self.cancel_animations_on(output);
        self.update_output_from_camera();

        let pointer = self.seat.get_pointer().unwrap();
        let canvas_pos = pointer.current_location();
        let size = super::output_logical_size(output);
        let in_parked_view = canvas_pos.x >= parked_camera.x
            && canvas_pos.x < parked_camera.x + size.w as f64 / parked_zoom
            && canvas_pos.y >= parked_camera.y
            && canvas_pos.y < parked_camera.y + size.h as f64 / parked_zoom;
        if in_parked_view {
            let new_pos = Point::from((
                (canvas_pos.x - parked_camera.x) * parked_zoom / zoom + camera.x,
                (canvas_pos.y - parked_camera.y) * parked_zoom / zoom + camera.y,
            ));
            if new_pos != canvas_pos {
                self.warp_pointer(new_pos);
            }
        }
    }

    pub fn reap_dead_fullscreen(&mut self) {
        use smithay::utils::IsAlive;
        let dead: Vec<String> = self
            .stage
            .fullscreen_entries()
            .filter(|(_, fs)| !fs.window.alive())
            .map(|(name, _)| name.clone())
            .collect();
        for name in &dead {
            self.stage.take_fullscreen(name);
            let Some(output) = self.output_by_name(name) else {
                continue;
            };
            let ret = super::output_state(&output).fullscreen_return.take();
            if let Some(ret) = ret {
                self.restore_fullscreen_view(&output, ret.camera, ret.zoom);
            }
        }
    }

    pub fn resize_fullscreen_for_output(
        &mut self,
        output: &smithay::output::Output,
        new_size: smithay::utils::Size<i32, smithay::utils::Logical>,
    ) {
        let Some(fs) = self.stage.fullscreen_on(&output.name()) else {
            return;
        };
        fs.window.enter_fullscreen_configure(new_size);
    }

    pub fn resize_lock_surface_for_output(
        &self,
        output: &smithay::output::Output,
        new_size: smithay::utils::Size<i32, smithay::utils::Logical>,
    ) {
        let Some(surface) = self.lock_surfaces.get(output) else {
            return;
        };
        let destroyed = smithay::wayland::compositor::with_states(surface.wl_surface(), |states| {
            let marker = states.data_map.get::<crate::handlers::LockRoleMarker>();
            let attributes = states
                .data_map
                .get::<smithay::wayland::session_lock::LockSurfaceData>();
            marker
                .unwrap()
                .role_destroyed(&attributes.unwrap().lock().unwrap())
        });
        if destroyed {
            return;
        }
        surface.with_pending_state(|state| {
            state.size = Some((new_size.w as u32, new_size.h as u32).into());
        });
        surface.send_configure();
    }

    pub fn recentre_fullscreen_window(&mut self, window: &Window) {
        let Some(surface) = window.wl_surface() else {
            return;
        };
        let Some(output) = self.find_fullscreen_output_for_surface(&surface) else {
            return;
        };
        let Some(entry) = self.stage.fullscreen_on(&output.name()) else {
            return;
        };
        let stored = entry.centre_offset;
        let viewport = super::output_logical_size(&output);
        let size = window.geometry().size;
        let offset = Point::from((
            ((viewport.w - size.w) / 2).max(0),
            ((viewport.h - size.h) / 2).max(0),
        ));
        let awaiting = entry.awaiting_size.is_some();
        if offset == stored && !awaiting {
            return;
        }
        let owes = super::owes_a_configured_size(window);
        if awaiting && !owes {
            self.stage
                .set_fullscreen_awaiting_size(&output.name(), None);
        }
        if offset == stored || owes {
            return;
        }
        let element = StageWindow::Client(window.clone());
        let Some(position) = self.stage.position_of(&element) else {
            return;
        };
        let centred = position - stored + offset;
        self.stage.set_position(&element, centred);
        self.stage
            .set_fullscreen_centre_offset(&output.name(), offset);

        let pointer = self.seat.get_pointer().unwrap();
        let constrained_here = pointer
            .current_focus()
            .is_some_and(|focus| self.window_for_surface_root(&focus.0).as_ref() == Some(window))
            && self.pointer_constraint_active();
        if constrained_here {
            let moved = pointer.current_location() + (offset - stored).to_f64();
            let origin = centred.to_f64();
            let far = origin
                + Point::from((
                    (size.w as f64 - 1.0).max(0.0),
                    (size.h as f64 - 1.0).max(0.0),
                ));
            pointer.set_location(Point::from((
                moved.x.clamp(origin.x, far.x),
                moved.y.clamp(origin.y, far.y),
            )));
        }
    }

    pub fn fullscreen_centre_of(&self, output: Option<&Output>) -> Point<i32, Logical> {
        output
            .and_then(|o| self.stage.fullscreen_on(&o.name()))
            .map(|entry| entry.centre_offset)
            .unwrap_or_default()
    }

    pub fn find_fullscreen_output_for_surface(
        &self,
        wl_surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) -> Option<smithay::output::Output> {
        let name = self
            .stage
            .fullscreen_entries()
            .find(|(_, fs)| fs.window.wl_surface().as_deref() == Some(wl_surface))
            .map(|(name, _)| name.clone())?;
        self.output_by_name(&name)
    }
}
