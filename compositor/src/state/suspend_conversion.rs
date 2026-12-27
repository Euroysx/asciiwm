use std::rc::Rc;
use std::time::{Duration, Instant};

use smithay::desktop::Window;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Point, SERIAL_COUNTER, Size};
use smithay::wayland::compositor::{BufferAssignment, SurfaceAttributes, with_states};
use smithay::wayland::seat::WaylandFocus;

use asciiwm::canvas::{CanvasLoc, CanvasRect};
use asciiwm::desktop_entry::{AppIdentity, DesktopEntryCache};
use asciiwm::window_ext::WindowExt;

use crate::decorations::DecorationKey;
use crate::state::{AsciiWm, RelaunchCommand, StageWindow, SuspendedId, SuspendedWindow};
use crate::surface_tree::focus_belongs_to_toplevel;

pub struct SuspendMark {
    pub identity: AppIdentity,
    pub rect: CanvasRect,
    pub deadline: Instant,
}

pub struct UnmapSnapshot {
    pub app_id: String,
    pub title: String,
    pub is_widget: bool,
    pub has_parent: bool,
    pub is_modal: bool,
    pub rect: CanvasRect,
    pub csd: bool,
}

pub(crate) const MARK_TTL: Duration = Duration::from_secs(10);

impl AsciiWm {
    pub fn focused_fullscreen_restore_rect(&self) -> Option<CanvasRect> {
        self.fullscreen_restore_rect(&self.focused_window()?)
    }

    pub fn fullscreen_restore_rect(&self, window: &Window) -> Option<CanvasRect> {
        let output = window
            .wl_surface()
            .and_then(|s| self.find_fullscreen_output_for_surface(&s))?;
        let entry = self.stage.fullscreen_on(&output.name())?;
        Some(CanvasRect::new(entry.saved_location, entry.saved_size))
    }

    pub fn suspend_focused_window(&mut self, restore_rect: Option<CanvasRect>) {
        let Some(window) = self.focused_window() else {
            return;
        };
        self.suspend_window(&window, restore_rect);
    }

    pub fn suspend_window(&mut self, window: &Window, restore_rect: Option<CanvasRect>) {
        if window.is_widget() || window.parent_surface().is_some() || window.is_modal() {
            return;
        }
        if let Some(output) = window
            .wl_surface()
            .and_then(|s| self.find_fullscreen_output_for_surface(&s))
        {
            self.exit_fullscreen_on(&output);
        }
        if self.is_pinned(window) {
            self.unpin_to_canvas(window);
        }
        let Some(surface) = window.wl_surface().map(|s| s.into_owned()) else {
            return;
        };
        let app_id = window.app_id_or_class().unwrap_or_default();
        let Some(identity) = self.standin_identity(&app_id, window) else {
            tracing::info!(
                "suspend-window: '{app_id}' resolves to no .desktop entry and has no relaunch \
                 command (or no app_id); closing normally"
            );
            self.mark_real_close(window);
            window.send_close();
            return;
        };

        let rect = restore_rect.unwrap_or_else(|| {
            let loc = self.stage.position_of(window).unwrap_or_default();
            CanvasRect::new(loc, window.geometry().size)
        });
        self.suspend_marks.insert(
            surface.id(),
            SuspendMark {
                identity,
                rect,
                deadline: Instant::now() + MARK_TTL,
            },
        );
        window.send_close();
    }

    fn unpin_to_canvas(&mut self, window: &Window) {
        let Some(site) = self.stage.take_pin(window) else {
            return;
        };
        let Some(output) = self.output_by_name(&site.output) else {
            return;
        };
        let (camera, zoom) = {
            let os = crate::state::output_state(&output);
            (os.camera, os.zoom)
        };
        let canvas = CanvasLoc::rounded(
            asciiwm::canvas::screen_to_canvas(
                asciiwm::canvas::ScreenPos(site.screen_pos.to_f64()),
                camera,
                zoom,
            )
            .0,
        );
        self.map_window(window.clone(), canvas, false);
    }

    pub fn mark_real_close(&mut self, window: &Window) {
        if let Some(surface) = window.wl_surface() {
            self.mark_real_close_surface(&surface);
        }
    }

    pub fn mark_real_close_surface(&mut self, surface: &WlSurface) {
        self.real_close_marks
            .insert(surface.id(), Instant::now() + MARK_TTL);
    }

    pub fn capture_unmap_snapshot(&mut self, surface: &WlSurface) {
        enum Change {
            Unmap,
            Remap,
            Other,
        }
        let change = with_states(surface, |states| {
            match states
                .cached_state
                .get::<SurfaceAttributes>()
                .pending()
                .buffer
            {
                Some(BufferAssignment::Removed) => Change::Unmap,
                Some(BufferAssignment::NewBuffer(_)) => Change::Remap,
                None => Change::Other,
            }
        });
        match change {
            Change::Unmap => {}
            Change::Remap => {
                self.unmap_snapshots.remove(&surface.id());
                return;
            }
            Change::Other => return,
        }

        let Some(window) = self.window_for_surface(surface) else {
            return;
        };
        let live = window.geometry().size;
        if live.w <= 0 || live.h <= 0 {
            return;
        }
        let csd = self.surface_is_csd(surface);
        let rect = self.markless_suspend_rect(&window, surface);
        self.unmap_snapshots.insert(
            surface.id(),
            UnmapSnapshot {
                app_id: window.app_id_or_class().unwrap_or_default(),
                title: window.window_title().unwrap_or_default(),
                is_widget: window.is_widget(),
                has_parent: window.parent_surface().is_some(),
                is_modal: window.is_modal(),
                rect,
                csd,
            },
        );
    }

    pub fn resolve_identity(&mut self, app_id: &str) -> Option<AppIdentity> {
        let cache = self.desktop_entry_cache.get_or_insert_with(|| {
            tracing::info!(
                "desktop-entry cache used before warm completed; building synchronously"
            );
            DesktopEntryCache::from_env()
        });
        cache.refresh();
        cache.resolve(app_id)
    }

    pub(crate) fn standin_identity(
        &mut self,
        app_id: &str,
        window: &Window,
    ) -> Option<AppIdentity> {
        self.resolve_identity(app_id).or_else(|| {
            (!app_id.is_empty() && RelaunchCommand::get(window).is_some()).then(|| AppIdentity {
                app_id: app_id.to_string(),
                desktop_id: app_id.to_string(),
                display_name: app_id.to_string(),
            })
        })
    }

    fn resolve_suspend_on_close(&self, app_id: &str, title: &str) -> bool {
        self.config
            .resolve_window_rules(app_id, title)
            .and_then(|r| r.suspend_on_close)
            .unwrap_or(self.config.session.suspend_on_close)
    }

    pub fn resolve_suspend_conversion(
        &mut self,
        surface: &WlSurface,
        window: &Window,
        fullscreen_restore_rect: Option<CanvasRect>,
    ) -> Option<SuspendConversion> {
        let now = Instant::now();
        let real_close_deadline = self
            .real_close_marks
            .remove(&surface.id())
            .filter(|deadline| *deadline > now);
        let suspend_mark = self
            .suspend_marks
            .remove(&surface.id())
            .filter(|mark| mark.deadline > now);
        let snapshot = self.unmap_snapshots.remove(&surface.id());
        if let Some(real) = real_close_deadline
            && suspend_mark
                .as_ref()
                .is_none_or(|mark| mark.deadline < real)
        {
            return None;
        }
        let csd = snapshot
            .as_ref()
            .map(|s| s.csd)
            .unwrap_or_else(|| self.surface_is_csd(surface));
        if let Some(mark) = suspend_mark {
            return Some(SuspendConversion {
                identity: mark.identity,
                rect: mark.rect,
                csd,
            });
        }
        if self.queues_geometry_request(surface) {
            return None;
        }
        if self.is_young(window) {
            return None;
        }
        if self.place_behind(window).is_some() {
            return None;
        }

        let (is_widget, has_parent, is_modal, app_id, title) = match &snapshot {
            Some(s) => (
                s.is_widget,
                s.has_parent,
                s.is_modal,
                s.app_id.clone(),
                s.title.clone(),
            ),
            None => (
                window.is_widget(),
                window.parent_surface().is_some(),
                window.is_modal(),
                window.app_id_or_class().unwrap_or_default(),
                window.window_title().unwrap_or_default(),
            ),
        };
        if is_widget || has_parent || is_modal {
            return None;
        }
        if !self.resolve_suspend_on_close(&app_id, &title) {
            return None;
        }
        let identity = self.standin_identity(&app_id, window)?;
        let rect = fullscreen_restore_rect
            .or_else(|| snapshot.as_ref().map(|s| s.rect))
            .unwrap_or_else(|| self.markless_suspend_rect(window, surface));
        Some(SuspendConversion {
            identity,
            rect,
            csd,
        })
    }

    fn markless_suspend_rect(&self, window: &Window, surface: &WlSurface) -> CanvasRect {
        let loc = self.stage.position_of(window).unwrap_or_default();
        let live = window.geometry().size;

        let stable = self.stable_snap_rects.get(&surface.id()).map(|r| {
            let bar = self.window_ssd_bar(window);
            let bw = self.window_border_width(surface);
            Size::from((
                (r.x_high - r.x_low) as i32 - 2 * bw,
                (r.y_high - r.y_low) as i32 - bar - 2 * bw,
            ))
        });

        let size = match stable {
            Some(stable) if live.w < stable.w || live.h < stable.h => stable,
            Some(_) => live,
            None => self
                .stage
                .restore_size(window)
                .filter(|s| s.w > 0 && s.h > 0)
                .unwrap_or(live),
        };
        CanvasRect::new(loc, size)
    }

    pub(crate) fn surface_is_csd(&self, surface: &WlSurface) -> bool {
        !self
            .decorations
            .contains_key(&DecorationKey::Surface(surface.id()))
    }

    pub(crate) fn standin_body_rect(&self, rect: CanvasRect, csd: bool) -> CanvasRect {
        let body = if csd {
            let bar = self.config.decorations.title_bar_height;
            CanvasRect::new(
                rect.loc + Point::from((0, bar)),
                Size::from((rect.size.w, (rect.size.h - bar).max(1))),
            )
        } else {
            rect
        };
        let max = crate::grabs::SizeConstraints::for_suspended(self.suspended_chrome()).max;
        CanvasRect::new(
            body.loc,
            Size::from((body.size.w.min(max.w), body.size.h.min(max.h))),
        )
    }

    pub fn convert_to_suspended(
        &mut self,
        window: &Window,
        surface: &WlSurface,
        conv: SuspendConversion,
    ) {
        let was_focused = self
            .window_focus_surface()
            .is_some_and(|t| focus_belongs_to_toplevel(&t.0, surface));

        if let Some(id) = self.stage.id_of(window) {
            self.window_animations.remove(id);
            self.drop_resize_crossfade(id);
        }

        let sid = SuspendedId(self.next_suspended_id);
        self.next_suspended_id += 1;
        let body = self.standin_body_rect(conv.rect, conv.csd);
        let suspended = Rc::new(SuspendedWindow::new(
            sid,
            body.size,
            conv.identity,
            asciiwm::session::Origin::Explicit,
            conv.csd,
        ));
        *suspended.relaunch_command.borrow_mut() = RelaunchCommand::get(window);
        let new_element = StageWindow::Suspended(suspended);

        self.stage.convert(window, new_element, body.loc);

        if was_focused {
            let serial = SERIAL_COUNTER.next_serial();
            self.set_suspended_focus(sid, serial);
        }

        self.session_store_mark_dirty();
    }

    pub fn sweep_marks(&mut self, now: Instant) {
        self.suspend_marks.retain(|_, mark| mark.deadline > now);
        self.real_close_marks.retain(|_, deadline| *deadline > now);
    }

    pub fn warm_desktop_entry_cache(&mut self) {
        use smithay::reexports::calloop::ping::make_ping;
        use std::sync::{Arc, Mutex};

        let slot: Arc<Mutex<Option<DesktopEntryCache>>> = Arc::new(Mutex::new(None));
        let (ready_ping, ready_source) = match make_ping() {
            Ok(pair) => pair,
            Err(err) => {
                tracing::warn!("failed to create desktop-entry warm ping: {err}");
                return;
            }
        };
        let slot_for_handler = slot.clone();
        let inserted =
            self.loop_handle
                .insert_source(ready_source, move |_, _, data: &mut AsciiWm| {
                    if let Some(cache) = slot_for_handler.lock().unwrap().take()
                        && data.desktop_entry_cache.is_none()
                    {
                        data.desktop_entry_cache = Some(cache);
                    }
                });
        if let Err(err) = inserted {
            tracing::warn!("failed to insert desktop-entry warm ping source: {err}");
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("asciiwm-desktop-entry-warm".into())
            .spawn(move || {
                *slot.lock().unwrap() = Some(DesktopEntryCache::from_env());
                ready_ping.ping();
            });
        if let Err(err) = spawned {
            tracing::warn!("failed to spawn desktop-entry warm thread: {err}");
        }
    }
}

pub struct SuspendConversion {
    pub identity: AppIdentity,
    pub rect: CanvasRect,
    pub csd: bool,
}
