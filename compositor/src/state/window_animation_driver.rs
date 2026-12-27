use std::time::{Duration, Instant};

use smithay::desktop::Window;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Rectangle, Size};

use asciiwm::canvas::{CanvasLoc, CanvasRect, round_loc_and_size};
use asciiwm::stage::{ElementId, StageElement};
use smithay::wayland::compositor::{BufferAssignment, SurfaceAttributes, get_parent, with_states};
use smithay::wayland::seat::WaylandFocus;

use smithay::output::Output;

use super::membership::held_sharp_scale;
use super::window_animation::{
    AnimSpace, AnimatedVisual, ContentPolicy, FrozenPicture, FullscreenCover, GeometryRole,
    MIN_ANIMATED_RESIZE,
};
use super::{AsciiWm, PendingView, StageWindow, output_logical_size, output_state};

#[derive(Clone, Copy)]
struct RectScales {
    drawn: f64,
    output: f64,
}

impl RectScales {
    fn capped(self, sharp: Option<f64>) -> f64 {
        let buffer = sharp.map_or(self.output, |sharp| sharp.max(self.output));
        self.drawn.min(buffer)
    }
}

impl AsciiWm {
    pub(crate) fn animated_visual(
        &self,
        id: ElementId,
        target_loc: Point<f64, Logical>,
        target_size: Size<f64, Logical>,
    ) -> AnimatedVisual {
        self.window_animations.animated_visual(
            id,
            target_loc,
            target_size,
            self.config.effects.animation_scale,
        )
    }

    pub(crate) fn chrome_alpha_of(&self, id: Option<ElementId>, window: &Window) -> f32 {
        let live = if self.stage.is_fullscreen(window) {
            0.0
        } else {
            1.0
        };
        id.and_then(|id| self.window_animations.chrome_ramp(id))
            .map_or(live, |(from, travelled)| {
                super::window_animation::chrome_alpha(from, live, travelled)
            })
    }

    pub(crate) fn chrome_fullscreen(&self, window: &Window) -> bool {
        self.chrome_alpha_of(self.stage.id_of(window), window) <= 0.0
    }

    pub(crate) fn pinned_picture_of(&self, id: Option<ElementId>, window: &Window) -> bool {
        id.and_then(|id| self.window_animations.frozen_pinned(id))
            .unwrap_or_else(|| self.is_pinned(window))
    }

    pub(crate) fn draws_pinned_on(
        &self,
        id: Option<ElementId>,
        window: &Window,
        output_fullscreen: bool,
    ) -> bool {
        !output_fullscreen && self.pinned_picture_of(id, window)
    }

    pub(crate) fn canvas_rect_drawable(&self, rect: Rectangle<f64, Logical>) -> bool {
        self.space.outputs().any(|o| {
            if self.dpms_off_outputs.contains(o) {
                return false;
            }
            let (camera, zoom) = self.world_view(o);
            let viewport = super::output_logical_size(o);
            asciiwm::canvas::visible_canvas_rect(camera, viewport, zoom).overlaps(rect)
        })
    }

    fn output_name_drawable(&self, name: &str) -> bool {
        self.space
            .outputs()
            .any(|o| o.name() == name && !self.dpms_off_outputs.contains(o))
    }

    pub(crate) fn start_window_open_animation(&mut self, window: &Window) {
        let Some(id) = self.stage.id_of(window) else {
            return;
        };
        if self.element_under_interactive_grab(&StageWindow::Client(window.clone())) {
            return;
        }
        let loc = self.stage.position_of(window).unwrap_or_default();
        if !self.canvas_rect_drawable(CanvasRect::new(loc, StageElement::size(window)).to_f64()) {
            return;
        }
        self.drop_resize_crossfade(id);
        self.window_animations.start_open(id);
    }

    pub(crate) fn cancel_window_animation(&mut self, window: &Window) {
        let Some(id) = self.stage.id_of(window) else {
            return;
        };
        self.window_animations.remove(id);
        self.drop_resize_crossfade(id);
    }

    pub(crate) fn end_element_animation(&mut self, element: &StageWindow) {
        let Some(id) = self.stage.id_of(element) else {
            return;
        };
        if let Some(pending) = self.window_animations.take_pending_view(id) {
            self.apply_pending_view(pending);
        }
        self.window_animations.remove(id);
        self.drop_resize_crossfade(id);
    }

    #[allow(clippy::too_many_arguments)]
    fn start_geometry_entry(
        &mut self,
        element: &StageWindow,
        seed: Rectangle<f64, Logical>,
        space: AnimSpace,
        requested_size: Option<Size<i32, Logical>>,
        role: GeometryRole,
        replace_visual: bool,
        content_policy: ContentPolicy,
        waits_for: Option<ElementId>,
        final_loc: Option<CanvasLoc>,
    ) {
        let Some(id) = self.stage.id_of(element) else {
            return;
        };
        if self.element_under_interactive_grab(element) {
            return;
        }
        let carries_request = requested_size.is_some();
        let committed = element.geometry().size;
        let requested_size = requested_size.filter(|size| {
            (size.w - committed.w)
                .abs()
                .max((size.h - committed.h).abs())
                > MIN_ANIMATED_RESIZE
        });
        let open_fade = self.window_animations.open_progress(id);
        let open_unshown = self.window_animations.open_unshown(id);
        let seed = match final_loc {
            Some(loc) if open_unshown => {
                Rectangle::new(loc.to_f64(), requested_size.unwrap_or(committed).to_f64())
            }
            _ => seed,
        };
        let eligible = match &space {
            AnimSpace::Screen(name) => self.output_name_drawable(name),
            AnimSpace::Canvas => self.canvas_rect_drawable(round_loc_and_size(seed)),
        };
        if !eligible {
            return;
        }
        if requested_size.is_some() {
            self.drop_resize_crossfade(id);
        }
        let fullscreen_output = match &role {
            GeometryRole::FullscreenEntry { .. } => None,
            GeometryRole::FullscreenExit { output } => self.output_by_name(output),
            GeometryRole::Normal => element
                .wl_surface()
                .and_then(|s| self.find_fullscreen_output_for_surface(&s)),
        };
        let picture = FrozenPicture {
            fullscreen_on: fullscreen_output
                .clone()
                .filter(|_| open_fade.is_none())
                .map(|o| {
                    let view = matches!(space, AnimSpace::Canvas).then(|| {
                        let os = output_state(&o);
                        (os.camera, os.zoom)
                    });
                    FullscreenCover {
                        output: o.name(),
                        view,
                    }
                }),
            bare: fullscreen_output.is_some(),
            pinned: match &role {
                GeometryRole::FullscreenEntry { was_pinned } => *was_pinned,
                _ => self.is_pinned(element),
            },
            undrawn: open_unshown,
        };
        if carries_request {
            self.window_animations.clear_waits_for(id);
        }
        self.window_animations.start_geometry(
            id,
            seed,
            space,
            requested_size,
            committed,
            role,
            replace_visual,
            content_policy,
            picture,
            waits_for,
            open_fade,
        );
    }

    pub(crate) fn window_screen_rect_on(
        &self,
        window: &Window,
        output: &Output,
    ) -> Option<Rectangle<f64, Logical>> {
        let (camera, zoom) = {
            let os = output_state(output);
            (os.camera, os.zoom)
        };
        let canvas_to_screen = |rect: Rectangle<f64, Logical>| {
            Rectangle::new(
                Point::from((
                    (rect.loc.x - camera.x) * zoom,
                    (rect.loc.y - camera.y) * zoom,
                )),
                Size::from((rect.size.w * zoom, rect.size.h * zoom)),
            )
        };
        let id = self.stage.id_of(window);
        if let Some(id) = id
            && let Some(visual) = self.window_animations.geometry_visual_rect(id)
        {
            match self.window_animations.geometry_space(id)? {
                AnimSpace::Screen(name) if name == output.name() => return Some(visual),
                AnimSpace::Screen(_) => {}
                AnimSpace::Canvas => return Some(canvas_to_screen(visual)),
            }
        }
        let size = window.geometry().size.to_f64();
        match self.stage.pin_of(window) {
            Some(site) if site.output == output.name() => {
                Some(Rectangle::new(site.screen_pos.to_f64(), size))
            }
            Some(_) => None,
            None => {
                let loc = self.stage.position_of(window)?;
                Some(canvas_to_screen(Rectangle::new(loc.to_f64(), size)))
            }
        }
    }

    pub(crate) fn geometry_seed(
        &self,
        id: ElementId,
        loc: CanvasLoc,
        size: Size<i32, Logical>,
    ) -> Rectangle<f64, Logical> {
        self.window_animations
            .geometry_visual_rect(id)
            .unwrap_or_else(|| Rectangle::new(loc.to_f64(), size.to_f64()))
    }

    pub(crate) fn departing_standin_rect(
        &self,
        element: &StageWindow,
    ) -> Option<Rectangle<f64, Logical>> {
        let id = self.stage.id_of(element)?;
        let loc = self.stage.position_of(element)?;
        Some(self.geometry_seed(id, loc, StageElement::size(element)))
    }

    pub(crate) fn animate_window_geometry(
        &mut self,
        window: &Window,
        to_size: Size<i32, Logical>,
        final_loc: Option<CanvasLoc>,
    ) {
        let Some(id) = self.stage.id_of(window) else {
            return;
        };
        let old_loc = self.stage.position_of(window).unwrap_or_default();
        let seed = self.geometry_seed(id, old_loc, window.geometry().size);
        self.start_geometry_entry(
            &StageWindow::Client(window.clone()),
            seed,
            AnimSpace::Canvas,
            Some(to_size),
            GeometryRole::Normal,
            false,
            ContentPolicy::Cap,
            None,
            final_loc,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin_geometry_animation_seeded(
        &mut self,
        window: &Window,
        seed: Rectangle<f64, Logical>,
        space: AnimSpace,
        requested_size: Option<Size<i32, Logical>>,
        role: GeometryRole,
        content_policy: ContentPolicy,
        final_loc: Option<CanvasLoc>,
    ) {
        self.start_geometry_entry(
            &StageWindow::Client(window.clone()),
            seed,
            space,
            requested_size,
            role,
            true,
            content_policy,
            None,
            final_loc,
        );
    }

    #[cfg(test)]
    pub(crate) fn animate_window_move_from(
        &mut self,
        window: &Window,
        from_loc: CanvasLoc,
        waits_for: Option<ElementId>,
    ) {
        self.animate_element_move_from(&StageWindow::Client(window.clone()), from_loc, waits_for);
    }

    pub(crate) fn animate_element_move_from(
        &mut self,
        element: &StageWindow,
        from_loc: CanvasLoc,
        waits_for: Option<ElementId>,
    ) {
        let Some(id) = self.stage.id_of(element) else {
            return;
        };
        let size = element.geometry().size;
        let seed = self.geometry_seed(id, from_loc, size);
        self.start_geometry_entry(
            element,
            seed,
            AnimSpace::Canvas,
            None,
            GeometryRole::Normal,
            false,
            ContentPolicy::Cap,
            waits_for,
            None,
        );
    }

    pub(crate) fn is_output_visually_fullscreen(&self, output: &Output) -> bool {
        if self.frozen_fullscreen_cover(output).is_some() {
            return true;
        }
        let Some(entry) = self.stage.fullscreen_on(&output.name()) else {
            return false;
        };
        self.fullscreen_entry_on(output).is_none()
            && self.camera_parked_on(output, &entry.window, entry.centre_offset)
    }

    pub(crate) fn fullscreen_conceals_canvas(&self, output: &Output) -> bool {
        self.is_output_visually_fullscreen(output)
            && self.visually_fullscreen_windows_on(output).iter().all(|w| {
                w.wl_surface()
                    .as_deref()
                    .and_then(asciiwm::config::applied_rule)
                    .and_then(|r| r.opacity)
                    .unwrap_or(1.0)
                    >= 1.0
            })
    }

    pub(crate) fn effective_opacity_of(&self, window: &Window, focused: Option<&Window>) -> f64 {
        let Some(surface) = window.wl_surface() else {
            return 1.0;
        };
        let is_focused = focused == Some(window);
        let is_fullscreen = self.stage.is_fullscreen(window) || self.chrome_fullscreen(window);
        asciiwm::config::effective_opacity(
            asciiwm::config::applied_rule(&surface).as_ref(),
            &self.config.decorations,
            is_focused,
            is_fullscreen,
        )
    }

    fn camera_parked_on(
        &self,
        output: &Output,
        window: &StageWindow,
        centre_offset: Point<i32, Logical>,
    ) -> bool {
        let Some(position) = self.stage.position_of(window) else {
            return false;
        };
        let parked = position - centre_offset;
        let os = output_state(output);
        os.zoom == 1.0 && os.camera == parked.to_f64()
    }

    pub(crate) fn frozen_fullscreen_cover(&self, output: &Output) -> Option<ElementId> {
        let (camera, zoom) = self.world_view(output);
        self.window_animations
            .frozen_fullscreen_on(&output.name(), camera, zoom)
    }

    pub(crate) fn world_view(&self, output: &Output) -> (Point<f64, Logical>, f64) {
        let (camera, zoom, parked) = {
            let os = output_state(output);
            (
                os.camera,
                os.zoom,
                os.fullscreen_return.as_ref().map(|r| (r.camera, r.zoom)),
            )
        };
        match parked {
            Some(view) if self.fullscreen_entry_on(output).is_some() => view,
            _ => (camera, zoom),
        }
    }

    pub(crate) fn fullscreen_entry_on(&self, output: &Output) -> Option<Window> {
        let window = self.fullscreen_window_on(output)?;
        let id = self.stage.id_of(&window)?;
        self.window_animations
            .fullscreen_entry_active(id)
            .then_some(window)
    }

    pub(crate) fn window_cull_rect(
        &self,
        id: Option<ElementId>,
        bbox: Rectangle<f64, Logical>,
    ) -> Rectangle<f64, Logical> {
        match id.and_then(|id| self.window_animations.canvas_visual_rect(id)) {
            Some(visual) => bbox.merge(round_loc_and_size(visual)),
            None => bbox,
        }
    }

    pub(crate) fn visually_fullscreen_windows_on(&self, output: &Output) -> Vec<Window> {
        let mut windows: Vec<Window> = Vec::new();
        let covering = self
            .frozen_fullscreen_cover(output)
            .and_then(|id| self.stage.window_by_id(id))
            .and_then(|element| element.client())
            .cloned();
        windows.extend(covering);
        if let Some(live) = self.fullscreen_window_on(output)
            && !windows.contains(&live)
        {
            windows.push(live);
        }
        windows
    }

    pub(crate) fn tick_window_animations(&mut self, dt: Duration) {
        self.tick_window_animations_at(dt, Instant::now());
    }

    pub(crate) fn tick_window_animations_at(&mut self, dt: Duration, now: Instant) {
        let speed = self.config.effects.animation_speed;
        let frame_factor = 1.0 - (1.0 - speed).powf(dt.as_secs_f64() * 60.0);

        let affected: Vec<Output> = self
            .space
            .outputs()
            .filter(|o| {
                let (camera, zoom) = {
                    let os = output_state(o);
                    (os.camera, os.zoom)
                };
                self.output_shows_window_animations(o, camera, zoom, Some(now))
            })
            .cloned()
            .collect();

        for (id, geo) in self.window_animations.scoping_entries() {
            let Some(element) = self.stage.window_by_id(id).cloned() else {
                self.window_animations.remove(id);
                self.drop_resize_crossfade(id);
                continue;
            };
            let live_size = StageElement::size(&element).to_f64();
            let target = match &geo {
                Some((AnimSpace::Screen(name), _)) => self
                    .stage
                    .pin_of(&element)
                    .map(|site| (site.screen_pos.to_f64(), self.output_name_drawable(name))),
                Some((AnimSpace::Canvas, visual)) => self.stage.position_of(&element).map(|loc| {
                    (
                        loc.to_f64(),
                        self.canvas_rect_drawable(round_loc_and_size(*visual)),
                    )
                }),
                None => self.stage.position_of(&element).map(|loc| {
                    let rect = CanvasRect::new(loc, StageElement::size(&element)).to_f64();
                    (loc.to_f64(), self.canvas_rect_drawable(rect))
                }),
            };
            let Some((target_loc, eligible)) = target else {
                self.window_animations.remove(id);
                self.drop_resize_crossfade(id);
                continue;
            };
            let keep = self.window_animations.tick_entry(
                id,
                target_loc,
                live_size,
                frame_factor,
                now,
                eligible,
            );
            let released_view = if !keep || !self.window_animations.start_held(id) {
                self.window_animations.take_pending_view(id)
            } else {
                None
            };
            if !keep {
                self.window_animations.remove(id);
            }
            if !eligible {
                self.drop_resize_crossfade(id);
            } else if !self.window_animations.start_held(id) {
                self.resize_captures.drop_for(id);
            }
            if let Some(pending) = released_view {
                self.land_or_defer_view(&element, pending);
            }
        }

        for snapshot in &mut self.closing_snapshots {
            snapshot.tick(frame_factor);
        }
        self.closing_snapshots.retain(|s| !s.is_done());

        for crossfade in self.resize_crossfades.values_mut() {
            crossfade.tick(frame_factor);
        }
        self.resize_crossfades.retain(|_, c| !c.is_done());

        let mut faded: Vec<crate::state::SuspendedId> = Vec::new();
        for fade in &mut self.standin_fades {
            fade.tick(frame_factor);
        }
        self.standin_fades.retain(|fade| {
            if fade.is_done() {
                faded.push(fade.suspended.id);
                false
            } else {
                true
            }
        });
        for sid in faded {
            let key = crate::decorations::DecorationKey::Suspended(sid);
            self.decorations.remove(&key);
            self.render.border_cache.remove(&key);
            self.render.shadow_cache.remove(&key);
        }

        for output in affected {
            self.redraws_needed.insert(output);
        }
    }

    fn land_or_defer_view(&mut self, element: &StageWindow, pending: PendingView) {
        if self.view_warps_a_live_grab(element, &pending) {
            self.deferred_views.insert(pending.output.clone(), pending);
            return;
        }
        self.apply_pending_view(pending);
    }

    fn view_warps_a_live_grab(&self, element: &StageWindow, pending: &PendingView) -> bool {
        if !self
            .seat
            .get_pointer()
            .is_some_and(|pointer| pointer.is_grabbed())
        {
            return false;
        }
        if self.element_under_interactive_move(element) {
            return false;
        }
        self.active_output()
            .is_some_and(|output| output.name() == pending.output)
    }

    pub(crate) fn flush_deferred_views(&mut self) {
        if self.deferred_views.is_empty() || !self.interactive_move.is_empty() {
            return;
        }
        for pending in std::mem::take(&mut self.deferred_views).into_values() {
            self.apply_pending_view(pending);
        }
    }

    fn apply_pending_view(&mut self, pending: PendingView) {
        let Some(output) = self.output_by_name(&pending.output) else {
            return;
        };
        if self.is_output_fullscreen(&output) {
            return;
        }
        let mut os = output_state(&output);
        if !pending.would_land(&os) {
            return;
        }
        os.momentum.stop();
        os.zoom_animation_anchor = Some(pending.anchor);
        os.camera_target = Some(pending.camera);
        os.zoom_target = Some(pending.zoom);
    }

    pub(crate) fn resolve_window_animation_commit(&mut self, window: &Window) {
        let Some(id) = self.stage.id_of(window) else {
            return;
        };
        let committed_size = window.geometry().size;
        let released = self.window_animations.on_window_commit(id, committed_size);
        if let Some(generation) = released {
            self.start_resize_crossfade(window, id, generation, committed_size);
        }
    }

    pub(crate) fn stash_resize_content(&mut self, surface: &WlSurface) {
        if !self.window_animations.any_start_held() {
            return;
        }
        if self.config.effects.animation_speed >= 1.0 {
            return;
        }
        let new_buffer = with_states(surface, |states| {
            matches!(
                states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .pending()
                    .buffer,
                Some(BufferAssignment::NewBuffer(_))
            )
        });
        if !new_buffer {
            return;
        }
        if get_parent(surface).is_some() {
            return;
        }
        let Some(window) = self.window_for_surface(surface) else {
            return;
        };
        let Some(id) = self.stage.id_of(&window) else {
            return;
        };
        if !self.window_animations.start_held(id) {
            return;
        }
        if self.window_animations.has_open_fade(id) {
            return;
        }
        let Some(generation) = self.window_animations.generation_of(id) else {
            return;
        };
        let geometry = window.geometry();
        let chrome = self.baked_chrome_policy(surface, self.chrome_fullscreen(&window));
        let Some(mut backend) = self.backend.take() else {
            return;
        };
        if let Some(pixels) = backend
            .with_renderer(|r| {
                crate::render::capture_close_pixels(r, surface, geometry, Instant::now())
            })
            .flatten()
        {
            self.resize_captures.stash(id, pixels, chrome, generation);
        }
        self.backend = Some(backend);
    }

    fn start_resize_crossfade(
        &mut self,
        window: &Window,
        id: ElementId,
        generation: u64,
        committed_size: Size<i32, Logical>,
    ) {
        let Some(capture) = self.resize_captures.take_for(id, generation) else {
            return;
        };
        if self.config.effects.animation_speed >= 1.0 {
            return;
        }
        let corner_clip = self.render.clip_program(capture.chrome.ink);
        let flatten_scale = self.resize_bake_scale(window, id, capture.pixels.geometry.size);
        let Some(mut backend) = self.backend.take() else {
            return;
        };
        let crossfade = backend
            .with_renderer(|r| {
                crate::render::resize_crossfade(
                    r,
                    &capture.pixels,
                    committed_size,
                    flatten_scale,
                    corner_clip.as_ref(),
                    capture.chrome,
                )
            })
            .flatten();
        self.backend = Some(backend);
        match crossfade {
            Some(crossfade) => {
                self.resize_crossfades.insert(id, crossfade);
            }
            None => tracing::warn!("resize crossfade bake failed; animating without it"),
        }
    }

    pub(crate) fn resize_bake_scale(
        &self,
        window: &Window,
        id: ElementId,
        captured: Size<i32, Logical>,
    ) -> f64 {
        let (render_scale, capped) = match self.stage.pin_of(window) {
            Some(site) => {
                let scale = self
                    .output_by_name(&site.output)
                    .map_or(1.0, |o| o.current_scale().fractional_scale());
                (scale, scale)
            }
            None => {
                let stage_pos = self.stage.position_of(window).unwrap_or_default();
                let sharp = held_sharp_scale(window);
                self.canvas_rect_scales(CanvasRect::new(stage_pos, captured).to_f64())
                    .map_or((1.0, 1.0), |s| (s.drawn, s.capped(sharp)))
            }
        };
        let stretch = self
            .window_animations
            .geometry_visual_rect(id)
            .map_or(1.0, |visual| {
                (visual.size.w / captured.w.max(1) as f64)
                    .max(visual.size.h / captured.h.max(1) as f64)
            });
        let entry_zoom = self
            .window_animations
            .fullscreen_entry_active(id)
            .then(|| self.stage.fullscreen_output_of(window))
            .flatten()
            .and_then(|name| self.output_by_name(name))
            .and_then(|o| output_state(&o).fullscreen_return.as_ref().map(|r| r.zoom))
            .filter(|&zoom| zoom > 1.0);
        let stretch_in = entry_zoom.map_or(stretch, |zoom| stretch / zoom);
        (render_scale * stretch).min(capped * stretch_in.max(1.0))
    }

    fn baked_chrome_policy(
        &self,
        surface: &WlSurface,
        fullscreen: bool,
    ) -> crate::render::BakeChrome {
        let applied = asciiwm::config::applied_rule(surface);
        let mode = asciiwm::config::effective_decoration_mode(
            applied.as_ref().and_then(|r| r.decoration.as_ref()),
            &self.config.decorations.default_mode,
        );
        if fullscreen || matches!(mode, asciiwm::config::DecorationMode::None) {
            return crate::render::BakeChrome {
                bare: true,
                corner_radius: [0.0; 4],
                ink: None,
            };
        }
        let radius = asciiwm::config::effective_corner_radius(
            applied.as_ref(),
            mode,
            &self.config.decorations,
        ) as f32;
        let has_bar = self
            .decorations
            .contains_key(&crate::decorations::DecorationKey::Surface(surface.id()));
        let corner_radius = if has_bar {
            [0.0, 0.0, radius, radius]
        } else {
            [radius; 4]
        };
        crate::render::BakeChrome {
            bare: false,
            corner_radius,
            ink: asciiwm::config::effective_ascii_ink(
                applied.as_ref(),
                &self.config.decorations,
                false,
            ),
        }
    }

    pub(crate) fn drop_resize_crossfade(&mut self, id: ElementId) {
        self.resize_captures.drop_for(id);
        self.resize_crossfades.remove(&id);
    }

    fn canvas_rect_scales(&self, rect: Rectangle<f64, Logical>) -> Option<RectScales> {
        self.space
            .outputs()
            .filter_map(|o| {
                let (camera, zoom) = {
                    let os = output_state(o);
                    (os.camera, os.zoom)
                };
                let viewport = super::output_logical_size(o);
                let visible = asciiwm::canvas::visible_canvas_rect(camera, viewport, zoom);
                let scale = o.current_scale().fractional_scale();
                visible.overlaps(rect).then_some(RectScales {
                    drawn: scale * zoom,
                    output: scale,
                })
            })
            .reduce(|a, b| RectScales {
                drawn: a.drawn.max(b.drawn),
                output: a.output.max(b.output),
            })
    }

    pub(crate) fn flatten_scale_for_canvas_rect(
        &self,
        window: &Window,
        rect: Rectangle<f64, Logical>,
    ) -> f64 {
        let sharp = held_sharp_scale(window);
        self.canvas_rect_scales(rect)
            .map_or(1.0, |scales| scales.capped(sharp).max(1.0))
    }

    pub(crate) fn snapshot_closing_window(
        &mut self,
        window: &Window,
        surface: &WlSurface,
        fullscreen_output: Option<&Output>,
        fullscreen_centre: Point<i32, Logical>,
        alpha_only: bool,
    ) {
        if self.root_hidden_by_deferred_adopt(surface) {
            return;
        }
        let Some(mut backend) = self.backend.take() else {
            return;
        };
        let id = surface.id();
        if !self.close_pixels.contains_key(&id)
            && let Some(px) = backend
                .with_renderer(|r| {
                    crate::render::capture_close_pixels(
                        r,
                        surface,
                        window.geometry(),
                        Instant::now(),
                    )
                })
                .flatten()
        {
            self.close_pixels.insert(id.clone(), px);
        }
        let Some(px) = self.close_pixels.remove(&id) else {
            self.backend = Some(backend);
            return;
        };
        let scale_amplitude = self.config.effects.animation_scale;
        let geom_loc = px.geometry.loc;
        let geom_size = px.geometry.size;

        let fresh = crate::render::close_pixels_fresh(px.captured_at, Instant::now());
        let drawable = fresh
            && if let Some(output) = fullscreen_output {
                self.output_name_drawable(&output.name())
            } else if let Some(site) = self.stage.pin_of(window) {
                self.output_name_drawable(&site.output)
            } else {
                let stage_pos = self.stage.position_of(window).unwrap_or_default();
                self.canvas_rect_drawable(CanvasRect::new(stage_pos, geom_size).to_f64())
            };
        if !drawable {
            self.backend = Some(backend);
            return;
        }
        let border_shader = self.render.border_shader.clone();
        let shadow_shader = self.render.shadow_shader.clone();
        let policy = self.baked_chrome_policy(surface, fullscreen_output.is_some());
        let corner_clip = self.render.clip_program(policy.ink);
        let chrome = if policy.bare {
            None
        } else {
            let mut live = crate::render::WindowChrome::resolve(self, surface, false);
            let coverage = self
                .output_for_window(window)
                .and_then(|output| {
                    let (camera, zoom) = self.world_view(&output);
                    let (render_loc, zoom) =
                        self.window_render_transform(window, Some(&output), camera, zoom)?;
                    Some(live.coverage(
                        render_loc + window.geometry().loc.to_f64(),
                        geom_size,
                        zoom,
                        (!self.is_pinned(window)).then_some(camera),
                        self.usable_area_on(&output),
                    ))
                })
                .unwrap_or(asciiwm::canvas::Coverage::None);
            live.cover(coverage);
            let focused = self.focus_root_window().as_ref() == Some(window);
            let drawn = live.border_and_shadow(focused);
            let bar_h = self.config.decorations.title_bar_height;
            let deco_key = crate::decorations::DecorationKey::Surface(id.clone());
            let bar = self
                .decorations
                .get(&deco_key)
                .map(|d| (&d.title_bar, bar_h));
            Some(crate::render::CloseChrome {
                geometry: Rectangle::new(geom_loc.to_f64(), geom_size.to_f64()),
                corner_radius: live.content_clip().unwrap_or_default(),
                corner_clip: corner_clip.as_ref(),
                border_shader: border_shader.as_ref(),
                border_width: drawn.border_width,
                border_color: drawn.border_color,
                focused,
                shadow_shader: drawn.shadow.then_some(shadow_shader.as_ref()).flatten(),
                bar,
            })
        };
        let chrome = chrome.as_ref();
        let snapshot = if let Some(output) = fullscreen_output {
            let flatten_scale = output.current_scale().fractional_scale();
            backend
                .with_renderer(|r| {
                    crate::render::snapshot_screen(
                        r,
                        &px,
                        output.name(),
                        Point::from((
                            fullscreen_centre.x - geom_loc.x,
                            fullscreen_centre.y - geom_loc.y,
                        )),
                        flatten_scale,
                        scale_amplitude,
                        alpha_only,
                        chrome,
                    )
                })
                .flatten()
        } else if let Some(site) = self.stage.pin_of(window).cloned() {
            let flatten_scale = self
                .output_by_name(&site.output)
                .map(|o| o.current_scale().fractional_scale())
                .unwrap_or(1.0);
            let screen_origin = Point::from((
                site.screen_pos.x - geom_loc.x,
                site.screen_pos.y - geom_loc.y,
            ));
            backend
                .with_renderer(|r| {
                    crate::render::snapshot_screen(
                        r,
                        &px,
                        site.output,
                        screen_origin,
                        flatten_scale,
                        scale_amplitude,
                        alpha_only,
                        chrome,
                    )
                })
                .flatten()
        } else {
            let stage_pos = self.stage.position_of(window).unwrap_or_default();
            let window_origin = (stage_pos - geom_loc).to_f64();
            let flatten_scale = self.flatten_scale_for_canvas_rect(
                window,
                CanvasRect::new(stage_pos, geom_size).to_f64(),
            );
            let camera = self
                .output_for_window(window)
                .map(|o| output_state(&o).camera)
                .unwrap_or_default();
            backend
                .with_renderer(|r| {
                    crate::render::snapshot_canvas(
                        r,
                        &px,
                        window_origin,
                        camera,
                        flatten_scale,
                        scale_amplitude,
                        alpha_only,
                        chrome,
                    )
                })
                .flatten()
        };
        self.backend = Some(backend);
        if let Some(snapshot) = snapshot {
            self.closing_snapshots.push(snapshot);
        }
    }

    pub(super) fn output_shows_window_animations(
        &self,
        output: &Output,
        camera: Point<f64, Logical>,
        zoom: f64,
        frozen_cutoff: Option<Instant>,
    ) -> bool {
        let name = output.name();
        let viewport = output_logical_size(output);
        let visible = asciiwm::canvas::visible_canvas_rect(camera, viewport, zoom);

        for snapshot in &self.closing_snapshots {
            match snapshot.pinned_output() {
                Some(o) => {
                    if o == name {
                        return true;
                    }
                }
                None => {
                    if visible.overlaps(round_loc_and_size(snapshot.canvas_rect())) {
                        return true;
                    }
                }
            }
        }
        for fade in &self.standin_fades {
            let rect = CanvasRect::new(fade.loc, fade.suspended.size.get()).to_f64();
            if visible.overlaps(rect) {
                return true;
            }
        }
        for id in self.resize_crossfades.keys() {
            if let Some(rect) = self.animation_open_canvas_rect(*id)
                && visible.overlaps(rect)
            {
                return true;
            }
        }
        for (id, geo) in self.window_animations.scoping_entries() {
            if frozen_cutoff.is_some_and(|now| self.window_animations.frozen_at(id, now)) {
                continue;
            }
            match geo {
                Some((super::window_animation::AnimSpace::Screen(o), _)) => {
                    if o == name {
                        return true;
                    }
                }
                Some((super::window_animation::AnimSpace::Canvas, rect)) => {
                    if visible.overlaps(round_loc_and_size(rect)) {
                        return true;
                    }
                }
                None => {
                    if let Some(rect) = self.animation_open_canvas_rect(id)
                        && visible.overlaps(rect)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn animation_open_canvas_rect(
        &self,
        id: asciiwm::stage::ElementId,
    ) -> Option<Rectangle<f64, Logical>> {
        let window = self.stage.window_by_id(id)?;
        let loc = self.stage.position_of(window)?;
        Some(CanvasRect::new(loc, asciiwm::stage::StageElement::size(window)).to_f64())
    }

    pub fn capture_close_pixels_on_unmap(&mut self, surface: &WlSurface) {
        enum Change {
            Unmap,
            Remap,
            Other,
        }
        let change = with_states(surface, |states| {
            match states
                .cached_state
                .get::<SurfaceAttributes>()
                .pending()
                .buffer
            {
                Some(BufferAssignment::Removed) => Change::Unmap,
                Some(BufferAssignment::NewBuffer(_)) => Change::Remap,
                None => Change::Other,
            }
        });
        let id = surface.id();
        match change {
            Change::Remap => {
                self.close_pixels.remove(&id);
                return;
            }
            Change::Other => return,
            Change::Unmap => {}
        }
        if self.close_pixels.contains_key(&id) {
            return;
        }
        let Some(geometry) = self.window_for_surface(surface).map(|w| w.geometry()) else {
            return;
        };
        let Some(mut backend) = self.backend.take() else {
            return;
        };
        if let Some(pixels) = backend
            .with_renderer(|r| {
                crate::render::capture_close_pixels(r, surface, geometry, Instant::now())
            })
            .flatten()
        {
            self.close_pixels.insert(id, pixels);
        }
        self.backend = Some(backend);
    }
}
