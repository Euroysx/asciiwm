use std::collections::HashMap;
use std::time::Duration;

use calloop::timer::{TimeoutAction, Timer};
use smithay::backend::drm::DrmError;
use smithay::desktop::Window;
use smithay::output::{Mode, Output, Scale};
use smithay::utils::{Logical, Point};
use smithay::wayland::seat::WaylandFocus;

use asciiwm::canvas::{CanvasLoc, ScreenPos, clamp_to_output};
use asciiwm::config::OutputPosition;
use asciiwm::output_scale::{LayoutRect, OutputRects, guess_scale, scale_gap};
use asciiwm::protocols::output_management::{ModeInfo, OutputHeadState};
use asciiwm::sharp_zoom::{ZoomRest, sharp_scale};
use asciiwm::stage::StageElement;

#[cfg(test)]
use super::OutputState;
use super::{
    CameraSeed, AsciiWm, ErrorSource, SessionLock, StageWindow, canvas_render_loc,
    init_output_state, output_logical_size, output_state,
};

impl AsciiWm {
    pub fn output_by_name(&self, name: &str) -> Option<Output> {
        self.space.outputs().find(|o| o.name() == name).cloned()
    }

    pub fn output_is_live(&self, output: &Output) -> bool {
        self.space.outputs().any(|o| o == output)
            && !self.disconnected_outputs.contains(&output.name())
    }

    pub fn active_output(&self) -> Option<Output> {
        self.focused_output
            .clone()
            .or_else(|| self.space.outputs().next().cloned())
    }

    pub fn output_for_window<Q>(&self, window: &Q) -> Option<Output>
    where
        StageWindow: PartialEq<Q>,
        Q: StageElement,
    {
        if let Some(site) = self.stage.pin_of(window) {
            return self.output_by_name(&site.output);
        }
        if let Some(name) = self.stage.fullscreen_output_of(window) {
            return self.output_by_name(name);
        }
        let loc = self.stage.position_of(window)?;
        let size = window.size();
        let center: Point<f64, Logical> =
            Point::from((loc.x() + size.w as f64 / 2.0, loc.y() + size.h as f64 / 2.0));
        self.active_output()
            .filter(|active| {
                !self.is_output_fullscreen(active) && self.output_shows_canvas_point(active, center)
            })
            .or_else(|| self.uncovered_output_showing_canvas_point(center))
            .or_else(|| self.output_showing_canvas_point(center))
            .or_else(|| self.active_output())
    }

    fn uncovered_output_showing_canvas_point(&self, point: Point<f64, Logical>) -> Option<Output> {
        self.space
            .outputs()
            .find(|output| {
                !self.is_output_fullscreen(output) && self.output_shows_canvas_point(output, point)
            })
            .cloned()
    }

    pub fn output_shows_canvas_point(&self, output: &Output, point: Point<f64, Logical>) -> bool {
        let (camera, zoom) = {
            let os = output_state(output);
            (os.camera, os.zoom)
        };
        let visible =
            asciiwm::canvas::visible_canvas_rect(camera, output_logical_size(output), zoom);
        visible.contains(CanvasLoc::truncated(point).to_f64())
    }

    pub fn output_showing_canvas_point(&self, point: Point<f64, Logical>) -> Option<Output> {
        self.space
            .outputs()
            .find(|output| self.output_shows_canvas_point(output, point))
            .cloned()
    }

    pub fn retire_placeholders(&mut self) {
        if self.disconnected_outputs.is_empty() {
            return;
        }
        let placeholders: Vec<Output> = self
            .space
            .outputs()
            .filter(|o| self.disconnected_outputs.contains(&o.name()))
            .cloned()
            .collect();
        for old in &placeholders {
            self.exit_fullscreen_on(old);
            old.leave_all();
            self.hold_view_for_reconnect(old);
            self.space.unmap_output(old);
            self.render.remove_output(&old.name());
        }
        self.disconnected_outputs.clear();
        self.focused_output = None;
    }

    fn hold_view_for_reconnect(&mut self, output: &Output) {
        let (camera, zoom) = self.landing_view_on(output);
        let (x, y) = asciiwm::canvas::viewport_center(camera, zoom, output_logical_size(output));
        self.unplugged_cameras
            .insert(output.name(), (CameraSeed::Center { x, y }, zoom));
        self.session_store
            .durable_cameras
            .insert(output.name(), (camera, zoom));
    }

    pub fn output_connected(
        &mut self,
        output: &Output,
        saved: &HashMap<String, (CameraSeed, f64)>,
    ) {
        self.retire_placeholders();

        let position: Point<i32, Logical> = match self
            .config
            .output_config(&output.name())
            .map(|c| &c.position)
        {
            Some(OutputPosition::Fixed(x, y)) => {
                tracing::info!(
                    "output {}: layout position ({x}, {y}) from config",
                    output.name()
                );
                (*x, *y).into()
            }
            _ => {
                let auto_x: i32 = self.space.outputs().map(|o| output_logical_size(o).w).sum();
                tracing::info!(
                    "output {}: auto layout position ({auto_x}, 0)",
                    output.name()
                );
                (auto_x, 0).into()
            }
        };
        output.change_current_state(None, None, None, Some(position));

        let logical = output_logical_size(output);
        let home = match self.canvas_bounds_connecting(Some(logical)) {
            Some(rect) => rect.nearest_inside(self.config.home),
            None => self.config.home,
        };
        let camera = Point::from((
            home.x - logical.w as f64 / 2.0,
            home.y - logical.h as f64 / 2.0,
        ));
        init_output_state(output, camera, self.config.drift, position);

        let held = self.unplugged_cameras.get(&output.name()).copied();
        if let Some((seed, saved_zoom)) = held.or_else(|| saved.get(&output.name()).copied()) {
            let zoom = if (asciiwm::canvas::MIN_ZOOM_FLOOR..=asciiwm::canvas::ZOOM_MAX_LIMIT)
                .contains(&saved_zoom)
            {
                let lower = self
                    .config
                    .zoom_min
                    .fixed_floor()
                    .unwrap_or(asciiwm::canvas::MIN_ZOOM_FLOOR);
                saved_zoom.clamp(lower, self.config.zoom_max)
            } else {
                saved_zoom
            };
            let saved_cam = seed.resolve_rezoomed(saved_zoom, zoom, logical);
            if super::session_store::valid_camera_seed(saved_cam, zoom) {
                let mut os = output_state(output);
                os.camera = saved_cam;
                os.zoom = zoom;
                tracing::info!(
                    "output {}: restored camera ({:.1}, {:.1}) zoom {zoom:.2}",
                    output.name(),
                    saved_cam.x,
                    saved_cam.y,
                );
            } else {
                tracing::warn!(
                    "output {}: ignoring out-of-range saved camera/zoom (zoom {saved_zoom})",
                    output.name()
                );
            }
        }
        self.unplugged_cameras.remove(&output.name());

        if self.focused_output.is_none() {
            self.focused_output = Some(output.clone());
            let size = output_logical_size(output);
            let (cam, zoom) = {
                let os = output_state(output);
                (os.camera, os.zoom)
            };
            let center = Point::from((
                cam.x + size.w as f64 / (2.0 * zoom),
                cam.y + size.h as f64 / (2.0 * zoom),
            ));
            self.warp_pointer(center);
        }

        let effective_camera = {
            let mut os = output_state(output);
            os.synced_camera = CanvasLoc::rounded(os.camera);
            os.synced_zoom = os.zoom;
            os.sharp_rest = ZoomRest::seeded(os.zoom);
            os.camera
        };
        self.space
            .map_output(output, effective_camera.to_i32_round());
        self.recompute_canvas_density();

        self.reassign_orphaned_pinned(output);
        self.update_scale_gap_error();
    }

    pub fn output_disconnected(&mut self, output: &Output, is_last: bool) {
        output.leave_all();

        asciiwm::protocols::foreign_toplevel::send_output_leave_all(
            &mut self.foreign_toplevel_state,
            output,
        );
        asciiwm::protocols::ext_workspace::send_output_leave(&mut self.ext_workspace_state, output);
        self.image_copy_capture_state.remove_output(output);
        self.screencopy_state.remove_output(output);
        self.gamma_control_manager_state.output_removed(output);

        self.pending_screencopies.retain(|s| s.output() != output);
        {
            use asciiwm::protocols::image_copy_capture::PendingCaptureKind;
            use smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::ext_image_copy_capture_frame_v1::FailureReason;
            let mut i = 0;
            while i < self.pending_captures.len() {
                let dead = match &self.pending_captures[i].kind {
                    PendingCaptureKind::Output(o) => o == output,
                    PendingCaptureKind::Toplevel(_) => is_last,
                };
                if dead {
                    self.pending_captures
                        .swap_remove(i)
                        .frame
                        .failed(FailureReason::Unknown);
                } else {
                    i += 1;
                }
            }
        }

        for layer in smithay::desktop::layer_map_for_output(output).layers() {
            layer.layer_surface().send_close();
        }

        let menu_dismissed = self.popup_grab.is_some();
        if menu_dismissed {
            self.tear_down_popup_grab();
        }

        if let Some(pointer) = self.seat.get_pointer() {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            pointer.unset_grab(
                self,
                serial,
                smithay::backend::input::InputTime::from_millis(0),
            );
        }
        if self.gesture_output.as_ref().is_some_and(|go| go == output) {
            self.gesture_output = None;
            self.gesture_state = None;
        }

        self.exit_fullscreen_on(output);
        self.hold_view_for_reconnect(output);
        self.render.remove_output(&output.name());
        self.lock_surfaces.remove(output);
        self.redraws_needed.remove(output);
        self.stop_awaiting_lock_frame(output);
        self.dpms_off_outputs.remove(output);
        self.pending_dpms.remove(output);

        if is_last {
            tracing::warn!(
                "Last output disconnected — keeping virtual output '{}'",
                output.name()
            );
            self.disconnected_outputs.insert(output.name());
        } else {
            self.space.unmap_output(output);
            let pin_target = self.space.outputs().next().cloned();
            if let Some(target) = pin_target {
                self.reassign_orphaned_pinned(&target);
            }
            self.recompute_decoration_scale();
            output_state(output).fullscreen_return = None;
            self.stage.take_fullscreen(&output.name());
            self.hot_corner_latch.take_if(|(o, _)| o == output);

            if self.focused_output.as_ref().is_some_and(|fo| fo == output) {
                self.focused_output = self.space.outputs().next().cloned();
                if let Some(ref new_out) = self.focused_output {
                    let (cam, zoom, size) = {
                        let os = output_state(new_out);
                        let sz = output_logical_size(new_out);
                        (os.camera, os.zoom, sz)
                    };
                    if self.session_lock.is_locked() {
                        let pointer = self.seat.get_pointer().unwrap();
                        let clamped = clamp_to_output(ScreenPos(pointer.current_location()), size);
                        pointer.set_location(clamped.0);
                    } else {
                        let center = Point::from((
                            cam.x + size.w as f64 / (2.0 * zoom),
                            cam.y + size.h as f64 / (2.0 * zoom),
                        ));
                        self.warp_pointer(center);
                    }
                }
            }
        }
        self.update_scale_gap_error();
        asciiwm::protocols::output_power::OutputPowerState::refresh(self);

        match self.session_lock {
            SessionLock::Locked { .. } => self.focus_lock_surface(),
            SessionLock::Pending { .. } => {}
            SessionLock::Unlocked => {
                if menu_dismissed {
                    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                    self.update_keyboard_focus(serial);
                }
            }
        }
    }

    pub fn remove_output_global(
        &mut self,
        global: smithay::reexports::wayland_server::backend::GlobalId,
    ) {
        self.display_handle
            .disable_global::<AsciiWm>(global.clone());
        let dh = self.display_handle.clone();
        let timer = Timer::from_duration(Duration::from_secs(10));
        if let Err(e) = self
            .loop_handle
            .insert_source(timer, move |_, _, _: &mut AsciiWm| {
                dh.remove_global::<AsciiWm>(global.clone());
                TimeoutAction::Drop
            })
        {
            tracing::warn!("Failed to schedule wl_output global removal: {e:?}");
        }
    }

    pub fn disable_output(&mut self, output: &Output) -> Result<(), DrmError> {
        let name = output.name();
        let is_last = self.space.outputs().count() <= 1;

        if let Some(device) = self
            .udev_devices
            .values()
            .find(|device| device.crtc_for_output(output).is_some())
            .cloned()
        {
            match device.clear_surface_for_output(output) {
                Ok(Some(crtc)) => {
                    self.frames_pending.remove(&crtc);
                    self.rejected_flip_retried.remove(&crtc);
                    self.fence_failures.remove(&crtc);
                    self.forget_lock_frame(crtc);
                    if let Some(token) = self.estimated_vblank_timers.remove(&crtc) {
                        self.loop_handle.remove(token);
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    self.redraws_needed.insert(output.clone());
                    return Err(e);
                }
            }
        }

        self.output_disconnected(output, is_last);
        self.active_outputs.remove(output);
        self.disabled_outputs.insert(name.clone(), output.clone());
        self.redraws_needed.remove(output);
        self.pending_mode_changes.remove(&name);
        if let Some(global) = self.output_globals.remove(&name) {
            self.remove_output_global(global);
        }
        Ok(())
    }

    pub fn enable_output(&mut self, off: &Output, mode: Option<Mode>) -> Output {
        let name = off.name();
        let mode = mode.or(off.current_mode());
        let scale = mode
            .and_then(|mode| self.scale_for_new_mode(off, mode))
            .unwrap_or(off.current_scale());
        let fresh = Output::new(name.clone(), off.physical_properties());
        fresh.change_current_state(mode, Some(off.current_transform()), Some(scale), None);
        if let Some(mode) = mode {
            fresh.set_preferred(mode);
        }
        let device = self
            .udev_devices
            .values()
            .find(|device| device.crtc_for_output(off).is_some())
            .cloned();
        if let Some(device) = &device {
            device.replace_output(off, &fresh);
        }
        self.disabled_outputs.remove(&name);
        self.redraws_needed.remove(off);

        self.output_connected(&fresh, &HashMap::new());
        {
            let (backend_owned_mode, render_only_transform) = {
                let os = output_state(off);
                (os.backend_owned_mode, os.render_only_transform)
            };
            let mut os = output_state(&fresh);
            os.backend_owned_mode = backend_owned_mode;
            os.render_only_transform = render_only_transform;
        }

        let global = fresh.create_global::<AsciiWm>(&self.display_handle);
        self.output_globals.insert(name, global);
        if device.is_some() {
            self.active_outputs.insert(fresh.clone());
        }
        self.redraws_needed.insert(fresh.clone());
        fresh
    }

    pub fn connect_scale(&self, output: &Output, mode: Mode) -> f64 {
        let (scale, automatic) = self.wanted_scale(output, Some(mode));
        if automatic {
            log_auto_scale(output, mode, scale);
        }
        scale
    }

    pub(super) fn wanted_scale(&self, output: &Output, mode: Option<Mode>) -> (f64, bool) {
        match self
            .config
            .output_config(&output.name())
            .and_then(|c| c.scale)
        {
            Some(scale) => (scale, false),
            None => (mode.map_or(1.0, |mode| auto_scale(output, mode)), true),
        }
    }

    fn scale_follows_mode(&self, output: &Output) -> bool {
        let backend_owned = output_state(output).backend_owned_mode;
        !backend_owned
            && self
                .config
                .output_config(&output.name())
                .and_then(|c| c.scale)
                .is_none()
            && output.current_scale().fractional_scale() == current_auto_scale(output)
    }

    fn scale_for_new_mode(&self, output: &Output, mode: Mode) -> Option<Scale> {
        if !self.scale_follows_mode(output) {
            return None;
        }
        let scale = auto_scale(output, mode);
        if scale == output.current_scale().fractional_scale() {
            return None;
        }
        log_auto_scale(output, mode, scale);
        Some(Scale::Fractional(scale))
    }

    pub fn mode_landed(&mut self, output: &Output, mode: Mode) {
        let scale = self.scale_for_new_mode(output, mode);
        output.change_current_state(Some(mode), None, scale, None);
        output.set_preferred(mode);
        self.output_geometry_changed(output);
    }

    pub fn output_head_state(&self, output: &Output, mut modes: Vec<ModeInfo>) -> OutputHeadState {
        let name = output.name();
        let enabled = !self.disabled_outputs.contains_key(&name);
        let current_mode_index = output.current_mode().filter(|_| enabled).map(|mode| {
            modes
                .iter()
                .position(|m| {
                    m.width == mode.size.w && m.height == mode.size.h && m.refresh == mode.refresh
                })
                .unwrap_or_else(|| {
                    modes.push(ModeInfo {
                        width: mode.size.w,
                        height: mode.size.h,
                        refresh: mode.refresh,
                        preferred: false,
                    });
                    modes.len() - 1
                })
        });
        let physical = output.physical_properties();
        let position = output_state(output).layout_position;
        OutputHeadState {
            description: format!("{} {} ({name})", physical.make, physical.model),
            name,
            make: physical.make,
            model: physical.model,
            serial_number: physical.serial_number,
            physical_size: (physical.size.w, physical.size.h),
            modes,
            enabled,
            current_mode_index,
            position: (position.x, position.y),
            transform: output.current_transform(),
            scale: output.current_scale().fractional_scale(),
        }
    }

    pub fn window_render_transform(
        &self,
        window: &Window,
        output: Option<&Output>,
        camera: Point<f64, Logical>,
        zoom: f64,
    ) -> Option<(Point<f64, Logical>, f64)> {
        let loc = self.stage.position_of(window)?;
        let geom_loc = window.geometry().loc;
        if self.stage.has_fullscreen()
            && let Some(fs_output) = window
                .wl_surface()
                .and_then(|s| self.find_fullscreen_output_for_surface(&s))
            && output != Some(&fs_output)
        {
            return None;
        }
        match self.stage.pin_of(window) {
            Some(site) => match output {
                Some(o) if o.name() == site.output => Some((
                    Point::from((
                        site.screen_pos.x as f64 - geom_loc.x as f64,
                        site.screen_pos.y as f64 - geom_loc.y as f64,
                    )),
                    1.0,
                )),
                _ => None,
            },
            None => Some((canvas_render_loc(loc, geom_loc, camera), zoom)),
        }
    }

    pub fn output_in_direction(
        &self,
        from: &Output,
        dir: &asciiwm::config::Direction,
    ) -> Option<Output> {
        let from_center: Point<f64, Logical> = {
            let os = output_state(from);
            let size = output_logical_size(from);
            Point::from((
                os.layout_position.x as f64 + size.w as f64 / 2.0,
                os.layout_position.y as f64 + size.h as f64 / 2.0,
            ))
        };
        let (dx, dy) = dir.to_unit_vec();

        self.space
            .outputs()
            .filter(|o| *o != from)
            .filter_map(|o| {
                let os = output_state(o);
                let size = output_logical_size(o);
                let center: Point<f64, Logical> = Point::from((
                    os.layout_position.x as f64 + size.w as f64 / 2.0,
                    os.layout_position.y as f64 + size.h as f64 / 2.0,
                ));
                drop(os);
                let to_x = center.x - from_center.x;
                let to_y = center.y - from_center.y;
                let dist = (to_x * to_x + to_y * to_y).sqrt();
                if dist < 1.0 {
                    return None;
                }
                let dot = (to_x * dx + to_y * dy) / dist;
                if dot > 0.5 {
                    Some((o.clone(), dist))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(o, _)| o)
    }

    pub fn output_at_layout_pos(&self, pos: Point<f64, Logical>) -> Option<Output> {
        self.space
            .outputs()
            .find(|output| {
                let os = output_state(output);
                let lp = os.layout_position;
                drop(os);
                let size = output_logical_size(output);
                pos.x >= lp.x as f64
                    && pos.x < (lp.x + size.w) as f64
                    && pos.y >= lp.y as f64
                    && pos.y < (lp.y + size.h) as f64
            })
            .cloned()
    }

    #[cfg(test)]
    pub fn canvas_to_layout_pos(
        canvas_pos: Point<f64, Logical>,
        os: &OutputState,
    ) -> Point<f64, Logical> {
        let screen = asciiwm::canvas::canvas_to_screen(
            asciiwm::canvas::CanvasPos(canvas_pos),
            os.camera,
            os.zoom,
        )
        .0;
        Point::from((
            screen.x + os.layout_position.x as f64,
            screen.y + os.layout_position.y as f64,
        ))
    }

    #[cfg(test)]
    pub fn layout_to_canvas_pos(
        layout_pos: Point<f64, Logical>,
        os: &OutputState,
    ) -> Point<f64, Logical> {
        let screen = Point::from((
            layout_pos.x - os.layout_position.x as f64,
            layout_pos.y - os.layout_position.y as f64,
        ));
        asciiwm::canvas::screen_to_canvas(asciiwm::canvas::ScreenPos(screen), os.camera, os.zoom).0
    }

    pub fn update_output_from_camera(&mut self) {
        let mut changed = false;
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            let has_geometry = self.space.output_geometry(&output).is_some();
            let camera = {
                let mut os = output_state(&output);
                let synced = CanvasLoc::rounded(os.camera);
                if !has_geometry || os.synced_camera != synced || os.synced_zoom != os.zoom {
                    changed = true;
                }
                os.synced_camera = synced;
                os.synced_zoom = os.zoom;
                os.camera
            };
            self.space.map_output(&output, camera.to_i32_round());
        }
        if changed {
            self.sync_pinned_locs();
        }
    }

    pub fn recompute_decoration_scale(&mut self) {
        let (mut plain, mut canvas) = (1.0_f64, 1.0_f64);
        for output in self.space.outputs() {
            let scale = output.current_scale().fractional_scale();
            let factor = output_state(output).sharp_rest.factor();
            plain = plain.max(scale);
            canvas = canvas.max(sharp_scale(scale, factor));
        }
        self.decoration_scale = plain.ceil() as i32;
        self.canvas_decoration_scale = canvas.ceil() as i32;
    }

    pub fn output_geometry_changed(&mut self, output: &Output) {
        smithay::desktop::layer_map_for_output(output).arrange();
        self.recompute_decoration_scale();
        self.tell_output_scale(output);
        let size = output_logical_size(output);
        self.resize_fullscreen_for_output(output, size);
        self.resize_lock_surface_for_output(output, size);
        self.render
            .output_geometry_changed(&output.name(), output.current_scale().fractional_scale());
        self.mark_all_dirty();
        self.output_config_dirty = true;
        self.update_scale_gap_error();
    }

    pub fn update_scale_gap_error(&mut self) {
        let rects: Vec<_> = self
            .space
            .outputs()
            .filter(|o| !self.disconnected_outputs.contains(&o.name()))
            .map(|o| {
                let position = output_state(o).layout_position;
                let size = output_logical_size(o);
                let now = LayoutRect {
                    x: position.x,
                    y: position.y,
                    w: size.w,
                    h: size.h,
                };
                let at_one = match o.current_mode() {
                    Some(mode) if self.scale_follows_mode(o) => {
                        let size = o.current_transform().transform_size(mode.size);
                        LayoutRect {
                            w: size.w,
                            h: size.h,
                            ..now
                        }
                    }
                    _ => now,
                };
                (o.name(), o.current_scale().fractional_scale(), now, at_one)
            })
            .collect();
        let outputs: Vec<_> = rects
            .iter()
            .map(|(name, _, now, at_one)| OutputRects {
                name,
                now: *now,
                at_one: *at_one,
            })
            .collect();
        match scale_gap(&outputs) {
            Some((scaled, other)) => {
                let scale = rects
                    .iter()
                    .find(|(name, ..)| name == scaled)
                    .map_or(1.0, |(_, scale, ..)| *scale);
                self.set_error(
                    ErrorSource::Outputs,
                    format!(
                        "outputs: {scaled} at scale {scale} leaves a gap to {other}, \
                         the pointer cannot cross. Set scale or position in [[outputs]]"
                    ),
                );
            }
            None => self.clear_error(ErrorSource::Outputs),
        }
    }

    pub fn tell_output_scale(&self, output: &Output) {
        for layer in smithay::desktop::layer_map_for_output(output).layers() {
            crate::handlers::layer_shell::send_layer_preferred_scale(layer, output);
        }
        if let Some(lock) = self.lock_surfaces.get(output) {
            crate::handlers::send_lock_preferred_scale(lock, output);
        }
    }
}

fn auto_scale(output: &Output, mode: Mode) -> f64 {
    let size_mm = output.physical_properties().size;
    guess_scale((size_mm.w, size_mm.h), (mode.size.w, mode.size.h))
}

fn current_auto_scale(output: &Output) -> f64 {
    output
        .current_mode()
        .map_or(1.0, |mode| auto_scale(output, mode))
}

pub(super) fn log_auto_scale(output: &Output, mode: Mode, scale: f64) {
    let size_mm = output.physical_properties().size;
    tracing::info!(
        "output {}: scale {scale} from {}x{} mm at {}x{} px",
        output.name(),
        size_mm.w,
        size_mm.h,
        mode.size.w,
        mode.size.h,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use asciiwm::canvas::{MomentumState, ViewVelocity};

    fn mock_output_state(
        camera: (f64, f64),
        zoom: f64,
        layout_position: (i32, i32),
    ) -> OutputState {
        OutputState {
            camera: Point::from(camera),
            zoom,
            zoom_target: None,
            zoom_animation_anchor: None,
            last_rendered_zoom: zoom,
            overview_return: None,
            camera_target: None,
            flight_age: None,
            in_flight: false,
            long_flight: false,
            last_scroll_pan: None,
            zoom_step_detent: None,
            wheel_zoom_msec: None,
            wheel_zoom_flight: None,
            momentum: MomentumState::new(0.96),
            panning: false,
            edge_pan_velocity: None,
            edge_pan_screen_pos: None,
            edge_pan_delay: None,
            last_rendered_camera: Point::from(camera),
            synced_camera: CanvasLoc::default(),
            synced_zoom: 1.0,
            layout_position: Point::from(layout_position),
            home_return: None,
            fullscreen_return: None,
            active_bookmark: None,
            backend_owned_mode: false,
            render_only_transform: false,
            view_velocity: ViewVelocity::default(),
            sharp_rest: ZoomRest::seeded(zoom),
            touch_hand_on: false,
        }
    }

    #[test]
    fn canvas_to_layout_round_trip_zoom_1() {
        let os = mock_output_state((100.0, 200.0), 1.0, (0, 0));
        let canvas = Point::from((150.0, 250.0));
        let layout = AsciiWm::canvas_to_layout_pos(canvas, &os);
        let back = AsciiWm::layout_to_canvas_pos(layout, &os);
        assert!((back.x - canvas.x).abs() < 0.001);
        assert!((back.y - canvas.y).abs() < 0.001);
    }

    #[test]
    fn canvas_to_layout_round_trip_with_zoom() {
        let os = mock_output_state((50.0, 75.0), 2.0, (1920, 0));
        let canvas = Point::from((80.0, 100.0));
        let layout = AsciiWm::canvas_to_layout_pos(canvas, &os);
        let back = AsciiWm::layout_to_canvas_pos(layout, &os);
        assert!((back.x - canvas.x).abs() < 0.001);
        assert!((back.y - canvas.y).abs() < 0.001);
    }

    #[test]
    fn canvas_to_layout_known_values() {
        let os = mock_output_state((100.0, 200.0), 2.0, (1920, 0));
        let canvas = Point::from((50.0, 50.0));
        let layout = AsciiWm::canvas_to_layout_pos(canvas, &os);
        assert!((layout.x - 1820.0).abs() < 0.001);
        assert!((layout.y - (-300.0)).abs() < 0.001);
    }

    #[test]
    fn layout_to_canvas_known_values() {
        let os = mock_output_state((500.0, 300.0), 1.0, (1920, 0));
        let layout = Point::from((1920.0, 0.0));
        let canvas = AsciiWm::layout_to_canvas_pos(layout, &os);
        assert!((canvas.x - 500.0).abs() < 0.001);
        assert!((canvas.y - 300.0).abs() < 0.001);
    }

    #[test]
    fn round_trip_two_outputs_different_cameras() {
        let os_a = mock_output_state((0.0, 0.0), 1.0, (0, 0));
        let os_b = mock_output_state((500.0, 200.0), 0.5, (1920, 0));

        let canvas = Point::from((600.0, 300.0));
        let layout_a = AsciiWm::canvas_to_layout_pos(canvas, &os_a);
        let back_a = AsciiWm::layout_to_canvas_pos(layout_a, &os_a);
        assert!((back_a.x - canvas.x).abs() < 0.001);
        assert!((back_a.y - canvas.y).abs() < 0.001);

        let layout_b = AsciiWm::canvas_to_layout_pos(canvas, &os_b);
        let back_b = AsciiWm::layout_to_canvas_pos(layout_b, &os_b);
        assert!((back_b.x - canvas.x).abs() < 0.001);
        assert!((back_b.y - canvas.y).abs() < 0.001);
    }
}
