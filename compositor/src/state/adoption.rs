use std::rc::Rc;

use smithay::desktop::Window;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Size};
use smithay::wayland::seat::WaylandFocus;

use asciiwm::canvas::CanvasLoc;
use asciiwm::window_ext::WindowExt;

use crate::decorations::DecorationKey;
use crate::state::{AsciiWm, RelaunchCommand, StageWindow, SuspendedId, SuspendedWindow};
use crate::surface_tree::focus_belongs_to_toplevel;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AdoptOrigin {
    FirstCommit,
    Activation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RevealCause {
    Adopt,
    Released,
    Abandoned,
}

pub struct DeferredAdopt {
    pub root: WlSurface,
    pub sid: SuspendedId,
    pub origin: AdoptOrigin,
}

impl AsciiWm {
    pub(crate) fn adopt_fights_a_grab(&self, window: &Window, sid: SuspendedId) -> bool {
        self.element_under_interactive_grab(&StageWindow::Client(window.clone()))
            || self
                .find_suspended(sid)
                .is_some_and(|s| self.element_under_interactive_grab(&StageWindow::Suspended(s)))
    }

    pub(crate) fn resolve_placed_adopt(
        &mut self,
        window: &Window,
        root: &WlSurface,
        sid: SuspendedId,
        origin: AdoptOrigin,
    ) {
        if self.adopt_fights_a_grab(window, sid) {
            self.defer_adoption(root, sid, origin);
            return;
        }
        let beats_rules = origin == AdoptOrigin::FirstCommit;
        if self.is_window_fullscreen(window)
            || self.is_pinned(window)
            || (!beats_rules
                && (window.is_widget() || window.parent_surface().is_some() || window.is_modal()))
        {
            tracing::debug!(
                "relaunch adopt of {sid:?} skipped: window is fullscreen/pinned/widget/dialog; dismissing stand-in"
            );
            if let Some(s) = self.find_suspended(sid)
                && RelaunchCommand::get(window).is_none()
            {
                RelaunchCommand::set(window, s.relaunch_command.borrow().clone());
            }
            self.dismiss_suspended(sid);
            return;
        }
        self.adopt_relaunched(window, root, sid);
        if let Some(toplevel) = window.toplevel() {
            toplevel.send_configure();
        }
    }

    pub(crate) fn defer_adoption(
        &mut self,
        root: &WlSurface,
        sid: SuspendedId,
        origin: AdoptOrigin,
    ) {
        match self.deferred_adoptions.iter_mut().find(|d| d.root == *root) {
            Some(slot) => slot.sid = sid,
            None => self.deferred_adoptions.push(DeferredAdopt {
                root: root.clone(),
                sid,
                origin,
            }),
        }
    }

    pub(crate) fn relaunch_target_live(&self, sid: SuspendedId) -> bool {
        self.pending_relaunches.contains_key(&sid) && self.find_suspended(sid).is_some()
    }

    pub(crate) fn root_hidden_by_deferred_adopt(&self, surface: &WlSurface) -> bool {
        self.deferred_adoptions
            .iter()
            .any(|d| d.root == *surface && d.origin == AdoptOrigin::FirstCommit)
    }

    pub(crate) fn hidden_by_deferred_adopt<Q: WaylandFocus>(&self, element: &Q) -> bool {
        !self.deferred_adoptions.is_empty()
            && element
                .wl_surface()
                .is_some_and(|s| self.root_hidden_by_deferred_adopt(&s))
    }

    pub(crate) fn queues_geometry_request(&self, surface: &WlSurface) -> bool {
        self.map_pending.contains_key(surface) || self.root_hidden_by_deferred_adopt(surface)
    }

    pub(crate) fn reveal_deferred_adopt(
        &mut self,
        root: &WlSurface,
        origin: AdoptOrigin,
        cause: RevealCause,
    ) {
        if origin != AdoptOrigin::FirstCommit {
            return;
        }
        let Some(window) = self.window_for_surface(root).filter(|_| root.alive()) else {
            return;
        };
        if cause != RevealCause::Adopt {
            self.start_window_open_animation(&window);
        }
        let client = StageWindow::Client(window.clone());
        self.refresh_stable_snap_rect(&client);
        let may_focus =
            Self::rule_allows_focus_on_map(asciiwm::config::applied_rule(root).as_ref());
        let behind_fullscreen = self
            .output_for_window(&window)
            .is_some_and(|o| self.is_output_fullscreen(&o));
        if may_focus {
            if cause == RevealCause::Abandoned || behind_fullscreen {
                self.join_focus_history_last(&client);
            } else {
                let serial = SERIAL_COUNTER.next_serial();
                self.raise_and_focus(&window, serial);
            }
        }
        if cause == RevealCause::Abandoned {
            self.pending_fullscreen.remove(root);
            self.pending_fit.remove(root);
        }
        if cause != RevealCause::Adopt {
            self.apply_queued_geometry_request(root);
            self.window_placed_fresh(&window);
        }
    }

    pub(crate) fn apply_queued_geometry_request(&mut self, root: &WlSurface) {
        let Some(window) = self.window_for_surface(root) else {
            return;
        };
        let fullscreen = self.pending_fullscreen.remove(root);
        let fit = fullscreen.is_none() && self.pending_fit.remove(root);
        if let Some(client_output) = fullscreen {
            let target = self.resolve_fullscreen_output(root, client_output);
            self.enter_fullscreen(&window, target);
        } else if fit {
            self.settle_owed_adopt_rect(&window, root);
            self.decoration_fit(&window);
        }
    }

    fn settle_owed_adopt_rect(&mut self, window: &Window, root: &WlSurface) {
        let Some(adopt_size) = self.pending_adopt_settle.remove(&root.id()) else {
            return;
        };
        let Some(loc) = self.stage.position_of(window) else {
            return;
        };
        self.cache_stable_snap_rect(window, loc, adopt_size);
    }

    fn end_hiding_for_adopt(&mut self, root: &WlSurface) {
        let Some(idx) = self.deferred_adoptions.iter().position(|d| d.root == *root) else {
            return;
        };
        let entry = self.deferred_adoptions.remove(idx);
        self.reveal_deferred_adopt(&entry.root, entry.origin, RevealCause::Adopt);
    }

    pub fn sweep_deferred_adoptions(&mut self) {
        if self.deferred_adoptions.is_empty() {
            return;
        }
        let abandoned: Vec<WlSurface> = self
            .deferred_adoptions
            .iter()
            .filter(|d| !self.relaunch_target_live(d.sid))
            .map(|d| d.root.clone())
            .collect();
        for root in abandoned {
            let Some(idx) = self.deferred_adoptions.iter().position(|d| d.root == root) else {
                continue;
            };
            let entry = self.deferred_adoptions.remove(idx);
            self.reveal_deferred_adopt(&entry.root, entry.origin, RevealCause::Abandoned);
        }
    }

    pub(crate) fn schedule_deferred_adoptions(&mut self) {
        if self.deferred_adoptions.is_empty() {
            return;
        }
        self.loop_handle
            .insert_idle(|data| data.flush_deferred_adoptions());
    }

    pub(crate) fn flush_deferred_adoptions(&mut self) {
        let roots: Vec<WlSurface> = self
            .deferred_adoptions
            .iter()
            .map(|d| d.root.clone())
            .collect();
        for root in roots {
            let Some(idx) = self.deferred_adoptions.iter().position(|d| d.root == root) else {
                continue;
            };
            let (sid, origin) = (
                self.deferred_adoptions[idx].sid,
                self.deferred_adoptions[idx].origin,
            );
            let Some(window) = self.window_for_surface(&root) else {
                self.deferred_adoptions.remove(idx);
                continue;
            };
            let target_live = self.relaunch_target_live(sid);
            if target_live && self.adopt_fights_a_grab(&window, sid) {
                continue;
            }
            self.deferred_adoptions.remove(idx);
            if origin == AdoptOrigin::Activation
                && self
                    .pending_relaunches
                    .get(&sid)
                    .is_some_and(|p| p.token.is_none())
                && self.standin_behind(&window) == Some(sid)
                && !self.came_to_the_slots_size(&window, sid)
            {
                continue;
            }
            let cause = if target_live {
                RevealCause::Adopt
            } else {
                RevealCause::Released
            };
            self.reveal_deferred_adopt(&root, origin, cause);
            if !target_live {
                continue;
            }
            self.resolve_placed_adopt(&window, &root, sid, origin);
            if origin == AdoptOrigin::FirstCommit {
                self.apply_queued_geometry_request(&root);
            }
        }
    }

    pub(super) fn adopt_rect(&self, s: &Rc<SuspendedWindow>) -> (CanvasLoc, Size<i32, Logical>) {
        let suspended = StageWindow::Suspended(s.clone());
        let pos = self.stage.position_of(&suspended).unwrap_or_default();
        let body_size = s.size.get();
        if !s.csd {
            return (pos, body_size);
        }
        let bar = self.window_ssd_bar(&suspended);
        (
            pos - Point::from((0, bar)),
            Size::from((body_size.w, body_size.h + bar)),
        )
    }

    pub(crate) fn adopt_relaunched(&mut self, window: &Window, root: &WlSurface, sid: SuspendedId) {
        let Some(s) = self.find_suspended(sid) else {
            return;
        };
        self.end_hiding_for_adopt(root);
        let suspended = StageWindow::Suspended(s.clone());
        let was_in_front = self.place_behind(window).as_ref() == Some(&suspended);
        let covered = self.has_front_window(sid);
        self.forget_front_window(root);
        let pos = self.stage.position_of(&suspended).unwrap_or_default();
        self.young_window_adopted(window, &s, pos);

        let (adopt_pos, adopt_size) = self.adopt_rect(&s);

        let refocus = matches!(
            self.window_focus,
            Some(crate::state::FocusIntent::Suspended(held)) if held == sid
        ) || self.front_window_yields_focus(sid)
            || self
                .window_focus_surface()
                .is_some_and(|t| focus_belongs_to_toplevel(&t.0, root));

        let client = StageWindow::Client(window.clone());
        let history_slot = self.stage.focus_history().iter().position(|w| *w == client);

        if self.backend.is_some() && !covered {
            let launching = self.is_suspended_launching(sid);
            let focused = self.gated_suspended_focus() == Some(sid);
            self.standin_fades.push(crate::render::StandInFade {
                suspended: s.clone(),
                loc: pos,
                launching,
                focused,
                shrink: 1.0,
                progress: 0.0,
            });
        }
        if let Some(id) = self.stage.id_of(&client) {
            self.window_animations.remove(id);
            self.drop_resize_crossfade(id);
        }
        if let Some(id) = self.stage.id_of(&suspended) {
            self.window_animations.remove(id);
            self.drop_resize_crossfade(id);
        }

        self.drop_owed_recenter(window);

        self.stage.remove(&StageWindow::Client(window.clone()));
        self.stage
            .replace(&suspended, StageWindow::Client(window.clone()));
        self.stage.set_position(window, adopt_pos);
        if window.is_widget() {
            self.enforce_below_windows();
        }
        self.stage.set_restore_size_if_missing(window, adopt_size);
        self.stable_snap_rects.remove(&root.id());
        self.pending_adopt_settle.insert(root.id(), adopt_size);

        if let Some(toplevel) = window.toplevel() {
            toplevel.with_pending_state(|state| {
                state.size = Some(adopt_size);
                state.states.unset(xdg_toplevel::State::Maximized);
            });
        }

        self.decorations.remove(&DecorationKey::Suspended(sid));
        self.render
            .border_cache
            .remove(&DecorationKey::Suspended(sid));
        self.render
            .shadow_cache
            .remove(&DecorationKey::Suspended(sid));

        self.cancel_pending_relaunch(sid);

        if RelaunchCommand::get(window).is_none() {
            RelaunchCommand::set(window, s.relaunch_command.borrow().clone());
        }

        if refocus {
            let serial = SERIAL_COUNTER.next_serial();
            self.set_window_focus(Some(crate::state::FocusTarget(root.clone())), serial);
            self.update_focus_history(root);
            self.activate_riding_batch(window);
            if was_in_front {
                self.stage.raise_with_children(&client);
                self.enforce_below_windows();
            }
        } else if let Some(idx) = history_slot {
            self.stage.restore_focus_history_at(&client, idx);
        } else {
            self.join_focus_history_last(&client);
        }

        self.begin_geometry_animation_seeded(
            window,
            Rectangle::new(adopt_pos.to_f64(), adopt_size.to_f64()),
            crate::state::window_animation::AnimSpace::Canvas,
            Some(adopt_size),
            crate::state::window_animation::GeometryRole::Normal,
            crate::state::window_animation::ContentPolicy::Stretch,
            None,
        );

        self.session_store_mark_dirty();
    }
}
