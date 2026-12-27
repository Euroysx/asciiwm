use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::utils::{Relocate, RelocateRenderElement};
use smithay::backend::renderer::element::{Element, Id, Kind, RenderElement};
use smithay::backend::renderer::gles::{
    GlesError, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName, UniformType,
};
use smithay::backend::renderer::utils::{CommitCounter, DamageBag};
use smithay::output::Output;
use smithay::utils::{Buffer, Logical, Physical, Point, Rectangle, Size, Transform};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use super::OutputRenderElements;
use super::bridge::GlesBridge;
use super::renderer::AsciiRenderer;

static BLUR_DOWN_SRC: &str = include_str!("../shaders/blur_down.glsl");
static BLUR_UP_SRC: &str = include_str!("../shaders/blur_up.glsl");

struct BackdropFingerprint {
    hash: u64,
    occluded_by_lower: bool,
}

fn backdrop_fingerprint<'a>(
    lower: impl Iterator<Item = (&'a Id, CommitCounter, Rectangle<i32, Physical>)>,
    background: impl ExactSizeIterator<Item = (&'a Id, CommitCounter)>,
    window_rect: Rectangle<i32, Physical>,
    pad: i32,
    region_rects: Option<&[Rectangle<i32, Physical>]>,
) -> BackdropFingerprint {
    let capture = padded_rect(window_rect, pad);
    let mut hasher = DefaultHasher::new();
    let mut lower_count = 0usize;
    for (id, commit, geometry) in lower {
        if !geometry.overlaps(capture) {
            continue;
        }
        lower_count += 1;
        id.hash(&mut hasher);
        commit
            .distance(Some(CommitCounter::default()))
            .hash(&mut hasher);
    }
    lower_count.hash(&mut hasher);
    background.len().hash(&mut hasher);
    for (id, _commit) in background {
        id.hash(&mut hasher);
    }
    window_rect.loc.x.hash(&mut hasher);
    window_rect.loc.y.hash(&mut hasher);
    window_rect.size.w.hash(&mut hasher);
    window_rect.size.h.hash(&mut hasher);
    if let Some(rects) = region_rects {
        rects.len().hash(&mut hasher);
        for r in rects {
            r.loc.x.hash(&mut hasher);
            r.loc.y.hash(&mut hasher);
            r.size.w.hash(&mut hasher);
            r.size.h.hash(&mut hasher);
        }
    }
    BackdropFingerprint {
        hash: hasher.finish(),
        occluded_by_lower: lower_count > 0,
    }
}

fn background_signature<R: AsciiRenderer>(
    elements: &[OutputRenderElements<R>],
) -> Vec<(Id, CommitCounter)> {
    elements
        .iter()
        .map(|e| (e.id().clone(), e.current_commit()))
        .collect()
}

fn background_structure_changed(
    before: &[(Id, CommitCounter)],
    after: &[(Id, CommitCounter)],
) -> bool {
    before.len() != after.len() || before.iter().zip(after).any(|(a, b)| a.0 != b.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewStamp {
    pub camera: Point<f64, Logical>,
    pub zoom: f64,
    pub camera_velocity: Point<f64, Logical>,
    pub zoom_velocity: f64,
    pub canvas_rect: [f32; 4],
}

impl ViewStamp {
    fn never_captured() -> Self {
        Self {
            camera: Point::from((f64::NAN, f64::NAN)),
            zoom: f64::NAN,
            camera_velocity: Point::from((f64::NAN, f64::NAN)),
            zoom_velocity: f64::NAN,
            canvas_rect: [f32::NAN; 4],
        }
    }
}

fn pad_extent(win_size: Size<i32, Physical>, pad: i32) -> Size<i32, Physical> {
    (win_size.w + 2 * pad, win_size.h + 2 * pad).into()
}

fn padded_rect(win_rect: Rectangle<i32, Physical>, pad: i32) -> Rectangle<i32, Physical> {
    Rectangle::new(
        (win_rect.loc.x - pad, win_rect.loc.y - pad).into(),
        pad_extent(win_rect.size, pad),
    )
}

pub struct MaskStamp {
    geometry_generation: u64,
    live: Size<i32, Physical>,
    full: Size<i32, Physical>,
    clip_offset: Point<i32, Physical>,
    regions: Option<Vec<Rectangle<i32, Physical>>>,
}

impl MaskStamp {
    fn matches(
        &self,
        geometry_generation: u64,
        live: Size<i32, Physical>,
        full: Size<i32, Physical>,
        clip_offset: Point<i32, Physical>,
        regions: Option<&[Rectangle<i32, Physical>]>,
    ) -> bool {
        self.geometry_generation == geometry_generation
            && self.live == live
            && self.full == full
            && self.clip_offset == clip_offset
            && self.regions.as_deref() == regions
    }
}

pub struct BlurCache {
    pub texture: GlesTexture,
    pub mask: GlesTexture,
    pub pads: Option<(GlesTexture, GlesTexture)>,
    pub pad_alloc: Size<i32, Physical>,
    pub pads_idle_frames: u32,
    pub alloc: Size<i32, Physical>,
    pub mask_stamp: Option<MaskStamp>,
    pub zeroed: bool,
    pub dirty: bool,
    pub last_geometry_generation: u64,
    pub last_view: ViewStamp,
    pub last_backdrop_hash: u64,
    pub id: Id,
    pub damage_bag: DamageBag<i32, Buffer>,
    pub force_dirty_frames: u8,
    pub mask_commits: Vec<CommitCounter>,
    pub mask_warmup_commits: u8,
}

impl BlurCache {
    pub fn new(renderer: &mut GlesRenderer, alloc: Size<i32, Physical>, wrap: i32) -> Option<Self> {
        use smithay::backend::renderer::Offscreen;
        let buf_size = alloc.to_logical(1).to_buffer(1, Transform::Normal);
        let t1 =
            Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buf_size).ok()?;
        let t3 =
            Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buf_size).ok()?;
        set_wrap_mode(renderer, &t1, wrap);
        set_wrap_mode(renderer, &t3, wrap);
        zero_texture(renderer, &t1, alloc);
        zero_texture(renderer, &t3, alloc);
        Some(Self {
            texture: t1,
            mask: t3,
            pads: None,
            pad_alloc: Size::default(),
            pads_idle_frames: 0,
            alloc,
            mask_stamp: None,
            zeroed: true,
            dirty: true,
            last_geometry_generation: 0,
            last_view: ViewStamp::never_captured(),
            last_backdrop_hash: 0,
            id: Id::new(),
            damage_bag: DamageBag::new(4),
            force_dirty_frames: 2,
            mask_commits: Vec::new(),
            mask_warmup_commits: MASK_WARMUP_COMMITS,
        })
    }

    pub fn ensure_pads(
        &mut self,
        renderer: &mut GlesRenderer,
        pad_live: Size<i32, Physical>,
        wrap: i32,
    ) -> bool {
        use smithay::backend::renderer::Offscreen;
        if self.pads.is_some() && self.pad_alloc == pad_live {
            return true;
        }
        let pad_buf_size = pad_live.to_logical(1).to_buffer(1, Transform::Normal);
        let a = Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, pad_buf_size);
        let b = Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, pad_buf_size);
        if let (Ok(a), Ok(b)) = (a, b) {
            set_wrap_mode(renderer, &a, wrap);
            set_wrap_mode(renderer, &b, wrap);
            self.pads = Some((a, b));
            self.pad_alloc = pad_live;
            true
        } else {
            self.pads = None;
            false
        }
    }

    fn age_pads(&mut self, keep_frames: u32) {
        self.pads_idle_frames = self.pads_idle_frames.saturating_add(1);
        if self.pads_idle_frames > keep_frames {
            self.pads = None;
        }
    }

    pub fn resize(&mut self, renderer: &mut GlesRenderer, alloc: Size<i32, Physical>, wrap: i32) {
        use smithay::backend::renderer::Offscreen;
        let buf_size = alloc.to_logical(1).to_buffer(1, Transform::Normal);
        if let Ok(t1) =
            Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buf_size)
            && let Ok(t3) =
                Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buf_size)
        {
            set_wrap_mode(renderer, &t1, wrap);
            set_wrap_mode(renderer, &t3, wrap);
            zero_texture(renderer, &t1, alloc);
            zero_texture(renderer, &t3, alloc);
            self.texture = t1;
            self.mask = t3;
            self.alloc = alloc;
            self.mask_stamp = None;
            self.zeroed = true;
            self.dirty = true;
            self.damage_bag.reset();
        }
    }
}

pub struct SharedBlur {
    pub textures: Option<(GlesTexture, GlesTexture)>,
    pub stale: bool,
    pub size: Size<i32, Physical>,
    pub refreshed_at: Option<std::time::Instant>,
    pub view: ViewStamp,
    pub background: Vec<(Id, CommitCounter)>,
    pub backoff: RenderBackoff,
    pub unpaid_frames: u32,
}

impl SharedBlur {
    fn new() -> Self {
        Self {
            textures: None,
            stale: true,
            size: Size::default(),
            refreshed_at: None,
            view: ViewStamp::never_captured(),
            background: Vec::new(),
            backoff: RenderBackoff::default(),
            unpaid_frames: 1,
        }
    }
}

#[derive(Default)]
pub struct RenderBackoff {
    consecutive_failures: u32,
    skip_frames: u32,
}

const BACKOFF_MAX_SKIP: u32 = 64;

const MASK_WARMUP_COMMITS: u8 = 8;

impl RenderBackoff {
    fn ready(&mut self) -> bool {
        if self.skip_frames == 0 {
            return true;
        }
        self.skip_frames -= 1;
        false
    }

    fn note_failure(&mut self) {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        self.skip_frames = (1u32 << self.consecutive_failures.min(6)).min(BACKOFF_MAX_SKIP);
    }

    fn note_success(&mut self) {
        self.consecutive_failures = 0;
        self.skip_frames = 0;
    }
}

const SHARED_KEEP_FRAMES: u32 = 60;

const PAD_KEEP_FRAMES: u32 = 60;

const SHARED_CLAIM_COVERAGE: f64 = 0.8;
const SHARED_RELEASE_COVERAGE: f64 = 0.5;

struct SharedPayoff {
    slicers: usize,
    coverage: f64,
    background_empty: bool,
    was_paying: bool,
}

fn shared_backdrop_pays(input: &SharedPayoff) -> bool {
    if input.slicers < 2 || input.background_empty {
        return false;
    }
    let threshold = if input.was_paying {
        SHARED_RELEASE_COVERAGE
    } else {
        SHARED_CLAIM_COVERAGE
    };
    input.coverage >= threshold
}

struct SharedRefreshInputs {
    since_refresh: Option<std::time::Duration>,
    view_changed: bool,
    bg_structure_changed: bool,
    bg_content_changed: bool,
    animate_blur_fps: u32,
}

fn shared_refresh_due(input: &SharedRefreshInputs) -> bool {
    let Some(since_refresh) = input.since_refresh else {
        return true;
    };
    if input.view_changed || input.bg_structure_changed {
        return true;
    }
    if input.animate_blur_fps == 0 || !input.bg_content_changed {
        return false;
    }
    since_refresh >= std::time::Duration::from_secs_f64(1.0 / input.animate_blur_fps as f64)
}

fn behind_own_chrome(
    behind_start: usize,
    trailing_chrome: usize,
    background_start: usize,
) -> usize {
    (behind_start + trailing_chrome).min(background_start)
}

fn blur_pad(offset: f32, passes: usize) -> i32 {
    ((offset * (1u32 << (passes + 1)) as f32).ceil() as i32).clamp(16, 256)
}

const CACHE_STEP: i32 = 64;

fn quantized_extent(live: i32, current: i32) -> i32 {
    let step = CACHE_STEP;
    let wanted = (live.max(1) as u32).div_ceil(step as u32) as i32 * step;
    if wanted > current {
        return wanted;
    }
    if live <= current - step - step / 2 {
        return wanted;
    }
    current
}

fn quantized_alloc(live: Size<i32, Physical>, current: Size<i32, Physical>) -> Size<i32, Physical> {
    (
        quantized_extent(live.w, current.w),
        quantized_extent(live.h, current.h),
    )
        .into()
}

fn backdrop_wrap_mode(renderer: &mut GlesRenderer) -> i32 {
    use smithay::backend::renderer::gles::ffi;
    renderer
        .with_context(|gl| unsafe {
            let version = gl.GetString(ffi::VERSION);
            let gles3 = !version.is_null()
                && std::ffi::CStr::from_ptr(version as *const _)
                    .to_string_lossy()
                    .strip_prefix("OpenGL ES ")
                    .and_then(|s| s.chars().next())
                    .and_then(|c| c.to_digit(10))
                    .is_some_and(|major| major >= 3);
            if gles3 {
                ffi::MIRRORED_REPEAT
            } else {
                ffi::CLAMP_TO_EDGE
            }
        })
        .unwrap_or(ffi::CLAMP_TO_EDGE) as i32
}

fn zero_texture(
    renderer: &mut GlesRenderer,
    texture: &GlesTexture,
    size: Size<i32, Physical>,
) -> bool {
    use smithay::backend::renderer::{Bind, Color32F, Frame, Renderer};
    let mut texture = texture.clone();
    let cleared = renderer.bind(&mut texture).is_ok_and(|mut target| {
        renderer
            .render(&mut target, size, Transform::Normal)
            .is_ok_and(|mut frame| {
                let cleared = frame
                    .clear(Color32F::TRANSPARENT, &[Rectangle::from_size(size)])
                    .is_ok();
                frame.finish().is_ok() && cleared
            })
    });
    if !cleared {
        tracing::debug!(?size, "blur texture left uncleared: the clear failed");
    }
    cleared
}

fn set_wrap_mode(renderer: &mut GlesRenderer, texture: &GlesTexture, wrap: i32) {
    use smithay::backend::renderer::gles::ffi;
    let id = texture.tex_id();
    let _ = renderer.with_context(|gl| unsafe {
        gl.BindTexture(ffi::TEXTURE_2D, id);
        gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_S, wrap);
        gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_T, wrap);
        gl.BindTexture(ffi::TEXTURE_2D, 0);
    });
}

struct BackdropCapture {
    clipped: Rectangle<i32, Physical>,
    src_loc: Point<i32, Physical>,
    direct: bool,
}

fn backdrop_capture(
    padded: Rectangle<i32, Physical>,
    output_size: Size<i32, Physical>,
) -> Option<BackdropCapture> {
    let clipped = padded.intersection(Rectangle::from_size(output_size))?;
    Some(BackdropCapture {
        clipped,
        src_loc: padded.loc - clipped.loc,
        direct: clipped == padded,
    })
}

const SCRATCH_KEEP_FRAMES: u32 = 60;

const SCRATCH_BUDGET_OUTPUTS: usize = 2;

struct ScratchEntry<T> {
    size: Size<i32, Physical>,
    texture: T,
    idle_frames: u32,
}

pub struct ScratchPool<T> {
    entries: Vec<ScratchEntry<T>>,
}

pub type BlurScratchPool = ScratchPool<GlesTexture>;

impl<T> Default for ScratchPool<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

fn scratch_bytes(size: Size<i32, Physical>) -> usize {
    (size.w.max(0) as usize) * (size.h.max(0) as usize) * 4
}

impl<T: Clone> ScratchPool<T> {
    fn hit(&mut self, size: Size<i32, Physical>) -> Option<T> {
        let entry = self.entries.iter_mut().find(|e| e.size == size)?;
        entry.idle_frames = 0;
        Some(entry.texture.clone())
    }

    fn held_bytes(&self) -> usize {
        self.entries.iter().map(|e| scratch_bytes(e.size)).sum()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    fn make_room(&mut self, size: Size<i32, Physical>, budget_bytes: usize) {
        let wanted = scratch_bytes(size);
        while !self.entries.is_empty() && self.held_bytes() + wanted > budget_bytes {
            let lru = self
                .entries
                .iter()
                .enumerate()
                .max_by_key(|(_, e)| e.idle_frames)
                .map(|(i, _)| i)
                .expect("entries is non-empty");
            self.entries.remove(lru);
        }
    }

    fn store(&mut self, size: Size<i32, Physical>, texture: T) {
        self.entries.push(ScratchEntry {
            size,
            texture,
            idle_frames: 0,
        });
    }

    fn end_frame(&mut self) {
        self.entries.retain_mut(|e| {
            e.idle_frames = e.idle_frames.saturating_add(1);
            e.idle_frames <= SCRATCH_KEEP_FRAMES
        });
    }
}

impl BlurScratchPool {
    fn acquire(
        &mut self,
        renderer: &mut GlesRenderer,
        size: Size<i32, Physical>,
        wrap: i32,
        budget_bytes: usize,
    ) -> Option<GlesTexture> {
        use smithay::backend::renderer::Offscreen;
        if let Some(texture) = self.hit(size) {
            return Some(texture);
        }
        self.make_room(size, budget_bytes);
        let buf_size = size.to_logical(1).to_buffer(1, Transform::Normal);
        let texture =
            Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buf_size).ok()?;
        set_wrap_mode(renderer, &texture, wrap);
        self.store(size, texture.clone());
        Some(texture)
    }
}

static BLUR_MASK_SRC: &str = include_str!("../shaders/blur_mask.glsl");

pub(crate) fn compile_blur_shaders(
    renderer: &mut GlesRenderer,
) -> (
    Option<GlesTexProgram>,
    Option<GlesTexProgram>,
    Option<GlesTexProgram>,
) {
    let uniforms = &[
        UniformName::new("u_halfpixel", UniformType::_2f),
        UniformName::new("u_offset", UniformType::_1f),
    ];
    match (
        renderer.compile_custom_texture_shader(BLUR_DOWN_SRC, uniforms),
        renderer.compile_custom_texture_shader(BLUR_UP_SRC, uniforms),
        renderer.compile_custom_texture_shader(BLUR_MASK_SRC, &[]),
    ) {
        (Ok(d), Ok(u), Ok(m)) => (Some(d), Some(u), Some(m)),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
            tracing::error!("Failed to compile blur shaders: {e:?}");
            (None, None, None)
        }
    }
}

fn render_blur(
    renderer: &mut GlesRenderer,
    down_shader: &GlesTexProgram,
    up_shader: &GlesTexProgram,
    tex_a: &mut GlesTexture,
    tex_b: &mut GlesTexture,
    offset: f32,
    passes: usize,
) -> Result<(), GlesError> {
    use smithay::backend::renderer::Texture;

    let alloc = tex_a.size();

    for i in 0..passes {
        blur_pass(
            renderer,
            down_shader,
            tex_a,
            tex_b,
            alloc,
            offset,
            i,
            passes,
            true,
        )?;
        std::mem::swap(tex_a, tex_b);
    }

    for i in 0..passes {
        blur_pass(
            renderer, up_shader, tex_a, tex_b, alloc, offset, i, passes, false,
        )?;
        std::mem::swap(tex_a, tex_b);
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn blur_pass(
    renderer: &mut GlesRenderer,
    shader: &GlesTexProgram,
    tex_a: &GlesTexture,
    tex_b: &mut GlesTexture,
    alloc: Size<i32, smithay::utils::Buffer>,
    offset: f32,
    i: usize,
    passes: usize,
    downscale: bool,
) -> Result<(), GlesError> {
    use smithay::backend::renderer::{Bind, Color32F, Frame, Renderer};

    let (src_shift, dst_shift) = if downscale {
        (i, i + 1)
    } else {
        (passes - i, passes - i - 1)
    };

    let src_w = (alloc.w >> src_shift).max(1);
    let src_h = (alloc.h >> src_shift).max(1);
    let dst_w = (alloc.w >> dst_shift).max(1);
    let dst_h = (alloc.h >> dst_shift).max(1);

    let half_pixel = if downscale {
        [1.0 / src_w as f32, 1.0 / src_h as f32]
    } else {
        [0.5 / src_w as f32, 0.5 / src_h as f32]
    };
    let pass_offset = offset / (1 << src_shift) as f32;

    let dst_phys: Size<i32, Physical> = (dst_w, dst_h).into();
    let src_buf: Rectangle<f64, smithay::utils::Buffer> =
        Rectangle::from_size((src_w as f64, src_h as f64).into());

    let src = tex_a.clone();
    {
        let mut target = renderer.bind(tex_b)?;
        let mut frame = renderer.render(&mut target, dst_phys, Transform::Normal)?;
        frame.clear(Color32F::TRANSPARENT, &[Rectangle::from_size(dst_phys)])?;
        frame.render_texture_from_to(
            &src,
            src_buf,
            Rectangle::from_size(dst_phys),
            &[Rectangle::from_size(dst_phys)],
            &[],
            Transform::Normal,
            1.0,
            Some(shader),
            &[
                Uniform::new("u_halfpixel", half_pixel),
                Uniform::new("u_offset", pass_offset),
            ],
        )?;
        let _ = frame.finish()?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum BlurLayer {
    Overlay,
    Top,
    Pinned,
    Normal,
    Widget,
}

pub(crate) struct BlurRequestData {
    pub surface_id: smithay::reexports::wayland_server::backend::ObjectId,
    pub screen_rect: Rectangle<i32, Physical>,
    pub elem_start: usize,
    pub elem_count: usize,
    pub trailing_chrome: usize,
    pub layer: BlurLayer,
    pub region_rects: Option<Arc<Vec<Rectangle<i32, Physical>>>>,
    pub full_size: Size<i32, Physical>,
    pub clip_offset: Point<i32, Physical>,
}

const FROST_CLIP_STEP: i32 = 64;

impl BlurRequestData {
    pub fn clipped_to_output(self, output_size: Size<i32, Physical>) -> Option<Self> {
        let full = self.screen_rect;
        let clip = frost_clip(full, output_size)?;
        let clip_offset = clip.loc - full.loc;
        let region_rects = match self.region_rects {
            None => None,
            Some(rects) => {
                let bounds = Rectangle::from_size(clip.size);
                let visible: Vec<_> = rects
                    .iter()
                    .filter_map(|r| {
                        Rectangle::new(r.loc - clip_offset, r.size).intersection(bounds)
                    })
                    .collect();
                if visible.is_empty() {
                    return None;
                }
                Some(Arc::new(visible))
            }
        };
        Some(Self {
            screen_rect: clip,
            clip_offset,
            region_rects,
            ..self
        })
    }
}

fn frost_clip(
    full: Rectangle<i32, Physical>,
    output_size: Size<i32, Physical>,
) -> Option<Rectangle<i32, Physical>> {
    let step = i64::from(FROST_CLIP_STEP);
    let snap = |full_edge: i32| {
        let full_edge = i64::from(full_edge);
        (full_edge + (-step - full_edge).div_euclid(step) * step) as i32
    };
    Rectangle::new(
        Point::from((snap(full.loc.x), snap(full.loc.y))),
        Size::from((
            output_size.w + 2 * FROST_CLIP_STEP,
            output_size.h + 2 * FROST_CLIP_STEP,
        )),
    )
    .intersection(full)
}

fn surface_commits<R: AsciiRenderer>(
    elements: &[OutputRenderElements<R>],
    (start, end): (usize, usize),
) -> impl Iterator<Item = CommitCounter> + '_ {
    elements[start..end].iter().map(|e| e.current_commit())
}

fn mask_region_complement(
    win_size: Size<i32, Physical>,
    region_rects: Option<&[Rectangle<i32, Physical>]>,
) -> Vec<Rectangle<i32, Physical>> {
    match region_rects {
        Some(rects) => {
            Rectangle::subtract_rects_many([Rectangle::from_size(win_size)], rects.iter().copied())
        }
        None => Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn process_blur_requests<R: AsciiRenderer>(
    state: &mut crate::state::AsciiWm,
    renderer: &mut R,
    output: &Output,
    output_scale: f64,
    camera: Point<f64, Logical>,
    zoom: f64,
    all_elements: &mut Vec<OutputRenderElements<R>>,
    blur_requests: &[BlurRequestData],
    overlay_prefix: usize,
    top_prefix: usize,
    pinned_prefix: usize,
    normal_prefix: usize,
    widget_prefix: usize,
    background_start: usize,
) where
    OutputRenderElements<R>: RenderElement<R>,
{
    use smithay::backend::renderer::Color32F;
    use smithay::backend::renderer::damage::OutputDamageTracker;
    use smithay::backend::renderer::{Bind, Frame, Offscreen, Renderer};

    if state.render.frame_is_cross_gpu {
        static CROSS_GPU_BLUR: std::sync::Once = std::sync::Once::new();
        CROSS_GPU_BLUR.call_once(|| {
            tracing::info!("blur is unavailable on outputs driven by a secondary GPU");
        });
        return;
    }

    let logical_size = crate::state::output_logical_size(output);
    let output_size: Size<i32, Physical> = logical_size.to_physical_precise_round(output_scale);
    let out_buf_size = output_size.to_logical(1).to_buffer(1, Transform::Normal);
    let wrap = match state.render.blur_wrap_mode {
        Some(wrap) => wrap,
        None => *state
            .render
            .blur_wrap_mode
            .insert(backdrop_wrap_mode(renderer.as_gles_renderer())),
    };

    let down_shader = state.render.blur_down_shader.clone().unwrap();
    let up_shader = state.render.blur_up_shader.clone().unwrap();
    let blur_passes = state.config.effects.blur_radius as usize;
    let blur_offset = state.config.effects.blur_strength as f32 * output_scale as f32;
    let context_id = renderer.as_gles_renderer().context_id();
    let output_name = output.name();
    let geom_gen = state.render.blur_geometry_generation;
    let (camera_velocity, zoom_velocity) = if state.render.background_uses_velocity {
        let os = crate::state::output_state(output);
        (
            os.view_velocity.camera_velocity(),
            os.view_velocity.zoom_velocity(),
        )
    } else {
        (Point::default(), 0.0)
    };
    let view = ViewStamp {
        camera,
        zoom,
        camera_velocity,
        zoom_velocity,
        canvas_rect: super::background::background_canvas_rect(state),
    };

    let surface_ranges: Vec<(usize, usize)> = blur_requests
        .iter()
        .map(|req| {
            let prefix = match req.layer {
                BlurLayer::Overlay => overlay_prefix,
                BlurLayer::Top => top_prefix,
                BlurLayer::Pinned => pinned_prefix,
                BlurLayer::Normal => normal_prefix,
                BlurLayer::Widget => widget_prefix,
            };
            let start = (prefix + req.elem_start).min(all_elements.len());
            (start, (start + req.elem_count).min(all_elements.len()))
        })
        .collect();

    let pad = blur_pad(blur_offset, blur_passes);

    let backdrop_starts: Vec<usize> = blur_requests
        .iter()
        .enumerate()
        .map(|(i, req)| {
            behind_own_chrome(surface_ranges[i].1, req.trailing_chrome, background_start)
        })
        .collect();

    let elem_scale = smithay::utils::Scale::from(output_scale);
    let fingerprints: Vec<BackdropFingerprint> = blur_requests
        .iter()
        .enumerate()
        .map(|(i, req)| {
            backdrop_fingerprint(
                all_elements[backdrop_starts[i]..background_start]
                    .iter()
                    .map(|e| (e.id(), e.current_commit(), e.geometry(elem_scale))),
                all_elements[background_start..]
                    .iter()
                    .map(|e| (e.id(), e.current_commit())),
                req.screen_rect,
                pad,
                req.region_rects.as_deref().map(|v| v.as_slice()),
            )
        })
        .collect();

    let mut slicers = 0usize;
    let mut slicer_area = 0f64;
    for (i, req) in blur_requests.iter().enumerate() {
        if fingerprints[i].occluded_by_lower
            || req.screen_rect.size.w <= 0
            || req.screen_rect.size.h <= 0
        {
            continue;
        }
        let padded = padded_rect(req.screen_rect, pad);
        if let Some(capture) = backdrop_capture(padded, output_size) {
            slicers += 1;
            slicer_area += capture.clipped.size.w as f64 * capture.clipped.size.h as f64;
        }
    }
    let output_area = output_size.w as f64 * output_size.h as f64;

    let background_slice = &all_elements[background_start.min(all_elements.len())..];
    let mut backdrop_beat = false;
    let shared_slice_ok;
    {
        let mut shared = state
            .render
            .shared_blur
            .remove(&output_name)
            .unwrap_or_else(SharedBlur::new);
        let background = background_signature(background_slice);
        let due = shared_refresh_due(&SharedRefreshInputs {
            since_refresh: shared.refreshed_at.map(|at| at.elapsed()),
            view_changed: shared.view != view,
            bg_structure_changed: background_structure_changed(&shared.background, &background),
            bg_content_changed: shared.background != background,
            animate_blur_fps: state.config.effects.animate_blur_fps,
        });
        if due {
            shared.refreshed_at = Some(std::time::Instant::now());
            shared.view = view;
            shared.background = background;
            shared.stale = true;
            backdrop_beat = true;
        }
        if shared.size != output_size {
            shared.textures = None;
            shared.size = output_size;
        }
        let pays = shared_backdrop_pays(&SharedPayoff {
            slicers,
            coverage: if output_area > 0.0 {
                slicer_area / output_area
            } else {
                0.0
            },
            background_empty: background_slice.is_empty(),
            was_paying: shared.unpaid_frames == 0,
        });
        if pays {
            shared.unpaid_frames = 0;
        } else {
            shared.unpaid_frames = shared.unpaid_frames.saturating_add(1);
            if shared.unpaid_frames > SHARED_KEEP_FRAMES {
                shared.textures = None;
            }
        }
        if pays && (shared.stale || shared.textures.is_none()) && shared.backoff.ready() {
            if shared.textures.is_none() {
                let a = Offscreen::<GlesTexture>::create_buffer(
                    renderer.as_gles_renderer(),
                    Fourcc::Abgr8888,
                    out_buf_size,
                );
                let b = Offscreen::<GlesTexture>::create_buffer(
                    renderer.as_gles_renderer(),
                    Fourcc::Abgr8888,
                    out_buf_size,
                );
                if let (Ok(a), Ok(b)) = (a, b) {
                    set_wrap_mode(renderer.as_gles_renderer(), &a, wrap);
                    set_wrap_mode(renderer.as_gles_renderer(), &b, wrap);
                    shared.textures = Some((a, b));
                }
            }
            match shared.textures.as_mut() {
                Some((tex_a, tex_b)) => {
                    let mut rendered = false;
                    if let Ok(mut target) = renderer.bind(&mut *tex_a) {
                        let mut dt =
                            OutputDamageTracker::new(output_size, output_scale, Transform::Normal);
                        rendered = dt
                            .render_output(
                                renderer,
                                &mut target,
                                0,
                                background_slice,
                                [0.0f32, 0.0, 0.0, 1.0],
                            )
                            .is_ok();
                    }
                    let blurred = rendered
                        && render_blur(
                            renderer.as_gles_renderer(),
                            &down_shader,
                            &up_shader,
                            tex_a,
                            tex_b,
                            blur_offset,
                            blur_passes,
                        )
                        .is_ok();
                    if blurred {
                        shared.stale = false;
                        shared.backoff.note_success();
                    } else {
                        shared.textures = None;
                        shared.backoff.note_failure();
                        tracing::debug!(
                            output = %output_name,
                            skip_frames = shared.backoff.skip_frames,
                            "shared backdrop render failed; windows fall back to their own capture"
                        );
                    }
                }
                None => {
                    shared.backoff.note_failure();
                    tracing::debug!(
                        output = %output_name,
                        skip_frames = shared.backoff.skip_frames,
                        "shared backdrop textures could not be allocated"
                    );
                }
            }
        }
        shared_slice_ok = pays && !shared.stale && shared.textures.is_some();
        state.render.shared_blur.insert(output_name.clone(), shared);
    }

    let mut needs_recompute: Vec<bool> = Vec::with_capacity(blur_requests.len());
    let mut mask_forced: Vec<bool> = Vec::with_capacity(blur_requests.len());
    for (i, req) in blur_requests.iter().enumerate() {
        let win_size = req.screen_rect.size;
        if win_size.w <= 0 || win_size.h <= 0 {
            tracing::debug!(
                surface = %req.surface_id,
                output = %output_name,
                "no frost: the window has no on-screen extent"
            );
            needs_recompute.push(false);
            mask_forced.push(false);
            continue;
        }
        let key = (output_name.clone(), req.surface_id.clone());
        if !state.render.blur_cache.contains_key(&key) {
            let alloc = quantized_alloc(win_size, Size::default());
            if let Some(c) = BlurCache::new(renderer.as_gles_renderer(), alloc, wrap) {
                state.render.blur_cache.insert(key.clone(), c);
            } else {
                tracing::debug!(
                    surface = %req.surface_id,
                    output = %output_name,
                    "no frost: the blur cache textures could not be allocated"
                );
                needs_recompute.push(false);
                mask_forced.push(false);
                continue;
            }
        }
        let cache = state.render.blur_cache.get_mut(&key).unwrap();
        let alloc = quantized_alloc(win_size, cache.alloc);
        if cache.alloc != alloc {
            cache.resize(renderer.as_gles_renderer(), alloc, wrap);
        }
        cache.age_pads(PAD_KEEP_FRAMES);

        let backdrop_hash = fingerprints[i].hash;
        let backdrop_changed = cache.last_backdrop_hash != backdrop_hash;
        let geom_changed = cache.last_geometry_generation != geom_gen;
        let view_dirty = cache.last_view != view;

        if backdrop_changed || geom_changed || view_dirty || backdrop_beat {
            cache.dirty = true;
        }
        let client_painted = cache.mask_warmup_commits > 0
            && !cache
                .mask_commits
                .iter()
                .copied()
                .eq(surface_commits(all_elements, surface_ranges[i]));
        let forced = cache.force_dirty_frames > 0 || client_painted;
        mask_forced.push(forced);
        if forced {
            cache.dirty = true;
        }
        if cache.force_dirty_frames > 0 {
            cache.force_dirty_frames -= 1;
        }
        cache.last_backdrop_hash = backdrop_hash;
        cache.last_geometry_generation = geom_gen;
        cache.last_view = view;

        needs_recompute.push(cache.dirty);
    }

    let mask_shader = state.render.blur_mask_shader.clone();
    let scratch_budget = SCRATCH_BUDGET_OUTPUTS * scratch_bytes(output_size);

    let mut rebuilt = vec![false; blur_requests.len()];

    for (i, req) in blur_requests.iter().enumerate() {
        if !needs_recompute[i] {
            continue;
        }
        let win_size = req.screen_rect.size;
        if win_size.w <= 0 || win_size.h <= 0 {
            continue;
        }
        let key = (output_name.clone(), req.surface_id.clone());
        let Some(cache) = state.render.blur_cache.get_mut(&key) else {
            continue;
        };

        if !fingerprints[i].occluded_by_lower
            && shared_slice_ok
            && let Some(shared) = state.render.shared_blur.get(&output_name)
            && let Some((tex_a, _)) = shared.textures.as_ref()
        {
            let shared_src = tex_a.clone();
            let gles = renderer.as_gles_renderer();
            let Ok(mut target) = gles.bind(&mut cache.texture) else {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost left unrendered: cannot bind the frost texture for the shared slice"
                );
                continue;
            };
            let Ok(mut frame) = gles.render(&mut target, win_size, Transform::Normal) else {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost left unrendered: cannot draw into the frost texture for the shared slice"
                );
                continue;
            };
            let _ = frame.clear(Color32F::TRANSPARENT, &[Rectangle::from_size(win_size)]);
            let src_rect: Rectangle<f64, smithay::utils::Buffer> = Rectangle::new(
                (req.screen_rect.loc.x as f64, req.screen_rect.loc.y as f64).into(),
                (win_size.w as f64, win_size.h as f64).into(),
            );
            let sliced = frame
                .render_texture_from_to(
                    &shared_src,
                    src_rect,
                    Rectangle::from_size(win_size),
                    &[Rectangle::from_size(win_size)],
                    &[],
                    Transform::Normal,
                    1.0,
                    None,
                    &[],
                )
                .is_ok();
            let sliced = frame.finish().is_ok() && sliced;
            if !sliced {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost cleared but unrendered: the shared backdrop slice failed"
                );
            }
            rebuilt[i] = sliced;
            continue;
        }

        let pad_live = pad_extent(win_size, pad);
        let padded = padded_rect(req.screen_rect, pad);
        let Some(capture) = backdrop_capture(padded, output_size) else {
            tracing::debug!(
                surface = %req.surface_id,
                output = %output_name,
                "frost left unrendered: the padded capture is entirely off the output"
            );
            continue;
        };

        let relocated: Vec<RelocateRenderElement<&OutputRenderElements<R>>> = all_elements
            [backdrop_starts[i]..]
            .iter()
            .filter(|e| e.geometry(elem_scale).overlaps(capture.clipped))
            .map(|e| {
                RelocateRenderElement::from_element(
                    e,
                    (-capture.clipped.loc.x, -capture.clipped.loc.y),
                    Relocate::Relative,
                )
            })
            .collect();

        if relocated.is_empty() {
            tracing::debug!(
                surface = %req.surface_id,
                output = %output_name,
                "frost zeroed: nothing is drawn beneath this surface to capture"
            );
            if !zero_texture(renderer.as_gles_renderer(), &cache.texture, cache.alloc) {
                continue;
            }
            cache.mask_commits = surface_commits(all_elements, surface_ranges[i]).collect();
            cache.zeroed = true;
            cache.dirty = false;
            continue;
        }

        if !cache.ensure_pads(renderer.as_gles_renderer(), pad_live, wrap) {
            tracing::debug!(
                surface = %req.surface_id,
                ?pad_live,
                "frost left unrendered: the padded ping-pong pair could not be allocated"
            );
            continue;
        }
        cache.pads_idle_frames = 0;
        let Some((pad_a, pad_b)) = cache.pads.as_mut() else {
            continue;
        };

        if capture.direct {
            let Ok(mut target) = renderer.bind(&mut *pad_a) else {
                continue;
            };
            let mut dt = OutputDamageTracker::new(pad_live, output_scale, Transform::Normal);
            if dt
                .render_output(
                    renderer,
                    &mut target,
                    0,
                    &relocated,
                    [0.0f32, 0.0, 0.0, 1.0],
                )
                .is_err()
            {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost left unrendered: the backdrop capture failed"
                );
                continue;
            }
        } else {
            let pool = state
                .render
                .blur_scratch
                .entry(output_name.clone())
                .or_default();
            let Some(mut scratch) = pool.acquire(
                renderer.as_gles_renderer(),
                capture.clipped.size,
                wrap,
                scratch_budget,
            ) else {
                tracing::debug!(
                    surface = %req.surface_id,
                    size = ?capture.clipped.size,
                    "frost left unrendered: no scratch texture for the clipped capture"
                );
                continue;
            };
            {
                let Ok(mut target) = renderer.bind(&mut scratch) else {
                    tracing::debug!(
                        surface = %req.surface_id,
                        "frost left unrendered: cannot bind the clipped capture's scratch"
                    );
                    continue;
                };
                let mut dt =
                    OutputDamageTracker::new(capture.clipped.size, output_scale, Transform::Normal);
                if dt
                    .render_output(
                        renderer,
                        &mut target,
                        0,
                        &relocated,
                        [0.0f32, 0.0, 0.0, 1.0],
                    )
                    .is_err()
                {
                    tracing::debug!(
                        surface = %req.surface_id,
                        "frost left unrendered: the clipped backdrop capture failed"
                    );
                    continue;
                }
            }

            let gles = renderer.as_gles_renderer();
            let Ok(mut target) = gles.bind(&mut *pad_a) else {
                continue;
            };
            let Ok(mut frame) = gles.render(&mut target, pad_live, Transform::Normal) else {
                continue;
            };
            let _ = frame.clear(Color32F::TRANSPARENT, &[Rectangle::from_size(pad_live)]);
            let src_rect: Rectangle<f64, smithay::utils::Buffer> = Rectangle::new(
                (capture.src_loc.x as f64, capture.src_loc.y as f64).into(),
                (pad_live.w as f64, pad_live.h as f64).into(),
            );
            let full = Rectangle::from_size(pad_live);
            let copied = frame
                .render_texture_from_to(
                    &scratch,
                    src_rect,
                    full,
                    &[full],
                    &[],
                    Transform::Normal,
                    1.0,
                    None,
                    &[],
                )
                .is_ok();
            if !(frame.finish().is_ok() && copied) {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost left unrendered: the padded backdrop copy failed"
                );
                continue;
            }
        }

        if render_blur(
            renderer.as_gles_renderer(),
            &down_shader,
            &up_shader,
            pad_a,
            pad_b,
            blur_offset,
            blur_passes,
        )
        .is_err()
        {
            tracing::debug!(
                surface = %req.surface_id,
                "frost left unrendered: the Kawase passes failed"
            );
            continue;
        }

        {
            let blurred = pad_a.clone();
            let gles = renderer.as_gles_renderer();
            let Ok(mut target) = gles.bind(&mut cache.texture) else {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost left unrendered: cannot bind the frost texture for the crop"
                );
                continue;
            };
            let Ok(mut frame) = gles.render(&mut target, win_size, Transform::Normal) else {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost left unrendered: cannot draw into the frost texture for the crop"
                );
                continue;
            };
            let _ = frame.clear(Color32F::TRANSPARENT, &[Rectangle::from_size(win_size)]);
            let src_rect: Rectangle<f64, smithay::utils::Buffer> = Rectangle::new(
                (pad as f64, pad as f64).into(),
                (win_size.w as f64, win_size.h as f64).into(),
            );
            let cropped = frame
                .render_texture_from_to(
                    &blurred,
                    src_rect,
                    Rectangle::from_size(win_size),
                    &[Rectangle::from_size(win_size)],
                    &[],
                    Transform::Normal,
                    1.0,
                    None,
                    &[],
                )
                .is_ok();
            let cropped = frame.finish().is_ok() && cropped;
            if !cropped {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost cleared but unrendered: the crop back out of the padded pair failed"
                );
            }
            rebuilt[i] = cropped;
        }
    }

    if let Some(pool) = state.render.blur_scratch.get_mut(&output_name) {
        pool.end_frame();
    }

    for (i, req) in blur_requests.iter().enumerate() {
        if !rebuilt[i] {
            continue;
        }
        let win_size = req.screen_rect.size;
        if win_size.w <= 0 || win_size.h <= 0 {
            continue;
        }

        let key = (output_name.clone(), req.surface_id.clone());
        let regions = req.region_rects.as_deref().map(|v| v.as_slice());
        let mask_stale = mask_forced[i]
            || state.render.blur_cache.get(&key).is_none_or(|c| {
                c.mask_stamp.as_ref().is_none_or(|s| {
                    !s.matches(geom_gen, win_size, req.full_size, req.clip_offset, regions)
                })
            });

        let (surf_start, surf_end) = surface_ranges[i];

        let Some(cache) = state.render.blur_cache.get_mut(&key) else {
            continue;
        };

        if mask_stale {
            let relocated: Vec<RelocateRenderElement<&OutputRenderElements<R>>> = all_elements
                [surf_start..surf_end]
                .iter()
                .map(|e| {
                    RelocateRenderElement::from_element(
                        e,
                        (-req.screen_rect.loc.x, -req.screen_rect.loc.y),
                        Relocate::Relative,
                    )
                })
                .collect();
            if relocated.is_empty() {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost would be masked to nothing: the surface contributed no elements"
                );
            }
            {
                let Ok(mut target) = renderer.bind(&mut cache.mask) else {
                    tracing::debug!(
                        surface = %req.surface_id,
                        "frost left unmasked: cannot bind the mask texture"
                    );
                    continue;
                };
                let mut dt = OutputDamageTracker::new(win_size, output_scale, Transform::Normal);
                if dt
                    .render_output(
                        renderer,
                        &mut target,
                        0,
                        &relocated,
                        [0.0f32, 0.0, 0.0, 0.0],
                    )
                    .is_err()
                {
                    tracing::debug!(
                        surface = %req.surface_id,
                        "frost left unmasked: the alpha-shape capture failed"
                    );
                    continue;
                }
            }

            let outside = mask_region_complement(win_size, regions);
            if !outside.is_empty() {
                let gles = renderer.as_gles_renderer();
                let Ok(mut target) = gles.bind(&mut cache.mask) else {
                    continue;
                };
                let Ok(mut frame) = gles.render(&mut target, win_size, Transform::Normal) else {
                    continue;
                };
                let cleared = frame.clear(Color32F::TRANSPARENT, &outside).is_ok();
                if !(frame.finish().is_ok() && cleared) {
                    tracing::debug!(
                        surface = %req.surface_id,
                        "frost left unmasked: clearing outside the blur region failed"
                    );
                    continue;
                }
            }
            let commits: Vec<CommitCounter> =
                surface_commits(all_elements, surface_ranges[i]).collect();
            if !cache.mask_commits.is_empty()
                && commits != cache.mask_commits
                && cache.mask_warmup_commits > 0
            {
                cache.mask_warmup_commits -= 1;
            }
            cache.mask_commits = commits;
            cache.mask_stamp = Some(MaskStamp {
                geometry_generation: geom_gen,
                live: win_size,
                full: req.full_size,
                clip_offset: req.clip_offset,
                regions: regions.map(|r| r.to_vec()),
            });
        }

        let Some(ref shader) = mask_shader else {
            continue;
        };
        {
            use smithay::backend::renderer::gles::ffi;
            let mask_src = cache.mask.clone();
            let gles = renderer.as_gles_renderer();
            let Ok(mut target) = gles.bind(&mut cache.texture) else {
                continue;
            };
            let Ok(mut frame) = gles.render(&mut target, win_size, Transform::Normal) else {
                continue;
            };
            let _ = frame.with_context(|gl| unsafe {
                gl.Enable(ffi::BLEND);
                gl.BlendFuncSeparate(ffi::ZERO, ffi::SRC_ALPHA, ffi::ZERO, ffi::SRC_ALPHA);
            });
            let applied = frame
                .render_texture_from_to(
                    &mask_src,
                    Rectangle::from_size((win_size.w as f64, win_size.h as f64).into()),
                    Rectangle::from_size(win_size),
                    &[Rectangle::from_size(win_size)],
                    &[],
                    Transform::Normal,
                    1.0,
                    Some(shader),
                    &[],
                )
                .is_ok();
            let _ = frame.with_context(|gl| unsafe {
                gl.BlendFunc(ffi::ONE, ffi::ONE_MINUS_SRC_ALPHA);
            });
            let applied = frame.finish().is_ok() && applied;
            if !applied {
                tracing::debug!(
                    surface = %req.surface_id,
                    "frost left unmasked: the alpha multiply failed"
                );
                continue;
            }
        }

        let buf = win_size.to_logical(1).to_buffer(1, Transform::Normal);
        cache.damage_bag.add([Rectangle::from_size(buf)]);
        cache.zeroed = false;
        cache.dirty = false;
    }

    let mut index_shift = 0usize;
    for req in blur_requests.iter() {
        let win_size = req.screen_rect.size;
        if win_size.w <= 0 || win_size.h <= 0 {
            continue;
        }
        let key = (output_name.clone(), req.surface_id.clone());
        let Some(cache) = state.render.blur_cache.get(&key) else {
            continue;
        };
        if cache.zeroed {
            tracing::debug!(
                surface = %req.surface_id,
                output = %output_name,
                "no frost element: the frost texture is empty"
            );
            continue;
        }

        let prefix = match req.layer {
            BlurLayer::Overlay => overlay_prefix,
            BlurLayer::Top => top_prefix,
            BlurLayer::Pinned => pinned_prefix,
            BlurLayer::Normal => normal_prefix,
            BlurLayer::Widget => widget_prefix,
        };
        let insert_idx = prefix + req.elem_start + req.elem_count + index_shift;
        let insert_idx = insert_idx.min(all_elements.len());
        let blur_elem = TextureRenderElement::from_texture_with_damage(
            cache.id.clone(),
            context_id.clone(),
            req.screen_rect.loc.to_f64(),
            cache.texture.clone(),
            1,
            Transform::Normal,
            None,
            Some(super::texel_src(win_size)),
            Some(Size::from((
                (win_size.w as f64 / output_scale).round() as i32,
                (win_size.h as f64 / output_scale).round() as i32,
            ))),
            None,
            cache.damage_bag.snapshot(),
            Kind::Unspecified,
        );
        all_elements.insert(
            insert_idx,
            OutputRenderElements::Blur(GlesBridge(blur_elem)),
        );
        index_shift += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Physical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    fn area(rects: &[Rectangle<i32, Physical>]) -> i32 {
        rects.iter().map(|r| r.size.w * r.size.h).sum()
    }

    fn any_overlap(a: &[Rectangle<i32, Physical>], b: &[Rectangle<i32, Physical>]) -> bool {
        a.iter()
            .any(|x| b.iter().any(|y| x.intersection(*y).is_some()))
    }

    #[test]
    fn no_client_region_frosts_the_whole_window() {
        assert!(mask_region_complement((200, 100).into(), None).is_empty());
    }

    #[test]
    fn a_full_window_region_leaves_nothing_to_zero() {
        let win = (200, 100).into();
        assert!(mask_region_complement(win, Some(&[rect(0, 0, 200, 100)])).is_empty());
    }

    #[test]
    fn a_partial_region_zeroes_exactly_the_rest() {
        let win: Size<i32, Physical> = (200, 100).into();
        let region = [rect(50, 20, 100, 40)];
        let outside = mask_region_complement(win, Some(&region));

        assert!(!outside.is_empty());
        assert!(!any_overlap(&outside, &region));
        assert_eq!(area(&outside), 200 * 100 - 100 * 40);
    }

    #[test]
    fn several_region_rects_are_all_kept() {
        let win: Size<i32, Physical> = (200, 100).into();
        let region = [rect(0, 0, 40, 50), rect(160, 50, 40, 50)];
        let outside = mask_region_complement(win, Some(&region));

        assert!(!any_overlap(&outside, &region));
        assert_eq!(area(&outside), 200 * 100 - 2 * 40 * 50);
    }

    #[test]
    fn overlapping_region_rects_zero_exactly_what_none_of_them_covers() {
        let win: Size<i32, Physical> = (200, 100).into();
        let region = [
            rect(0, 40, 200, 20),
            rect(90, 0, 20, 100),
            rect(50, 0, 100, 100),
        ];
        let outside = mask_region_complement(win, Some(&region));

        assert!(!any_overlap(&outside, &region));
        assert_eq!(area(&outside), 200 * 100 - (100 * 100 + 2 * 50 * 20));
    }

    #[test]
    fn region_rects_reaching_past_the_window_dont_widen_the_kept_area() {
        let win: Size<i32, Physical> = (200, 100).into();
        let outside = mask_region_complement(win, Some(&[rect(150, -20, 100, 200)]));

        assert_eq!(area(&outside), 200 * 100 - 50 * 100);
    }

    #[test]
    fn an_empty_region_list_zeroes_the_whole_mask() {
        let win: Size<i32, Physical> = (200, 100).into();
        assert_eq!(area(&mask_region_complement(win, Some(&[]))), 200 * 100);
    }

    #[test]
    fn a_padded_rect_on_the_output_is_captured_directly() {
        let capture = backdrop_capture(rect(100, 80, 300, 200), (1920, 1080).into()).unwrap();

        assert!(capture.direct);
        assert_eq!(capture.clipped, rect(100, 80, 300, 200));
        assert_eq!(capture.src_loc, Point::from((0, 0)));
    }

    #[test]
    fn a_padded_rect_flush_with_the_output_corners_is_still_direct() {
        let capture = backdrop_capture(rect(0, 0, 1920, 1080), (1920, 1080).into()).unwrap();

        assert!(capture.direct);
        assert_eq!(capture.src_loc, Point::from((0, 0)));
    }

    #[test]
    fn overhanging_the_top_left_shifts_the_crop_negative() {
        let capture = backdrop_capture(rect(-30, -20, 300, 200), (1920, 1080).into()).unwrap();

        assert!(!capture.direct);
        assert_eq!(capture.clipped, rect(0, 0, 270, 180));
        assert_eq!(capture.src_loc, Point::from((-30, -20)));
    }

    #[test]
    fn overhanging_the_bottom_right_keeps_the_crop_at_the_origin() {
        let capture = backdrop_capture(rect(1800, 1000, 300, 200), (1920, 1080).into()).unwrap();

        assert!(!capture.direct);
        assert_eq!(capture.clipped, rect(1800, 1000, 120, 80));
        assert_eq!(capture.src_loc, Point::from((0, 0)));
    }

    #[test]
    fn a_padded_rect_larger_than_the_output_captures_the_whole_output() {
        let capture = backdrop_capture(rect(-100, -50, 4000, 2000), (1920, 1080).into()).unwrap();

        assert!(!capture.direct);
        assert_eq!(capture.clipped, rect(0, 0, 1920, 1080));
        assert_eq!(capture.src_loc, Point::from((-100, -50)));
    }

    #[test]
    fn a_padded_rect_off_the_output_has_nothing_to_capture() {
        let out = (1920, 1080).into();
        assert!(backdrop_capture(rect(-400, 100, 300, 200), out).is_none());
        assert!(backdrop_capture(rect(1920, 100, 300, 200), out).is_none());
        assert!(backdrop_capture(rect(-300, 100, 300, 200), out).is_none());
    }

    #[test]
    fn the_crop_always_starts_inside_the_captured_texture() {
        let out: Size<i32, Physical> = (800, 600).into();
        for x in [-299, -1, 0, 1, 400, 799] {
            for y in [-199, -1, 0, 1, 300, 599] {
                let capture = backdrop_capture(rect(x, y, 300, 200), out).unwrap();
                assert!(capture.src_loc.x <= 0 && capture.src_loc.y <= 0);
                assert_eq!(capture.clipped.loc.x + capture.src_loc.x, x);
                assert_eq!(capture.clipped.loc.y + capture.src_loc.y, y);
            }
        }
    }

    #[test]
    fn the_windows_own_shadow_is_not_behind_it() {
        assert_eq!(behind_own_chrome(7, 1, 40), 8);
    }

    #[test]
    fn an_unshadowed_window_starts_at_the_element_right_below_it() {
        assert_eq!(behind_own_chrome(7, 0, 40), 7);
    }

    #[test]
    fn several_trailing_chrome_elements_are_all_skipped() {
        assert_eq!(behind_own_chrome(7, 2, 40), 9);
    }

    #[test]
    fn the_scan_never_starts_past_the_background() {
        assert_eq!(behind_own_chrome(39, 1, 40), 40);
        assert_eq!(behind_own_chrome(40, 3, 40), 40);
    }

    fn settled_backdrop() -> SharedRefreshInputs {
        SharedRefreshInputs {
            since_refresh: Some(std::time::Duration::from_millis(10)),
            view_changed: false,
            bg_structure_changed: false,
            bg_content_changed: false,
            animate_blur_fps: 20,
        }
    }

    #[test]
    fn a_backdrop_that_was_never_blurred_is_due() {
        let input = SharedRefreshInputs {
            since_refresh: None,
            ..settled_backdrop()
        };
        assert!(shared_refresh_due(&input));
    }

    #[test]
    fn a_settled_backdrop_is_not_due() {
        assert!(!shared_refresh_due(&settled_backdrop()));
    }

    #[test]
    fn a_view_change_bypasses_the_fps_cap() {
        let input = SharedRefreshInputs {
            view_changed: true,
            ..settled_backdrop()
        };
        assert!(shared_refresh_due(&input));
    }

    #[test]
    fn background_content_waits_for_the_fps_cap() {
        let early = SharedRefreshInputs {
            bg_content_changed: true,
            ..settled_backdrop()
        };
        assert!(!shared_refresh_due(&early));

        let late = SharedRefreshInputs {
            since_refresh: Some(std::time::Duration::from_millis(60)),
            ..early
        };
        assert!(shared_refresh_due(&late));
    }

    #[test]
    fn zero_fps_holds_background_content_without_computing_an_interval() {
        let input = SharedRefreshInputs {
            bg_content_changed: true,
            since_refresh: Some(std::time::Duration::from_secs(3600)),
            animate_blur_fps: 0,
            ..settled_backdrop()
        };
        assert!(!shared_refresh_due(&input));
    }

    #[test]
    fn zero_fps_still_follows_the_view() {
        let input = SharedRefreshInputs {
            view_changed: true,
            animate_blur_fps: 0,
            ..settled_backdrop()
        };
        assert!(shared_refresh_due(&input));
    }

    #[test]
    fn zero_fps_still_follows_a_structural_background_change() {
        let input = SharedRefreshInputs {
            bg_structure_changed: true,
            bg_content_changed: true,
            animate_blur_fps: 0,
            ..settled_backdrop()
        };
        assert!(shared_refresh_due(&input));
    }

    #[test]
    fn a_structural_background_change_bypasses_the_fps_cap() {
        let input = SharedRefreshInputs {
            bg_structure_changed: true,
            bg_content_changed: true,
            ..settled_backdrop()
        };
        assert!(shared_refresh_due(&input));
    }

    fn signature(elements: &[(usize, usize)], ids: &[Id]) -> Vec<(Id, CommitCounter)> {
        elements
            .iter()
            .map(|&(id, commits)| (ids[id].clone(), CommitCounter::from(commits)))
            .collect()
    }

    #[test]
    fn new_content_in_the_same_elements_is_not_structural() {
        let ids: Vec<Id> = (0..3).map(|_| Id::new()).collect();
        let before = signature(&[(0, 3), (1, 7)], &ids);
        let after = signature(&[(0, 4), (1, 7)], &ids);

        assert!(!background_structure_changed(&before, &after));
        assert_ne!(before, after, "the content change still has to register");
    }

    #[test]
    fn adding_removing_or_reordering_an_element_is_structural() {
        let ids: Vec<Id> = (0..3).map(|_| Id::new()).collect();
        let before = signature(&[(0, 3), (1, 7)], &ids);

        assert!(background_structure_changed(
            &before,
            &signature(&[(0, 3), (1, 7), (2, 0)], &ids)
        ));
        assert!(background_structure_changed(
            &before,
            &signature(&[(0, 3)], &ids)
        ));
        assert!(background_structure_changed(
            &before,
            &signature(&[(1, 7), (0, 3)], &ids)
        ));
        assert!(!background_structure_changed(&before, &before.clone()));
    }

    const FINGERPRINT_PAD: i32 = 16;

    fn frosted() -> Rectangle<i32, Physical> {
        rect(100, 100, 200, 200)
    }

    fn under_the_window() -> Rectangle<i32, Physical> {
        rect(150, 150, 50, 50)
    }

    type LowerElement = (Id, CommitCounter, Rectangle<i32, Physical>);

    fn lower(
        elements: &[(usize, usize, Rectangle<i32, Physical>)],
        ids: &[Id],
    ) -> Vec<LowerElement> {
        elements
            .iter()
            .map(|&(id, commits, geometry)| {
                (ids[id].clone(), CommitCounter::from(commits), geometry)
            })
            .collect()
    }

    fn stacked(elements: &[(usize, usize)], ids: &[Id]) -> Vec<LowerElement> {
        let placed: Vec<_> = elements
            .iter()
            .map(|&(id, commits)| (id, commits, under_the_window()))
            .collect();
        lower(&placed, ids)
    }

    fn fingerprint(
        lower: &[LowerElement],
        background: &[(Id, CommitCounter)],
    ) -> BackdropFingerprint {
        backdrop_fingerprint(
            lower
                .iter()
                .map(|(id, commit, geometry)| (id, *commit, *geometry)),
            background.iter().map(|(id, commit)| (id, *commit)),
            frosted(),
            FINGERPRINT_PAD,
            None,
        )
    }

    #[test]
    fn new_content_in_a_lower_window_invalidates_the_frost() {
        let ids: Vec<Id> = (0..3).map(|_| Id::new()).collect();
        let background = signature(&[(2, 5)], &ids);

        assert_ne!(
            fingerprint(&stacked(&[(0, 3), (1, 7)], &ids), &background).hash,
            fingerprint(&stacked(&[(0, 3), (1, 8)], &ids), &background).hash,
        );
    }

    #[test]
    fn new_content_in_the_scene_background_does_not() {
        let ids: Vec<Id> = (0..3).map(|_| Id::new()).collect();
        let lower = stacked(&[(0, 3)], &ids);

        assert_eq!(
            fingerprint(&lower, &signature(&[(1, 7), (2, 5)], &ids)).hash,
            fingerprint(&lower, &signature(&[(1, 8), (2, 5)], &ids)).hash,
        );
    }

    #[test]
    fn a_changed_element_set_registers_on_both_sides_of_the_split() {
        let ids: Vec<Id> = (0..4).map(|_| Id::new()).collect();
        let lower = stacked(&[(0, 3), (1, 7)], &ids);
        let background = signature(&[(2, 5)], &ids);
        let settled = fingerprint(&lower, &background).hash;

        for changed in [
            stacked(&[(0, 3)], &ids),
            stacked(&[(1, 7), (0, 3)], &ids),
            stacked(&[(0, 3), (1, 7), (3, 0)], &ids),
        ] {
            assert_ne!(settled, fingerprint(&changed, &background).hash);
        }
        for changed in [
            signature(&[(3, 5)], &ids),
            signature(&[(2, 5), (3, 0)], &ids),
            Vec::new(),
        ] {
            assert_ne!(settled, fingerprint(&lower, &changed).hash);
        }
    }

    #[test]
    fn a_lower_element_clear_of_the_padded_capture_changes_nothing() {
        let ids: Vec<Id> = (0..2).map(|_| Id::new()).collect();
        let beside = rect(400, 100, 50, 50);

        let settled = fingerprint(&lower(&[(0, 3, beside)], &ids), &[]);
        let redrawn = fingerprint(&lower(&[(0, 4, beside)], &ids), &[]);

        assert_eq!(settled.hash, redrawn.hash);
        assert!(!settled.occluded_by_lower);
        assert_eq!(settled.hash, fingerprint(&[], &[]).hash);
    }

    #[test]
    fn a_lower_element_reaching_into_the_padded_capture_registers() {
        let ids: Vec<Id> = (0..2).map(|_| Id::new()).collect();
        let under = under_the_window();
        let in_the_pad_band = rect(88, 88, 4, 4);

        for geometry in [under, in_the_pad_band] {
            let settled = fingerprint(&lower(&[(0, 3, geometry)], &ids), &[]);
            let redrawn = fingerprint(&lower(&[(0, 4, geometry)], &ids), &[]);

            assert_ne!(settled.hash, redrawn.hash);
            assert!(settled.occluded_by_lower);
        }
    }

    #[test]
    fn a_new_cache_takes_the_step_above_its_extent() {
        assert_eq!(quantized_extent(1, 0), 64);
        assert_eq!(quantized_extent(64, 0), 64);
        assert_eq!(quantized_extent(65, 0), 128);
        assert_eq!(quantized_extent(1920, 0), 1920);
        assert_eq!(quantized_extent(1921, 0), 1984);
    }

    #[test]
    fn growth_is_immediate() {
        assert_eq!(quantized_extent(200, 128), 256);
        assert_eq!(quantized_extent(1000, 128), 1024);
    }

    #[test]
    fn a_step_is_given_back_only_past_the_hysteresis_band() {
        assert_eq!(quantized_extent(160, 192), 192);
        assert_eq!(quantized_extent(128, 192), 192);
        assert_eq!(quantized_extent(97, 192), 192);
        assert_eq!(quantized_extent(96, 192), 128);
    }

    #[test]
    fn the_allocation_never_drops_below_one_step() {
        assert_eq!(quantized_extent(1, 64), 64);
        assert_eq!(quantized_extent(0, 64), 64);
    }

    #[test]
    fn an_extent_hovering_on_a_boundary_reallocates_once() {
        let mut alloc = quantized_extent(128, 0);
        let mut changes = 0;
        for live in [129, 127, 130, 126, 128, 129, 127, 131, 125] {
            let next = quantized_extent(live, alloc);
            if next != alloc {
                changes += 1;
            }
            alloc = next;
        }
        assert_eq!(changes, 1);
        assert_eq!(alloc, 192);
    }

    #[test]
    fn a_continuous_zoom_reallocates_per_step_not_per_frame() {
        let mut alloc = quantized_extent(1024, 0);
        let mut changes = 0;
        for live in (128..=1024).rev() {
            let next = quantized_extent(live, alloc);
            assert!(next <= alloc, "a shrinking extent must never grow");
            if next != alloc {
                changes += 1;
            }
            alloc = next;
        }
        assert_eq!(changes, (1024 - 192) / 64);
    }

    #[test]
    fn the_allocation_always_covers_the_live_extent() {
        for current in [0, 64, 128, 192, 1024] {
            for live in [1, 63, 64, 65, 127, 128, 129, 191, 192, 700, 1023, 1024] {
                assert!(quantized_extent(live, current) >= live);
            }
        }
    }

    fn slicers(slicers: usize, coverage: f64) -> SharedPayoff {
        SharedPayoff {
            slicers,
            coverage,
            background_empty: false,
            was_paying: false,
        }
    }

    #[test]
    fn nothing_to_slice_never_pays() {
        assert!(!shared_backdrop_pays(&SharedPayoff {
            was_paying: true,
            ..slicers(0, 4.0)
        }));
    }

    #[test]
    fn a_lone_modest_window_renders_its_own_backdrop() {
        assert!(!shared_backdrop_pays(&slicers(1, 0.42)));
    }

    #[test]
    fn a_lone_window_over_most_of_the_output_still_renders_its_own_backdrop() {
        assert!(!shared_backdrop_pays(&slicers(1, 0.95)));
        assert!(!shared_backdrop_pays(&SharedPayoff {
            was_paying: true,
            ..slicers(1, 4.0)
        }));
    }

    #[test]
    fn several_small_windows_still_render_their_own_backdrops() {
        assert!(!shared_backdrop_pays(&slicers(4, 0.2)));
    }

    #[test]
    fn windows_that_together_outweigh_a_full_output_pass_share_one() {
        assert!(shared_backdrop_pays(&slicers(3, 1.4)));
    }

    #[test]
    fn an_empty_background_never_pays() {
        assert!(!shared_backdrop_pays(&SharedPayoff {
            background_empty: true,
            was_paying: true,
            ..slicers(4, 3.0)
        }));
    }

    #[test]
    fn the_payoff_band_holds_its_decision_both_ways() {
        let between = (SHARED_CLAIM_COVERAGE + SHARED_RELEASE_COVERAGE) / 2.0;
        assert!(!shared_backdrop_pays(&slicers(2, between)));
        assert!(shared_backdrop_pays(&SharedPayoff {
            was_paying: true,
            ..slicers(2, between)
        }));
    }

    #[test]
    fn the_shared_backdrop_is_given_up_below_the_band() {
        assert!(!shared_backdrop_pays(&SharedPayoff {
            was_paying: true,
            ..slicers(2, SHARED_RELEASE_COVERAGE - 0.01)
        }));
    }

    fn captured_mask() -> MaskStamp {
        MaskStamp {
            geometry_generation: 7,
            live: (400, 300).into(),
            full: (400, 300).into(),
            clip_offset: Point::default(),
            regions: None,
        }
    }

    #[test]
    fn an_unchanged_mask_is_reused() {
        let size = (400, 300).into();
        assert!(captured_mask().matches(7, size, size, Point::default(), None));
    }

    #[test]
    fn a_geometry_change_restages_the_mask() {
        let size = (400, 300).into();
        assert!(!captured_mask().matches(8, size, size, Point::default(), None));
    }

    #[test]
    fn a_zoom_step_inside_one_allocation_restages_the_mask() {
        let size = (399, 300).into();
        assert!(!captured_mask().matches(7, size, size, Point::default(), None));
    }

    #[test]
    fn a_region_change_at_rest_restages_the_mask() {
        let stamp = MaskStamp {
            regions: Some(vec![rect(0, 0, 100, 100)]),
            ..captured_mask()
        };
        let live = (400, 300).into();

        let at = Point::default();
        assert!(stamp.matches(7, live, live, at, Some(&[rect(0, 0, 100, 100)])));
        assert!(!stamp.matches(7, live, live, at, Some(&[rect(0, 0, 100, 200)])));
        assert!(!stamp.matches(7, live, live, at, Some(&[])));
        assert!(!stamp.matches(7, live, live, at, None));
        assert!(!captured_mask().matches(7, live, live, at, Some(&[rect(0, 0, 100, 100)])));
    }

    #[test]
    fn a_clip_moved_inside_the_window_restages_the_mask() {
        let live = (400, 300).into();
        assert!(!captured_mask().matches(7, live, live, Point::from((64, 0)), None));
    }

    #[test]
    fn a_zoom_that_keeps_the_clipped_extent_restages_the_mask() {
        let clip = Size::from((1600, 1200));
        let stamp = MaskStamp {
            live: clip,
            full: (2400, 1600).into(),
            ..captured_mask()
        };
        assert!(stamp.matches(7, clip, (2400, 1600).into(), Point::default(), None));
        assert!(!stamp.matches(7, clip, (3600, 2400).into(), Point::default(), None));
    }

    #[test]
    fn a_clipped_request_keeps_its_windows_full_size() {
        let full = rect(40, 40, 3600, 2400);
        let req = clipped(full).unwrap();
        assert_ne!(req.screen_rect.size, full.size, "test setup bug: clipped");
        assert_eq!(req.full_size, full.size);
    }

    const OUTPUT: (i32, i32) = (1600, 1200);

    fn request(
        full: Rectangle<i32, Physical>,
        regions: Option<Vec<Rectangle<i32, Physical>>>,
    ) -> BlurRequestData {
        BlurRequestData {
            surface_id: smithay::reexports::wayland_server::backend::ObjectId::null(),
            screen_rect: full,
            elem_start: 0,
            elem_count: 1,
            trailing_chrome: 0,
            layer: BlurLayer::Normal,
            region_rects: regions.map(Arc::new),
            full_size: full.size,
            clip_offset: Point::default(),
        }
    }

    fn clipped(full: Rectangle<i32, Physical>) -> Option<BlurRequestData> {
        request(full, None).clipped_to_output(OUTPUT.into())
    }

    #[test]
    fn a_magnified_frost_keeps_one_size_while_it_pans() {
        let output = rect(0, 0, OUTPUT.0, OUTPUT.1);
        let mut offsets = Vec::new();
        for pan in (0..256).step_by(7) {
            let full = rect(-5000 + pan, -3000, 20_000, 15_000);
            let req = clipped(full).expect("the window covers the output");
            assert_eq!(
                req.screen_rect.size,
                Size::from((OUTPUT.0 + 128, OUTPUT.1 + 128)),
                "pan {pan}"
            );
            assert!(
                req.screen_rect.contains_rect(output),
                "pan {pan}: {:?} covers the output",
                req.screen_rect
            );
            assert_eq!(req.clip_offset, req.screen_rect.loc - full.loc);
            assert_eq!(
                (req.clip_offset.x % 64, req.clip_offset.y % 64),
                (0, 0),
                "pan {pan}"
            );
            if offsets.last() != Some(&req.clip_offset) {
                offsets.push(req.clip_offset);
            }
        }
        assert!(
            offsets.len() <= 5,
            "a 256 px pan moves the clip once per 64 px: {offsets:?}"
        );
    }

    #[test]
    fn a_magnified_frost_is_clamped_to_its_window() {
        let inside = rect(100, 200, 300, 200);
        let req = clipped(inside).unwrap();
        assert_eq!(req.screen_rect, inside);
        assert_eq!(req.clip_offset, Point::default());

        let wide = rect(400, -10, 5000, 300);
        let req = clipped(wide).unwrap();
        assert_eq!(req.screen_rect.loc, wide.loc);
        assert!(
            req.screen_rect
                .contains_rect(rect(400, 0, OUTPUT.0 - 400, 290))
        );

        let over_the_edge = rect(OUTPUT.0 - 10, 0, 300, 200);
        let req = clipped(over_the_edge).unwrap();
        assert!(
            req.screen_rect
                .contains_rect(rect(OUTPUT.0 - 10, 0, 10, 200))
        );

        assert!(clipped(rect(OUTPUT.0 + 200, 0, 300, 200)).is_none());
        assert!(clipped(rect(-500, 0, 300, 200)).is_none());
    }

    #[test]
    fn a_magnified_frost_moves_and_clips_its_client_regions() {
        let full = rect(-5000, 0, 20_000, 300);
        let on_screen = rect(5100, 10, 400, 100);
        let off_screen = rect(100, 10, 400, 100);
        let req = request(full, Some(vec![on_screen, off_screen]))
            .clipped_to_output(OUTPUT.into())
            .unwrap();
        let offset = req.clip_offset;
        assert_eq!(
            req.region_rects.as_deref().map(|v| v.as_slice()),
            Some(&[rect(on_screen.loc.x - offset.x, 10, 400, 100)][..])
        );

        assert!(
            request(full, Some(vec![off_screen]))
                .clipped_to_output(OUTPUT.into())
                .is_none()
        );
    }

    #[test]
    fn the_pad_pair_is_not_quantized_with_the_rest() {
        for extent in [1, 63, 65, 300, 1919] {
            let live: Size<i32, Physical> = (extent, extent).into();
            let alloc = quantized_alloc(live, Size::default());
            assert_ne!(alloc, live, "the step is what the pads must not follow");

            let pads = pad_extent(live, 16);
            assert_eq!(pads, Size::from((live.w + 32, live.h + 32)));
            assert_ne!(pads, Size::from((alloc.w + 32, alloc.h + 32)));
        }
    }

    fn at_view(x: f64, y: f64, zoom: f64) -> ViewStamp {
        ViewStamp {
            camera: Point::from((x, y)),
            zoom,
            camera_velocity: Point::default(),
            zoom_velocity: 0.0,
            canvas_rect: [0.0; 4],
        }
    }

    #[test]
    fn a_sub_unit_camera_drift_is_a_view_change() {
        let settled = at_view(120.0, 40.0, 4.0);
        let drifting = at_view(120.4, 40.0, 4.0);

        assert_ne!(settled, drifting);
        assert_eq!(
            settled.camera.to_i32_round::<i32>(),
            drifting.camera.to_i32_round::<i32>(),
            "the rounded camera is what missed it"
        );
    }

    #[test]
    fn a_zoom_change_alone_is_a_view_change() {
        assert_ne!(at_view(120.0, 40.0, 1.0), at_view(120.0, 40.0, 1.01));
    }

    #[test]
    fn a_never_captured_view_matches_nothing() {
        assert_ne!(ViewStamp::never_captured(), at_view(0.0, 0.0, 1.0));
        assert_ne!(ViewStamp::never_captured(), ViewStamp::never_captured());
    }

    fn acquired<T: Clone>(
        pool: &mut ScratchPool<T>,
        size: Size<i32, Physical>,
        texture: T,
        budget: usize,
    ) -> T {
        if let Some(hit) = pool.hit(size) {
            return hit;
        }
        pool.make_room(size, budget);
        pool.store(size, texture.clone());
        texture
    }

    #[test]
    fn a_recurring_extent_is_handed_back_instead_of_reallocated() {
        let mut pool: ScratchPool<u32> = ScratchPool::default();
        let size: Size<i32, Physical> = (1920, 200).into();
        let budget = 8 * scratch_bytes(size);

        for frame in 0..10 {
            assert_eq!(acquired(&mut pool, size, frame, budget), 0);
            pool.end_frame();
        }
        assert_eq!(pool.len(), 1);
    }

    #[test]
    fn an_extent_that_stops_recurring_is_dropped() {
        let mut pool: ScratchPool<u32> = ScratchPool::default();
        let size: Size<i32, Physical> = (800, 600).into();
        acquired(&mut pool, size, 1, usize::MAX);

        for _ in 0..SCRATCH_KEEP_FRAMES {
            pool.end_frame();
        }
        assert_eq!(pool.hit(size), Some(1), "still inside the keep window");

        for _ in 0..=SCRATCH_KEEP_FRAMES {
            pool.end_frame();
        }
        assert_eq!(pool.hit(size), None);
    }

    #[test]
    fn the_pool_stays_inside_its_byte_budget() {
        let mut pool: ScratchPool<u32> = ScratchPool::default();
        let budget = 2 * scratch_bytes((1920, 1080).into());

        for i in 0..40 {
            let size: Size<i32, Physical> = (1920, 1000 + i).into();
            pool.make_room(size, budget);
            assert!(
                pool.held_bytes() + scratch_bytes(size) <= budget,
                "{} + {} over budget {budget}",
                pool.held_bytes(),
                scratch_bytes(size)
            );
            pool.store(size, i as u32);
        }
        assert!(pool.len() >= 1, "the newest entry always survives");
    }

    #[test]
    fn eviction_takes_the_least_recently_used_entry() {
        let mut pool: ScratchPool<u32> = ScratchPool::default();
        let bar: Size<i32, Physical> = (1920, 100).into();
        let stale: Size<i32, Physical> = (1920, 900).into();
        let budget = scratch_bytes(bar) + scratch_bytes(stale);

        acquired(&mut pool, stale, 1, budget);
        acquired(&mut pool, bar, 2, budget);
        for _ in 0..5 {
            pool.end_frame();
            pool.hit(bar);
        }

        acquired(&mut pool, (1920, 800).into(), 3, budget);
        assert_eq!(pool.hit(bar), Some(2));
        assert_eq!(pool.hit(stale), None);
    }

    #[test]
    fn a_settled_renderer_never_backs_off() {
        let mut backoff = RenderBackoff::default();
        for _ in 0..10 {
            assert!(backoff.ready());
            backoff.note_success();
        }
    }

    #[test]
    fn repeated_failures_back_off_further_each_time() {
        let mut backoff = RenderBackoff::default();
        let mut waits = Vec::new();

        for _ in 0..4 {
            assert!(backoff.ready());
            backoff.note_failure();
            let mut skipped = 0;
            while !backoff.ready() {
                skipped += 1;
            }
            waits.push(skipped);
        }

        assert_eq!(waits, vec![2, 4, 8, 16]);
    }

    #[test]
    fn the_backoff_is_capped_and_a_success_clears_it() {
        let mut backoff = RenderBackoff::default();
        for _ in 0..50 {
            backoff.note_failure();
        }
        let mut skipped = 0;
        while !backoff.ready() {
            skipped += 1;
        }
        assert_eq!(skipped, BACKOFF_MAX_SKIP);

        backoff.note_failure();
        backoff.note_success();
        assert!(backoff.ready(), "a working renderer is picked up at once");
    }

    #[test]
    fn blur_pad_stays_within_its_clamp() {
        assert_eq!(blur_pad(1.0, 0), 16);
        assert_eq!(blur_pad(8.0, 5), 256);
        assert!((16..=256).contains(&blur_pad(4.0, 3)));
    }

    #[test]
    fn the_pad_takes_the_scale_the_shader_takes() {
        let offset = |scale: f32| 1.5 * scale;
        assert_eq!(blur_pad(offset(1.0), 5), 96);
        assert_eq!(blur_pad(offset(1.5), 5), 144);
        assert_eq!(blur_pad(offset(2.0), 5), 192);
    }
}
