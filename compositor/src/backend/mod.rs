pub mod cvt;
pub mod gamma;
pub mod gpu_select;
pub mod udev;
pub mod winit;

use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::winit::WinitGraphicsBackend;

use crate::backend::udev::UdevRenderer;
use crate::render::AsGlesRenderer;

pub enum Backend {
    Winit(Box<WinitGraphicsBackend<GlesRenderer>>),
    Udev(Box<UdevRenderer>),
    #[cfg(test)]
    Headless(Box<GlesRenderer>),
}

impl Backend {
    pub fn with_renderer<T>(&mut self, f: impl FnOnce(&mut GlesRenderer) -> T) -> Option<T> {
        match self {
            Backend::Winit(backend) => Some(f(backend.renderer())),
            #[cfg(test)]
            Backend::Headless(renderer) => Some(f(renderer)),
            Backend::Udev(udev) => {
                match udev.gpu_manager.single_renderer(&udev.primary_render_node) {
                    Ok(mut renderer) => Some(f(renderer.as_gles_renderer())),
                    Err(err) => {
                        tracing::warn!("primary GPU renderer unavailable: {err:?}");
                        None
                    }
                }
            }
        }
    }

    #[cfg(test)]
    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Backend::Headless(renderer) => renderer,
            Backend::Winit(backend) => backend.renderer(),
            Backend::Udev(_) => panic!("the udev backend has no bare renderer"),
        }
    }
}
