use std::collections::HashSet;

use smithay::{
    input::{
        SeatHandler,
        pointer::{ButtonEvent, GrabStartData, MotionEvent, PointerGrab, PointerInnerHandle},
        touch::{
            DownEvent, GrabStartData as TouchGrabStartData, MotionEvent as TouchMotionEvent,
            OrientationEvent, ShapeEvent, TouchGrab, TouchInnerHandle, UpEvent,
        },
    },
    output::Output,
    utils::{Logical, Point, Rectangle},
};

use crate::state::{
    ClusterMember, AsciiWm, StageWindow, edge_pan_velocity, output_logical_size, output_state,
};
use asciiwm::canvas::{CanvasLoc, CanvasPos, ScreenPos, canvas_to_screen, screen_to_canvas};
use asciiwm::layout::snap::SnapState;

fn to_cluster_members(
    members: Vec<(StageWindow, Point<f64, Logical>)>,
) -> Vec<(ClusterMember, Point<f64, Logical>)> {
    members
        .into_iter()
        .map(|(w, offset)| (ClusterMember::from_element(&w), offset))
        .collect()
}

#[derive(Clone, Copy)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

pub struct MoveGrab {
    start_data: GrabStartData<AsciiWm>,
    touch_start: Option<TouchGrabStartData<AsciiWm>>,
    touch_slots: usize,
    start_canvas: Point<f64, Logical>,
    target: ClusterMember,
    initial_window_location: CanvasLoc,
    snap: SnapState,
    output: Output,
    inhibited_edge: Option<Edge>,
    cluster_members: Vec<(ClusterMember, Point<f64, Logical>)>,
    last_mapped_loc: Option<CanvasLoc>,
    pinned_grab_offset: Option<Point<f64, Logical>>,
}

impl MoveGrab {
    pub fn new(
        start_data: GrabStartData<AsciiWm>,
        target: impl Into<ClusterMember>,
        initial_window_location: CanvasLoc,
        output: Output,
        cluster_members: Vec<(StageWindow, Point<f64, Logical>)>,
    ) -> Self {
        Self {
            start_canvas: start_data.location,
            start_data,
            touch_start: None,
            touch_slots: 0,
            target: target.into(),
            initial_window_location,
            snap: SnapState::default(),
            output,
            inhibited_edge: None,
            cluster_members: to_cluster_members(cluster_members),
            last_mapped_loc: None,
            pinned_grab_offset: None,
        }
    }

    pub fn on_touch(self, touch_start: TouchGrabStartData<AsciiWm>, slots: usize) -> Self {
        Self {
            touch_start: Some(touch_start),
            touch_slots: slots,
            ..self
        }
    }

    pub fn new_pinned(
        start_data: GrabStartData<AsciiWm>,
        target: impl Into<ClusterMember>,
        output: Output,
        grab_offset: Point<f64, Logical>,
    ) -> Self {
        Self {
            pinned_grab_offset: Some(grab_offset),
            ..Self::new(start_data, target, CanvasLoc::default(), output, Vec::new())
        }
    }

    pub fn edge_pans(&self) -> bool {
        self.pinned_grab_offset.is_none()
    }

    fn entry_edge(old_output: &Output, new_output: &Output) -> Edge {
        let old_os = output_state(old_output);
        let old_lp = old_os.layout_position;
        drop(old_os);
        let old_size = output_logical_size(old_output);
        let old_cx = old_lp.x as f64 + old_size.w as f64 / 2.0;
        let old_cy = old_lp.y as f64 + old_size.h as f64 / 2.0;

        let new_os = output_state(new_output);
        let new_lp = new_os.layout_position;
        drop(new_os);
        let new_size = output_logical_size(new_output);
        let new_cx = new_lp.x as f64 + new_size.w as f64 / 2.0;
        let new_cy = new_lp.y as f64 + new_size.h as f64 / 2.0;

        let dx = old_cx - new_cx;
        let dy = old_cy - new_cy;

        if dx.abs() >= dy.abs() {
            if dx > 0.0 { Edge::Right } else { Edge::Left }
        } else if dy > 0.0 {
            Edge::Bottom
        } else {
            Edge::Top
        }
    }

    fn should_clear_inhibition(
        edge: Edge,
        screen_pos: Point<f64, Logical>,
        output_w: f64,
        output_h: f64,
        edge_zone: f64,
    ) -> bool {
        match edge {
            Edge::Left => screen_pos.x >= edge_zone,
            Edge::Right => (output_w - screen_pos.x) >= edge_zone,
            Edge::Top => screen_pos.y >= edge_zone,
            Edge::Bottom => (output_h - screen_pos.y) >= edge_zone,
        }
    }

    fn suppress_inhibited_edge(
        edge: Edge,
        velocity: Option<Point<f64, Logical>>,
    ) -> Option<Point<f64, Logical>> {
        let mut v = velocity?;
        match edge {
            Edge::Left => {
                if v.x < 0.0 {
                    v.x = 0.0;
                }
            }
            Edge::Right => {
                if v.x > 0.0 {
                    v.x = 0.0;
                }
            }
            Edge::Top => {
                if v.y < 0.0 {
                    v.y = 0.0;
                }
            }
            Edge::Bottom => {
                if v.y > 0.0 {
                    v.y = 0.0;
                }
            }
        }
        if v.x == 0.0 && v.y == 0.0 {
            None
        } else {
            Some(v)
        }
    }
}

impl PointerGrab<AsciiWm> for MoveGrab {
    fn motion(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        _focus: Option<(<AsciiWm as SeatHandler>::PointerFocus, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        if let Some(o) = data.focused_output.clone()
            && data.is_output_fullscreen(&o)
        {
            data.clear_edge_pan(&self.output);
            handle.motion(data, None, event);
            return;
        }

        let Some(element) = self.target.resolve(&data.stage) else {
            data.clear_edge_pan(&self.output);
            handle.motion(data, None, event);
            return;
        };

        if let Some(grab_offset) = self.pinned_grab_offset {
            let output = data
                .focused_output
                .clone()
                .unwrap_or_else(|| self.output.clone());
            self.apply_pinned_move(data, &element, event.location, grab_offset, output);
            handle.motion(data, None, event);
            return;
        }

        if data
            .focused_output
            .as_ref()
            .is_some_and(|fo| *fo != self.output)
        {
            let new_output = data.focused_output.clone().unwrap();

            let canvas_offset = self.initial_window_location.to_f64() - self.start_canvas;

            let entry_edge = Self::entry_edge(&self.output, &new_output);

            data.clear_edge_pan(&self.output);

            self.start_canvas = event.location;
            self.initial_window_location = CanvasLoc::truncated(event.location + canvas_offset);
            self.output = new_output;
            self.snap = SnapState::default();
            self.inhibited_edge = Some(entry_edge);

            let members = self.resolved_members(data);
            let mapped = data.fenced_drag(&element, &members, self.initial_window_location);
            for (member, offset) in members {
                let member_pos = mapped.moved_by(offset);
                crate::grabs::drag_map_window(data, member, member_pos);
            }
            crate::grabs::drag_map_window(data, element.clone(), mapped);

            data.render.blur_geometry_generation += 1;
            self.last_mapped_loc = Some(mapped);

            handle.motion(data, None, event);
            return;
        }

        let edge_panning = self.update_edge_pan(data, event.location);
        self.apply_move(data, &element, event.location, edge_panning);
        handle.motion(data, None, event);
    }

    fn button(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if handle.current_pressed().is_empty() {
            data.clear_edge_pan(&self.output);
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn unset(&mut self, data: &mut AsciiWm) {
        data.clear_edge_pan(&self.output);
        self.finish(data);
        data.cursor.grab_cursor = false;
    }

    crate::grabs::forward_pointer_grab_methods!();
}

impl MoveGrab {
    fn finish(&self, data: &mut AsciiWm) {
        if let Some(element) = self.target.resolve(&data.stage) {
            data.cache_moved_snap_rect(&element);
        }
        for (member, _) in self.resolved_members(data) {
            data.cache_moved_snap_rect(&member);
        }
        data.disarm_interactive_move(&self.target);
        data.session_store_mark_dirty();
    }

    fn apply_pinned_move(
        &mut self,
        data: &mut AsciiWm,
        element: &StageWindow,
        location: Point<f64, Logical>,
        grab_offset: Point<f64, Logical>,
        output: Output,
    ) {
        let (camera, zoom) = {
            let os = output_state(&output);
            (os.camera, os.zoom)
        };
        let cursor_screen = canvas_to_screen(CanvasPos(location), camera, zoom).0;
        let new_screen = cursor_screen + grab_offset;
        let new_screen_pos =
            Point::from((new_screen.x.round() as i32, new_screen.y.round() as i32));
        self.output = output.clone();
        if data
            .stage
            .pin_of(element)
            .is_none_or(|site| site.screen_pos != new_screen_pos)
        {
            data.end_element_animation(element);
        }
        if data.stage.is_pinned(element) {
            data.stage.set_pin(
                element,
                asciiwm::stage::PinnedSite {
                    output: output.name(),
                    screen_pos: new_screen_pos,
                },
            );
        }
        let canvas = CanvasLoc::rounded(
            screen_to_canvas(ScreenPos(new_screen_pos.to_f64()), camera, zoom).0,
        );
        data.map_window(element.clone(), canvas, false);
        if self.last_mapped_loc != Some(canvas) {
            data.render.blur_geometry_generation += 1;
            self.last_mapped_loc = Some(canvas);
        }
    }

    fn resolved_members(&self, data: &AsciiWm) -> Vec<(StageWindow, Point<f64, Logical>)> {
        self.cluster_members
            .iter()
            .filter_map(|(m, off)| m.resolve(&data.stage).map(|sw| (sw, *off)))
            .collect()
    }

    fn apply_move(
        &mut self,
        data: &mut AsciiWm,
        element: &StageWindow,
        location: Point<f64, Logical>,
        edge_panning: bool,
    ) {
        let delta = location - self.start_canvas;
        let natural = self.initial_window_location.to_f64() + delta;

        let members = self.resolved_members(data);
        let snapped = if edge_panning {
            self.snap = SnapState::default();
            natural
        } else if data.config.snap_enabled {
            #[allow(clippy::mutable_key_type)]
            let excludes: HashSet<StageWindow> = members.iter().map(|(w, _)| w.clone()).collect();
            let zoom = output_state(&self.output).zoom;
            data.snap_move_location(element, zoom, natural, &mut self.snap, &excludes)
        } else {
            natural
        };

        let new_loc = data.fenced_drag(element, &members, CanvasLoc::truncated(snapped));

        for (member, offset) in members {
            let member_pos = new_loc.moved_by(offset);
            crate::grabs::drag_map_window(data, member, member_pos);
        }
        crate::grabs::drag_map_window(data, element.clone(), new_loc);

        if self.last_mapped_loc != Some(new_loc) {
            data.render.blur_geometry_generation += 1;
            self.last_mapped_loc = Some(new_loc);
        }
    }

    fn update_edge_pan(&mut self, data: &mut AsciiWm, location: Point<f64, Logical>) -> bool {
        let (camera, zoom) = {
            let os = output_state(&self.output);
            (os.camera, os.zoom)
        };
        let screen_pos = canvas_to_screen(CanvasPos(location), camera, zoom).0;
        let size = output_logical_size(&self.output);

        let cfg = &data.config;
        let velocity = edge_pan_velocity(
            screen_pos,
            Rectangle::from_size(size.to_f64()),
            cfg.edge_zone,
            cfg.edge_pan_min,
            cfg.edge_pan_max,
        );

        let effective_velocity = if let Some(edge) = self.inhibited_edge {
            if Self::should_clear_inhibition(
                edge,
                screen_pos,
                size.w as f64,
                size.h as f64,
                cfg.edge_zone,
            ) {
                self.inhibited_edge = None;
                velocity
            } else {
                Self::suppress_inhibited_edge(edge, velocity)
            }
        } else {
            velocity
        };

        data.update_edge_pan_request(&self.output, effective_velocity, screen_pos);
        effective_velocity.is_some_and(|v| v.x != 0.0 || v.y != 0.0)
    }
}

impl TouchGrab<AsciiWm> for MoveGrab {
    fn down(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        _focus: Option<(<AsciiWm as SeatHandler>::TouchFocus, Point<f64, Logical>)>,
        event: &DownEvent,
    ) {
        self.touch_slots += 1;
        handle.down(data, None, event);
    }

    fn up(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        event: &UpEvent,
    ) {
        handle.up(data, event);
        self.touch_slots = self.touch_slots.saturating_sub(1);
        if event.slot == self.touch_start.as_ref().expect("touch move grab").slot {
            data.clear_edge_pan(&self.output);
            data.touch_state.edge_pan = None;
        }
        if self.touch_slots == 0 {
            handle.unset_grab(self, data);
        }
    }

    fn motion(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        _focus: Option<(<AsciiWm as SeatHandler>::TouchFocus, Point<f64, Logical>)>,
        event: &TouchMotionEvent,
    ) {
        if event.slot != self.touch_start.as_ref().expect("touch move grab").slot {
            handle.motion(data, None, event);
            return;
        }
        let Some(element) = self.target.resolve(&data.stage) else {
            data.clear_edge_pan(&self.output);
            data.touch_state.edge_pan = None;
            handle.motion(data, None, event);
            return;
        };
        if let Some(grab_offset) = self.pinned_grab_offset {
            let output = self.output.clone();
            self.apply_pinned_move(data, &element, event.location, grab_offset, output);
            handle.motion(data, None, event);
            return;
        }
        let edge_panning = self.update_edge_pan(data, event.location);
        self.apply_move(data, &element, event.location, edge_panning);
        handle.motion(data, None, event);
        let (camera, zoom) = {
            let os = output_state(&self.output);
            (os.camera, os.zoom)
        };
        let screen = canvas_to_screen(CanvasPos(event.location), camera, zoom).0;
        data.touch_state.edge_pan =
            output_state(&self.output)
                .edge_pan_velocity
                .is_some()
                .then(|| crate::input::touch::TouchEdgePan {
                    slot: event.slot,
                    screen_pos: screen,
                    output: self.output.clone(),
                });
    }

    fn frame(&mut self, data: &mut AsciiWm, handle: &mut TouchInnerHandle<'_, AsciiWm>) {
        handle.frame(data);
    }

    fn cancel(&mut self, data: &mut AsciiWm, handle: &mut TouchInnerHandle<'_, AsciiWm>) {
        data.clear_edge_pan(&self.output);
        handle.cancel(data);
        handle.unset_grab(self, data);
    }

    fn shape(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        event: &ShapeEvent,
    ) {
        handle.shape(data, event);
    }

    fn orientation(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut TouchInnerHandle<'_, AsciiWm>,
        event: &OrientationEvent,
    ) {
        handle.orientation(data, event);
    }

    fn start_data(&self) -> &TouchGrabStartData<AsciiWm> {
        self.touch_start.as_ref().expect("touch move grab")
    }

    fn unset(&mut self, data: &mut AsciiWm) {
        data.clear_edge_pan(&self.output);
        data.touch_state.edge_pan = None;
        self.finish(data);
    }
}
