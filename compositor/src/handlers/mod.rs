pub mod background_effect;
pub mod compositor;
pub mod layer_shell;
pub mod xdg_shell;

use crate::decorations::DecorationKey;
use crate::state::{AsciiWm, FocusIntent, FocusTarget};
use crate::surface_tree::focus_belongs_to_toplevel;
use asciiwm::window_ext::WindowExt;
use smithay::wayland::seat::WaylandFocus;
use smithay::{
    backend::input::InputTime,
    backend::renderer::{ImportDma, multigpu::ApiDevice},
    input::{
        Seat, SeatHandler, SeatState,
        dnd::{self, DnDGrab},
        keyboard,
        pointer::{CursorIcon, CursorImageStatus, Focus, PointerHandle},
        tablet::TabletSeatHandler,
    },
    reexports::input::DeviceCapability as LibinputCapability,
    reexports::wayland_server::{
        Resource,
        protocol::{wl_output::WlOutput, wl_surface::WlSurface},
    },
    utils::Serial,
    utils::{Logical, Point},
    wayland::{
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        fractional_scale::FractionalScaleHandler,
        idle_inhibit::IdleInhibitHandler,
        input_method::{InputMethodHandler, PopupSurface},
        keyboard_shortcuts_inhibit::{KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitor},
        output::OutputHandler,
        pointer_constraints::PointerConstraintsHandler,
        security_context::{
            SecurityContext, SecurityContextHandler, SecurityContextListenerSource,
        },
        selection::{
            SelectionHandler,
            data_device::{
                DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler, set_data_device_focus,
            },
            ext_data_control::{
                DataControlHandler as ExtDataControlHandler,
                DataControlState as ExtDataControlState,
            },
            primary_selection::{
                PrimarySelectionHandler, PrimarySelectionState, set_primary_focus,
            },
            wlr_data_control::{DataControlHandler, DataControlState},
        },
        xdg_activation::{
            XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
        },
    },
};

smithay::delegate_dispatch2!(AsciiWm);

impl SeatHandler for AsciiWm {
    type KeyboardFocus = FocusTarget;
    type PointerFocus = FocusTarget;
    type TouchFocus = FocusTarget;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        if self.cursor.grab_cursor || self.cursor.decoration_cursor {
            return;
        }
        if self.cursor.exec_cursor_deadline.is_some()
            && self
                .cursor
                .exec_cursor_show_at
                .is_none_or(|t| std::time::Instant::now() >= t)
            && matches!(&image, CursorImageStatus::Named(icon) if *icon == CursorIcon::Default)
        {
            self.cursor.cursor_status = CursorImageStatus::Named(CursorIcon::Wait);
        } else {
            self.cursor.cursor_status = image;
        }
        self.mark_all_dirty();
    }

    fn led_state_changed(&mut self, _seat: &Seat<Self>, led_state: keyboard::LedState) {
        for device in self
            .input_devices
            .iter_mut()
            .filter(|d| d.has_capability(LibinputCapability::Keyboard))
        {
            device.led_update(led_state.into());
        }
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&Self::KeyboardFocus>) {
        let dh = &self.display_handle;
        let client = focused.and_then(|f| dh.get_client(f.0.id()).ok());
        set_data_device_focus(dh, seat, client.clone());
        set_primary_focus(dh, seat, client);

        if let Some(focus) = focused {
            if self.stage.cycle_state().is_some() && !self.cycle_navigating {
                self.end_cycle();
            }
            if self.stage.cycle_state().is_none() {
                self.update_focus_history(&focus.0);
            }
        }

        if let Some(focus) = focused
            && self.window_for_surface(&focus.0).is_some()
        {
            self.set_focus_intent(Some(FocusIntent::Surface(focus.clone())));
        }
    }
}

impl SelectionHandler for AsciiWm {
    type SelectionUserData = ();
}

impl DataDeviceHandler for AsciiWm {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.data_device_state
    }
}

impl WaylandDndGrabHandler for AsciiWm {
    fn dnd_requested<S: dnd::Source>(
        &mut self,
        source: S,
        icon: Option<WlSurface>,
        seat: Seat<Self>,
        serial: Serial,
        type_: dnd::GrabType,
    ) {
        let touch_slot = match type_ {
            dnd::GrabType::Pointer => {
                let pointer = seat.get_pointer().unwrap();
                let start_data = pointer.grab_start_data().unwrap();
                let grab = DnDGrab::new_pointer(&self.display_handle, start_data, source, seat);
                pointer.set_grab(self, grab, serial, Focus::Keep);
                None
            }
            dnd::GrabType::Touch => {
                let touch = seat.get_touch().unwrap();
                let start_data = touch.grab_start_data().unwrap();
                let slot = start_data.slot;
                if self.session_lock.is_locked()
                    || self.touch_state.only_seat_slot() != Some(slot)
                    || self.touch_state.down_serial(slot) != Some(serial)
                {
                    source.cancel();
                    return;
                }
                let grab = DnDGrab::new_touch(&self.display_handle, start_data, source, seat);
                touch.set_grab(self, grab, serial);
                Some(slot)
            }
        };
        self.dnd_icon = icon.map(|surface| crate::state::DndIcon {
            surface,
            offset: (0, 0).into(),
            touch_slot,
        });
    }
}
impl dnd::DndGrabHandler for AsciiWm {
    fn dropped(
        &mut self,
        _target: Option<dnd::DndTarget<'_, Self>>,
        _validated: bool,
        _seat: Seat<Self>,
        _location: Point<f64, Logical>,
    ) {
        self.dnd_icon = None;
    }

    fn cancelled(&mut self, _seat: Seat<Self>, _location: Point<f64, Logical>) {
        self.dnd_icon = None;
    }
}

impl OutputHandler for AsciiWm {
    fn output_bound(&mut self, output: smithay::output::Output, wl_output: WlOutput) {
        if self.output_is_live(&output) {
            asciiwm::protocols::foreign_toplevel::send_output_enter(
                &mut self.foreign_toplevel_state,
                &wl_output,
            );
        }
    }
}

impl TabletSeatHandler for AsciiWm {
    type ToolFocus = FocusTarget;

    fn tablet_tool_image(
        &mut self,
        _tool: &smithay::backend::input::TabletToolDescriptor,
        image: CursorImageStatus,
    ) {
        if self.session_lock.is_locked() {
            return;
        }
        self.cursor.cursor_status = image;
    }
}

impl DmabufHandler for AsciiWm {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: smithay::backend::allocator::dmabuf::Dmabuf,
        notifier: ImportNotifier,
    ) {
        let Some(backend) = self.backend.as_mut() else {
            notifier.failed();
            return;
        };
        let Some(Ok(software)) =
            backend.with_renderer(|r| r.import_dmabuf(&dmabuf, None).map(|_| r.is_software()))
        else {
            notifier.failed();
            return;
        };
        if let crate::backend::Backend::Udev(udev) = backend {
            let adopt = match dmabuf.node() {
                None => software,
                Some(node) => udev
                    .gpu_manager
                    .devices()
                    .is_ok_and(|mut devices| devices.all(|d| *d.node() != node)),
            };
            if adopt {
                dmabuf.set_node(udev.primary_render_node);
            }
        }
        let _ = notifier.successful::<AsciiWm>();
    }
}

impl FractionalScaleHandler for AsciiWm {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let scale = self
            .active_output()
            .map(|o| o.current_scale().fractional_scale())
            .unwrap_or(1.0);
        smithay::wayland::compositor::with_states(&surface, |data| {
            smithay::wayland::fractional_scale::with_fractional_scale(data, |fractional| {
                if fractional.preferred_scale().is_none() {
                    fractional.set_preferred_scale(scale);
                }
            });
        });
    }
}

const ACTIVATION_TOKEN_TTL: std::time::Duration = std::time::Duration::from_secs(10);
const MAX_ACTIVATION_TOKENS: usize = 256;

fn is_relaunch_token(data: &XdgActivationTokenData) -> bool {
    data.user_data
        .get::<crate::state::RelaunchMarker>()
        .is_some()
}

fn activation_token_expired(data: &XdgActivationTokenData) -> bool {
    !is_relaunch_token(data) && data.timestamp.elapsed() >= ACTIVATION_TOKEN_TTL
}

fn prune_activation_tokens(state: &mut XdgActivationState) {
    state.retain_tokens(|_, data| !activation_token_expired(data));
    let mut held: Vec<(XdgActivationToken, std::time::Instant)> = state
        .tokens()
        .filter(|(_, data)| !is_relaunch_token(data))
        .map(|(token, data)| (token.clone(), data.timestamp))
        .collect();
    if held.len() < MAX_ACTIVATION_TOKENS {
        return;
    }
    held.sort_unstable_by_key(|(_, minted)| *minted);
    for (token, _) in &held[..=held.len() - MAX_ACTIVATION_TOKENS] {
        state.remove_token(token);
    }
}

impl XdgActivationHandler for AsciiWm {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.xdg_activation_state
    }

    fn token_created(&mut self, _token: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        prune_activation_tokens(&mut self.xdg_activation_state);
        if data.serial.is_some() {
            let now = std::time::Instant::now();
            self.cursor.exec_cursor_show_at = Some(now + std::time::Duration::from_millis(150));
            self.cursor.exec_cursor_deadline = Some(now + std::time::Duration::from_secs(5));
        }
        true
    }

    fn request_activation(
        &mut self,
        token: XdgActivationToken,
        token_data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        let self_activation = token_data.surface.as_ref().is_some_and(|req_surface| {
            let req_client = self.display_handle.get_client(req_surface.id()).ok();
            let act_client = self.display_handle.get_client(surface.id()).ok();
            req_client.is_some() && req_client == act_client
        });

        if self_activation {
            self.cursor.exec_cursor_show_at = None;
            self.cursor.exec_cursor_deadline = None;
        }

        if let Some(sid) = token_data
            .user_data
            .get::<crate::state::RelaunchMarker>()
            .map(|m| m.0)
            && self.relaunch_target_live(sid)
        {
            let window = self.window_for_surface(&surface);
            let root = window
                .as_ref()
                .and_then(|w| w.wl_surface().map(|s| s.into_owned()))
                .unwrap_or_else(|| surface.clone());
            if let Some(pending) = self.map_pending.get_mut(&root) {
                pending.adoption = Some(sid);
                return;
            }
            if let Some(window) = window {
                self.resolve_placed_adopt(
                    &window,
                    &root,
                    sid,
                    crate::state::AdoptOrigin::Activation,
                );
                return;
            }
        }

        if activation_token_expired(&token_data) {
            self.xdg_activation_state.remove_token(&token);
            return;
        }

        if token_data.serial.is_none() {
            return;
        }
        let window = self.window_for_surface(&surface);
        if let Some(window) = window {
            if window.geometry().size.w == 0 || window.geometry().size.h == 0 {
                return;
            }
            if self_activation && self.window_already_active(&window) {
                return;
            }
            if self.cursor.exec_cursor_deadline.take().is_some() {
                self.cursor.exec_cursor_show_at = None;
                if self.cursor.cursor_status == CursorImageStatus::Named(CursorIcon::Wait) {
                    self.cursor.cursor_status = CursorImageStatus::default_named();
                    self.mark_all_dirty();
                }
            }
            self.activate_window_output_local(&window);
            self.xdg_activation_state.remove_token(&token);
        }
    }
}

impl PrimarySelectionHandler for AsciiWm {
    fn primary_selection_state(&mut self) -> &mut PrimarySelectionState {
        &mut self.primary_selection_state
    }
}

impl DataControlHandler for AsciiWm {
    fn data_control_state(&mut self) -> &mut DataControlState {
        &mut self.data_control_state
    }
}

impl ExtDataControlHandler for AsciiWm {
    fn data_control_state(&mut self) -> &mut ExtDataControlState {
        &mut self.ext_data_control_state
    }
}

impl PointerConstraintsHandler for AsciiWm {
    fn new_constraint(&mut self, surface: &WlSurface, pointer: &PointerHandle<Self>) {
        let already_focused = pointer.current_focus().is_some_and(|f| {
            if f.0 == *surface {
                return true;
            }
            let mut curr = f.0.clone();
            while let Some(parent) = smithay::wayland::compositor::get_parent(&curr) {
                if parent == *surface {
                    return true;
                }
                curr = parent;
            }
            false
        });
        if !already_focused || !self.cursor_over_surface(surface) {
            self.refresh_pointer_focus();
        }
        self.maybe_activate_pointer_constraint();
    }

    fn cursor_position_hint(
        &mut self,
        surface: &WlSurface,
        pointer: &PointerHandle<Self>,
        location: Point<f64, Logical>,
    ) {
        let is_active = crate::input::constraint::find_constraint(surface, pointer)
            .is_some_and(|(_, s)| s.active);
        if !is_active || !self.focus_within_constraint(surface) {
            return;
        }

        if let Some(origin) = crate::input::window_origin_for_surface(self, surface) {
            pointer.set_location(origin + location);
        }
    }
}

impl KeyboardShortcutsInhibitHandler for AsciiWm {
    fn keyboard_shortcuts_inhibit_state(
        &mut self,
    ) -> &mut smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState {
        &mut self.keyboard_shortcuts_inhibit_state
    }

    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        let allowed = inhibitor
            .wl_surface()
            .client()
            .as_ref()
            .map(crate::state::client_is_unrestricted)
            .unwrap_or(true);
        if allowed {
            inhibitor.activate();
        }
    }

    fn inhibitor_destroyed(&mut self, _inhibitor: KeyboardShortcutsInhibitor) {}
}

impl SecurityContextHandler for AsciiWm {
    fn context_created(&mut self, source: SecurityContextListenerSource, context: SecurityContext) {
        let result = self
            .loop_handle
            .insert_source(source, move |client, _, state| {
                tracing::debug!("inserting restricted client from security context: {context:?}");
                let data = std::sync::Arc::new(crate::state::ClientState {
                    compositor_state: Default::default(),
                    is_restricted: true,
                    is_x_bridge: false,
                });
                if let Err(err) = state.display_handle.insert_client(client, data) {
                    tracing::warn!("failed to insert restricted client: {err}");
                }
            });
        if let Err(err) = result {
            tracing::warn!("failed to register security context listener: {err}");
        }
    }
}

impl asciiwm::protocols::virtual_keyboard::VirtualKeyboardBindingHandler for AsciiWm {
    fn virtual_keyboard_bindings(
        &mut self,
    ) -> &mut asciiwm::protocols::virtual_keyboard::VirtualKeyboardBindings {
        &mut self.virtual_kb_bindings
    }

    fn virtual_key_binding(
        &mut self,
        modifiers: &keyboard::ModifiersState,
        sym: keyboard::Keysym,
    ) -> bool {
        if self.session_lock.is_locked() {
            return false;
        }
        if self.gated_suspended_focus().is_none() {
            let pass_keys = self
                .focused_window()
                .and_then(|w| self.live_rule_for(&w))
                .map(|r| r.pass_keys);
            if pass_keys.is_some_and(|pk| pk.allows_raw(modifiers, sym)) {
                return false;
            }
        }
        let Some(action) = self.config.lookup(modifiers, sym) else {
            return false;
        };
        let action = action.clone();
        self.execute_action(&action);
        true
    }
}

impl InputMethodHandler for AsciiWm {
    fn new_popup(&mut self, surface: PopupSurface) {
        if let Err(err) = self
            .popups
            .track_popup(smithay::desktop::PopupKind::from(surface))
        {
            tracing::warn!("Failed to track input-method popup: {err}");
        }
    }

    fn dismiss_popup(&mut self, surface: PopupSurface) {
        if let Some(parent) = surface.get_parent().map(|parent| parent.surface.clone()) {
            let _ = smithay::desktop::PopupManager::dismiss_popup(
                &parent,
                &smithay::desktop::PopupKind::from(surface),
            );
        }
    }

    fn popup_repositioned(&mut self, _surface: PopupSurface) {}

    fn parent_geometry(&self, parent: &WlSurface) -> smithay::utils::Rectangle<i32, Logical> {
        self.stage
            .windows()
            .find_map(|window| {
                (window.wl_surface().as_deref() == Some(parent)).then(|| window.geometry())
            })
            .unwrap_or_default()
    }
}

impl smithay::wayland::text_input::TextInputActivation for AsciiWm {}

impl IdleInhibitHandler for AsciiWm {
    fn inhibit(&mut self, surface: WlSurface) {
        self.idle_inhibiting_surfaces.insert(surface);
    }
    fn uninhibit(&mut self, surface: WlSurface) {
        self.idle_inhibiting_surfaces.remove(&surface);
    }
}

impl AsciiWm {
    pub fn refresh_idle_inhibit(&mut self) {
        use smithay::desktop::utils::surface_primary_scanout_output;
        use smithay::wayland::compositor::with_states;

        self.idle_inhibiting_surfaces.retain(|s| s.is_alive());

        let is_inhibited = self.idle_inhibiting_surfaces.iter().any(|surface| {
            with_states(surface, |states| {
                surface_primary_scanout_output(surface, states).is_some()
            })
        });
        self.idle_notifier_state.set_is_inhibited(is_inhibited);
    }
}

use smithay::wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState};

impl IdleNotifierHandler for AsciiWm {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle_notifier_state
    }
}

use smithay::wayland::xdg_foreign::{XdgForeignHandler, XdgForeignState};

impl XdgForeignHandler for AsciiWm {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.xdg_foreign_state
    }
}

use smithay::wayland::shell::xdg::dialog::XdgDialogHandler;

impl XdgDialogHandler for AsciiWm {
    fn dialog_hint_changed(
        &mut self,
        toplevel: ToplevelSurface,
        hint: smithay::wayland::shell::xdg::dialog::ToplevelDialogHint,
    ) {
        if hint != smithay::wayland::shell::xdg::dialog::ToplevelDialogHint::Modal {
            return;
        }
        let Some(parent_surface) = toplevel.parent() else {
            return;
        };
        let (Some(parent), Some(parent_client)) = (
            self.window_for_surface(&parent_surface),
            parent_surface.client(),
        ) else {
            return;
        };
        let keyboard_on_parent_app = self
            .seat
            .get_keyboard()
            .unwrap()
            .current_focus()
            .is_some_and(|focus| focus.0.client().as_ref() == Some(&parent_client));
        let intent_on_parent = self
            .window_focus_surface()
            .is_some_and(|t| focus_belongs_to_toplevel(&t.0, &parent_surface));
        if !keyboard_on_parent_app || !intent_on_parent {
            return;
        }
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        self.raise_and_focus(&parent, serial);
    }
}

use smithay::wayland::shell::xdg::ToplevelSurface;
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;

use asciiwm::window_ext::{decoration_mode_to_kde, decoration_mode_to_wire};

impl XdgDecorationHandler for AsciiWm {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        let mode = decoration_mode_to_wire(&self.config.decorations.default_mode);
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(mode);
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_configure();
        }
    }

    fn request_mode(
        &mut self,
        toplevel: ToplevelSurface,
        mode: smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode,
    ) {
        use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;

        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(mode);
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_configure();
        }

        let wl_surface = toplevel.wl_surface().clone();
        let applied = asciiwm::config::applied_rule(&wl_surface);
        let rule_explicit = applied
            .as_ref()
            .and_then(|a| a.decoration.as_ref())
            .cloned();
        let create_titlebar = match rule_explicit {
            Some(asciiwm::config::DecorationMode::Server) => true,
            Some(_) => false,
            None => matches!(
                (&mode, &self.config.decorations.default_mode),
                (Mode::ServerSide, asciiwm::config::DecorationMode::Client)
                    | (_, asciiwm::config::DecorationMode::Server)
            ),
        };

        if create_titlebar {
            self.pending_ssd.insert(wl_surface.id());
            let window = self.window_for_surface(&wl_surface);
            if let Some(window) = window {
                let geo = window.geometry();
                if geo.size.w > 0
                    && !self
                        .decorations
                        .contains_key(&DecorationKey::Surface(wl_surface.id()))
                {
                    let deco = crate::decorations::WindowDecoration::new(
                        geo.size.w,
                        true,
                        &self.config.decorations,
                    );
                    self.decorations
                        .insert(DecorationKey::Surface(wl_surface.id()), deco);
                }
            }
        } else if mode == Mode::ClientSide {
            self.pending_ssd.remove(&wl_surface.id());
            self.decorations
                .remove(&DecorationKey::Surface(wl_surface.id()));
            self.render
                .shadow_cache
                .remove(&DecorationKey::Surface(wl_surface.id()));
            self.render
                .border_cache
                .remove(&DecorationKey::Surface(wl_surface.id()));
        }
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        let mode = decoration_mode_to_wire(&self.config.decorations.default_mode);
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(mode);
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_configure();
        }
    }

    fn decoration_destroyed(&mut self, _toplevel: ToplevelSurface) {}
}

use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::OrgKdeKwinServerDecoration;
use smithay::wayland::shell::kde::decoration::{KdeDecorationHandler, KdeDecorationState};

impl KdeDecorationHandler for AsciiWm {
    fn kde_decoration_state(&self) -> &KdeDecorationState {
        &self.kde_decoration_state
    }

    fn new_decoration(&mut self, _surface: &WlSurface, decoration: &OrgKdeKwinServerDecoration) {
        let mode = decoration_mode_to_kde(&self.config.decorations.default_mode);
        decoration.mode(mode);
    }
}

use asciiwm::protocols::foreign_toplevel::{ForeignToplevelHandler, ForeignToplevelManagerState};

impl ForeignToplevelHandler for AsciiWm {
    fn foreign_toplevel_manager_state(&mut self) -> &mut ForeignToplevelManagerState {
        &mut self.foreign_toplevel_state
    }

    fn foreign_toplevel_outputs(&self) -> Vec<smithay::output::Output> {
        self.space
            .outputs()
            .filter(|o| self.output_is_live(o))
            .cloned()
            .collect()
    }

    fn activate(&mut self, wl_surface: WlSurface) {
        let window = self.window_for_surface(&wl_surface);
        if let Some(window) = window {
            self.touch_young_window(&window);
            self.activate_window_output_local(&window);
        }
    }

    fn close(&mut self, wl_surface: WlSurface) {
        let window = self.window_for_surface(&wl_surface);
        if let Some(window) = window {
            self.touch_young_window(&window);
            self.mark_real_close(&window);
            window.send_close();
        }
    }

    fn set_fullscreen(&mut self, wl_surface: WlSurface, wl_output: Option<WlOutput>) {
        let client_output = wl_output.and_then(|wo| smithay::output::Output::from_resource(&wo));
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

    fn unset_fullscreen(&mut self, wl_surface: WlSurface) {
        self.pending_fullscreen.remove(&wl_surface);
        if let Some(output) = self.find_fullscreen_output_for_surface(&wl_surface) {
            self.exit_fullscreen_on(&output);
        }
    }

    fn set_maximized(&mut self, wl_surface: WlSurface) {
        if self.queues_geometry_request(&wl_surface) {
            self.pending_fit.insert(wl_surface);
            return;
        }
        let window = self.window_for_surface(&wl_surface);
        if let Some(window) = window {
            self.decoration_fit(&window);
        }
    }

    fn unset_maximized(&mut self, wl_surface: WlSurface) {
        self.pending_fit.remove(&wl_surface);
        let window = self.window_for_surface(&wl_surface);
        if let Some(window) = window {
            self.decoration_unfit(&window);
        }
    }
}

asciiwm::delegate_foreign_toplevel!(AsciiWm);

use asciiwm::protocols::ext_workspace::{ExtWorkspaceHandler, ExtWorkspaceManagerState};

impl ExtWorkspaceHandler for AsciiWm {
    fn ext_workspace_state(&mut self) -> &mut ExtWorkspaceManagerState {
        &mut self.ext_workspace_state
    }

    fn ext_workspace_outputs(&self) -> Vec<smithay::output::Output> {
        self.space
            .outputs()
            .filter(|o| !self.disconnected_outputs.contains(&o.name()))
            .cloned()
            .collect()
    }

    fn workspace_activate(&mut self, name: String) {
        self.execute_action(&asciiwm::config::Action::GoToBookmark(name));
    }

    fn workspace_create(&mut self, name: String) {
        if name.is_empty() {
            tracing::info!("ext-workspace create_workspace: ignoring empty name");
            return;
        }
        self.execute_action(&asciiwm::config::Action::SetBookmark(name));
        self.mark_all_dirty();
    }

    fn workspace_remove(&mut self, name: String) {
        if self.bookmarks.remove(&name).is_some() {
            self.session_store_mark_dirty();
            self.mark_all_dirty();
        }
    }
}

asciiwm::delegate_ext_workspace!(AsciiWm);

impl smithay::wayland::foreign_toplevel_list::ForeignToplevelListHandler for AsciiWm {
    fn foreign_toplevel_list_state(
        &mut self,
    ) -> &mut smithay::wayland::foreign_toplevel_list::ForeignToplevelListState {
        &mut self.foreign_toplevel_list_state
    }
}

use asciiwm::protocols::screencopy::{Screencopy, ScreencopyHandler, ScreencopyManagerState};

impl ScreencopyHandler for AsciiWm {
    fn frame(&mut self, screencopy: Screencopy) {
        if !self.output_is_live(screencopy.output()) {
            return;
        }
        if !screencopy.with_damage() {
            self.redraws_needed.insert(screencopy.output().clone());
        }
        self.pending_screencopies.push(screencopy);
    }

    fn screencopy_state(&mut self) -> &mut ScreencopyManagerState {
        &mut self.screencopy_state
    }

    fn dmabuf_capture_allowed(&self, output: &smithay::output::Output) -> bool {
        let Some(crate::backend::Backend::Udev(udev)) = self.backend.as_ref() else {
            return true;
        };
        let primary = udev.primary_render_node;
        self.udev_devices
            .values()
            .any(|device| device.render_node_of_output(output) == Some(primary))
    }
}

asciiwm::delegate_screencopy!(AsciiWm);

use asciiwm::protocols::output_power::{OutputPowerHandler, OutputPowerState};

impl OutputPowerHandler for AsciiWm {
    fn output_power_state(&mut self) -> &mut OutputPowerState {
        &mut self.output_power_state
    }

    fn get_dpms(&mut self, output: &smithay::output::Output) -> Option<bool> {
        self.session.as_ref()?;
        self.output_is_live(output)
            .then(|| !self.dpms_off_outputs.contains(output))
    }

    fn set_dpms(&mut self, output: &smithay::output::Output, on: bool) {
        if self.session.is_none() || !self.output_is_live(output) {
            return;
        }
        let already = !self.dpms_off_outputs.contains(output);
        if already == on
            && self
                .pending_dpms
                .get(output)
                .is_none_or(|&queued| queued == on)
        {
            return;
        }
        if on {
            self.dpms_off_outputs.remove(output);
        } else {
            self.dpms_off_outputs.insert(output.clone());
            self.keep_lock_frames_while_pending();
        }
        self.pending_dpms.insert(output.clone(), on);
    }
}

asciiwm::delegate_output_power!(AsciiWm);

use smithay::wayland::foreign_toplevel_list::ForeignToplevelHandle;
use smithay::wayland::image_capture_source::{
    ImageCaptureSource, ImageCaptureSourceHandler, OutputCaptureSourceHandler,
    OutputCaptureSourceState, ToplevelCaptureSourceHandler, ToplevelCaptureSourceState,
};

impl ImageCaptureSourceHandler for AsciiWm {
    fn source_destroyed(&mut self, _source: ImageCaptureSource) {}
}

impl OutputCaptureSourceHandler for AsciiWm {
    fn output_capture_source_state(&mut self) -> &mut OutputCaptureSourceState {
        &mut self.output_capture_source_state
    }

    fn output_source_created(
        &mut self,
        source: ImageCaptureSource,
        output: &smithay::output::Output,
    ) {
        source.user_data().insert_if_missing(|| {
            asciiwm::protocols::image_capture_source::SourceKind::Output(output.clone())
        });
    }
}

impl ToplevelCaptureSourceHandler for AsciiWm {
    fn toplevel_capture_source_state(&mut self) -> &mut ToplevelCaptureSourceState {
        &mut self.toplevel_capture_source_state
    }

    fn toplevel_source_created(
        &mut self,
        source: ImageCaptureSource,
        toplevel: ForeignToplevelHandle,
    ) {
        let kind = match asciiwm::protocols::foreign_toplevel::surface_for_ext_handle(&toplevel) {
            Some(surface) => {
                let initial_size = self
                    .stage
                    .windows()
                    .find(|w| w.wl_surface().as_deref() == Some(&surface))
                    .map(|w| {
                        let geo = w.geometry().size;
                        smithay::utils::Size::from((geo.w.max(1), geo.h.max(1)))
                    })
                    .unwrap_or_else(|| (1, 1).into());
                asciiwm::protocols::image_capture_source::SourceKind::Toplevel {
                    surface,
                    initial_size,
                }
            }
            None => asciiwm::protocols::image_capture_source::SourceKind::Destroyed,
        };
        source.user_data().insert_if_missing(|| kind);
    }
}

use asciiwm::protocols::image_copy_capture::{
    ImageCopyCaptureHandler, ImageCopyCaptureState, PendingCapture,
};

impl ImageCopyCaptureHandler for AsciiWm {
    fn image_copy_capture_state(&mut self) -> &mut ImageCopyCaptureState {
        &mut self.image_copy_capture_state
    }

    fn capture_frame(&mut self, capture: PendingCapture) {
        wake_capture_output(self, &capture.kind);
        self.pending_captures.push(capture);
    }

    fn wake_capture(&mut self, kind: &asciiwm::protocols::image_copy_capture::PendingCaptureKind) {
        wake_capture_output(self, kind);
    }

    fn output_capturable(&self, output: &smithay::output::Output) -> bool {
        self.output_is_live(output)
    }

    fn dmabuf_constraints(&self) -> Option<(u64, smithay::backend::allocator::format::FormatSet)> {
        Some((self.render_device?, self.render_dmabuf_formats.clone()?))
    }
}

fn wake_capture_output(
    data: &mut AsciiWm,
    kind: &asciiwm::protocols::image_copy_capture::PendingCaptureKind,
) {
    use asciiwm::protocols::image_copy_capture::PendingCaptureKind;
    match kind {
        PendingCaptureKind::Output(output) => {
            data.redraws_needed.insert(output.clone());
        }
        PendingCaptureKind::Toplevel(surface) => {
            let output = data
                .window_for_surface(surface)
                .and_then(|window| data.output_for_window(&window))
                .or_else(|| data.active_output());
            match output {
                Some(output) => {
                    data.redraws_needed.insert(output);
                }
                None => data.mark_all_dirty(),
            }
        }
    }
}

asciiwm::delegate_image_copy_capture!(AsciiWm);

use asciiwm::protocols::output_management::{
    OutputManagementHandler, OutputManagementState, RequestedHeadConfig,
};

impl OutputManagementHandler for AsciiWm {
    fn output_management_state(&mut self) -> &mut OutputManagementState {
        &mut self.output_management_state
    }

    fn apply_output_config(&mut self, configs: Vec<RequestedHeadConfig>) -> bool {
        let is_udev = match self.backend {
            Some(crate::backend::Backend::Udev(_)) => true,
            #[cfg(test)]
            Some(crate::backend::Backend::Headless(_)) => true,
            _ => false,
        };

        struct Staged {
            output: smithay::output::Output,
            output_name: String,
            enabled: bool,
            mode_intent: Option<crate::state::ModeIntent>,
            new_transform: Option<smithay::utils::Transform>,
            new_scale: Option<smithay::output::Scale>,
            new_position: Option<smithay::utils::Point<i32, smithay::utils::Logical>>,
            tested_mode: Option<smithay::output::Mode>,
        }
        let mut staged: Vec<Staged> = Vec::with_capacity(configs.len());

        for cfg in &configs {
            let output = self
                .space
                .outputs()
                .find(|o| o.name() == cfg.output_name)
                .cloned()
                .or_else(|| self.disabled_outputs.get(&cfg.output_name).cloned());

            let Some(output) = output else {
                tracing::warn!("apply_output_config: unknown output '{}'", cfg.output_name);
                return false;
            };

            if cfg.enabled && !is_udev && (cfg.mode_index.is_some() || cfg.custom_mode.is_some()) {
                tracing::warn!(
                    "Mode change for '{}' ignored: not supported on winit backend",
                    cfg.output_name
                );
                return false;
            }

            let mut mode_intent: Option<crate::state::ModeIntent> = None;
            if cfg.enabled {
                if let Some(idx) = cfg.mode_index {
                    let modes_len = self
                        .output_management_state
                        .current_state_for(&cfg.output_name)
                        .map(|s| s.modes.len())
                        .unwrap_or(0);
                    if idx >= modes_len {
                        tracing::warn!(
                            "Mode index {idx} out of range for '{}' ({modes_len} modes known)",
                            cfg.output_name
                        );
                        return false;
                    }
                    mode_intent = Some(crate::state::ModeIntent::EdidIndex(idx));
                }
                if let Some((w, h, refresh_mhz)) = cfg.custom_mode {
                    let ok = (320..=16384).contains(&w)
                        && (200..=16384).contains(&h)
                        && (1000..=500_000).contains(&refresh_mhz);
                    if !ok {
                        tracing::warn!(
                            "Custom mode {w}x{h}@{refresh_mhz}mHz for '{}' out of bounds",
                            cfg.output_name
                        );
                        return false;
                    }
                    mode_intent = Some(crate::state::ModeIntent::Custom { w, h, refresh_mhz });
                }
            }

            let new_transform = cfg.transform;
            let sent_scale = (output.current_scale().fractional_scale() * 256.0).trunc() / 256.0;
            let new_scale = cfg
                .scale
                .filter(|&scale| scale != sent_scale)
                .map(smithay::output::Scale::Fractional);
            let new_position = cfg.position.map(|(x, y)| (x, y).into());

            staged.push(Staged {
                output,
                output_name: cfg.output_name.clone(),
                enabled: cfg.enabled,
                mode_intent,
                new_transform,
                new_scale,
                new_position,
                tested_mode: None,
            });
        }

        staged.sort_by(|a, b| (!a.enabled, &a.output_name).cmp(&(!b.enabled, &b.output_name)));

        let mut tested = Vec::new();
        for s in &mut staged {
            if !s.enabled || !self.disabled_outputs.contains_key(&s.output_name) {
                continue;
            }
            let Some(device) = self
                .udev_devices
                .values()
                .find(|device| device.crtc_for_output(&s.output).is_some())
                .cloned()
            else {
                continue;
            };
            let asked = s.mode_intent.take();
            let waiting = self.pending_mode_changes.remove(&s.output_name);
            match device.test_mode(&s.output, asked.as_ref().or(waiting.as_ref())) {
                Ok((previous, mode)) => {
                    s.tested_mode = Some(mode);
                    tested.push((device, s.output.clone(), previous, waiting));
                }
                Err(e) => {
                    tracing::warn!(
                        "apply_output_config: '{}' cannot come on: {e}",
                        s.output_name
                    );
                    if asked.is_some()
                        && let Some(waiting) = waiting
                    {
                        self.pending_mode_changes
                            .insert(s.output_name.clone(), waiting);
                    }
                    for (device, output, previous, waiting) in tested {
                        device.restore_mode(&output, previous);
                        if let Some(waiting) = waiting {
                            self.pending_mode_changes.insert(output.name(), waiting);
                        }
                    }
                    return false;
                }
            }
        }

        let mut failed = false;
        for s in staged {
            let was_disabled = self.disabled_outputs.contains_key(&s.output_name);
            let was_enabled = self.space.outputs().any(|o| o.name() == s.output_name);

            if !s.enabled {
                if was_enabled
                    && !was_disabled
                    && let Err(e) = self.disable_output(&s.output)
                {
                    tracing::error!(
                        "apply_output_config: disabling output '{}' failed: {e:?}; earlier heads \
                         in this config were applied and output-management clients are being \
                         re-notified with the actual state (the Apply reply is failed())",
                        s.output_name
                    );
                    failed = true;
                    break;
                }
                continue;
            }

            let output = if was_disabled {
                self.enable_output(&s.output, s.tested_mode)
            } else {
                s.output
            };
            if let Some(intent) = s.mode_intent {
                self.pending_mode_changes
                    .insert(s.output_name.clone(), intent);
            }

            if let Some(pos) = s.new_position {
                let mut os = crate::state::output_state(&output);
                os.layout_position = pos;
            }

            let new_transform = s.new_transform.or_else(|| Some(output.current_transform()));
            output.change_current_state(
                output.current_mode(),
                new_transform,
                s.new_scale,
                s.new_position,
            );

            self.output_geometry_changed(&output);
        }
        self.mark_all_dirty();
        self.output_config_dirty = true;
        !failed
    }
}

asciiwm::delegate_output_management!(AsciiWm);

use crate::state::SessionLock;
use smithay::wayland::session_lock::{
    LockSurface, LockSurfaceAttributes, LockSurfaceData, SessionLockHandler,
    SessionLockManagerState, SessionLocker,
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) struct LockRoleMarker {
    pub configured: AtomicBool,
    pub orphaned: AtomicBool,
}

impl LockRoleMarker {
    pub(crate) fn role_destroyed(&self, attributes: &LockSurfaceAttributes) -> bool {
        self.orphaned.load(Ordering::Relaxed)
            || (attributes.pending_configures.is_empty() && attributes.last_acked.is_none())
    }
}

pub(crate) fn send_lock_preferred_scale(surface: &LockSurface, output: &smithay::output::Output) {
    let scale = output.current_scale().fractional_scale();
    smithay::desktop::utils::with_surfaces_surface_tree(surface.wl_surface(), |_, states| {
        smithay::wayland::fractional_scale::with_fractional_scale(states, |fractional| {
            fractional.set_preferred_scale(scale);
        });
    });
}

impl SessionLockHandler for AsciiWm {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_manager_state
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        match self.session_lock.incumbent() {
            Some(lock) if lock.is_alive() => {
                tracing::info!("Refusing session lock: the session is already locked");
                return;
            }
            Some(_) => {
                tracing::info!("Replacing a session lock whose client died");
                self.cancel_pending_deadline();
                self.cancel_lock_confirm_timer();
                self.lock_surfaces.clear();
                let pointer = self.seat.get_pointer().unwrap();
                pointer.unset_grab(
                    self,
                    smithay::utils::SERIAL_COUNTER.next_serial(),
                    InputTime::from_millis(0),
                );
                self.seat.get_keyboard().unwrap().unset_grab(self);
                self.clear_seat_focus();
                let token = self.arm_pending_deadline();
                self.session_lock = SessionLock::Pending {
                    locker: confirmation,
                    ready_outputs: HashSet::new(),
                    keep_lock_frames: true,
                    deadline_token: token,
                };
                self.mark_all_dirty();
                return;
            }
            None => {}
        }
        tracing::info!("Session lock requested");
        let token = self.arm_pending_deadline();
        let any_output_dark = !self.dpms_off_outputs.is_empty();
        self.session_lock = SessionLock::Pending {
            locker: confirmation,
            ready_outputs: HashSet::new(),
            keep_lock_frames: token.is_none() || any_output_dark,
            deadline_token: token,
        };

        self.gesture_state = None;
        self.held_action = None;
        self.cursor.grab_cursor = false;
        self.cursor.decoration_cursor = false;
        self.cancel_touch_sequence();
        self.cancel_pending_center();
        self.stage.cancel_cycle();
        self.suppressed_keys.clear();
        self.tap.reset();
        if let Some(pending) = self.pending_middle_click.take() {
            self.loop_handle.remove(pending.timer_token);
        }
        if let Some(held) = self.held_back_press.take()
            && self.held_buttons.contains(&held.button)
        {
            self.unsent_buttons.insert(held.button);
        }
        self.tear_down_popup_grab();
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        let pointer = self.seat.get_pointer().unwrap();
        pointer.unset_grab(self, serial, InputTime::from_millis(0));
        self.seat.get_keyboard().unwrap().unset_grab(self);

        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            self.cancel_animations_on(&output);
            self.clear_edge_pan(&output);
            crate::state::output_state(&output).panning = false;
        }

        let screen_pos = asciiwm::canvas::canvas_to_screen(
            asciiwm::canvas::CanvasPos(pointer.current_location()),
            self.camera(),
            self.zoom(),
        )
        .0;
        pointer.set_location(screen_pos);

        self.cursor.exec_cursor_show_at = None;
        self.cursor.exec_cursor_deadline = None;
        self.cursor.hidden_by_touch = false;
        self.cursor.cursor_status = smithay::input::pointer::CursorImageStatus::default_named();
        self.clear_seat_focus();
        self.mark_all_dirty();
    }

    fn unlock(&mut self) {
        if !self.session_lock.is_locked() {
            return;
        }
        tracing::info!("Session unlocked");
        self.cancel_pending_deadline();
        self.cancel_lock_confirm_timer();
        let pointer = self.seat.get_pointer().unwrap();
        let canvas_pos = asciiwm::canvas::screen_to_canvas(
            asciiwm::canvas::ScreenPos(pointer.current_location()),
            self.camera(),
            self.zoom(),
        )
        .0;
        pointer.set_location(canvas_pos);
        self.session_lock = SessionLock::Unlocked;
        self.lock_surfaces.clear();
        self.touch_state.lock_slots.clear();
        self.update_keyboard_focus(smithay::utils::SERIAL_COUNTER.next_serial());
        self.idle_notifier_state.notify_activity(&self.seat);
        self.wake_dpms_off_outputs();
        self.mark_all_dirty();
    }

    fn new_surface(&mut self, surface: LockSurface, wl_output: WlOutput) {
        smithay::wayland::compositor::with_states(surface.wl_surface(), |states| {
            states
                .data_map
                .insert_if_missing_threadsafe(|| LockRoleMarker {
                    configured: AtomicBool::new(false),
                    orphaned: AtomicBool::new(false),
                });
            let marker = states.data_map.get::<LockRoleMarker>().unwrap();
            marker.configured.store(false, Ordering::Relaxed);
            marker.orphaned.store(false, Ordering::Relaxed);
            if let Some(attributes) = states.data_map.get::<LockSurfaceData>() {
                attributes.lock().unwrap().last_acked = None;
            }
        });

        if self.session_lock.incumbent() != Some(surface.ext_session_lock()) {
            tracing::warn!("Ignoring lock surface from a client that does not hold the lock");
            return;
        }

        let Some(output) = smithay::output::Output::from_resource(&wl_output)
            .filter(|output| self.output_is_live(output))
        else {
            return;
        };

        let output_size = crate::state::output_logical_size(&output);

        send_lock_preferred_scale(&surface, &output);
        surface.with_pending_state(|state| {
            state.size = Some((output_size.w as u32, output_size.h as u32).into());
        });
        surface.send_configure();
        smithay::wayland::compositor::with_states(surface.wl_surface(), |states| {
            states
                .data_map
                .get::<LockRoleMarker>()
                .unwrap()
                .configured
                .store(true, Ordering::Relaxed);
        });
        self.lock_surfaces.insert(output, surface);
    }
}

use asciiwm::protocols::gamma_control::{GammaControlHandler, GammaControlManagerState};

impl GammaControlHandler for AsciiWm {
    fn gamma_control_manager_state(&mut self) -> &mut GammaControlManagerState {
        &mut self.gamma_control_manager_state
    }

    fn get_gamma_size(&mut self, output: &smithay::output::Output) -> Option<u32> {
        if !self.output_is_live(output) {
            return None;
        }
        self.udev_devices
            .values()
            .find_map(|d| d.get_gamma_size(output))
    }

    fn set_gamma(
        &mut self,
        output: &smithay::output::Output,
        ramp: Option<Vec<u16>>,
    ) -> Option<()> {
        self.udev_devices
            .values()
            .find_map(|d| d.set_gamma(output, ramp.clone()))
    }
}

asciiwm::delegate_gamma_control!(AsciiWm);
