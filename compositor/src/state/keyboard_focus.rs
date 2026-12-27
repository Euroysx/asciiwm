use smithay::desktop::{PopupKeyboardGrab, PopupPointerGrab, PopupUngrabStrategy, Window};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, SERIAL_COUNTER};
use smithay::wayland::seat::WaylandFocus;

use asciiwm::window_ext::WindowExt;

use super::{
    AsciiWm, FocusIntent, FocusTarget, StageWindow, SuspendedId, layer_counts_for_exclusive_focus,
    layer_is_mapped,
};

impl AsciiWm {
    pub fn topmost_modal_child(&self, window: &Window) -> Option<Window> {
        let parent_surface = window.wl_surface()?;
        let child = self
            .stage
            .windows()
            .rfind(|w| {
                w.parent_surface().as_ref() == Some(&*parent_surface) && w.is_modal() && w.alive()
            })
            .and_then(|w| w.client())
            .cloned()?;
        self.topmost_modal_child_inner(&child, 9).or(Some(child))
    }

    fn topmost_modal_child_inner(&self, window: &Window, depth: u8) -> Option<Window> {
        if depth == 0 {
            return None;
        }
        let parent_surface = window.wl_surface()?;
        let child = self
            .stage
            .windows()
            .rfind(|w| {
                w.parent_surface().as_ref() == Some(&*parent_surface) && w.is_modal() && w.alive()
            })
            .and_then(|w| w.client())
            .cloned()?;
        self.topmost_modal_child_inner(&child, depth - 1)
            .or(Some(child))
    }

    pub fn raise_and_focus(&mut self, window: &Window, serial: smithay::utils::Serial) {
        if self.hidden_by_deferred_adopt(window) {
            return;
        }
        self.raise_with_children(&StageWindow::Client(window.clone()));
        self.enforce_below_windows();

        let focus_surface = self
            .topmost_modal_child(window)
            .or(Some(window.clone()))
            .and_then(|w| w.wl_surface().map(|s| FocusTarget(s.into_owned())));

        self.set_window_focus(focus_surface, serial);
    }

    pub fn raise_and_focus_element(
        &mut self,
        element: &StageWindow,
        serial: smithay::utils::Serial,
    ) {
        match element {
            StageWindow::Client(w) => self.raise_and_focus(w, serial),
            StageWindow::Suspended(s) => self.focus_and_raise_suspended(s.id),
        }
    }

    pub(crate) fn set_focus_intent(&mut self, intent: Option<FocusIntent>) {
        if self.window_focus == intent {
            return;
        }
        self.window_focus = intent;
        self.session_store_mark_dirty();
    }

    pub fn set_window_focus(
        &mut self,
        target: Option<FocusTarget>,
        serial: smithay::utils::Serial,
    ) {
        if let Some(t) = &target
            && self.root_hidden_by_deferred_adopt(&t.0)
        {
            return;
        }
        self.set_focus_intent(target.map(FocusIntent::Surface));
        self.suppress_auto_anchor = false;
        self.on_demand_layer = None;
        self.update_keyboard_focus(serial);
    }

    pub fn clear_focus_to_empty_canvas(&mut self, serial: smithay::utils::Serial) {
        self.set_window_focus(None, serial);
        self.suppress_auto_anchor = true;
    }

    pub fn set_suspended_focus(&mut self, id: SuspendedId, serial: smithay::utils::Serial) {
        self.set_focus_intent(Some(FocusIntent::Suspended(id)));
        self.suppress_auto_anchor = false;
        self.on_demand_layer = None;
        self.update_keyboard_focus(serial);
    }

    pub fn window_focus_surface(&self) -> Option<&FocusTarget> {
        match &self.window_focus {
            Some(FocusIntent::Surface(t)) => Some(t),
            _ => None,
        }
    }

    pub fn focused_anchor_element(&self) -> Option<StageWindow> {
        match self.window_focus.as_ref()? {
            FocusIntent::Surface(t) => self.window_for_surface(&t.0).map(StageWindow::Client),
            FocusIntent::Suspended(id) => self.find_suspended(*id).map(StageWindow::Suspended),
        }
    }

    pub fn gated_suspended_focus(&self) -> Option<SuspendedId> {
        let FocusIntent::Suspended(id) = self.window_focus.as_ref()? else {
            return None;
        };
        let seat_focus_empty = self
            .seat
            .get_keyboard()
            .is_none_or(|kb| kb.current_focus().is_none());
        seat_focus_empty.then_some(*id)
    }

    pub fn update_keyboard_focus(&mut self, serial: smithay::utils::Serial) {
        if self.session_lock.is_locked() {
            return;
        }

        let target = self
            .exclusive_layer_focus()
            .or_else(|| self.on_demand_layer_focus())
            .or_else(|| self.focused_window_target());

        let leaving_grab_root = self
            .popup_grab
            .as_ref()
            .is_some_and(|g| g.has_keyboard_grab && target.as_ref().map(|t| &t.0) != Some(&g.root));
        if leaving_grab_root {
            self.tear_down_popup_grab();
        }

        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.is_grabbed() {
            keyboard.set_focus(self, target, serial);
            return;
        }

        self.set_keyboard_focus(target, serial);
    }

    pub(crate) fn tear_down_popup_grab(&mut self) {
        let Some(mut g) = self.popup_grab.take() else {
            return;
        };
        g.grab.ungrab(PopupUngrabStrategy::All);
        let keyboard = self.seat.get_keyboard().unwrap();
        if g.has_keyboard_grab
            && keyboard.with_grab(|_, grab| grab.is::<PopupKeyboardGrab<AsciiWm>>()) == Some(true)
        {
            keyboard.unset_grab(self);
        }
        self.loop_handle.insert_idle(move |data| {
            let pointer = data.seat.get_pointer().unwrap();
            let still_the_dead_popup_grab = data.popup_grab.is_none()
                && pointer.with_grab(|_, grab| grab.is::<PopupPointerGrab<AsciiWm>>())
                    == Some(true);
            if still_the_dead_popup_grab {
                let time = crate::input::monotonic_time();
                pointer.unset_grab(data, SERIAL_COUNTER.next_serial(), time);
            }
        });
    }

    fn focused_window_target(&self) -> Option<FocusTarget> {
        use smithay::utils::IsAlive;
        match &self.window_focus {
            Some(FocusIntent::Suspended(_)) => None,
            Some(FocusIntent::Surface(t)) if t.0.alive() => Some(t.clone()),
            Some(FocusIntent::Surface(_)) => self
                .stage
                .focus_history()
                .iter()
                .find(|w| w.alive())
                .and_then(|w| w.wl_surface().map(|s| FocusTarget(s.into_owned()))),
            None => None,
        }
    }

    fn exclusive_layer_focus(&self) -> Option<FocusTarget> {
        use smithay::utils::IsAlive;
        use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer};

        for idx in self.canvas_layer_indices_sorted() {
            let cl = &self.canvas_layers[idx];
            let s = cl.surface.wl_surface();
            if s.alive()
                && layer_counts_for_exclusive_focus(&cl.surface)
                && cl.surface.cached_state().keyboard_interactivity
                    == KeyboardInteractivity::Exclusive
            {
                return Some(FocusTarget(s.clone()));
            }
        }
        for output in self.space.outputs() {
            let layers: &[Layer] = if self.is_output_fullscreen(output) {
                &[Layer::Overlay]
            } else {
                &[Layer::Overlay, Layer::Top, Layer::Bottom, Layer::Background]
            };
            for &layer in layers {
                for (surface, _) in self.layers_on_sorted(output, layer) {
                    let s = surface.wl_surface();
                    if surface.alive()
                        && s.alive()
                        && layer_counts_for_exclusive_focus(&surface)
                        && surface.cached_state().keyboard_interactivity
                            == KeyboardInteractivity::Exclusive
                    {
                        return Some(FocusTarget(s.clone()));
                    }
                }
            }
        }
        None
    }

    fn on_demand_layer_focus(&self) -> Option<FocusTarget> {
        use smithay::utils::IsAlive;
        use smithay::wayland::shell::wlr_layer::KeyboardInteractivity;

        let surface = self.on_demand_layer.as_ref()?;
        if !surface.alive() {
            return None;
        }
        (self.layer_interactivity(surface) == Some(KeyboardInteractivity::OnDemand))
            .then(|| FocusTarget(surface.clone()))
    }

    pub fn focus_layer_if_on_demand(
        &mut self,
        surface: Option<WlSurface>,
        serial: smithay::utils::Serial,
    ) {
        use smithay::wayland::compositor::get_parent;
        use smithay::wayland::shell::wlr_layer::KeyboardInteractivity;

        let surface = surface.map(|mut s| {
            while let Some(parent) = get_parent(&s) {
                s = parent;
            }
            match self.popups.find_popup(&s) {
                Some(kind) => smithay::desktop::find_popup_root_surface(&kind).unwrap_or(s),
                None => s,
            }
        });

        if let Some(surface) = surface
            && self.layer_interactivity(&surface) == Some(KeyboardInteractivity::OnDemand)
            && !self.layer_hidden_by_fullscreen(&surface)
        {
            if self.on_demand_layer.as_ref() != Some(&surface) {
                self.on_demand_layer = Some(surface);
                self.update_keyboard_focus(serial);
            }
            return;
        }

        if self.on_demand_layer.take().is_some() {
            self.update_keyboard_focus(serial);
        }
    }

    pub(crate) fn claim_on_demand_layer_at_map(&mut self, layer: &smithay::desktop::LayerSurface) {
        use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer};

        let surface = layer.wl_surface();
        let held_higher = self.on_demand_layer_focus().is_some_and(|holder| {
            self.space.outputs().any(|output| {
                smithay::desktop::layer_map_for_output(output)
                    .layers()
                    .any(|l| {
                        l.wl_surface() == &holder.0
                            && layer_rank(l.layer()) > layer_rank(layer.layer())
                    })
            })
        });
        if matches!(layer.layer(), Layer::Top | Layer::Overlay)
            && layer.cached_state().keyboard_interactivity == KeyboardInteractivity::OnDemand
            && !self.session_lock.is_locked()
            && !self.layer_hidden_by_fullscreen(surface)
            && self.exclusive_layer_focus().is_none()
            && !held_higher
        {
            self.on_demand_layer = Some(surface.clone());
        }
    }

    pub(crate) fn drop_unmapped_layer_claims(&mut self, layer: &smithay::desktop::LayerSurface) {
        use smithay::wayland::shell::wlr_layer::KeyboardInteractivity;

        let surface = layer.wl_surface();
        let mapped = layer_is_mapped(layer);
        if self.on_demand_layer.as_ref() == Some(surface)
            && (!mapped
                || layer.cached_state().keyboard_interactivity == KeyboardInteractivity::None)
        {
            self.on_demand_layer = None;
        }
        if !mapped && self.popup_grab.as_ref().is_some_and(|g| &g.root == surface) {
            self.tear_down_popup_grab();
        }
    }

    pub fn set_keyboard_focus(
        &mut self,
        target: Option<FocusTarget>,
        serial: smithay::utils::Serial,
    ) {
        let keyboard = self.seat.get_keyboard().unwrap();

        if self.config.remember_layout_per_window {
            let old = keyboard.current_focus();
            let focus_changing = old.as_ref().map(|f| &f.0) != target.as_ref().map(|f| &f.0);
            if focus_changing {
                self.remember_window_layout(&keyboard, old.as_ref(), target.as_ref());
            }
        }

        keyboard.set_focus(self, target, serial);
    }

    fn remember_window_layout(
        &mut self,
        keyboard: &smithay::input::keyboard::KeyboardHandle<Self>,
        old: Option<&FocusTarget>,
        new: Option<&FocusTarget>,
    ) {
        use smithay::input::keyboard::Layout;
        use smithay::utils::IsAlive;
        use smithay::wayland::compositor::with_states;
        use std::cell::Cell;

        let current =
            keyboard.with_xkb_state(self, |ctx| ctx.xkb().lock().unwrap().active_layout());

        if let Some(old) = old
            && old.0.alive()
        {
            with_states(&old.0, |states| {
                states
                    .data_map
                    .get_or_insert::<Cell<Layout>, _>(Cell::default)
                    .set(current)
            });
        }

        let Some(new) = new else { return };
        let saved = with_states(&new.0, |states| {
            states
                .data_map
                .get_or_insert::<Cell<Layout>, _>(Cell::default)
                .get()
        });

        let layout_count =
            keyboard.with_xkb_state(self, |ctx| ctx.xkb().lock().unwrap().layouts().count());
        if saved == current || saved.0 as usize >= layout_count {
            return;
        }

        keyboard.set_focus(self, None, smithay::utils::SERIAL_COUNTER.next_serial());
        let name = keyboard.with_xkb_state(self, |mut ctx| {
            ctx.set_layout(saved);
            let xkb = ctx.xkb().lock().unwrap();
            xkb.layout_name(xkb.active_layout()).to_owned()
        });
        self.active_layout = name;
    }

    pub fn focused_window(&self) -> Option<Window> {
        let keyboard = self.seat.get_keyboard()?;
        let focus = keyboard.current_focus()?;
        self.stage
            .windows()
            .find(|w| w.wl_surface().as_deref() == Some(&focus.0))
            .and_then(|w| w.client())
            .cloned()
    }

    pub(crate) fn focus_root_window(&self) -> Option<Window> {
        let keyboard = self.seat.get_keyboard()?;
        let focus = keyboard.current_focus()?;
        self.window_for_surface_root(&focus.0)
    }

    pub fn focused_element(&self) -> Option<StageWindow> {
        if let Some(window) = self.focused_window() {
            return Some(StageWindow::Client(window));
        }
        self.gated_suspended_focus()
            .and_then(|id| self.find_suspended(id))
            .map(StageWindow::Suspended)
    }
}

fn layer_rank(layer: smithay::wayland::shell::wlr_layer::Layer) -> u8 {
    use smithay::wayland::shell::wlr_layer::Layer;

    match layer {
        Layer::Background => 0,
        Layer::Bottom => 1,
        Layer::Top => 2,
        Layer::Overlay => 3,
    }
}
