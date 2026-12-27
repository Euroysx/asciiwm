use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::ExportMem;
use smithay::backend::renderer::element::RenderElement;
use smithay::backend::renderer::element::utils::{Relocate, RelocateRenderElement};
use smithay::output::Output;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_shm;
use smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::ext_image_copy_capture_frame_v1::FailureReason;
use smithay::utils::{Physical, Rectangle, Scale, Size, Transform};

use super::OutputRenderElements;
use super::renderer::AsciiRenderer;

fn get_capture_state<'a>(
    map: &'a mut std::collections::HashMap<String, crate::state::CaptureOutputState>,
    key: &str,
    size: Size<i32, Physical>,
    scale: Scale<f64>,
    transform: Transform,
    paint_cursors: bool,
    now: std::time::Duration,
) -> &'a mut crate::state::CaptureOutputState {
    let cs = map
        .entry(key.to_owned())
        .or_insert_with(|| crate::state::CaptureOutputState {
            damage_tracker: smithay::backend::renderer::damage::OutputDamageTracker::new(
                size, scale, transform,
            ),
            offscreen_texture: None,
            age: 0,
            last_paint_cursors: paint_cursors,
            last_used: now,
            last_submit: None,
        });
    cs.last_used = now;
    cs
}

fn capture_min_interval(max_fps: u32) -> Option<std::time::Duration> {
    (max_fps > 0).then(|| std::time::Duration::from_secs_f64(1.0 / max_fps as f64))
}

fn complete_after_sync(
    state: &mut crate::state::AsciiWm,
    sync: smithay::backend::renderer::sync::SyncPoint,
    complete: impl FnOnce(&mut crate::state::AsciiWm) + 'static,
) {
    use smithay::reexports::calloop::{Interest, Mode, PostAction, generic::Generic};

    let Some(fd) = sync.export() else {
        complete(state);
        return;
    };
    let mut complete = Some(complete);
    let _ = state.loop_handle.insert_source(
        Generic::new(fd, Interest::READ, Mode::OneShot),
        move |_, _, data: &mut crate::state::AsciiWm| {
            if let Some(complete) = complete.take() {
                complete(data);
            }
            Ok(PostAction::Remove)
        },
    );
}

fn wait_if_unexportable<R: AsciiRenderer>(
    renderer: &mut R,
    sync: &smithay::backend::renderer::sync::SyncPoint,
) -> Result<(), R::Error> {
    if sync.contains_fence() && !sync.is_exportable() {
        renderer.wait(sync)
    } else {
        Ok(())
    }
}

fn schedule_capture_retry(
    state: &mut crate::state::AsciiWm,
    delay: std::time::Duration,
    output: Output,
) {
    use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
    let timer = Timer::from_duration(delay);
    let _ =
        state
            .loop_handle
            .insert_source(timer, move |_, _, data: &mut crate::state::AsciiWm| {
                data.redraws_needed.insert(output.clone());
                TimeoutAction::Drop
            });
}

fn stamp_capture_submit(
    map: &mut std::collections::HashMap<String, crate::state::CaptureOutputState>,
    key: &str,
    use_persistent: bool,
    now: std::time::Duration,
) {
    if use_persistent && let Some(cs) = map.get_mut(key) {
        cs.last_submit = Some(now);
    }
}

pub struct CaptureWork {
    pub output: bool,
    pub toplevel: bool,
}

pub fn capture_work_pending(state: &mut crate::state::AsciiWm, output: &Output) -> CaptureWork {
    use asciiwm::protocols::image_copy_capture::PendingCaptureKind;

    let timestamp = crate::state::monotonic_now();
    let min_interval = capture_min_interval(state.config.backend.max_capture_fps);
    let (due, retry) = state
        .image_copy_capture_state
        .due_toplevel_frames(timestamp, min_interval);
    let captures = &state.pending_captures;
    let work = CaptureWork {
        output: captures
            .iter()
            .any(|c| matches!(&c.kind, PendingCaptureKind::Output(o) if o == output))
            || state
                .pending_screencopies
                .iter()
                .any(|sc| sc.output() == output),
        toplevel: !due.is_empty()
            || captures
                .iter()
                .any(|c| matches!(c.kind, PendingCaptureKind::Toplevel(_))),
    };
    if !work.output
        && !work.toplevel
        && let Some(delay) = retry
    {
        schedule_capture_retry(state, delay, output.clone());
    }
    work
}

fn capture_elements<R: AsciiRenderer>(
    elements: &[OutputRenderElements<R>],
    paint_cursors: bool,
) -> Vec<&OutputRenderElements<R>> {
    elements
        .iter()
        .filter(|e| {
            paint_cursors
                || !matches!(
                    e,
                    OutputRenderElements::Cursor(_) | OutputRenderElements::CursorSurface(_)
                )
        })
        .collect()
}

pub fn promote_output_captures<R: AsciiRenderer>(
    state: &mut crate::state::AsciiWm,
    output: &Output,
    elements: &[OutputRenderElements<R>],
) {
    let timestamp = crate::state::monotonic_now();
    let min_interval = capture_min_interval(state.config.backend.max_capture_fps);

    let (due, retry) =
        state
            .image_copy_capture_state
            .due_output_frames(output, timestamp, min_interval);
    if let Some(delay) = retry {
        schedule_capture_retry(state, delay, output.clone());
    }
    if due.is_empty() {
        return;
    }

    let scale = Scale::from(output.current_scale().fractional_scale());
    let transform = output.current_transform();
    for frame in due {
        let use_elements = capture_elements(elements, frame.paint_cursors);
        if let Some(capture) = state.image_copy_capture_state.promote_if_changed(
            frame,
            &use_elements,
            scale,
            transform,
            timestamp,
        ) {
            state.pending_captures.push(capture);
        }
    }
}

pub fn render_screencopy<R: AsciiRenderer>(
    state: &mut crate::state::AsciiWm,
    renderer: &mut R,
    output: &Output,
    elements: &[OutputRenderElements<R>],
) where
    OutputRenderElements<R>: RenderElement<R>,
{
    use asciiwm::protocols::screencopy::ScreencopyBuffer;

    let timestamp = crate::state::monotonic_now();
    let min_interval = capture_min_interval(state.config.backend.max_capture_fps);
    let capture_key = format!("sc:{}", output.name());

    let throttle_with_damage = min_interval.is_some_and(|iv| {
        state
            .render
            .capture_state
            .get(&capture_key)
            .and_then(|cs| cs.last_submit)
            .is_some_and(|last| timestamp.saturating_sub(last) < iv)
    });

    let mut pending = Vec::new();
    let mut i = 0;
    while i < state.pending_screencopies.len() {
        let sc = &state.pending_screencopies[i];
        if sc.output() == output && !(throttle_with_damage && sc.with_damage()) {
            pending.push(state.pending_screencopies.swap_remove(i));
        } else {
            i += 1;
        }
    }

    if pending.is_empty() {
        return;
    }

    let output_scale = output.current_scale().fractional_scale();
    let scale = Scale::from(output_scale);
    let transform = output.current_transform();
    let output_mode_size = output.current_mode().unwrap().size;
    let opaque_clear = state.fullscreen_conceals_canvas(output);

    for screencopy in pending {
        let size = screencopy.buffer_size();
        let paint_cursors = screencopy.overlay_cursor();
        let offset = screencopy.region_loc().upscale(-1);
        let use_elements: Vec<_> = elements
            .iter()
            .filter(|e| {
                paint_cursors
                    || !matches!(
                        e,
                        OutputRenderElements::Cursor(_) | OutputRenderElements::CursorSurface(_)
                    )
            })
            .map(|e| RelocateRenderElement::from_element(e, offset, Relocate::Relative))
            .collect();

        let use_persistent = size == output_mode_size;

        if use_persistent
            && let Some(cs) = state.render.capture_state.get_mut(&capture_key)
            && cs.last_paint_cursors != paint_cursors
        {
            cs.age = 0;
            cs.last_paint_cursors = paint_cursors;
        }

        match screencopy.buffer() {
            ScreencopyBuffer::Dmabuf(dmabuf) => {
                let mut dmabuf = dmabuf.clone();
                if use_persistent {
                    get_capture_state(
                        &mut state.render.capture_state,
                        &capture_key,
                        size,
                        scale,
                        transform,
                        paint_cursors,
                        timestamp,
                    );
                }
                match render_to_dmabuf(
                    renderer,
                    &mut dmabuf,
                    size,
                    scale,
                    transform,
                    opaque_clear,
                    &use_elements,
                ) {
                    Ok(sync) => {
                        if let Err(e) = wait_if_unexportable(renderer, &sync) {
                            tracing::warn!("screencopy: dmabuf sync wait failed: {e:?}");
                            continue;
                        }
                        stamp_capture_submit(
                            &mut state.render.capture_state,
                            &capture_key,
                            use_persistent,
                            timestamp,
                        );
                        complete_after_sync(state, sync, move |_| {
                            screencopy.submit(false, timestamp);
                        });
                    }
                    Err(e) => {
                        tracing::warn!("screencopy: dmabuf render failed: {e:?}");
                    }
                }
            }
            ScreencopyBuffer::Shm(wl_buffer) => {
                let cs = if use_persistent {
                    Some(get_capture_state(
                        &mut state.render.capture_state,
                        &capture_key,
                        size,
                        scale,
                        transform,
                        paint_cursors,
                        timestamp,
                    ))
                } else {
                    None
                };
                let result = render_to_offscreen(
                    renderer,
                    size,
                    scale,
                    transform,
                    Fourcc::Xrgb8888,
                    opaque_clear,
                    &use_elements,
                    cs,
                );
                match result {
                    Ok(mapping) => {
                        let copied = renderer
                            .map_texture(&mapping)
                            .map_err(|e| tracing::warn!("screencopy: map_texture failed: {e:?}"))
                            .is_ok_and(|bytes| {
                                copy_to_shm(wl_buffer, size, &[wl_shm::Format::Xrgb8888], bytes)
                                    .is_ok()
                            });
                        if copied {
                            stamp_capture_submit(
                                &mut state.render.capture_state,
                                &capture_key,
                                use_persistent,
                                timestamp,
                            );
                            screencopy.submit(false, timestamp);
                        } else {
                            tracing::warn!("screencopy: SHM buffer copy failed");
                        }
                    }
                    Err(e) => {
                        tracing::warn!("screencopy: offscreen render failed: {e:?}");
                    }
                }
            }
        }
    }
}

fn clear_color_for(format: Fourcc, opaque: bool) -> [f32; 4] {
    if opaque {
        return [0.0, 0.0, 0.0, 1.0];
    }
    match format {
        Fourcc::Argb8888
        | Fourcc::Abgr8888
        | Fourcc::Rgba8888
        | Fourcc::Bgra8888
        | Fourcc::Argb2101010
        | Fourcc::Abgr2101010
        | Fourcc::Rgba1010102
        | Fourcc::Bgra1010102
        | Fourcc::Argb16161616f
        | Fourcc::Abgr16161616f => [0.0, 0.0, 0.0, 0.0],
        _ => [0.0, 0.0, 0.0, 1.0],
    }
}

#[allow(clippy::too_many_arguments)]
fn render_to_offscreen<R: AsciiRenderer, E: RenderElement<R>>(
    renderer: &mut R,
    size: smithay::utils::Size<i32, Physical>,
    scale: Scale<f64>,
    transform: Transform,
    format: Fourcc,
    opaque_clear: bool,
    elements: &[E],
    capture_state: Option<&mut crate::state::CaptureOutputState>,
) -> Result<<R as ExportMem>::TextureMapping, Box<dyn std::error::Error>> {
    use smithay::backend::renderer::Offscreen;
    use smithay::backend::renderer::damage::OutputDamageTracker;
    use smithay::backend::renderer::gles::GlesTexture;

    let buffer_size = size.to_logical(1).to_buffer(1, Transform::Normal);
    let clear = clear_color_for(format, opaque_clear);

    if let Some(cs) = capture_state {
        let tex = match &mut cs.offscreen_texture {
            Some((tex, cached_size)) if *cached_size == size => tex,
            slot => {
                let new_tex: GlesTexture =
                    Offscreen::<GlesTexture>::create_buffer(renderer, format, buffer_size)?;
                *slot = Some((new_tex, size));
                cs.damage_tracker = OutputDamageTracker::new(size, scale, transform);
                cs.age = 0;
                &mut slot.as_mut().unwrap().0
            }
        };

        let mut target = renderer.bind(tex)?;
        let _ = cs
            .damage_tracker
            .render_output(renderer, &mut target, cs.age, elements, clear)?;
        cs.age = 1;

        Ok(renderer.copy_framebuffer(&target, Rectangle::from_size(buffer_size), format)?)
    } else {
        let mut texture: GlesTexture =
            Offscreen::<GlesTexture>::create_buffer(renderer, format, buffer_size)?;
        let mut target = renderer.bind(&mut texture)?;
        let mut damage_tracker = OutputDamageTracker::new(size, scale, transform);
        let _ = damage_tracker.render_output(renderer, &mut target, 0, elements, clear)?;
        Ok(renderer.copy_framebuffer(&target, Rectangle::from_size(buffer_size), format)?)
    }
}

pub(crate) fn render_elements_to_rgba<R: AsciiRenderer>(
    renderer: &mut R,
    size: Size<i32, Physical>,
    scale: Scale<f64>,
    elements: &[&OutputRenderElements<R>],
) -> Result<Vec<u8>, String>
where
    OutputRenderElements<R>: RenderElement<R>,
{
    let mapping = render_to_offscreen(
        renderer,
        size,
        scale,
        Transform::Normal,
        Fourcc::Abgr8888,
        false,
        elements,
        None,
    )
    .map_err(|e| format!("offscreen render failed: {e:?}"))?;
    let bytes = renderer
        .map_texture(&mapping)
        .map_err(|e| format!("map_texture failed: {e:?}"))?;
    Ok(bytes.to_vec())
}

fn render_to_dmabuf<R: AsciiRenderer, E: RenderElement<R>>(
    renderer: &mut R,
    dmabuf: &mut smithay::backend::allocator::dmabuf::Dmabuf,
    size: Size<i32, Physical>,
    scale: Scale<f64>,
    transform: Transform,
    opaque_clear: bool,
    elements: &[E],
) -> Result<smithay::backend::renderer::sync::SyncPoint, Box<dyn std::error::Error>> {
    use smithay::backend::allocator::Buffer;
    use smithay::backend::renderer::damage::OutputDamageTracker;

    let clear = clear_color_for(dmabuf.format().code, opaque_clear);
    let mut target = renderer.bind(dmabuf)?;
    let mut damage_tracker = OutputDamageTracker::new(size, scale, transform);
    Ok(damage_tracker
        .render_output(renderer, &mut target, 0, elements, clear)?
        .sync)
}

pub fn render_capture_frames<R: AsciiRenderer>(
    state: &mut crate::state::AsciiWm,
    renderer: &mut R,
    output: &Output,
    elements: &[OutputRenderElements<R>],
) where
    OutputRenderElements<R>: RenderElement<R>,
{
    let timestamp = crate::state::monotonic_now();

    let mut pending = Vec::new();
    let mut i = 0;
    while i < state.pending_captures.len() {
        let matches = matches!(
            &state.pending_captures[i].kind,
            asciiwm::protocols::image_copy_capture::PendingCaptureKind::Output(o) if o == output,
        );
        if matches {
            pending.push(state.pending_captures.swap_remove(i));
        } else {
            i += 1;
        }
    }

    if pending.is_empty() {
        return;
    }

    let output_scale = output.current_scale().fractional_scale();
    let scale = Scale::from(output_scale);
    let output_transform = output.current_transform();
    let output_mode_size = output.current_mode().unwrap().size;
    let capture_key = format!("cap:{}", output.name());
    let opaque_clear = state.fullscreen_conceals_canvas(output);

    for capture in pending {
        let paint_cursors = capture.paint_cursors;
        let use_elements = capture_elements(elements, paint_cursors);

        let use_persistent = capture.buffer_size == output_mode_size;

        if use_persistent
            && let Some(cs) = state.render.capture_state.get_mut(&capture_key)
            && cs.last_paint_cursors != paint_cursors
        {
            cs.age = 0;
            cs.last_paint_cursors = paint_cursors;
        }

        let mut sync = None;
        let outcome = if let Ok(dmabuf) = smithay::wayland::dmabuf::get_dmabuf(&capture.buffer) {
            let mut dmabuf = dmabuf.clone();
            match render_to_dmabuf(
                renderer,
                &mut dmabuf,
                capture.buffer_size,
                scale,
                output_transform,
                opaque_clear,
                &use_elements,
            ) {
                Ok(s) => match wait_if_unexportable(renderer, &s) {
                    Ok(()) => {
                        sync = Some(s);
                        Ok(())
                    }
                    Err(e) => {
                        tracing::warn!("capture: dmabuf sync wait failed: {e:?}");
                        Err(FailureReason::Unknown)
                    }
                },
                Err(e) => {
                    tracing::warn!("capture: dmabuf render failed: {e:?}");
                    Err(FailureReason::Unknown)
                }
            }
        } else {
            let cs = if use_persistent {
                Some(get_capture_state(
                    &mut state.render.capture_state,
                    &capture_key,
                    capture.buffer_size,
                    scale,
                    output_transform,
                    paint_cursors,
                    timestamp,
                ))
            } else {
                None
            };
            let result = render_to_offscreen(
                renderer,
                capture.buffer_size,
                scale,
                output_transform,
                Fourcc::Xrgb8888,
                opaque_clear,
                &use_elements,
                cs,
            );
            match result {
                Ok(mapping) => match renderer.map_texture(&mapping) {
                    Ok(bytes) => copy_capture_to_shm(&capture.buffer, capture.buffer_size, bytes),
                    Err(e) => {
                        tracing::warn!("capture: map_texture failed: {e:?}");
                        Err(FailureReason::Unknown)
                    }
                },
                Err(e) => {
                    tracing::warn!("capture: offscreen render failed: {e:?}");
                    Err(FailureReason::Unknown)
                }
            }
        };

        if let Err(reason) = outcome {
            capture.frame.failed(reason);
            state.image_copy_capture_state.frame_failed(&capture.frame);
        } else {
            state.image_copy_capture_state.frame_rendered(
                &capture.frame,
                &use_elements,
                scale,
                output_transform,
            );
            let w = capture.buffer_size.w;
            let h = capture.buffer_size.h;
            capture.frame.transform(output_transform.into());
            capture.frame.damage(0, 0, w, h);
            let tv_sec_hi = (timestamp.as_secs() >> 32) as u32;
            let tv_sec_lo = (timestamp.as_secs() & 0xFFFFFFFF) as u32;
            let tv_nsec = timestamp.subsec_nanos();
            capture
                .frame
                .presentation_time(tv_sec_hi, tv_sec_lo, tv_nsec);
            let frame = capture.frame.clone();
            let done = move |data: &mut crate::state::AsciiWm| {
                frame.ready();
                let frame_data = frame.data::<std::sync::Mutex<
                    asciiwm::protocols::image_copy_capture::CaptureFrameData,
                >>();
                if let Some(fd) = frame_data {
                    let fd = fd.lock().unwrap();
                    data.image_copy_capture_state.frame_done(&fd.session);
                }
            };
            match sync.take() {
                Some(sync) => complete_after_sync(state, sync, done),
                None => done(state),
            }
        }
    }
}

fn toplevel_capture_elements<R: AsciiRenderer>(
    state: &crate::state::AsciiWm,
    renderer: &mut R,
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    scale: Scale<f64>,
) -> Option<Vec<OutputRenderElements<R>>> {
    use smithay::backend::renderer::element::Kind;
    use smithay::backend::renderer::element::surface::WaylandSurfaceRenderElement;
    use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
    use smithay::utils::Point;

    let window = state.window_for_surface(surface)?;
    let geo = window.geometry();
    if geo.size.w <= 0 || geo.size.h <= 0 {
        return None;
    }

    let origin = Point::<i32, smithay::utils::Logical>::from((-geo.loc.x, -geo.loc.y))
        .to_physical_precise_round(scale);

    let opacity = asciiwm::config::applied_rule(surface)
        .and_then(|r| r.opacity)
        .unwrap_or(1.0) as f32;

    let surface_elems = render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(
        renderer,
        surface,
        origin,
        scale,
        opacity,
        Kind::Unspecified,
    );

    let mut popup_elems: Vec<WaylandSurfaceRenderElement<R>> = Vec::new();
    for (popup, popup_offset) in smithay::desktop::PopupManager::popups_for_surface(surface) {
        let popup_geo = popup.geometry();
        let popup_origin = Point::<i32, smithay::utils::Logical>::from((
            popup_offset.x - popup_geo.loc.x,
            popup_offset.y - popup_geo.loc.y,
        ))
        .to_physical_precise_round(scale);
        popup_elems.extend(render_elements_from_surface_tree::<
            _,
            WaylandSurfaceRenderElement<R>,
        >(
            renderer,
            popup.wl_surface(),
            popup_origin,
            scale,
            opacity,
            Kind::Unspecified,
        ));
    }

    Some(
        popup_elems
            .into_iter()
            .chain(surface_elems)
            .map(OutputRenderElements::Layer)
            .collect(),
    )
}

pub fn render_toplevel_captures<R: AsciiRenderer>(
    state: &mut crate::state::AsciiWm,
    renderer: &mut R,
    output: &Output,
) where
    OutputRenderElements<R>: RenderElement<R>,
{
    use asciiwm::protocols::image_copy_capture::PendingCaptureKind;

    let timestamp = crate::state::monotonic_now();
    let min_interval = capture_min_interval(state.config.backend.max_capture_fps);
    let scale = Scale::from(1.0);

    let mut first = Vec::new();
    let mut i = 0;
    while i < state.pending_captures.len() {
        if matches!(
            &state.pending_captures[i].kind,
            PendingCaptureKind::Toplevel(_)
        ) {
            first.push(state.pending_captures.swap_remove(i));
        } else {
            i += 1;
        }
    }
    let (due, retry) = state
        .image_copy_capture_state
        .due_toplevel_frames(timestamp, min_interval);
    if let Some(delay) = retry {
        schedule_capture_retry(state, delay, output.clone());
    }
    if first.is_empty() && due.is_empty() {
        return;
    }

    let mut pending = Vec::new();
    for capture in first {
        let PendingCaptureKind::Toplevel(surface) = &capture.kind else {
            continue;
        };
        let elems = toplevel_capture_elements(state, renderer, surface, scale);
        pending.push((capture, elems));
    }
    for frame in due {
        let PendingCaptureKind::Toplevel(surface) = &frame.kind else {
            continue;
        };
        let elems = toplevel_capture_elements(state, renderer, surface, scale);
        if let Some(capture) = state.image_copy_capture_state.promote_if_changed(
            frame,
            elems.as_deref().unwrap_or_default(),
            scale,
            Transform::Normal,
            timestamp,
        ) {
            pending.push((capture, elems));
        }
    }

    for (capture, elems) in pending {
        let PendingCaptureKind::Toplevel(ref surface) = capture.kind else {
            continue;
        };
        let Some(elems) = elems else {
            capture.frame.failed(FailureReason::Unknown);
            state.image_copy_capture_state.frame_failed(&capture.frame);
            continue;
        };
        let elems_refs: Vec<&OutputRenderElements<R>> = elems.iter().collect();

        let mut sync = None;
        let outcome = if let Ok(dmabuf) = smithay::wayland::dmabuf::get_dmabuf(&capture.buffer) {
            let mut dmabuf = dmabuf.clone();
            match render_to_dmabuf(
                renderer,
                &mut dmabuf,
                capture.buffer_size,
                scale,
                Transform::Normal,
                false,
                &elems_refs,
            ) {
                Ok(s) => match wait_if_unexportable(renderer, &s) {
                    Ok(()) => {
                        sync = Some(s);
                        Ok(())
                    }
                    Err(e) => {
                        tracing::warn!("toplevel capture: dmabuf sync wait failed: {e:?}");
                        Err(FailureReason::Unknown)
                    }
                },
                Err(e) => {
                    tracing::warn!("toplevel capture: dmabuf render failed: {e:?}");
                    Err(FailureReason::Unknown)
                }
            }
        } else {
            let cap_key = format!("cap-tl:{:?}", surface.id());
            let cs = Some(get_capture_state(
                &mut state.render.capture_state,
                &cap_key,
                capture.buffer_size,
                scale,
                Transform::Normal,
                capture.paint_cursors,
                timestamp,
            ));
            match render_to_offscreen(
                renderer,
                capture.buffer_size,
                scale,
                Transform::Normal,
                Fourcc::Argb8888,
                false,
                &elems_refs,
                cs,
            ) {
                Ok(mapping) => match renderer.map_texture(&mapping) {
                    Ok(bytes) => copy_capture_to_shm(&capture.buffer, capture.buffer_size, bytes),
                    Err(e) => {
                        tracing::warn!("toplevel capture: map_texture failed: {e:?}");
                        Err(FailureReason::Unknown)
                    }
                },
                Err(e) => {
                    tracing::warn!("toplevel capture: offscreen render failed: {e:?}");
                    Err(FailureReason::Unknown)
                }
            }
        };

        if let Err(reason) = outcome {
            capture.frame.failed(reason);
            state.image_copy_capture_state.frame_failed(&capture.frame);
        } else {
            state.image_copy_capture_state.frame_rendered(
                &capture.frame,
                &elems_refs,
                scale,
                Transform::Normal,
            );
            let w = capture.buffer_size.w;
            let h = capture.buffer_size.h;
            capture.frame.transform(Transform::Normal.into());
            capture.frame.damage(0, 0, w, h);
            let tv_sec_hi = (timestamp.as_secs() >> 32) as u32;
            let tv_sec_lo = (timestamp.as_secs() & 0xFFFFFFFF) as u32;
            let tv_nsec = timestamp.subsec_nanos();
            capture
                .frame
                .presentation_time(tv_sec_hi, tv_sec_lo, tv_nsec);
            let frame = capture.frame.clone();
            let done = move |data: &mut crate::state::AsciiWm| {
                frame.ready();
                let frame_data = frame.data::<std::sync::Mutex<
                    asciiwm::protocols::image_copy_capture::CaptureFrameData,
                >>();
                if let Some(fd) = frame_data {
                    let fd = fd.lock().unwrap();
                    data.image_copy_capture_state.frame_done(&fd.session);
                }
            };
            match sync.take() {
                Some(sync) => complete_after_sync(state, sync, done),
                None => done(state),
            }
        }
    }
}

#[derive(Debug)]
enum ShmCopyError {
    Constraints,
    Access,
}

fn copy_to_shm(
    buffer: &WlBuffer,
    size: Size<i32, Physical>,
    formats: &[wl_shm::Format],
    pixels: &[u8],
) -> Result<(), ShmCopyError> {
    use smithay::wayland::shm;

    let row_len = size.w as usize * 4;
    let rows = size.h as usize;
    shm::with_buffer_contents_mut(buffer, |pool, pool_len, data| {
        if !formats.contains(&data.format)
            || data.width != size.w
            || data.height != size.h
            || (data.stride as usize) < row_len
        {
            return Err(ShmCopyError::Constraints);
        }
        let (offset, stride) = (data.offset as usize, data.stride as usize);
        let end = offset + stride * (rows - 1) + row_len;
        if end > pool_len || pixels.len() < row_len * rows {
            return Err(ShmCopyError::Access);
        }
        for row in 0..rows {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    pixels.as_ptr().add(row * row_len),
                    pool.add(offset + row * stride),
                    row_len,
                );
            }
        }
        Ok(())
    })
    .map_err(|_| ShmCopyError::Access)?
}

fn copy_capture_to_shm(
    buffer: &WlBuffer,
    size: Size<i32, Physical>,
    pixels: &[u8],
) -> Result<(), FailureReason> {
    copy_to_shm(
        buffer,
        size,
        &[wl_shm::Format::Xrgb8888, wl_shm::Format::Argb8888],
        pixels,
    )
    .map_err(|e| match e {
        ShmCopyError::Constraints => FailureReason::BufferConstraints,
        ShmCopyError::Access => FailureReason::Unknown,
    })
}

#[cfg(test)]
mod tests {
    use super::capture_min_interval;
    use std::time::Duration;

    #[test]
    fn zero_fps_is_unlimited() {
        assert_eq!(capture_min_interval(0), None);
    }

    #[test]
    fn positive_fps_maps_to_interval() {
        assert_eq!(capture_min_interval(1), Some(Duration::from_secs(1)));
        assert_eq!(
            capture_min_interval(60),
            Some(Duration::from_secs_f64(1.0 / 60.0))
        );
    }
}
