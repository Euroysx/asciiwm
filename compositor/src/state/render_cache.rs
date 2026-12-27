use std::collections::HashMap;

use asciiwm::canvas::CanvasBounds;
use asciiwm::config::AsciiInk;
use smithay::backend::renderer::element::Id;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::backend::renderer::gles::element::PixelShaderElement;
use smithay::backend::renderer::gles::{GlesPixelProgram, GlesRenderer, GlesTexProgram};
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::utils::{Logical, Size};

use crate::decorations::DecorationKey;
use crate::render::ClipProgram;

use super::CaptureOutputState;

pub type ShadowCacheEntry = (PixelShaderElement, Option<crate::render::ShadowPhysKey>);
pub type BorderCacheEntry = (PixelShaderElement, Option<crate::render::BorderPhysKey>);

pub struct RenderCache {
    pub shadow_shader: Option<GlesPixelProgram>,
    pub border_shader: Option<GlesPixelProgram>,
    pub fill_shader: Option<GlesPixelProgram>,
    pub corner_clip_shader: Option<GlesTexProgram>,
    pub ascii_clip_shader: Option<GlesTexProgram>,
    pub background_shader: Option<GlesPixelProgram>,
    pub background_shader_period: Option<Size<f64, Logical>>,
    pub background_is_animated: bool,
    pub background_uses_camera: bool,
    pub background_uses_zoom: bool,
    pub background_uses_velocity: bool,
    pub background_uses_canvas: bool,
    pub blur_down_shader: Option<GlesTexProgram>,
    pub blur_up_shader: Option<GlesTexProgram>,
    pub blur_mask_shader: Option<GlesTexProgram>,
    pub blur_cache: HashMap<(String, ObjectId), crate::render::BlurCache>,
    pub frame_is_cross_gpu: bool,
    pub blur_geometry_generation: u64,
    pub blur_wrap_mode: Option<i32>,
    pub blur_scratch: HashMap<String, crate::render::BlurScratchPool>,
    pub shared_blur: HashMap<String, crate::render::SharedBlur>,
    pub background_last_animate: HashMap<String, std::time::Instant>,
    pub background_tick_armed: bool,
    pub shadow_cache: HashMap<DecorationKey, ShadowCacheEntry>,
    pub border_cache: HashMap<DecorationKey, BorderCacheEntry>,
    pub cached_bg: HashMap<String, crate::render::BackgroundElement>,
    pub capture_state: HashMap<String, CaptureOutputState>,
    pub tile_shader: Option<GlesTexProgram>,
    pub tile_mirror_shader: Option<GlesTexProgram>,
    pub wallpaper_shader: Option<GlesTexProgram>,
    pub cached_error_bar: HashMap<String, crate::render::ErrorBarCache>,
    pub cached_outlines:
        HashMap<String, HashMap<crate::render::OutlineBufferKey, MemoryRenderBuffer>>,
    pub canvas_edge_ids: Option<(CanvasBounds, [Id; 8])>,
    pub chunk_bg_shader: Option<GlesTexProgram>,
    pub cached_tile_chunks: HashMap<String, crate::render::BgChunkCache>,
    pub cached_shader_chunks: HashMap<String, crate::render::ShaderChunkCache>,
}

impl RenderCache {
    pub fn new() -> Self {
        Self {
            shadow_shader: None,
            border_shader: None,
            fill_shader: None,
            corner_clip_shader: None,
            ascii_clip_shader: None,
            background_shader: None,
            background_shader_period: None,
            background_is_animated: false,
            background_uses_camera: false,
            background_uses_zoom: false,
            background_uses_velocity: false,
            background_uses_canvas: false,
            blur_down_shader: None,
            blur_up_shader: None,
            blur_mask_shader: None,
            blur_cache: HashMap::new(),
            frame_is_cross_gpu: false,
            blur_geometry_generation: 0,
            blur_wrap_mode: None,
            blur_scratch: HashMap::new(),
            shared_blur: HashMap::new(),
            background_last_animate: HashMap::new(),
            background_tick_armed: false,
            shadow_cache: HashMap::new(),
            border_cache: HashMap::new(),
            cached_bg: HashMap::new(),
            capture_state: HashMap::new(),
            tile_shader: None,
            tile_mirror_shader: None,
            wallpaper_shader: None,
            cached_error_bar: HashMap::new(),
            cached_outlines: HashMap::new(),
            canvas_edge_ids: None,
            chunk_bg_shader: None,
            cached_tile_chunks: HashMap::new(),
            cached_shader_chunks: HashMap::new(),
        }
    }

    pub fn compile_shaders(&mut self, renderer: &mut GlesRenderer) {
        self.shadow_shader = crate::render::compile_shadow_shader(renderer);
        self.border_shader = crate::render::compile_border_shader(renderer);
        self.fill_shader = crate::render::compile_fill_shader(renderer);
        self.corner_clip_shader = crate::render::compile_corner_clip_shader(renderer);
        self.ascii_clip_shader = if renderer.is_software()
            && std::env::var_os("AWM_SOFTWARE_CHARACTERS").is_none()
        {
            tracing::info!("no graphics card in use: apps keep their plain background");
            None
        } else {
            crate::render::compile_ascii_clip_shader(renderer)
        };
        let (blur_down, blur_up, blur_mask) = crate::render::compile_blur_shaders(renderer);
        self.blur_down_shader = blur_down;
        self.blur_up_shader = blur_up;
        self.blur_mask_shader = blur_mask;
        self.blur_wrap_mode = None;
    }

    pub(crate) fn clip_program(&self, ink: Option<AsciiInk>) -> Option<ClipProgram> {
        match (ink, &self.ascii_clip_shader) {
            (Some(ink), Some(program)) => Some(ClipProgram {
                program: program.clone(),
                ink: Some(ink),
            }),
            _ => self.corner_clip_shader.as_ref().map(ClipProgram::plain),
        }
    }

    pub fn remove_capture_state(&mut self, output_name: &str) {
        self.capture_state
            .retain(|k, _| !k.ends_with(&format!(":{output_name}")));
    }

    pub fn evict_idle_capture_state(&mut self, now: std::time::Duration) {
        const MAX_IDLE: std::time::Duration = std::time::Duration::from_secs(5);
        self.capture_state
            .retain(|_, cs| now.saturating_sub(cs.last_used) <= MAX_IDLE);
    }

    pub fn remove_background_chunks(&mut self, output_name: &str) {
        self.cached_tile_chunks.remove(output_name);
        self.cached_shader_chunks.remove(output_name);
    }

    pub fn shrink_background_for_fullscreen(&mut self, output_name: &str) {
        if let Some(cache) = self.cached_tile_chunks.get_mut(output_name) {
            cache.shrink();
        }
        if let Some(cache) = self.cached_shader_chunks.get_mut(output_name) {
            cache.shrink();
        }
    }

    pub fn remove_blur_caches(&mut self, output_name: &str) {
        self.shared_blur.remove(output_name);
        self.blur_scratch.remove(output_name);
        self.blur_cache.retain(|(out, _), _| out != output_name);
    }

    pub fn remove_output(&mut self, output_name: &str) {
        self.drop_size_keyed_state(output_name);
        self.cached_bg.remove(output_name);
        self.background_last_animate.remove(output_name);
        self.remove_background_chunks(output_name);
    }

    pub fn output_geometry_changed(&mut self, output_name: &str, output_scale: f64) {
        self.drop_size_keyed_state(output_name);
        if self
            .cached_shader_chunks
            .get(output_name)
            .is_some_and(|c| !c.baked_for_scale(output_scale))
        {
            self.cached_shader_chunks.remove(output_name);
        }
    }

    fn drop_size_keyed_state(&mut self, output_name: &str) {
        self.remove_blur_caches(output_name);
        self.cached_error_bar.remove(output_name);
        self.cached_outlines.remove(output_name);
        self.remove_capture_state(output_name);
    }
}
