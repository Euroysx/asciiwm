use std::collections::HashSet;

use smithay::utils::Point;

use super::{AsciiWm, MinimalPan, NavZoom, StageWindow};
use asciiwm::canvas::CanvasLoc;
use asciiwm::config::Direction;
use asciiwm::layout::snap::{self, SnapRect, StopQuery};

impl AsciiWm {
    pub(crate) fn move_to_snap_focused(&mut self, dir: &Direction) {
        let Some((horizontal, forward)) = axis_of(dir) else {
            return;
        };
        let Some(element) = self.focused_element().filter(|e| self.is_movable_window(e)) else {
            return;
        };
        let Some(loc) = self.stage.position_of(&element) else {
            return;
        };

        #[allow(clippy::mutable_key_type)]
        let excludes = HashSet::new();
        let (others, bar, bw) = self.snap_targets(&element, &excludes);
        let size = self.placed_element_size(&element);
        let frame = super::fit::snap_rect_at(loc, size, bar, bw);
        let q = StopQuery {
            side_docks: true,
            ..self.stop_query(&frame, horizontal)
        };
        let (from, extent) = if horizontal {
            (frame.x_low, frame.x_high - frame.x_low)
        } else {
            (frame.y_low, frame.y_high - frame.y_low)
        };
        let stop = snap::next_origin(from, forward, extent, &others, &q);
        let new_loc = match stop {
            Some(origin) if horizontal => {
                CanvasLoc::truncated(Point::from((origin, loc.y()))) + Point::from((bw, 0))
            }
            Some(origin) => {
                CanvasLoc::truncated(Point::from((loc.x(), origin))) + Point::from((0, bar + bw))
            }
            None => {
                let step = self.canvas_step(&element, self.config.nudge_step);
                if step == 0 {
                    return;
                }
                let step = if forward { step } else { -step };
                if horizontal {
                    loc + Point::from((step, 0))
                } else {
                    loc + Point::from((0, step))
                }
            }
        };
        let new_loc = self.keyboard_move_element(&element, loc, new_loc);

        let (camera, zoom) = self.landing_view();
        let landed = super::fit::snap_rect_at(new_loc, size, bar, bw);
        if stop.is_some() {
            if !self.frame_fully_in_view_at(&landed, camera, zoom) {
                self.navigate_to_element(&element, NavZoom::Keep);
            }
            return;
        }
        let pan = MinimalPan::LeadingEdge {
            horizontal,
            forward,
        };
        if self.minimal_pan_moves(&element, &landed, camera, zoom, pan) {
            self.pan_minimally_to_element(&element, &landed, camera, zoom, pan);
        }
    }

    pub(crate) fn keyboard_move_element(
        &mut self,
        element: &StageWindow,
        from: CanvasLoc,
        to: CanvasLoc,
    ) -> CanvasLoc {
        let frame = self.element_frame(element, self.placed_element_size(element));
        let to = self.fenced(from, to, frame);
        self.map_window(element.clone(), to, false);
        self.animate_element_move_from(element, from, None);
        self.user_moved(element, super::Settle::Corner);
        to
    }

    pub(crate) fn canvas_step(&self, element: &StageWindow, step: i32) -> i32 {
        if step == 0 {
            return 0;
        }
        let center = self.stage.position_of(element).map(|loc| {
            let size = self.placed_element_size(element);
            loc + Point::from((size.w / 2, size.h / 2))
        });
        let active = self.active_output().filter(|output| {
            let (camera, zoom) = self.landing_view_on(output);
            let view = asciiwm::canvas::visible_canvas_rect(
                camera,
                super::output_logical_size(output),
                zoom,
            );
            center.is_some_and(|c| view.contains(c.to_f64()))
        });
        let zoom = active
            .or_else(|| self.output_for_window(element))
            .map_or(1.0, |output| self.landing_view_on(&output).1);
        step.signum() * ((f64::from(step.unsigned_abs()) / zoom).round() as i32).max(1)
    }

    pub(crate) fn resize_to_snap_focused(&mut self, dir: &Direction) {
        let Some((horizontal, grow)) = axis_of(dir) else {
            return;
        };
        let Some((element, start)) = self.step_target() else {
            return;
        };
        #[allow(clippy::mutable_key_type)]
        let excludes = HashSet::new();
        let (others, bar, bw) = self.snap_targets(&element, &excludes);
        let frame = super::fit::snap_rect_at(start.loc, start.size, bar, bw);
        let Some(output) = self.output_for_window(&element) else {
            return;
        };
        let fence = self
            .usable_canvas_bounds(&output)
            .inset(self.config.outer_frame_inset(&output.name(), bw));
        if !frame.overlaps(&fence) {
            return;
        }
        let q = self.stop_query(&frame, horizontal);
        let requested =
            super::fit::snap_rect_at(start.loc, self.requested_element_size(&element), bar, bw);
        let (edge, requested_edge, anchor, bound) = if horizontal {
            (frame.x_high, requested.x_high, frame.x_low, fence.x_high)
        } else {
            (frame.y_high, requested.y_high, frame.y_low, fence.y_high)
        };
        let target = if grow {
            snap::next_grow_line(edge, edge.max(requested_edge), bound, &others, &q)
        } else {
            let from = edge.min(requested_edge);
            let step = self.canvas_step(&element, self.config.resize_step);
            snap::next_shrink_line(from, anchor, bound, &others, &q)
                .or_else(|| (step > 0).then_some(from - step as f64))
        };
        let Some(target) = target else {
            return;
        };
        let axis = if horizontal {
            Direction::Right
        } else {
            Direction::Down
        };
        self.step_resize(&element, start, &axis, (target - edge).round() as i32);
    }

    fn stop_query(&self, frame: &SnapRect, horizontal: bool) -> StopQuery {
        let (perp_low, perp_high) = if horizontal {
            (frame.y_low, frame.y_high)
        } else {
            (frame.x_low, frame.x_high)
        };
        StopQuery {
            horizontal,
            perp_low,
            perp_high,
            gap: self.config.snap_gap,
            align_band: self.config.snap_gap + self.config.snap_distance,
            same_edge: true,
            edge_center: true,
            side_docks: false,
        }
    }
}

fn axis_of(dir: &Direction) -> Option<(bool, bool)> {
    match dir {
        Direction::Left => Some((true, false)),
        Direction::Right => Some((true, true)),
        Direction::Up => Some((false, false)),
        Direction::Down => Some((false, true)),
        _ => None,
    }
}
