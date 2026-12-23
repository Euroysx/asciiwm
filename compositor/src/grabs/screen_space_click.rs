use crate::InfiniteCastle;
use infinitecastlevm::canvas::{CanvasPos, ScreenPos, canvas_to_screen, screen_space_focus_loc};
use smithay::{
    input::pointer::{ButtonEvent, GrabStartData, MotionEvent, PointerGrab, PointerInnerHandle},
    utils::{Logical, Point},
};

/// Click grab for screen-space targets (wlr layers, pinned windows):
/// recomputes the canvas-adjusted focus location on every motion so the client
/// sees screen-space coords at any zoom, where the default click grab would
/// freeze the offset captured at press.
pub struct ScreenSpaceClickGrab {
    pub start_data: GrabStartData<InfiniteCastle>,
    pub screen_loc: Point<f64, Logical>,
}

impl PointerGrab<InfiniteCastle> for ScreenSpaceClickGrab {
    fn motion(
        &mut self,
        data: &mut InfiniteCastle,
        handle: &mut PointerInnerHandle<'_, InfiniteCastle>,
        _focus: Option<(
            <InfiniteCastle as smithay::input::SeatHandler>::PointerFocus,
            Point<f64, Logical>,
        )>,
        event: &MotionEvent,
    ) {
        let canvas_pos = event.location;
        let camera = data.camera();
        let zoom = data.zoom();
        let screen = canvas_to_screen(CanvasPos(canvas_pos), camera, zoom);

        let new_loc =
            screen_space_focus_loc(ScreenPos(self.screen_loc), CanvasPos(canvas_pos), screen);
        let focus = self
            .start_data
            .focus
            .as_ref()
            .map(|(f, _)| (f.clone(), new_loc));

        handle.motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut InfiniteCastle,
        handle: &mut PointerInnerHandle<'_, InfiniteCastle>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if handle.current_pressed().is_empty() {
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn unset(&mut self, _data: &mut InfiniteCastle) {}

    forward_pointer_grab_methods!();
}
