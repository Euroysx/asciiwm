use std::time::Instant;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::{Kind, utils::RescaleRenderElement};
use smithay::backend::renderer::gles::{
    GlesRenderer, GlesTexture, Uniform, element::PixelShaderElement,
};
use smithay::output::Output;
use smithay::utils::{Logical, Physical, Point, Rectangle, Size};

use asciiwm::canvas::CanvasBounds;
use asciiwm::config::BackgroundKind;

use super::bridge::GlesBridge;
use super::elements::{OutputRenderElements, TileShaderElement};
use super::shaders::{
    BG_UNIFORMS, compile_textured_bg_shader, compile_tile_bg_mirror_shader, compile_tile_bg_shader,
    compile_wallpaper_bg_shader,
};

pub(crate) const SHADER_COMPILE_ERROR: &str = "background shader: compile error: ";

pub struct BackgroundElement {
    kind: BgKind,
    transparent: bool,
    pushed_velocity: Option<(Point<f64, Logical>, f64)>,
    pushed_canvas_rect: Option<[f32; 4]>,
    camera_period: Option<Size<f64, Logical>>,
}

const DOT_GRID_PERIOD: f64 = 80.0;

const F32_WHOLE_LIMIT: f64 = 16_777_216.0;

pub(super) fn shader_camera_period(source: &str) -> Option<Size<f64, Logical>> {
    (without_dot_grid_colors(source) == without_dot_grid_colors(asciiwm::config::DEFAULT_SHADER))
        .then(|| Size::from((DOT_GRID_PERIOD, DOT_GRID_PERIOD)))
}

fn without_dot_grid_colors(source: &str) -> String {
    source
        .lines()
        .map(|line| {
            let unspaced: String = line.split_whitespace().collect();
            if unspaced.starts_with("constvec4BG_COLOR=")
                || unspaced.starts_with("constvec4DOT_COLOR=")
            {
                ""
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn tile_camera_period(w: f64, h: f64) -> Size<f64, Logical> {
    Size::from((2.0 * w, 2.0 * h))
}

pub(super) fn shader_camera(
    camera: Point<f64, Logical>,
    period: Option<Size<f64, Logical>>,
) -> (f32, f32) {
    let axis = |v: f64, period: Option<f64>| match period {
        Some(p) if v.abs() > F32_WHOLE_LIMIT => {
            let r = (v.rem_euclid(p) + 0.0) as f32;
            if r >= p as f32 { 0.0 } else { r }
        }
        _ => v as f32,
    };
    (
        axis(camera.x, period.map(|p| p.w)),
        axis(camera.y, period.map(|p| p.h)),
    )
}

pub(super) fn shader_canvas_rect(bounds: Option<CanvasBounds>) -> [f32; 4] {
    bounds.map_or([0.0; 4], |b| {
        [b.left, b.top, b.right - b.left, b.bottom - b.top].map(|v| v as f32)
    })
}

pub(super) fn background_canvas_rect(state: &crate::state::AsciiWm) -> [f32; 4] {
    if state.render.background_uses_canvas {
        shader_canvas_rect(state.canvas_bounds())
    } else {
        [0.0; 4]
    }
}

enum BgKind {
    None,
    Shader(PixelShaderElement),
    Tile(TileShaderElement),
    Wallpaper(TileShaderElement),
    TexturedShader(TileShaderElement),
}

fn bg_opaque_regions(
    transparent: bool,
    area: Rectangle<i32, Logical>,
) -> Option<Vec<Rectangle<i32, Logical>>> {
    if transparent { None } else { Some(vec![area]) }
}

fn wallpaper_cover_src(
    tex_w: i32,
    tex_h: i32,
    output_size: Size<i32, Logical>,
) -> Rectangle<f64, smithay::utils::Buffer> {
    let tw = tex_w.max(1) as f64;
    let th = tex_h.max(1) as f64;
    let output_aspect = output_size.w.max(1) as f64 / output_size.h.max(1) as f64;
    let (sub_w, sub_h) = if tw / th > output_aspect {
        (th * output_aspect, th)
    } else {
        (tw, tw / output_aspect)
    };
    Rectangle::new(
        Point::from(((tw - sub_w) / 2.0, (th - sub_h) / 2.0)),
        Size::from((sub_w, sub_h)),
    )
}

struct BgFrame {
    canvas_area: Rectangle<i32, Logical>,
    output_size: Size<i32, Logical>,
    canvas_w: i32,
    canvas_h: i32,
    camera: Point<f64, Logical>,
    zoom: f64,
    camera_moved: bool,
    zoom_changed: bool,
    uniforms_stale: bool,
    time_secs: f32,
    camera_velocity: Point<f64, Logical>,
    zoom_velocity: f64,
    canvas_rect: [f32; 4],
}

impl BgFrame {
    fn camera_velocity_f32(&self) -> (f32, f32) {
        (self.camera_velocity.x as f32, self.camera_velocity.y as f32)
    }
}

impl BackgroundElement {
    pub fn is_tile(&self) -> bool {
        matches!(self.kind, BgKind::Tile(_))
    }

    pub fn render_element<R: super::renderer::AsciiRenderer>(
        &self,
        zoom: f64,
    ) -> Option<OutputRenderElements<R>> {
        let origin = Point::<i32, Physical>::from((0, 0));
        Some(match &self.kind {
            BgKind::None => return None,
            BgKind::Shader(e) => OutputRenderElements::Background(GlesBridge(
                RescaleRenderElement::from_element(e.clone(), origin, zoom),
            )),
            BgKind::Tile(e) | BgKind::TexturedShader(e) => OutputRenderElements::TileBg(
                RescaleRenderElement::from_element(e.clone(), origin, zoom),
            ),
            BgKind::Wallpaper(e) => OutputRenderElements::WallpaperBg(e.clone()),
        })
    }

    fn update(&mut self, f: &BgFrame) {
        let transparent = self.transparent;
        let camera = shader_camera(f.camera, self.camera_period);
        match &mut self.kind {
            BgKind::None => {}
            BgKind::Shader(e) => {
                e.resize(f.canvas_area, bg_opaque_regions(transparent, f.canvas_area));
                if f.uniforms_stale {
                    e.update_uniforms(vec![
                        Uniform::new("u_camera", camera),
                        Uniform::new("u_time", f.time_secs),
                        Uniform::new("u_zoom", f.zoom as f32),
                        Uniform::new("u_camera_velocity", f.camera_velocity_f32()),
                        Uniform::new("u_zoom_velocity", f.zoom_velocity as f32),
                        Uniform::new("u_canvas_rect", f.canvas_rect),
                    ]);
                    self.pushed_velocity = Some((f.camera_velocity, f.zoom_velocity));
                    self.pushed_canvas_rect = Some(f.canvas_rect);
                }
            }
            BgKind::Tile(e) => {
                let resized =
                    e.resize(f.canvas_area, bg_opaque_regions(transparent, f.canvas_area));
                if f.camera_moved || f.zoom_changed || resized {
                    e.update_uniforms(vec![
                        Uniform::new("u_camera", camera),
                        Uniform::new("u_tile_size", (e.tex_w as f32, e.tex_h as f32)),
                        Uniform::new("u_output_size", (f.canvas_w as f32, f.canvas_h as f32)),
                    ]);
                }
            }
            BgKind::Wallpaper(e) => {
                let output_area = Rectangle::from_size(f.output_size);
                e.resize(output_area, bg_opaque_regions(transparent, output_area));
                e.set_src(wallpaper_cover_src(e.tex_w, e.tex_h, f.output_size));
            }
            BgKind::TexturedShader(e) => {
                let resized =
                    e.resize(f.canvas_area, bg_opaque_regions(transparent, f.canvas_area));
                if f.uniforms_stale || f.zoom_changed || resized {
                    e.update_uniforms(vec![
                        Uniform::new("u_camera", camera),
                        Uniform::new("u_time", f.time_secs),
                        Uniform::new("u_zoom", f.zoom as f32),
                        Uniform::new("u_output_size", (f.canvas_w as f32, f.canvas_h as f32)),
                        Uniform::new("u_texture_size", (e.tex_w as f32, e.tex_h as f32)),
                        Uniform::new("u_camera_velocity", f.camera_velocity_f32()),
                        Uniform::new("u_zoom_velocity", f.zoom_velocity as f32),
                        Uniform::new("u_canvas_rect", f.canvas_rect),
                    ]);
                    self.pushed_velocity = Some((f.camera_velocity, f.zoom_velocity));
                    self.pushed_canvas_rect = Some(f.canvas_rect);
                }
            }
        }
    }
}

pub fn update_background_element(
    state: &mut crate::state::AsciiWm,
    output: &Output,
    cur_camera: Point<f64, Logical>,
    cur_zoom: f64,
    last_rendered_camera: Point<f64, Logical>,
    last_rendered_zoom: f64,
) -> (bool, bool, bool) {
    let camera_moved = cur_camera != last_rendered_camera;
    let zoom_changed = cur_zoom != last_rendered_zoom;
    let output_name = output.name();
    let output_size = crate::state::output_logical_size(output);
    let canvas_w = (output_size.w as f64 / cur_zoom).ceil() as i32;
    let canvas_h = (output_size.h as f64 / cur_zoom).ceil() as i32;
    let canvas_area = Rectangle::from_size((canvas_w, canvas_h).into());

    let animate_due = state.background_animation_due(&output_name);
    if animate_due {
        state
            .render
            .background_last_animate
            .insert(output_name.clone(), std::time::Instant::now());
    }
    let (camera_velocity, zoom_velocity) = {
        let os = crate::state::output_state(output);
        (
            os.view_velocity.camera_velocity(),
            os.view_velocity.zoom_velocity(),
        )
    };
    let velocity_stale = state.render.background_uses_velocity
        && state
            .render
            .cached_bg
            .get(&output_name)
            .is_some_and(|bg| bg.pushed_velocity != Some((camera_velocity, zoom_velocity)));
    let canvas_rect = background_canvas_rect(state);
    let canvas_stale = state.render.background_uses_canvas
        && state
            .render
            .cached_bg
            .get(&output_name)
            .is_some_and(|bg| bg.pushed_canvas_rect != Some(canvas_rect));
    let uniforms_stale = (camera_moved && state.render.background_uses_camera)
        || (zoom_changed && state.render.background_uses_zoom)
        || animate_due
        || velocity_stale
        || canvas_stale;

    let frame = BgFrame {
        canvas_area,
        output_size,
        canvas_w,
        canvas_h,
        camera: cur_camera,
        zoom: cur_zoom,
        camera_moved,
        zoom_changed,
        uniforms_stale,
        time_secs: state.start_time.elapsed().as_secs_f32(),
        camera_velocity,
        zoom_velocity,
        canvas_rect,
    };
    if let Some(bg) = state.render.cached_bg.get_mut(&output_name) {
        bg.update(&frame);
    }
    (
        camera_moved,
        zoom_changed,
        animate_due || velocity_stale || canvas_stale,
    )
}

pub fn prepare_background_frame(
    state: &mut crate::state::AsciiWm,
    output: &Output,
    now: Instant,
) -> (bool, bool, bool) {
    let (camera, zoom) = state.world_view(output);
    let fullscreen_held = crate::state::output_state(output)
        .fullscreen_return
        .is_some();
    let parked = fullscreen_held && state.fullscreen_entry_on(output).is_none();
    let refresh = crate::state::output_refresh_interval(output);
    let (last_camera, last_zoom) = {
        let mut os = crate::state::output_state(output);
        os.view_velocity.sample(camera, zoom, parked, now, refresh);
        (os.last_rendered_camera, os.last_rendered_zoom)
    };
    update_background_element(state, output, camera, zoom, last_camera, last_zoom)
}

pub fn init_background(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
) {
    let outcome: Option<Result<(), String>> =
        match state.config.background.kind.clone() {
            BackgroundKind::Tile(path) if is_tiff_path(&path) => Some(
                tile_chunks_or_shader_fallback(state, renderer, initial_size, output_name, &path),
            ),
            BackgroundKind::Tile(path) => texture_or_shader_fallback(
                state,
                renderer,
                initial_size,
                output_name,
                &path,
                TextureBgMode::Tile,
            ),
            BackgroundKind::Wallpaper(path) => texture_or_shader_fallback(
                state,
                renderer,
                initial_size,
                output_name,
                &path,
                TextureBgMode::Wallpaper,
            ),
            BackgroundKind::Shader {
                path,
                texture: Some(texture),
            } => Some(textured_shader_or_fallback(
                state,
                renderer,
                initial_size,
                output_name,
                &path,
                &texture,
            )),
            BackgroundKind::Shader {
                path,
                texture: None,
            } => shader_no_texture_dispatch(state, renderer, initial_size, output_name, &path),
            BackgroundKind::None => {
                init_none_bg(state, output_name);
                Some(Ok(()))
            }
            BackgroundKind::Default => init_shader_bg(state, renderer, initial_size, output_name),
        };

    match outcome {
        Some(Ok(())) => state.clear_error(crate::state::ErrorSource::Background),
        Some(Err(msg)) => state.set_error(crate::state::ErrorSource::Background, msg),
        None => {}
    }
}

fn init_none_bg(state: &mut crate::state::AsciiWm, output_name: &str) {
    state.render.background_is_animated = false;
    state.render.background_uses_camera = false;
    state.render.background_uses_zoom = false;
    state.render.background_uses_velocity = false;
    state.render.background_uses_canvas = false;
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement {
            kind: BgKind::None,
            transparent: false,
            pushed_velocity: None,
            pushed_canvas_rect: None,
            camera_period: None,
        },
    );
}

fn is_tiff_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".tif") || lower.ends_with(".tiff")
}

fn tile_chunks_or_shader_fallback(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
) -> Result<(), String> {
    match init_tile_chunks_bg(state, renderer, path, output_name) {
        Ok(()) => Ok(()),
        Err(msg) => {
            tracing::error!("{msg}, using default shader");
            init_shader_bg(state, renderer, initial_size, output_name);
            Err(msg)
        }
    }
}

fn init_tile_chunks_bg(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    path: &str,
    output_name: &str,
) -> Result<(), String> {
    use crate::render::tile_chunks::BgChunkCache;
    use crate::render::tile_chunks_tiff::TiffSource;

    let source = TiffSource::open(path).map_err(|e| format!("tile bg '{path}': {e}"))?;
    if state.render.chunk_bg_shader.is_none() {
        const SRC: &str = include_str!("../shaders/chunk_bg.glsl");
        state.render.chunk_bg_shader = Some(
            renderer
                .compile_custom_texture_shader(SRC, &[])
                .map_err(|e| format!("tile bg '{path}': chunk_bg shader compile: {e}"))?,
        );
    }
    if state.render.tile_shader.is_none() {
        state.render.tile_shader = compile_tile_bg_shader(renderer);
    }
    let chunk_shader = state.render.chunk_bg_shader.as_ref().unwrap().clone();
    let fallback_shader = state
        .render
        .tile_shader
        .as_ref()
        .ok_or_else(|| format!("tile bg '{path}': tile_bg shader compile failed"))?
        .clone();
    let budget_bytes = state.config.background.cache_budget_mb as u64 * 1024 * 1024;
    let cache = BgChunkCache::new_from_tiff(
        source,
        std::path::PathBuf::from(path),
        chunk_shader,
        fallback_shader,
        renderer,
        state.loop_signal.clone(),
        budget_bytes,
    )
    .map_err(|e| format!("tile bg '{path}': {e}"))?;
    state.render.background_is_animated = false;
    state.render.background_uses_camera = false;
    state.render.background_uses_zoom = false;
    state.render.background_uses_velocity = false;
    state.render.background_uses_canvas = false;
    state
        .render
        .cached_tile_chunks
        .insert(output_name.to_string(), cache);
    Ok(())
}

enum ShaderBakeOutcome {
    Baked,
    Ineligible,
    Failed(String),
}

fn shader_chunks_or_live(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
) -> Option<Result<(), String>> {
    match try_init_shader_chunks(state, renderer, output_name, path) {
        ShaderBakeOutcome::Baked => Some(Ok(())),
        ShaderBakeOutcome::Failed(msg) => {
            init_shader_bg(state, renderer, initial_size, output_name);
            Some(Err(msg))
        }
        ShaderBakeOutcome::Ineligible => init_shader_bg(state, renderer, initial_size, output_name),
    }
}

fn try_init_shader_chunks(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    output_name: &str,
    path: &str,
) -> ShaderBakeOutcome {
    use crate::render::ShaderChunkCache;

    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => return ShaderBakeOutcome::Failed(format!("background shader '{path}': {e}")),
    };
    let uses_camera = references_uniform(&src, "vec2", "u_camera");
    let animated = references_uniform(&src, "float", "u_time");
    let uses_zoom = references_uniform(&src, "float", "u_zoom");
    let uses_canvas = references_uniform(&src, "vec4", "u_canvas_rect");
    if !uses_camera || animated || uses_zoom || references_velocity(&src) || uses_canvas {
        return ShaderBakeOutcome::Ineligible;
    }

    let shader = if let Some(ref cached) = state.render.background_shader {
        cached.clone()
    } else {
        match renderer.compile_custom_pixel_shader(&src, BG_UNIFORMS) {
            Ok(s) => {
                state.render.background_shader = Some(s.clone());
                state.render.background_shader_period = shader_camera_period(&src);
                s
            }
            Err(e) => {
                return ShaderBakeOutcome::Failed(format!(
                    "background shader '{path}': compile error: {e}"
                ));
            }
        }
    };

    if state.render.chunk_bg_shader.is_none() {
        const SRC: &str = include_str!("../shaders/chunk_bg.glsl");
        match renderer.compile_custom_texture_shader(SRC, &[]) {
            Ok(s) => state.render.chunk_bg_shader = Some(s),
            Err(e) => {
                return ShaderBakeOutcome::Failed(format!(
                    "background shader '{path}': chunk_bg compile error: {e}"
                ));
            }
        }
    }
    let chunk_bg = state.render.chunk_bg_shader.as_ref().unwrap().clone();

    let output_scale = state
        .space
        .outputs()
        .find(|o| o.name() == output_name)
        .map(|o| o.current_scale().fractional_scale())
        .unwrap_or(1.0);

    let budget_bytes = state.config.background.cache_budget_mb as u64 * 1024 * 1024;
    state.render.background_is_animated = false;
    state.render.background_uses_camera = false;
    state.render.background_uses_zoom = false;
    state.render.background_uses_velocity = false;
    state.render.background_uses_canvas = false;
    state.render.cached_shader_chunks.insert(
        output_name.to_string(),
        ShaderChunkCache::new(
            shader,
            state.render.background_shader_period,
            chunk_bg,
            output_scale,
            budget_bytes,
        ),
    );
    ShaderBakeOutcome::Baked
}

fn texture_or_shader_fallback(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
    mode: TextureBgMode,
) -> Option<Result<(), String>> {
    match try_init_texture_bg(state, renderer, initial_size, output_name, path, mode) {
        Ok(()) => Some(Ok(())),
        Err(msg) => {
            init_shader_bg(state, renderer, initial_size, output_name);
            Some(Err(msg))
        }
    }
}

#[derive(Copy, Clone)]
enum TextureBgMode {
    Tile,
    Wallpaper,
}

fn try_init_texture_bg(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
    mode: TextureBgMode,
) -> Result<(), String> {
    if matches!(mode, TextureBgMode::Wallpaper) && is_tiff_path(path) {
        return Err(format!(
            "wallpaper '{path}': TIFF isn't supported in wallpaper mode (PNG/JPEG only) \
             — use [background] type = \"tile\" for TIFF images"
        ));
    }

    let (texture, w, h, has_transparency) = load_image_to_texture(renderer, path)?;

    let mirror = matches!(mode, TextureBgMode::Tile) && state.config.background.mirror_tile;
    let shader_slot = match (mode, mirror) {
        (TextureBgMode::Tile, false) => &mut state.render.tile_shader,
        (TextureBgMode::Tile, true) => &mut state.render.tile_mirror_shader,
        (TextureBgMode::Wallpaper, _) => &mut state.render.wallpaper_shader,
    };
    if shader_slot.is_none() {
        *shader_slot = match (mode, mirror) {
            (TextureBgMode::Tile, false) => compile_tile_bg_shader(renderer),
            (TextureBgMode::Tile, true) => compile_tile_bg_mirror_shader(renderer),
            (TextureBgMode::Wallpaper, _) => compile_wallpaper_bg_shader(renderer),
        };
    }
    let Some(shader) = shader_slot.clone() else {
        let kind = match mode {
            TextureBgMode::Tile => "tile",
            TextureBgMode::Wallpaper => "wallpaper",
        };
        tracing::error!("{kind} shader compilation failed, using default shader");
        return Err(format!("background: {kind} shader failed to compile"));
    };

    let area = Rectangle::from_size(initial_size);
    let uniforms = match mode {
        TextureBgMode::Tile => vec![
            Uniform::new("u_camera", (0.0f32, 0.0f32)),
            Uniform::new("u_tile_size", (w as f32, h as f32)),
            Uniform::new(
                "u_output_size",
                (initial_size.w as f32, initial_size.h as f32),
            ),
        ],
        TextureBgMode::Wallpaper => vec![],
    };
    let transparent = has_transparency;
    let elem = TileShaderElement::new(
        shader,
        texture,
        w,
        h,
        area,
        bg_opaque_regions(transparent, area),
        1.0,
        uniforms,
        Kind::Unspecified,
    );
    let (kind, camera_period) = match mode {
        TextureBgMode::Tile => (
            BgKind::Tile(elem),
            Some(tile_camera_period(f64::from(w), f64::from(h))),
        ),
        TextureBgMode::Wallpaper => (BgKind::Wallpaper(elem), None),
    };
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement {
            kind,
            transparent,
            pushed_velocity: None,
            pushed_canvas_rect: None,
            camera_period,
        },
    );
    state.render.background_is_animated = false;
    state.render.background_uses_camera = false;
    state.render.background_uses_zoom = false;
    state.render.background_uses_velocity = false;
    state.render.background_uses_canvas = false;
    Ok(())
}

fn textured_shader_or_fallback(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
    texture: &str,
) -> Result<(), String> {
    match try_init_textured_shader_bg(state, renderer, initial_size, output_name, path, texture) {
        Ok(()) => Ok(()),
        Err(msg) => {
            init_default_shader_bg(state, renderer, initial_size, output_name);
            Err(msg)
        }
    }
}

fn try_init_textured_shader_bg(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
    texture: &str,
) -> Result<(), String> {
    let src =
        std::fs::read_to_string(path).map_err(|e| format!("background shader '{path}': {e}"))?;
    let shader = compile_textured_bg_shader(renderer, &src)
        .map_err(|e| format!("background shader '{path}': {e}"))?;
    let (tex, w, h, _) = load_image_to_texture(renderer, texture)?;

    let area = Rectangle::from_size(initial_size);
    let time_secs = state.start_time.elapsed().as_secs_f32();
    let uniforms = vec![
        Uniform::new("u_camera", (0.0f32, 0.0f32)),
        Uniform::new("u_time", time_secs),
        Uniform::new("u_zoom", 1.0f32),
        Uniform::new(
            "u_output_size",
            (initial_size.w as f32, initial_size.h as f32),
        ),
        Uniform::new("u_texture_size", (w as f32, h as f32)),
        Uniform::new("u_camera_velocity", (0.0f32, 0.0f32)),
        Uniform::new("u_zoom_velocity", 0.0f32),
        Uniform::new("u_canvas_rect", [0.0f32; 4]),
    ];
    let transparent = state.config.background.transparent_shader;
    let elem = TileShaderElement::new(
        shader,
        tex,
        w,
        h,
        area,
        bg_opaque_regions(transparent, area),
        1.0,
        uniforms,
        Kind::Unspecified,
    );

    state.render.background_is_animated = references_uniform(&src, "float", "u_time");
    state.render.background_uses_camera = references_uniform(&src, "vec2", "u_camera");
    state.render.background_uses_zoom = references_uniform(&src, "float", "u_zoom");
    state.render.background_uses_velocity = references_velocity(&src);
    state.render.background_uses_canvas = references_uniform(&src, "vec4", "u_canvas_rect");
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement {
            kind: BgKind::TexturedShader(elem),
            transparent,
            pushed_velocity: None,
            pushed_canvas_rect: None,
            camera_period: None,
        },
    );
    Ok(())
}

fn load_image_to_texture(
    renderer: &mut GlesRenderer,
    path: &str,
) -> Result<(GlesTexture, i32, i32, bool), String> {
    use smithay::backend::renderer::ImportMem;
    use smithay::utils::Buffer;

    let img = match image::open(path) {
        Ok(img) => img.into_rgba8(),
        Err(e) => {
            tracing::error!("Failed to load image {path}: {e}, using default shader");
            return Err(format!("background image '{path}': {e}"));
        }
    };
    let (w, h) = img.dimensions();
    let raw = img.into_raw();
    let has_transparency = raw.as_chunks::<4>().0.iter().any(|px| px[3] < 255);
    match renderer.import_memory(
        &raw,
        Fourcc::Abgr8888,
        Size::<i32, Buffer>::from((w as i32, h as i32)),
        false,
    ) {
        Ok(texture) => Ok((texture, w as i32, h as i32, has_transparency)),
        Err(e) => {
            tracing::error!("Failed to upload texture from {path}: {e}, using default shader");
            Err(format!(
                "background image '{path}': upload failed (image likely too large) — \
                 gigapixel wallpapers need a tiled pyramidal TIFF"
            ))
        }
    }
}

fn init_shader_bg(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
) -> Option<Result<(), String>> {
    let mut outcome: Option<Result<(), String>> = None;
    let shader = if let Some(ref cached) = state.render.background_shader {
        cached.clone()
    } else {
        let mut err: Option<String> = None;
        let shader_source = match &state.config.background.kind {
            BackgroundKind::Shader { path, .. } => match std::fs::read_to_string(path) {
                Ok(src) => src,
                Err(e) => {
                    tracing::error!("Failed to read shader {path}: {e}, using default");
                    err = Some(format!("background shader '{path}': {e}"));
                    asciiwm::config::DEFAULT_SHADER.to_string()
                }
            },
            _ => asciiwm::config::DEFAULT_SHADER.to_string(),
        };

        let (compiled, drawn_source) =
            match renderer.compile_custom_pixel_shader(&shader_source, BG_UNIFORMS) {
                Ok(s) => (s, shader_source.as_str()),
                Err(e) => {
                    tracing::error!("Failed to compile shader: {e}, using default");
                    err.get_or_insert_with(|| format!("{SHADER_COMPILE_ERROR}{e}"));
                    let fallback = renderer
                        .compile_custom_pixel_shader(asciiwm::config::DEFAULT_SHADER, BG_UNIFORMS)
                        .expect("Default shader must compile");
                    (fallback, asciiwm::config::DEFAULT_SHADER)
                }
            };

        state.render.background_is_animated = references_uniform(drawn_source, "float", "u_time");
        state.render.background_uses_camera = references_uniform(drawn_source, "vec2", "u_camera");
        state.render.background_uses_zoom = references_uniform(drawn_source, "float", "u_zoom");
        state.render.background_uses_velocity = references_velocity(drawn_source);
        state.render.background_uses_canvas =
            references_uniform(drawn_source, "vec4", "u_canvas_rect");
        state.render.background_shader = Some(compiled.clone());
        state.render.background_shader_period = shader_camera_period(drawn_source);
        outcome = Some(err.map_or(Ok(()), Err));
        compiled
    };

    let area = Rectangle::from_size(initial_size);
    let transparent = state.config.background.transparent_shader;
    let time_secs = state.start_time.elapsed().as_secs_f32();
    let elem = PixelShaderElement::new(
        shader,
        area,
        bg_opaque_regions(transparent, area),
        1.0,
        vec![
            Uniform::new("u_camera", (0.0f32, 0.0f32)),
            Uniform::new("u_time", time_secs),
            Uniform::new("u_zoom", 1.0f32),
            Uniform::new("u_camera_velocity", (0.0f32, 0.0f32)),
            Uniform::new("u_zoom_velocity", 0.0f32),
            Uniform::new("u_canvas_rect", [0.0f32; 4]),
        ],
        Kind::Unspecified,
    );
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement {
            kind: BgKind::Shader(elem),
            transparent,
            pushed_velocity: None,
            pushed_canvas_rect: None,
            camera_period: state.render.background_shader_period,
        },
    );

    outcome
}

fn shader_no_texture_dispatch(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
) -> Option<Result<(), String>> {
    if let Ok(src) = std::fs::read_to_string(path)
        && references_uniform(&src, "sampler2D", "tex")
    {
        init_default_shader_bg(state, renderer, initial_size, output_name);
        return Some(Err(format!(
            "background shader '{path}': samples `tex` but no `texture` is set — \
             add a `texture` path under [background]"
        )));
    }
    if state.config.background.cache_shader && !state.config.background.transparent_shader {
        shader_chunks_or_live(state, renderer, initial_size, output_name, path)
    } else {
        init_shader_bg(state, renderer, initial_size, output_name)
    }
}

fn init_default_shader_bg(
    state: &mut crate::state::AsciiWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
) {
    let shader = if let Some(ref cached) = state.render.background_shader {
        cached.clone()
    } else {
        let src = asciiwm::config::DEFAULT_SHADER;
        let compiled = renderer
            .compile_custom_pixel_shader(src, BG_UNIFORMS)
            .expect("Default shader must compile");
        state.render.background_is_animated = references_uniform(src, "float", "u_time");
        state.render.background_uses_camera = references_uniform(src, "vec2", "u_camera");
        state.render.background_uses_zoom = references_uniform(src, "float", "u_zoom");
        state.render.background_uses_velocity = references_velocity(src);
        state.render.background_uses_canvas = references_uniform(src, "vec4", "u_canvas_rect");
        state.render.background_shader = Some(compiled.clone());
        state.render.background_shader_period = shader_camera_period(src);
        compiled
    };

    let area = Rectangle::from_size(initial_size);
    let transparent = state.config.background.transparent_shader;
    let time_secs = state.start_time.elapsed().as_secs_f32();
    let elem = PixelShaderElement::new(
        shader,
        area,
        bg_opaque_regions(transparent, area),
        1.0,
        vec![
            Uniform::new("u_camera", (0.0f32, 0.0f32)),
            Uniform::new("u_time", time_secs),
            Uniform::new("u_zoom", 1.0f32),
            Uniform::new("u_camera_velocity", (0.0f32, 0.0f32)),
            Uniform::new("u_zoom_velocity", 0.0f32),
            Uniform::new("u_canvas_rect", [0.0f32; 4]),
        ],
        Kind::Unspecified,
    );
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement {
            kind: BgKind::Shader(elem),
            transparent,
            pushed_velocity: None,
            pushed_canvas_rect: None,
            camera_period: state.render.background_shader_period,
        },
    );
}

fn references_velocity(src: &str) -> bool {
    references_uniform(src, "vec2", "u_camera_velocity")
        || references_uniform(src, "float", "u_zoom_velocity")
}

pub(crate) fn references_uniform(src: &str, type_: &str, name: &str) -> bool {
    src.match_indices("uniform").any(|(at, word)| {
        let rest = &src[at + word.len()..];
        !src[..at].ends_with(is_glsl_ident)
            && !rest.starts_with(is_glsl_ident)
            && declares(glsl_tokens(rest), type_, name)
    })
}

fn declares<'a>(mut tokens: impl Iterator<Item = &'a str>, type_: &str, name: &str) -> bool {
    let mut ty = tokens.next();
    if matches!(ty, Some("lowp" | "mediump" | "highp")) {
        ty = tokens.next();
    }
    if ty != Some(type_) {
        return false;
    }
    loop {
        if tokens.next() == Some(name) {
            return true;
        }
        let mut next = tokens.next();
        if next == Some("[") {
            if tokens
                .by_ref()
                .find(|&t| matches!(t, "]" | ";" | "uniform"))
                != Some("]")
            {
                return false;
            }
            next = tokens.next();
        }
        if next != Some(",") {
            return false;
        }
    }
}

fn glsl_tokens(src: &str) -> impl Iterator<Item = &str> {
    let mut rest = src;
    std::iter::from_fn(move || {
        rest = rest.trim_start();
        let first = rest.chars().next()?;
        let len = if is_glsl_ident(first) {
            rest.find(|c: char| !is_glsl_ident(c)).unwrap_or(rest.len())
        } else {
            first.len_utf8()
        };
        let (token, tail) = rest.split_at(len);
        rest = tail;
        Some(token)
    })
}

fn is_glsl_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(w: i32, h: i32) -> Size<i32, Logical> {
        Size::from((w, h))
    }

    #[test]
    fn cover_matching_aspect_samples_whole_texture() {
        let src = wallpaper_cover_src(1600, 900, out(1920, 1080));
        assert_eq!(src.loc, Point::from((0.0, 0.0)));
        assert_eq!(src.size, Size::from((1600.0, 900.0)));
    }

    #[test]
    fn cover_wide_image_crops_sides_keeps_full_height() {
        let src = wallpaper_cover_src(2000, 1000, out(1920, 1080));
        assert!((src.size.h - 1000.0).abs() < 1e-9);
        assert!(src.size.w < 2000.0);
        assert!((src.loc.x - (2000.0 - src.size.w) / 2.0).abs() < 1e-9);
        assert_eq!(src.loc.y, 0.0);
    }

    #[test]
    fn cover_tall_image_crops_top_bottom_keeps_full_width() {
        let src = wallpaper_cover_src(1000, 1000, out(1920, 1080));
        assert!((src.size.w - 1000.0).abs() < 1e-9);
        assert!(src.size.h < 1000.0);
        assert_eq!(src.loc.x, 0.0);
        assert!((src.loc.y - (1000.0 - src.size.h) / 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_uniform_matches_by_its_whole_name() {
        let velocity_only = "uniform vec2 u_camera_velocity;\nuniform float u_zoom_velocity;\n";
        assert!(!references_uniform(velocity_only, "vec2", "u_camera"));
        assert!(!references_uniform(velocity_only, "float", "u_zoom"));
        assert!(references_uniform(
            velocity_only,
            "vec2",
            "u_camera_velocity"
        ));
        assert!(references_uniform(
            velocity_only,
            "float",
            "u_zoom_velocity"
        ));

        let velocity_first = "uniform vec2 u_camera_velocity;\nuniform vec2 u_camera;\n";
        assert!(references_uniform(velocity_first, "vec2", "u_camera"));

        assert!(references_uniform(
            "uniform float u_zoom",
            "float",
            "u_zoom"
        ));
    }

    #[test]
    fn the_canvas_rect_is_a_vec4_matched_by_its_whole_name() {
        for src in [
            "uniform vec4 u_canvas_rect;",
            "uniform highp vec4 u_canvas_rect;",
            "uniform vec4 u_tint, u_canvas_rect;",
            "uniform vec4 u_canvas_rect[1];",
        ] {
            assert!(references_uniform(src, "vec4", "u_canvas_rect"), "{src:?}");
        }
        for src in [
            "uniform vec2 u_canvas_rect;",
            "uniform vec4 u_canvas;",
            "uniform vec4 u_canvas_rect_inner;",
            "vec4 u_canvas_rect;",
        ] {
            assert!(!references_uniform(src, "vec4", "u_canvas_rect"), "{src:?}");
        }
    }

    #[test]
    fn a_uniform_declaration_may_separate_its_tokens_with_any_whitespace() {
        for src in [
            "uniform\tfloat\tu_time;",
            "uniform\nfloat\nu_time\n;",
            "uniform   float   u_time;",
            "  uniform float u_time ;",
            "uniform  highp\tfloat\n u_time;",
        ] {
            assert!(references_uniform(src, "float", "u_time"), "{src:?}");
        }
    }

    #[test]
    fn every_name_in_a_declarator_list_is_declared() {
        let src = "uniform vec2 u_output_size, u_camera ,\n\tu_texture_size;";
        for name in ["u_output_size", "u_camera", "u_texture_size"] {
            assert!(references_uniform(src, "vec2", name), "{name}");
        }
        assert!(!references_uniform(src, "vec2", "u_camera_velocity"));
    }

    #[test]
    fn an_array_uniform_is_declared_by_its_name() {
        assert!(references_uniform(
            "uniform float u_time[2];",
            "float",
            "u_time"
        ));
        assert!(references_uniform(
            "uniform float u_time [2];",
            "float",
            "u_time"
        ));
        assert!(references_uniform(
            "uniform float u_phase[2], u_time;",
            "float",
            "u_time"
        ));
        assert!(references_uniform(
            "uniform float u_phase [ 2 ] , u_time;",
            "float",
            "u_time"
        ));
    }

    #[test]
    fn a_precision_qualifier_is_skipped_before_the_type() {
        for precision in ["lowp", "mediump", "highp"] {
            let src = format!("uniform {precision} float u_zoom;");
            assert!(references_uniform(&src, "float", "u_zoom"), "{src}");
        }
    }

    #[test]
    fn a_declarator_list_matches_by_the_whole_name() {
        let longer_first = "uniform vec2 u_camera_velocity, u_camera;";
        assert!(references_uniform(longer_first, "vec2", "u_camera"));
        let longer_only = "uniform vec2 u_offset, u_camera_velocity;";
        assert!(!references_uniform(longer_only, "vec2", "u_camera"));
        assert!(references_uniform(longer_only, "vec2", "u_camera_velocity"));
    }

    #[test]
    fn a_uniform_of_another_type_is_not_the_one_asked_for() {
        assert!(!references_uniform(
            "uniform vec3 u_camera;",
            "vec2",
            "u_camera"
        ));
        assert!(!references_uniform(
            "uniform vec2 u_offset, u_time;",
            "float",
            "u_time"
        ));
    }

    #[test]
    fn a_shader_with_uniform_in_a_comment_declares_its_uniforms() {
        let src = "// `tex` is the image; no alpha uniform is needed.\n\
                   precision highp float;\n\
                   uniform sampler2D tex;\n\
                   uniform vec2 u_camera;\n\
                   uniform vec2 u_output_size;\n";
        assert!(references_uniform(src, "sampler2D", "tex"));
        assert!(references_uniform(src, "vec2", "u_camera"));
        assert!(references_uniform(src, "vec2", "u_output_size"));
        assert!(!references_uniform(src, "float", "u_time"));
    }

    #[test]
    fn uniform_counts_only_as_a_whole_word() {
        assert!(!references_uniform(
            "myuniform float u_time;",
            "float",
            "u_time"
        ));
        assert!(!references_uniform(
            "uniformfloat u_time;",
            "float",
            "u_time"
        ));
    }

    #[test]
    fn an_array_size_left_open_ends_with_its_declaration() {
        let src = "uniform float a[2;\nfloat b[3], u_time;";
        assert!(!references_uniform(src, "float", "u_time"));
    }

    #[test]
    fn hostile_sources_read_without_panicking() {
        for src in [
            "",
            "uniform",
            "uniform float u_time[",
            "uniform float u_time[2",
            "é uniform ü float u_time;",
            "uniformé float u_time;",
            "éuniform float u_time;",
            "uniform\u{2003}float\u{2003}u_time;",
            "uniform float 名前, u_time;",
            "uniform float u_time[名前], u_zoom;",
        ] {
            references_uniform(src, "float", "u_time");
            references_uniform(src, "float", "u_zoom");
        }
    }

    proptest::proptest! {
        #[test]
        fn any_source_reads_without_panicking(src in proptest::prelude::any::<String>()) {
            references_uniform(&src, "float", "u_time");
            references_velocity(&src);
        }

        #[test]
        fn token_soup_reads_without_panicking(
            parts in proptest::collection::vec(
                proptest::sample::select(vec![
                    "uniform", " ", "\t", "\n", "float", "vec2", "highp", "u_time",
                    "u_camera", "[", "]", ",", ";", "2", "é", "名", "//", "\u{2003}",
                ]),
                0..64,
            )
        ) {
            let src = parts.concat();
            references_uniform(&src, "float", "u_time");
            references_uniform(&src, "vec2", "u_camera");
        }
    }

    fn dot() -> Option<Size<f64, Logical>> {
        Some(Size::from((DOT_GRID_PERIOD, DOT_GRID_PERIOD)))
    }

    fn upload_x(camera_x: f64, period: Option<Size<f64, Logical>>) -> f32 {
        shader_camera(Point::from((camera_x, 0.0)), period).0
    }

    #[test]
    fn a_camera_within_the_f32_whole_range_uploads_raw() {
        for v in [
            0.0,
            37.0,
            -37.0,
            79.5,
            -0.3,
            80.0,
            -160.0,
            1234.75,
            -8_388_607.5,
            F32_WHOLE_LIMIT,
            -F32_WHOLE_LIMIT,
        ] {
            assert_eq!(upload_x(v, dot()).to_bits(), (v as f32).to_bits(), "{v}");
        }
    }

    #[test]
    fn a_far_camera_uploads_its_exact_phase_in_the_period() {
        let cases = [
            (F32_WHOLE_LIMIT, &[1.0, 37.0, 79.0, 37.25, 0.5][..]),
            (1e9, &[1.0, 37.0, 79.0, 37.25, 0.5]),
            (1e12, &[1.0, 37.0, 79.0, 37.25, 0.5]),
            (3e12, &[1.0, 37.0, 79.0, 37.25]),
            (4e15, &[1.0, 37.0, 79.0, 37.5]),
            (9e15, &[1.0, 37.0, 79.0]),
        ];
        for (base, phases) in cases {
            for sign in [1.0, -1.0] {
                let start = (sign * base / DOT_GRID_PERIOD).round() * DOT_GRID_PERIOD
                    + sign * 3.0 * DOT_GRID_PERIOD;
                for &phase in phases {
                    let v = start + phase;
                    assert_eq!(v - start, phase, "test setup: {v} holds its phase");
                    let up = f64::from(upload_x(v, dot()));
                    assert_eq!(up, phase, "{v}");
                    assert_eq!((v - up).rem_euclid(DOT_GRID_PERIOD), 0.0, "{v}");
                }
            }
        }
    }

    #[test]
    fn a_far_multiple_of_the_period_uploads_zero() {
        for v in [
            80.0 * 1e10,
            -80.0 * 1e10,
            80.0 * 209_716.0,
            -80.0 * 209_716.0,
        ] {
            assert_eq!(upload_x(v, dot()).to_bits(), 0.0f32.to_bits(), "{v}");
        }
    }

    #[test]
    fn a_remainder_rounding_up_to_the_period_uploads_zero() {
        let v = 80.0 * 419_431.0 - 2f64.powi(-25);
        assert!(v.rem_euclid(DOT_GRID_PERIOD) < DOT_GRID_PERIOD);
        assert_eq!(v.rem_euclid(DOT_GRID_PERIOD) as f32, 80.0);
        assert_eq!(upload_x(v, dot()).to_bits(), 0.0f32.to_bits());
    }

    #[test]
    fn each_axis_is_reduced_by_its_own_period() {
        let period = Some(tile_camera_period(37.0, 23.0));
        let camera = Point::from((74.0 * 1e10 + 29.0, -(46.0 * 1e10) + 17.0));
        assert_eq!(shader_camera(camera, period), (29.0, 17.0));
    }

    #[test]
    fn without_a_period_the_upload_is_raw_at_any_distance() {
        for v in [37.0, 3e12 + 37.0, -1e17, 1e24] {
            assert_eq!(upload_x(v, None).to_bits(), (v as f32).to_bits(), "{v}");
        }
    }

    #[test]
    fn a_non_finite_camera_uploads_without_panicking() {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            upload_x(v, dot());
            upload_x(v, None);
        }
    }

    #[test]
    fn the_hand_over_at_the_f32_limit_keeps_the_phase() {
        let under = 16_777_157.0;
        let over = 16_777_317.0;
        assert!(under <= F32_WHOLE_LIMIT && over > F32_WHOLE_LIMIT);
        assert_eq!(upload_x(under, dot()), 16_777_157.0);
        assert_eq!(f64::from(upload_x(under, dot())) % DOT_GRID_PERIOD, 37.0);
        assert_eq!(upload_x(over, dot()), 37.0);
    }

    #[test]
    fn the_dot_grid_period_is_its_glsl_spacing() {
        let src = asciiwm::config::DEFAULT_SHADER;
        assert!(
            src.contains(&format!("const float DOT_SPACING = {DOT_GRID_PERIOD:.1};")),
            "DOT_SPACING in dot_grid.glsl is DOT_GRID_PERIOD"
        );
        let reduced = src.matches("mod(u_camera, DOT_SPACING)").count();
        assert_eq!(reduced, 1);
        assert_eq!(
            src.matches("u_camera").count(),
            1 + reduced,
            "the declaration and the reduction are the only uses"
        );
        assert_eq!(shader_camera_period(src), dot());
    }

    #[test]
    fn twice_the_tile_size_is_a_period_of_the_tile_shader() {
        let src = include_str!("../shaders/tile_bg.glsl");
        let plain = src.matches("mod(u_camera, u_tile_size)").count();
        let mirrored = src.matches("mod(u_camera, 2.0 * u_tile_size)").count();
        assert_eq!((plain, mirrored), (1, 1));
        assert_eq!(
            src.matches("u_camera").count(),
            1 + plain + mirrored,
            "the declaration and the two reductions are the only uses"
        );
        assert_eq!(tile_camera_period(37.0, 23.0), Size::from((74.0, 46.0)));
    }

    #[test]
    fn a_recoloured_dot_grid_keeps_its_period() {
        let black = include_str!("../../extras/wallpapers/dot_grid.glsl");
        assert_ne!(black, asciiwm::config::DEFAULT_SHADER);
        assert_eq!(
            shader_camera_period(black),
            Some(Size::from((DOT_GRID_PERIOD, DOT_GRID_PERIOD)))
        );
        let respaced = black
            .replace("vec4 BG_COLOR =", "vec4 BG_COLOR  =")
            .replace("DOT_COLOR = ", "DOT_COLOR=");
        assert_eq!(
            shader_camera_period(&respaced),
            Some(Size::from((DOT_GRID_PERIOD, DOT_GRID_PERIOD)))
        );
        let wider = black.replace("80.0", "64.0");
        assert_eq!(shader_camera_period(&wider), None);
    }

    #[test]
    fn a_custom_shader_has_no_known_period() {
        let custom = asciiwm::config::DEFAULT_SHADER.replace("80.0", "64.0");
        assert_eq!(shader_camera_period(&custom), None);
        assert_eq!(shader_camera_period("void main() {}"), None);
    }

    #[test]
    fn cover_sampled_rect_matches_output_aspect() {
        let src = wallpaper_cover_src(1234, 5678, out(1920, 1080));
        let sampled_aspect = src.size.w / src.size.h;
        assert!((sampled_aspect - 1920.0 / 1080.0).abs() < 1e-6);
    }
}
