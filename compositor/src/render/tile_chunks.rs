use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;

use calloop::LoopSignal;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexProgram, GlesTexture, Uniform};
use smithay::backend::renderer::{ImportMem, Texture};
use smithay::utils::{Buffer, Logical, Physical, Point, Rectangle, Scale, Size};

use asciiwm::canvas::rel_i32;

use super::background::{shader_camera, tile_camera_period};
use super::elements::chunk_zoom_offsets;
use super::tile_chunks_tiff::{TiffSource, whole_lod};
use super::tile_worker::{TileRequest, WorkerPool};
use super::{PixelSnapRescaleElement, TileShaderElement};

const FALLBACK_MAX_DIM: u32 = 4096;

const TARGET_CHUNK_CANVAS: i32 = 2048;

const LOD0_TARGET_CHUNK_CANVAS: i32 = 1024;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ChunkMeta {
    pub(crate) bytes: u64,
    pub(crate) last_touched_frame: u64,
}

pub struct BgChunkCache {
    pub image_dims: (u32, u32),
    pub image_position: Point<i32, Logical>,
    pub chunk_bg_shader: GlesTexProgram,
    pub chunks: HashMap<(u32, i32, i32), GlesTexture>,
    pub chunk_elements: HashMap<(u32, i32, i32, i64, i64), TileShaderElement>,
    chunk_canvas_sizes: Vec<i32>,
    aggregations: Vec<u32>,
    chunk_meta: HashMap<(u32, i32, i32), ChunkMeta>,
    vram_bytes: u64,
    vram_budget_bytes: u64,
    frame_counter: u64,
    pool: WorkerPool,
    in_flight: HashSet<(u32, i32, i32)>,
    failed: HashSet<(u32, i32, i32)>,
    fallback_texture: GlesTexture,
    fallback_shader: GlesTexProgram,
    fallback_element: Option<TileShaderElement>,
    fallback_uniform_state: Option<(Point<f64, Logical>, i32, i32)>,
    shrunk: bool,
}

impl BgChunkCache {
    pub fn new_from_tiff(
        mut source: TiffSource,
        path: PathBuf,
        chunk_bg_shader: GlesTexProgram,
        fallback_shader: GlesTexProgram,
        renderer: &mut GlesRenderer,
        loop_signal: LoopSignal,
        vram_budget_bytes: u64,
    ) -> Result<Self, String> {
        for (i, meta) in source.lods().iter().enumerate() {
            if meta.tile_dims.0 != meta.tile_dims.1 {
                return Err(format!(
                    "LOD {i}: non-square tile dims {:?} not supported",
                    meta.tile_dims
                ));
            }
        }
        let lod0 = *source.lods().first().ok_or("TIFF has no LOD levels")?;
        let image_dims = lod0.image_dims;
        let n_on_disk = source.lods().len();
        let (mut chunk_canvas_sizes, mut aggregations) = derive_chunk_layout(&source)?;
        let n_after_vips_trunc = chunk_canvas_sizes.len();

        let fallback_lod =
            whole_lod(&source.lods()[..n_after_vips_trunc], FALLBACK_MAX_DIM)? as u32;
        chunk_canvas_sizes.truncate((fallback_lod + 1) as usize);
        aggregations.truncate((fallback_lod + 1) as usize);
        debug_assert_eq!(chunk_canvas_sizes.len(), aggregations.len());
        debug_assert!(!chunk_canvas_sizes.is_empty(), "at least one usable LOD");
        tracing::info!(
            "chunked tile-bg: TIFF has {n_on_disk} pages on disk; {} pass vips ±1 truncation; \
             using LODs 0-{fallback_lod} (LOD {fallback_lod} as fallback plane, {}×{} px); \
             chunk_canvas_sizes={chunk_canvas_sizes:?}, aggregations={aggregations:?}",
            n_after_vips_trunc,
            source.lods()[fallback_lod as usize].image_dims.0,
            source.lods()[fallback_lod as usize].image_dims.1,
        );

        let fallback = source.read_whole_lod(fallback_lod)?;
        let fallback_texture = renderer
            .import_memory(
                &fallback.rgba,
                Fourcc::Abgr8888,
                Size::<i32, Buffer>::from((fallback.width as i32, fallback.height as i32)),
                false,
            )
            .map_err(|e| format!("fallback texture upload: {e}"))?;

        drop(source);
        let pool = WorkerPool::spawn(path, loop_signal)?;

        let image_position = Point::from((-(image_dims.0 as i32) / 2, -(image_dims.1 as i32) / 2));
        Ok(Self {
            image_dims,
            image_position,
            chunk_bg_shader,
            chunks: HashMap::new(),
            chunk_elements: HashMap::new(),
            chunk_canvas_sizes,
            aggregations,
            chunk_meta: HashMap::new(),
            vram_bytes: 0,
            vram_budget_bytes,
            frame_counter: 0,
            pool,
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            fallback_texture,
            fallback_shader,
            fallback_element: None,
            fallback_uniform_state: None,
            shrunk: false,
        })
    }

    pub fn shrink(&mut self) {
        while self.pool.try_recv().is_some() {}
        if self.shrunk {
            return;
        }
        self.shrunk = true;
        self.chunks.clear();
        self.chunk_elements.clear();
        self.chunk_meta.clear();
        self.vram_bytes = 0;
        self.pool.drain_pending();
        self.in_flight.clear();
    }

    pub fn n_lods(&self) -> u32 {
        self.chunk_canvas_sizes.len() as u32
    }

    pub fn chunk_canvas_size_at(&self, lod: u32) -> i32 {
        self.chunk_canvas_sizes[lod as usize]
    }

    pub fn aggregation_at(&self, lod: u32) -> u32 {
        self.aggregations[lod as usize]
    }

    fn exact_span(&self, viewport: Rectangle<f64, Logical>) -> bool {
        let image = self.image_dims.0.max(self.image_dims.1);
        exact_chunk_span(viewport, f64::from(image))
    }

    pub fn ensure_visible_loaded(
        &mut self,
        viewport: Rectangle<f64, Logical>,
        renderer: &mut GlesRenderer,
        zoom: f64,
        upload_budget: usize,
    ) -> usize {
        #[cfg(feature = "profile-with-tracy")]
        let _span = tracy_client::span!("BgChunkCache::ensure_visible_loaded");

        self.shrunk = false;
        self.frame_counter = self.frame_counter.wrapping_add(1);
        let frame = self.frame_counter;

        let uploaded = self.drain_responses(renderer, upload_budget, frame);
        if !self.exact_span(viewport) {
            self.evict_over_budget();
            return uploaded;
        }

        let target_lod = pick_lod(zoom, self.n_lods());
        let target_chunk_size = self.chunk_canvas_size_at(target_lod);
        let visible = visibility_query(
            viewport,
            self.image_position,
            self.image_dims,
            target_chunk_size,
        );
        let mut wanted: HashSet<(i32, i32)> = HashSet::with_capacity(visible.len());
        for (cx, cy, _kx, _ky) in &visible {
            wanted.insert((*cx, *cy));
        }

        let n_lods = self.n_lods();
        let coarsest = n_lods - 1;
        for (cx_t, cy_t) in &wanted {
            let canvas_x = cx_t * target_chunk_size;
            let canvas_y = cy_t * target_chunk_size;
            for try_lod in target_lod..coarsest {
                let try_size = self.chunk_canvas_size_at(try_lod);
                let try_cx = canvas_x.div_euclid(try_size);
                let try_cy = canvas_y.div_euclid(try_size);
                if let Some(m) = self.chunk_meta.get_mut(&(try_lod, try_cx, try_cy)) {
                    m.last_touched_frame = frame;
                }
            }
        }

        let mut enqueued = 0usize;
        if target_lod < coarsest {
            for lod in (target_lod..coarsest).rev() {
                let size = self.chunk_canvas_size_at(lod);
                let visible =
                    visibility_query(viewport, self.image_position, self.image_dims, size);
                let mut at_lod: HashSet<(i32, i32)> = HashSet::with_capacity(visible.len());
                for (cx, cy, _kx, _ky) in &visible {
                    at_lod.insert((*cx, *cy));
                }
                let aggregation = self.aggregation_at(lod);
                for (cx, cy) in at_lod {
                    let key = (lod, cx, cy);
                    if self.chunks.contains_key(&key)
                        || self.in_flight.contains(&key)
                        || self.failed.contains(&key)
                    {
                        continue;
                    }
                    let Ok(cx_u) = u32::try_from(cx) else {
                        continue;
                    };
                    let Ok(cy_u) = u32::try_from(cy) else {
                        continue;
                    };
                    self.in_flight.insert(key);
                    self.pool.enqueue(TileRequest {
                        lod,
                        cx: cx_u,
                        cy: cy_u,
                        aggregation,
                    });
                    enqueued += 1;
                }
            }
        }
        if enqueued > 0 {
            tracing::trace!(
                "chunked tile-bg: enqueued {enqueued} tile(s); {} in-flight",
                self.in_flight.len()
            );
        }
        self.evict_over_budget();
        uploaded
    }

    pub fn has_pending_loads(&self) -> bool {
        !self.in_flight.is_empty()
    }

    pub fn in_flight_len(&self) -> usize {
        self.in_flight.len()
    }

    fn drain_responses(
        &mut self,
        renderer: &mut GlesRenderer,
        upload_budget: usize,
        frame: u64,
    ) -> usize {
        #[cfg(feature = "profile-with-tracy")]
        let _span = tracy_client::span!("BgChunkCache::drain_responses");

        let mut uploaded = 0;
        while uploaded < upload_budget {
            let Some(resp) = self.pool.try_recv() else {
                break;
            };
            let key = (resp.req.lod, resp.req.cx as i32, resp.req.cy as i32);
            if !self.in_flight.remove(&key) {
                continue;
            }
            match resp.result {
                Ok(tile) => {
                    match renderer.import_memory(
                        &tile.rgba,
                        Fourcc::Abgr8888,
                        Size::<i32, Buffer>::from((tile.width as i32, tile.height as i32)),
                        false,
                    ) {
                        Ok(tex) => {
                            let bytes = (tex.width() as u64) * (tex.height() as u64) * 4;
                            self.chunks.insert(key, tex);
                            self.vram_bytes = self.vram_bytes.saturating_add(bytes);
                            self.chunk_meta.insert(
                                key,
                                ChunkMeta {
                                    bytes,
                                    last_touched_frame: frame,
                                },
                            );
                            uploaded += 1;
                        }
                        Err(e) => {
                            tracing::warn!(
                                "chunked tile (LOD {}, {},{}) import_memory: {e}",
                                resp.req.lod,
                                resp.req.cx,
                                resp.req.cy
                            );
                            self.failed.insert(key);
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!(
                        "chunked tile (LOD {}, {},{}) decode: {e}",
                        resp.req.lod,
                        resp.req.cx,
                        resp.req.cy
                    );
                    self.failed.insert(key);
                }
            }
        }
        uploaded
    }

    fn evict_over_budget(&mut self) {
        if self.vram_bytes <= self.vram_budget_bytes {
            return;
        }
        let evicted = evict_lru_to_budget(
            &mut self.chunk_meta,
            &mut self.vram_bytes,
            self.vram_budget_bytes,
        );
        if evicted.is_empty() {
            return;
        }
        let evicted_set: HashSet<(u32, i32, i32)> = evicted.iter().copied().collect();
        for key in &evicted_set {
            self.chunks.remove(key);
        }
        self.chunk_elements
            .retain(|elem_key, _| !evicted_set.contains(&(elem_key.0, elem_key.1, elem_key.2)));
        tracing::debug!(
            "chunked tile-bg: evicted {} tile(s), vram_bytes now {} / {}",
            evicted.len(),
            self.vram_bytes,
            self.vram_budget_bytes
        );
    }
}

const F64_WHOLE_LIMIT: f64 = 9_007_199_254_740_992.0;

pub(crate) fn exact_chunk_span(viewport: Rectangle<f64, Logical>, margin: f64) -> bool {
    [
        viewport.loc.x - margin,
        viewport.loc.y - margin,
        viewport.loc.x + viewport.size.w + margin,
        viewport.loc.y + viewport.size.h + margin,
    ]
    .iter()
    .all(|edge| edge.abs() < F64_WHOLE_LIMIT)
}

pub(crate) fn evict_lru_to_budget<K: Copy + Eq + std::hash::Hash>(
    meta: &mut HashMap<K, ChunkMeta>,
    vram_bytes: &mut u64,
    budget: u64,
) -> Vec<K> {
    let mut evicted = Vec::new();
    if *vram_bytes <= budget {
        return evicted;
    }
    let mut by_age: Vec<(K, u64)> = meta
        .iter()
        .map(|(k, m)| (*k, m.last_touched_frame))
        .collect();
    by_age.sort_unstable_by_key(|(_, t)| *t);
    for (key, _) in by_age {
        if *vram_bytes <= budget {
            break;
        }
        if let Some(m) = meta.remove(&key) {
            *vram_bytes = vram_bytes.saturating_sub(m.bytes);
            evicted.push(key);
        }
    }
    evicted
}

pub(crate) fn pick_lod(zoom: f64, n_lods: u32) -> u32 {
    if n_lods == 0 {
        return 0;
    }
    let last = n_lods - 1;
    if zoom >= 1.0 || !zoom.is_finite() {
        return 0;
    }
    if zoom <= 0.0 {
        return last;
    }
    let raw = -zoom.log2();
    if !raw.is_finite() || raw < 0.0 {
        return 0;
    }
    let target_ceil = raw.ceil() as u32;
    if target_ceil >= last && raw < last as f64 - 1.0 {
        last.saturating_sub(1)
    } else {
        target_ceil.min(last)
    }
}

fn derive_chunk_layout(source: &TiffSource) -> Result<(Vec<i32>, Vec<u32>), String> {
    let lods = source.lods();
    let lod_0_w = lods[0].image_dims.0 as f64;
    let mut raw = Vec::with_capacity(lods.len());
    for (i, meta) in lods.iter().enumerate() {
        let scale = lod_0_w / meta.image_dims.0 as f64;
        let s = (meta.tile_dims.0 as f64 * scale).round() as i32;
        if s <= 0 {
            return Err(format!("LOD {i}: derived canvas chunk size {s} <= 0"));
        }
        raw.push(s);
    }
    for i in 1..raw.len() {
        if raw[i] != 2 * raw[i - 1] {
            tracing::warn!(
                "chunked tile-bg: LOD {i} raw canvas chunk size {} != 2× LOD {} ({}); \
                 truncating pyramid to {} usable LOD(s)",
                raw[i],
                i - 1,
                raw[i - 1],
                i,
            );
            raw.truncate(i);
            break;
        }
    }
    let aggregations = compute_aggregations(&raw, TARGET_CHUNK_CANVAS, LOD0_TARGET_CHUNK_CANVAS);
    let sizes: Vec<i32> = raw
        .iter()
        .zip(&aggregations)
        .map(|(r, a)| r * (*a as i32))
        .collect();
    Ok((sizes, aggregations))
}

pub(crate) fn compute_aggregations(raw_sizes: &[i32], target: i32, lod0_target: i32) -> Vec<u32> {
    let mut agg = vec![1u32; raw_sizes.len()];
    for i in 0..raw_sizes.len() {
        let t = if i == 0 { lod0_target } else { target };
        if raw_sizes[i] > 0 && raw_sizes[i] < t {
            agg[i] = ((t / raw_sizes[i]) as u32).max(1);
        }
    }
    agg
}

pub(crate) fn compute_k_range(
    viewport_min: f64,
    viewport_max: f64,
    image_origin: f64,
    image_size: i32,
) -> Range<i64> {
    if viewport_max <= viewport_min || image_size <= 0 {
        return 0..0;
    }
    let size = f64::from(image_size);
    let k_min = (viewport_min - image_origin).div_euclid(size) as i64;
    let k_max = (viewport_max - 1.0 - image_origin).div_euclid(size) as i64;
    k_min..(k_max + 1)
}

pub(crate) fn chunks_intersecting(
    viewport: Rectangle<f64, Logical>,
    instance_origin: Point<f64, Logical>,
    chunk_canvas_size: i32,
    image_dims: (u32, u32),
) -> Vec<(i32, i32)> {
    if chunk_canvas_size <= 0 {
        return Vec::new();
    }
    let img_w = f64::from(image_dims.0);
    let img_h = f64::from(image_dims.1);

    let rel_min_x = viewport.loc.x - instance_origin.x;
    let rel_min_y = viewport.loc.y - instance_origin.y;
    let rel_max_x = rel_min_x + viewport.size.w;
    let rel_max_y = rel_min_y + viewport.size.h;

    let clip_min_x = rel_min_x.max(0.0);
    let clip_min_y = rel_min_y.max(0.0);
    let clip_max_x = rel_max_x.min(img_w);
    let clip_max_y = rel_max_y.min(img_h);

    if clip_min_x >= clip_max_x || clip_min_y >= clip_max_y {
        return Vec::new();
    }

    let size = f64::from(chunk_canvas_size);
    let cx_min = (clip_min_x / size).floor() as i32;
    let cx_max = ((clip_max_x - 1.0) / size).floor() as i32;
    let cy_min = (clip_min_y / size).floor() as i32;
    let cy_max = ((clip_max_y - 1.0) / size).floor() as i32;

    let mut chunks = Vec::with_capacity(((cx_max - cx_min + 1) * (cy_max - cy_min + 1)) as usize);
    for cy in cy_min..=cy_max {
        for cx in cx_min..=cx_max {
            chunks.push((cx, cy));
        }
    }
    chunks
}

fn instance_origin(
    kx: i64,
    ky: i64,
    image_position: Point<i32, Logical>,
    image_dims: (u32, u32),
) -> Point<f64, Logical> {
    Point::from((
        f64::from(image_position.x) + kx as f64 * f64::from(image_dims.0),
        f64::from(image_position.y) + ky as f64 * f64::from(image_dims.1),
    ))
}

pub(crate) fn chunk_canvas_origin(
    cx: i32,
    cy: i32,
    kx: i64,
    ky: i64,
    image_position: Point<i32, Logical>,
    image_dims: (u32, u32),
    chunk_canvas_size: i32,
) -> Point<f64, Logical> {
    let chunk = f64::from(chunk_canvas_size);
    instance_origin(kx, ky, image_position, image_dims)
        + Point::from((f64::from(cx) * chunk, f64::from(cy) * chunk))
}

pub fn chunk_render_elements(
    cache: &mut BgChunkCache,
    viewport: Rectangle<f64, Logical>,
    camera: Point<f64, Logical>,
    zoom: f64,
    scale: Scale<f64>,
) -> Vec<PixelSnapRescaleElement<TileShaderElement>> {
    #[cfg(feature = "profile-with-tracy")]
    let _span = tracy_client::span!("chunk_render_elements");

    let target_lod = pick_lod(zoom, cache.n_lods());
    let n_lods = cache.n_lods();
    let coarsest = n_lods - 1;

    #[cfg(feature = "profile-with-tracy")]
    {
        static VRAM_PLOT: std::sync::OnceLock<tracy_client::PlotName> = std::sync::OnceLock::new();
        static IN_FLIGHT_PLOT: std::sync::OnceLock<tracy_client::PlotName> =
            std::sync::OnceLock::new();
        static TARGET_LOD_PLOT: std::sync::OnceLock<tracy_client::PlotName> =
            std::sync::OnceLock::new();
        let vram = VRAM_PLOT
            .get_or_init(|| tracy_client::PlotName::new_leak("bg_chunks.vram_mb".to_string()));
        let in_flight = IN_FLIGHT_PLOT
            .get_or_init(|| tracy_client::PlotName::new_leak("bg_chunks.in_flight".to_string()));
        let target = TARGET_LOD_PLOT
            .get_or_init(|| tracy_client::PlotName::new_leak("bg_chunks.target_lod".to_string()));
        if let Some(client) = tracy_client::Client::running() {
            client.plot(*vram, (cache.vram_bytes as f64) / (1024.0 * 1024.0));
            client.plot(*in_flight, cache.in_flight.len() as f64);
            client.plot(*target, target_lod as f64);
        }
    }

    let mut to_render: HashSet<(u32, i32, i32, i64, i64)> = HashSet::new();
    if target_lod < coarsest && cache.exact_span(viewport) {
        let target_chunk_size = cache.chunk_canvas_size_at(target_lod);
        let visible_target = visibility_query(
            viewport,
            cache.image_position,
            cache.image_dims,
            target_chunk_size,
        );
        to_render.reserve(visible_target.len());
        for (cx_t, cy_t, kx, ky) in &visible_target {
            let target_cx_canvas = cx_t * target_chunk_size;
            let target_cy_canvas = cy_t * target_chunk_size;
            for try_lod in target_lod..coarsest {
                let try_size = cache.chunk_canvas_size_at(try_lod);
                let try_cx = target_cx_canvas.div_euclid(try_size);
                let try_cy = target_cy_canvas.div_euclid(try_size);
                if cache.chunks.contains_key(&(try_lod, try_cx, try_cy)) {
                    to_render.insert((try_lod, try_cx, try_cy, *kx, *ky));
                    break;
                }
            }
        }
    }

    cache
        .chunk_elements
        .retain(|key, _| to_render.contains(key));

    let camera_whole = Point::<f64, Logical>::from((camera.x.round(), camera.y.round()));
    let relative = |canvas: Point<f64, Logical>| {
        Point::<i32, Logical>::from((
            rel_i32(canvas.x - camera_whole.x),
            rel_i32(canvas.y - camera_whole.y),
        ))
    };
    let image_dims = cache.image_dims;
    let image_position = cache.image_position;

    let mut ordered: Vec<_> = to_render.into_iter().collect();
    ordered.sort_unstable();

    let mut out = Vec::with_capacity(ordered.len() + 1);
    for key in ordered {
        let (lod, cx, cy, kx, ky) = key;
        let chunk_size = cache.chunk_canvas_size_at(lod);
        let (chunk_w, chunk_h) = chunk_actual_size(cx, cy, image_dims, chunk_size);
        let canvas_origin =
            chunk_canvas_origin(cx, cy, kx, ky, image_position, image_dims, chunk_size);
        let area = Rectangle::new(relative(canvas_origin), Size::from((chunk_w, chunk_h)));
        let opaque = vec![area];

        let tex = cache.chunks.get(&(lod, cx, cy)).unwrap().clone();
        let tex_w = tex.width() as i32;
        let tex_h = tex.height() as i32;
        let elem = cache.chunk_elements.entry(key).or_insert_with(|| {
            TileShaderElement::new(
                cache.chunk_bg_shader.clone(),
                tex,
                tex_w,
                tex_h,
                area,
                Some(opaque.clone()),
                1.0,
                vec![],
                Kind::Unspecified,
            )
        });
        elem.resize(area, Some(opaque));
        let mut elem = PixelSnapRescaleElement::from_element(
            elem.clone(),
            Point::<i32, Physical>::from((0, 0)),
            zoom,
        );
        let (near, far) = chunk_zoom_offsets(area, canvas_origin, camera, scale, zoom);
        elem.nudge_corners(near, far);
        out.push(elem);
    }

    let canvas_w = (viewport.size.w as i32).max(1);
    let canvas_h = (viewport.size.h as i32).max(1);
    let fallback_area = Rectangle::from_size(Size::from((canvas_w, canvas_h)));
    let fallback_opaque = vec![fallback_area];
    let period = tile_camera_period(f64::from(image_dims.0), f64::from(image_dims.1));
    let fallback_uniforms = vec![
        Uniform::new("u_camera", shader_camera(camera, Some(period))),
        Uniform::new("u_tile_size", (image_dims.0 as f32, image_dims.1 as f32)),
        Uniform::new("u_output_size", (canvas_w as f32, canvas_h as f32)),
    ];
    let fallback_tex_w = cache.fallback_texture.width() as i32;
    let fallback_tex_h = cache.fallback_texture.height() as i32;
    let needs_uniform_update = cache.fallback_uniform_state != Some((camera, canvas_w, canvas_h));
    let fb = cache.fallback_element.get_or_insert_with(|| {
        TileShaderElement::new(
            cache.fallback_shader.clone(),
            cache.fallback_texture.clone(),
            fallback_tex_w,
            fallback_tex_h,
            fallback_area,
            Some(fallback_opaque.clone()),
            1.0,
            fallback_uniforms.clone(),
            Kind::Unspecified,
        )
    });
    fb.resize(fallback_area, Some(fallback_opaque));
    if needs_uniform_update {
        fb.update_uniforms(fallback_uniforms);
    }
    out.push(PixelSnapRescaleElement::from_element(
        fb.clone(),
        Point::<i32, Physical>::from((0, 0)),
        zoom,
    ));
    cache.fallback_uniform_state = Some((camera, canvas_w, canvas_h));
    out
}

pub(crate) fn chunk_actual_size(
    cx: i32,
    cy: i32,
    image_dims: (u32, u32),
    chunk_canvas_size: i32,
) -> (i32, i32) {
    let x_px = cx * chunk_canvas_size;
    let y_px = cy * chunk_canvas_size;
    let w = (image_dims.0 as i32 - x_px).clamp(0, chunk_canvas_size);
    let h = (image_dims.1 as i32 - y_px).clamp(0, chunk_canvas_size);
    (w, h)
}

pub(crate) fn visibility_query(
    viewport: Rectangle<f64, Logical>,
    image_position: Point<i32, Logical>,
    image_dims: (u32, u32),
    chunk_canvas_size: i32,
) -> Vec<(i32, i32, i64, i64)> {
    let kx_range = compute_k_range(
        viewport.loc.x,
        viewport.loc.x + viewport.size.w,
        f64::from(image_position.x),
        image_dims.0 as i32,
    );
    let ky_range = compute_k_range(
        viewport.loc.y,
        viewport.loc.y + viewport.size.h,
        f64::from(image_position.y),
        image_dims.1 as i32,
    );

    let mut out = Vec::new();
    for ky in ky_range {
        for kx in kx_range.clone() {
            let origin = instance_origin(kx, ky, image_position, image_dims);
            for (cx, cy) in chunks_intersecting(viewport, origin, chunk_canvas_size, image_dims) {
                out.push((cx, cy, kx, ky));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<f64, Logical> {
        Rectangle::new(Point::from((x, y)), (w, h).into()).to_f64()
    }

    #[test]
    fn k_range_single_instance_at_origin() {
        assert_eq!(compute_k_range(0.0, 100.0, 0.0, 200), 0..1);
    }

    #[test]
    fn k_range_spans_two_instances() {
        assert_eq!(compute_k_range(150.0, 250.0, 0.0, 200), 0..2);
    }

    #[test]
    fn k_range_negative_offset() {
        assert_eq!(compute_k_range(-50.0, 50.0, 0.0, 200), -1..1);
    }

    #[test]
    fn k_range_with_image_origin() {
        assert_eq!(compute_k_range(50.0, 350.0, 100.0, 200), -1..2);
    }

    #[test]
    fn k_range_with_negative_image_origin() {
        assert_eq!(compute_k_range(-50.0, 50.0, -100.0, 200), 0..1);
        assert_eq!(compute_k_range(-150.0, -50.0, -100.0, 200), -1..1);
    }

    #[test]
    fn k_range_empty_viewport() {
        assert_eq!(compute_k_range(100.0, 100.0, 0.0, 200), 0..0);
        assert_eq!(compute_k_range(100.0, 50.0, 0.0, 200), 0..0);
    }

    #[test]
    fn k_range_exact_boundary() {
        assert_eq!(compute_k_range(0.0, 200.0, 0.0, 200), 0..1);
        assert_eq!(compute_k_range(200.0, 400.0, 0.0, 200), 1..2);
    }

    #[test]
    fn chunks_intersecting_inside_single_chunk() {
        let chunks = chunks_intersecting(
            rect(100, 100, 100, 100),
            Point::from((0.0, 0.0)),
            1024,
            (2048, 2048),
        );
        assert_eq!(chunks, vec![(0, 0)]);
    }

    #[test]
    fn chunks_intersecting_spans_horizontal_pair() {
        let chunks = chunks_intersecting(
            rect(1000, 100, 100, 100),
            Point::from((0.0, 0.0)),
            1024,
            (2048, 2048),
        );
        assert_eq!(chunks, vec![(0, 0), (1, 0)]);
    }

    #[test]
    fn chunks_intersecting_spans_2x2() {
        let chunks = chunks_intersecting(
            rect(1000, 1000, 100, 100),
            Point::from((0.0, 0.0)),
            1024,
            (2048, 2048),
        );
        assert_eq!(chunks, vec![(0, 0), (1, 0), (0, 1), (1, 1)]);
    }

    #[test]
    fn chunks_intersecting_clips_past_image_edge() {
        let chunks = chunks_intersecting(
            rect(1500, 0, 1000, 100),
            Point::from((0.0, 0.0)),
            1024,
            (2048, 2048),
        );
        assert_eq!(chunks, vec![(1, 0)]);
    }

    #[test]
    fn chunks_intersecting_viewport_entirely_past_image() {
        let chunks = chunks_intersecting(
            rect(3000, 0, 100, 100),
            Point::from((0.0, 0.0)),
            1024,
            (2048, 2048),
        );
        assert!(chunks.is_empty());
    }

    #[test]
    fn chunks_intersecting_with_instance_origin() {
        let chunks = chunks_intersecting(
            rect(1100, 100, 100, 100),
            Point::from((1000.0, 0.0)),
            1024,
            (2048, 2048),
        );
        assert_eq!(chunks, vec![(0, 0)]);
    }

    #[test]
    fn chunks_intersecting_partial_edge_chunk() {
        let chunks = chunks_intersecting(
            rect(1200, 100, 100, 100),
            Point::from((0.0, 0.0)),
            1024,
            (1500, 1500),
        );
        assert_eq!(chunks, vec![(1, 0)]);
    }

    #[test]
    fn chunk_canvas_origin_basic() {
        assert_eq!(
            chunk_canvas_origin(0, 0, 0, 0, Point::from((0, 0)), (2048, 2048), 1024),
            Point::from((0.0, 0.0))
        );
        assert_eq!(
            chunk_canvas_origin(1, 0, 0, 0, Point::from((0, 0)), (2048, 2048), 1024),
            Point::from((1024.0, 0.0))
        );
        assert_eq!(
            chunk_canvas_origin(0, 1, 0, 0, Point::from((0, 0)), (2048, 2048), 1024),
            Point::from((0.0, 1024.0))
        );
    }

    #[test]
    fn chunk_canvas_origin_with_image_position() {
        assert_eq!(
            chunk_canvas_origin(1, 1, 0, 0, Point::from((500, 500)), (2048, 2048), 1024),
            Point::from((1524.0, 1524.0))
        );
    }

    #[test]
    fn chunk_canvas_origin_with_wrap_offset() {
        assert_eq!(
            chunk_canvas_origin(0, 0, 1, 0, Point::from((0, 0)), (2048, 2048), 1024),
            Point::from((2048.0, 0.0))
        );
        assert_eq!(
            chunk_canvas_origin(0, 0, -1, 0, Point::from((0, 0)), (2048, 2048), 1024),
            Point::from((-2048.0, 0.0))
        );
    }

    #[test]
    fn chunk_actual_size_interior_chunk_is_full() {
        assert_eq!(chunk_actual_size(0, 0, (2048, 2048), 1024), (1024, 1024));
    }

    #[test]
    fn chunk_actual_size_right_edge_partial() {
        assert_eq!(chunk_actual_size(1, 0, (1500, 1500), 1024), (476, 1024));
        assert_eq!(chunk_actual_size(1, 1, (1500, 1500), 1024), (476, 476));
    }

    #[test]
    fn chunk_actual_size_large_non_aligned() {
        assert_eq!(chunk_actual_size(16, 15, (16507, 16196), 1024), (123, 836));
        assert_eq!(chunk_actual_size(0, 0, (16507, 16196), 1024), (1024, 1024));
    }

    #[test]
    fn chunk_actual_size_image_multiple_of_chunk() {
        assert_eq!(chunk_actual_size(3, 2, (4096, 3072), 1024), (1024, 1024));
    }

    #[test]
    fn chunk_actual_size_indices_past_image_zero() {
        assert_eq!(chunk_actual_size(100, 100, (2048, 2048), 1024), (0, 0));
    }

    #[test]
    fn visibility_query_simple_single_instance() {
        let v = visibility_query(
            rect(100, 100, 100, 100),
            Point::from((0, 0)),
            (2048, 2048),
            1024,
        );
        assert_eq!(v, vec![(0, 0, 0, 0)]);
    }

    #[test]
    fn visibility_query_spans_two_instances_horizontally() {
        let v = visibility_query(
            rect(2000, 100, 100, 100),
            Point::from((0, 0)),
            (2048, 2048),
            1024,
        );
        assert!(v.contains(&(1, 0, 0, 0)));
        assert!(v.contains(&(0, 0, 1, 0)));
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn visibility_query_empty_viewport_empty_result() {
        let v = visibility_query(
            rect(100, 100, 0, 0),
            Point::from((0, 0)),
            (2048, 2048),
            1024,
        );
        assert!(v.is_empty());
    }

    #[test]
    fn visibility_query_negative_viewport_with_wrap() {
        let v = visibility_query(
            rect(-100, 0, 200, 100),
            Point::from((0, 0)),
            (2048, 2048),
            1024,
        );
        assert!(v.contains(&(1, 0, -1, 0)));
        assert!(v.contains(&(0, 0, 0, 0)));
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn pick_lod_at_native_zoom_returns_zero() {
        assert_eq!(pick_lod(1.0, 5), 0);
        assert_eq!(pick_lod(2.0, 5), 0);
    }

    #[test]
    fn pick_lod_descends_with_zoom() {
        assert_eq!(pick_lod(0.5, 5), 1);
        assert_eq!(pick_lod(0.25, 5), 2);
        assert_eq!(pick_lod(0.125, 5), 3);
    }

    #[test]
    fn pick_lod_just_below_power_of_two() {
        assert_eq!(pick_lod(0.49, 5), 2);
        assert_eq!(pick_lod(0.51, 5), 1);
    }

    #[test]
    fn pick_lod_last_boundary_is_power_of_two() {
        assert_eq!(pick_lod(0.13, 5), 3);
        assert_eq!(pick_lod(0.12, 5), 4);
    }

    #[test]
    fn pick_lod_clamps_to_last() {
        assert_eq!(pick_lod(0.01, 5), 4);
    }

    #[test]
    fn pick_lod_non_finite_returns_zero() {
        assert_eq!(pick_lod(f64::NAN, 5), 0);
        assert_eq!(pick_lod(f64::INFINITY, 5), 0);
        assert_eq!(pick_lod(f64::NEG_INFINITY, 5), 0);
    }

    fn meta(t: u64, bytes: u64) -> ChunkMeta {
        ChunkMeta {
            bytes,
            last_touched_frame: t,
        }
    }

    #[test]
    fn evict_lru_noop_under_budget() {
        let mut m: HashMap<(u32, i32, i32), ChunkMeta> =
            [((0, 0, 0), meta(10, 100)), ((0, 1, 0), meta(20, 100))]
                .into_iter()
                .collect();
        let mut bytes: u64 = 200;
        let ev = evict_lru_to_budget(&mut m, &mut bytes, 1000);
        assert!(ev.is_empty());
        assert_eq!(bytes, 200);
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn evict_lru_drops_oldest_first() {
        let mut m: HashMap<(u32, i32, i32), ChunkMeta> = [
            ((0, 0, 0), meta(5, 100)),
            ((0, 1, 0), meta(7, 100)),
            ((0, 2, 0), meta(9, 100)),
        ]
        .into_iter()
        .collect();
        let mut bytes: u64 = 300;
        let ev = evict_lru_to_budget(&mut m, &mut bytes, 100);
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0], (0, 0, 0));
        assert_eq!(ev[1], (0, 1, 0));
        assert_eq!(bytes, 100);
        assert!(m.contains_key(&(0, 2, 0)));
    }

    #[test]
    fn evict_lru_stops_at_budget_boundary() {
        let mut m: HashMap<(u32, i32, i32), ChunkMeta> =
            [((0, 0, 0), meta(5, 100)), ((0, 1, 0), meta(7, 100))]
                .into_iter()
                .collect();
        let mut bytes: u64 = 200;
        let ev = evict_lru_to_budget(&mut m, &mut bytes, 100);
        assert_eq!(ev, vec![(0, 0, 0)]);
        assert_eq!(bytes, 100);
        assert!(m.contains_key(&(0, 1, 0)));
    }

    #[test]
    fn evict_lru_handles_byte_saturation() {
        let mut m: HashMap<(u32, i32, i32), ChunkMeta> =
            [((0, 0, 0), meta(5, u64::MAX))].into_iter().collect();
        let mut bytes: u64 = 50;
        let ev = evict_lru_to_budget(&mut m, &mut bytes, 0);
        assert_eq!(ev, vec![(0, 0, 0)]);
        assert_eq!(bytes, 0);
    }

    #[test]
    fn evict_lru_empty_meta_is_noop() {
        let mut m: HashMap<(u32, i32, i32), ChunkMeta> = HashMap::new();
        let mut bytes: u64 = 0;
        let ev = evict_lru_to_budget(&mut m, &mut bytes, 0);
        assert!(ev.is_empty());
        assert_eq!(bytes, 0);
    }

    #[test]
    fn evict_lru_ties_preserve_at_least_one() {
        let mut m: HashMap<(u32, i32, i32), ChunkMeta> =
            [((0, 0, 0), meta(5, 100)), ((0, 1, 0), meta(5, 100))]
                .into_iter()
                .collect();
        let mut bytes: u64 = 200;
        let ev = evict_lru_to_budget(&mut m, &mut bytes, 100);
        assert_eq!(ev.len(), 1);
        assert_eq!(m.len(), 1);
        assert_eq!(bytes, 100);
    }

    #[test]
    fn pick_lod_zero_zoom_returns_last() {
        assert_eq!(pick_lod(0.0, 5), 4);
    }

    #[test]
    fn pick_lod_zero_lods_returns_zero() {
        assert_eq!(pick_lod(0.5, 0), 0);
    }

    #[test]
    fn aggregations_lod_zero_uses_lod0_target() {
        let agg = compute_aggregations(&[256, 512, 1024, 2048], 2048, 1024);
        assert_eq!(agg[0], 4);
    }

    #[test]
    fn aggregations_typical_43k_image() {
        let raw = vec![256, 512, 1024, 2048, 4096, 8192, 16384, 32768];
        let agg = compute_aggregations(&raw, 2048, 1024);
        assert_eq!(agg, vec![4, 4, 2, 1, 1, 1, 1, 1]);
    }

    #[test]
    fn aggregations_final_sizes_monotonic_integer_ratios() {
        let raw = vec![256, 512, 1024, 2048, 4096, 8192];
        let agg = compute_aggregations(&raw, 2048, 1024);
        let sizes: Vec<i32> = raw.iter().zip(&agg).map(|(r, a)| r * *a as i32).collect();
        assert_eq!(sizes, vec![1024, 2048, 2048, 2048, 4096, 8192]);
        for i in 1..sizes.len() {
            let ratio = sizes[i] as f64 / sizes[i - 1] as f64;
            assert!(
                ratio == 1.0 || ratio == 2.0 || ratio == 4.0 || ratio == 8.0,
                "LOD {i} ratio {ratio} is not a power of 2"
            );
            assert!(
                sizes[i] % sizes[i - 1] == 0,
                "LOD {i} ({}) not divisible by LOD {} ({})",
                sizes[i],
                i - 1,
                sizes[i - 1]
            );
        }
    }

    #[test]
    fn aggregations_target_below_raw_keeps_one() {
        let agg = compute_aggregations(&[1024, 2048, 4096], 1024, 1024);
        assert_eq!(agg, vec![1, 1, 1]);
    }

    #[test]
    fn aggregations_empty_input() {
        assert_eq!(compute_aggregations(&[], 2048, 1024), Vec::<u32>::new());
    }

    #[test]
    fn aggregations_zero_raw_clamps_to_one() {
        let agg = compute_aggregations(&[256, 0, 1024], 2048, 1024);
        assert_eq!(agg[1], 1);
        assert_eq!(agg[0], 4);
        assert_eq!(agg[2], 2);
    }

    #[test]
    fn aggregations_single_lod() {
        assert_eq!(compute_aggregations(&[256], 2048, 1024), vec![4]);
    }

    #[test]
    fn a_chunk_span_past_the_exact_range_is_not_exact() {
        let at = |x: f64, y: f64| Rectangle::new(Point::from((x, y)), Size::from((802.0, 602.0)));
        let limit = 2f64.powi(53);
        assert!(exact_chunk_span(at(0.0, 0.0), 0.0));
        assert!(exact_chunk_span(at(-3e12, 3e12), 262_144.0));
        assert!(exact_chunk_span(at(limit - 803.0, 1.0 - limit), 0.0));
        assert!(!exact_chunk_span(at(limit - 802.0, 0.0), 0.0));
        assert!(!exact_chunk_span(at(0.0, -limit), 0.0));
        assert!(!exact_chunk_span(at(limit - 2000.0, 0.0), 2000.0));
        for far in [1e17, -1e17, 1e24, -1e24, f64::MAX] {
            assert!(!exact_chunk_span(at(far, 0.0), 0.0), "{far}");
            assert!(!exact_chunk_span(at(0.0, far), 0.0), "{far}");
        }
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!exact_chunk_span(at(bad, 0.0), 0.0), "{bad}");
        }
    }

    #[test]
    fn far_tiles_are_the_base_tiles_on_translated_instances() {
        let image_position = Point::from((-1024, -768));
        let dims = (2048, 1536);
        let base = rect(-300, 500, 802, 602);
        let want = visibility_query(base, image_position, dims, 1024);
        assert!(!want.is_empty());
        let near_limit = 2f64.powi(53) - 3.0 * 2048.0 * 1536.0;
        for (shift_x, shift_y) in [(3e12, -3e12), (-near_limit, near_limit)] {
            let kx = (shift_x / 2048.0).round() as i64;
            let ky = (shift_y / 1536.0).round() as i64;
            let d = Point::from((kx as f64 * 2048.0, ky as f64 * 1536.0));
            let far = Rectangle::new(base.loc + d, base.size);
            assert!(
                exact_chunk_span(far, 2048.0),
                "test setup: ({shift_x}, {shift_y}) is inside the exact range"
            );
            let got = visibility_query(far, image_position, dims, 1024);
            let moved: Vec<_> = want
                .iter()
                .map(|&(cx, cy, x, y)| (cx, cy, x + kx, y + ky))
                .collect();
            assert_eq!(got, moved, "({shift_x}, {shift_y})");
            for (&(cx, cy, x, y), &(bcx, bcy, bx, by)) in got.iter().zip(&want) {
                assert_eq!(
                    chunk_canvas_origin(cx, cy, x, y, image_position, dims, 1024) - far.loc,
                    chunk_canvas_origin(bcx, bcy, bx, by, image_position, dims, 1024) - base.loc,
                );
            }
        }
    }

    #[test]
    fn visibility_query_centered_image() {
        let v = visibility_query(
            rect(-50, -50, 100, 100),
            Point::from((-1024, -1024)),
            (2048, 2048),
            1024,
        );
        assert!(v.contains(&(0, 0, 0, 0)));
        assert!(v.contains(&(1, 0, 0, 0)));
        assert!(v.contains(&(0, 1, 0, 0)));
        assert!(v.contains(&(1, 1, 0, 0)));
        assert_eq!(v.len(), 4);
    }
}
