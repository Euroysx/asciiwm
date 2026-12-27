use std::cell::RefCell;

use smithay::output::Output;
use smithay::utils::{Logical, Point, Rectangle, Size};
use smithay::wayland::compositor::with_states;

use asciiwm::canvas::{CanvasBounds, CanvasLoc};
use asciiwm::config::CanvasSize;
use asciiwm::stage::StageElement;
use asciiwm::window_ext::WindowExt;

use super::fence::frame_of;
use super::{AsciiWm, StageWindow, output_state};
use crate::grabs::{ResizeState, TouchGestureGrab};
use crate::input::gestures::GestureState;

#[derive(Debug, Default)]
pub struct CanvasBoxes {
    drawn: Option<CanvasBounds>,
    settled: Option<CanvasBounds>,
    last_min: Option<Size<i32, Logical>>,
}

impl AsciiWm {
    pub(crate) fn windows_box(&self, connecting: Option<Size<i32, Logical>>) -> CanvasBounds {
        let margin = f64::from(self.config.snap_gap.round() as i32);
        let mut frames = self
            .stage
            .entries()
            .filter(|e| {
                !e.pinned
                    && !e.window.is_widget()
                    && !self.is_window_fullscreen(e.window)
                    && !self.hidden_by_deferred_adopt(e.window)
                    && !self.awaiting_placement(e.window)
            })
            .map(|e| {
                let frame = frame_of(self.element_chrome(e.window), self.placed_size(e.window));
                Rectangle::new(
                    e.position.to_f64() + frame.loc - Point::from((margin, margin)),
                    frame.size + Size::from((2.0 * margin, 2.0 * margin)),
                )
            })
            .peekable();
        let min = self
            .box_minimum(connecting)
            .or(self.canvas_boxes.last_min)
            .unwrap_or_default();
        let home = CanvasLoc::rounded(self.config.home).to_f64();
        let home_rect = frames
            .peek()
            .is_none()
            .then(|| Rectangle::new(home, Size::default()));
        let anchors = self
            .config
            .nav_anchors
            .iter()
            .map(|&anchor| CanvasBounds::whole_pixel_rect(anchor));
        CanvasBounds::around(frames.chain(home_rect).chain(anchors), min.to_f64(), home)
    }

    fn box_minimum(&self, connecting: Option<Size<i32, Logical>>) -> Option<Size<i32, Logical>> {
        self.space
            .outputs()
            .filter(|o| !self.disconnected_outputs.contains(&o.name()))
            .map(|o| self.usable_area_on(o).size)
            .chain(connecting)
            .max_by_key(|s| i64::from(s.w) * i64::from(s.h))
    }

    pub fn keep_up_canvas_box(&mut self) {
        if !matches!(self.config.canvas_size, CanvasSize::Windows) {
            return;
        }
        if let Some(min) = self.box_minimum(None) {
            self.canvas_boxes.last_min = Some(min);
        }
        let new = self.windows_box(None);
        if self.canvas_boxes.drawn != Some(new) {
            self.canvas_boxes.drawn = Some(new);
            self.mark_all_dirty();
        }
        let old = match self.canvas_boxes.settled {
            Some(old) if old != new => old,
            Some(_) => return,
            None => {
                self.canvas_boxes.settled = Some(new);
                return;
            }
        };
        if self.move_or_resize_grab_is_live() || self.pinch_is_live() {
            self.canvas_boxes.settled = Some(old.union(new));
            return;
        }
        self.canvas_boxes.settled = Some(new);
        self.fly_onto_box(old, new);
    }

    fn pinch_is_live(&self) -> bool {
        matches!(self.gesture_state, Some(GestureState::PinchZoom { .. }))
            || self.seat.get_touch().is_some_and(|touch| {
                touch.with_grab(|_, grab| {
                    grab.downcast_ref::<TouchGestureGrab>()
                        .is_some_and(TouchGestureGrab::pinches)
                }) == Some(true)
            })
    }

    fn fly_onto_box(&mut self, old: CanvasBounds, new: CanvasBounds) {
        let outputs: Vec<Output> = self
            .space
            .outputs()
            .filter(|o| {
                !self.disconnected_outputs.contains(&o.name()) && !self.is_output_fullscreen(o)
            })
            .cloned()
            .collect();
        for output in outputs {
            let parked = self
                .window_animations
                .pending_view_on(&output.name())
                .filter(|view| view.would_land(&output_state(&output)))
                .map(|view| (view.camera, view.zoom));
            let (camera, zoom) = parked.unwrap_or_else(|| self.landing_view_on(&output));
            let u = self.usable_center_screen_on(&output);
            let centre = camera + u.downscale(zoom);
            let held = |rect: CanvasBounds| {
                let nearest = rect.nearest_inside(centre);
                let reach = 0.5 / zoom;
                (nearest.x - centre.x).abs() <= reach && (nearest.y - centre.y).abs() <= reach
            };
            if held(old) && !held(new) {
                self.set_camera_anchor(&output, new.nearest_inside(centre), u, zoom);
            }
        }
    }

    pub(crate) fn reset_canvas_boxes(&mut self) {
        let current =
            matches!(self.config.canvas_size, CanvasSize::Windows).then(|| self.windows_box(None));
        self.canvas_boxes.drawn = current;
        self.canvas_boxes.settled = current;
    }

    fn placed_size(&self, element: &StageWindow) -> Size<i32, Logical> {
        let Some((window, toplevel)) = element.client().and_then(|w| Some((w, w.toplevel()?)))
        else {
            return element.size();
        };
        let resize_grab = with_states(toplevel.wl_surface(), |states| {
            states
                .data_map
                .get::<RefCell<ResizeState>>()
                .is_some_and(|state| !matches!(*state.borrow(), ResizeState::Idle))
        });
        if resize_grab && !self.placement_owns_size(window) {
            return window.geometry().size;
        }
        let asked = super::configured_window_size(window);
        let answered = toplevel.with_committed_state(|state| state.and_then(|s| s.size));
        if answered == Some(asked) {
            window.geometry().size
        } else {
            asked
        }
    }
}
