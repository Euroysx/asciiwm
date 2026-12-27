use crate::grabs::{MoveGrab, ResizeGrab};
use crate::state::{
    AsciiWm, FocusTarget, MapPending, NavZoom, PopupGrabState, StageWindow, output_logical_size,
    output_state,
};
use crate::surface_tree::focus_belongs_to_toplevel;
use asciiwm::window_ext::WindowExt;
use smithay::{
    desktop::{
        PopupKeyboardGrab, PopupKind, PopupPointerGrab, PopupUngrabStrategy, Window,
        find_popup_root_surface, get_popup_toplevel_coords, layer_map_for_output,
    },
    input::pointer::{CursorIcon, CursorImageStatus, Focus, GrabStartData},
    output::Output,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            Resource,
            protocol::{wl_output, wl_seat},
        },
    },
    utils::{IsAlive, Logical, Point, Rectangle, Serial},
    wayland::{
        input_method::InputMethodSeat,
        seat::WaylandFocus,
        shell::{
            wlr_layer::KeyboardInteractivity,
            xdg::{PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState},
        },
    },
};

impl XdgShellHandler for AsciiWm {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        tracing::info!("New toplevel surface");
        let wl_surface = surface.wl_surface().clone();
        let window = Window::new_wayland_window(surface);

        let pos = self
            .active_output()
            .and_then(|o| self.space.output_geometry(&o))
            .map(|geo| {
                let cam = self.camera();
                let z = self.zoom();
                asciiwm::canvas::CanvasLoc::truncated(Point::from((
                    cam.x + geo.size.w as f64 / (2.0 * z),
                    cam.y + geo.size.h as f64 / (2.0 * z),
                )))
            })
            .unwrap_or_else(|| asciiwm::canvas::CanvasLoc::rounded(self.config.home));

        let anchor = self
            .focused_anchor_element()
            .map(|a| self.placement_anchor(a));

        self.map_window(window.clone(), pos, false);
        self.raise_window(&window, false);
        self.enforce_below_windows();
        self.session_store_mark_dirty();
        self.map_pending.insert(wl_surface, MapPending::new(anchor));
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        tracing::info!("New popup surface");

        let popup = PopupKind::Xdg(surface);
        self.unconstrain_popup(&popup);

        if let Err(err) = self.popups.track_popup(popup) {
            tracing::warn!("error tracking popup: {err}");
        }
    }

    fn popup_destroyed(&mut self, surface: PopupSurface) {
        crate::state::end_popup_membership(surface.wl_surface(), self.space.outputs());
    }

    fn grab(&mut self, surface: PopupSurface, _seat: wl_seat::WlSeat, serial: Serial) {
        tracing::info!("Popup grab requested");
        let kind = PopupKind::Xdg(surface);
        let Ok(root) = find_popup_root_surface(&kind) else {
            return;
        };

        let another_roots_chain = self.popup_grab.as_ref().is_some_and(|g| {
            g.root != root && g.grab.current_grab().is_some_and(|top| top.0 != g.root)
        });
        if !self.popup_grab_allowed(&root) || another_roots_chain {
            self.track_popup_for_dismissal(kind.wl_surface());
            let _ = smithay::desktop::PopupManager::dismiss_popup(&root, &kind);
            return;
        }

        if self.popup_grab.as_ref().is_some_and(|g| g.root != root) {
            self.tear_down_popup_grab();
        }

        let popup_surface = kind.wl_surface().clone();
        let root_focus = FocusTarget(root.clone());
        let Ok(mut grab) = self.popups.grab_popup(root_focus, kind, &self.seat, serial) else {
            return;
        };

        let keyboard = self.seat.get_keyboard().unwrap();
        let pointer = self.seat.get_pointer().unwrap();

        let has_keyboard_grab = !self.seat.input_method().keyboard_grabbed()
            && self.layer_interactivity(&root) != Some(KeyboardInteractivity::None);

        let keyboard_mismatch = has_keyboard_grab
            && keyboard.is_grabbed()
            && !(keyboard.has_grab(serial)
                || grab.previous_serial().is_none_or(|s| keyboard.has_grab(s)));
        let pointer_mismatch = pointer.is_grabbed()
            && !(pointer.has_grab(serial)
                || grab.previous_serial().is_none_or(|s| pointer.has_grab(s)));
        if keyboard_mismatch || pointer_mismatch {
            self.track_popup_for_dismissal(&popup_surface);
            grab.ungrab(PopupUngrabStrategy::All);
            return;
        }

        if self.layer_interactivity(&root) == Some(KeyboardInteractivity::OnDemand) {
            self.focus_layer_if_on_demand(
                Some(root.clone()),
                smithay::utils::SERIAL_COUNTER.next_serial(),
            );
        }

        if has_keyboard_grab {
            keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }
        pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        self.popup_grab = Some(PopupGrabState {
            root,
            grab,
            has_keyboard_grab,
        });
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            state.positioner = positioner;
        });
        self.unconstrain_popup(&PopupKind::Xdg(surface.clone()));
        surface.send_repositioned(token);
    }

    fn fullscreen_request(
        &mut self,
        surface: ToplevelSurface,
        output: Option<wl_output::WlOutput>,
    ) {
        let wl_surface = surface.wl_surface().clone();
        let client_output = output.and_then(|wo| smithay::output::Output::from_resource(&wo));
        if self.queues_geometry_request(&wl_surface) {
            self.pending_fullscreen.insert(wl_surface, client_output);
            return;
        }
        let window = self.window_for_surface(&wl_surface);
        if let Some(window) = window {
            let target = self.resolve_fullscreen_output(&wl_surface, client_output);
            self.enter_fullscreen(&window, target);
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.pending_fullscreen.remove(surface.wl_surface());
        if let Some(output) = self.find_fullscreen_output_for_surface(surface.wl_surface()) {
            self.exit_fullscreen_on(&output);
        }
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        let wl_surface = surface.wl_surface().clone();
        if self.queues_geometry_request(&wl_surface) {
            self.pending_fit.insert(wl_surface);
            return;
        }
        let window = self.window_for_surface(&wl_surface);
        if let Some(window) = window {
            self.decoration_fit(&window);
        }
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        let wl_surface = surface.wl_surface().clone();
        self.pending_fit.remove(&wl_surface);
        let window = self.window_for_surface(&wl_surface);
        if let Some(window) = window {
            self.decoration_unfit(&window);
        }
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        surface.with_pending_state(|state| {
            state.states.set(xdg_toplevel::State::Activated);
        });
        surface.send_configure();
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let wl_surface = surface.wl_surface().clone();
        let window = self.window_for_surface(&wl_surface);
        let fs_output = self.find_fullscreen_output_for_surface(&wl_surface);
        let fullscreen_restore_rect = fs_output.as_ref().and_then(|output| {
            self.stage.fullscreen_on(&output.name()).map(|entry| {
                asciiwm::canvas::CanvasRect::new(entry.saved_location, entry.saved_size)
            })
        });
        let fullscreen_centre = self.fullscreen_centre_of(fs_output.as_ref());
        if let Some(ref output) = fs_output {
            self.stage.take_fullscreen(&output.name());
            let ret = output_state(output).fullscreen_return.take();
            if let Some(ret) = ret {
                self.restore_fullscreen_view(output, ret.camera, ret.zoom);
            }
        }
        self.reap_dead_fullscreen();

        if let Some(window) = &window
            && fs_output.is_none()
            && self.give_back_slot(window, &wl_surface)
        {
            self.cleanup_surface_state(&wl_surface);
            self.forget_young_window(&wl_surface);
            self.forget_front_window(&wl_surface);
            return;
        }

        if let Some(window) = &window
            && let Some(mut conv) =
                self.resolve_suspend_conversion(&wl_surface, window, fullscreen_restore_rect)
        {
            self.snapshot_closing_window(
                window,
                &wl_surface,
                fs_output.as_ref(),
                fullscreen_centre,
                true,
            );
            if !self.move_or_resize_grab_is_live()
                && self
                    .snap_rect_for(&StageWindow::Client(window.clone()))
                    .is_some()
                && let Some(undo) = self.decoration_undo_plan(window, conv.rect)
            {
                let stack: Vec<StageWindow> = self.stage.windows().cloned().collect();
                self.shift_fit_cluster(window, undo.worn, undo.opened, None);
                for element in &stack {
                    self.stage.raise(element);
                }
                conv.csd = undo.csd;
            }
            self.convert_to_suspended(window, &wl_surface, conv);
            self.cleanup_surface_state(&wl_surface);
            self.forget_young_window(&wl_surface);
            self.forget_front_window(&wl_surface);
            return;
        }

        if let Some(ref window) = window {
            if wl_surface.alive() {
                self.snapshot_closing_window(
                    window,
                    &wl_surface,
                    fs_output.as_ref(),
                    fullscreen_centre,
                    false,
                );
            }
            let follow = window
                .parent_surface()
                .and_then(|ps| {
                    let parent = self.window_for_surface(&ps)?;
                    Some(
                        self.topmost_modal_child(&parent)
                            .filter(|mc| mc != window)
                            .unwrap_or(parent),
                    )
                })
                .or_else(|| {
                    self.first_spatially_related_in_history(&StageWindow::Client(window.clone()))
                });

            self.release_fit_push(window);

            let follow = follow.filter(|t| {
                !self.hidden_by_deferred_adopt(t)
                    && (self.config.auto_navigate_on_close || self.window_fully_in_viewport(t))
            });

            let keyboard = self.seat.get_keyboard().unwrap();
            let current_focus = keyboard.current_focus();
            let no_keyboard_focus = current_focus.is_none();
            let focus_on_this_toplevel = current_focus
                .as_ref()
                .is_some_and(|f| focus_belongs_to_toplevel(&f.0, &wl_surface));
            let was_last_focused = self
                .stage
                .focus_history()
                .first()
                .is_some_and(|last_focused| last_focused == window);
            let focus_is_suspended = matches!(
                self.window_focus,
                Some(crate::state::FocusIntent::Suspended(_))
            );
            if let Some(place) = self.visible_place_behind(window) {
                let has_focus = self
                    .window_focus_surface()
                    .is_some_and(|t| focus_belongs_to_toplevel(&t.0, &wl_surface));
                if has_focus {
                    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                    match place {
                        StageWindow::Client(target) => self.raise_and_focus(&target, serial),
                        StageWindow::Suspended(s) => self.set_suspended_focus(s.id, serial),
                    }
                    self.hover_follows_camera = false;
                }
            } else if !focus_is_suspended
                && (focus_on_this_toplevel || was_last_focused || no_keyboard_focus)
            {
                if let Some(target) = follow {
                    if self.window_fully_in_viewport(&target) {
                        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                        self.raise_and_focus(&target, serial);
                        self.hover_follows_camera = false;
                    } else {
                        self.navigate_to_window(&target, NavZoom::Keep);
                    }
                } else {
                    let home = fs_output
                        .clone()
                        .or_else(|| self.output_for_window(window))
                        .or_else(|| self.active_output());
                    let mru = self
                        .stage
                        .focus_history()
                        .iter()
                        .filter_map(|w| w.client())
                        .find(|w| *w != window)
                        .cloned();
                    let target = match (home.as_ref(), mru) {
                        (Some(out), Some(m)) if self.window_intersects_viewport_on(&m, out) => {
                            Some(m)
                        }
                        (Some(out), _) => {
                            let from = self.window_visual_center(window).unwrap_or_else(|| {
                                let loc = self.stage.position_of(window).unwrap_or_default();
                                let size = window.geometry().size;
                                Point::from((
                                    loc.x() + size.w as f64 / 2.0,
                                    loc.y() + size.h as f64 / 2.0,
                                ))
                            });
                            self.nearest_visible_window_on(from, out, Some(window))
                        }
                        (None, _) => None,
                    };

                    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                    if let Some(target) = target {
                        self.raise_and_focus(&target, serial);
                        self.hover_follows_camera = false;
                    } else {
                        self.set_window_focus(None, serial);
                    }
                }
            }
            self.unmap_window(window);
            self.session_store_mark_dirty();
        }
        self.cleanup_surface_state(&wl_surface);
        self.forget_young_window(&wl_surface);
        self.forget_front_window(&wl_surface);
    }

    fn move_request(&mut self, surface: ToplevelSurface, _seat: wl_seat::WlSeat, serial: Serial) {
        let wl_surface = surface.wl_surface().clone();
        if asciiwm::config::applied_rule(&wl_surface).is_some_and(|r| r.widget_is_immovable()) {
            return;
        }
        let Some(window) = self.window_for_surface(&wl_surface) else {
            return;
        };

        let pointer = self.seat.get_pointer().unwrap();
        if let Some(start_data) = check_grab(&pointer, &wl_surface) {
            if pointer_moves_or_resizes(&pointer) {
                return;
            }
            let start = if self.stage.is_pinned(&window) {
                GrabStartData {
                    focus: None,
                    ..start_data
                }
            } else {
                start_data
            };
            let window = StageWindow::Client(window);
            let Some(grab) = self.begin_move(&window, start, self.active_output(), false) else {
                return;
            };
            pointer.set_grab(self, grab, serial, Focus::Clear);
            return;
        }

        if let Some(touch) = self.seat.get_touch()
            && let Some(touch_start) = check_touch_grab(&touch, &wl_surface)
        {
            if touch
                .with_grab(|_, grab| grab.is::<MoveGrab>() || grab.is::<ResizeGrab>())
                .unwrap_or(false)
            {
                return;
            }
            let output = self
                .touch_state
                .output_of_seat_slot(touch_start.slot)
                .cloned()
                .or_else(|| self.active_output());
            let window = StageWindow::Client(window);
            let Some(grab) = self.begin_touch_move(&window, touch_start, output, 1, false) else {
                return;
            };
            self.cancel_unframed_touch();
            touch.set_grab(self, grab, serial);
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        _seat: wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        let wl_surface = surface.wl_surface().clone();
        if asciiwm::config::applied_rule(&wl_surface).is_some_and(|r| r.widget_is_immovable()) {
            return;
        }
        let Some(window) = self.window_for_surface(&wl_surface) else {
            return;
        };

        let pointer = self.seat.get_pointer().unwrap();
        let Some(start_data) = check_grab(&pointer, &wl_surface) else {
            return;
        };
        if pointer_moves_or_resizes(&pointer) {
            return;
        }

        let Some(initial_window_location) = self.stage.position_of(&window) else {
            return;
        };
        let initial_window_size = window.geometry().size;

        let Some(output) = self.active_output() else {
            return;
        };

        let pinned_site = self.stage.pin_of(&window).cloned();
        let pinned_initial_screen_pos = pinned_site.as_ref().map(|s| s.screen_pos);
        let pinned_output = pinned_site
            .as_ref()
            .and_then(|s| self.output_by_name(&s.output));

        self.begin_client_resize(
            &window,
            &wl_surface,
            edges,
            initial_window_size,
            pinned_initial_screen_pos,
        );

        self.cursor.grab_cursor = true;
        self.cursor.cursor_status = CursorImageStatus::Named(resize_cursor(edges));

        let cluster_resize =
            if self.config.decoration_resize_snapped && pinned_initial_screen_pos.is_none() {
                self.cluster_snapshot_for_resize(&StageWindow::Client(window.clone()), edges)
            } else {
                crate::state::ClusterResizeSnapshot::empty()
            };
        let constraints = crate::grabs::SizeConstraints::for_window(&window);
        let locked_ratio = crate::grabs::locked_ratio_for(&window, initial_window_size);
        let grab_output = pinned_output.unwrap_or(output);
        let grab = ResizeGrab::new(
            start_data,
            window,
            edges,
            initial_window_location,
            initial_window_size,
            grab_output,
            constraints,
            cluster_resize,
            pinned_initial_screen_pos,
            locked_ratio,
        );
        pointer.set_grab(self, grab, serial, Focus::Clear);
    }
}

fn check_grab(
    pointer: &smithay::input::pointer::PointerHandle<AsciiWm>,
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
) -> Option<GrabStartData<AsciiWm>> {
    let start_data = pointer.grab_start_data()?;
    let (focus, _) = start_data.focus.as_ref()?;

    if !focus.same_client_as(&surface.id()) {
        return None;
    }

    Some(start_data)
}

fn pointer_moves_or_resizes(pointer: &smithay::input::pointer::PointerHandle<AsciiWm>) -> bool {
    pointer
        .with_grab(|_, grab| grab.is::<MoveGrab>() || grab.is::<ResizeGrab>())
        .unwrap_or(false)
}

fn check_touch_grab(
    touch: &smithay::input::touch::TouchHandle<AsciiWm>,
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
) -> Option<smithay::input::touch::GrabStartData<AsciiWm>> {
    let start_data = touch.grab_start_data()?;
    let (focus, _) = start_data.focus.as_ref()?;

    if !focus.same_client_as(&surface.id()) {
        return None;
    }

    Some(start_data)
}

impl AsciiWm {
    fn track_popup_for_dismissal(
        &mut self,
        popup: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        self.popups.commit(popup);
    }

    pub(crate) fn popup_grab_allowed(
        &self,
        root: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) -> bool {
        if self.session_lock.is_locked() {
            return self
                .lock_surfaces
                .values()
                .any(|ls| ls.wl_surface() == root);
        }

        let is_window = self
            .stage
            .windows()
            .any(|w| w.wl_surface().as_deref() == Some(root));
        if !is_window {
            return self.find_layer(root).is_none_or(|layer| {
                crate::state::layer_is_mapped(&layer) && !self.layer_hidden_by_fullscreen(root)
            });
        }

        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard
            .current_focus()
            .is_some_and(|f| focus_belongs_to_toplevel(&f.0, root))
    }

    fn output_showing_parent(&self, point: Point<f64, Logical>) -> Option<Output> {
        let active = self.active_output();
        if let Some(output) = &active
            && self.output_shows_canvas_point(output, point)
        {
            return active;
        }
        self.output_showing_canvas_point(point).or(active)
    }

    fn parent_visible_canvas_rect(
        &self,
        center: Point<f64, Logical>,
        origin: asciiwm::canvas::CanvasLoc,
    ) -> Option<Rectangle<i32, Logical>> {
        let output = self.output_showing_parent(center)?;
        let (camera, zoom) = {
            let os = output_state(&output);
            (os.camera, os.zoom)
        };
        let viewport = output_logical_size(&output);
        let rel = Point::from((camera.x.round(), camera.y.round())) - origin.to_f64();
        Some(Rectangle::new(
            Point::from((
                asciiwm::canvas::rel_i32(rel.x),
                asciiwm::canvas::rel_i32(rel.y),
            )),
            (
                (f64::from(viewport.w) / zoom).floor() as i32,
                (f64::from(viewport.h) / zoom).floor() as i32,
            )
                .into(),
        ))
    }

    pub(crate) fn unconstrain_popup(&self, popup: &PopupKind) {
        let PopupKind::Xdg(surface) = popup else {
            return;
        };

        let Ok(root) = find_popup_root_surface(popup) else {
            return;
        };

        let target = if let Some(window) = self
            .stage
            .windows()
            .find(|w| w.wl_surface().as_deref() == Some(&root))
        {
            let mut target = if let Some(site) = self.stage.pin_of(window)
                && let Some(pin_output) = self.output_by_name(&site.output)
            {
                let mut screen = Rectangle::from_size(output_logical_size(&pin_output));
                screen.loc -= site.screen_pos;
                screen
            } else {
                let window_loc = self.stage.position_of(window).unwrap_or_default();
                let size = window.geometry().size;
                let center = Point::from((
                    window_loc.x() + size.w as f64 / 2.0,
                    window_loc.y() + size.h as f64 / 2.0,
                ));
                let Some(visible) = self.parent_visible_canvas_rect(center, window_loc) else {
                    return;
                };
                visible
            };
            target.loc -= get_popup_toplevel_coords(popup);
            target
        } else if let Some(cl) = self
            .canvas_layers
            .iter()
            .find(|cl| cl.surface.wl_surface() == &root)
            && let Some(pos) = cl.position
        {
            let mut widget_bbox = cl.surface.bbox().to_f64();
            widget_bbox.loc += pos.to_f64();
            let center = Point::from((
                widget_bbox.loc.x + widget_bbox.size.w / 2.0,
                widget_bbox.loc.y + widget_bbox.size.h / 2.0,
            ));
            let Some(mut target) = self.parent_visible_canvas_rect(center, pos) else {
                return;
            };
            target.loc -= get_popup_toplevel_coords(popup);
            target
        } else {
            let output = self
                .space
                .outputs()
                .find(|o| {
                    layer_map_for_output(o)
                        .layers()
                        .any(|l| l.wl_surface() == &root)
                })
                .cloned()
                .or_else(|| self.active_output());
            let output = match output {
                Some(o) => o,
                None => return,
            };
            let output_geo = self.space.output_geometry(&output).unwrap_or_default();
            let map = layer_map_for_output(&output);
            let layer_geo = map
                .layers()
                .find(|l| l.wl_surface() == &root)
                .and_then(|l| map.layer_geometry(l))
                .unwrap_or_default();
            drop(map);

            let mut target = Rectangle::from_size(output_geo.size);
            target.loc -= layer_geo.loc;
            target.loc -= get_popup_toplevel_coords(popup);
            target
        };

        surface.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
        surface.send_configure().ok();
    }
}

pub(crate) fn resize_cursor(edges: xdg_toplevel::ResizeEdge) -> CursorIcon {
    match edges {
        xdg_toplevel::ResizeEdge::Top => CursorIcon::NResize,
        xdg_toplevel::ResizeEdge::Bottom => CursorIcon::SResize,
        xdg_toplevel::ResizeEdge::Left => CursorIcon::WResize,
        xdg_toplevel::ResizeEdge::Right => CursorIcon::EResize,
        xdg_toplevel::ResizeEdge::TopLeft => CursorIcon::NwResize,
        xdg_toplevel::ResizeEdge::TopRight => CursorIcon::NeResize,
        xdg_toplevel::ResizeEdge::BottomLeft => CursorIcon::SwResize,
        xdg_toplevel::ResizeEdge::BottomRight => CursorIcon::SeResize,
        _ => CursorIcon::Default,
    }
}
