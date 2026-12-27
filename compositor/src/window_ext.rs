use smithay::desktop::Window;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Size};
use smithay::wayland::shell::xdg::ToplevelSurface;

pub fn set_tiled_states(toplevel: &ToplevelSurface) {
    use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
    toplevel.with_pending_state(|state| {
        state.states.set(xdg_toplevel::State::TiledLeft);
        state.states.set(xdg_toplevel::State::TiledRight);
        state.states.set(xdg_toplevel::State::TiledTop);
        state.states.set(xdg_toplevel::State::TiledBottom);
    });
}

pub fn unset_tiled_states(toplevel: &ToplevelSurface) {
    use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
    toplevel.with_pending_state(|state| {
        state.states.unset(xdg_toplevel::State::TiledLeft);
        state.states.unset(xdg_toplevel::State::TiledRight);
        state.states.unset(xdg_toplevel::State::TiledTop);
        state.states.unset(xdg_toplevel::State::TiledBottom);
    });
}

pub fn decoration_mode_to_wire(
    mode: &crate::config::DecorationMode,
) -> smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode{
    use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
    match mode {
        crate::config::DecorationMode::Client => Mode::ClientSide,
        _ => Mode::ServerSide,
    }
}

pub fn decoration_mode_to_kde_manager(
    mode: &crate::config::DecorationMode,
) -> smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::Mode{
    use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::Mode;
    match mode {
        crate::config::DecorationMode::Client => Mode::Client,
        _ => Mode::Server,
    }
}

pub fn decoration_mode_to_kde(
    mode: &crate::config::DecorationMode,
) -> smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::Mode{
    use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::Mode;
    match mode {
        crate::config::DecorationMode::Client => Mode::Client,
        _ => Mode::Server,
    }
}

pub trait WindowExt {
    fn send_close(&self);
    fn app_id_or_class(&self) -> Option<String>;
    fn window_title(&self) -> Option<String>;
    fn wants_ssd(&self) -> bool;
    fn enter_fullscreen_configure(&self, size: Size<i32, Logical>);
    fn exit_fullscreen_configure(&self, saved_size: Size<i32, Logical>);
    fn enter_fit_configure(&self, size: Size<i32, Logical>);
    fn exit_fit_configure(&self, saved_size: Size<i32, Logical>);
    fn parent_surface(&self) -> Option<WlSurface>;
    fn is_modal(&self) -> bool;
    fn is_widget(&self) -> bool;
    fn widget_is_immovable(&self) -> bool {
        self.is_widget()
    }
    fn is_suspended(&self) -> bool {
        false
    }
}

impl WindowExt for Window {
    fn send_close(&self) {
        if let Some(toplevel) = self.toplevel() {
            toplevel.send_close();
        }
    }

    fn app_id_or_class(&self) -> Option<String> {
        let toplevel = self.toplevel()?;
        smithay::wayland::compositor::with_states(toplevel.wl_surface(), |states| {
            states
                .data_map
                .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok())
                .and_then(|guard| guard.app_id.clone())
        })
    }

    fn window_title(&self) -> Option<String> {
        let toplevel = self.toplevel()?;
        smithay::wayland::compositor::with_states(toplevel.wl_surface(), |states| {
            states
                .data_map
                .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok())
                .and_then(|guard| guard.title.clone())
        })
    }

    fn wants_ssd(&self) -> bool {
        false
    }

    fn enter_fullscreen_configure(&self, size: Size<i32, Logical>) {
        let Some(toplevel) = self.toplevel() else {
            return;
        };
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
        toplevel.with_pending_state(|state| {
            state.states.set(xdg_toplevel::State::Fullscreen);
            state.size = Some(size);
        });
        toplevel.send_configure();
    }

    fn exit_fullscreen_configure(&self, saved_size: Size<i32, Logical>) {
        let Some(toplevel) = self.toplevel() else {
            return;
        };
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
        toplevel.with_pending_state(|state| {
            state.states.unset(xdg_toplevel::State::Fullscreen);
            state.size = Some(saved_size);
        });
        toplevel.send_configure();
    }

    fn enter_fit_configure(&self, size: Size<i32, Logical>) {
        let Some(toplevel) = self.toplevel() else {
            return;
        };
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
        toplevel.with_pending_state(|state| {
            state.states.set(xdg_toplevel::State::Maximized);
            state.size = Some(size);
        });
        toplevel.send_configure();
    }

    fn exit_fit_configure(&self, saved_size: Size<i32, Logical>) {
        let Some(toplevel) = self.toplevel() else {
            return;
        };
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
        toplevel.with_pending_state(|state| {
            state.states.unset(xdg_toplevel::State::Maximized);
            state.size = Some(saved_size);
        });
        toplevel.send_configure();
    }

    fn parent_surface(&self) -> Option<WlSurface> {
        let toplevel = self.toplevel()?;
        smithay::wayland::compositor::with_states(toplevel.wl_surface(), |states| {
            states
                .data_map
                .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok())
                .and_then(|guard| guard.parent.clone())
        })
    }

    fn is_modal(&self) -> bool {
        let Some(toplevel) = self.toplevel() else {
            return false;
        };
        smithay::wayland::compositor::with_states(toplevel.wl_surface(), |states| {
            states
                .data_map
                .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok())
                .is_some_and(|guard| {
                    guard.dialog_hint
                        == smithay::wayland::shell::xdg::dialog::ToplevelDialogHint::Modal
                })
        })
    }

    fn is_widget(&self) -> bool {
        use smithay::wayland::seat::WaylandFocus;
        self.wl_surface()
            .as_deref()
            .and_then(crate::config::applied_rule)
            .is_some_and(|r| r.is_widget())
    }

    fn widget_is_immovable(&self) -> bool {
        use smithay::wayland::seat::WaylandFocus;
        self.wl_surface()
            .as_deref()
            .and_then(crate::config::applied_rule)
            .is_some_and(|r| r.widget_is_immovable())
    }
}
