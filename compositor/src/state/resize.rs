use std::cell::RefCell;

use smithay::desktop::Window;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Size};
use smithay::wayland::compositor::with_states;
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;

use super::{AsciiWm, StageWindow};
use crate::grabs::{ResizeState, SizeConstraints};
use asciiwm::canvas::{CanvasLoc, Chrome};
use asciiwm::config::Direction;

pub(crate) struct PendingResize {
    requested: Size<i32, Logical>,
    at_request: Size<i32, Logical>,
    step: Option<StepPlacement>,
}

struct StepPlacement {
    placed: CanvasLoc,
    moved_low: (bool, bool),
}

impl PendingResize {
    pub(crate) fn is_live(&self, window: &Window) -> bool {
        let committed = window.geometry().size;
        let between = |c: i32, a: i32, b: i32| c >= a.min(b) && c <= a.max(b);
        super::configured_window_size(window) == self.requested
            && between(committed.w, self.at_request.w, self.requested.w)
            && between(committed.h, self.at_request.h, self.requested.h)
    }
}

pub(super) struct StepStart {
    pub(super) loc: CanvasLoc,
    pub(super) size: Size<i32, Logical>,
}

pub(crate) fn owes_a_configured_size(window: &Window) -> bool {
    let Some(surface) = window.wl_surface() else {
        return false;
    };
    let committed = window.geometry().size;
    with_states(&surface, |states| {
        states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .is_some_and(|data| {
                data.lock().unwrap().pending_configures().iter().any(
                    |c| matches!(c.state.size, Some(s) if s.w > 0 && s.h > 0 && s != committed),
                )
            })
    })
}

pub(crate) fn resize_constraints(element: &StageWindow, chrome: Chrome) -> SizeConstraints {
    match element {
        StageWindow::Client(window) => SizeConstraints::for_window(window),
        StageWindow::Suspended(_) => SizeConstraints::for_suspended(chrome),
    }
}

impl AsciiWm {
    pub(crate) fn requested_element_size(&self, element: &StageWindow) -> Size<i32, Logical> {
        element
            .client()
            .and_then(|window| {
                let record = self.pending_resizes.get(&window.wl_surface()?.id())?;
                record.is_live(window).then_some(record.requested)
            })
            .unwrap_or_else(|| self.placed_element_size(element))
    }

    pub(super) fn placed_element_size(&self, element: &StageWindow) -> Size<i32, Logical> {
        match element {
            StageWindow::Client(window) if owes_a_configured_size(window) => {
                super::configured_window_size(window)
            }
            _ => element.geometry().size,
        }
    }

    pub(crate) fn placement_owns_size(&self, window: &Window) -> bool {
        self.stage.is_fill(window)
            || self.stage.is_fit(window)
            || self.is_window_fullscreen(window)
            || window
                .wl_surface()
                .is_some_and(|surface| self.pending_recenter.contains_key(&surface.id()))
    }

    pub(crate) fn begin_client_resize(
        &mut self,
        window: &Window,
        wl_surface: &WlSurface,
        edges: xdg_toplevel::ResizeEdge,
        initial_window_size: Size<i32, Logical>,
        pinned_initial_screen_pos: Option<Point<i32, Logical>>,
    ) {
        self.cancel_animations_everywhere();
        self.stage.clear_fit(window);
        self.stage.clear_fill(window);

        with_states(wl_surface, |states| {
            states
                .data_map
                .get_or_insert(|| RefCell::new(ResizeState::Idle))
                .replace(ResizeState::Resizing {
                    edges,
                    initial_screen_pos: pinned_initial_screen_pos,
                    last_committed_size: initial_window_size,
                });
        });

        if let Some(toplevel) = window.toplevel() {
            toplevel.with_pending_state(|state| {
                state.states.set(xdg_toplevel::State::Resizing);
                state.states.unset(xdg_toplevel::State::Maximized);
            });
        }
    }

    pub(crate) fn resize_element_to(
        &mut self,
        element: &StageWindow,
        size: Size<i32, Logical>,
        loc: CanvasLoc,
        raise: bool,
        step_axes: Option<(bool, bool)>,
    ) -> Size<i32, Logical> {
        let previous = match step_axes {
            Some(_) => self.placed_element_size(element),
            None => self.requested_element_size(element),
        };
        let (size, loc) = self.fenced_resize(element, previous, size, loc);
        if size == previous && self.stage.position_of(element) == Some(loc) {
            return size;
        }

        self.drop_owed_recenter(element);

        match element {
            StageWindow::Client(window) => {
                self.animate_window_geometry(window, size, None);
                self.stage.clear_fit(window);
                self.stage.clear_fill(window);
                self.send_size_configure(window, size);
            }
            StageWindow::Suspended(s) => s.size.set(size),
        }

        if raise {
            self.map_window(element.clone(), loc, false);
        } else {
            self.stage.set_position(element, loc);
        }

        match element {
            StageWindow::Client(window) => {
                if let Some(surface) = window.wl_surface() {
                    self.pending_resizes.insert(
                        surface.id(),
                        PendingResize {
                            requested: size,
                            at_request: window.geometry().size,
                            step: step_axes.map(|moved_low| StepPlacement {
                                placed: loc,
                                moved_low,
                            }),
                        },
                    );
                }
                let settled = Size::from((size.w.max(previous.w), size.h.max(previous.h)));
                self.cache_stable_snap_rect(window, loc, settled);
                self.stage.set_restore_size(window, size);
            }
            StageWindow::Suspended(_) => self.session_store_mark_dirty(),
        }

        self.render.blur_geometry_generation += 1;
        size
    }

    pub(crate) fn step_resize_focused(&mut self, dir: &Direction, step: i32) {
        let Some((element, start)) = self.step_target() else {
            return;
        };
        let step = self.canvas_step(&element, step);
        self.step_resize(&element, start, dir, step);
    }

    pub(super) fn step_target(&self) -> Option<(StageWindow, StepStart)> {
        let element = self
            .focused_element()
            .filter(|e| self.is_movable_window(e))?;
        if self.element_under_interactive_grab(&element) {
            return None;
        }
        let start = self.step_start_rect(&element)?;
        Some((element, start))
    }

    pub(super) fn step_resize(
        &mut self,
        element: &StageWindow,
        start: StepStart,
        dir: &Direction,
        step: i32,
    ) {
        let StepStart { loc, size: current } = start;

        let (ux, uy) = dir.to_unit_vec();
        let dw = (ux.abs() * step as f64).round() as i32;
        let dh = (uy.abs() * step as f64).round() as i32;
        let clamped = resize_constraints(element, self.element_chrome(element))
            .clamp(current.w.saturating_add(dw), current.h.saturating_add(dh));
        let size = Size::from((
            if dw == 0 { current.w } else { clamped.0 },
            if dh == 0 { current.h } else { clamped.1 },
        ));
        let loc = loc
            - Point::from((
                if ux < 0.0 { size.w - current.w } else { 0 },
                if uy < 0.0 { size.h - current.h } else { 0 },
            ));
        self.resize_element_to(element, size, loc, true, Some((ux < 0.0, uy < 0.0)));
    }

    fn step_start_rect(&self, element: &StageWindow) -> Option<StepStart> {
        let loc = self.stage.position_of(element)?;
        let size = self.placed_element_size(element);
        let Some(window) = element.client() else {
            return Some(StepStart { loc, size });
        };
        let Some(surface) = window.wl_surface() else {
            return Some(StepStart { loc, size });
        };
        let Some(record) = self.pending_resizes.get(&surface.id()) else {
            return Some(StepStart { loc, size });
        };
        let loc = match &record.step {
            Some(step) if record.is_live(window) && loc == step.placed => {
                loc + Point::from((
                    if step.moved_low.0 {
                        record.requested.w - size.w
                    } else {
                        0
                    },
                    if step.moved_low.1 {
                        record.requested.h - size.h
                    } else {
                        0
                    },
                ))
            }
            _ => loc,
        };
        Some(StepStart { loc, size })
    }

    pub(crate) fn send_size_configure(&self, window: &Window, size: Size<i32, Logical>) {
        let Some(toplevel) = window.toplevel() else {
            return;
        };
        toplevel.with_pending_state(|state| {
            state.size = Some(size);
            state.states.unset(xdg_toplevel::State::Maximized);
        });
        toplevel.send_configure();
    }
}
