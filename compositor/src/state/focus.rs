use std::borrow::Cow;

use smithay::{
    backend::input::{ButtonState, InputTime, KeyState, TabletToolDescriptor},
    desktop::PopupKind,
    input::{
        Seat, SeatHandler,
        dnd::{DndFocus, Source},
        keyboard::{KeyboardTarget, KeysymHandle, ModifiersState},
        pointer::{
            AxisFrame, ButtonEvent, CursorImageStatus, GestureHoldBeginEvent, GestureHoldEndEvent,
            GesturePinchBeginEvent, GesturePinchEndEvent, GesturePinchUpdateEvent,
            GestureSwipeBeginEvent, GestureSwipeEndEvent, GestureSwipeUpdateEvent, MotionEvent,
            PointerTarget, RelativeMotionEvent,
        },
        tablet::{
            self, Tablet, TabletSeatTrait,
            tool::{TabletToolHandle, TabletToolTarget},
        },
        touch::{
            DownEvent as TouchDownEvent, FrameMarker, MotionEvent as TouchMotionEvent, TouchTarget,
            UpEvent as TouchUpEvent,
        },
    },
    reexports::wayland_server::{DisplayHandle, Resource, protocol::wl_surface::WlSurface},
    utils::{IsAlive, Logical, Point, Serial},
    wayland::seat::WaylandFocus,
};

use crate::state::AsciiWm;

#[derive(Debug, Default)]
pub struct PointerMute {
    muted_presses: Vec<u32>,
    frame_owed: bool,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusTarget(pub WlSurface);

impl FocusTarget {
    pub fn takes_tool(&self, tool: &TabletToolHandle<AsciiWm>) -> bool {
        self.0
            .client()
            .is_some_and(|client| tool.client_tools(&client).next().is_some())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusIntent {
    Surface(FocusTarget),
    Suspended(crate::state::SuspendedId),
}

impl From<PopupKind> for FocusTarget {
    fn from(popup: PopupKind) -> Self {
        FocusTarget(popup.wl_surface().clone())
    }
}

impl IsAlive for FocusTarget {
    fn alive(&self) -> bool {
        self.0.alive()
    }
}

impl WaylandFocus for FocusTarget {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        Some(Cow::Borrowed(&self.0))
    }
}

impl KeyboardTarget<AsciiWm> for FocusTarget {
    fn enter(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        keys: Vec<KeysymHandle<'_>>,
        serial: Serial,
    ) {
        <WlSurface as KeyboardTarget<AsciiWm>>::enter(&self.0, seat, data, keys, serial);
    }

    fn leave(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, serial: Serial) {
        <WlSurface as KeyboardTarget<AsciiWm>>::leave(&self.0, seat, data, serial);
    }

    fn key(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        key: KeysymHandle<'_>,
        state: KeyState,
        serial: Serial,
        time: InputTime,
    ) {
        <WlSurface as KeyboardTarget<AsciiWm>>::key(&self.0, seat, data, key, state, serial, time);
    }

    fn modifiers(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        modifiers: ModifiersState,
        serial: Serial,
    ) {
        <WlSurface as KeyboardTarget<AsciiWm>>::modifiers(&self.0, seat, data, modifiers, serial);
    }
}

impl PointerTarget<AsciiWm> for FocusTarget {
    fn enter(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, event: &MotionEvent) {
        data.pointer_mute.frame_owed = true;
        <WlSurface as PointerTarget<AsciiWm>>::enter(&self.0, seat, data, event);
    }

    fn motion(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, event: &MotionEvent) {
        if data.pen_mutes(self) {
            return;
        }
        data.pointer_mute.frame_owed = true;
        <WlSurface as PointerTarget<AsciiWm>>::motion(&self.0, seat, data, event);
    }

    fn relative_motion(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &RelativeMotionEvent,
    ) {
        if data.pen_mutes(self) {
            return;
        }
        data.pointer_mute.frame_owed = true;
        <WlSurface as PointerTarget<AsciiWm>>::relative_motion(&self.0, seat, data, event);
    }

    fn button(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, event: &ButtonEvent) {
        match event.state {
            ButtonState::Pressed => {
                if data.pen_mutes(self) {
                    if !data.pointer_mute.muted_presses.contains(&event.button) {
                        data.pointer_mute.muted_presses.push(event.button);
                    }
                    return;
                }
                data.pointer_mute
                    .muted_presses
                    .retain(|button| *button != event.button);
            }
            ButtonState::Released => {
                let muted = &mut data.pointer_mute.muted_presses;
                if let Some(index) = muted.iter().position(|button| *button == event.button) {
                    muted.remove(index);
                    return;
                }
            }
        }
        data.pointer_mute.frame_owed = true;
        <WlSurface as PointerTarget<AsciiWm>>::button(&self.0, seat, data, event);
    }

    fn axis(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, frame: AxisFrame) {
        if data.pen_mutes(self) {
            return;
        }
        data.pointer_mute.frame_owed = true;
        <WlSurface as PointerTarget<AsciiWm>>::axis(&self.0, seat, data, frame);
    }

    fn frame(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm) {
        if data.pen_mutes(self) && !data.pointer_mute.frame_owed {
            return;
        }
        data.pointer_mute.frame_owed = false;
        <WlSurface as PointerTarget<AsciiWm>>::frame(&self.0, seat, data);
    }

    fn gesture_swipe_begin(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &GestureSwipeBeginEvent,
    ) {
        <WlSurface as PointerTarget<AsciiWm>>::gesture_swipe_begin(&self.0, seat, data, event);
    }

    fn gesture_swipe_update(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &GestureSwipeUpdateEvent,
    ) {
        <WlSurface as PointerTarget<AsciiWm>>::gesture_swipe_update(&self.0, seat, data, event);
    }

    fn gesture_swipe_end(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &GestureSwipeEndEvent,
    ) {
        <WlSurface as PointerTarget<AsciiWm>>::gesture_swipe_end(&self.0, seat, data, event);
    }

    fn gesture_pinch_begin(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &GesturePinchBeginEvent,
    ) {
        <WlSurface as PointerTarget<AsciiWm>>::gesture_pinch_begin(&self.0, seat, data, event);
    }

    fn gesture_pinch_update(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &GesturePinchUpdateEvent,
    ) {
        <WlSurface as PointerTarget<AsciiWm>>::gesture_pinch_update(&self.0, seat, data, event);
    }

    fn gesture_pinch_end(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &GesturePinchEndEvent,
    ) {
        <WlSurface as PointerTarget<AsciiWm>>::gesture_pinch_end(&self.0, seat, data, event);
    }

    fn gesture_hold_begin(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &GestureHoldBeginEvent,
    ) {
        <WlSurface as PointerTarget<AsciiWm>>::gesture_hold_begin(&self.0, seat, data, event);
    }

    fn gesture_hold_end(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &GestureHoldEndEvent,
    ) {
        <WlSurface as PointerTarget<AsciiWm>>::gesture_hold_end(&self.0, seat, data, event);
    }

    fn leave(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, serial: Serial, time: InputTime) {
        <WlSurface as PointerTarget<AsciiWm>>::leave(&self.0, seat, data, serial, time);
    }
}

impl TouchTarget<AsciiWm> for FocusTarget {
    fn down(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, event: &TouchDownEvent) {
        data.touch_state.frame_owed = true;
        data.touch_state
            .record_down_serial(event.slot, event.serial);
        <WlSurface as TouchTarget<AsciiWm>>::down(&self.0, seat, data, event);
    }

    fn up(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, event: &TouchUpEvent) {
        data.touch_state.frame_owed = true;
        <WlSurface as TouchTarget<AsciiWm>>::up(&self.0, seat, data, event);
    }

    fn motion(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, event: &TouchMotionEvent) {
        data.touch_state.frame_owed = true;
        <WlSurface as TouchTarget<AsciiWm>>::motion(&self.0, seat, data, event);
    }

    fn frame(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, marker: FrameMarker) {
        <WlSurface as TouchTarget<AsciiWm>>::frame(&self.0, seat, data, marker);
    }

    fn cancel(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm, marker: FrameMarker) {
        <WlSurface as TouchTarget<AsciiWm>>::cancel(&self.0, seat, data, marker);
    }

    fn shape(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &smithay::input::touch::ShapeEvent,
    ) {
        data.touch_state.frame_owed = true;
        <WlSurface as TouchTarget<AsciiWm>>::shape(&self.0, seat, data, event);
    }

    fn orientation(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        event: &smithay::input::touch::OrientationEvent,
    ) {
        data.touch_state.frame_owed = true;
        <WlSurface as TouchTarget<AsciiWm>>::orientation(&self.0, seat, data, event);
    }

    fn last_frame(&self, seat: &Seat<AsciiWm>, data: &mut AsciiWm) -> Option<FrameMarker> {
        <WlSurface as TouchTarget<AsciiWm>>::last_frame(&self.0, seat, data)
    }
}

impl TabletToolTarget<AsciiWm> for FocusTarget {
    fn proximity_in(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        tool_descriptor: &TabletToolDescriptor,
        tablet: &Tablet,
        serial: Serial,
    ) {
        <WlSurface as TabletToolTarget<AsciiWm>>::proximity_in(
            &self.0,
            seat,
            data,
            tool_descriptor,
            tablet,
            serial,
        );
    }

    fn proximity_out(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        tool_descriptor: &TabletToolDescriptor,
    ) {
        <WlSurface as TabletToolTarget<AsciiWm>>::proximity_out(
            &self.0,
            seat,
            data,
            tool_descriptor,
        );
        if seat
            .tablet_seat()
            .get_tool(tool_descriptor)
            .is_some_and(|tool| self.takes_tool(&tool))
        {
            data.cursor_image(seat, CursorImageStatus::default_named());
        }
    }

    fn down(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        tool_descriptor: &TabletToolDescriptor,
        event: &tablet::tool::DownEvent,
    ) {
        <WlSurface as TabletToolTarget<AsciiWm>>::down(&self.0, seat, data, tool_descriptor, event);
    }

    fn up(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        tool_descriptor: &TabletToolDescriptor,
        event: &tablet::tool::UpEvent,
    ) {
        <WlSurface as TabletToolTarget<AsciiWm>>::up(&self.0, seat, data, tool_descriptor, event);
    }

    fn motion(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        tool_descriptor: &TabletToolDescriptor,
        event: &tablet::tool::MotionEvent,
    ) {
        <WlSurface as TabletToolTarget<AsciiWm>>::motion(
            &self.0,
            seat,
            data,
            tool_descriptor,
            event,
        );
    }

    fn axis(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        tool_descriptor: &TabletToolDescriptor,
        frame: tablet::tool::AxisFrame,
    ) {
        <WlSurface as TabletToolTarget<AsciiWm>>::axis(&self.0, seat, data, tool_descriptor, frame);
    }

    fn button(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        tool_descriptor: &TabletToolDescriptor,
        event: &tablet::tool::ButtonEvent,
    ) {
        <WlSurface as TabletToolTarget<AsciiWm>>::button(
            &self.0,
            seat,
            data,
            tool_descriptor,
            event,
        );
    }

    fn frame(
        &self,
        seat: &Seat<AsciiWm>,
        data: &mut AsciiWm,
        tool_descriptor: &TabletToolDescriptor,
        time: InputTime,
    ) {
        <WlSurface as TabletToolTarget<AsciiWm>>::frame(&self.0, seat, data, tool_descriptor, time);
    }
}

impl<D> DndFocus<D> for FocusTarget
where
    D: SeatHandler + smithay::wayland::selection::data_device::DataDeviceHandler + 'static,
    WlSurface: DndFocus<D>,
{
    type OfferData<S>
        = <WlSurface as DndFocus<D>>::OfferData<S>
    where
        S: Source;

    fn enter<S: Source>(
        &self,
        data: &mut D,
        dh: &DisplayHandle,
        source: std::sync::Arc<S>,
        seat: &Seat<D>,
        location: Point<f64, Logical>,
        serial: &Serial,
    ) -> Option<Self::OfferData<S>> {
        <WlSurface as DndFocus<D>>::enter(&self.0, data, dh, source, seat, location, serial)
    }

    fn motion<S: Source>(
        &self,
        data: &mut D,
        offer: Option<&mut Self::OfferData<S>>,
        seat: &Seat<D>,
        location: Point<f64, Logical>,
        time: InputTime,
    ) {
        <WlSurface as DndFocus<D>>::motion(&self.0, data, offer, seat, location, time)
    }

    fn leave<S: Source>(
        &self,
        data: &mut D,
        offer: Option<&mut Self::OfferData<S>>,
        seat: &Seat<D>,
    ) {
        <WlSurface as DndFocus<D>>::leave(&self.0, data, offer, seat)
    }

    fn drop<S: Source>(
        &self,
        data: &mut D,
        offer: Option<&mut Self::OfferData<S>>,
        seat: &Seat<D>,
    ) {
        <WlSurface as DndFocus<D>>::drop(&self.0, data, offer, seat)
    }
}
