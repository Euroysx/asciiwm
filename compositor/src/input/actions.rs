use smithay::{
    desktop::Window,
    input::keyboard::Layout,
    reexports::wayland_server::Resource,
    utils::{Logical, Point, Size},
    wayland::seat::WaylandFocus,
};

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;

use crate::state::{AsciiWm, HomeReturn, NavZoom, RevealPan, StageWindow, ZoomAnimationAnchor};
use asciiwm::canvas::{self, CanvasLoc};
use asciiwm::config::{Action, Direction, LayoutSwitch, Modifiers, SendEvents, TrackpadState};
use asciiwm::window_ext::WindowExt;

const NEAREST_ANCHOR_THRESHOLD: f64 = 1.0;

#[derive(Clone, PartialEq)]
enum NavTarget {
    Window(StageWindow),
    Anchor(Point<f64, Logical>),
}

impl AsciiWm {
    fn nearest_in_direction(
        &self,
        dir: &Direction,
        was_fullscreen: Option<&Window>,
    ) -> Option<NavTarget> {
        let focused = self.focused_anchor_element().filter(|e| !self.is_pinned(e));

        let (camera, zoom) = self.landing_view();

        let anchor = was_fullscreen
            .cloned()
            .map(StageWindow::Client)
            .or_else(|| {
                focused.filter(|e| {
                    self.window_visible_at_least_at(e, camera, zoom, NEAREST_ANCHOR_THRESHOLD)
                        || self.window_shown_as_fully_at(e, camera, zoom)
                })
            });

        let (origin, skip) = if let Some(ref elem) = anchor {
            (self.nav_center(elem), Some(NavTarget::Window(elem.clone())))
        } else {
            let vc = self.usable_center_screen();
            (
                Point::from((camera.x + vc.x / zoom, camera.y + vc.y / zoom)),
                None,
            )
        };

        let windows = self
            .stage
            .windows()
            .filter(|w| self.is_canvas_window(*w))
            .map(|w| {
                let closest = self.element_closest_point(origin, w);
                let point = if closest == origin {
                    self.nav_center(w)
                } else {
                    closest
                };
                (NavTarget::Window(w.clone()), point)
            });

        let anchors = self
            .config
            .nav_anchors
            .iter()
            .map(|&p| (NavTarget::Anchor(p), p));

        canvas::find_nearest(origin, dir, windows.chain(anchors), skip.as_ref())
    }

    fn center_on_anchor(&mut self, p: Point<f64, Logical>) {
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        self.set_window_focus(None, serial);
        self.hover_follows_camera = false;
        let Some(output) = self.active_output() else {
            return;
        };
        let vc = self.usable_center_screen_on(&output);
        let zoom = self.navigation_target_zoom(&output, false);
        self.set_camera_anchor(&output, p, vc, zoom);
    }

    fn center_window(&mut self) {
        match self.focused_element() {
            Some(StageWindow::Client(w)) if self.is_canvas_window(&w) => {
                self.navigate_to_element(&StageWindow::Client(w), NavZoom::RestoreFillElseReset);
            }
            Some(StageWindow::Suspended(s)) => {
                self.navigate_to_element(&StageWindow::Suspended(s), NavZoom::RestoreFillElseReset);
            }
            _ => {
                let center = self.viewport_center_canvas();
                let closest = self
                    .stage
                    .windows()
                    .filter(|w| self.is_canvas_window(*w))
                    .min_by(|a, b| {
                        let dist = |w: &StageWindow| {
                            let c = self.nav_center(w);
                            let dx = c.x - center.x;
                            let dy = c.y - center.y;
                            dx * dx + dy * dy
                        };
                        dist(a).total_cmp(&dist(b))
                    })
                    .cloned();
                if let Some(elem) = closest {
                    self.navigate_to_element(&elem, NavZoom::RestoreFillElseReset);
                }
            }
        }
    }

    fn exec_command(&mut self, cmd: &str) {
        tracing::info!("Spawning: {cmd}");
        crate::state::spawn_command(cmd, &self.config.child_env);
        let now = std::time::Instant::now();
        self.cursor.exec_cursor_show_at = Some(now + std::time::Duration::from_millis(150));
        self.cursor.exec_cursor_deadline = Some(now + std::time::Duration::from_secs(5));
    }

    pub fn execute_action(&mut self, action: &Action) {
        self.execute_action_as(action, ZoomStepKind::Fresh);
    }

    pub(crate) fn execute_action_as(&mut self, action: &Action, kind: ZoomStepKind) {
        if !matches!(action, Action::CycleWindows { .. }) && self.stage.cycle_state().is_some() {
            self.end_cycle();
        }

        let was_fullscreen = self
            .active_fullscreen_window()
            .or_else(|| self.pre_exited_fullscreen.take());

        let suspend_restore_rect = matches!(action, Action::SuspendWindow)
            .then(|| self.focused_fullscreen_restore_rect())
            .flatten();

        if self.is_fullscreen() && !action.runs_during_fullscreen() {
            self.exit_fullscreen();
        }

        self.with_output_state(|os| os.momentum.stop());
        match action {
            Action::Exec(cmd) => self.exec_command(cmd),
            Action::ExecTerminal => self.exec_command(&detect_terminal(&self.config.child_env)),
            Action::ExecLauncher => self.exec_command(&detect_launcher(&self.config.child_env)),
            Action::Spawn(cmd) | Action::SpawnLocked(cmd) => {
                tracing::info!("Spawning (no cursor): {cmd}");
                crate::state::spawn_command(cmd, &self.config.child_env);
            }
            Action::CloseWindow => match self.focused_element() {
                Some(StageWindow::Suspended(s)) => self.dismiss_suspended(s.id),
                Some(StageWindow::Client(window)) if !window.is_widget() => {
                    self.mark_real_close(&window);
                    window.send_close();
                }
                _ => {}
            },
            Action::SuspendWindow => match self.focused_element() {
                Some(StageWindow::Suspended(s)) => self.dismiss_suspended(s.id),
                _ => self.suspend_focused_window(suspend_restore_rect),
            },
            Action::NudgeWindow(dir) => {
                if let Some(element) = self.focused_element().filter(|e| self.is_movable_window(e))
                    && let Some(loc) = self.stage.position_of(&element)
                {
                    let step = self.canvas_step(&element, self.config.nudge_step);
                    let (ux, uy) = dir.to_unit_vec();
                    let offset = (
                        (ux * step as f64).round() as i32,
                        (uy * step as f64).round() as i32,
                    );
                    self.keyboard_move_element(&element, loc, loc + Point::from(offset));
                }
            }
            Action::MoveToSnap(dir) => self.move_to_snap_focused(dir),
            Action::GrowWindow(dir) => self.step_resize_focused(dir, self.config.resize_step),
            Action::ShrinkWindow(dir) => self.step_resize_focused(dir, -self.config.resize_step),
            Action::ResizeToSnap(dir) => self.resize_to_snap_focused(dir),
            Action::PanViewport(dir) => {
                self.user_moved_camera();
                let (from, zoom) = self.landing_view();
                let step = self.config.pan_step / zoom;
                let (ux, uy) = dir.to_unit_vec();
                let delta: Point<f64, smithay::utils::Logical> =
                    Point::from((ux * step, uy * step));
                let shift = self.hand_camera((from, zoom), from + delta, zoom) - from;
                let flight = self
                    .with_output_state(|os| {
                        os.overview_return = None;
                        os.zoom_animation_anchor
                    })
                    .flatten();
                match flight {
                    Some(anchor) => {
                        self.with_output_state(|os| {
                            let moved = ZoomAnimationAnchor {
                                canvas: anchor.canvas + shift,
                                ..anchor
                            };
                            if !canvas::is_finite_point(moved.canvas) {
                                return;
                            }
                            if let Some((wheel, wheel_zoom)) = os.wheel_zoom_flight
                                && wheel == anchor
                            {
                                os.wheel_zoom_flight = Some((moved, wheel_zoom));
                            }
                            os.zoom_animation_anchor = Some(moved);
                        });
                    }
                    None => self.set_camera_target(Some(from + shift)),
                }
            }
            Action::CenterWindow => self.center_window(),
            Action::FocusCenter => {
                let pos = self.seat.get_pointer().unwrap().current_location();
                let screen_pos =
                    canvas::canvas_to_screen(canvas::CanvasPos(pos), self.camera(), self.zoom()).0;
                if let Some(pin) = self.pinned_owner_under(screen_pos) {
                    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                    self.raise_and_focus(&pin, serial);
                    self.hover_follows_camera = false;
                } else if let Some((element, _)) = self.topmost_under(pos, |_, _| true) {
                    self.navigate_to_element(&element, NavZoom::RestoreFillElseReset);
                } else {
                    self.center_window();
                }
            }
            Action::CenterNearest(dir) => {
                match self.nearest_in_direction(dir, was_fullscreen.as_ref()) {
                    Some(NavTarget::Window(elem)) => {
                        self.navigate_to_element(&elem, NavZoom::Keep);
                    }
                    Some(NavTarget::Anchor(p)) => self.center_on_anchor(p),
                    None => {}
                }
            }
            Action::FocusNearest(dir) => {
                match self.nearest_in_direction(dir, was_fullscreen.as_ref()) {
                    Some(NavTarget::Window(elem)) => {
                        let pan = if self.related_to_focus(&elem, was_fullscreen.as_ref()) {
                            RevealPan::Minimal
                        } else {
                            RevealPan::Park(NavZoom::Keep)
                        };
                        self.reveal_element(&elem, pan);
                    }
                    Some(NavTarget::Anchor(p)) => self.center_on_anchor(p),
                    None => {}
                }
            }
            Action::CycleWindows { backward } => {
                if !self.step_cycle(*backward) {
                    return;
                }
                let mods = self.seat.get_keyboard().unwrap().modifier_state();
                if Modifiers::from_state(&mods).is_empty() {
                    self.end_cycle();
                }
            }
            Action::HomeToggle => {
                self.user_moved_camera();
                let viewport_size = self.get_viewport_size();
                let zoom = self.zoom();
                let camera = self.camera();
                let home = self.config.home;

                let at_home = (zoom - 1.0).abs() < 0.01
                    && canvas::is_point_visible(home, camera, viewport_size, zoom);

                if at_home {
                    let ret = self.with_output_state(|os| os.home_return.take()).flatten();
                    if let Some(ret) = ret {
                        let can_fullscreen = ret
                            .fullscreen_window
                            .as_ref()
                            .is_some_and(|w| self.stage.contains(w));
                        if can_fullscreen {
                            self.set_camera(ret.camera);
                            self.set_zoom(ret.zoom);
                            let window = ret.fullscreen_window.as_ref().unwrap();
                            self.enter_fullscreen(window, None);
                            self.cancel_window_animation(window);
                        } else {
                            let vc = self.usable_center_screen();
                            self.set_zoom_animation_anchor(
                                Point::from((
                                    ret.camera.x + vc.x / ret.zoom,
                                    ret.camera.y + vc.y / ret.zoom,
                                )),
                                vc,
                            );
                            self.set_camera_target(Some(ret.camera));
                            self.set_zoom_target(Some(ret.zoom));
                        }
                    }
                } else {
                    self.with_output_state(|os| {
                        os.home_return = Some(HomeReturn {
                            camera,
                            zoom,
                            fullscreen_window: was_fullscreen.clone(),
                        });
                    });
                    self.set_overview_return(None);
                    let vc = self.usable_center_screen();
                    let home_camera = Point::from((home.x - vc.x, home.y - vc.y));
                    if let Some(window) = &was_fullscreen {
                        self.cancel_window_animation(window);
                        self.set_camera(home_camera);
                        self.set_zoom(1.0);
                        self.update_output_from_camera();
                        self.warp_pointer(home);
                    } else {
                        self.set_zoom_animation_anchor(home, vc);
                        self.set_camera_target(Some(home_camera));
                        self.set_zoom_target(Some(1.0));
                    }
                }
            }
            Action::GoToBookmark(name) => match self.bookmarks.get(name) {
                Some(&[x, y]) => self.go_to_canvas_point(x, y),
                None => {
                    tracing::info!("no bookmark named '{name}' — set it with set-bookmark")
                }
            },
            Action::SetBookmark(name) => {
                let vc = self.usable_center_screen();
                let (cam, zoom) = self.landing_view();
                let x = cam.x + vc.x / zoom;
                let y = -(cam.y + vc.y / zoom);
                if let Err(e) = self.set_bookmark(name.clone(), [x, y]) {
                    tracing::info!("set-bookmark '{name}': {e}");
                }
            }
            Action::MoveToBookmark(name) => {
                let Some(&[x, y]) = self.bookmarks.get(name) else {
                    tracing::info!("no bookmark named '{name}' — set it with set-bookmark");
                    return;
                };
                let (rx, ry) = (x.round() as i64, y.round() as i64);
                match self.focused_element().filter(|e| !e.widget_is_immovable()) {
                    Some(StageWindow::Client(window)) => {
                        if !self.is_movable_window(&window) {
                            tracing::info!(
                                "cannot move a pinned or fullscreen window to a bookmark"
                            );
                            return;
                        }
                        self.map_window_to_rule_point(&window, rx, ry, !window.is_widget());
                        if window.is_widget() {
                            self.enforce_below_windows();
                        }
                    }
                    Some(StageWindow::Suspended(s)) => {
                        let element = StageWindow::Suspended(s.clone());
                        let cur = self.stage.position_of(&element);
                        let chrome = self.suspended_chrome();
                        let (loc, (x, y)) =
                            self.fenced_rule_point(cur, (rx, ry), s.size.get(), chrome);
                        self.stage.set_position(&element, loc);
                        let centre = Point::from((x as f64, -(y as f64)));
                        self.user_moved(&element, crate::state::Settle::Centre(centre));
                    }
                    None => {}
                }
            }
            Action::ZoomIn | Action::ZoomOut => {
                let heading = self.landing_view().1;
                let base = if kind == ZoomStepKind::Repeat {
                    self.zoom()
                } else {
                    heading
                };
                let proposed = if matches!(action, Action::ZoomIn) {
                    base * self.config.zoom_step
                } else {
                    base / self.config.zoom_step
                };
                let clamped = proposed.clamp(self.min_zoom(), self.config.zoom_max);
                let stepped = self.stepped_zoom(kind, heading, clamped);
                self.zoom_to_anchored(canvas::snap_zoom_toward_native(base, stepped));
            }
            Action::ZoomReset => {
                self.zoom_to_anchored(1.0);
            }
            Action::ZoomToFit => {
                if self.try_restore_overview() {
                } else {
                    let windows = self
                        .stage
                        .windows()
                        .filter(|w| self.is_canvas_window(*w))
                        .map(|w| {
                            let loc = self.stage.position_of(w).unwrap_or_default();
                            let size = w.geometry().size;
                            (loc, size)
                        });
                    let anchors = self
                        .config
                        .nav_anchors
                        .iter()
                        .map(|p| (CanvasLoc::truncated(*p), Size::from((0, 0))));
                    if let Some(bbox) = canvas::all_windows_bbox(windows.chain(anchors)) {
                        self.fit_to_bbox(bbox);
                    }
                }
            }
            Action::ZoomToFitSnapped => {
                if self.try_restore_overview() {
                } else if let Some(focused) =
                    self.focused_element().filter(|e| self.is_canvas_window(e))
                {
                    let rects = self.all_windows_with_snap_rects();
                    #[allow(clippy::mutable_key_type)]
                    let cluster = asciiwm::layout::cluster::cluster_of(
                        &focused,
                        &rects,
                        self.config.snap_gap,
                    );
                    let members = self
                        .stage
                        .windows()
                        .filter(|w| cluster.contains(*w))
                        .map(|w| {
                            let loc = self.stage.position_of(w).unwrap_or_default();
                            let size = w.geometry().size;
                            (loc, size)
                        });
                    if let Some(bbox) = canvas::all_windows_bbox(members) {
                        self.fit_to_bbox(bbox);
                    }
                }
            }
            Action::ToggleCanvasFullscreen => {
                use smithay::reexports::winit::monitor::Fullscreen;
                if let Some(crate::backend::Backend::Winit(backend)) = self.backend.as_ref() {
                    let window = backend.window();
                    let next = window
                        .fullscreen()
                        .is_none()
                        .then_some(Fullscreen::Borderless(None));
                    window.set_fullscreen(next);
                }
            }
            Action::ToggleFullscreen => {
                let focused = self.focused_window().filter(|w| !w.is_widget());
                if was_fullscreen.is_some() && !self.is_fullscreen() {
                } else if let Some(output) = focused
                    .as_ref()
                    .and_then(|w| w.wl_surface())
                    .and_then(|s| self.find_fullscreen_output_for_surface(&s))
                {
                    self.exit_fullscreen_on(&output);
                } else if self.is_fullscreen() {
                    self.exit_fullscreen();
                } else if let Some(window) = focused.as_ref() {
                    let target = window
                        .wl_surface()
                        .and_then(|s| self.resolve_fullscreen_output(&s, None));
                    self.enter_fullscreen(window, target);
                }
                if let Some(window) = was_fullscreen.as_ref()
                    && focused.as_ref() == Some(window)
                    && self.is_canvas_window(window)
                    && !self.window_visible_at_least(window, f64::EPSILON)
                {
                    self.navigate_to_window(window, NavZoom::Keep);
                }
            }
            Action::FitWindow => {
                if let Some(window) = self.focused_window().filter(|w| self.is_canvas_window(w)) {
                    self.toggle_fit_window(&window);
                }
            }
            Action::FitWindowSnapped => {
                if let Some(window) = self.focused_window().filter(|w| self.is_canvas_window(w)) {
                    self.toggle_fit_window_snapped(&window);
                }
            }
            Action::FillWindow => {
                if let Some(window) = self.focused_window().filter(|w| self.is_canvas_window(w)) {
                    self.toggle_fill_window(&window);
                }
            }
            Action::SendToOutput(dir) => {
                let Some(element) = self.focused_element().filter(|e| !e.is_widget()) else {
                    return;
                };

                if let StageWindow::Client(window) = &element {
                    if self.is_window_fullscreen(window) {
                        let Some(from_output) = window
                            .wl_surface()
                            .and_then(|s| self.find_fullscreen_output_for_surface(&s))
                        else {
                            return;
                        };
                        let Some(target_output) = self.output_in_direction(&from_output, dir)
                        else {
                            return;
                        };
                        self.enter_fullscreen(window, Some(target_output));
                        self.cancel_window_animation(window);
                        return;
                    }
                    if self.is_pinned(window) {
                        let Some(from_output) = self.output_for_window(&element) else {
                            return;
                        };
                        let Some(target_output) = self.output_in_direction(&from_output, dir)
                        else {
                            return;
                        };
                        self.send_pinned_to_output(window, &target_output);
                        return;
                    }
                }

                let Some(from_output) = self.output_for_window(&element) else {
                    return;
                };
                let Some(target_output) = self.output_in_direction(&from_output, dir) else {
                    return;
                };
                let (target_cam, target_zoom) = {
                    let os = crate::state::output_state(&target_output);
                    (os.camera, os.zoom)
                };
                let geo = element.geometry();
                let chrome = self.element_chrome(&element);
                let align = self.align_point_on(&target_output, chrome, geo.size, target_zoom);
                let bar_f = chrome.bar as f64;
                let center_x = target_cam.x + align.x / target_zoom;
                let center_y = target_cam.y + bar_f / 2.0 + align.y / target_zoom;
                let new_loc = CanvasLoc::truncated(Point::from((
                    center_x - geo.size.w as f64 / 2.0,
                    center_y - geo.size.h as f64 / 2.0,
                )));
                let new_loc = match self.stage.position_of(&element) {
                    Some(cur) => self.fenced(cur, new_loc, self.element_frame(&element, geo.size)),
                    None => new_loc,
                };
                self.map_window(element.clone(), new_loc, true);
                let centre = crate::state::visual_frame_center(new_loc, geo.size, bar_f);
                self.user_moved(&element, crate::state::Settle::Centre(centre));
                let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                self.raise_and_focus_element(&element, serial);
            }
            Action::SendCursorToOutput(dir) => {
                let Some(from_output) = self.active_output() else {
                    return;
                };
                let Some(target_output) = self.output_in_direction(&from_output, dir) else {
                    return;
                };

                let (target_cam, target_zoom) = {
                    let os = crate::state::output_state(&target_output);
                    (os.camera, os.zoom)
                };
                let target_vc = crate::state::usable_center_for_output(&target_output);
                let target_canvas = Point::<f64, Logical>::from((
                    target_cam.x + target_vc.x / target_zoom,
                    target_cam.y + target_vc.y / target_zoom,
                ));

                self.warp_pointer(target_canvas);
                self.focused_output = Some(target_output);
            }
            Action::SwitchLayout(target) => {
                let keyboard = self.seat.get_keyboard().unwrap();
                let name = keyboard.with_xkb_state(self, |mut ctx| {
                    match target {
                        LayoutSwitch::Next => ctx.cycle_next_layout(),
                        LayoutSwitch::Prev => ctx.cycle_prev_layout(),
                        LayoutSwitch::Index(i) => {
                            let count = ctx.xkb().lock().unwrap().layouts().count();
                            if *i < count {
                                ctx.set_layout(Layout(*i as u32));
                            } else {
                                tracing::warn!(
                                    "switch-layout: index {i} out of range ({count} layouts)"
                                );
                            }
                        }
                    }
                    let xkb = ctx.xkb().lock().unwrap();
                    xkb.layout_name(xkb.active_layout()).to_owned()
                });
                self.active_layout = name;
            }
            Action::TogglePinToScreen => {
                self.toggle_pin_to_screen();
            }
            Action::ToggleDecoration(mode) => {
                if let Some(window) = self.decoration_toggle_target() {
                    self.toggle_window_decoration(&window, mode.clone());
                }
            }
            Action::ReloadConfig => {
                self.reload_config();
            }
            Action::ToggleCursorPan => {
                self.set_cursor_edge_pan(!self.cursor_edge_pan);
            }
            Action::SetTrackpad(state) => self.set_trackpad(state),
            Action::Quit => {
                tracing::info!("Quit action triggered — stopping compositor");
                self.quit_saving_session();
            }
        }
    }

    fn go_to_canvas_point(&mut self, x: f64, y: f64) {
        self.user_moved_camera();
        let Some(output) = self.active_output() else {
            return;
        };
        let vc = self.usable_center_screen_on(&output);
        let zoom = self.navigation_target_zoom(&output, false);
        self.set_camera_anchor(&output, Point::from((x, -y)), vc, zoom);
    }

    fn toggle_pin_to_screen(&mut self) {
        let Some(window) = self
            .focused_window()
            .filter(|w| !self.is_window_fullscreen(w))
        else {
            return;
        };
        if self.stage.pin_of(&window).is_some() {
            self.unpin_window(&window, true);
        } else {
            let _ = self.pin_window(&window);
        }
    }

    fn decoration_toggle_target(&self) -> Option<Window> {
        if self.move_or_resize_grab_is_live() {
            return None;
        }
        self.focused_window().filter(|w| {
            let Some(s) = w.wl_surface() else {
                return false;
            };
            !w.is_widget()
                && !self.is_pinned(w)
                && !self.is_window_fullscreen(w)
                && !self.stage.is_fit(w)
                && !self.stage.is_fill(w)
                && !self.pending_fit.contains(&*s)
                && !self.pending_fullscreen.contains_key(&*s)
                && !self.queues_geometry_request(&s)
                && !self.pending_recenter.contains_key(&s.id())
                && !crate::state::owes_a_configured_size(w)
        })
    }

    fn set_trackpad(&mut self, state: &TrackpadState) {
        let target = match state {
            TrackpadState::On => SendEvents::Enabled,
            TrackpadState::Off => SendEvents::Disabled,
            TrackpadState::Toggle => match self.effective_send_events() {
                SendEvents::Disabled => SendEvents::Enabled,
                _ => SendEvents::Disabled,
            },
        };
        self.trackpad_send_events = Some(target);
        self.apply_trackpad_send_events();
    }

    fn try_restore_overview(&mut self) -> bool {
        let Some((saved_camera, saved_zoom)) = self.overview_return() else {
            return false;
        };
        self.user_moved_camera();
        self.set_overview_return(None);
        let vc = self.usable_center_screen();
        self.set_zoom_animation_anchor(
            Point::from((
                saved_camera.x + vc.x / saved_zoom,
                saved_camera.y + vc.y / saved_zoom,
            )),
            vc,
        );
        self.set_camera_target(Some(saved_camera));
        self.set_zoom_target(Some(saved_zoom));
        true
    }

    fn fit_to_bbox(&mut self, bbox: smithay::utils::Rectangle<f64, smithay::utils::Logical>) {
        self.user_moved_camera();
        let usable = self.get_usable_area();
        let vc = self.usable_center_screen();
        let mut fit_zoom = canvas::zoom_to_fit(bbox, usable.size, self.config.zoom_fit_padding);
        if let Some(floor) = self.config.zoom_min.fixed_floor() {
            fit_zoom = fit_zoom.max(floor);
        }
        let bbox_cx = bbox.loc.x + bbox.size.w / 2.0;
        let bbox_cy = bbox.loc.y + bbox.size.h / 2.0;
        let new_camera: Point<f64, smithay::utils::Logical> =
            Point::from((bbox_cx - vc.x / fit_zoom, bbox_cy - vc.y / fit_zoom));
        self.set_overview_return(Some((self.camera(), self.zoom())));
        self.set_zoom_animation_anchor(Point::from((bbox_cx, bbox_cy)), vc);
        self.set_camera_target(Some(new_camera));
        self.set_zoom_target(Some(fit_zoom));
    }

    pub(crate) fn zoom_to_anchored(&mut self, target_zoom: f64) {
        self.user_moved_camera();
        let Some(output) = self.active_output() else {
            return;
        };
        let vc = self.usable_center_screen_on(&output);
        let (camera, zoom) = self.landing_view_on(&output);
        let vc_canvas = Point::from((camera.x + vc.x / zoom, camera.y + vc.y / zoom));
        self.set_camera_anchor(&output, vc_canvas, vc, target_zoom);
    }

    pub(crate) fn stepped_zoom(&mut self, kind: ZoomStepKind, heading: f64, proposed: f64) -> f64 {
        self.with_output_state(|os| {
            let detent = match kind {
                ZoomStepKind::Fresh => os
                    .zoom_step_detent
                    .insert(canvas::ZoomDetent::starting_at(heading)),
                ZoomStepKind::Continued | ZoomStepKind::Repeat => os
                    .zoom_step_detent
                    .get_or_insert_with(|| canvas::ZoomDetent::starting_at(heading)),
            };
            detent.apply(heading, proposed)
        })
        .unwrap_or(proposed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ZoomStepKind {
    Fresh,
    Continued,
    Repeat,
}

fn child_var(env: &HashMap<String, String>, key: &str) -> Option<OsString> {
    env.get(key)
        .map(OsString::from)
        .or_else(|| std::env::var_os(key))
}

fn on_path(cmd: &str, path: &OsStr) -> bool {
    std::env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .any(|dir| {
            std::fs::metadata(dir.join(cmd))
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

pub(crate) const TERMINAL_FALLBACKS: [&str; 7] = [
    "foot",
    "alacritty",
    "ptyxis",
    "kitty",
    "wezterm",
    "gnome-terminal",
    "konsole",
];

pub(crate) const LAUNCHER_FALLBACKS: [&str; 7] = [
    "fuzzel",
    "wofi --show drun",
    "rofi -show drun",
    "bemenu-run",
    "wmenu-run",
    "tofi-drun",
    "mew-run",
];

pub(crate) fn detect_terminal(env: &HashMap<String, String>) -> String {
    if let Some(term) = child_var(env, "TERMINAL").and_then(|t| t.into_string().ok())
        && !term.is_empty()
    {
        return term;
    }
    let path = child_var(env, "PATH").unwrap_or_default();
    for cmd in TERMINAL_FALLBACKS {
        if on_path(cmd, &path) {
            return cmd.to_string();
        }
    }
    "foot".to_string()
}

pub(crate) fn detect_launcher(env: &HashMap<String, String>) -> String {
    if let Some(launcher) = child_var(env, "LAUNCHER").and_then(|l| l.into_string().ok())
        && !launcher.is_empty()
    {
        return launcher;
    }
    let path = child_var(env, "PATH").unwrap_or_default();
    for cmd in LAUNCHER_FALLBACKS {
        let bin = cmd.split_whitespace().next().unwrap();
        if on_path(bin, &path) {
            return cmd.to_string();
        }
    }
    "fuzzel".to_string()
}
