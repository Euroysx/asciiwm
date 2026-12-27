use smithay::{
    backend::renderer::{
        Texture,
        element::{
            Element, Id, Kind, RenderElement, UnderlyingStorage, Wrap,
            memory::MemoryRenderBufferRenderElement,
            solid::SolidColorRenderElement,
            surface::{WaylandSurfaceRenderElement, WaylandSurfaceTexture},
            texture::TextureRenderElement,
            utils::RescaleRenderElement,
        },
        gles::{
            GlesError, GlesFrame, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformValue,
            element::PixelShaderElement,
        },
        utils::{CommitCounter, DamageSet, OpaqueRegions},
    },
    utils::{Logical, Physical, Point, Rectangle, Scale, Size, Transform},
};

use smithay::backend::drm::DrmDeviceFd;
use smithay::backend::renderer::Frame;
use smithay::backend::renderer::multigpu::gbm::GbmGlesBackend;

use crate::backend::udev::{MultiGpuFrame, MultiGpuRenderer, MultiGpuRendererError};
use crate::render::bridge::GlesBridge;
use crate::render::renderer::{AsGlesFrame, AsciiRenderer};
use crate::render::shaders::ClipProgram;
use asciiwm::config::AsciiInk;

#[derive(Debug, Clone)]
pub struct TileShaderElement {
    shader: GlesTexProgram,
    texture: GlesTexture,
    pub tex_w: i32,
    pub tex_h: i32,
    id: Id,
    commit_counter: CommitCounter,
    area: Rectangle<i32, Logical>,
    src: Rectangle<f64, smithay::utils::Buffer>,
    opaque_regions: Vec<Rectangle<i32, Logical>>,
    alpha: f32,
    additional_uniforms: Vec<Uniform<'static>>,
    kind: Kind,
}

impl TileShaderElement {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        shader: GlesTexProgram,
        texture: GlesTexture,
        tex_w: i32,
        tex_h: i32,
        area: Rectangle<i32, Logical>,
        opaque_regions: Option<Vec<Rectangle<i32, Logical>>>,
        alpha: f32,
        additional_uniforms: Vec<Uniform<'_>>,
        kind: Kind,
    ) -> Self {
        Self {
            shader,
            texture,
            tex_w,
            tex_h,
            id: Id::new(),
            commit_counter: CommitCounter::default(),
            area,
            src: Rectangle::from_size((tex_w as f64, tex_h as f64).into()),
            opaque_regions: opaque_regions.unwrap_or_default(),
            alpha,
            additional_uniforms: additional_uniforms
                .into_iter()
                .map(|u| u.into_owned())
                .collect(),
            kind,
        }
    }

    pub fn resize(
        &mut self,
        area: Rectangle<i32, Logical>,
        opaque_regions: Option<Vec<Rectangle<i32, Logical>>>,
    ) -> bool {
        let opaque_regions = opaque_regions.unwrap_or_default();
        let size_changed = self.area.size != area.size;
        if self.area != area || self.opaque_regions != opaque_regions {
            self.area = area;
            self.opaque_regions = opaque_regions;
            self.commit_counter.increment();
        }
        size_changed
    }

    pub fn set_src(&mut self, src: Rectangle<f64, smithay::utils::Buffer>) {
        if self.src != src {
            self.src = src;
            self.commit_counter.increment();
        }
    }

    pub fn update_uniforms(&mut self, additional_uniforms: Vec<Uniform<'_>>) {
        self.additional_uniforms = additional_uniforms
            .into_iter()
            .map(|u| u.into_owned())
            .collect();
        self.commit_counter.increment();
    }
}

fn tile_corner_round(area: Rectangle<i32, Logical>, scale: Scale<f64>) -> Rectangle<i32, Physical> {
    let x0 = (area.loc.x as f64 * scale.x).round() as i32;
    let y0 = (area.loc.y as f64 * scale.y).round() as i32;
    let x1 = ((area.loc.x + area.size.w) as f64 * scale.x).round() as i32;
    let y1 = ((area.loc.y + area.size.h) as f64 * scale.y).round() as i32;
    Rectangle::new(
        Point::from((x0, y0)),
        Size::from(((x1 - x0).max(0), (y1 - y0).max(0))),
    )
}

impl Element for TileShaderElement {
    fn id(&self) -> &Id {
        &self.id
    }
    fn current_commit(&self) -> CommitCounter {
        self.commit_counter
    }

    fn src(&self) -> Rectangle<f64, smithay::utils::Buffer> {
        self.src
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        tile_corner_round(self.area, scale)
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        let origin = tile_corner_round(self.area, scale).loc;
        self.opaque_regions
            .iter()
            .map(|region| {
                let mut r = tile_corner_round(*region, scale);
                r.loc -= origin;
                r
            })
            .collect()
    }

    fn alpha(&self) -> f32 {
        self.alpha
    }
    fn kind(&self) -> Kind {
        self.kind
    }
}

impl RenderElement<GlesRenderer> for TileShaderElement {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        _user_data: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), GlesError> {
        frame.render_texture_from_to(
            &self.texture,
            src,
            dst,
            damage,
            opaque_regions,
            Transform::Normal,
            self.alpha,
            Some(&self.shader),
            &self.additional_uniforms,
        )
    }

    #[inline]
    fn underlying_storage(&self, _renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        None
    }
}

impl<'render> RenderElement<MultiGpuRenderer<'render>> for TileShaderElement {
    fn draw(
        &self,
        frame: &mut MultiGpuFrame<'render, '_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        _user_data: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), MultiGpuRendererError<'render>> {
        crate::render::bridge::record_bridged_damage(frame, dst, damage)?;
        let frame = frame.as_gles_frame();
        frame.render_texture_from_to(
            &self.texture,
            src,
            dst,
            damage,
            opaque_regions,
            Transform::Normal,
            self.alpha,
            Some(&self.shader),
            &self.additional_uniforms,
        )?;
        Ok(())
    }

    #[inline]
    fn underlying_storage(
        &self,
        _renderer: &mut MultiGpuRenderer<'render>,
    ) -> Option<UnderlyingStorage<'_>> {
        None
    }
}

pub fn corner_round_rect(
    rect: Rectangle<f64, Physical>,
    scale: Scale<f64>,
) -> Rectangle<i32, Physical> {
    let x0 = (rect.loc.x * scale.x).round() as i32;
    let y0 = (rect.loc.y * scale.y).round() as i32;
    let x1 = ((rect.loc.x + rect.size.w) * scale.x).round() as i32;
    let y1 = ((rect.loc.y + rect.size.h) * scale.y).round() as i32;
    Rectangle::new(
        Point::from((x0, y0)),
        Size::from(((x1 - x0).max(0), (y1 - y0).max(0))),
    )
}

pub fn painted_size(size: Size<f64, Logical>, scale: Scale<f64>) -> Size<i32, Physical> {
    const EPS: f64 = 1e-3;
    let extent = |size: f64, s: f64| ((size * s) - 0.5 - EPS).ceil().max(0.0) as i32;
    Size::from((extent(size.w, scale.x), extent(size.h, scale.y)))
}

pub fn painted_rect(rect: Rectangle<f64, Logical>, scale: Scale<f64>) -> Rectangle<i32, Physical> {
    Rectangle::new(
        Point::from((
            (rect.loc.x * scale.x).round() as i32,
            (rect.loc.y * scale.y).round() as i32,
        )),
        painted_size(rect.size, scale),
    )
}

pub fn zoom_offset_from(
    exact: Point<f64, Physical>,
    placed: Point<i32, Physical>,
    zoom: f64,
) -> Point<i32, Physical> {
    if zoom <= 1.0 {
        return Point::default();
    }
    let axis = |exact: f64, placed: i32| ((exact - f64::from(placed)) * zoom).round() as i32;
    Point::from((axis(exact.x, placed.x), axis(exact.y, placed.y)))
}

pub fn zoom_pixel_offset(
    render_loc: Point<f64, Logical>,
    scale: Scale<f64>,
    zoom: f64,
) -> Point<i32, Physical> {
    let exact = render_loc.to_physical(scale);
    zoom_offset_from(exact, exact.to_i32_round(), zoom)
}

pub fn chunk_zoom_offsets(
    area: Rectangle<i32, Logical>,
    origin: Point<f64, Logical>,
    camera: Point<f64, Logical>,
    scale: Scale<f64>,
    zoom: f64,
) -> (Point<i32, Physical>, Point<i32, Physical>) {
    let corner = |placed: Point<i32, Logical>, canvas: Point<f64, Logical>| {
        zoom_offset_from(
            (canvas - camera).to_physical(scale),
            placed.to_f64().to_physical(scale).to_i32_round(),
            zoom,
        )
    };
    let span = Point::<i32, Logical>::from((area.size.w, area.size.h));
    (
        corner(area.loc, origin),
        corner(area.loc + span, origin + span.to_f64()),
    )
}

#[derive(Debug)]
pub struct PixelSnapRescaleElement<E> {
    element: E,
    origin: Point<i32, Physical>,
    scale: Scale<f64>,
    offset: Point<i32, Physical>,
    far_offset: Point<i32, Physical>,
}

impl<E: Element> PixelSnapRescaleElement<E> {
    pub fn from_element(
        element: E,
        origin: Point<i32, Physical>,
        scale: impl Into<Scale<f64>>,
    ) -> Self {
        Self {
            element,
            origin,
            scale: scale.into(),
            offset: Point::default(),
            far_offset: Point::default(),
        }
    }
}

impl<E> PixelSnapRescaleElement<E> {
    pub fn nudge(&mut self, by: Point<i32, Physical>) {
        self.nudge_corners(by, by);
    }

    pub fn nudge_corners(&mut self, near: Point<i32, Physical>, far: Point<i32, Physical>) {
        self.offset += near;
        self.far_offset += far;
    }
}

impl<E: Element> Element for PixelSnapRescaleElement<E> {
    fn id(&self) -> &smithay::backend::renderer::element::Id {
        self.element.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.element.current_commit()
    }

    fn src(&self) -> Rectangle<f64, smithay::utils::Buffer> {
        self.element.src()
    }

    fn transform(&self) -> Transform {
        self.element.transform()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let mut geo = self.element.geometry(scale);
        geo.loc -= self.origin;
        let mut out = corner_round_rect(geo.to_f64(), self.scale);
        out.loc += self.origin + self.offset;
        let stretch = self.far_offset - self.offset;
        out.size.w = (out.size.w + stretch.x).max(0);
        out.size.h = (out.size.h + stretch.y).max(0);
        out
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        self.element
            .damage_since(scale, commit)
            .into_iter()
            .map(|rect| rect.to_f64().upscale(self.scale).to_i32_up())
            .collect()
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        self.element
            .opaque_regions(scale)
            .into_iter()
            .map(|rect| {
                let x0 = ((rect.loc.x as f64) * self.scale.x).ceil() as i32;
                let y0 = ((rect.loc.y as f64) * self.scale.y).ceil() as i32;
                let x1 = (((rect.loc.x + rect.size.w) as f64) * self.scale.x).floor() as i32;
                let y1 = (((rect.loc.y + rect.size.h) as f64) * self.scale.y).floor() as i32;
                Rectangle::new(
                    Point::from((x0, y0)),
                    Size::from(((x1 - x0).max(0), (y1 - y0).max(0))),
                )
            })
            .filter_map(|rect| {
                if self.far_offset == self.offset {
                    Some(rect)
                } else {
                    rect.intersection(Rectangle::from_size(self.geometry(scale).size))
                }
            })
            .filter(|rect| !rect.is_empty())
            .collect()
    }

    fn alpha(&self) -> f32 {
        self.element.alpha()
    }

    fn kind(&self) -> Kind {
        self.element.kind()
    }

    fn is_framebuffer_effect(&self) -> bool {
        self.element.is_framebuffer_effect()
    }
}

impl<E: RenderElement<GlesRenderer>> RenderElement<GlesRenderer> for PixelSnapRescaleElement<E> {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), GlesError> {
        self.element
            .draw(frame, src, dst, damage, opaque_regions, cache)
    }

    #[inline]
    fn underlying_storage(&self, renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        self.element.underlying_storage(renderer)
    }

    fn capture_framebuffer(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        cache: &smithay::utils::user_data::UserDataMap,
    ) -> Result<(), GlesError> {
        self.element.capture_framebuffer(frame, src, dst, cache)
    }
}

#[derive(Debug)]
pub struct TrimmedElement<E> {
    element: E,
    dst: Rectangle<i32, Physical>,
}

impl<E: Element> TrimmedElement<E> {
    pub fn from_element(element: E, dst: Rectangle<i32, Physical>) -> Self {
        Self { element, dst }
    }
}

impl<E: Element> Element for TrimmedElement<E> {
    fn id(&self) -> &Id {
        self.element.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.element.current_commit()
    }

    fn src(&self) -> Rectangle<f64, smithay::utils::Buffer> {
        self.element.src()
    }

    fn transform(&self) -> Transform {
        self.element.transform()
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.dst
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        let offset = self.element.geometry(scale).loc - self.dst.loc;
        self.element
            .damage_since(scale, commit)
            .into_iter()
            .map(|mut rect| {
                rect.loc += offset;
                rect
            })
            .collect()
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        let inner = self.element.geometry(scale);
        self.element
            .opaque_regions(scale)
            .into_iter()
            .filter_map(|mut rect| {
                rect.loc += inner.loc;
                let mut clipped = rect.intersection(self.dst)?;
                clipped.loc -= self.dst.loc;
                Some(clipped)
            })
            .collect()
    }

    fn alpha(&self) -> f32 {
        self.element.alpha()
    }

    fn kind(&self) -> Kind {
        self.element.kind()
    }

    fn is_framebuffer_effect(&self) -> bool {
        self.element.is_framebuffer_effect()
    }
}

impl<E: RenderElement<GlesRenderer>> RenderElement<GlesRenderer> for TrimmedElement<E> {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), GlesError> {
        self.element
            .draw(frame, src, dst, damage, opaque_regions, cache)
    }

    #[inline]
    fn underlying_storage(&self, renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        self.element.underlying_storage(renderer)
    }

    fn capture_framebuffer(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        cache: &smithay::utils::user_data::UserDataMap,
    ) -> Result<(), GlesError> {
        self.element.capture_framebuffer(frame, src, dst, cache)
    }
}

impl<'render, E> RenderElement<MultiGpuRenderer<'render>> for PixelSnapRescaleElement<E>
where
    E: RenderElement<MultiGpuRenderer<'render>>,
{
    fn draw(
        &self,
        frame: &mut MultiGpuFrame<'render, '_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), MultiGpuRendererError<'render>> {
        self.element
            .draw(frame, src, dst, damage, opaque_regions, cache)
    }

    #[inline]
    fn underlying_storage(
        &self,
        renderer: &mut MultiGpuRenderer<'render>,
    ) -> Option<UnderlyingStorage<'_>> {
        self.element.underlying_storage(renderer)
    }

    fn capture_framebuffer(
        &self,
        frame: &mut MultiGpuFrame<'render, '_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        cache: &smithay::utils::user_data::UserDataMap,
    ) -> Result<(), MultiGpuRendererError<'render>> {
        self.element.capture_framebuffer(frame, src, dst, cache)
    }
}

impl<'render, E> RenderElement<MultiGpuRenderer<'render>> for TrimmedElement<E>
where
    E: RenderElement<MultiGpuRenderer<'render>>,
{
    fn draw(
        &self,
        frame: &mut MultiGpuFrame<'render, '_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), MultiGpuRendererError<'render>> {
        self.element
            .draw(frame, src, dst, damage, opaque_regions, cache)
    }

    #[inline]
    fn underlying_storage(
        &self,
        renderer: &mut MultiGpuRenderer<'render>,
    ) -> Option<UnderlyingStorage<'_>> {
        self.element.underlying_storage(renderer)
    }

    fn capture_framebuffer(
        &self,
        frame: &mut MultiGpuFrame<'render, '_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        cache: &smithay::utils::user_data::UserDataMap,
    ) -> Result<(), MultiGpuRendererError<'render>> {
        self.element.capture_framebuffer(frame, src, dst, cache)
    }
}

#[derive(Debug)]
pub struct Nudged<E> {
    element: E,
    offset: Point<i32, Physical>,
}

impl<E> Nudged<E> {
    pub fn new(element: E) -> Self {
        Self {
            element,
            offset: Point::default(),
        }
    }

    pub fn nudge(&mut self, by: Point<i32, Physical>) {
        self.offset += by;
    }
}

impl<E: Element> Element for Nudged<E> {
    fn id(&self) -> &Id {
        self.element.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.element.current_commit()
    }

    fn src(&self) -> Rectangle<f64, smithay::utils::Buffer> {
        self.element.src()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let mut geo = self.element.geometry(scale);
        geo.loc += self.offset;
        geo
    }

    fn transform(&self) -> Transform {
        self.element.transform()
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        self.element.damage_since(scale, commit)
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        self.element.opaque_regions(scale)
    }

    fn alpha(&self) -> f32 {
        self.element.alpha()
    }

    fn kind(&self) -> Kind {
        self.element.kind()
    }

    fn is_framebuffer_effect(&self) -> bool {
        self.element.is_framebuffer_effect()
    }
}

impl<E: RenderElement<GlesRenderer>> RenderElement<GlesRenderer> for Nudged<E> {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), GlesError> {
        self.element
            .draw(frame, src, dst, damage, opaque_regions, cache)
    }

    #[inline]
    fn underlying_storage(&self, renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        self.element.underlying_storage(renderer)
    }

    fn capture_framebuffer(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        cache: &smithay::utils::user_data::UserDataMap,
    ) -> Result<(), GlesError> {
        self.element.capture_framebuffer(frame, src, dst, cache)
    }
}

impl<'render, E> RenderElement<MultiGpuRenderer<'render>> for Nudged<E>
where
    E: RenderElement<MultiGpuRenderer<'render>>,
{
    fn draw(
        &self,
        frame: &mut MultiGpuFrame<'render, '_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), MultiGpuRendererError<'render>> {
        self.element
            .draw(frame, src, dst, damage, opaque_regions, cache)
    }

    #[inline]
    fn underlying_storage(
        &self,
        renderer: &mut MultiGpuRenderer<'render>,
    ) -> Option<UnderlyingStorage<'_>> {
        self.element.underlying_storage(renderer)
    }

    fn capture_framebuffer(
        &self,
        frame: &mut MultiGpuFrame<'render, '_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        cache: &smithay::utils::user_data::UserDataMap,
    ) -> Result<(), MultiGpuRendererError<'render>> {
        self.element.capture_framebuffer(frame, src, dst, cache)
    }
}

#[derive(Debug)]
pub struct WindowTransformElement<E> {
    element: E,
    origin: Point<f64, Physical>,
    offset: Point<f64, Physical>,
    scale: Scale<f64>,
}

impl<E> WindowTransformElement<E> {
    pub fn new(
        element: E,
        origin: Point<f64, Physical>,
        offset: Point<f64, Physical>,
        scale: Scale<f64>,
    ) -> Self {
        Self {
            element,
            origin,
            offset,
            scale,
        }
    }

    pub fn element_mut(&mut self) -> &mut E {
        &mut self.element
    }

    fn transform_rect(&self, rect: Rectangle<i32, Physical>) -> Rectangle<i32, Physical> {
        let x0 = self.origin.x + (rect.loc.x as f64 - self.origin.x) * self.scale.x + self.offset.x;
        let y0 = self.origin.y + (rect.loc.y as f64 - self.origin.y) * self.scale.y + self.offset.y;
        let x1 = self.origin.x
            + ((rect.loc.x + rect.size.w) as f64 - self.origin.x) * self.scale.x
            + self.offset.x;
        let y1 = self.origin.y
            + ((rect.loc.y + rect.size.h) as f64 - self.origin.y) * self.scale.y
            + self.offset.y;
        Rectangle::new(
            Point::from((x0.round() as i32, y0.round() as i32)),
            Size::from((
                (x1.round() as i32 - x0.round() as i32).max(0),
                (y1.round() as i32 - y0.round() as i32).max(0),
            )),
        )
    }
}

impl<E: Element> Element for WindowTransformElement<E> {
    fn id(&self) -> &Id {
        self.element.id()
    }
    fn current_commit(&self) -> CommitCounter {
        self.element.current_commit()
    }
    fn src(&self) -> Rectangle<f64, smithay::utils::Buffer> {
        self.element.src()
    }
    fn transform(&self) -> Transform {
        self.element.transform()
    }
    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.transform_rect(self.element.geometry(scale))
    }
    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        self.element
            .damage_since(scale, commit)
            .into_iter()
            .map(|rect| rect.to_f64().upscale(self.scale).to_i32_up())
            .collect()
    }
    fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        OpaqueRegions::default()
    }
    fn alpha(&self) -> f32 {
        self.element.alpha()
    }
    fn kind(&self) -> Kind {
        self.element.kind()
    }
}

impl<E: RenderElement<GlesRenderer>> RenderElement<GlesRenderer> for WindowTransformElement<E> {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), GlesError> {
        self.element
            .draw(frame, src, dst, damage, opaque_regions, cache)
    }

    fn underlying_storage(&self, renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        self.element.underlying_storage(renderer)
    }
}

impl<'render, E> RenderElement<MultiGpuRenderer<'render>> for WindowTransformElement<E>
where
    E: RenderElement<MultiGpuRenderer<'render>>,
{
    fn draw(
        &self,
        frame: &mut MultiGpuFrame<'render, '_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), MultiGpuRendererError<'render>> {
        self.element
            .draw(frame, src, dst, damage, opaque_regions, cache)
    }

    fn underlying_storage(
        &self,
        renderer: &mut MultiGpuRenderer<'render>,
    ) -> Option<UnderlyingStorage<'_>> {
        self.element.underlying_storage(renderer)
    }
}

awm_render_elements! {
    OutputRenderElements<R> => {
        Background = GlesBridge<RescaleRenderElement<PixelShaderElement>>,
        TileBg = RescaleRenderElement<TileShaderElement>,
        TileBgChunk = PixelSnapRescaleElement<TileShaderElement>,
        WallpaperBg = TileShaderElement,
        Decoration = PixelSnapRescaleElement<MemoryRenderBufferRenderElement<R>>,
        TrimmedDecoration = PixelSnapRescaleElement<TrimmedElement<MemoryRenderBufferRenderElement<R>>>,
        TrimmedFill = PixelSnapRescaleElement<TrimmedElement<GlesBridge<PixelShaderElement>>>,
        Window = PixelSnapRescaleElement<WaylandSurfaceRenderElement<R>>,
        CsdWindow = PixelSnapRescaleElement<RoundedCornerElement<R>>,
        AnimatedDecoration = WindowTransformElement<PixelSnapRescaleElement<MemoryRenderBufferRenderElement<R>>>,
        AnimatedTrimmedDecoration = WindowTransformElement<PixelSnapRescaleElement<TrimmedElement<MemoryRenderBufferRenderElement<R>>>>,
        AnimatedTrimmedFill = WindowTransformElement<PixelSnapRescaleElement<TrimmedElement<GlesBridge<PixelShaderElement>>>>,
        AnimatedWindow = WindowTransformElement<PixelSnapRescaleElement<WaylandSurfaceRenderElement<R>>>,
        AnimatedCsdWindow = WindowTransformElement<PixelSnapRescaleElement<RoundedCornerElement<R>>>,
        Chrome = Nudged<GlesBridge<RescaleRenderElement<PixelShaderElement>>>,
        AnimatedChrome = WindowTransformElement<Nudged<GlesBridge<RescaleRenderElement<PixelShaderElement>>>>,
        ClosingWindow = WindowTransformElement<GlesBridge<TextureRenderElement<GlesTexture>>>,
        ClosingSnapshot = WindowTransformElement<TrimmedElement<GlesBridge<TextureRenderElement<GlesTexture>>>>,
        Layer = WaylandSurfaceRenderElement<R>,
        Cursor = MemoryRenderBufferRenderElement<R>,
        CursorSurface = Wrap<WaylandSurfaceRenderElement<R>>,
        Blur = GlesBridge<TextureRenderElement<GlesTexture>>,
        Solid = SolidColorRenderElement,
    }
}

impl<R: AsciiRenderer> OutputRenderElements<R> {
    pub fn nudge(&mut self, by: Point<i32, Physical>) {
        match self {
            Self::TileBgChunk(e) => e.nudge(by),
            Self::Decoration(e) => e.nudge(by),
            Self::TrimmedDecoration(e) => e.nudge(by),
            Self::TrimmedFill(e) => e.nudge(by),
            Self::Window(e) => e.nudge(by),
            Self::CsdWindow(e) => e.nudge(by),
            Self::Chrome(e) => e.nudge(by),
            Self::AnimatedDecoration(e) => e.element_mut().nudge(by),
            Self::AnimatedTrimmedDecoration(e) => e.element_mut().nudge(by),
            Self::AnimatedTrimmedFill(e) => e.element_mut().nudge(by),
            Self::AnimatedWindow(e) => e.element_mut().nudge(by),
            Self::AnimatedCsdWindow(e) => e.element_mut().nudge(by),
            Self::AnimatedChrome(e) => e.element_mut().nudge(by),
            Self::Background(_)
            | Self::TileBg(_)
            | Self::WallpaperBg(_)
            | Self::ClosingWindow(_)
            | Self::ClosingSnapshot(_)
            | Self::Layer(_)
            | Self::Cursor(_)
            | Self::CursorSurface(_)
            | Self::Blur(_)
            | Self::Solid(_) => {}
        }
    }
}

pub(super) struct ClipUniforms {
    pub input_to_geo: [f32; 9],
    pub sample_bounds: [f32; 4],
    pub clip: Rectangle<i32, Physical>,
}

fn painted_texels(
    size: Size<i32, Logical>,
    texels: Size<i32, smithay::utils::Buffer>,
) -> Size<i32, smithay::utils::Buffer> {
    let axis = |size: i32, texels: i32| {
        let (size, texels) = (i64::from(size.max(1)), i64::from(texels));
        let scale_120 = (240 * texels + size) / (2 * size);
        texels - i64::from(size * scale_120 == 120 * texels - 60)
    };
    Size::from((axis(size.w, texels.w) as i32, axis(size.h, texels.h) as i32))
}

pub(super) fn clip_uniforms(
    elem: Rectangle<i32, Physical>,
    painted: Rectangle<i32, Physical>,
    zoom: f64,
    src: Rectangle<f64, smithay::utils::Buffer>,
    texels: Size<i32, smithay::utils::Buffer>,
    drawn: Size<i32, smithay::utils::Buffer>,
    y_inverted: bool,
) -> ClipUniforms {
    let elem_geo = corner_round_rect(elem.to_f64(), Scale::from(zoom));
    let geo = corner_round_rect(painted.to_f64(), Scale::from(zoom));

    let elem_off_x = (i64::from(elem_geo.loc.x) - i64::from(geo.loc.x)) as f32;
    let elem_off_y = (i64::from(elem_geo.loc.y) - i64::from(geo.loc.y)) as f32;
    let elem_w = elem_geo.size.w.max(1) as f32;
    let elem_h = elem_geo.size.h.max(1) as f32;

    let geo_w = geo.size.w.max(1) as f32;
    let geo_h = geo.size.h.max(1) as f32;

    let buf_w = (texels.w.max(1)) as f32;
    let buf_h = (texels.h.max(1)) as f32;

    let src_x = src.loc.x as f32;
    let src_y = src.loc.y as f32;
    let src_w = (src.size.w.max(1.0)) as f32;
    let src_h = (src.size.h.max(1.0)) as f32;

    let sx = (buf_w / src_w) * (elem_w / geo_w);
    let sy = (buf_h / src_h) * (elem_h / geo_h);
    let tx = -(src_x / src_w) * (elem_w / geo_w) + elem_off_x / geo_w;
    let ty = -(src_y / src_h) * (elem_h / geo_h) + elem_off_y / geo_h;

    let input_to_geo: [f32; 9] = if y_inverted {
        [sx, 0.0, 0.0, 0.0, -sy, 0.0, tx, sy + ty, 1.0]
    } else {
        [sx, 0.0, 0.0, 0.0, sy, 0.0, tx, ty, 1.0]
    };

    let span = |src_loc: f64,
                src_len: f64,
                elem: (i32, i32),
                painted: (i32, i32),
                buf: i32,
                drawn: i32| {
        let per_px = src_len / f64::from(elem.1.max(1));
        let inset = 0.5 * per_px.min(1.0);
        let at = |px: i64| src_loc + (px - i64::from(elem.0)) as f64 * per_px;
        let painted_end = i64::from(painted.0) + i64::from(painted.1);
        let lo = at(i64::from(painted.0)) + inset;
        let mut hi = at(painted_end) - inset;
        if drawn < buf && painted_end <= i64::from(elem.0) + i64::from(elem.1) {
            hi = hi.min(f64::from(drawn) - 0.5);
        }
        let hi = hi.max(lo);
        let buf = f64::from(buf.max(1));
        (lo / buf, hi / buf)
    };
    let (u0, u1) = span(
        src.loc.x,
        src.size.w,
        (elem.loc.x, elem.size.w),
        (painted.loc.x, painted.size.w),
        texels.w,
        drawn.w,
    );
    let (v0, v1) = span(
        src.loc.y,
        src.size.h,
        (elem.loc.y, elem.size.h),
        (painted.loc.y, painted.size.h),
        texels.h,
        drawn.h,
    );
    let (v0, v1) = if y_inverted {
        (1.0 - v1, 1.0 - v0)
    } else {
        (v0, v1)
    };

    ClipUniforms {
        input_to_geo,
        sample_bounds: [u0 as f32, v0 as f32, u1 as f32, v1 as f32],
        clip: geo,
    }
}

pub struct RoundedCornerElement<R: AsciiRenderer> {
    inner: WaylandSurfaceRenderElement<R>,
    shader: ClipProgram,
    geometry: Rectangle<f64, Logical>,
    corner_radius: [f32; 4],
    output_scale: f64,
    zoom: f64,
}

impl<R: AsciiRenderer> RoundedCornerElement<R> {
    pub fn new(
        inner: WaylandSurfaceRenderElement<R>,
        shader: ClipProgram,
        geometry: Rectangle<f64, Logical>,
        corner_radius: [f32; 4],
        output_scale: f64,
        zoom: f64,
    ) -> Self {
        Self {
            inner,
            shader,
            geometry,
            corner_radius,
            output_scale,
            zoom,
        }
    }

    fn has_rounding(&self) -> bool {
        self.corner_radius.iter().any(|r| *r > 0.0)
    }

    fn corner_cutouts(&self, scale: Scale<f64>) -> [Rectangle<i32, Physical>; 4] {
        let geo = painted_rect(self.geometry, scale);
        let r_px = |r: f32| {
            if r <= 0.0 {
                0
            } else {
                (r as f64 * scale.x).ceil() as i32 + 1
            }
        };
        let (w, h) = (geo.size.w, geo.size.h);
        let rtl = r_px(self.corner_radius[0]);
        let rtr = r_px(self.corner_radius[1]);
        let rbr = r_px(self.corner_radius[2]);
        let rbl = r_px(self.corner_radius[3]);
        [
            Rectangle::new((0, 0).into(), (rtl, rtl).into()),
            Rectangle::new((w - rtr, 0).into(), (rtr, rtr).into()),
            Rectangle::new((w - rbr, h - rbr).into(), (rbr, rbr).into()),
            Rectangle::new((0, h - rbl).into(), (rbl, rbl).into()),
        ]
    }

    fn compute_uniforms(&self, y_inverted: bool) -> Vec<Uniform<'static>> {
        let scale = Scale::from(self.output_scale);
        let aa_scale = (self.output_scale * self.zoom) as f32;
        let texels = match self.inner.texture() {
            WaylandSurfaceTexture::Texture(texture) => texture.size(),
            WaylandSurfaceTexture::SolidColor(_) => Size::from((1, 1)),
        };
        let src = self.inner.src();
        let drawn = if src == Rectangle::from_size(texels.to_f64()) {
            painted_texels(self.inner.view().dst, texels)
        } else {
            texels
        };
        let clip = clip_uniforms(
            self.inner.geometry(scale),
            painted_rect(self.geometry, scale),
            self.zoom,
            src,
            texels,
            drawn,
            y_inverted,
        );

        let geo_size_logical = (
            clip.clip.size.w as f32 / aa_scale,
            clip.clip.size.h as f32 / aa_scale,
        );

        self.shader.uniforms(vec![
            Uniform::new("aa_scale", aa_scale),
            Uniform::new("geo_size", geo_size_logical),
            Uniform::new(
                "corner_radius",
                (
                    self.corner_radius[0],
                    self.corner_radius[1],
                    self.corner_radius[2],
                    self.corner_radius[3],
                ),
            ),
            Uniform::new(
                "input_to_geo",
                UniformValue::Matrix3x3 {
                    matrices: vec![clip.input_to_geo],
                    transpose: false,
                },
            ),
            Uniform::new("sample_bounds", clip.sample_bounds),
        ])
    }
}

impl<R: AsciiRenderer> Element for RoundedCornerElement<R> {
    fn id(&self) -> &Id {
        self.inner.id()
    }
    fn current_commit(&self) -> CommitCounter {
        self.inner.current_commit()
    }
    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.inner.location(scale)
    }
    fn src(&self) -> Rectangle<f64, smithay::utils::Buffer> {
        self.inner.src()
    }
    fn transform(&self) -> Transform {
        self.inner.transform()
    }
    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.inner.geometry(scale)
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        let damage = self.inner.damage_since(scale, commit);
        let mut geo = painted_rect(self.geometry, scale);
        geo.loc -= self.geometry(scale).loc;
        let reach = if self.shader.ink.is_some() {
            Point::from((
                (AsciiInk::REACH.0 * scale.x).ceil() as i32,
                (AsciiInk::REACH.1 * scale.y).ceil() as i32,
            ))
        } else {
            Point::default()
        };
        damage
            .into_iter()
            .map(|mut rect: Rectangle<i32, Physical>| {
                rect.loc -= reach;
                rect.size += (reach.x * 2, reach.y * 2).into();
                rect
            })
            .filter_map(|rect| rect.intersection(geo))
            .collect()
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        let regions = self.inner.opaque_regions(scale);
        if regions.is_empty() {
            return regions;
        }
        let mut geo = painted_rect(self.geometry, scale);
        geo.loc -= self.geometry(scale).loc;
        if geo.size.w > 2 && geo.size.h > 2 {
            geo.loc.x += 1;
            geo.loc.y += 1;
            geo.size.w -= 2;
            geo.size.h -= 2;
        } else {
            return OpaqueRegions::default();
        }
        let clipped: Vec<_> = regions
            .into_iter()
            .filter_map(|rect| rect.intersection(geo))
            .collect();
        if clipped.is_empty() || !self.has_rounding() {
            return clipped.into_iter().collect();
        }
        let offset = geo.loc;
        let corners: Vec<Rectangle<i32, Physical>> = self
            .corner_cutouts(scale)
            .into_iter()
            .map(|mut r| {
                r.loc += offset;
                r
            })
            .collect();
        Rectangle::subtract_rects_many(clipped, corners)
            .into_iter()
            .collect()
    }

    fn alpha(&self) -> f32 {
        let alpha = self.inner.alpha();
        match self.shader.ink {
            Some(ink) => alpha - f32::from(ink.mark()) * 2e-7,
            None => alpha,
        }
    }
    fn kind(&self) -> Kind {
        self.inner.kind()
    }
}

impl RenderElement<GlesRenderer> for RoundedCornerElement<GlesRenderer> {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        user_data: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), GlesError> {
        if self.inner.transform() != Transform::Normal {
            return self
                .inner
                .draw(frame, src, dst, damage, opaque_regions, user_data);
        }
        let y_inverted = matches!(
            self.inner.texture(),
            WaylandSurfaceTexture::Texture(texture) if texture.is_y_inverted()
        );
        frame.override_default_tex_program(
            self.shader.program.clone(),
            self.compute_uniforms(y_inverted),
        );
        let result = self
            .inner
            .draw(frame, src, dst, damage, opaque_regions, user_data);
        frame.clear_tex_program_override();
        result
    }

    fn underlying_storage(&self, renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        if self.shader.ink.is_some() {
            return None;
        }
        self.inner.underlying_storage(renderer)
    }
}

impl<'render> RenderElement<MultiGpuRenderer<'render>>
    for RoundedCornerElement<MultiGpuRenderer<'render>>
{
    fn draw(
        &self,
        frame: &mut MultiGpuFrame<'render, '_, '_>,
        src: Rectangle<f64, smithay::utils::Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        user_data: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), MultiGpuRendererError<'render>> {
        if self.inner.transform() != Transform::Normal {
            return self
                .inner
                .draw(frame, src, dst, damage, opaque_regions, user_data);
        }
        let y_inverted = match self.inner.texture() {
            WaylandSurfaceTexture::Texture(texture) => texture
                .get::<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>(
                    &frame.as_gles_frame().context_id(),
                )
                .is_some_and(|texture| texture.is_y_inverted()),
            WaylandSurfaceTexture::SolidColor(_) => false,
        };
        frame.as_gles_frame().override_default_tex_program(
            self.shader.program.clone(),
            self.compute_uniforms(y_inverted),
        );
        let result = self
            .inner
            .draw(frame, src, dst, damage, opaque_regions, user_data);
        frame.as_gles_frame().clear_tex_program_override();
        result
    }

    fn underlying_storage(
        &self,
        renderer: &mut MultiGpuRenderer<'render>,
    ) -> Option<UnderlyingStorage<'_>> {
        if self.shader.ink.is_some() {
            return None;
        }
        self.inner.underlying_storage(renderer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay::backend::renderer::damage::OutputDamageTracker;

    fn logical(x: f64, y: f64, w: f64, h: f64) -> Rectangle<f64, Logical> {
        Rectangle::new(Point::from((x, y)), Size::from((w, h)))
    }

    #[test]
    fn painted_rect_matches_rounding_off_a_tie() {
        for (rect, scale) in [
            (logical(10.0, 20.0, 100.0, 50.0), 2.0),
            (logical(10.0, 20.0, 1692.0, 1052.0), 1.5),
            (logical(0.0, 0.0, 203.0, 203.0), 1.25),
        ] {
            let scale = Scale::from(scale);
            let rounded: Rectangle<i32, Physical> = rect.to_physical_precise_round(scale);
            assert_eq!(painted_rect(rect, scale), rounded, "{rect:?} at {scale:?}");
        }
    }

    #[test]
    fn painted_rect_rounds_a_tie_down_and_the_origin_normally() {
        let rect = logical(10.6, 10.4, 1693.0, 1053.0);
        let scale = Scale::from(1.5);
        let rounded: Rectangle<i32, Physical> = rect.to_physical_precise_round(scale);

        let painted = painted_rect(rect, scale);
        assert_eq!(painted.loc, rounded.loc);
        assert_eq!(painted.size, Size::from((2539, 1579)));
        assert_eq!(rounded.size, Size::from((2540, 1580)));

        assert_eq!(
            painted_rect(rect, Scale::from(1.0)).loc,
            Point::from((11, 10))
        );
    }

    #[test]
    fn painted_rect_epsilon_survives_float_noise() {
        assert_eq!((215.0f64 * 1.1 - 0.5).ceil() as i32, 237);
        assert_eq!(
            painted_rect(logical(0.0, 0.0, 215.0, 215.0), Scale::from(1.1))
                .size
                .w,
            236
        );
    }

    #[test]
    fn painted_rect_of_an_ssd_body_keeps_the_bar_band_whole() {
        let scale = Scale::from(1.5);
        let bar = 60.0 / 1.5;
        let painted = painted_rect(logical(10.6, 10.4 - bar, 1693.0, 1053.0 + bar), scale);
        let content_top = (10.4f64 * 1.5).round() as i32;
        assert_eq!(painted.loc.y, content_top - 60);
        assert_eq!(painted.loc.y + painted.size.h, content_top + 1579);
    }

    fn surface_rect(
        loc: Point<f64, Logical>,
        size: Size<f64, Logical>,
        scale: Scale<f64>,
    ) -> Rectangle<i32, Physical> {
        let origin: Point<i32, Physical> = loc.to_physical_precise_round(scale);
        let far = (size.to_physical(scale).to_point() + origin.to_f64()).to_i32_round();
        Rectangle::new(origin, (far - origin).to_size())
    }

    fn clipped_window(
        loc: Point<f64, Logical>,
        margin: i32,
        size: (i32, i32),
        scale: Scale<f64>,
        density: f64,
    ) -> (
        Rectangle<i32, Physical>,
        Rectangle<f64, Logical>,
        Size<i32, smithay::utils::Buffer>,
    ) {
        let margin = f64::from(margin);
        let surface = Size::from((
            f64::from(size.0) + 2.0 * margin,
            f64::from(size.1) + 2.0 * margin,
        ));
        let geometry = Rectangle::new(
            loc + Point::from((margin, margin)),
            Size::from((f64::from(size.0), f64::from(size.1))),
        );
        let texels = Size::from((
            (surface.w * density).round() as i32,
            (surface.h * density).round() as i32,
        ));
        (surface_rect(loc, surface, scale), geometry, texels)
    }

    fn clip_edges_on_screen(
        elem: Rectangle<i32, Physical>,
        geometry: Rectangle<f64, Logical>,
        texels: Size<i32, smithay::utils::Buffer>,
        scale: Scale<f64>,
        zoom: f64,
    ) -> [f64; 4] {
        let src = Rectangle::from_size(texels.to_f64());
        let painted = painted_rect(geometry, scale);
        let m = clip_uniforms(elem, painted, zoom, src, texels, texels, false).input_to_geo;
        let drawn = PixelSnapRescaleElement::from_element(
            StubElement {
                id: Id::new(),
                geometry: elem,
                opaque: Vec::new(),
            },
            Point::from((0, 0)),
            zoom,
        )
        .geometry(scale);
        let on_screen = |geo: f64, scale_uv: f32, offset: f32, at: i32, len: i32| {
            f64::from(at) + (geo - f64::from(offset)) / f64::from(scale_uv) * f64::from(len)
        };
        let (x, y) = ((m[0], m[6]), (m[4], m[7]));
        [
            on_screen(0.0, x.0, x.1, drawn.loc.x, drawn.size.w),
            on_screen(0.0, y.0, y.1, drawn.loc.y, drawn.size.h),
            on_screen(1.0, x.0, x.1, drawn.loc.x, drawn.size.w),
            on_screen(1.0, y.0, y.1, drawn.loc.y, drawn.size.h),
        ]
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

    proptest::proptest! {
        #[test]
        fn the_clip_edges_are_the_rings_inner_edges(
            x in position(),
            y in position(),
            margin in 0..40i32,
            size in (1..1200i32, 1..1200i32),
            scale_120 in 120..=360u32,
            zoom in 0.1..4.0f64,
        ) {
            let scale = Scale::from(f64::from(scale_120) / 120.0);
            let (elem, geometry, texels) =
                clipped_window(Point::from((x, y)), margin, size, scale, scale.x);
            let clip = clip_edges_on_screen(elem, geometry, texels, scale, zoom);
            let ring = super::super::shaders::ring_inner_rect(geometry, scale, zoom);
            proptest::prop_assume!(ring.size.w > 0 && ring.size.h > 0);

            for (edge, clip_edge, ring_edge) in [
                ("left", clip[0], ring.loc.x),
                ("top", clip[1], ring.loc.y),
                ("right", clip[2], ring.loc.x + ring.size.w),
                ("bottom", clip[3], ring.loc.y + ring.size.h),
            ] {
                proptest::prop_assert!(
                    (clip_edge - f64::from(ring_edge)).abs() < EDGE_SLACK,
                    "{edge}: the clip edge is at {clip_edge}, the ring's at {ring_edge}"
                );
            }
        }

        #[test]
        fn the_bar_and_the_clip_tile_the_rings_inner_rect(
            x in position(),
            y in position(),
            size in (1..1200i32, 1..1200i32),
            scale_120 in 120..=360u32,
            zoom in 0.1..4.0f64,
            bar_height in 1..60i32,
        ) {
            let scale = Scale::from(f64::from(scale_120) / 120.0);
            let loc = Point::from((x, y));
            let (elem, geometry, texels) = clipped_window(loc, 0, size, scale, scale.x);
            let clip = clip_edges_on_screen(elem, geometry, texels, scale, zoom);
            let inner = super::super::chrome::barred_inner(loc, Size::from(size), bar_height, scale);
            let ring = super::super::shaders::ring_inner_rect(inner, scale, zoom);
            let bar = corner_round_rect(
                super::super::chrome::title_bar_dst(
                    loc.to_physical_precise_round(scale),
                    size.0,
                    bar_height,
                    scale,
                )
                .to_f64(),
                Scale::from(zoom),
            );
            proptest::prop_assume!(ring.size.w > 0 && bar.size.w > 0);

            let (ring_right, bar_right) = (ring.loc.x + ring.size.w, bar.loc.x + bar.size.w);
            for (edge, at, meets) in [
                ("bar top on the ring's", f64::from(bar.loc.y), ring.loc.y),
                ("bar left on the ring's", f64::from(bar.loc.x), ring.loc.x),
                ("bar right on the ring's", f64::from(bar_right), ring_right),
                ("content top on the bar's bottom", clip[1], bar.loc.y + bar.size.h),
                ("content left on the ring's", clip[0], ring.loc.x),
                ("content right on the ring's", clip[2], ring_right),
                ("content bottom on the ring's", clip[3], ring.loc.y + ring.size.h),
            ] {
                proptest::prop_assert!(
                    (at - f64::from(meets)).abs() < EDGE_SLACK,
                    "{edge}: {at} against {meets}"
                );
            }
        }

        #[test]
        fn the_sample_bounds_hold_every_sample_an_unzoomed_frame_takes(
            x in -2000.0..2000.0f64,
            y in -2000.0..2000.0f64,
            margin in 0..40i32,
            size in (1..1200i32, 1..1200i32),
            scale_120 in 120..=360u32,
            density_120 in 120..=480u32,
        ) {
            let scale = Scale::from(f64::from(scale_120) / 120.0);
            let density = f64::from(density_120) / 120.0;
            let (elem, geometry, texels) =
                clipped_window(Point::from((x, y)), margin, size, scale, density);
            let painted = painted_rect(geometry, scale);
            assert_bounds_hold_unzoomed_samples(elem, painted, texels, texels)?;
        }

        #[test]
        fn the_sample_bounds_hold_every_sample_an_unzoomed_frame_takes_at_the_outputs_scale(
            x in -100.0..2000.0f64,
            y in -100.0..2000.0f64,
            margin in 0..40i32,
            size in (1..1200i32, 1..1200i32),
            scale_120 in 120..=360u32,
        ) {
            let scale = Scale::from(f64::from(scale_120) / 120.0);
            let (elem, geometry, texels) =
                clipped_window(Point::from((x, y)), margin, size, scale, scale.x);
            proptest::prop_assume!(elem.loc.x + elem.size.w > 0 && elem.loc.y + elem.size.h > 0);
            let surface = Size::from((size.0 + 2 * margin, size.1 + 2 * margin));
            let drawn = painted_texels(surface, texels);
            let painted = painted_rect(geometry, scale);
            assert_bounds_hold_unzoomed_samples(elem, painted, texels, drawn)?;
        }

        #[test]
        fn painted_texels_leave_out_only_the_blank_far_texel(
            size in 1..4000i32,
            scale_120 in 120..=1440i32,
        ) {
            let (size, scale_120) = (i64::from(size), i64::from(scale_120));
            let texels = (2 * size * scale_120 + 120) / 240;
            let tie = 2 * size * scale_120 % 240 == 120;
            let read = painted_texels(
                Size::from((size as i32, 1)),
                Size::from((texels as i32, 1)),
            );
            proptest::prop_assert_eq!(
                i64::from(read.w),
                texels - i64::from(tie && size > 120)
            );
        }
    }

    fn assert_bounds_hold_unzoomed_samples(
        elem: Rectangle<i32, Physical>,
        painted: Rectangle<i32, Physical>,
        texels: Size<i32, smithay::utils::Buffer>,
        drawn: Size<i32, smithay::utils::Buffer>,
    ) -> Result<(), proptest::test_runner::TestCaseError> {
        let src = Rectangle::from_size(texels.to_f64());
        let bounds = clip_uniforms(elem, painted, 1.0, src, texels, drawn, false).sample_bounds;
        for (axis, at, len, first, last, lo, hi) in [
            (
                "x",
                elem.loc.x,
                elem.size.w,
                painted.loc.x,
                painted.loc.x + painted.size.w - 1,
                bounds[0],
                bounds[2],
            ),
            (
                "y",
                elem.loc.y,
                elem.size.h,
                painted.loc.y,
                painted.loc.y + painted.size.h - 1,
                bounds[1],
                bounds[3],
            ),
        ] {
            proptest::prop_assume!(last >= first);
            let uv = |px: i32| (f64::from(px) + 0.5 - f64::from(at)) / f64::from(len);
            proptest::prop_assert!(
                uv(first) >= f64::from(lo) - 1e-6 && uv(last) <= f64::from(hi) + 1e-6,
                "{axis}: px {first}..={last} sample {}..={}, the bounds are {lo}..={hi}",
                uv(first),
                uv(last)
            );
        }
        Ok(())
    }

    #[derive(Debug)]
    struct StubElement {
        id: Id,
        geometry: Rectangle<i32, Physical>,
        opaque: Vec<Rectangle<i32, Physical>>,
    }

    impl Element for StubElement {
        fn id(&self) -> &Id {
            &self.id
        }
        fn current_commit(&self) -> CommitCounter {
            CommitCounter::default()
        }
        fn src(&self) -> Rectangle<f64, smithay::utils::Buffer> {
            Rectangle::from_size(Size::from((1.0, 1.0)))
        }
        fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
            self.geometry
        }
        fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
            OpaqueRegions::from_slice(&self.opaque)
        }
    }

    #[test]
    fn a_baked_bar_meets_the_content_it_sits_on() {
        let scale = Scale::from(1.5);
        let loc = Point::<f64, Logical>::from((0.0, 12.0));
        let size = Size::<f64, Logical>::from((101.0, 25.0));

        let top = (loc.y * scale.y).round() as i32;
        let element_height = ((size.h * scale.y + loc.y * scale.y).round() as i32) - top;
        let inner = Rectangle::new(
            Point::<i32, Physical>::from(((loc.x * scale.x).round() as i32, top)),
            Size::from((
                ((size.w * scale.x + loc.x * scale.x).round() as i32)
                    - (loc.x * scale.x).round() as i32,
                element_height,
            )),
        );

        let mut dst = painted_rect(Rectangle::new(loc, size), scale);
        dst.size.h = inner.size.h;

        let bar = TrimmedElement::from_element(
            StubElement {
                id: Id::new(),
                geometry: inner,
                opaque: Vec::new(),
            },
            dst,
        );
        let bar_bottom = bar.geometry(scale).loc.y + bar.geometry(scale).size.h;
        assert_eq!(bar_bottom, ((loc.y + size.h) * scale.y).round() as i32);
        assert_eq!(bar.geometry(scale).size.w, inner.size.w - 1);
    }

    #[test]
    fn trimmed_element_reports_and_clips_to_its_dst() {
        let scale = Scale::from(1.5);
        let inner = Rectangle::new(
            Point::<i32, Physical>::from((16, 16)),
            Size::from((2540, 1580)),
        );
        let dst = Rectangle::new(inner.loc, Size::from((2539, 1579)));
        let element = TrimmedElement::from_element(
            StubElement {
                id: Id::new(),
                geometry: inner,
                opaque: vec![Rectangle::from_size(inner.size)],
            },
            dst,
        );

        assert_eq!(element.geometry(scale), dst);

        let regions: Vec<_> = element.opaque_regions(scale).into_iter().collect();
        assert_eq!(regions, vec![Rectangle::from_size(dst.size)]);
    }

    #[test]
    fn an_opaque_band_collapsed_by_zoom_leaves_an_idle_frame_undamaged() {
        let elements = [PixelSnapRescaleElement::from_element(
            StubElement {
                id: Id::new(),
                geometry: Rectangle::new(Point::from((100, 100)), Size::from((400, 400))),
                opaque: vec![Rectangle::new(Point::from((0, 1)), Size::from((400, 1)))],
            },
            Point::from((0, 0)),
            0.5,
        )];
        let mut tracker = OutputDamageTracker::new((1920, 1080), 1.0, Transform::Normal);

        tracker.damage_output(0, &elements).unwrap();
        let (damage, _) = tracker.damage_output(1, &elements).unwrap();

        assert_eq!(damage, None);
    }

    #[test]
    fn zoom_pixel_offset_is_zero_at_or_below_zoom_1() {
        for zoom in [0.1, 0.5, 0.61, 0.999, 1.0] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                for at in [0.0, 0.25, 0.5, -0.5, 99.5, -99.5, 99.75, 1.0 / 3.0] {
                    let loc = Point::<f64, Logical>::from((at, -at));
                    assert_eq!(
                        zoom_pixel_offset(loc, Scale::from(scale), zoom),
                        Point::from((0, 0)),
                        "zoom {zoom}, scale {scale}, at {at}"
                    );
                }
            }
        }
    }

    #[test]
    fn zoom_pixel_offset_carries_the_rounded_fraction_through_the_zoom() {
        for (render_loc, scale, offset) in [
            (99.75, 1.0, -2),
            (99.5, 1.0, -4),
            (99.25, 1.0, 2),
            (100.0, 1.0, 0),
            (99.7, 1.5, -4),
        ] {
            let loc = Point::<f64, Logical>::from((render_loc, render_loc));
            assert_eq!(
                zoom_pixel_offset(loc, Scale::from(scale), 8.0),
                Point::from((offset, offset)),
                "{render_loc} at scale {scale}"
            );
        }
    }

    #[test]
    fn a_nudge_moves_the_geometry_and_leaves_what_is_element_local() {
        let stub = || StubElement {
            id: Id::new(),
            geometry: Rectangle::new(Point::from((100, 100)), Size::from((40, 30))),
            opaque: vec![Rectangle::from_size(Size::from((40, 30)))],
        };
        let by = Point::<i32, Physical>::from((3, -2));
        let scale = Scale::from(1.0);
        fn opaque(e: &impl Element, scale: Scale<f64>) -> Vec<Rectangle<i32, Physical>> {
            e.opaque_regions(scale).into_iter().collect()
        }

        let mut snapped = PixelSnapRescaleElement::from_element(stub(), Point::from((0, 0)), 4.0);
        let before = (snapped.geometry(scale), opaque(&snapped, scale));
        snapped.nudge(by);
        assert_eq!(
            snapped.geometry(scale),
            Rectangle::new(before.0.loc + by, before.0.size)
        );
        assert_eq!(opaque(&snapped, scale), before.1);

        let mut nudged = Nudged::new(stub());
        let before = (nudged.geometry(scale), opaque(&nudged, scale));
        nudged.nudge(by);
        assert_eq!(
            nudged.geometry(scale),
            Rectangle::new(before.0.loc + by, before.0.size)
        );
        assert_eq!(opaque(&nudged, scale), before.1);
    }

    #[test]
    fn neighbouring_chunks_meet_at_the_corner_they_share() {
        let scale = Scale::from(1.2);
        for fraction in [0.1, 0.3, 0.5, 0.7, 0.9] {
            let camera: f64 = -10.0 - fraction;
            let camera_whole = camera.round();
            let chunk = |origin: f64| {
                let area = Rectangle::<i32, Logical>::new(
                    Point::from(((origin - camera_whole) as i32, 0)),
                    Size::from((1024, 1024)),
                );
                let (near, far) = chunk_zoom_offsets(
                    area,
                    Point::from((origin, 0.0)),
                    Point::from((camera, 0.0)),
                    scale,
                    4.0,
                );
                let mut elem = PixelSnapRescaleElement::from_element(
                    StubElement {
                        id: Id::new(),
                        geometry: tile_corner_round(area, scale),
                        opaque: Vec::new(),
                    },
                    Point::from((0, 0)),
                    4.0,
                );
                elem.nudge_corners(near, far);
                elem.geometry(scale)
            };
            let (left, right) = (chunk(-1024.0), chunk(0.0));
            assert_eq!(
                left.loc.x + left.size.w,
                right.loc.x,
                "camera {camera}: the chunks meet"
            );
            let exact = (0.0 - camera) * 1.2 * 4.0;
            assert!(
                (f64::from(right.loc.x) - exact).abs() <= 1.0,
                "camera {camera}: edge {} against {exact}",
                right.loc.x
            );
        }
    }

    #[test]
    fn a_chunk_whose_corners_close_in_claims_no_opaque_px_past_its_edge() {
        let mut elem = PixelSnapRescaleElement::from_element(
            StubElement {
                id: Id::new(),
                geometry: Rectangle::from_size(Size::from((100, 100))),
                opaque: vec![Rectangle::from_size(Size::from((100, 100)))],
            },
            Point::from((0, 0)),
            4.0,
        );
        elem.nudge_corners(Point::from((1, 1)), Point::from((-1, -1)));
        let scale = Scale::from(1.0);
        let geometry = elem.geometry(scale);
        assert_eq!(
            geometry,
            Rectangle::new(Point::from((1, 1)), Size::from((398, 398)))
        );
        let regions: Vec<_> = elem.opaque_regions(scale).into_iter().collect();
        assert_eq!(regions, vec![Rectangle::from_size(geometry.size)]);
    }

    #[test]
    fn opaque_regions_drop_rects_that_collapse_and_keep_the_rest() {
        let rect =
            |x, y, w, h| Rectangle::<i32, Physical>::new(Point::from((x, y)), Size::from((w, h)));
        let element = PixelSnapRescaleElement::from_element(
            StubElement {
                id: Id::new(),
                geometry: rect(100, 100, 400, 400),
                opaque: vec![
                    rect(0, 1, 400, 1),
                    rect(1, 0, 1, 400),
                    rect(10, 10, 0, 50),
                    rect(0, 2, 400, 396),
                    rect(1, 3, 400, 396),
                ],
            },
            Point::from((0, 0)),
            0.5,
        );

        let regions: Vec<_> = element
            .opaque_regions(Scale::from(1.0))
            .into_iter()
            .collect();

        assert_eq!(regions, vec![rect(0, 1, 200, 198), rect(1, 2, 199, 197)]);
    }
}
