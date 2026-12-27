use smithay::backend::egl::native::EGLSurfacelessDisplay;
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::renderer::gles::GlesRenderer;

use super::fixture::Fixture;
use crate::backend::Backend;

static GL_SCENARIOS: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn lock() -> std::sync::MutexGuard<'static, ()> {
    GL_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner())
}

fn egl_present() -> bool {
    unsafe {
        let lib = libc::dlopen(c"libEGL.so.1".as_ptr(), libc::RTLD_LAZY);
        if lib.is_null() {
            return false;
        }
        libc::dlclose(lib);
        true
    }
}

pub fn surfaceless_renderer(test: &str) -> Option<GlesRenderer> {
    if !egl_present() {
        eprintln!("skipping {test}: libEGL.so.1 is not installed");
        return None;
    }
    let display = match unsafe { EGLDisplay::new(EGLSurfacelessDisplay) } {
        Ok(display) => display,
        Err(e) => {
            eprintln!("skipping {test}: no surfaceless EGL display: {e}");
            return None;
        }
    };
    let context = match EGLContext::new(&display) {
        Ok(context) => context,
        Err(e) => {
            eprintln!("skipping {test}: no EGL context: {e}");
            return None;
        }
    };
    match unsafe { GlesRenderer::new(context) } {
        Ok(renderer) => Some(renderer),
        Err(e) => {
            eprintln!("skipping {test}: no GLES renderer: {e}");
            None
        }
    }
}

pub fn install(f: &mut Fixture, mut renderer: GlesRenderer) {
    let shadow = crate::render::compile_shadow_shader(&mut renderer);
    let border = crate::render::compile_border_shader(&mut renderer);
    let fill = crate::render::compile_fill_shader(&mut renderer);
    let corner_clip = crate::render::compile_corner_clip_shader(&mut renderer);
    let ascii_clip = crate::render::compile_ascii_clip_shader(&mut renderer);
    assert!(shadow.is_some(), "the shadow shader compiled");
    assert!(border.is_some(), "the border shader compiled");
    assert!(fill.is_some(), "the fill shader compiled");
    assert!(corner_clip.is_some(), "the corner-clip shader compiled");
    assert!(ascii_clip.is_some(), "the ASCII app shader compiled");

    let state = f.state();
    if let Some(limit) = crate::render::max_texture_size(&mut renderer) {
        state.set_texture_limit(limit);
    }
    state.render.shadow_shader = shadow;
    state.render.border_shader = border;
    state.render.fill_shader = fill;
    state.render.corner_clip_shader = corner_clip;
    state.render.ascii_clip_shader = ascii_clip;
    state.backend = Some(Backend::Headless(Box::new(renderer)));
}

pub fn uninstall(f: &mut Fixture) {
    let state = f.state();
    state.render.shadow_shader = None;
    state.render.border_shader = None;
    state.render.fill_shader = None;
    state.render.corner_clip_shader = None;
    state.render.ascii_clip_shader = None;
    state.backend = None;
}
