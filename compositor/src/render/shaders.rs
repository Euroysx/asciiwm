use std::borrow::Cow;

use asciiwm::config::AsciiInk;
use smithay::backend::renderer::{
    element::{Element, Kind, utils::RescaleRenderElement},
    gles::{
        GlesPixelProgram, GlesRenderer, GlesTexProgram, Uniform, UniformName, UniformType,
        element::PixelShaderElement,
    },
};
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale, Size};

use super::bridge::GlesBridge;
use super::elements::{OutputRenderElements, corner_round_rect, painted_rect};
use super::renderer::AsciiRenderer;

pub(crate) const BG_UNIFORMS: &[UniformName<'static>] = &[
    UniformName {
        name: Cow::Borrowed("u_camera"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: Cow::Borrowed("u_time"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_zoom"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_camera_velocity"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: Cow::Borrowed("u_zoom_velocity"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_canvas_rect"),
        type_: UniformType::_4f,
    },
];

const SHADOW_SHADER_SRC: &str = include_str!("../shaders/shadow.glsl");

pub(super) const SHADOW_UNIFORMS: &[UniformName<'static>] = &[
    UniformName {
        name: Cow::Borrowed("u_window_rect"),
        type_: UniformType::_4f,
    },
    UniformName {
        name: Cow::Borrowed("u_radius"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_color"),
        type_: UniformType::_4f,
    },
    UniformName {
        name: Cow::Borrowed("u_corner_radius"),
        type_: UniformType::_1f,
    },
];

pub fn compile_shadow_shader(renderer: &mut GlesRenderer) -> Option<GlesPixelProgram> {
    match renderer.compile_custom_pixel_shader(SHADOW_SHADER_SRC, SHADOW_UNIFORMS) {
        Ok(shader) => Some(shader),
        Err(e) => {
            tracing::error!("Failed to compile shadow shader: {e}");
            None
        }
    }
}

pub type ShadowPhysKey = [i32; 8];

fn outer_corner_radius(inner: f32, border_width: f32) -> f32 {
    if inner > 0.0 {
        inner + border_width
    } else {
        0.0
    }
}

fn shadow_uniforms_precise(
    inner_logical: Rectangle<f64, Logical>,
    border_width_logical: i32,
    shadow_area: Rectangle<i32, Logical>,
    output_scale: Scale<f64>,
    zoom: f64,
    shadow_radius: f32,
    inner_radius_phys: f32,
) -> (Vec<Uniform<'static>>, ShadowPhysKey) {
    use asciiwm::config::DecorationConfig;
    let sc = DecorationConfig::SHADOW_COLOR;
    let zoom_scale = Scale::from(zoom);

    let body_post = ring_outer_rect(inner_logical, border_width_logical, output_scale, zoom);
    let corner_radius_phys = ring_outer_radius(
        inner_radius_phys,
        border_width_logical,
        output_scale.x * zoom,
    );

    let shadow_pre: Rectangle<i32, Physical> = shadow_area.to_physical_precise_round(output_scale);
    let shadow_post: Rectangle<i32, Physical> =
        shadow_pre.to_f64().upscale(zoom_scale).to_i32_round();

    let phys_w = shadow_post.size.w.max(1) as f64;
    let phys_h = shadow_post.size.h.max(1) as f64;
    let logical_w = shadow_area.size.w.max(1) as f64;
    let logical_h = shadow_area.size.h.max(1) as f64;
    let px = phys_w / logical_w;
    let py = phys_h / logical_h;

    let hole_x = (body_post.loc.x - shadow_post.loc.x) as f64 / px;
    let hole_y = (body_post.loc.y - shadow_post.loc.y) as f64 / py;
    let hole_w = body_post.size.w as f64 / px;
    let hole_h = body_post.size.h as f64 / py;

    let corner_logical = corner_radius_phys as f64 / px;

    let uniforms = vec![
        Uniform::new(
            "u_window_rect",
            (hole_x as f32, hole_y as f32, hole_w as f32, hole_h as f32),
        ),
        Uniform::new("u_radius", shadow_radius),
        Uniform::new(
            "u_color",
            (
                sc[0] as f32 / 255.0,
                sc[1] as f32 / 255.0,
                sc[2] as f32 / 255.0,
                sc[3] as f32 / 255.0,
            ),
        ),
        Uniform::new("u_corner_radius", corner_logical as f32),
    ];

    let key: ShadowPhysKey = [
        body_post.loc.x,
        body_post.loc.y,
        body_post.loc.x + body_post.size.w,
        body_post.loc.y + body_post.size.h,
        shadow_post.loc.x,
        shadow_post.loc.y,
        shadow_post.size.w,
        shadow_post.size.h,
    ];

    (uniforms, key)
}

fn shadow_area_for(
    inner_logical: Rectangle<f64, Logical>,
    border_width_logical: i32,
) -> Rectangle<i32, Logical> {
    let bw = border_width_logical as f64;
    let body_logical: Rectangle<f64, Logical> = Rectangle::new(
        (inner_logical.loc.x - bw, inner_logical.loc.y - bw).into(),
        (
            inner_logical.size.w + 2.0 * bw,
            inner_logical.size.h + 2.0 * bw,
        )
            .into(),
    );
    let pad = asciiwm::config::DecorationConfig::SHADOW_RADIUS.ceil() as i32;
    let body_x = body_logical.loc.x.round() as i32;
    let body_y = body_logical.loc.y.round() as i32;
    let body_w = body_logical.size.w.round() as i32;
    let body_h = body_logical.size.h.round() as i32;
    Rectangle::new(
        Point::<i32, Logical>::from((body_x - pad, body_y - pad)),
        Size::<i32, Logical>::from((body_w + 2 * pad, body_h + 2 * pad)),
    )
}

fn stroke_px(border_width_logical: i32, total_scale: f64) -> f32 {
    ((border_width_logical as f64) * total_scale)
        .round()
        .max(1.0) as f32
}

fn border_area_for(
    inner_logical: Rectangle<f64, Logical>,
    border_width_logical: i32,
    total_scale: f64,
) -> (Rectangle<i32, Logical>, f32) {
    let inner_x = inner_logical.loc.x.round() as i32;
    let inner_y = inner_logical.loc.y.round() as i32;
    let inner_w = inner_logical.size.w.round() as i32;
    let inner_h = inner_logical.size.h.round() as i32;
    let border_w_phys = stroke_px(border_width_logical, total_scale);
    let pad = (((border_w_phys as f64) + 1.0) / total_scale).ceil() as i32;
    (
        Rectangle::new(
            Point::<i32, Logical>::from((inner_x - pad, inner_y - pad)),
            Size::<i32, Logical>::from((inner_w + 2 * pad, inner_h + 2 * pad)),
        ),
        border_w_phys,
    )
}

pub(super) fn bake_shadow_element(
    shader: &GlesPixelProgram,
    inner_logical: Rectangle<f64, Logical>,
    border_width_logical: i32,
    inner_radius_logical: f32,
    output_scale: Scale<f64>,
) -> (PixelShaderElement, Rectangle<i32, Logical>) {
    let shadow_radius = asciiwm::config::DecorationConfig::SHADOW_RADIUS;
    let shadow_area = shadow_area_for(inner_logical, border_width_logical);
    let (uniforms, _key) = shadow_uniforms_precise(
        inner_logical,
        border_width_logical,
        shadow_area,
        output_scale,
        1.0,
        shadow_radius,
        inner_radius_logical * output_scale.x as f32,
    );
    (
        PixelShaderElement::new(
            shader.clone(),
            shadow_area,
            None,
            1.0,
            uniforms,
            Kind::Unspecified,
        ),
        shadow_area,
    )
}

pub(super) fn bake_border_element(
    shader: &GlesPixelProgram,
    inner_logical: Rectangle<f64, Logical>,
    inner_radius_logical: f32,
    border_width_logical: i32,
    color: [u8; 4],
    focused: bool,
    output_scale: Scale<f64>,
) -> Option<(PixelShaderElement, Rectangle<i32, Logical>)> {
    if border_width_logical <= 0 {
        return None;
    }
    let (border_area, border_w_phys) =
        border_area_for(inner_logical, border_width_logical, output_scale.x);
    let (uniforms, _key) = border_uniforms_precise(
        inner_logical,
        border_area,
        output_scale,
        1.0,
        inner_radius_logical * output_scale.x as f32,
        border_w_phys,
        color,
        focused,
    );
    Some((
        PixelShaderElement::new(
            shader.clone(),
            border_area,
            None,
            1.0,
            uniforms,
            Kind::Unspecified,
        ),
        border_area,
    ))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_shadow_element<R: AsciiRenderer>(
    target: &mut Vec<OutputRenderElements<R>>,
    cache: &mut std::collections::HashMap<
        crate::decorations::DecorationKey,
        crate::state::ShadowCacheEntry,
    >,
    surface_id: crate::decorations::DecorationKey,
    shader: &GlesPixelProgram,
    inner_logical: Rectangle<f64, Logical>,
    border_width_logical: i32,
    inner_radius_logical: f32,
    opacity: f64,
    output_scale: Scale<f64>,
    zoom: f64,
    animation: Option<super::WindowRenderAnimation>,
) {
    use asciiwm::config::DecorationConfig;
    let shadow_radius = DecorationConfig::SHADOW_RADIUS;
    let shadow_area = shadow_area_for(inner_logical, border_width_logical);

    let inner_r_phys = inner_radius_logical * output_scale.x as f32 * zoom as f32;
    let (fresh_uniforms, fresh_key) = shadow_uniforms_precise(
        inner_logical,
        border_width_logical,
        shadow_area,
        output_scale,
        zoom,
        shadow_radius,
        inner_r_phys,
    );

    if cache
        .get(&surface_id)
        .is_some_and(|(elem, _)| (elem.alpha() - opacity as f32).abs() > f32::EPSILON)
    {
        cache.remove(&surface_id);
    }

    let (elem, cached_key) = cache.entry(surface_id).or_insert_with(|| {
        let elem = PixelShaderElement::new(
            shader.clone(),
            shadow_area,
            None,
            opacity as f32,
            fresh_uniforms.clone(),
            Kind::Unspecified,
        );
        (elem, Some(fresh_key))
    });

    if *cached_key != Some(fresh_key) {
        *cached_key = Some(fresh_key);
        elem.update_uniforms(fresh_uniforms);
    }
    elem.resize(shadow_area, None);
    let elem = super::Nudged::new(GlesBridge(RescaleRenderElement::from_element(
        elem.clone(),
        Point::<i32, Physical>::from((0, 0)),
        zoom,
    )));
    if let Some(animation) = animation {
        target.push(OutputRenderElements::AnimatedChrome(
            super::WindowTransformElement::new(
                elem,
                animation.origin,
                animation.offset,
                animation.scale,
            ),
        ));
    } else {
        target.push(OutputRenderElements::Chrome(elem));
    }
}

const BORDER_SHADER_SRC: &str = include_str!("../shaders/border.glsl");

pub(super) const BORDER_UNIFORMS: &[UniformName<'static>] = &[
    UniformName {
        name: Cow::Borrowed("u_inner_rect"),
        type_: UniformType::_4f,
    },
    UniformName {
        name: Cow::Borrowed("u_inner_radius"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_border_width"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_outer_radius"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_aa_scale"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_color"),
        type_: UniformType::_4f,
    },
];

pub fn compile_border_shader(renderer: &mut GlesRenderer) -> Option<GlesPixelProgram> {
    match renderer.compile_custom_pixel_shader(BORDER_SHADER_SRC, BORDER_UNIFORMS) {
        Ok(shader) => Some(shader),
        Err(e) => {
            tracing::error!("Failed to compile border shader: {e}");
            None
        }
    }
}

pub type BorderPhysKey = [i32; 11];

pub(super) fn ring_inner_rect(
    inner_logical: Rectangle<f64, Logical>,
    output_scale: Scale<f64>,
    zoom: f64,
) -> Rectangle<i32, Physical> {
    corner_round_rect(
        painted_rect(inner_logical, output_scale).to_f64(),
        Scale::from(zoom),
    )
}

fn ring_outer_rect(
    inner_logical: Rectangle<f64, Logical>,
    border_width_logical: i32,
    output_scale: Scale<f64>,
    zoom: f64,
) -> Rectangle<i32, Physical> {
    let mut rect = ring_inner_rect(inner_logical, output_scale, zoom);
    if border_width_logical > 0 {
        let px = stroke_px(border_width_logical, output_scale.x * zoom) as i32;
        rect.loc -= Point::from((px, px));
        rect.size += Size::from((2 * px, 2 * px));
    }
    rect
}

fn ring_outer_radius(inner_radius_phys: f32, border_width_logical: i32, total_scale: f64) -> f32 {
    if border_width_logical > 0 {
        outer_corner_radius(
            inner_radius_phys,
            stroke_px(border_width_logical, total_scale),
        )
    } else {
        inner_radius_phys
    }
}

#[allow(clippy::too_many_arguments)]
fn border_uniforms_precise(
    inner_logical: Rectangle<f64, Logical>,
    border_area: Rectangle<i32, Logical>,
    output_scale: Scale<f64>,
    zoom: f64,
    inner_radius_phys: f32,
    border_width_phys: f32,
    color: [u8; 4],
    focused: bool,
) -> (Vec<Uniform<'static>>, BorderPhysKey) {
    let zoom_scale = Scale::from(zoom);

    let inner_post = ring_inner_rect(inner_logical, output_scale, zoom);
    let border_pre: Rectangle<i32, Physical> = border_area.to_physical_precise_round(output_scale);
    let border_post: Rectangle<i32, Physical> =
        border_pre.to_f64().upscale(zoom_scale).to_i32_round();

    let phys_w = border_post.size.w.max(1) as f64;
    let phys_h = border_post.size.h.max(1) as f64;
    let logical_w = border_area.size.w.max(1) as f64;
    let logical_h = border_area.size.h.max(1) as f64;
    let px = phys_w / logical_w;
    let py = phys_h / logical_h;

    let inner_x = (inner_post.loc.x - border_post.loc.x) as f64 / px;
    let inner_y = (inner_post.loc.y - border_post.loc.y) as f64 / py;
    let inner_w = inner_post.size.w as f64 / px;
    let inner_h = inner_post.size.h as f64 / py;
    let inner_r_logical = inner_radius_phys as f64 / px;
    let border_w_logical = border_width_phys as f64 / px;

    let uniforms = vec![
        Uniform::new(
            "u_inner_rect",
            (
                inner_x as f32,
                inner_y as f32,
                inner_w as f32,
                inner_h as f32,
            ),
        ),
        Uniform::new("u_inner_radius", inner_r_logical as f32),
        Uniform::new("u_border_width", border_w_logical as f32),
        Uniform::new(
            "u_outer_radius",
            outer_corner_radius(inner_r_logical as f32, border_w_logical as f32),
        ),
        Uniform::new("u_aa_scale", px as f32),
        Uniform::new(
            "u_color",
            (
                color[0] as f32 / 255.0,
                color[1] as f32 / 255.0,
                color[2] as f32 / 255.0,
                color[3] as f32 / 255.0,
            ),
        ),
    ];

    let key: BorderPhysKey = [
        inner_post.loc.x,
        inner_post.loc.y,
        inner_post.loc.x + inner_post.size.w,
        inner_post.loc.y + inner_post.size.h,
        border_post.loc.x,
        border_post.loc.y,
        border_post.size.w,
        border_post.size.h,
        border_width_phys.round() as i32,
        focused as i32,
        inner_radius_phys.to_bits() as i32,
    ];

    (uniforms, key)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_border_element<R: AsciiRenderer>(
    target: &mut Vec<OutputRenderElements<R>>,
    cache: &mut std::collections::HashMap<
        crate::decorations::DecorationKey,
        crate::state::BorderCacheEntry,
    >,
    surface_id: crate::decorations::DecorationKey,
    shader: &GlesPixelProgram,
    inner_logical: Rectangle<f64, Logical>,
    inner_radius_logical: f32,
    border_width_logical: i32,
    color: [u8; 4],
    focused: bool,
    opacity: f64,
    output_scale: Scale<f64>,
    zoom: f64,
    animation: Option<super::WindowRenderAnimation>,
) {
    if border_width_logical <= 0 {
        return;
    }
    let (border_area, border_w_phys) =
        border_area_for(inner_logical, border_width_logical, output_scale.x * zoom);

    let inner_r_phys = inner_radius_logical * output_scale.x as f32 * zoom as f32;

    let (fresh_uniforms, fresh_key) = border_uniforms_precise(
        inner_logical,
        border_area,
        output_scale,
        zoom,
        inner_r_phys,
        border_w_phys,
        color,
        focused,
    );

    if cache
        .get(&surface_id)
        .is_some_and(|(elem, _)| (elem.alpha() - opacity as f32).abs() > f32::EPSILON)
    {
        cache.remove(&surface_id);
    }

    let (elem, cached_key) = cache.entry(surface_id).or_insert_with(|| {
        let elem = PixelShaderElement::new(
            shader.clone(),
            border_area,
            None,
            opacity as f32,
            fresh_uniforms.clone(),
            Kind::Unspecified,
        );
        (elem, Some(fresh_key))
    });

    if *cached_key != Some(fresh_key) {
        *cached_key = Some(fresh_key);
        elem.update_uniforms(fresh_uniforms);
    }
    elem.resize(border_area, None);
    let elem = super::Nudged::new(GlesBridge(RescaleRenderElement::from_element(
        elem.clone(),
        Point::<i32, Physical>::from((0, 0)),
        zoom,
    )));
    if let Some(animation) = animation {
        target.push(OutputRenderElements::AnimatedChrome(
            super::WindowTransformElement::new(
                elem,
                animation.origin,
                animation.offset,
                animation.scale,
            ),
        ));
    } else {
        target.push(OutputRenderElements::Chrome(elem));
    }
}

const FILL_SHADER_SRC: &str = include_str!("../shaders/fill.glsl");

pub(super) const FILL_UNIFORMS: &[UniformName<'static>] = &[
    UniformName {
        name: Cow::Borrowed("u_corner_radius"),
        type_: UniformType::_4f,
    },
    UniformName {
        name: Cow::Borrowed("u_aa_scale"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_color"),
        type_: UniformType::_4f,
    },
];

pub fn compile_fill_shader(renderer: &mut GlesRenderer) -> Option<GlesPixelProgram> {
    match renderer.compile_custom_pixel_shader(FILL_SHADER_SRC, FILL_UNIFORMS) {
        Ok(shader) => Some(shader),
        Err(e) => {
            tracing::error!("Failed to compile fill shader: {e}");
            None
        }
    }
}

pub type FillKey = (Size<i32, Logical>, [u32; 4], [u8; 4], u32, u32);

pub type FillCacheEntry = (PixelShaderElement, FillKey);

pub(super) fn fill_element(
    slot: &mut Option<FillCacheEntry>,
    shader: &GlesPixelProgram,
    size: Size<i32, Logical>,
    radii: [f32; 4],
    color: [u8; 4],
    alpha: f32,
    aa_scale: f32,
) -> PixelShaderElement {
    let max_r = (size.w.min(size.h) as f32 * 0.5).max(0.0);
    let radii = radii.map(|r| r.clamp(0.0, max_r));
    let key: FillKey = (
        size,
        radii.map(f32::to_bits),
        color,
        aa_scale.to_bits(),
        alpha.to_bits(),
    );
    if let Some((elem, cached)) = slot
        && *cached == key
    {
        return elem.clone();
    }
    let a = color[3] as f32 / 255.0;
    let channel = |c: u8| c as f32 / 255.0 * a;
    let uniforms = vec![
        Uniform::new("u_corner_radius", (radii[0], radii[1], radii[2], radii[3])),
        Uniform::new("u_aa_scale", aa_scale),
        Uniform::new(
            "u_color",
            (channel(color[0]), channel(color[1]), channel(color[2]), a),
        ),
    ];
    let elem = PixelShaderElement::new(
        shader.clone(),
        Rectangle::from_size(size),
        None,
        alpha,
        uniforms,
        Kind::Unspecified,
    );
    *slot = Some((elem.clone(), key));
    elem
}

const CORNER_CLIP_SRC: &str = include_str!("../shaders/corner_clip.glsl");

pub(super) const CORNER_CLIP_UNIFORMS: &[UniformName<'static>] = &[
    UniformName {
        name: Cow::Borrowed("aa_scale"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("geo_size"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: Cow::Borrowed("corner_radius"),
        type_: UniformType::_4f,
    },
    UniformName {
        name: Cow::Borrowed("input_to_geo"),
        type_: UniformType::Matrix3x3,
    },
    UniformName {
        name: Cow::Borrowed("sample_bounds"),
        type_: UniformType::_4f,
    },
];

pub fn compile_corner_clip_shader(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    match renderer.compile_custom_texture_shader(CORNER_CLIP_SRC, CORNER_CLIP_UNIFORMS) {
        Ok(shader) => Some(shader),
        Err(e) => {
            tracing::error!("Failed to compile corner clip shader: {e}");
            None
        }
    }
}

pub fn compile_ascii_clip_shader(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    let src = CORNER_CLIP_SRC.replacen("//_DEFINES_", "//_DEFINES_\n#define ASCII", 1);
    let uniforms: Vec<_> = CORNER_CLIP_UNIFORMS
        .iter()
        .cloned()
        .chain(["ascii_light", "ascii_dark"].map(|name| UniformName {
            name: Cow::Borrowed(name),
            type_: UniformType::_4f,
        }))
        .collect();
    match renderer.compile_custom_texture_shader(&src, &uniforms) {
        Ok(shader) => Some(shader),
        Err(e) => {
            tracing::error!("Failed to compile ASCII app shader: {e}");
            None
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ClipProgram {
    pub program: GlesTexProgram,
    pub ink: Option<AsciiInk>,
}

impl ClipProgram {
    pub fn plain(program: &GlesTexProgram) -> Self {
        Self {
            program: program.clone(),
            ink: None,
        }
    }

    pub fn uniforms(&self, mut clip: Vec<Uniform<'static>>) -> Vec<Uniform<'static>> {
        if let Some(ink) = self.ink {
            let rgba = |c: [u8; 4]| {
                let [r, g, b, _] = c.map(|v| f32::from(v) / 255.0);
                (r, g, b, ink.strength)
            };
            clip.push(Uniform::new("ascii_light", rgba(ink.light)));
            clip.push(Uniform::new("ascii_dark", rgba(ink.dark)));
        }
        clip
    }
}

const TILE_BG_SRC: &str = include_str!("../shaders/tile_bg.glsl");

pub(super) const TILE_BG_UNIFORMS: &[UniformName<'static>] = &[
    UniformName {
        name: Cow::Borrowed("u_camera"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: Cow::Borrowed("u_tile_size"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: Cow::Borrowed("u_output_size"),
        type_: UniformType::_2f,
    },
];

pub(super) fn compile_tile_bg_shader(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    match renderer.compile_custom_texture_shader(TILE_BG_SRC, TILE_BG_UNIFORMS) {
        Ok(shader) => Some(shader),
        Err(e) => {
            tracing::error!("Failed to compile tile background shader: {e}");
            None
        }
    }
}

pub(super) fn compile_tile_bg_mirror_shader(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    let src = format!("#define MIRROR\n{TILE_BG_SRC}");
    match renderer.compile_custom_texture_shader(&src, TILE_BG_UNIFORMS) {
        Ok(shader) => Some(shader),
        Err(e) => {
            tracing::error!("Failed to compile mirror tile background shader: {e}");
            None
        }
    }
}

const WALLPAPER_BG_SRC: &str = include_str!("../shaders/wallpaper_bg.glsl");

pub(super) fn compile_wallpaper_bg_shader(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    match renderer.compile_custom_texture_shader(WALLPAPER_BG_SRC, &[]) {
        Ok(shader) => Some(shader),
        Err(e) => {
            tracing::error!("Failed to compile wallpaper background shader: {e}");
            None
        }
    }
}

pub(crate) const BG_TEX_UNIFORMS: &[UniformName<'static>] = &[
    UniformName {
        name: Cow::Borrowed("u_camera"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: Cow::Borrowed("u_time"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_zoom"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_output_size"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: Cow::Borrowed("u_texture_size"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: Cow::Borrowed("u_camera_velocity"),
        type_: UniformType::_2f,
    },
    UniformName {
        name: Cow::Borrowed("u_zoom_velocity"),
        type_: UniformType::_1f,
    },
    UniformName {
        name: Cow::Borrowed("u_canvas_rect"),
        type_: UniformType::_4f,
    },
];

pub(super) fn compile_textured_bg_shader(
    renderer: &mut GlesRenderer,
    src: &str,
) -> Result<GlesTexProgram, String> {
    renderer
        .compile_custom_texture_shader(src, BG_TEX_UNIFORMS)
        .map_err(|e| format!("compile error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outer_corner_radius_only_grows_a_rounded_corner() {
        assert_eq!(outer_corner_radius(0.0, 2.0), 0.0);
        assert_eq!(outer_corner_radius(10.0, 2.0), 12.0);
        assert_eq!(outer_corner_radius(1.0, 0.0), 1.0);
        assert_eq!(outer_corner_radius(-1.0, 2.0), 0.0);
    }

    const EDGE_SLACK: f64 = 0.01;

    fn position() -> impl proptest::strategy::Strategy<Value = f64> {
        use proptest::strategy::Strategy;
        proptest::prop_oneof![
            (-100..100i32).prop_map(f64::from),
            (-8000..8000i32).prop_map(|n| f64::from(n) / 4.0),
            -2000.0..2000.0f64,
        ]
    }

    fn uniform(uniforms: &[Uniform<'static>], name: &str) -> [f64; 4] {
        use smithay::backend::renderer::gles::UniformValue;
        match uniforms.iter().find(|u| u.name == name).map(|u| &u.value) {
            Some(UniformValue::_1f(a)) => [f64::from(*a); 4],
            Some(UniformValue::_4f(a, b, c, d)) => [a, b, c, d].map(|v| f64::from(*v)),
            other => panic!("{name}: {other:?}"),
        }
    }

    fn drawn(
        area: Rectangle<i32, Logical>,
        scale: Scale<f64>,
        zoom: f64,
    ) -> Rectangle<i32, Physical> {
        area.to_physical_precise_round::<f64, i32>(scale)
            .to_f64()
            .upscale(Scale::from(zoom))
            .to_i32_round()
    }

    fn on_screen(
        rect: [f64; 4],
        area: Rectangle<i32, Logical>,
        scale: Scale<f64>,
        zoom: f64,
    ) -> [f64; 4] {
        let drawn = drawn(area, scale, zoom);
        let px = f64::from(drawn.size.w) / f64::from(area.size.w);
        let py = f64::from(drawn.size.h) / f64::from(area.size.h);
        let (x, y) = (f64::from(drawn.loc.x), f64::from(drawn.loc.y));
        [
            x + rect[0] * px,
            y + rect[1] * py,
            x + (rect[0] + rect[2]) * px,
            y + (rect[1] + rect[3]) * py,
        ]
    }

    proptest::proptest! {
        #[test]
        fn the_shadows_hole_is_the_rings_outer_rect_and_radius(
            x in position(),
            y in position(),
            size in (1..1200i32, 1..1200i32),
            border_width in 0..8i32,
            corner_radius in 0..24i32,
            scale_120 in 120..=360u32,
            zoom in 0.1..4.0f64,
        ) {
            let scale = Scale::from(f64::from(scale_120) / 120.0);
            let inner = Rectangle::new(
                Point::from((x, y)),
                Size::from((f64::from(size.0), f64::from(size.1))),
            );
            let inner_radius = (f64::from(corner_radius) * scale.x * zoom) as f32;
            let area = shadow_area_for(inner, border_width);
            let (shadow, _) =
                shadow_uniforms_precise(inner, border_width, area, scale, zoom, 14.0, inner_radius);
            let hole = on_screen(uniform(&shadow, "u_window_rect"), area, scale, zoom);
            let hole_radius = uniform(&shadow, "u_corner_radius")[0]
                * f64::from(drawn(area, scale, zoom).size.w)
                / f64::from(area.size.w);

            let (ring, ring_radius) = if border_width > 0 {
                let (area, stroke) = border_area_for(inner, border_width, scale.x * zoom);
                let (border, _) = border_uniforms_precise(
                    inner, area, scale, zoom, inner_radius, stroke, [0; 4], false,
                );
                let edges = on_screen(uniform(&border, "u_inner_rect"), area, scale, zoom);
                let px = uniform(&border, "u_aa_scale")[0];
                let width = uniform(&border, "u_border_width")[0] * px;
                (
                    [edges[0] - width, edges[1] - width, edges[2] + width, edges[3] + width],
                    uniform(&border, "u_outer_radius")[0] * px,
                )
            } else {
                let rect = ring_inner_rect(inner, scale, zoom);
                (
                    [rect.loc.x, rect.loc.y, rect.loc.x + rect.size.w, rect.loc.y + rect.size.h]
                        .map(f64::from),
                    f64::from(inner_radius),
                )
            };
            proptest::prop_assume!(ring[2] > ring[0] && ring[3] > ring[1]);
            proptest::prop_assert!(
                (hole_radius - ring_radius).abs() < EDGE_SLACK,
                "the hole's corner radius is {hole_radius} px, the ring's outer radius {ring_radius} px"
            );

            for (edge, hole, ring) in ["left", "top", "right", "bottom"]
                .into_iter()
                .zip(hole)
                .zip(ring)
                .map(|((e, h), r)| (e, h, r))
            {
                proptest::prop_assert!(
                    (hole - ring).abs() < EDGE_SLACK,
                    "{edge}: the hole's edge is at {hole}, the ring's outer edge at {ring}"
                );
            }
        }
    }
}
