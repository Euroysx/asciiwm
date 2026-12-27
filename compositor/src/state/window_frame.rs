use smithay::desktop::Window;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Size};
use smithay::wayland::seat::WaylandFocus;

use asciiwm::canvas::{CanvasLoc, CanvasRect, Chrome};
use asciiwm::config::{AppliedWindowRule, DecorationMode, OpenedDecoration};
use asciiwm::layout::snap::SnapRect;
use asciiwm::window_ext::{WindowExt, decoration_mode_to_wire};

use crate::grabs::ResizeState;

use super::{AsciiWm, StageWindow};

pub(crate) struct DecorationUndo {
    pub worn: SnapRect,
    pub opened: SnapRect,
    pub csd: bool,
}

fn update_applied_rule(
    surface: &WlSurface,
    f: impl FnOnce(&mut asciiwm::config::AppliedWindowRule),
) {
    smithay::wayland::compositor::with_states(surface, |states| {
        states.data_map.insert_if_missing_threadsafe(|| {
            std::sync::Mutex::new(asciiwm::config::AppliedWindowRule::default())
        });
        let rule = states
            .data_map
            .get::<std::sync::Mutex<asciiwm::config::AppliedWindowRule>>()
            .unwrap();
        f(&mut rule.lock().unwrap());
    });
}

impl AsciiWm {
    pub fn window_ssd_bar<W: WaylandFocus + WindowExt>(&self, window: &W) -> i32 {
        if window.is_suspended() {
            return self.config.decorations.title_bar_height;
        }
        window
            .wl_surface()
            .filter(|s| {
                self.decorations
                    .contains_key(&crate::decorations::DecorationKey::Surface(s.id()))
            })
            .map_or(0, |_| self.config.decorations.title_bar_height)
    }

    pub fn toggle_window_decoration(&mut self, window: &Window, mode: DecorationMode) {
        use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;

        let Some(surface) = window.wl_surface().map(|s| s.into_owned()) else {
            return;
        };
        let current = self.shown_decoration_mode(window, &surface);
        if current == DecorationMode::Client || mode == DecorationMode::Client {
            return;
        }
        let applied = asciiwm::config::applied_rule(&surface);
        let opened = applied
            .as_ref()
            .and_then(|r| r.opened_decoration.clone())
            .unwrap_or_else(|| OpenedDecoration {
                mode: current.clone(),
                rule: applied.as_ref().and_then(|r| r.decoration.clone()),
            });
        let new = if current == mode {
            opened.mode.clone()
        } else {
            mode
        };
        if new == current {
            return;
        }
        let back_to_opened = new == opened.mode;
        let shows_bar = if back_to_opened {
            self.opened_shows_bar(window, &opened)
        } else {
            new == DecorationMode::Server
        };
        if shows_bar
            && !back_to_opened
            && window.toplevel().is_some_and(|t| {
                t.with_pending_state(|s| s.decoration_mode) == Some(Mode::ClientSide)
            })
        {
            return;
        }
        let width = window.geometry().size.w;
        if shows_bar && width <= 0 {
            return;
        }

        let rule = if back_to_opened {
            opened.rule.clone()
        } else {
            Some(new)
        };
        let element = StageWindow::Client(window.clone());
        let frames = self
            .snap_rect_for(&element)
            .zip(self.stage.position_of(window))
            .map(|(old_rect, loc)| {
                let content = CanvasRect::new(loc, window.geometry().size);
                let new_rect = self.frame_with(content, shows_bar, applied.as_ref(), rule.as_ref());
                (old_rect, new_rect)
            });
        update_applied_rule(&surface, |r| {
            r.decoration = rule;
            r.opened_decoration = if back_to_opened { None } else { Some(opened) };
        });

        let key = crate::decorations::DecorationKey::Surface(surface.id());
        if shows_bar {
            self.decorations.insert(
                key.clone(),
                crate::decorations::WindowDecoration::new(width, true, &self.config.decorations),
            );
        } else {
            self.decorations.remove(&key);
        }
        self.render.border_cache.remove(&key);
        self.render.shadow_cache.remove(&key);

        if let Some((old_rect, new_rect)) = frames
            && self.cluster_push_fits(window, old_rect, new_rect)
        {
            self.shift_fit_cluster(window, old_rect, new_rect, None);
        }
        self.refresh_stable_snap_rect(&element);
        self.session_store_mark_dirty();
        self.mark_all_dirty();
    }

    pub(crate) fn move_or_resize_grab_is_live(&self) -> bool {
        !self.interactive_move.is_empty()
            || self.stage.windows().any(|w| {
                w.wl_surface().is_some_and(|s| {
                    smithay::wayland::compositor::with_states(&s, |states| {
                        states
                            .data_map
                            .get::<std::cell::RefCell<ResizeState>>()
                            .is_some_and(|r| matches!(*r.borrow(), ResizeState::Resizing { .. }))
                    })
                })
            })
    }

    fn opened_shows_bar(&self, window: &Window, opened: &OpenedDecoration) -> bool {
        use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;

        let bar_given_up = opened.rule.is_none()
            && self.config.decorations.default_mode != DecorationMode::Server
            && window.toplevel().is_some_and(|t| {
                t.with_pending_state(|s| s.decoration_mode) == Some(Mode::ClientSide)
            });
        opened.mode == DecorationMode::Server && !bar_given_up
    }

    pub(crate) fn decoration_undo_plan(
        &self,
        window: &Window,
        content: CanvasRect,
    ) -> Option<DecorationUndo> {
        let surface = window.wl_surface()?;
        let applied = asciiwm::config::applied_rule(&surface)?;
        let opened = applied.opened_decoration.as_ref()?;
        if self.stage.is_fit(window) || self.stage.is_fill(window) {
            return None;
        }
        let worn = self.frame_with(
            content,
            applied.decoration == Some(DecorationMode::Server),
            Some(&applied),
            applied.decoration.as_ref(),
        );
        let opened_bar = self.opened_shows_bar(window, opened);
        let opened_frame =
            self.frame_with(content, opened_bar, Some(&applied), opened.rule.as_ref());
        Some(DecorationUndo {
            worn,
            opened: opened_frame,
            csd: !opened_bar,
        })
    }

    fn frame_with(
        &self,
        content: CanvasRect,
        shows_bar: bool,
        applied: Option<&AppliedWindowRule>,
        decoration: Option<&DecorationMode>,
    ) -> SnapRect {
        let bar = if shows_bar {
            self.config.decorations.title_bar_height
        } else {
            0
        };
        let mode = asciiwm::config::effective_decoration_mode(
            decoration,
            &self.config.decorations.default_mode,
        );
        let border =
            asciiwm::config::effective_border_width(applied, mode, &self.config.decorations);
        super::fit::snap_rect_at(content.loc, content.size, bar, border)
    }

    fn shown_decoration_mode(&self, window: &Window, surface: &WlSurface) -> DecorationMode {
        if self
            .decorations
            .contains_key(&crate::decorations::DecorationKey::Surface(surface.id()))
        {
            return DecorationMode::Server;
        }
        match self.mapping_decoration_mode(window, asciiwm::config::applied_rule(surface).as_ref())
        {
            DecorationMode::Server => DecorationMode::Minimal,
            m => m,
        }
    }

    pub fn default_border_width(&self) -> i32 {
        let mode =
            asciiwm::config::effective_decoration_mode(None, &self.config.decorations.default_mode);
        asciiwm::config::effective_border_width(None, mode, &self.config.decorations)
    }

    pub fn element_chrome<W: WaylandFocus + WindowExt>(&self, w: &W) -> Chrome {
        if w.is_suspended() {
            return self.suspended_chrome();
        }
        Chrome {
            bar: self.window_ssd_bar(w),
            border: w.wl_surface().map_or(0, |s| self.window_border_width(&s)),
        }
    }

    pub fn reported_chrome<W: WaylandFocus + WindowExt>(&self, w: &W) -> Chrome
    where
        StageWindow: PartialEq<W>,
    {
        if self.is_window_fullscreen(w) {
            return Chrome::NONE;
        }
        self.element_chrome(w)
    }

    pub(crate) fn mapping_decoration_mode(
        &self,
        window: &Window,
        rule: Option<&AppliedWindowRule>,
    ) -> DecorationMode {
        if let Some(m) = rule.and_then(|r| r.decoration.as_ref()) {
            m.clone()
        } else if let Some(toplevel) = window.toplevel() {
            use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
            let negotiated = toplevel.with_pending_state(|s| s.decoration_mode);
            let default = &self.config.decorations.default_mode;
            let default_wire = decoration_mode_to_wire(default);
            match negotiated {
                None => default.clone(),
                Some(w) if w == default_wire => default.clone(),
                Some(Mode::ServerSide) => DecorationMode::Server,
                Some(Mode::ClientSide) => DecorationMode::Client,
                _ => default.clone(),
            }
        } else {
            self.config.decorations.default_mode.clone()
        }
    }

    pub(crate) fn mapping_chrome(
        &self,
        surface: &WlSurface,
        effective: &asciiwm::config::DecorationMode,
    ) -> Chrome {
        Chrome {
            bar: if matches!(effective, asciiwm::config::DecorationMode::Server) {
                self.config.decorations.title_bar_height
            } else {
                0
            },
            border: self.window_border_width(surface),
        }
    }

    pub fn suspended_chrome(&self) -> Chrome {
        Chrome {
            bar: self.config.decorations.title_bar_height,
            border: self.default_border_width(),
        }
    }

    pub fn element_border_width(&self, w: &StageWindow) -> i32 {
        match w {
            StageWindow::Client(c) => c.wl_surface().map_or(0, |s| self.window_border_width(&s)),
            StageWindow::Suspended(_) => self.default_border_width(),
        }
    }

    pub fn window_border_width(&self, surface: &WlSurface) -> i32 {
        let applied = asciiwm::config::applied_rule(surface);
        let mode = asciiwm::config::effective_decoration_mode(
            applied.as_ref().and_then(|r| r.decoration.as_ref()),
            &self.config.decorations.default_mode,
        );
        asciiwm::config::effective_border_width(applied.as_ref(), mode, &self.config.decorations)
    }

    pub fn window_visual_center(&self, window: &Window) -> Option<Point<f64, Logical>> {
        let loc = self.stage.position_of(window)?;
        let size = configured_window_size(window);
        let bar = self.window_ssd_bar(window) as f64;
        Some(visual_frame_center(loc, size, bar))
    }
}

pub(crate) fn visual_frame_center(
    loc: CanvasLoc,
    size: Size<i32, Logical>,
    bar: f64,
) -> Point<f64, Logical> {
    Point::from((
        loc.x() + size.w as f64 / 2.0,
        loc.y() - bar + (size.h as f64 + bar) / 2.0,
    ))
}

pub(crate) fn configured_window_size(window: &Window) -> Size<i32, Logical> {
    window
        .toplevel()
        .and_then(|toplevel| toplevel.with_pending_state(|state| state.size))
        .filter(|size| size.w > 0 && size.h > 0)
        .unwrap_or_else(|| window.geometry().size)
}

pub(crate) fn answered_configured_size(window: &Window) -> bool {
    let answered = window
        .toplevel()
        .and_then(|t| t.with_committed_state(|state| state.and_then(|s| s.size)));
    answered == Some(configured_window_size(window))
}

pub(crate) fn frame_loc_for_center(
    center: Point<f64, Logical>,
    size: Size<i32, Logical>,
    bar: i32,
) -> CanvasLoc {
    let total_h = size.h + bar;
    CanvasLoc::truncated(Point::from((
        center.x - size.w as f64 / 2.0,
        center.y - total_h as f64 / 2.0,
    ))) + Point::from((0, bar))
}
