use std::cell::RefCell;

use smithay::{
    desktop::Window,
    input::{
        SeatHandler,
        pointer::{ButtonEvent, GrabStartData, MotionEvent, PointerGrab, PointerInnerHandle},
        touch::{
            DownEvent, GrabStartData as TouchGrabStartData, MotionEvent as TouchMotionEvent,
            OrientationEvent, ShapeEvent, TouchGrab, TouchInnerHandle, UpEvent,
        },
    },
    output::Output,
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel,
    utils::{Logical, Point, Size},
    wayland::{compositor::with_states, seat::WaylandFocus, shell::xdg::SurfaceCachedState},
};

use smithay::input::pointer::CursorImageStatus;

use crate::state::{ClusterMember, ClusterResizeSnapshot, AsciiWm, StageWindow, output_state};
use asciiwm::canvas::{self, CanvasLoc, CanvasPos, Chrome, canvas_to_screen};
use asciiwm::layout::snap::{SnapState, snap_resize_edges};

pub const MIN_SUSPENDED_SIZE: i32 = 120;

#[derive(Clone, Copy, Debug, Default)]
pub struct SizeConstraints {
    pub min: Size<i32, Logical>,
    pub max: Size<i32, Logical>,
}

impl SizeConstraints {
    pub fn for_window(window: &Window) -> Self {
        let Some(toplevel) = window.toplevel() else {
            return Self::default();
        };
        let cached = with_states(toplevel.wl_surface(), |states| {
            *states.cached_state.get::<SurfaceCachedState>().current()
        });
        Self {
            min: cached.min_size,
            max: cached.max_size,
        }
    }

    pub fn for_suspended(chrome: Chrome) -> Self {
        let cap = crate::decorations::MAX_BUFFER_EXTENT;
        Self {
            min: chrome.content_size(Size::from((MIN_SUSPENDED_SIZE, MIN_SUSPENDED_SIZE))),
            max: chrome.content_size(Size::from((cap, cap))),
        }
    }

    pub fn clamp(&self, w: i32, h: i32) -> (i32, i32) {
        let mut cw = w.max(1);
        let mut ch = h.max(1);
        if self.min.w > 0 {
            cw = cw.max(self.min.w);
        }
        if self.min.h > 0 {
            ch = ch.max(self.min.h);
        }
        if self.max.w > 0 {
            cw = cw.min(self.max.w);
        }
        if self.max.h > 0 {
            ch = ch.min(self.max.h);
        }
        (cw, ch)
    }
}

pub fn constrain_to_ratio(
    target: Size<i32, Logical>,
    initial: Size<i32, Logical>,
    ratio: f64,
    edges: xdg_toplevel::ResizeEdge,
) -> Size<i32, Logical> {
    let horizontal = has_left(edges) || has_right(edges);
    let vertical = has_top(edges) || has_bottom(edges);
    let width_drives = match (horizontal, vertical) {
        (true, false) => true,
        (false, true) => false,
        _ => {
            let dw = (target.w - initial.w).abs() as i64;
            let dh = (target.h - initial.h).abs() as i64;
            dw * initial.h as i64 >= dh * initial.w as i64
        }
    };
    if width_drives {
        let h = (target.w as f64 / ratio).round() as i32;
        Size::from((target.w, h.max(1)))
    } else {
        let w = (target.h as f64 * ratio).round() as i32;
        Size::from((w.max(1), target.h))
    }
}

pub fn locked_ratio_for(window: &Window, initial_window_size: Size<i32, Logical>) -> Option<f64> {
    let surface = window.wl_surface()?;
    if initial_window_size.w > 0
        && initial_window_size.h > 0
        && asciiwm::config::applied_rule(&surface).is_some_and(|r| r.preserve_aspect_ratio)
    {
        Some(initial_window_size.w as f64 / initial_window_size.h as f64)
    } else {
        None
    }
}

#[derive(Default, Clone, Copy)]
pub enum ResizeState {
    #[default]
    Idle,
    Resizing {
        edges: xdg_toplevel::ResizeEdge,
        initial_screen_pos: Option<Point<i32, Logical>>,
        last_committed_size: Size<i32, Logical>,
    },
    WaitingForLastCommit {
        edges: xdg_toplevel::ResizeEdge,
        initial_screen_pos: Option<Point<i32, Logical>>,
        last_committed_size: Size<i32, Logical>,
    },
}

pub struct ResizeGrab {
    start_data: GrabStartData<AsciiWm>,
    target: ClusterMember,
    edges: xdg_toplevel::ResizeEdge,
    initial_window_location: CanvasLoc,
    initial_window_size: Size<i32, Logical>,
    last_window_size: Size<i32, Logical>,
    output: Output,
    start_screen: Point<f64, Logical>,
    start_zoom: f64,
    last_clamped_location: Point<f64, Logical>,
    snap: SnapState,
    constraints: SizeConstraints,
    cluster_resize: ClusterResizeSnapshot,
    pinned_initial_screen_pos: Option<Point<i32, Logical>>,
    touch_start: Option<TouchGrabStartData<AsciiWm>>,
    touch_slots: usize,
    locked_ratio: Option<f64>,
}

fn resize_screen_anchor(
    output: &Output,
    location: Point<f64, Logical>,
) -> (Point<f64, Logical>, f64) {
    let (camera, zoom) = {
        let os = output_state(output);
        (os.camera, os.zoom)
    };
    (canvas_to_screen(CanvasPos(location), camera, zoom).0, zoom)
}

pub fn has_top(edges: xdg_toplevel::ResizeEdge) -> bool {
    edges as u32 & 1 != 0
}
pub fn has_bottom(edges: xdg_toplevel::ResizeEdge) -> bool {
    edges as u32 & 2 != 0
}
pub fn has_left(edges: xdg_toplevel::ResizeEdge) -> bool {
    edges as u32 & 4 != 0
}
pub fn has_right(edges: xdg_toplevel::ResizeEdge) -> bool {
    edges as u32 & 8 != 0
}

impl PointerGrab<AsciiWm> for ResizeGrab {
    fn motion(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        _focus: Option<(<AsciiWm as SeatHandler>::PointerFocus, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        let Some(element) = self.target.resolve(&data.stage) else {
            handle.motion(data, None, event);
            return;
        };

        if data
            .focused_output
            .as_ref()
            .is_some_and(|fo| *fo != self.output)
        {
            data.focused_output = Some(self.output.clone());
            let clamped_event = MotionEvent {
                location: self.last_clamped_location,
                serial: event.serial,
                time: event.time,
            };
            handle.motion(data, None, &clamped_event);
            return;
        }

        if self.pinned_initial_screen_pos.is_some() {
            if let StageWindow::Client(window) = &element {
                let (clamped, resized) = self.apply_pinned_resize(window, event.location);
                if resized {
                    data.end_element_animation(&element);
                }
                let clamped_event = MotionEvent {
                    location: clamped,
                    serial: event.serial,
                    time: event.time,
                };
                handle.motion(data, None, &clamped_event);
            } else {
                handle.motion(data, None, event);
            }
            return;
        }

        let (camera, zoom) = {
            let os = crate::state::output_state(&self.output);
            (os.camera, os.zoom)
        };
        let output_size = crate::state::output_logical_size(&self.output);
        let screen = canvas_to_screen(CanvasPos(event.location), camera, zoom).0;
        let clamped_screen: Point<f64, Logical> = (
            screen.x.clamp(0.0, output_size.w as f64 - 1.0),
            screen.y.clamp(0.0, output_size.h as f64 - 1.0),
        )
            .into();
        let clamped = canvas::screen_to_canvas(canvas::ScreenPos(clamped_screen), camera, zoom).0;
        self.last_clamped_location = clamped;

        self.apply_resize(data, &element, clamped);

        let clamped_event = MotionEvent {
            location: clamped,
            serial: event.serial,
            time: event.time,
        };
        handle.motion(data, None, &clamped_event);
    }

    fn button(
        &mut self,
        data: &mut AsciiWm,
        handle: &mut PointerInnerHandle<'_, AsciiWm>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if handle.current_pressed().is_empty() {
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn unset(&mut self, data: &mut AsciiWm) {
        match &self.target {
            ClusterMember::Client(_) => {
                self.finalize(data);
                data.flush_deferred_views();
                data.session_store_mark_dirty();
            }
            ClusterMember::Suspended(id) => {
                data.disarm_interactive_move(id);
                data.session_store_mark_dirty();
            }
        }
        for member in &self.cluster_resize.members {
            if let Some(element) = member.window.resolve(&data.stage) {
                data.refresh_stable_snap_rect(&element);
            }
        }
        data.cursor.grab_cursor = false;
        data.cursor.cursor_status = CursorImageStatus::default_named();
    }

    crate::grabs::forward_pointer_grab_methods!();
}

impl ResizeGrab {
    fn finalize(&self, data: &mut AsciiWm) {
        let ClusterMember::Client(window) = &self.target else {
            return;
        };
        if self.last_window_size != self.initial_window_size && !data.placement_owns_size(window) {
            data.stage.set_restore_size(window, self.last_window_size);
        }
        if let Some(toplevel) = window.toplevel() {
            toplevel.with_pending_state(|state| {
                state.states.unset(xdg_toplevel::State::Resizing);
            });
            toplevel.send_pending_configure();
        }

        if let Some(surface) = window.wl_surface().map(|s| s.into_owned()) {
            with_states(&surface, |states| {
                let cell = states
                    .data_map
                    .get_or_insert(|| RefCell::new(ResizeState::Idle));
                let last_committed_size = match *cell.borrow() {
                    ResizeState::Resizing {
                        last_committed_size,
                        ..
                    }
                    | ResizeState::WaitingForLastCommit {
                        last_committed_size,
                        ..
                    } => last_committed_size,
                    ResizeState::Idle => self.initial_window_size,
                };
                cell.replace(ResizeState::WaitingForLastCommit {
                    edges: self.edges,
                    initial_screen_pos: self.pinned_initial_screen_pos,
                    last_committed_size,
                });
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        start_data: GrabStartData<AsciiWm>,
        target: impl Into<ClusterMember>,
        edges: xdg_toplevel::ResizeEdge,
        initial_window_location: CanvasLoc,
        initial_window_size: Size<i32, Logical>,
        output: Output,
        constraints: SizeConstraints,
        cluster_resize: ClusterResizeSnapshot,
        pinned_initial_screen_pos: Option<Point<i32, Logical>>,
        locked_ratio: Option<f64>,
    ) -> Self {
        let (start_screen, start_zoom) = resize_screen_anchor(&output, start_data.location);
        Self {
            last_clamped_location: start_data.location,
            start_data,
            target: target.into(),
            edges,
            initial_window_location,
            initial_window_size,
            last_window_size: initial_window_size,
            output,
            start_screen,
            start_zoom,
            snap: SnapState::default(),
            constraints,
            cluster_resize,
            pinned_initial_screen_pos,
            touch_start: None,
            touch_slots: 0,
            locked_ratio,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_touch(
        touch_start: TouchGrabStartData<AsciiWm>,
        target: impl Into<ClusterMember>,
        edges: xdg_toplevel::ResizeEdge,
        initial_window_location: CanvasLoc,
        initial_window_size: Size<i32, Logical>,
        output: Output,
        constraints: SizeConstraints,
        slots: usize,
        cluster_resize: ClusterResizeSnapshot,
        pinned_initial_screen_pos: Option<Point<i32, Logical>>,
        locked_ratio: Option<f64>,
    ) -> Self {
        let start_data = GrabStartData {
            focus: None,
            button: 0,
            location: touch_start.location,
        };
        Self {
            touch_start: Some(touch_start),
            touch_slots: slots,
            ..Self::new(
                start_data,
                target,
                edges,
                initial_window_location,
                initial_window_size,
                output,
                constraints,
                cluster_resize,
                pinned_initial_screen_pos,
                locked_ratio,
            )
        }
    }

    fn apply_pinned_resize(
        &mut self,
        window: &Window,
        location: Point<f64, Logical>,
    ) -> (Point<f64, Logical>, bool) {
        let (camera, zoom) = {
            let os = crate::state::output_state(&self.output);
            (os.camera, os.zoom)
        };
        let output_size = crate::state::output_logical_size(&self.output);
        let screen = canvas_to_screen(CanvasPos(location), camera, zoom).0;
        let clamped_screen: Point<f64, Logical> = (
            screen.x.clamp(0.0, output_size.w as f64 - 1.0),
            screen.y.clamp(0.0, output_size.h as f64 - 1.0),
        )
            .into();
        self.last_clamped_location =
            canvas::screen_to_canvas(canvas::ScreenPos(clamped_screen), camera, zoom).0;

        let delta = clamped_screen - self.start_screen;

        let mut new_w = self.initial_window_size.w;
        let mut new_h = self.initial_window_size.h;
        if has_left(self.edges) {
            new_w -= delta.x as i32;
        } else if has_right(self.edges) {
            new_w += delta.x as i32;
        }
        if has_top(self.edges) {
            new_h -= delta.y as i32;
        } else if has_bottom(self.edges) {
            new_h += delta.y as i32;
        }
        (new_w, new_h) = self.bend_to_locked_ratio(new_w, new_h);
        let (new_w, new_h) = self.constraints.clamp(new_w, new_h);
        let new_size = Size::from((new_w, new_h));
        let resized = new_size != self.last_window_size;
        if resized {
            self.last_window_size = new_size;
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|state| {
                    state.size = Some(new_size);
                    state.states.set(xdg_toplevel::State::Resizing);
                });
                toplevel.send_pending_configure();
            }
        }
        (self.last_clamped_location, resized)
    }

    fn bend_to_locked_ratio(&self, w: i32, h: i32) -> (i32, i32) {
        let Some(ratio) = self.locked_ratio else {
            return (w, h);
        };
        let s = constrain_to_ratio(
            Size::from((w, h)),
            self.initial_window_size,
            ratio,
            self.edges,
        );
        (s.w, s.h)
    }

    fn fence_edges(&self, data: &AsciiWm, element: &StageWindow, w: i32, h: i32) -> (i32, i32) {
        let Some(rect) = data.fence_bounds() else {
            return (w, h);
        };
        let Chrome { bar, border } = data.element_chrome(element);
        let (bar, border) = (f64::from(bar), f64::from(border));
        let loc = self.initial_window_location;
        let initial = self.initial_window_size.to_f64();
        let last = self.last_window_size.to_f64();
        let (w, h) = (f64::from(w), f64::from(h));
        let fenced_w = if has_left(self.edges) {
            let right_anchor = loc.x() + initial.w - border;
            right_anchor
                - canvas::inward(
                    rect.left,
                    rect.right,
                    right_anchor - last.w,
                    right_anchor - w,
                )
        } else {
            let left_anchor = loc.x() + border;
            canvas::inward(rect.left, rect.right, left_anchor + last.w, left_anchor + w)
                - left_anchor
        };
        let fenced_h = if has_top(self.edges) {
            let bottom_anchor = loc.y() + initial.h - bar - border;
            bottom_anchor
                - canvas::inward(
                    rect.top,
                    rect.bottom,
                    bottom_anchor - last.h,
                    bottom_anchor - h,
                )
        } else {
            let top_anchor = loc.y() + border;
            canvas::inward(rect.top, rect.bottom, top_anchor + last.h, top_anchor + h) - top_anchor
        };
        let (mut fw, mut fh) = (fenced_w as i32, fenced_h as i32);
        if (fenced_w, fenced_h) == (w, h) {
            return (fw, fh);
        }
        if let Some(ratio) = self.locked_ratio {
            if f64::from(fw) > f64::from(fh) * ratio {
                fw = (f64::from(fh) * ratio).round() as i32;
            } else {
                fh = (f64::from(fw) / ratio).round() as i32;
            }
        }
        self.constraints.clamp(fw, fh)
    }

    fn fence_cascade(&self, data: &AsciiWm, w: i32, h: i32) -> (i32, i32) {
        if data.fence_bounds().is_none() || self.cluster_resize.members.is_empty() {
            return (w, h);
        }
        let (mut w, mut h) = (w, h);
        for _ in 0..4 {
            let over = self.cascade_overshoot(data, w, h);
            if over == Point::default() {
                return (w, h);
            }
            (w, h) = self
                .constraints
                .clamp(w - over.x.ceil() as i32, h - over.y.ceil() as i32);
        }
        let over = self.cascade_overshoot(data, w, h);
        let last = self.last_window_size;
        (
            if over.x > 0.0 { last.w } else { w },
            if over.y > 0.0 { last.h } else { h },
        )
    }

    fn cascade_overshoot(&self, data: &AsciiWm, w: i32, h: i32) -> Point<f64, Logical> {
        let mut over = Point::<f64, Logical>::default();
        let Some(rect) = data.fence_bounds() else {
            return over;
        };
        let (shifts, _) = self.cluster_resize.resolve_shifts(
            &data.stage,
            w - self.initial_window_size.w,
            h - self.initial_window_size.h,
            data.config.snap_gap,
        );
        for (i, (dx, dy)) in shifts {
            let m = &self.cluster_resize.members[i];
            let Some(pos) = m
                .window
                .resolve(&data.stage)
                .and_then(|e| data.stage.position_of(&e))
            else {
                continue;
            };
            let start = Point::from((m.initial_rect.x_low, m.initial_rect.y_low));
            let size = Size::from((
                m.initial_rect.x_high - m.initial_rect.x_low,
                m.initial_rect.y_high - m.initial_rect.y_low,
            ));
            let want = start + Point::from((f64::from(dx), f64::from(dy)));
            let past = want - rect.inward_frame(start + (pos - m.initial_pos), want, size);
            over.x = over.x.max(past.x.abs());
            over.y = over.y.max(past.y.abs());
        }
        over
    }

    fn apply_resize(
        &mut self,
        data: &mut AsciiWm,
        element: &StageWindow,
        location: Point<f64, Logical>,
    ) {
        let (camera, zoom) = {
            let os = output_state(&self.output);
            (os.camera, os.zoom)
        };
        let screen_delta =
            canvas_to_screen(CanvasPos(location), camera, zoom).0 - self.start_screen;
        let delta = Point::<f64, Logical>::from((
            screen_delta.x / self.start_zoom,
            screen_delta.y / self.start_zoom,
        ));

        let mut new_w = self.initial_window_size.w;
        let mut new_h = self.initial_window_size.h;

        if has_left(self.edges) {
            new_w -= delta.x as i32;
        } else if has_right(self.edges) {
            new_w += delta.x as i32;
        }
        if has_top(self.edges) {
            new_h -= delta.y as i32;
        } else if has_bottom(self.edges) {
            new_h += delta.y as i32;
        }

        (new_w, new_h) = self.bend_to_locked_ratio(new_w, new_h);

        let (nw, nh) = self.constraints.clamp(new_w, new_h);
        new_w = nw;
        new_h = nh;

        if data.config.snap_enabled && self.locked_ratio.is_none() {
            #[allow(clippy::mutable_key_type)]
            let excludes = self.cluster_resize.exclude_set(&data.stage);
            let (others, self_bar, self_bw) = data.snap_targets(element, &excludes);

            snap_resize_edges(
                &mut self.snap,
                self.edges as u32,
                (
                    self.initial_window_location.x(),
                    self.initial_window_location.y(),
                ),
                (self.initial_window_size.w, self.initial_window_size.h),
                self_bar,
                self_bw,
                &mut new_w,
                &mut new_h,
                &others,
                zoom,
                data.config.snap_gap,
                data.config.snap_distance,
                data.config.snap_break_force,
                data.config.snap_corners,
            );
        }

        (new_w, new_h) = self.fence_edges(data, element, new_w, new_h);
        if self.locked_ratio.is_none() {
            (new_w, new_h) = self.fence_cascade(data, new_w, new_h);
        }

        let moved_members = if self.locked_ratio.is_none() {
            self.cluster_resize.apply_member_shifts(
                &mut data.stage,
                &mut data.pending_recenter,
                element,
                self.initial_window_size,
                new_w,
                new_h,
                data.config.snap_gap,
            )
        } else {
            Vec::new()
        };
        let members_moved = !moved_members.is_empty();
        for member in moved_members {
            data.end_element_animation(&member);
        }
        data.raise_covered_front_windows();

        let new_size = Size::from((new_w, new_h));
        let size_progressed = new_size != self.last_window_size;
        if size_progressed {
            data.end_element_animation(element);
            self.last_window_size = new_size;
            match element {
                StageWindow::Client(window) => {
                    if let Some(toplevel) = window.toplevel() {
                        toplevel.with_pending_state(|state| {
                            state.size = Some(new_size);
                            state.states.set(xdg_toplevel::State::Resizing);
                        });
                        toplevel.send_pending_configure();
                    }
                }
                StageWindow::Suspended(s) => {
                    let mut shift = Point::<i32, Logical>::default();
                    if has_left(self.edges) {
                        shift.x = self.initial_window_size.w - new_w;
                    }
                    if has_top(self.edges) {
                        shift.y = self.initial_window_size.h - new_h;
                    }
                    s.size.set(new_size);
                    data.map_window(element.clone(), self.initial_window_location + shift, false);
                }
            }
        }

        if size_progressed || members_moved {
            data.render.blur_geometry_generation += 1;
        }
    }
}

impl TouchGrab<AsciiWm> for ResizeGrab {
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
        if event.slot != self.touch_start.as_ref().expect("touch resize grab").slot {
            handle.motion(data, None, event);
            return;
        }
        let Some(element) = self.target.resolve(&data.stage) else {
            handle.motion(data, None, event);
            return;
        };
        if self.pinned_initial_screen_pos.is_some() {
            if let StageWindow::Client(window) = &element {
                let (clamped, resized) = self.apply_pinned_resize(window, event.location);
                if resized {
                    data.end_element_animation(&element);
                }
                let clamped_event = TouchMotionEvent {
                    slot: event.slot,
                    location: clamped,
                    time: event.time,
                };
                handle.motion(data, None, &clamped_event);
            } else {
                handle.motion(data, None, event);
            }
            return;
        }
        self.apply_resize(data, &element, event.location);
        handle.motion(data, None, event);
    }

    fn frame(&mut self, data: &mut AsciiWm, handle: &mut TouchInnerHandle<'_, AsciiWm>) {
        handle.frame(data);
    }

    fn cancel(&mut self, data: &mut AsciiWm, handle: &mut TouchInnerHandle<'_, AsciiWm>) {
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
        self.touch_start.as_ref().expect("touch resize grab")
    }

    fn unset(&mut self, data: &mut AsciiWm) {
        match &self.target {
            ClusterMember::Client(_) => {
                self.finalize(data);
                data.session_store_mark_dirty();
            }
            ClusterMember::Suspended(id) => {
                data.disarm_interactive_move(id);
                data.session_store_mark_dirty();
            }
        }
        for member in &self.cluster_resize.members {
            if let Some(element) = member.window.resolve(&data.stage) {
                data.refresh_stable_snap_rect(&element);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constrained(target: (i32, i32), edges: xdg_toplevel::ResizeEdge) -> (i32, i32) {
        let s = constrain_to_ratio(Size::from(target), Size::from((200, 100)), 2.0, edges);
        (s.w, s.h)
    }

    #[test]
    fn horizontal_edge_drives_width() {
        assert_eq!(
            constrained((300, 100), xdg_toplevel::ResizeEdge::Right),
            (300, 150)
        );
        assert_eq!(
            constrained((80, 100), xdg_toplevel::ResizeEdge::Left),
            (80, 40)
        );
    }

    #[test]
    fn vertical_edge_drives_height() {
        assert_eq!(
            constrained((200, 300), xdg_toplevel::ResizeEdge::Bottom),
            (600, 300)
        );
        assert_eq!(
            constrained((200, 40), xdg_toplevel::ResizeEdge::Top),
            (80, 40)
        );
    }

    #[test]
    fn corner_drives_axis_with_larger_delta() {
        assert_eq!(
            constrained((260, 300), xdg_toplevel::ResizeEdge::BottomRight),
            (600, 300)
        );
        assert_eq!(
            constrained((400, 120), xdg_toplevel::ResizeEdge::BottomRight),
            (400, 200)
        );
    }

    #[test]
    fn corner_drag_stays_continuous_across_the_ratio_ray() {
        let below = constrained((300, 199), xdg_toplevel::ResizeEdge::BottomRight);
        let above = constrained((300, 201), xdg_toplevel::ResizeEdge::BottomRight);
        assert_eq!(below, (398, 199));
        assert_eq!(above, (402, 201));
        assert!((above.0 - below.0).abs() <= 8);
    }
}
