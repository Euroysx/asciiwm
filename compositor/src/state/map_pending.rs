use std::sync::Mutex;

use smithay::desktop::Window;
use smithay::input::pointer::CursorImageStatus;
use smithay::output::Output;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Size};
use smithay::wayland::compositor::with_states;
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::shell::xdg::ToplevelSurface;

use asciiwm::canvas::Chrome;
use asciiwm::config::{AppliedWindowRule, DecorationMode, WindowPlacement};
use asciiwm::window_ext::{
    WindowExt, decoration_mode_to_wire, set_tiled_states, unset_tiled_states,
};

use crate::decorations::{DecorationKey, WindowDecoration};
use crate::grabs::SizeConstraints;
use crate::state::{
    AdoptOrigin, AsciiWm, FocusIntent, FocusTarget, NavZoom, StageWindow, SuspendedId,
    clamp_pin_frame, frame_loc_for_center, output_logical_size, output_state,
};
use crate::surface_tree::focus_belongs_to_toplevel;

use super::fence::frame_of;
use super::relaunch::RelaunchMatch;

#[derive(Debug, Default)]
pub struct MapPending {
    pub anchor: Option<StageWindow>,
    size_forced: bool,
    pub adoption: Option<SuspendedId>,
    fixed: bool,
}

impl MapPending {
    pub fn new(anchor: Option<StageWindow>) -> Self {
        Self {
            anchor,
            ..Default::default()
        }
    }
}

enum Placement {
    Adopted,
    SizeForced,
    Pinned,
    Canvas(CanvasSpawn),
    Unmoved,
}

struct CanvasSpawn {
    pos: asciiwm::canvas::CanvasLoc,
    at_cursor: bool,
    behind_fullscreen: bool,
}

impl AsciiWm {
    pub(crate) fn place_if_pending(&mut self, window: &Window, root: &WlSurface) {
        let Some(mut pending) = self.map_pending.remove(root) else {
            return;
        };
        let geo = window.geometry();
        let has_size = geo.size.w > 0 && geo.size.h > 0;
        let is_fullscreen = self.stage.is_fullscreen(window);
        let is_fit = self.stage.is_fit(window);

        let limits = SizeConstraints::for_window(window);
        pending.fixed |= limits.min == limits.max && limits.min.w > 0 && limits.min.h > 0;

        let relaunch = if has_size {
            let fixed_at = pending.fixed.then_some(geo.size);
            self.claim_adoption_target(window, root, pending.adoption.take(), fixed_at)
        } else {
            None
        };
        let (adopted_sid, in_front_of) = match relaunch {
            Some(RelaunchMatch::Adopt(sid)) => (Some(sid), None),
            Some(RelaunchMatch::InFront(sid)) => (None, Some(sid)),
            None => (None, None),
        };
        if in_front_of.is_some() {
            pending.adoption = in_front_of;
        }
        let hidden_for_adopt = self.root_hidden_by_deferred_adopt(root);
        if hidden_for_adopt {
            self.pending_fullscreen.remove(root);
            self.pending_fit.remove(root);
        }

        let (applied, already_applied) = self.resolve_and_store_rule(window, root);
        let forced_size = applied
            .as_ref()
            .and_then(|a| a.size)
            .filter(|_| !pending.size_forced);

        if has_size && !is_fit && !is_fullscreen && adopted_sid.is_none() && forced_size.is_none() {
            self.stage.set_restore_size_if_missing(window, geo.size);
        }

        let effective = self.mapping_decoration_mode(window, applied.as_ref());
        let chrome = self.mapping_chrome(root, &effective);

        let mut may_focus = match in_front_of {
            Some(sid) => self.window_focus == Some(FocusIntent::Suspended(sid)),
            None => self.may_focus_on_map(window, applied.as_ref()),
        };
        let mut ended_fullscreen: Option<Output> = None;

        let placement = if let Some(sid) = adopted_sid {
            self.pending_fullscreen.remove(root);
            self.pending_fit.remove(root);
            self.record_young_window(window, root, None, true);
            self.adopt_relaunched(window, root, sid);
            Placement::Adopted
        } else if let Some((w, h)) = forced_size {
            if let Some(toplevel) = window.toplevel() {
                let content = chrome.content_size(Size::from((w, h)));
                toplevel.with_pending_state(|state| {
                    state.size = Some(content);
                });
                toplevel.send_configure();
                pending.size_forced = true;
                Placement::SizeForced
            } else {
                Placement::Unmoved
            }
        } else if !hidden_for_adopt
            && applied.as_ref().is_some_and(|a| a.pinned_to_screen)
            && has_size
            && !is_fullscreen
            && let Some(output) = applied
                .as_ref()
                .and_then(|a| a.output.as_deref())
                .and_then(|name| self.output_by_name(name))
                .or_else(|| self.active_output())
        {
            let rule_position = applied.as_ref().and_then(|a| a.position);
            self.pin_new_window(window, &output, rule_position, geo.size, chrome, may_focus);
            Placement::Pinned
        } else if has_size && !is_fullscreen && !is_fit {

            if !hidden_for_adopt
                && applied
                    .as_ref()
                    .is_none_or(|a| a.position.is_none() && !a.is_widget())
                && let Some((output, on_chain)) = self.fullscreen_hiding_dialog(window)
            {
                may_focus |= on_chain && Self::rule_allows_focus_on_map(applied.as_ref());
                self.end_fullscreen_for_dialog(&output, may_focus);
                ended_fullscreen = Some(output);
            }
            let redirect = self.redirected_anchor(window, pending.anchor.as_ref());
            let spawn = self.canvas_spawn(
                window,
                applied.as_ref(),
                in_front_of,
                pending.anchor.as_ref(),
                redirect.as_ref(),
                geo.size,
                chrome,
            );
            if let Some((anchor, _)) = redirect {
                pending.anchor = Some(anchor);
            }
            let activate = may_focus && !spawn.behind_fullscreen && !hidden_for_adopt;
            self.map_window(window.clone(), spawn.pos, false);
            if activate {
                self.activate_riding_batch(window);
            }
            Placement::Canvas(spawn)
        } else {
            Placement::Unmoved
        };

        if let Some(toplevel) = window.toplevel() {
            send_map_configure(toplevel, applied.as_ref(), &effective, geo.size);
        }
        if effective != DecorationMode::Client {
            self.pending_ssd.insert(root.id());
        }

        if let Some(ref applied) = applied
            && !already_applied
            && applied.is_widget()
        {
            self.enforce_below_windows();
            self.stage.drop_from_focus_history(window);
            let held_focus = self
                .window_focus_surface()
                .is_some_and(|t| focus_belongs_to_toplevel(&t.0, root));
            if held_focus && let Some(prev) = self.stage.focus_history().first().cloned() {
                let serial = SERIAL_COUNTER.next_serial();
                let focus = prev.wl_surface().map(|s| FocusTarget(s.into_owned()));
                self.set_window_focus(focus, serial);
            }
        }

        let finished = has_size && !matches!(placement, Placement::SizeForced);
        if finished {
            if effective == DecorationMode::Server
                && !self
                    .decorations
                    .contains_key(&DecorationKey::Surface(root.id()))
            {
                let deco = WindowDecoration::new(geo.size.w, true, &self.config.decorations);
                self.decorations
                    .insert(DecorationKey::Surface(root.id()), deco);
            }
            if in_front_of.is_some() && !may_focus {
                self.pending_fullscreen.remove(root);
                self.pending_fit.remove(root);
            } else if !matches!(placement, Placement::Adopted)
                && !hidden_for_adopt
                && applied.as_ref().is_some_and(|a| a.fullscreen == Some(true))
            {
                self.pending_fullscreen.entry(root.clone()).or_insert(None);
            }

            let (at_cursor, behind_fullscreen) = match &placement {
                Placement::Canvas(spawn) => (spawn.at_cursor, spawn.behind_fullscreen),
                _ => (false, false),
            };
            let deferred_fit_or_fs =
                self.pending_fit.contains(root) || self.pending_fullscreen.contains_key(root);
            if may_focus
                && !is_fullscreen
                && !behind_fullscreen
                && !deferred_fit_or_fs
                && !matches!(placement, Placement::Adopted)
            {
                let reset = self.config.zoom_reset_on_new_window;
                let cursor_overview_rescue = at_cursor && reset && self.zoom() < 1.0 - 1e-9;
                if self.stage.is_pinned(window)
                    || in_front_of.is_some()
                    || at_cursor && !cursor_overview_rescue
                {
                    let serial = SERIAL_COUNTER.next_serial();
                    self.raise_and_focus(window, serial);
                } else if let Some(output) = &ended_fullscreen {
                    self.navigate_to_window_on(window, output, NavZoom::from_reset(reset));
                } else {
                    self.navigate_to_window(window, NavZoom::from_reset(reset));
                }
            }

            if self.cursor.exec_cursor_deadline.take().is_some() {
                self.cursor.exec_cursor_show_at = None;
                self.cursor.cursor_status = CursorImageStatus::default_named();
            }
            if !matches!(placement, Placement::Adopted) {
                self.refresh_stable_snap_rect(&StageWindow::Client(window.clone()));
                self.session_store_mark_dirty();
                self.start_window_open_animation(window);

                self.apply_queued_geometry_request(root);
            }
            if matches!(placement, Placement::Canvas(_)) {
                self.record_young_window(window, root, pending.anchor.take(), false);
            }
            if let Some(sid) = in_front_of {
                if !may_focus {
                    self.stack_on_standin(window, sid);
                }
                self.open_front_window(window, sid);
            } else if !matches!(placement, Placement::Adopted) && !hidden_for_adopt {
                self.window_placed_fresh(window);
            }
        } else {
            self.map_pending.insert(root.clone(), pending);
        }
    }

    fn claim_adoption_target(
        &mut self,
        window: &Window,
        root: &WlSurface,
        stashed: Option<SuspendedId>,
        fixed_at: Option<Size<i32, Logical>>,
    ) -> Option<RelaunchMatch> {
        let found = self.adoption_target(stashed, window, fixed_at)?;
        if let RelaunchMatch::Adopt(sid) = found
            && self.adopt_fights_a_grab(window, sid)
        {
            self.defer_adoption(root, sid, AdoptOrigin::FirstCommit);
            return None;
        }
        Some(found)
    }

    fn resolve_and_store_rule(
        &self,
        window: &Window,
        root: &WlSurface,
    ) -> (Option<AppliedWindowRule>, bool) {
        let applied = self.live_rule_for(window);
        let already_applied = with_states(root, |states| {
            states.data_map.get::<Mutex<AppliedWindowRule>>().is_some()
        });

        if let Some(ref a) = applied {
            let stored = a.clone();
            with_states(root, |states| {
                states
                    .data_map
                    .insert_if_missing_threadsafe(|| Mutex::new(stored.clone()));
                *states
                    .data_map
                    .get::<Mutex<AppliedWindowRule>>()
                    .unwrap()
                    .lock()
                    .unwrap() = stored;
            });
        }
        (applied, already_applied)
    }

    fn pin_new_window(
        &mut self,
        window: &Window,
        output: &Output,
        rule_position: Option<(i64, i64)>,
        size: Size<i32, Logical>,
        chrome: Chrome,
        activate: bool,
    ) {
        let (rx, ry) = rule_position.unwrap_or((0, 0));
        let out_size = output_logical_size(output);
        let frame_top_left =
            asciiwm::canvas::rule_to_screen_top_left(rx, ry, chrome.frame_size(size), out_size);
        let screen_pos =
            clamp_pin_frame(chrome.content_loc(frame_top_left), size, out_size, chrome);
        let (camera, zoom) = {
            let os = output_state(output);
            (os.camera, os.zoom)
        };
        let canvas = asciiwm::canvas::CanvasLoc::rounded(
            asciiwm::canvas::screen_to_canvas(
                asciiwm::canvas::ScreenPos(screen_pos.to_f64()),
                camera,
                zoom,
            )
            .0,
        );
        self.map_window(window.clone(), canvas, false);
        if activate {
            self.activate_riding_batch(window);
        }
        self.stage.set_pin(
            window,
            asciiwm::stage::PinnedSite {
                output: output.name(),
                screen_pos,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn canvas_spawn(
        &self,
        window: &Window,
        rule: Option<&AppliedWindowRule>,
        in_front_of: Option<SuspendedId>,
        anchor: Option<&StageWindow>,
        redirect: Option<&(StageWindow, Vec<Window>)>,
        size: Size<i32, Logical>,
        chrome: Chrome,
    ) -> CanvasSpawn {
        let mut at_cursor = false;
        let mut behind_fullscreen = false;
        let frame = frame_of(chrome, size);
        let pos = if let Some(rule) = rule
            && let Some((x, y)) = rule.position
        {
            asciiwm::canvas::rule_to_content(x, y, size, chrome)
        } else if let Some(parent_surface) = window.parent_surface()
            && let Some(parent_win) = self.window_for_surface(&parent_surface)
            && let Some(parent_loc) = self.stage.position_of(&parent_win)
        {
            let parent_size = if self.pending_recenter.contains_key(&parent_surface.id())
                || super::owes_a_configured_size(&parent_win)
            {
                super::configured_window_size(&parent_win)
            } else {
                parent_win.geometry().size
            };
            let pos = parent_loc
                + Point::from((
                    parent_size.w / 2 - size.w / 2,
                    parent_size.h / 2 - size.h / 2,
                ));
            let parent_frame = frame_of(self.element_chrome(&parent_win), parent_size);
            if self.frame_fits(parent_loc, parent_frame) {
                self.fenced_new(pos, frame)
            } else {
                pos
            }
        } else if let Some(s) = in_front_of.and_then(|sid| self.find_suspended(sid)) {
            let standin = StageWindow::Suspended(s);
            let pos = frame_loc_for_center(self.nav_center(&standin), size, chrome.bar);
            let standin_loc = self.stage.position_of(&standin).unwrap_or_default();
            let standin_frame = self.element_frame(&standin, standin.geometry().size);
            if self.frame_fits(standin_loc, standin_frame) {
                self.fenced_new(pos, frame)
            } else {
                pos
            }
        } else {
            let bg_pos = self.fullscreen_background_pos(window, size, chrome);
            behind_fullscreen = bg_pos.is_some();
            let cursor_pos = if bg_pos.is_none()
                && matches!(self.config.window_placement, WindowPlacement::Cursor)
            {
                self.cursor_placement_pos(size, chrome)
            } else {
                None
            };
            at_cursor = cursor_pos.is_some();
            let auto_pos = if bg_pos.is_none()
                && cursor_pos.is_none()
                && matches!(self.config.window_placement, WindowPlacement::Auto)
            {
                redirect
                    .and_then(|(to, young)| {
                        self.place_adjacent_past(to, window, size, chrome, young)
                    })
                    .or_else(|| self.auto_placement_pos(window, anchor, size, chrome))
            } else {
                None
            };
            let placed = bg_pos
                .or(cursor_pos)
                .or(auto_pos)
                .unwrap_or_else(|| self.center_placement_pos(size, chrome));
            let placed = self.fenced_new(placed, frame);
            if behind_fullscreen {
                placed
            } else {
                self.cascade_position(placed, window, frame)
            }
        };
        CanvasSpawn {
            pos,
            at_cursor,
            behind_fullscreen,
        }
    }
}

fn send_map_configure(
    toplevel: &ToplevelSurface,
    rule: Option<&AppliedWindowRule>,
    effective: &DecorationMode,
    size: Size<i32, Logical>,
) {
    if rule.and_then(|r| r.decoration.as_ref()).is_some() {
        let wire = decoration_mode_to_wire(effective);
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(wire);
        });
    }

    let skip_tiled = matches!(effective, DecorationMode::None);
    if skip_tiled {
        unset_tiled_states(toplevel);
    } else {
        set_tiled_states(toplevel);
        let already_sized = toplevel.with_pending_state(|s| s.size.is_some());
        if !already_sized {
            toplevel.with_pending_state(|state| {
                state.size = Some(size);
            });
        }
    }

    toplevel.send_configure();
}

impl AsciiWm {
    pub(super) fn may_focus_on_map(
        &self,
        window: &Window,
        rule: Option<&AppliedWindowRule>,
    ) -> bool {
        Self::rule_allows_focus_on_map(rule) && !self.opens_beside_unfocused_parent(window)
    }

    pub(super) fn rule_allows_focus_on_map(rule: Option<&AppliedWindowRule>) -> bool {
        rule.is_none_or(|r| !r.is_widget() && r.focus_on_open != Some(false))
    }

    fn opens_beside_unfocused_parent(&self, window: &Window) -> bool {
        let Some(parent) = window
            .parent_surface()
            .filter(|p| self.window_for_surface(p).is_some())
        else {
            return false;
        };
        let intent = self.window_focus_surface();
        if let Some(own) = window.toplevel().map(|t| t.wl_surface())
            && intent.is_some_and(|t| focus_belongs_to_toplevel(&t.0, own))
        {
            return false;
        }
        !self
            .window_focus_surface()
            .is_some_and(|t| focus_belongs_to_toplevel(&t.0, &parent))
    }
}
