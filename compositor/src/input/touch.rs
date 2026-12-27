use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use crate::decorations::DecorationHit;
use crate::grabs::{MoveGrab, ResizeGrab, TouchGestureGrab, edge_from_origin};
use crate::input::{DecoTarget, PinnedChrome};
use crate::state::{
    AsciiWm, FocusTarget, NavZoom, PointerOver, StageWindow, SuspendedWindow, output_state,
};
use asciiwm::canvas::{ScreenPos, screen_to_canvas};
use asciiwm::window_ext::WindowExt;
use smithay::{
    backend::input::{Device, Event, InputBackend, InputTime, TouchEvent, TouchSlot},
    desktop::Window,
    input::{
        dnd::DnDGrab,
        pointer::GrabStartData,
        touch::{
            DownEvent, GrabStartData as TouchGrabStartData, MotionEvent, TouchHandle, UpEvent,
        },
    },
    output::Output,
    reexports::{
        calloop::{
            RegistrationToken,
            timer::{TimeoutAction, Timer},
        },
        input::Device as LibinputDevice,
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::protocol::{wl_data_source::WlDataSource, wl_surface::WlSurface},
    },
    utils::{IsAlive, Logical, Point, SERIAL_COUNTER, Serial},
    wayland::{compositor::get_parent, seat::WaylandFocus},
};

const HOLDBACK_MS: u64 = 40;

pub enum HeldTouchEvent {
    Down {
        slot: TouchSlot,
        focus: Option<(FocusTarget, Point<f64, Logical>)>,
        location: Point<f64, Logical>,
        serial: Serial,
        time: InputTime,
    },
    Motion {
        slot: TouchSlot,
        location: Point<f64, Logical>,
        time: InputTime,
    },
    Up {
        slot: TouchSlot,
        time: InputTime,
    },
}

#[derive(Default)]
pub struct HoldbackBuffer {
    pub(crate) events: Vec<HeldTouchEvent>,
    pub(crate) timer: Option<RegistrationToken>,
}

pub struct PendingClose {
    slot: TouchSlot,
    window: Window,
    last_canvas: Point<f64, Logical>,
    last_screen: Point<f64, Logical>,
    pinned_on: Option<String>,
}

#[derive(Clone)]
pub struct TouchEdgePan {
    pub slot: TouchSlot,
    pub screen_pos: Point<f64, Logical>,
    pub output: Output,
}

pub struct TouchState {
    pub last_three_finger_tap: Option<u32>,
    pub pending_close: Option<PendingClose>,
    pub pending_center_timer: Option<RegistrationToken>,
    pub edge_pan: Option<TouchEdgePan>,
    pub outputs: HashMap<String, Output>,
    pub holdback: Option<HoldbackBuffer>,
    pub replaying_holdback: bool,
    pub lock_slots: HashSet<TouchSlot>,
    pub frame_owed: bool,
    seat_slots: HashMap<(String, TouchSlot), TouchSlot>,
    fingers: HashMap<TouchSlot, Finger>,
}

struct Finger {
    output: Output,
    screen: Point<f64, Logical>,
    down_serial: Option<Serial>,
}

impl TouchState {
    pub fn new() -> Self {
        Self {
            last_three_finger_tap: None,
            pending_close: None,
            pending_center_timer: None,
            edge_pan: None,
            outputs: HashMap::new(),
            holdback: None,
            replaying_holdback: false,
            lock_slots: HashSet::new(),
            frame_owed: false,
            seat_slots: HashMap::new(),
            fingers: HashMap::new(),
        }
    }

    pub fn claim_seat_slot(&mut self, device: String, slot: TouchSlot) -> TouchSlot {
        let key = (device, slot);
        if let Some(&seat_slot) = self.seat_slots.get(&key) {
            return seat_slot;
        }
        let taken = |candidate: TouchSlot| self.seat_slots.values().any(|&s| s == candidate);
        let seat_slot = if !taken(slot) {
            slot
        } else {
            (0..)
                .map(|n| TouchSlot::from(Some(n)))
                .find(|&candidate| !taken(candidate))
                .expect("fewer live fingers than u32 slots")
        };
        self.seat_slots.insert(key, seat_slot);
        seat_slot
    }

    pub fn seat_slot(&self, device: String, slot: TouchSlot) -> Option<TouchSlot> {
        self.seat_slots.get(&(device, slot)).copied()
    }

    pub fn release_seat_slot(&mut self, device: String, slot: TouchSlot) -> Option<TouchSlot> {
        let seat_slot = self.seat_slots.remove(&(device, slot))?;
        self.fingers.remove(&seat_slot);
        Some(seat_slot)
    }

    pub fn land_finger(&mut self, slot: TouchSlot, output: &Output, screen: Point<f64, Logical>) {
        let finger = Finger {
            output: output.clone(),
            screen,
            down_serial: None,
        };
        self.fingers.insert(slot, finger);
    }

    pub fn move_finger(&mut self, slot: TouchSlot, output: &Output, screen: Point<f64, Logical>) {
        if let Some(finger) = self.fingers.get_mut(&slot) {
            finger.output = output.clone();
            finger.screen = screen;
        }
    }

    pub fn finger(&self, slot: TouchSlot) -> Option<(&Output, Point<f64, Logical>)> {
        self.fingers
            .get(&slot)
            .map(|finger| (&finger.output, finger.screen))
    }

    pub fn record_down_serial(&mut self, slot: TouchSlot, serial: Serial) {
        if let Some(finger) = self.fingers.get_mut(&slot) {
            finger.down_serial = Some(serial);
        }
    }

    pub fn forget_down_serials(&mut self) {
        for finger in self.fingers.values_mut() {
            finger.down_serial = None;
        }
    }

    pub fn down_serial(&self, slot: TouchSlot) -> Option<Serial> {
        self.fingers.get(&slot)?.down_serial
    }

    pub fn only_seat_slot(&self) -> Option<TouchSlot> {
        let mut live = self.seat_slots.values();
        match (live.next(), live.next()) {
            (Some(&slot), None) => Some(slot),
            _ => None,
        }
    }

    pub fn output_of_seat_slot(&self, slot: TouchSlot) -> Option<&Output> {
        let ((device, _), _) = self.seat_slots.iter().find(|(_, v)| **v == slot)?;
        self.outputs.get(device)
    }
}

impl AsciiWm {
    pub(crate) fn touch_output_for_device<I: InputBackend>(
        &self,
        device: &I::Device,
    ) -> Option<Output>
    where
        I::Device: 'static,
    {
        let libinput_device = as_libinput_device::<I>(device);

        if let Some(entry) = self.config.touch.device_mapping_for(&device.name()) {
            if let Some(name) = entry.map_to_output.as_deref()
                && let Some(o) = self.output_by_name(name)
            {
                return Some(o);
            }
        } else if let Some(name) = self.config.touch.map_to_output.as_deref()
            && let Some(o) = self.output_by_name(name)
        {
            return Some(o);
        }

        if let Some(name) = libinput_device.and_then(LibinputDevice::output_name)
            && let Some(o) = self.output_by_name(&name)
        {
            return Some(o);
        }

        let mut outputs = self.space.outputs();
        let first = outputs.next().cloned();
        if outputs.next().is_none() {
            return first;
        }

        if let Some((dev_w, dev_h)) = libinput_device.and_then(LibinputDevice::size)
            && let Some(o) = self.space.outputs().find(|o| {
                let size = o.physical_properties().size;
                physical_size_matches(size.w as f64, size.h as f64, dev_w, dev_h)
            })
        {
            return Some(o.clone());
        }

        if let Some(o) = self.space.outputs().find(|o| is_internal_output(&o.name())) {
            return Some(o.clone());
        }

        first
    }

    pub(crate) fn schedule_pending_center(&mut self, window: Window, delay: Duration) {
        self.cancel_pending_center();
        let timer = Timer::from_duration(delay);
        let token = self
            .loop_handle
            .insert_source(timer, move |_, _, data: &mut AsciiWm| {
                data.touch_state.pending_center_timer = None;
                if window.alive() && data.is_canvas_window(&window) {
                    data.navigate_to_window(&window, NavZoom::RestoreFillElseReset);
                }
                TimeoutAction::Drop
            })
            .ok();
        self.touch_state.pending_center_timer = token;
    }

    pub(crate) fn cancel_pending_center(&mut self) {
        if let Some(token) = self.touch_state.pending_center_timer.take() {
            self.loop_handle.remove(token);
        }
    }

    pub(crate) fn cancel_touch_sequence(&mut self) {
        self.discard_touch_holdback();
        self.cancel_unframed_touch();
        if let Some(touch) = self.seat.get_touch() {
            touch.unset_grab(self);
        }
        self.touch_state.pending_close = None;
    }

    pub(crate) fn frame_touch_if_owed(&mut self) {
        if std::mem::take(&mut self.touch_state.frame_owed)
            && let Some(touch) = self.seat.get_touch()
        {
            touch.frame(self);
        }
    }

    pub(crate) fn cancel_unframed_touch(&mut self) {
        if std::mem::take(&mut self.touch_state.frame_owed)
            && let Some(touch) = self.seat.get_touch()
        {
            touch.cancel(self);
        }
    }

    pub(crate) fn hold_touch_event(&mut self, ev: HeldTouchEvent) {
        let arm = matches!(ev, HeldTouchEvent::Down { .. });
        let buffer = self.touch_state.holdback.get_or_insert_default();
        buffer.events.push(ev);
        if arm {
            if let Some(token) = buffer.timer.take() {
                self.loop_handle.remove(token);
            }
            let timer = Timer::from_duration(Duration::from_millis(HOLDBACK_MS));
            buffer.timer = self
                .loop_handle
                .insert_source(timer, |_, _, data: &mut AsciiWm| {
                    data.flush_touch_holdback();
                    TimeoutAction::Drop
                })
                .ok();
            if buffer.timer.is_none() {
                self.flush_touch_holdback();
            }
        }
    }

    pub(crate) fn discard_touch_holdback(&mut self) {
        let Some(buffer) = self.touch_state.holdback.take() else {
            return;
        };
        if let Some(token) = buffer.timer {
            self.loop_handle.remove(token);
        }
        tracing::debug!("touch holdback: discarded {} events", buffer.events.len());
    }

    pub(crate) fn flush_touch_holdback(&mut self) {
        let Some(buffer) = self.touch_state.holdback.take() else {
            return;
        };
        if let Some(token) = buffer.timer {
            self.loop_handle.remove(token);
        }
        let Some(touch) = self.seat.get_touch() else {
            return;
        };
        tracing::debug!(
            "touch holdback: flushing {} events (deadline)",
            buffer.events.len()
        );
        self.touch_state.replaying_holdback = true;
        for ev in buffer.events {
            match ev {
                HeldTouchEvent::Down {
                    slot,
                    focus,
                    location,
                    serial,
                    time,
                } => touch.down(
                    self,
                    focus,
                    &DownEvent {
                        slot,
                        location,
                        serial,
                        time,
                    },
                ),
                HeldTouchEvent::Motion {
                    slot,
                    location,
                    time,
                } => touch.motion(
                    self,
                    None,
                    &MotionEvent {
                        slot,
                        location,
                        time,
                    },
                ),
                HeldTouchEvent::Up { slot, time } => touch.up(
                    self,
                    &UpEvent {
                        slot,
                        serial: SERIAL_COUNTER.next_serial(),
                        time,
                    },
                ),
            }
        }
        self.frame_touch_if_owed();
        self.touch_state.replaying_holdback = false;
    }

    pub(crate) fn build_touch_gesture_resize_grab(
        &mut self,
        origin: Point<f64, Logical>,
        touch_start: TouchGrabStartData<AsciiWm>,
        output: Output,
        slots: usize,
        snapped: bool,
    ) -> Option<ResizeGrab> {
        let element = self.draggable_element_under(origin)?;
        let loc = self.stage.position_of(&element)?;
        let edges = edge_from_origin(origin, loc.to_f64(), element.geometry().size);
        let grab =
            self.build_touch_resize_grab(&element, edges, touch_start, output, slots, snapped)?;
        let serial = SERIAL_COUNTER.next_serial();
        self.raise_and_focus_element(&element, serial);
        Some(grab)
    }

    pub(crate) fn build_touch_resize_grab(
        &mut self,
        element: &StageWindow,
        edges: xdg_toplevel::ResizeEdge,
        touch_start: TouchGrabStartData<AsciiWm>,
        output: Output,
        slots: usize,
        snapped: bool,
    ) -> Option<ResizeGrab> {
        let initial_window_location = self.stage.position_of(element)?;
        let initial_window_size = element.geometry().size;

        let (window, wl_surface) = match element {
            StageWindow::Client(w) => {
                let surface = w.wl_surface().map(|s| s.into_owned())?;
                (w.clone(), surface)
            }
            StageWindow::Suspended(s) => {
                let cluster_resize = if snapped {
                    self.cluster_snapshot_for_resize(element, edges)
                } else {
                    crate::state::ClusterResizeSnapshot::empty()
                };
                self.arm_interactive_move(&s.id);
                return Some(ResizeGrab::new_touch(
                    touch_start,
                    s.id,
                    edges,
                    initial_window_location,
                    initial_window_size,
                    output,
                    crate::grabs::SizeConstraints::for_suspended(self.suspended_chrome()),
                    slots,
                    cluster_resize,
                    None,
                    None,
                ));
            }
        };

        let pinned_site = self.stage.pin_of(&window).cloned();
        let pinned_initial_screen_pos = pinned_site.as_ref().map(|s| s.screen_pos);
        let output = pinned_site
            .as_ref()
            .and_then(|s| self.output_by_name(&s.output))
            .unwrap_or(output);

        self.begin_client_resize(
            &window,
            &wl_surface,
            edges,
            initial_window_size,
            pinned_initial_screen_pos,
        );

        let cluster_resize = if snapped && pinned_site.is_none() {
            self.cluster_snapshot_for_resize(element, edges)
        } else {
            crate::state::ClusterResizeSnapshot::empty()
        };
        let constraints = crate::grabs::SizeConstraints::for_window(&window);
        let locked_ratio = crate::grabs::locked_ratio_for(&window, initial_window_size);
        Some(ResizeGrab::new_touch(
            touch_start,
            window,
            edges,
            initial_window_location,
            initial_window_size,
            output,
            constraints,
            slots,
            cluster_resize,
            pinned_initial_screen_pos,
            locked_ratio,
        ))
    }

    pub fn on_touch_down<I: InputBackend>(&mut self, event: I::TouchDownEvent)
    where
        I::Device: 'static,
    {
        if !self.config.touch.enable {
            return;
        }
        let Some(output) = self.touch_output_for_device::<I>(&event.device()) else {
            return;
        };
        let Some(output_geo) = self.space.output_geometry(&output) else {
            return;
        };
        self.touch_state
            .outputs
            .insert(event.device().id(), output.clone());
        self.focused_output = Some(output.clone());
        self.cursor.hidden_by_touch = true;

        let screen_pos = super::event_screen_pos::<I, _>(&output, output_geo.size, &event);
        let (camera, zoom) = {
            let os = output_state(&output);
            (os.camera, os.zoom)
        };
        let canvas_pos = screen_to_canvas(ScreenPos(screen_pos), camera, zoom).0;
        let slot = self
            .touch_state
            .claim_seat_slot(event.device().id(), event.slot());
        self.touch_state.land_finger(slot, &output, screen_pos);
        let time = Event::time(&event);
        let serial = SERIAL_COUNTER.next_serial();

        if self.session_lock.is_locked() {
            let Some(ls) = self.lock_surfaces.get(&output) else {
                return;
            };
            let focus = FocusTarget(ls.wl_surface().clone());
            self.pointer_over = PointerOver::Canvas;
            self.touch_state.lock_slots.insert(slot);
            let touch = self.seat.get_touch().unwrap();
            touch.down(
                self,
                Some((focus, Point::from((0.0, 0.0)))),
                &DownEvent {
                    slot,
                    location: screen_pos,
                    serial,
                    time,
                },
            );
            self.frame_touch_if_owed();
            return;
        }

        let touch = self.seat.get_touch().unwrap();
        if touch.is_grabbed() {
            let under = self.pointer_focus_under(screen_pos, canvas_pos);
            self.seat.get_touch().unwrap().down(
                self,
                under,
                &DownEvent {
                    slot,
                    location: canvas_pos,
                    serial,
                    time,
                },
            );
            return;
        }

        self.cancel_pending_center();

        let under_layer = self
            .layer_above_windows_under(screen_pos, canvas_pos)
            .is_some();
        if !under_layer
            && self.pinned_owner_under(screen_pos).is_none()
            && let Some(window) = self.topmost_client_under(canvas_pos)
        {
            self.touch_young_window(&window);
        }
        match self.pinned_decoration_under(screen_pos) {
            _ if under_layer => {}
            PinnedChrome::Hit(window, DecorationHit::TitleBar) if !window.widget_is_immovable() => {
                self.start_touch_pinned_move(&window, slot, canvas_pos, serial);
                return;
            }
            PinnedChrome::Hit(window, DecorationHit::CloseButton) => {
                self.touch_state.pending_close = Some(PendingClose {
                    slot,
                    window,
                    last_canvas: canvas_pos,
                    last_screen: screen_pos,
                    pinned_on: Some(output.name()),
                });
                return;
            }
            PinnedChrome::Hit(window, DecorationHit::Border(_)) => {
                self.touch_focus_window(&window, serial);
                return;
            }
            PinnedChrome::Hit(..) | PinnedChrome::Covered => {}
            PinnedChrome::Miss => match self.decoration_under(canvas_pos) {
                Some((DecoTarget::Client(window), DecorationHit::TitleBar))
                    if !window.widget_is_immovable() =>
                {
                    self.start_touch_move(
                        &StageWindow::Client(window),
                        slot,
                        canvas_pos,
                        serial,
                        output,
                    );
                    return;
                }
                Some((DecoTarget::Client(window), DecorationHit::CloseButton)) => {
                    self.touch_state.pending_close = Some(PendingClose {
                        slot,
                        window,
                        last_canvas: canvas_pos,
                        last_screen: screen_pos,
                        pinned_on: None,
                    });
                    return;
                }
                Some((DecoTarget::Suspended(s), hit))
                    if self.pointer_focus_under(screen_pos, canvas_pos).is_none() =>
                {
                    self.touch_suspended_hit(&s, hit, slot, canvas_pos, serial, output);
                    return;
                }
                Some((DecoTarget::Client(window), DecorationHit::Border(_))) => {
                    self.touch_focus_window(&window, serial);
                    return;
                }
                _ => {}
            },
        }

        let under = self.pointer_focus_under(screen_pos, canvas_pos);
        let heading_zoom = self.landing_view_on(&output).1;
        if let Some((ref target, _)) = under {
            let mut root = target.0.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self.window_for_surface(&root) {
                self.touch_focus_window(&window, serial);
            } else {
                self.focus_layer_if_on_demand(Some(target.0.clone()), serial);
            }
        } else {
            self.cancel_animations();
        }

        let start_data = TouchGrabStartData {
            focus: under.clone(),
            slot,
            location: canvas_pos,
        };
        let device_mm = touch_device_size_mm::<I>(&event.device());
        let grab = TouchGestureGrab::new(start_data, output, device_mm, heading_zoom);
        let touch = self.seat.get_touch().unwrap();
        touch.set_grab(self, grab, serial);
        self.seat.get_touch().unwrap().down(
            self,
            under,
            &DownEvent {
                slot,
                location: canvas_pos,
                serial,
                time,
            },
        );
    }

    fn touch_focus_window(&mut self, window: &Window, serial: Serial) {
        if window.is_widget() {
            self.set_window_focus(
                window.wl_surface().map(|s| FocusTarget(s.into_owned())),
                serial,
            );
        } else {
            self.raise_and_focus(window, serial);
        }
    }

    pub(crate) fn begin_touch_move(
        &mut self,
        element: &StageWindow,
        touch_start: TouchGrabStartData<AsciiWm>,
        output: Option<Output>,
        slots: usize,
        cluster: bool,
    ) -> Option<MoveGrab> {
        let start = GrabStartData {
            focus: None,
            button: 0,
            location: touch_start.location,
        };
        let grab = self.begin_move(element, start, output, cluster)?;
        Some(grab.on_touch(touch_start, slots))
    }

    fn start_touch_pinned_move(
        &mut self,
        window: &Window,
        slot: TouchSlot,
        location: Point<f64, Logical>,
        serial: smithay::utils::Serial,
    ) {
        let start = TouchGrabStartData {
            focus: None,
            slot,
            location,
        };
        let element = StageWindow::Client(window.clone());
        let Some(grab) = self.begin_touch_move(&element, start, None, 1, false) else {
            return;
        };
        self.raise_and_focus(window, serial);
        self.seat.get_touch().unwrap().set_grab(self, grab, serial);
    }

    pub(crate) fn build_touch_move_grab(
        &mut self,
        at: Point<f64, Logical>,
        touch_start: TouchGrabStartData<AsciiWm>,
        output: Output,
        slots: usize,
        cluster: bool,
    ) -> Option<MoveGrab> {
        let element = self.draggable_element_under(at)?;
        self.build_touch_move_grab_for(&element, touch_start, Some(output), slots, cluster)
    }

    pub(crate) fn build_touch_move_grab_for(
        &mut self,
        element: &StageWindow,
        touch_start: TouchGrabStartData<AsciiWm>,
        output: Option<Output>,
        slots: usize,
        cluster: bool,
    ) -> Option<MoveGrab> {
        let grab = self.begin_touch_move(element, touch_start, output, slots, cluster)?;
        self.raise_and_focus_element(element, SERIAL_COUNTER.next_serial());
        Some(grab)
    }

    fn start_touch_move(
        &mut self,
        element: &StageWindow,
        slot: TouchSlot,
        location: Point<f64, Logical>,
        serial: smithay::utils::Serial,
        output: Output,
    ) {
        let start = TouchGrabStartData {
            focus: None,
            slot,
            location,
        };
        let Some(grab) = self.build_touch_move_grab_for(element, start, Some(output), 1, false)
        else {
            return;
        };
        self.seat.get_touch().unwrap().set_grab(self, grab, serial);
    }

    pub(crate) fn touch_suspended_hit(
        &mut self,
        s: &Rc<SuspendedWindow>,
        hit: DecorationHit,
        slot: TouchSlot,
        canvas_pos: Point<f64, Logical>,
        serial: smithay::utils::Serial,
        output: Output,
    ) {
        let id = s.id;
        match hit {
            DecorationHit::CloseButton => self.dismiss_suspended(id),
            DecorationHit::Label => {
                self.focus_and_raise_suspended(id);
                self.relaunch_suspended(id);
            }
            DecorationHit::TitleBar => {
                self.start_touch_move(
                    &StageWindow::Suspended(s.clone()),
                    slot,
                    canvas_pos,
                    serial,
                    output,
                );
            }
            _ => self.focus_and_raise_suspended(id),
        }
    }

    pub fn on_touch_motion<I: InputBackend>(&mut self, event: I::TouchMotionEvent) {
        let device = event.device().id();
        let Some(output) = self.touch_state.outputs.get(&device).cloned() else {
            return;
        };
        let Some(output_geo) = self.space.output_geometry(&output) else {
            return;
        };
        let Some(slot) = self.touch_state.seat_slot(device, event.slot()) else {
            return;
        };
        if !self.session_lock.is_locked() || self.touch_state.lock_slots.contains(&slot) {
            self.cursor.hidden_by_touch = true;
        }
        let screen_pos = super::event_screen_pos::<I, _>(&output, output_geo.size, &event);
        self.touch_state.move_finger(slot, &output, screen_pos);
        let (camera, zoom) = {
            let os = output_state(&output);
            (os.camera, os.zoom)
        };
        let canvas_pos = screen_to_canvas(ScreenPos(screen_pos), camera, zoom).0;
        let time = Event::time(&event);

        if self.session_lock.is_locked() {
            if !self.touch_state.lock_slots.contains(&slot) {
                return;
            }
            let touch = self.seat.get_touch().unwrap();
            touch.motion(
                self,
                None,
                &MotionEvent {
                    slot,
                    location: screen_pos,
                    time,
                },
            );
            self.frame_touch_if_owed();
            return;
        }

        if let Some(pc) = self.touch_state.pending_close.as_mut()
            && pc.slot == slot
        {
            pc.last_canvas = canvas_pos;
            pc.last_screen = screen_pos;
            return;
        }

        let touch = self.seat.get_touch().unwrap();
        if touch.is_grabbed() {
            let focus = if touch_drag_slot(&touch) == Some(slot) {
                self.focused_output = Some(output.clone());
                self.pointer_focus_under(screen_pos, canvas_pos)
            } else {
                None
            };
            touch.motion(
                self,
                focus,
                &MotionEvent {
                    slot,
                    location: canvas_pos,
                    time,
                },
            );
        }
    }

    pub fn on_touch_up<I: InputBackend>(&mut self, event: I::TouchUpEvent) {
        let Some(slot) = self
            .touch_state
            .release_seat_slot(event.device().id(), event.slot())
        else {
            return;
        };
        let time = Event::time(&event);
        let serial = SERIAL_COUNTER.next_serial();

        if self.session_lock.is_locked() {
            if !self.touch_state.lock_slots.remove(&slot) {
                return;
            }
            let touch = self.seat.get_touch().unwrap();
            touch.up(self, &UpEvent { slot, serial, time });
            self.frame_touch_if_owed();
            return;
        }

        if let Some(pc) = self.touch_state.pending_close.take() {
            if pc.slot == slot {
                let still_inside = if let Some(name) = &pc.pinned_on {
                    self.output_by_name(name).is_some_and(|output| {
                        matches!(
                            self.pinned_decoration_under_on(&output, pc.last_screen),
                            PinnedChrome::Hit(ref w, DecorationHit::CloseButton) if *w == pc.window
                        )
                    })
                } else {
                    matches!(
                        self.decoration_under(pc.last_canvas),
                        Some((DecoTarget::Client(ref w), DecorationHit::CloseButton)) if *w == pc.window
                    )
                };
                if still_inside {
                    pc.window.send_close();
                }
                return;
            }
            self.touch_state.pending_close = Some(pc);
        }

        let touch = self.seat.get_touch().unwrap();
        if touch.is_grabbed() {
            let drag_lift = touch_drag_slot(&touch) == Some(slot);
            touch.up(self, &UpEvent { slot, serial, time });
            if drag_lift {
                let serial = SERIAL_COUNTER.next_serial();
                touch.up(self, &UpEvent { slot, serial, time });
            }
        }
    }

    pub fn on_touch_cancel<I: InputBackend>(&mut self, event: I::TouchCancelEvent) {
        self.touch_state
            .release_seat_slot(event.device().id(), event.slot());
        self.cancel_touch_sequence();
    }

    pub fn on_touch_frame<I: InputBackend>(&mut self, _event: I::TouchFrameEvent) {
        self.frame_touch_if_owed();
    }
}

fn touch_drag_slot(touch: &TouchHandle<AsciiWm>) -> Option<TouchSlot> {
    touch
        .with_grab(|_, grab| {
            (grab.is::<DnDGrab<AsciiWm, WlDataSource, FocusTarget>>()
                || grab.is::<DnDGrab<AsciiWm, WlSurface, FocusTarget>>())
            .then(|| grab.start_data().slot)
        })
        .flatten()
}

pub(crate) fn as_libinput_device<I: InputBackend>(device: &I::Device) -> Option<&LibinputDevice>
where
    I::Device: 'static,
{
    (device as &dyn Any).downcast_ref::<LibinputDevice>()
}

fn touch_device_size_mm<I: InputBackend>(device: &I::Device) -> Option<(f64, f64)>
where
    I::Device: 'static,
{
    as_libinput_device::<I>(device).and_then(LibinputDevice::size)
}

pub(crate) fn physical_size_matches(out_w: f64, out_h: f64, dev_w: f64, dev_h: f64) -> bool {
    const TOLERANCE: f64 = 0.05;
    let close = |a: f64, b: f64| b > 0.0 && a > 0.0 && (a - b).abs() / b <= TOLERANCE;
    (close(dev_w, out_w) && close(dev_h, out_h)) || (close(dev_w, out_h) && close(dev_h, out_w))
}

pub(crate) fn is_internal_output(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    name.starts_with("EDP") || name.starts_with("LVDS") || name.starts_with("DSI")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_match_exact_and_within_tolerance() {
        assert!(physical_size_matches(294.0, 165.0, 294.0, 165.0));
        assert!(physical_size_matches(294.0, 165.0, 300.0, 168.0));
    }

    #[test]
    fn size_match_rotated_panel() {
        assert!(physical_size_matches(165.0, 294.0, 294.0, 165.0));
    }

    #[test]
    fn size_mismatch_rejects_other_monitor_and_touchpad() {
        assert!(!physical_size_matches(531.0, 299.0, 294.0, 165.0));
        assert!(!physical_size_matches(294.0, 165.0, 100.0, 70.0));
    }

    #[test]
    fn size_match_rejects_unknown_dimensions() {
        assert!(!physical_size_matches(0.0, 0.0, 294.0, 165.0));
        assert!(!physical_size_matches(294.0, 165.0, 0.0, 0.0));
    }

    #[test]
    fn internal_output_detection() {
        assert!(is_internal_output("eDP-1"));
        assert!(is_internal_output("LVDS-1"));
        assert!(is_internal_output("DSI-1"));
        assert!(!is_internal_output("DP-2"));
        assert!(!is_internal_output("HDMI-A-1"));
    }

    fn slot(n: u32) -> TouchSlot {
        TouchSlot::from(Some(n))
    }

    fn claim(state: &mut TouchState, device: &str, n: u32) -> TouchSlot {
        state.claim_seat_slot(device.to_string(), slot(n))
    }

    #[test]
    fn a_lone_device_keeps_its_own_slots_across_lifts() {
        let mut state = TouchState::new();
        let mut seen = vec![claim(&mut state, "panel", 0), claim(&mut state, "panel", 1)];
        state.release_seat_slot("panel".into(), slot(0));
        state.release_seat_slot("panel".into(), slot(1));
        seen.push(claim(&mut state, "panel", 1));
        seen.push(claim(&mut state, "panel", 0));

        assert_eq!(seen, [slot(0), slot(1), slot(1), slot(0)]);
    }

    #[test]
    fn a_lone_device_keeps_its_own_slot_above_a_free_lower_one() {
        let mut state = TouchState::new();
        claim(&mut state, "panel", 0);
        claim(&mut state, "panel", 1);
        state.release_seat_slot("panel".into(), slot(0));

        assert_eq!(claim(&mut state, "panel", 2), slot(2));
    }

    #[test]
    fn a_lone_device_keeps_a_large_slot_number() {
        let mut state = TouchState::new();

        assert_eq!(
            claim(&mut state, "panel", 4_000_000_000),
            slot(4_000_000_000)
        );
    }

    #[test]
    fn a_lone_device_without_slot_numbers_keeps_its_slotless_id() {
        let mut state = TouchState::new();

        assert_eq!(
            state.claim_seat_slot("panel".into(), TouchSlot::from(None)),
            TouchSlot::from(None)
        );
    }

    #[test]
    fn a_second_device_on_a_taken_slot_gets_another_one() {
        let mut state = TouchState::new();
        let first = claim(&mut state, "left", 0);
        let second = claim(&mut state, "right", 0);

        assert_ne!(second, first);
    }

    #[test]
    fn a_second_device_on_a_taken_slot_leaves_the_first_its_own() {
        let mut state = TouchState::new();
        claim(&mut state, "left", 0);
        claim(&mut state, "right", 0);

        assert_eq!(state.seat_slot("left".into(), slot(0)), Some(slot(0)));
    }

    #[test]
    fn a_released_slot_is_handed_out_again() {
        let mut state = TouchState::new();
        claim(&mut state, "left", 0);
        let moved = claim(&mut state, "right", 0);
        assert_eq!(moved, slot(1), "precondition: the clash moved to slot 1");
        state.release_seat_slot("left".into(), slot(0));

        assert_eq!(claim(&mut state, "right", 1), slot(0));
    }

    #[test]
    fn a_second_down_on_a_live_finger_keeps_its_slot() {
        let mut state = TouchState::new();
        claim(&mut state, "left", 0);
        let first = claim(&mut state, "right", 0);

        assert_eq!(claim(&mut state, "right", 0), first);
    }

    #[test]
    fn releasing_one_finger_keeps_its_devices_others() {
        let mut state = TouchState::new();
        claim(&mut state, "panel", 0);
        claim(&mut state, "panel", 1);
        state.release_seat_slot("panel".into(), slot(0));

        assert_eq!(
            (
                state.seat_slot("panel".into(), slot(0)),
                state.seat_slot("panel".into(), slot(1))
            ),
            (None, Some(slot(1)))
        );
    }
}
