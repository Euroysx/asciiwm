use asciiwm::canvas::{CanvasPos, canvas_to_screen};
use smithay::input::pointer::GrabStartData;
use smithay::output::Output;
use smithay::wayland::compositor::with_states;
use smithay::wayland::seat::WaylandFocus;

use crate::grabs::{MoveGrab, ResizeState};

use super::{ClusterMember, AsciiWm, StageWindow, output_state};

impl AsciiWm {
    pub(crate) fn begin_move(
        &mut self,
        element: &StageWindow,
        start: GrabStartData<AsciiWm>,
        output: Option<Output>,
        cluster: bool,
    ) -> Option<MoveGrab> {
        let target = ClusterMember::from_element(element);
        if let Some(site) = self.stage.pin_of(element).cloned() {
            let output = self.output_by_name(&site.output)?;
            let (camera, zoom) = {
                let os = output_state(&output);
                (os.camera, os.zoom)
            };
            let cursor_screen = canvas_to_screen(CanvasPos(start.location), camera, zoom).0;
            let grab_offset = site.screen_pos.to_f64() - cursor_screen;
            self.arm_interactive_move(&target);
            return Some(MoveGrab::new_pinned(start, target, output, grab_offset));
        }
        let origin = self.stage.position_of(element)?;
        let output = output?;
        let members = if cluster {
            self.cluster_snapshot_for_drag(element, origin)
        } else {
            Vec::new()
        };
        self.arm_interactive_move(&target);
        Some(MoveGrab::new(start, target, origin, output, members))
    }

    pub fn arm_interactive_move<T: Clone + Into<ClusterMember>>(&mut self, target: &T) {
        self.cancel_animations_everywhere();
        self.interactive_move.push(target.clone().into());
    }

    pub fn disarm_interactive_move<T: Clone + Into<ClusterMember>>(&mut self, target: &T) {
        let target = target.clone().into();
        if let Some(i) = self.interactive_move.iter().position(|m| *m == target) {
            self.interactive_move.remove(i);
        }
        self.flush_deferred_views();
        self.schedule_deferred_adoptions();
    }

    pub(crate) fn element_under_interactive_move(&self, element: &StageWindow) -> bool {
        self.interactive_move
            .contains(&ClusterMember::from_element(element))
    }

    pub(crate) fn element_under_interactive_grab(&self, element: &StageWindow) -> bool {
        if self.element_under_interactive_move(element) {
            return true;
        }
        element.wl_surface().is_some_and(|surface| {
            with_states(&surface, |states| {
                !matches!(
                    *states
                        .data_map
                        .get_or_insert(|| std::cell::RefCell::new(ResizeState::Idle))
                        .borrow(),
                    ResizeState::Idle
                )
            })
        })
    }
}
