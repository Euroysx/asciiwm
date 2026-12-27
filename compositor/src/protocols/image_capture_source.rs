use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Physical, Size};

#[derive(Debug, Clone)]
pub enum SourceKind {
    Output(Output),
    Toplevel {
        surface: WlSurface,
        initial_size: Size<i32, Physical>,
    },
    Destroyed,
}
