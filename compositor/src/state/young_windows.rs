use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use smithay::desktop::Window;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Point, SERIAL_COUNTER};
use smithay::wayland::seat::WaylandFocus;

use asciiwm::canvas::CanvasLoc;
use asciiwm::window_ext::WindowExt;

use super::relaunch::RelaunchPlace;
use super::{AsciiWm, StageWindow, SuspendedWindow};
use crate::surface_tree::focus_belongs_to_toplevel;

pub(crate) const YOUNG_GRACE: Duration = Duration::from_secs(30);

#[derive(Debug)]
struct YoungWindow {
    placed_at: Instant,
    leads: bool,
    anchor: Option<StageWindow>,
    slot: Option<AdoptedSlot>,
}

#[derive(Debug)]
struct AdoptedSlot {
    standin: Rc<SuspendedWindow>,
    pos: CanvasLoc,
    place: RelaunchPlace,
    blocked: bool,
}

impl YoungWindow {
    fn young(&self) -> bool {
        self.placed_at.elapsed() < YOUNG_GRACE
    }
}

#[derive(Debug, Default)]
pub struct YoungWindows(HashMap<Window, YoungWindow>);

impl YoungWindows {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    fn get(&self, window: &Window) -> Option<&YoungWindow> {
        self.0.get(window).filter(|y| y.young())
    }

    fn prune(&mut self) {
        self.0.retain(|_, y| y.young());
    }
}

impl AsciiWm {
    pub fn touch_young_window(&mut self, window: &Window) {
        self.young_windows.0.remove(window);
    }

    pub(crate) fn touch_young_window_under_pointer(&mut self) {
        self.young_windows.prune();
        if self.young_windows.0.is_empty() || self.pointer_over.is_screen_space() {
            return;
        }
        let pos = self.seat.get_pointer().unwrap().current_location();
        if let Some(window) = self.topmost_client_under(pos) {
            self.touch_young_window(&window);
        }
    }

    pub(crate) fn touch_focused_young_window(&mut self) {
        self.young_windows.prune();
        if self.young_windows.0.is_empty() {
            return;
        }
        if let Some(window) = self.focus_root_window() {
            self.touch_young_window(&window);
        }
    }

    pub(super) fn record_young_window(
        &mut self,
        window: &Window,
        root: &WlSurface,
        anchor: Option<StageWindow>,
        adopted: bool,
    ) {
        self.young_windows.prune();
        let app_id = window.app_id_or_class().unwrap_or_default();
        if app_id.is_empty()
            || window.parent_surface().is_some()
            || window.is_modal()
            || window.is_widget()
            || self.is_window_fullscreen(window)
            || self.pending_fullscreen.contains_key(root)
        {
            return;
        }
        let leads = !adopted && !self.app_has_real_window(window, &app_id);
        self.young_windows.0.insert(
            window.clone(),
            YoungWindow {
                placed_at: Instant::now(),
                leads,
                anchor: anchor.filter(|_| !adopted),
                slot: None,
            },
        );
    }

    pub(super) fn window_placed_fresh(&mut self, window: &Window) {
        let app_id = window.app_id_or_class().unwrap_or_default();
        if app_id.is_empty()
            || window.parent_surface().is_some()
            || window.is_modal()
            || window.is_widget()
            || self.app_has_real_window(window, &app_id)
        {
            return;
        }
        for (adopter, young) in &mut self.young_windows.0 {
            if let Some(slot) = &mut young.slot
                && adopter.app_id_or_class().as_deref() == Some(app_id.as_str())
            {
                slot.blocked = true;
            }
        }
        self.dismiss_returned_slots(&app_id);
    }

    fn app_has_real_window(&self, window: &Window, app_id: &str) -> bool {
        self.stage.windows().filter_map(|w| w.client()).any(|w| {
            w != window
                && w.app_id_or_class().as_deref() == Some(app_id)
                && !w
                    .wl_surface()
                    .is_some_and(|s| self.map_pending.contains_key(&*s))
                && self.young_windows.get(w).is_none()
        })
    }

    pub(super) fn young_window_adopted(
        &mut self,
        window: &Window,
        standin: &Rc<SuspendedWindow>,
        pos: CanvasLoc,
    ) {
        let place = self.relaunch_place(standin.id);
        if let Some(young) = self.young_windows.0.get_mut(window) {
            young.leads = false;
            young.anchor = None;
            young.slot = place.map(|place| AdoptedSlot {
                standin: standin.clone(),
                pos,
                place,
                blocked: false,
            });
        }
    }

    pub(super) fn is_young(&self, window: &Window) -> bool {
        self.young_windows.get(window).is_some()
    }

    pub(crate) fn give_back_slot(&mut self, window: &Window, surface: &WlSurface) -> bool {
        let now = Instant::now();
        let marked = self
            .suspend_marks
            .get(&surface.id())
            .is_some_and(|mark| mark.deadline > now)
            || self
                .real_close_marks
                .get(&surface.id())
                .is_some_and(|deadline| *deadline > now);
        if marked || self.is_pinned(window) || self.root_hidden_by_deferred_adopt(surface) {
            return false;
        }
        let Some(slot) = self
            .young_windows
            .0
            .get_mut(window)
            .filter(|y| y.young())
            .and_then(|y| y.slot.take_if(|slot| !slot.blocked))
        else {
            return false;
        };
        let was_focused = self
            .window_focus_surface()
            .is_some_and(|t| focus_belongs_to_toplevel(&t.0, surface));
        self.snapshot_closing_window(window, surface, None, Point::default(), true);
        if let Some(id) = self.stage.id_of(window) {
            self.window_animations.remove(id);
            self.drop_resize_crossfade(id);
        }
        let sid = slot.standin.id;
        self.standin_fades.retain(|fade| fade.suspended.id != sid);
        self.release_fit_push(window);
        self.stage
            .convert(window, StageWindow::Suspended(slot.standin), slot.pos);
        self.raise_covered_front_windows();
        self.repend_relaunch(sid, slot.place);
        if was_focused {
            self.set_suspended_focus(sid, SERIAL_COUNTER.next_serial());
        }
        self.session_store_mark_dirty();
        true
    }

    pub(super) fn redirected_anchor(
        &self,
        window: &Window,
        snapshot: Option<&StageWindow>,
    ) -> Option<(StageWindow, Vec<Window>)> {
        let young = snapshot?.client()?;
        let app_id = window.app_id_or_class().filter(|a| !a.is_empty())?;
        if young.app_id_or_class().as_deref() != Some(app_id.as_str())
            || !self.is_canvas_window(young)
        {
            return None;
        }
        let record = self.young_windows.get(young).filter(|y| y.leads)?;
        let anchor = record
            .anchor
            .clone()
            .filter(|a| self.usable_auto_anchor(a))?;
        let siblings = self
            .young_windows
            .0
            .iter()
            .filter(|(w, y)| y.young() && w.app_id_or_class().as_deref() == Some(app_id.as_str()))
            .map(|(w, _)| w.clone())
            .collect();
        Some((anchor, siblings))
    }

    pub(super) fn anchor_left_behind(&self, surface: &WlSurface) -> Option<StageWindow> {
        self.young_windows
            .0
            .iter()
            .find(|(w, y)| y.young() && y.leads && w.wl_surface().is_some_and(|s| &*s == surface))
            .and_then(|(_, y)| y.anchor.clone())
    }

    pub(crate) fn forget_young_window(&mut self, surface: &WlSurface) {
        self.young_windows
            .0
            .retain(|w, _| w.wl_surface().is_none_or(|s| &*s != surface));
    }

    #[cfg(test)]
    pub fn age_young_window_for_test(&mut self, window: &Window, by: Duration) {
        if let Some(young) = self.young_windows.0.get_mut(window) {
            young.placed_at -= by;
        }
    }
}
