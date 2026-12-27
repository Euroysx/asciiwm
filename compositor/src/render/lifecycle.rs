use std::time::Duration;

use smithay::backend::renderer::element::RenderElementStates;
use smithay::desktop::layer_map_for_output;
use smithay::input::pointer::CursorImageStatus;
use smithay::output::Output;
use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;

use asciiwm::canvas;

const FRAME_CALLBACK_THROTTLE: Duration = Duration::from_millis(995);

pub fn refresh_foreign_toplevels(state: &mut crate::state::AsciiWm) {
    let keyboard = state.seat.get_keyboard().unwrap();
    let focused = keyboard.current_focus().map(|f| f.0);
    let outputs: Vec<Output> = state
        .space
        .outputs()
        .filter(|o| !state.disconnected_outputs.contains(&o.name()))
        .cloned()
        .collect();
    asciiwm::protocols::foreign_toplevel::refresh::<crate::state::AsciiWm, _>(
        &mut state.foreign_toplevel_state,
        &mut state.foreign_toplevel_list_state,
        &state.stage,
        focused.as_ref(),
        &outputs,
    );
}

pub fn refresh_ext_workspaces(state: &mut crate::state::AsciiWm) {
    use crate::state::{output_logical_size, output_state};

    let outputs: Vec<Output> = state.space.outputs().cloned().collect();
    for output in &outputs {
        let (camera, zoom) = {
            let os = output_state(output);
            (os.camera, os.zoom)
        };
        let viewport = output_logical_size(output);
        let usable_center = state.usable_center_screen_on(output);
        let incumbent = output_state(output).active_bookmark.clone();
        let winner = canvas::active_bookmark(
            &state.bookmarks,
            camera,
            viewport,
            zoom,
            usable_center,
            incumbent.as_deref(),
        );
        if winner != incumbent {
            output_state(output).active_bookmark = winner;
            state.active_bookmark_dirty = true;
        }
    }

    let active = state
        .active_output()
        .and_then(|o| output_state(&o).active_bookmark.clone());
    let live_outputs: Vec<Output> = outputs
        .iter()
        .filter(|o| !state.disconnected_outputs.contains(&o.name()))
        .cloned()
        .collect();
    asciiwm::protocols::ext_workspace::refresh::<crate::state::AsciiWm>(
        &mut state.ext_workspace_state,
        &state.bookmarks,
        active.as_deref(),
        &live_outputs,
    );
}

fn frame_callback_filter<'a>(
    output: &'a Output,
    on_screen: bool,
) -> impl FnMut(
    &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    &smithay::wayland::compositor::SurfaceData,
) -> Option<Output>
+ Copy
+ 'a {
    move |_surface, _states| {
        if on_screen {
            Some(output.clone())
        } else {
            None
        }
    }
}

pub fn update_primary_scanout_output(
    state: &crate::state::AsciiWm,
    output: &Output,
    states: &RenderElementStates,
) {
    use smithay::desktop::utils::update_surface_primary_scanout_output;
    use smithay::wayland::compositor::TraversalAction;
    use smithay::wayland::compositor::with_surface_tree_downward;

    for window in state.stage.windows().filter_map(|w| w.client()) {
        window.with_surfaces(|surface, surface_data| {
            update_surface_primary_scanout_output(
                surface,
                output,
                surface_data,
                None,
                states,
                smithay::backend::renderer::element::default_primary_scanout_output_compare,
            );
        });
    }

    let layer_map = layer_map_for_output(output);
    for layer_surface in layer_map.layers() {
        layer_surface.with_surfaces(|surface, surface_data| {
            update_surface_primary_scanout_output(
                surface,
                output,
                surface_data,
                None,
                states,
                smithay::backend::renderer::element::default_primary_scanout_output_compare,
            );
        });
    }
    drop(layer_map);

    for cl in &state.canvas_layers {
        with_surface_tree_downward(
            cl.surface.wl_surface(),
            (),
            |_, _, _| TraversalAction::DoChildren(()),
            |surface, surface_data, _| {
                update_surface_primary_scanout_output(
                    surface,
                    output,
                    surface_data,
                    None,
                    states,
                    smithay::backend::renderer::element::default_primary_scanout_output_compare,
                );
            },
            |_, _, _| true,
        );
    }

    if let Some(lock_surface) = state.lock_surfaces.get(output) {
        with_surface_tree_downward(
            lock_surface.wl_surface(),
            (),
            |_, _, _| TraversalAction::DoChildren(()),
            |surface, surface_data, _| {
                update_surface_primary_scanout_output(
                    surface,
                    output,
                    surface_data,
                    None,
                    states,
                    smithay::backend::renderer::element::default_primary_scanout_output_compare,
                );
            },
            |_, _, _| true,
        );
    }
}

pub fn take_presentation_feedback(
    state: &crate::state::AsciiWm,
    output: &Output,
    states: &RenderElementStates,
) -> smithay::desktop::utils::OutputPresentationFeedback {
    use smithay::desktop::utils::{
        OutputPresentationFeedback, surface_presentation_feedback_flags_from_states,
        surface_primary_scanout_output, take_presentation_feedback_surface_tree,
    };

    let mut feedback = OutputPresentationFeedback::new(output);

    for window in state.stage.windows().filter_map(|w| w.client()) {
        window.take_presentation_feedback(
            &mut feedback,
            surface_primary_scanout_output,
            |surface, _| surface_presentation_feedback_flags_from_states(surface, None, states),
        );
    }

    let layer_map = layer_map_for_output(output);
    for layer_surface in layer_map.layers() {
        layer_surface.take_presentation_feedback(
            &mut feedback,
            surface_primary_scanout_output,
            |surface, _| surface_presentation_feedback_flags_from_states(surface, None, states),
        );
    }
    drop(layer_map);

    for cl in &state.canvas_layers {
        take_presentation_feedback_surface_tree(
            cl.surface.wl_surface(),
            &mut feedback,
            surface_primary_scanout_output,
            |surface, _| surface_presentation_feedback_flags_from_states(surface, None, states),
        );
    }

    if let Some(lock_surface) = state.lock_surfaces.get(output) {
        take_presentation_feedback_surface_tree(
            lock_surface.wl_surface(),
            &mut feedback,
            surface_primary_scanout_output,
            |surface, _| surface_presentation_feedback_flags_from_states(surface, None, states),
        );
    }

    feedback
}

pub fn send_dmabuf_feedbacks(
    state: &crate::state::AsciiWm,
    output: &Output,
    feedback: &crate::backend::udev::SurfaceDmabufFeedback,
    states: &RenderElementStates,
) {
    use smithay::backend::renderer::element::utils::select_dmabuf_feedback;
    use smithay::desktop::utils::{
        send_dmabuf_feedback_surface_tree, surface_primary_scanout_output,
    };

    let select = |surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
                  _: &smithay::wayland::compositor::SurfaceData| {
        select_dmabuf_feedback(surface, states, &feedback.render, &feedback.scanout)
    };

    for window in state.stage.windows().filter_map(|w| w.client()) {
        window.send_dmabuf_feedback(output, surface_primary_scanout_output, select);
    }

    for layer_surface in layer_map_for_output(output).layers() {
        layer_surface.send_dmabuf_feedback(output, surface_primary_scanout_output, select);
    }

    for cl in &state.canvas_layers {
        send_dmabuf_feedback_surface_tree(
            cl.surface.wl_surface(),
            output,
            surface_primary_scanout_output,
            select,
        );
    }

    if let Some(lock_surface) = state.lock_surfaces.get(output) {
        send_dmabuf_feedback_surface_tree(
            lock_surface.wl_surface(),
            output,
            surface_primary_scanout_output,
            select,
        );
    }

    if let CursorImageStatus::Surface(ref surface) = state.cursor.cursor_status {
        send_dmabuf_feedback_surface_tree(surface, output, surface_primary_scanout_output, select);
    }
}

pub fn post_render(state: &mut crate::state::AsciiWm, output: &Output) {
    let time = state.start_time.elapsed();

    let (camera, zoom) = {
        let os = crate::state::output_state(output);
        (os.camera, os.zoom)
    };
    let viewport_size = crate::state::output_logical_size(output);
    let visible_rect = canvas::visible_canvas_rect(camera, viewport_size, zoom);

    for window in state.stage.windows().filter_map(|w| w.client()) {
        let Some(loc) = state.stage.position_of(window) else {
            continue;
        };
        let mut bbox = window.bbox_with_popups().to_f64();
        bbox.loc += (loc - window.geometry().loc).to_f64();
        let on_screen = visible_rect.overlaps(bbox);

        window.send_frame(
            output,
            time,
            Some(FRAME_CALLBACK_THROTTLE),
            frame_callback_filter(output, on_screen),
        );
    }

    {
        let lock_frame = state.session_lock.renders_lock_frame();
        let output_fullscreen = state.is_output_visually_fullscreen(output);
        let layer_map = layer_map_for_output(output);
        for layer_surface in layer_map.layers() {
            let on_screen =
                !lock_frame && (!output_fullscreen || layer_surface.layer() == WlrLayer::Overlay);
            layer_surface.send_frame(
                output,
                time,
                Some(FRAME_CALLBACK_THROTTLE),
                frame_callback_filter(output, on_screen),
            );
        }
    }

    for cl in &state.canvas_layers {
        let on_screen = cl.position.is_none_or(|pos| {
            let mut bbox = cl.surface.bbox_with_popups().to_f64();
            bbox.loc += pos.to_f64();
            visible_rect.overlaps(bbox)
        });
        cl.surface.send_frame(
            output,
            time,
            Some(FRAME_CALLBACK_THROTTLE),
            frame_callback_filter(output, on_screen),
        );
    }

    if let CursorImageStatus::Surface(ref surface) = state.cursor.cursor_status {
        smithay::desktop::utils::send_frames_surface_tree(
            surface,
            output,
            time,
            Some(Duration::ZERO),
            frame_callback_filter(output, true),
        );
    }

    if let Some(lock_surface) = state.lock_surfaces.get(output) {
        smithay::desktop::utils::send_frames_surface_tree(
            lock_surface.wl_surface(),
            output,
            time,
            Some(Duration::ZERO),
            frame_callback_filter(output, true),
        );
    }

    state.stage.retain_alive();
    state.refresh_window_outputs();
    state.popups.cleanup();
    layer_map_for_output(output).cleanup();
    #[cfg(debug_assertions)]
    state.verify_stage_invariants();

    state.refresh_idle_inhibit();
}

pub fn send_frame_callbacks_fallback(state: &mut crate::state::AsciiWm) {
    let time = state.start_time.elapsed();
    let outputs: Vec<Output> = state
        .space
        .outputs()
        .filter(|o| !state.disconnected_outputs.contains(&o.name()))
        .cloned()
        .collect();

    for layer_output in outputs
        .iter()
        .filter(|o| !state.dpms_off_outputs.contains(o))
    {
        let layer_map = layer_map_for_output(layer_output);
        for layer_surface in layer_map.layers() {
            layer_surface.send_frame(layer_output, time, Some(FRAME_CALLBACK_THROTTLE), |_, _| {
                None
            });
        }
    }

    let Some(output) = outputs.first() else {
        return;
    };
    for window in state.stage.windows().filter_map(|w| w.client()) {
        window.send_frame(output, time, Some(FRAME_CALLBACK_THROTTLE), |_, _| None);
    }
    for cl in &state.canvas_layers {
        cl.surface
            .send_frame(output, time, Some(FRAME_CALLBACK_THROTTLE), |_, _| None);
    }
}
