use asciiwm::canvas::Coverage;
use asciiwm::config::{AppliedWindowRule, AsciiInk, DecorationConfig, DecorationMode};
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::gles::GlesPixelProgram;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale, Size};

use super::bridge::GlesBridge;
use super::renderer::AsciiRenderer;
use super::shaders::{FillCacheEntry, fill_element, push_border_element, push_shadow_element};
use super::{
    OutputRenderElements, PixelSnapRescaleElement, TrimmedElement, WindowRenderAnimation,
    WindowTransformElement, painted_size,
};
use crate::decorations::DecorationKey;
use crate::state::{RenderCache, SuspendedId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DrawnChrome {
    pub ssd_bar: bool,
    pub border_width: i32,
    pub corner_radius: i32,
    pub shadow: bool,
}

impl DrawnChrome {
    const NONE: Self = Self {
        ssd_bar: false,
        border_width: 0,
        corner_radius: 0,
        shadow: false,
    };

    fn drawn(self, is_fullscreen: bool, coverage: Coverage) -> Self {
        if is_fullscreen {
            return Self::NONE;
        }
        match coverage {
            Coverage::None => self,
            Coverage::Exact => Self {
                corner_radius: 0,
                shadow: false,
                ..self
            },
            Coverage::Overhang => Self {
                border_width: 0,
                corner_radius: 0,
                shadow: false,
                ..self
            },
        }
    }

    fn for_rule(
        applied: Option<&AppliedWindowRule>,
        config: &DecorationConfig,
        ssd_bar: bool,
    ) -> Self {
        let mode = asciiwm::config::effective_decoration_mode(
            applied.and_then(|r| r.decoration.as_ref()),
            &config.default_mode,
        );
        Self {
            ssd_bar,
            border_width: asciiwm::config::effective_border_width(applied, mode, config),
            corner_radius: asciiwm::config::effective_corner_radius(applied, mode, config),
            shadow: asciiwm::config::effective_shadow_enabled(applied, mode, config),
        }
    }

    pub(super) fn reach_around(
        self,
        mut rect: Rectangle<f64, Logical>,
        bar_height: i32,
    ) -> Rectangle<f64, Logical> {
        let bar = if self.ssd_bar { bar_height } else { 0 };
        let shadow_pad = if self.shadow {
            DecorationConfig::SHADOW_RADIUS.ceil() as i32
        } else {
            0
        };
        let (bar, pad) = (f64::from(bar), f64::from(self.border_width + shadow_pad));
        rect.loc.x -= pad;
        rect.loc.y -= bar + pad;
        rect.size.w += 2.0 * pad;
        rect.size.h += bar + 2.0 * pad;
        rect
    }

    fn content_clip(self, bare: bool, fullscreen: bool) -> Option<[f32; 4]> {
        let r = self.corner_radius as f32;
        if self.ssd_bar {
            (self.border_width > 0 || r > 0.0).then_some([0.0, 0.0, r, r])
        } else {
            (!bare && !fullscreen).then_some([r; 4])
        }
    }

    fn border_and_shadow(self, border_color: [u8; 4], focused: bool) -> BorderAndShadow {
        BorderAndShadow {
            border_width: self.border_width,
            corner_radius: self.corner_radius,
            shadow: self.shadow,
            border_color,
            focused,
        }
    }
}

pub(crate) struct BorderAndShadow {
    pub border_width: i32,
    pub corner_radius: i32,
    pub shadow: bool,
    pub border_color: [u8; 4],
    pub focused: bool,
}

fn snapped_bar(bar_height: i32, scale: Scale<f64>) -> (f64, f64) {
    let physical = (bar_height as f64 * scale.y).round();
    (physical, physical / scale.y)
}

pub(super) fn barred_inner(
    loc: Point<f64, Logical>,
    size: Size<i32, Logical>,
    bar_height: i32,
    scale: Scale<f64>,
) -> Rectangle<f64, Logical> {
    let (bar_px, bar) = snapped_bar(bar_height, scale);
    let top_px = (loc.y * scale.y).round() - bar_px;
    let mut top = loc.y - bar;
    if (top * scale.y).round() != top_px {
        top = top_px / scale.y;
    }
    Rectangle::new(
        (loc.x, top).into(),
        (size.w as f64, size.h as f64 + bar).into(),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_border_and_shadow<R: AsciiRenderer>(
    target: &mut Vec<OutputRenderElements<R>>,
    render: &mut RenderCache,
    key: DecorationKey,
    inner: Rectangle<f64, Logical>,
    chrome: &BorderAndShadow,
    alpha: f64,
    scale: Scale<f64>,
    zoom: f64,
    animation: Option<WindowRenderAnimation>,
) -> usize {
    if chrome.border_width > 0
        && let Some(shader) = render.border_shader.as_ref()
    {
        push_border_element(
            target,
            &mut render.border_cache,
            key.clone(),
            shader,
            inner,
            chrome.corner_radius as f32,
            chrome.border_width,
            chrome.border_color,
            chrome.focused,
            alpha,
            scale,
            zoom,
            animation,
        );
    }
    if !chrome.shadow {
        return 0;
    }
    let Some(shader) = render.shadow_shader.as_ref() else {
        return 0;
    };
    push_shadow_element(
        target,
        &mut render.shadow_cache,
        key,
        shader,
        inner,
        chrome.border_width,
        chrome.corner_radius as f32,
        alpha,
        scale,
        zoom,
        animation,
    );
    1
}

pub(super) fn title_bar_dst(
    loc_phys: Point<i32, Physical>,
    width: i32,
    bar_height: i32,
    scale: Scale<f64>,
) -> Rectangle<i32, Physical> {
    let (bar_h_phys, bar_h_logical) = snapped_bar(bar_height, scale);
    Rectangle::new(
        Point::from((loc_phys.x, loc_phys.y - bar_h_phys as i32)),
        painted_size(
            Size::<f64, Logical>::from((width as f64, bar_h_logical)),
            scale,
        ),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_title_bar<R: AsciiRenderer>(
    target: &mut Vec<OutputRenderElements<R>>,
    renderer: &mut R,
    buffer: &MemoryRenderBuffer,
    loc_phys: Point<i32, Physical>,
    width: i32,
    bar_height: i32,
    alpha: f64,
    scale: Scale<f64>,
    zoom: f64,
    animation: Option<WindowRenderAnimation>,
) {
    let bar_dst = title_bar_dst(loc_phys, width, bar_height, scale);
    let Ok(bar) = MemoryRenderBufferRenderElement::from_buffer(
        renderer,
        bar_dst.loc.to_f64(),
        buffer,
        (alpha < 1.0).then_some(alpha as f32),
        None,
        None,
        Kind::Unspecified,
    ) else {
        return;
    };
    push_chrome(
        target,
        PixelSnapRescaleElement::from_element(
            TrimmedElement::from_element(bar, bar_dst),
            Point::<i32, Physical>::from((0, 0)),
            zoom,
        ),
        animation,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_fill<R: AsciiRenderer>(
    target: &mut Vec<OutputRenderElements<R>>,
    slot: &mut Option<FillCacheEntry>,
    shader: &GlesPixelProgram,
    render_loc: Point<f64, Logical>,
    size: Size<i32, Logical>,
    radii: [f32; 4],
    color: [u8; 4],
    alpha: f64,
    scale: Scale<f64>,
    zoom: f64,
    animation: Option<WindowRenderAnimation>,
) {
    let dst = Rectangle::new(
        render_loc.to_physical_precise_round(scale),
        painted_size(size.to_f64(), scale),
    );
    let elem = fill_element(
        slot,
        shader,
        size,
        radii,
        color,
        alpha as f32,
        (scale.x * zoom) as f32,
    );
    push_chrome(
        target,
        PixelSnapRescaleElement::from_element(
            TrimmedElement::from_element(GlesBridge(elem), dst),
            Point::<i32, Physical>::from((0, 0)),
            zoom,
        ),
        animation,
    );
}

pub(super) fn push_chrome<R: AsciiRenderer, E>(
    target: &mut Vec<OutputRenderElements<R>>,
    elem: PixelSnapRescaleElement<E>,
    animation: Option<WindowRenderAnimation>,
) where
    OutputRenderElements<R>:
        From<PixelSnapRescaleElement<E>> + From<WindowTransformElement<PixelSnapRescaleElement<E>>>,
{
    match animation {
        Some(a) => {
            target.push(WindowTransformElement::new(elem, a.origin, a.offset, a.scale).into())
        }
        None => target.push(elem.into()),
    }
}

pub(crate) struct WindowChrome {
    applied: Option<AppliedWindowRule>,
    key: DecorationKey,
    configured: DrawnChrome,
    frame: DrawnChrome,
    drawn: DrawnChrome,
    bar_height: i32,
    bare: bool,
    fullscreen: bool,
    border_color: [u8; 4],
    border_color_focused: [u8; 4],
    ink: Option<AsciiInk>,
}

impl WindowChrome {
    fn new(
        applied: Option<AppliedWindowRule>,
        key: DecorationKey,
        config: &DecorationConfig,
        ssd_bar: bool,
        fullscreen: bool,
    ) -> Self {
        let mode = asciiwm::config::effective_decoration_mode(
            applied.as_ref().and_then(|r| r.decoration.as_ref()),
            &config.default_mode,
        );
        let configured = DrawnChrome::for_rule(applied.as_ref(), config, ssd_bar);
        let frame = configured.drawn(fullscreen, Coverage::None);
        Self {
            configured,
            frame,
            drawn: frame,
            bare: matches!(mode, DecorationMode::None),
            border_color: asciiwm::config::effective_border_color(applied.as_ref(), config),
            border_color_focused: asciiwm::config::effective_border_color_focused(
                applied.as_ref(),
                config,
            ),
            ink: asciiwm::config::effective_ascii_ink(applied.as_ref(), config, fullscreen)
                .filter(|_| !matches!(mode, DecorationMode::None)),
            applied,
            key,
            bar_height: config.title_bar_height,
            fullscreen,
        }
    }

    pub(crate) fn resolve(
        state: &crate::state::AsciiWm,
        surface: &WlSurface,
        fullscreen: bool,
    ) -> Self {
        let key = DecorationKey::Surface(surface.id());
        let ssd_bar = state.decorations.contains_key(&key);
        Self::new(
            asciiwm::config::applied_rule(surface),
            key,
            &state.config.decorations,
            ssd_bar,
            fullscreen,
        )
    }

    pub(super) fn stand_in(config: &DecorationConfig, id: SuspendedId) -> Self {
        Self::new(None, DecorationKey::Suspended(id), config, true, false)
    }

    pub(super) fn applied(&self) -> Option<&AppliedWindowRule> {
        self.applied.as_ref()
    }

    pub(super) fn frame(&self) -> DrawnChrome {
        self.frame
    }

    pub(super) fn drawn(&self) -> DrawnChrome {
        self.drawn
    }

    pub(crate) fn coverage(
        &self,
        origin: Point<f64, Logical>,
        content: Size<i32, Logical>,
        zoom: f64,
        frame_camera: Option<Point<f64, Logical>>,
        usable: Rectangle<i32, Logical>,
    ) -> Coverage {
        let bw = self.frame.border_width as f64;
        let bar = self.bar() as f64;
        let noise = frame_camera.map_or(0.0, |c| {
            4.0 * zoom * asciiwm::canvas::grid_step(c.x.abs().max(c.y.abs()))
        });
        let frame = Rectangle::new(
            Point::from(((origin.x - bw) * zoom, (origin.y - bar - bw) * zoom)),
            Size::from((
                (content.w as f64 + 2.0 * bw) * zoom,
                (content.h as f64 + bar + 2.0 * bw) * zoom,
            )),
        );
        asciiwm::canvas::coverage(frame, usable, noise)
    }

    pub(crate) fn cover(&mut self, coverage: Coverage) {
        self.drawn = self.configured.drawn(self.fullscreen, coverage);
    }

    pub(super) fn key(&self) -> &DecorationKey {
        &self.key
    }

    pub(super) fn bar(&self) -> i32 {
        if self.frame.ssd_bar {
            self.bar_height
        } else {
            0
        }
    }

    pub(crate) fn reach_around(&self, rect: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
        self.frame.reach_around(rect, self.bar_height)
    }

    pub(crate) fn content_clip(&self) -> Option<[f32; 4]> {
        self.drawn
            .content_clip(self.bare, self.fullscreen)
            .or_else(|| self.ink.map(|_| [0.0; 4]))
    }

    pub(crate) fn ink(&self) -> Option<AsciiInk> {
        self.ink
    }

    pub(crate) fn border_and_shadow(&self, focused: bool) -> BorderAndShadow {
        let border_color = if focused {
            self.border_color_focused
        } else {
            self.border_color
        };
        self.drawn.border_and_shadow(border_color, focused)
    }
}

#[cfg(test)]
mod tests {
    use super::{DrawnChrome, WindowChrome};
    use crate::decorations::DecorationKey;
    use crate::state::SuspendedId;
    use asciiwm::canvas::Coverage;
    use asciiwm::config::{AppliedWindowRule, DecorationConfig, DecorationMode};
    use smithay::utils::{Logical, Rectangle};

    fn configured() -> DrawnChrome {
        DrawnChrome {
            ssd_bar: true,
            border_width: 5,
            corner_radius: 8,
            shadow: true,
        }
    }

    #[test]
    fn fullscreen_sheds_all_chrome_at_every_coverage() {
        for coverage in [Coverage::None, Coverage::Exact, Coverage::Overhang] {
            assert_eq!(configured().drawn(true, coverage), DrawnChrome::NONE);
        }
    }

    #[test]
    fn an_exact_cover_squares_corners_and_drops_shadow_but_keeps_bar_and_border() {
        let drawn = configured().drawn(false, Coverage::Exact);
        assert_eq!(drawn.corner_radius, 0);
        assert!(!drawn.shadow);
        assert_eq!(drawn.ssd_bar, configured().ssd_bar);
        assert_eq!(drawn.border_width, configured().border_width);
    }

    #[test]
    fn an_overhanging_cover_drops_the_border_too_and_keeps_the_bar() {
        let drawn = configured().drawn(false, Coverage::Overhang);
        assert_eq!(drawn.border_width, 0);
        assert_eq!(drawn.corner_radius, 0);
        assert!(!drawn.shadow);
        assert_eq!(drawn.ssd_bar, configured().ssd_bar);
    }

    #[test]
    fn no_coverage_is_the_identity() {
        assert_eq!(configured().drawn(false, Coverage::None), configured());
    }

    fn decorations() -> DecorationConfig {
        DecorationConfig {
            border_width: 2,
            corner_radius: 6,
            shadow: true,
            title_bar_height: 25,
            ..DecorationConfig::default()
        }
    }

    #[test]
    fn a_rule_overrides_the_decorations_defaults() {
        let rule = AppliedWindowRule {
            border_width: Some(7),
            corner_radius: Some(0),
            shadow: Some(false),
            ..AppliedWindowRule::default()
        };
        assert_eq!(
            DrawnChrome::for_rule(Some(&rule), &decorations(), false),
            DrawnChrome {
                ssd_bar: false,
                border_width: 7,
                corner_radius: 0,
                shadow: false,
            }
        );
        assert_eq!(
            DrawnChrome::for_rule(None, &decorations(), true),
            DrawnChrome {
                ssd_bar: true,
                border_width: 2,
                corner_radius: 6,
                shadow: true,
            }
        );
    }

    #[test]
    fn decoration_none_vetoes_border_corners_and_shadow_but_not_the_bar() {
        let config = DecorationConfig {
            default_mode: DecorationMode::None,
            ..decorations()
        };
        let rule = AppliedWindowRule {
            border_width: Some(7),
            ..AppliedWindowRule::default()
        };
        let bare = DrawnChrome {
            ssd_bar: true,
            ..DrawnChrome::NONE
        };
        assert_eq!(DrawnChrome::for_rule(Some(&rule), &config, true), bare);
        assert_eq!(DrawnChrome::for_rule(None, &config, true), bare);
    }

    #[test]
    fn the_reach_takes_the_bar_above_and_border_and_shadow_all_round() {
        let rect = Rectangle::<i32, Logical>::new((100, 200).into(), (300, 150).into()).to_f64();
        let shadow = DecorationConfig::SHADOW_RADIUS.ceil() as i32;
        let pad = 5 + shadow;
        assert_eq!(
            configured().reach_around(rect, 25),
            Rectangle::<i32, Logical>::new(
                (100 - pad, 200 - 25 - pad).into(),
                (300 + 2 * pad, 150 + 25 + 2 * pad).into()
            )
            .to_f64()
        );
        let unbarred = DrawnChrome {
            ssd_bar: false,
            shadow: false,
            ..configured()
        };
        assert_eq!(
            unbarred.reach_around(rect, 25),
            Rectangle::<i32, Logical>::new((95, 195).into(), (310, 160).into()).to_f64()
        );
        assert_eq!(DrawnChrome::NONE.reach_around(rect, 25), rect);
    }

    #[test]
    fn a_bar_clips_only_the_bottom_corners_and_only_under_drawn_chrome() {
        assert_eq!(
            configured().content_clip(false, false),
            Some([0.0, 0.0, 8.0, 8.0])
        );
        let bordered_square = DrawnChrome {
            corner_radius: 0,
            ..configured()
        };
        assert_eq!(bordered_square.content_clip(false, false), Some([0.0; 4]));
        let unchromed = DrawnChrome {
            ssd_bar: true,
            ..DrawnChrome::NONE
        };
        assert_eq!(unchromed.content_clip(false, false), None);
    }

    #[test]
    fn without_a_bar_the_clip_stays_on_unless_bare_or_fullscreen() {
        let csd = DrawnChrome {
            ssd_bar: false,
            ..configured()
        };
        assert_eq!(csd.content_clip(false, false), Some([8.0; 4]));
        assert_eq!(DrawnChrome::NONE.content_clip(false, false), Some([0.0; 4]));
        assert_eq!(DrawnChrome::NONE.content_clip(true, false), None);
        assert_eq!(DrawnChrome::NONE.content_clip(false, true), None);
    }

    fn stand_in(config: &DecorationConfig) -> WindowChrome {
        WindowChrome::stand_in(config, SuspendedId(7))
    }

    #[test]
    fn a_stand_in_wears_the_decorations_defaults_and_always_a_bar() {
        let chrome = stand_in(&decorations());
        assert_eq!(chrome.key(), &DecorationKey::Suspended(SuspendedId(7)));
        assert!(chrome.applied().is_none());
        assert_eq!(
            chrome.drawn(),
            DrawnChrome {
                ssd_bar: true,
                border_width: 2,
                corner_radius: 6,
                shadow: true,
            }
        );
        assert_eq!(chrome.bar(), 25);

        let bare = DecorationConfig {
            default_mode: DecorationMode::None,
            ..decorations()
        };
        assert_eq!(stand_in(&bare).bar(), 25);
    }

    fn client(ssd_bar: bool, fullscreen: bool) -> WindowChrome {
        WindowChrome::new(
            None,
            DecorationKey::Suspended(SuspendedId(1)),
            &decorations(),
            ssd_bar,
            fullscreen,
        )
    }

    #[test]
    fn coverage_trims_what_is_drawn_but_not_the_frame_the_reach_is_judged_on() {
        let mut chrome = client(true, false);
        let rect = Rectangle::<i32, Logical>::new((0, 0).into(), (400, 300).into()).to_f64();
        let reach = chrome.reach_around(rect);

        chrome.cover(Coverage::Overhang);

        assert_eq!(chrome.drawn().border_width, 0);
        assert!(!chrome.drawn().shadow);
        assert_eq!(chrome.frame().border_width, 2);
        assert!(chrome.frame().shadow);
        assert_eq!(chrome.reach_around(rect), reach);
        assert_eq!(chrome.bar(), 25, "coverage never trims the bar");
    }

    #[test]
    fn a_fullscreen_window_wears_and_reaches_nothing_at_any_coverage() {
        let rect = Rectangle::<i32, Logical>::new((0, 0).into(), (400, 300).into()).to_f64();
        for coverage in [Coverage::None, Coverage::Exact, Coverage::Overhang] {
            let mut chrome = client(true, true);
            chrome.cover(coverage);
            assert_eq!(chrome.frame(), DrawnChrome::NONE);
            assert_eq!(chrome.drawn(), DrawnChrome::NONE);
            assert_eq!(chrome.bar(), 0);
            assert_eq!(chrome.reach_around(rect), rect);
            assert_eq!(chrome.content_clip(), None);
        }
    }

    #[test]
    fn the_border_takes_the_focused_colour_only_while_focused() {
        let config = DecorationConfig {
            border_color: [1, 2, 3, 255],
            border_color_focused: [4, 5, 6, 255],
            ..decorations()
        };
        let chrome = stand_in(&config);
        assert_eq!(chrome.border_and_shadow(true).border_color, [4, 5, 6, 255]);
        assert_eq!(chrome.border_and_shadow(false).border_color, [1, 2, 3, 255]);
    }
}
