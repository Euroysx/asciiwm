use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use smithay::desktop::Window;
use smithay::output::Output;
use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Size};
use smithay::wayland::seat::WaylandFocus;

use asciiwm::canvas::{
    CanvasLoc, CanvasRect, Chrome, ScreenPos, content_to_rule, rule_to_internal, screen_to_canvas,
};
use asciiwm::config::RestoreWindows;
use asciiwm::desktop_entry::AppIdentity;
use asciiwm::session::{self, Origin, SessionEntry, SessionEnvelope, SessionOutput};
use asciiwm::stage::ElementId;
use asciiwm::window_ext::WindowExt;

use super::persistence::viewport_moved;
use super::{
    AUTO_PLACE_CLUSTER_THRESHOLD, AsciiWm, RelaunchCommand, StageWindow, SuspendedId,
    SuspendedWindow, output_state,
};

pub(crate) const WRITE_DEBOUNCE: Duration = Duration::from_secs(1);

pub(crate) const CAMERA_WRITE_DEBOUNCE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraSeed {
    Camera(Point<f64, Logical>),
    Center { x: f64, y: f64 },
}

impl CameraSeed {
    pub fn resolve(self, zoom: f64, logical: Size<i32, Logical>) -> Point<f64, Logical> {
        match self {
            CameraSeed::Camera(camera) => camera,
            CameraSeed::Center { x, y } => asciiwm::canvas::camera_for_center(x, y, zoom, logical),
        }
    }

    pub fn resolve_rezoomed(
        self,
        saved_zoom: f64,
        zoom: f64,
        logical: Size<i32, Logical>,
    ) -> Point<f64, Logical> {
        match self {
            CameraSeed::Camera(camera) if zoom != saved_zoom => {
                let (w, h) = (logical.w as f64 / 2.0, logical.h as f64 / 2.0);
                Point::from((
                    camera.x + w / saved_zoom - w / zoom,
                    camera.y + h / saved_zoom - h / zoom,
                ))
            }
            _ => self.resolve(zoom, logical),
        }
    }
}

#[derive(Default)]
pub struct SessionStore {
    pub path: Option<PathBuf>,
    pub(crate) carried_forward: Vec<SessionEntry>,
    pub(crate) durable_cameras: HashMap<String, (Point<f64, Logical>, f64)>,
    pub(crate) durable_bookmarks: BTreeMap<String, [f64; 2]>,
    pub(crate) restore_focus: Option<SuspendedId>,
    pub(crate) startup_relaunches: Vec<SuspendedId>,
    pub(crate) startup_relaunches_begun: bool,
    last_seen_cameras: HashMap<String, (Point<f64, Logical>, f64)>,
    dirty: bool,
    timer: Option<RegistrationToken>,
    deadline: Option<Instant>,
    last_saved: SavedWindows,
}

type SavedWindows = BTreeMap<ElementId, Option<SuspendedId>>;

impl AsciiWm {
    pub fn load_session(&mut self) {
        let Some(path) = self.session_store.path.clone() else {
            return;
        };
        let envelope = session::read(&path);
        self.session_store.durable_cameras = envelope
            .outputs
            .iter()
            .filter(|(_, o)| valid_camera_seed(Point::from((o.camera[0], o.camera[1])), o.zoom))
            .map(|(name, o)| {
                (
                    name.clone(),
                    (Point::from((o.camera[0], o.camera[1])), o.zoom),
                )
            })
            .collect();
        let chrome = self.suspended_chrome();
        let entries: Vec<SessionEntry> = envelope
            .entries
            .into_iter()
            .filter(valid_entry_geometry)
            .map(clean_relaunch_command)
            .map(|entry| {
                if envelope.version == 1 {
                    body_entry_to_frame(entry, chrome)
                } else {
                    entry
                }
            })
            .collect();
        let (materialize, carried) = session::partition_for_restore(entries, |e| {
            self.resolve_restore_windows_for_record(&e.app_id)
                .restores()
        });
        self.session_store.carried_forward = carried;
        for entry in materialize {
            let held_focus = entry.focused;
            let relaunch = entry.origin == Origin::Quit
                && self.resolve_restore_windows_for_record(&entry.app_id)
                    == RestoreWindows::Relaunch;
            let sid = self.materialize_entry(entry);
            if let Some(id) = self
                .find_suspended(sid)
                .and_then(|s| self.stage.id_of(&StageWindow::Suspended(s)))
            {
                self.session_store.last_saved.insert(id, Some(sid));
            }
            if relaunch {
                self.session_store.startup_relaunches.push(sid);
            }
            if held_focus {
                self.session_store.restore_focus = Some(sid);
            }
        }
        self.session_store.durable_bookmarks = bounded_bookmarks(envelope.bookmarks);
        if self.config.session.restore_bookmarks {
            let overlay = self.session_store.durable_bookmarks.clone();
            for (name, value) in overlay {
                self.bookmarks.insert(name, value);
            }
        }
    }

    fn materialize_entry(&mut self, entry: SessionEntry) -> SuspendedId {
        let chrome = self.suspended_chrome();
        let frame = Size::from((entry.size[0], entry.size[1]));
        let size = chrome.content_size(frame);
        let loc = chrome.content_loc(rule_to_internal(
            entry.position[0],
            entry.position[1],
            frame,
        ));
        let sid = SuspendedId(self.next_suspended_id);
        self.next_suspended_id += 1;
        let identity = AppIdentity {
            app_id: entry.app_id,
            desktop_id: entry.desktop_id,
            display_name: entry.display_name,
        };
        let s = Rc::new(SuspendedWindow::new(
            sid,
            size,
            identity,
            entry.origin,
            entry.csd,
        ));
        *s.relaunch_command.borrow_mut() = entry
            .relaunch_command
            .and_then(|argv| RelaunchCommand::new(argv, entry.relaunch_label));
        self.map_window(StageWindow::Suspended(s), loc, false);
        sid
    }

    pub fn apply_restored_focus(&mut self) {
        let Some(id) = self.session_store.restore_focus else {
            return;
        };
        let Some(standin) = self.find_suspended(id) else {
            self.session_store.restore_focus = None;
            return;
        };
        let app_id = standin.identity.app_id.clone();
        let element = StageWindow::Suspended(standin);
        let visible = self.space.outputs().any(|output| {
            self.window_visible_at_least_on(&element, output, AUTO_PLACE_CLUSTER_THRESHOLD)
        });
        if !visible {
            tracing::debug!("restored focus for {app_id} deferred: its stand-in is off screen");
            return;
        }
        self.session_store.restore_focus = None;
        self.set_suspended_focus(id, SERIAL_COUNTER.next_serial());
    }

    pub fn start_restored_relaunches(&mut self) {
        self.session_store.startup_relaunches_begun = true;
        self.advance_startup_relaunches();
    }

    pub(crate) fn advance_startup_relaunches(&mut self) {
        if !self.session_store.startup_relaunches_begun {
            return;
        }
        let queue = std::mem::take(&mut self.session_store.startup_relaunches);
        let mut waiting = Vec::new();
        for id in queue {
            let Some(standin) = self.find_suspended(id) else {
                continue;
            };
            let app_pending = self.pending_relaunches.iter().any(|(&pending, p)| {
                !p.held
                    && self
                        .find_suspended(pending)
                        .is_some_and(|s| s.identity.app_id == standin.identity.app_id)
            });
            if app_pending {
                waiting.push(id);
                continue;
            }
            self.relaunch_at_startup(id);
        }
        self.session_store.startup_relaunches = waiting;
    }

    pub fn saved_camera_state(&self) -> HashMap<String, (CameraSeed, f64)> {
        self.saved_camera_state_over(super::read_all_per_output_state())
    }

    pub(crate) fn saved_camera_state_over(
        &self,
        runtime: HashMap<String, (CameraSeed, f64)>,
    ) -> HashMap<String, (CameraSeed, f64)> {
        let durable = if self.config.session.restore_camera {
            self.session_store
                .durable_cameras
                .iter()
                .map(|(name, &(cam, zoom))| (name.clone(), (CameraSeed::Camera(cam), zoom)))
                .collect()
        } else {
            HashMap::new()
        };
        merge_saved_cameras(durable, runtime)
    }

    #[cfg(test)]
    pub fn session_store_write_now(&mut self) {
        if self.session_store.path.is_none() {
            return;
        }
        self.session_store_cancel_debounce();
        self.session_store_flush();
    }

    pub(crate) fn session_store_cancel_debounce(&mut self) {
        self.session_store.deadline = None;
        if let Some(token) = self.session_store.timer.take() {
            self.loop_handle.remove(token);
        }
    }

    #[cfg(test)]
    pub(crate) fn session_store_dirty(&self) -> bool {
        self.session_store.dirty
    }

    pub fn session_store_mark_dirty(&mut self) {
        self.session_store_mark_dirty_after(WRITE_DEBOUNCE);
    }

    fn session_store_mark_dirty_after(&mut self, delay: Duration) {
        if self.session_store.path.is_none() {
            return;
        }
        self.session_store.dirty = true;
        let deadline = Instant::now() + delay;
        if self.session_store.timer.is_some()
            && self
                .session_store
                .deadline
                .is_some_and(|armed| armed <= deadline)
        {
            return;
        }
        self.session_store_cancel_debounce();
        let timer = Timer::from_duration(delay);
        self.session_store.timer = self
            .loop_handle
            .insert_source(timer, |_, _, data: &mut AsciiWm| {
                data.session_store.timer = None;
                data.session_store.deadline = None;
                if data.session_store.dirty {
                    data.session_store_flush();
                }
                TimeoutAction::Drop
            })
            .ok();
        self.session_store.deadline = self.session_store.timer.is_some().then_some(deadline);
    }

    #[cfg(test)]
    pub(crate) fn session_store_debounce_remaining(&self) -> Option<Duration> {
        self.session_store
            .deadline
            .map(|at| at.saturating_duration_since(Instant::now()))
    }

    pub fn session_store_watch_cameras(&mut self) {
        if self.session_store.path.is_none() {
            return;
        }
        let live: Vec<(String, Point<f64, Logical>, f64)> = self
            .space
            .outputs()
            .map(|output| {
                let (camera, zoom) = saved_view(output);
                (output.name(), camera, zoom)
            })
            .collect();
        self.session_store
            .last_seen_cameras
            .retain(|name, _| live.iter().any(|(live_name, ..)| live_name == name));

        let mut moved = false;
        for (name, camera, zoom) in live {
            let seen = self.session_store.last_seen_cameras.get(&name).copied();
            if seen.is_some_and(|baseline| !viewport_moved(baseline, (camera, zoom))) {
                continue;
            }
            moved |= seen.is_some();
            self.session_store
                .last_seen_cameras
                .insert(name, (camera, zoom));
        }
        if moved {
            self.session_store_mark_dirty_after(CAMERA_WRITE_DEBOUNCE);
        }
    }

    fn session_store_flush(&mut self) {
        self.session_store.dirty = false;
        if self.session_store.path.is_some() {
            let (envelope, saving) = self.build_session_envelope(true);
            self.write_session(&envelope, saving);
        }
    }

    pub(crate) fn quit_saving_session(&mut self) {
        self.session_store_watch_cameras();
        self.session_store_cancel_debounce();
        if self.session_store.path.is_some() && self.session_store.dirty {
            let (envelope, saving) = self.build_session_envelope(true);
            let last_saved = &self.session_store.last_saved;
            let held_back = if last_saved.keys().any(|id| !saving.contains_key(id)) {
                Some("a saved window has gone since the last write")
            } else if saving
                .iter()
                .any(|(id, standin)| standin.is_some() && last_saved.get(id) != Some(standin))
            {
                Some("a window has turned into a new stand-in since the last write")
            } else if !self.pending_recenter.is_empty() {
                Some("a client has not answered the size a fullscreen, fit or fill exit sent")
            } else {
                None
            };
            match held_back {
                None => {
                    self.session_store.dirty = false;
                    self.write_session(&envelope, saving);
                }
                Some(reason) => {
                    tracing::info!("quit: pending session write dropped, {reason}");
                }
            }
        }
        self.loop_signal.stop();
    }

    fn write_session(&mut self, envelope: &SessionEnvelope, saving: SavedWindows) {
        let Some(path) = self.session_store.path.clone() else {
            return;
        };
        match session::write(&path, envelope, false) {
            Ok(()) => self.session_store.last_saved = saving,
            Err(err) => tracing::warn!("failed to write durable session store: {err}"),
        }
    }

    fn build_session_envelope(&mut self, include_live: bool) -> (SessionEnvelope, SavedWindows) {
        let mut next_live_id = self.next_suspended_id;
        let windows: Vec<StageWindow> = self.stage.windows().cloned().collect();
        let focused = self
            .focused_anchor_element()
            .map(|a| a.client().and_then(|w| self.place_behind(w)).unwrap_or(a));
        if focused.is_some() {
            self.session_store.restore_focus = None;
        }
        let pending_focus = self.session_store.restore_focus;
        let saved_live: Vec<Option<(Window, AppIdentity)>> = windows
            .iter()
            .map(|w| {
                if include_live {
                    self.saved_live_window(w)
                } else {
                    None
                }
            })
            .collect();
        #[allow(clippy::mutable_key_type)]
        let mut offsets: HashMap<StageWindow, Point<i32, Logical>> = HashMap::new();
        #[allow(clippy::mutable_key_type)]
        let mut opened_csd: HashMap<StageWindow, bool> = HashMap::new();
        if include_live {
            let mut layout = self.all_windows_with_snap_rects();
            for (window, saved) in windows.iter().zip(&saved_live) {
                let Some((client, _)) = saved else {
                    continue;
                };
                let (loc, size) = self.live_window_rect(client);
                let loc = loc + offsets.get(window).copied().unwrap_or_default();
                let Some(undo) = self.decoration_undo_plan(client, CanvasRect::new(loc, size))
                else {
                    continue;
                };
                for (element, shift) in
                    self.cluster_shift_plan(client, undo.worn, undo.opened, &mut layout)
                {
                    *offsets.entry(element).or_default() += shift;
                }
                opened_csd.insert(window.clone(), undo.csd);
            }
        }
        let offset = |w: &StageWindow| offsets.get(w).copied().unwrap_or_default();
        let mut tail: Vec<SessionEntry> = Vec::new();
        let mut live_counts: HashMap<String, usize> = HashMap::new();
        let mut saving = SavedWindows::new();
        for (window, saved) in windows.iter().zip(saved_live) {
            let has_focus = focused.as_ref() == Some(window);
            let id = self.stage.id_of(window);
            if let Some(s) = window.suspended() {
                let loc = self.stage.position_of(window).unwrap_or_default() + offset(window);
                let mut entry = suspended_entry(s, loc, self.suspended_chrome());
                if self.has_front_window(s.id)
                    && self
                        .resolve_restore_windows_for_record(&entry.app_id)
                        .restores()
                {
                    entry.origin = Origin::Quit;
                }
                entry.focused = has_focus || pending_focus == Some(s.id);
                tail.push(entry);
                saving.extend(id.map(|id| (id, Some(s.id))));
            } else if let Some((client, identity)) = saved {
                let mut entry = self.live_window_entry(
                    &client,
                    identity,
                    &mut next_live_id,
                    offset(window),
                    opened_csd.get(window).copied(),
                );
                entry.focused = has_focus;
                *live_counts.entry(entry.app_id.clone()).or_default() += 1;
                tail.push(entry);
                saving.extend(id.map(|id| (id, None)));
            }
        }

        let mut entries: Vec<SessionEntry> = Vec::new();
        for carried in &self.session_store.carried_forward {
            if include_live
                && carried.origin == Origin::Quit
                && let Some(remaining) = live_counts.get_mut(&carried.app_id)
                && *remaining > 0
            {
                *remaining -= 1;
                continue;
            }
            let mut entry = carried.clone();
            entry.focused = false;
            entries.push(entry);
        }
        entries.extend(tail);

        let envelope = SessionEnvelope {
            version: session::VERSION,
            saved_at: now_unix(),
            entries,
            outputs: self.per_output_cameras(),
            bookmarks: if self.config.session.restore_bookmarks {
                self.bookmarks.clone()
            } else {
                self.session_store.durable_bookmarks.clone()
            },
        };
        (envelope, saving)
    }

    fn resolve_restore_windows(&self, app_id: &str, title: &str) -> RestoreWindows {
        self.config
            .resolve_window_rules(app_id, title)
            .and_then(|r| r.restore_windows)
            .unwrap_or(self.config.session.restore_windows)
    }

    fn resolve_restore_windows_for_record(&self, app_id: &str) -> RestoreWindows {
        self.config
            .window_rules
            .iter()
            .rev()
            .filter(|rule| rule.app_id.as_ref().is_some_and(|p| p.matches(app_id)))
            .find_map(|rule| rule.restore_windows)
            .unwrap_or(self.config.session.restore_windows)
    }

    fn saved_live_window(&mut self, window: &StageWindow) -> Option<(Window, AppIdentity)> {
        let client = window.client()?.clone();
        if window.is_widget() || window.parent_surface().is_some() || window.is_modal() {
            return None;
        }
        if self.place_behind(&client).is_some() {
            return None;
        }
        if client
            .wl_surface()
            .is_some_and(|surface| self.queues_geometry_request(&surface))
        {
            return None;
        }
        let app_id = window.app_id_or_class().unwrap_or_default();
        let title = window.window_title().unwrap_or_default();
        if !self.resolve_restore_windows(&app_id, &title).restores() {
            return None;
        }
        let identity = self.standin_identity(&app_id, &client)?;
        Some((client, identity))
    }

    fn live_window_entry(
        &self,
        client: &Window,
        identity: AppIdentity,
        next_id: &mut u64,
        offset: Point<i32, Logical>,
        csd: Option<bool>,
    ) -> SessionEntry {
        let csd =
            csd.unwrap_or_else(|| client.wl_surface().is_none_or(|s| self.surface_is_csd(&s)));
        let (loc, size) = self.live_window_rect(client);
        let body = self.standin_body_rect(CanvasRect::new(loc + offset, size), csd);
        let chrome = self.suspended_chrome();
        let frame = chrome.frame_size(body.size);
        let (x, y) = content_to_rule(body.loc, body.size, chrome);
        let (relaunch_command, relaunch_label) = relaunch_fields(RelaunchCommand::get(client));
        let id = *next_id;
        *next_id += 1;
        SessionEntry {
            id,
            app_id: identity.app_id,
            desktop_id: identity.desktop_id,
            display_name: identity.display_name,
            position: [x, y],
            size: [frame.w, frame.h],
            origin: Origin::Quit,
            csd,
            focused: false,
            relaunch_command,
            relaunch_label,
        }
    }

    fn live_window_rect(&self, window: &Window) -> (CanvasLoc, Size<i32, Logical>) {
        if let Some(output) = window
            .wl_surface()
            .and_then(|s| self.find_fullscreen_output_for_surface(&s))
            && let Some(entry) = self.stage.fullscreen_on(&output.name())
        {
            return (entry.saved_location, entry.saved_size);
        }
        if let Some(site) = self.stage.pin_of(window).cloned()
            && let Some(output) = self.output_by_name(&site.output)
        {
            let (camera, zoom) = saved_view(&output);
            let canvas = CanvasLoc::rounded(
                screen_to_canvas(ScreenPos(site.screen_pos.to_f64()), camera, zoom).0,
            );
            return (canvas, window.geometry().size);
        }
        let loc = self.stage.position_of(window).unwrap_or_default();
        (loc, window.geometry().size)
    }

    fn per_output_cameras(&self) -> BTreeMap<String, SessionOutput> {
        let mut outputs = BTreeMap::new();
        for output in self.space.outputs() {
            let (camera, zoom) = saved_view(output);
            outputs.insert(
                output.name(),
                SessionOutput {
                    camera: [camera.x, camera.y],
                    zoom,
                },
            );
        }
        for (name, (cam, zoom)) in &self.session_store.durable_cameras {
            outputs.entry(name.clone()).or_insert(SessionOutput {
                camera: [cam.x, cam.y],
                zoom: *zoom,
            });
        }
        outputs
    }
}

fn saved_view(output: &Output) -> (Point<f64, Logical>, f64) {
    let os = output_state(output);
    os.fullscreen_return
        .as_ref()
        .map_or((os.camera, os.zoom), |ret| (ret.camera, ret.zoom))
}

fn suspended_entry(s: &SuspendedWindow, loc: CanvasLoc, chrome: Chrome) -> SessionEntry {
    let max = crate::grabs::SizeConstraints::for_suspended(chrome).max;
    let size = s.size.get();
    let size = Size::from((size.w.min(max.w), size.h.min(max.h)));
    let frame = chrome.frame_size(size);
    let (x, y) = content_to_rule(loc, size, chrome);
    let (relaunch_command, relaunch_label) = relaunch_fields(s.relaunch_command.borrow().clone());
    SessionEntry {
        id: s.id.0,
        app_id: s.identity.app_id.clone(),
        desktop_id: s.identity.desktop_id.clone(),
        display_name: s.identity.display_name.clone(),
        position: [x, y],
        size: [frame.w, frame.h],
        origin: s.origin,
        csd: s.csd,
        focused: false,
        relaunch_command,
        relaunch_label,
    }
}

fn relaunch_fields(command: Option<RelaunchCommand>) -> (Option<Vec<String>>, Option<String>) {
    command.map_or((None, None), |command| {
        (
            Some(command.argv().to_vec()),
            command.label().map(String::from),
        )
    })
}

fn merge_saved_cameras(
    mut durable: HashMap<String, (CameraSeed, f64)>,
    runtime: HashMap<String, (CameraSeed, f64)>,
) -> HashMap<String, (CameraSeed, f64)> {
    durable.extend(runtime);
    durable
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn body_entry_to_frame(mut entry: SessionEntry, chrome: Chrome) -> SessionEntry {
    let body = Size::from((entry.size[0], entry.size[1]));
    let loc = rule_to_internal(entry.position[0], entry.position[1], body);
    let frame = chrome.frame_size(body);
    let (x, y) = content_to_rule(loc, body, chrome);
    entry.position = [x, y];
    entry.size = [frame.w, frame.h];
    entry
}

fn valid_entry_geometry(entry: &SessionEntry) -> bool {
    let sizes = 1..=crate::decorations::MAX_BUFFER_EXTENT;
    let [w, h] = entry.size;
    let [x, y] = entry.position;
    let ok = sizes.contains(&w)
        && sizes.contains(&h)
        && (-POSITION_LIMIT..=POSITION_LIMIT).contains(&x)
        && (-POSITION_LIMIT..=POSITION_LIMIT).contains(&y);
    if !ok {
        tracing::warn!(
            "session store: dropping '{}' with out-of-range geometry (size {w}x{h}, pos {x},{y})",
            entry.app_id
        );
    }
    ok
}

fn clean_relaunch_command(mut entry: SessionEntry) -> SessionEntry {
    let label = entry.relaunch_label.take();
    let command = entry.relaunch_command.take().and_then(|argv| {
        let command = RelaunchCommand::new(argv, label);
        if command.is_none() {
            tracing::warn!(
                "session store: ignoring the empty relaunch command of '{}'",
                entry.app_id
            );
        }
        command
    });
    (entry.relaunch_command, entry.relaunch_label) = relaunch_fields(command);
    entry
}

pub(crate) use asciiwm::canvas::{CAMERA_LIMIT, POSITION_LIMIT};

pub(crate) fn valid_camera_seed(camera: Point<f64, Logical>, zoom: f64) -> bool {
    within_window_range(camera.x, camera.y)
        && zoom.is_finite()
        && (asciiwm::canvas::MIN_ZOOM_FLOOR..=asciiwm::canvas::ZOOM_MAX_LIMIT).contains(&zoom)
}

pub(crate) fn valid_canvas_point(x: f64, y: f64) -> bool {
    x.is_finite() && y.is_finite() && x.abs() <= CAMERA_LIMIT && y.abs() <= CAMERA_LIMIT
}

pub(crate) fn within_window_range(x: f64, y: f64) -> bool {
    let limit = POSITION_LIMIT as f64;
    x.is_finite() && y.is_finite() && x.abs() <= limit && y.abs() <= limit
}

pub(crate) const MAX_BOOKMARKS: usize = 256;
pub(crate) const MAX_BOOKMARK_NAME: usize = 256;

fn bookmark_problem(name: &str, [x, y]: [f64; 2]) -> Option<String> {
    if name.len() > MAX_BOOKMARK_NAME {
        return Some(format!(
            "bookmark names are at most {MAX_BOOKMARK_NAME} bytes"
        ));
    }
    if !x.is_finite() || !y.is_finite() {
        return Some("bookmark coordinates must be finite".to_string());
    }
    if !valid_canvas_point(x, y) {
        return Some(format!(
            "bookmark coordinates must be within ±{CAMERA_LIMIT:e}"
        ));
    }
    None
}

fn bounded_bookmarks(saved: BTreeMap<String, [f64; 2]>) -> BTreeMap<String, [f64; 2]> {
    let total = saved.len();
    let kept: BTreeMap<_, _> = saved
        .into_iter()
        .filter(|(name, point)| bookmark_problem(name, *point).is_none())
        .take(MAX_BOOKMARKS)
        .collect();
    if kept.len() < total {
        tracing::warn!(
            "session store: dropped {} of {total} saved bookmarks out of bounds",
            total - kept.len()
        );
    }
    kept
}

impl AsciiWm {
    pub(crate) fn set_bookmark(&mut self, name: String, point: [f64; 2]) -> Result<(), String> {
        if let Some(problem) = bookmark_problem(&name, point) {
            return Err(problem);
        }
        if !self.bookmarks.contains_key(&name) && self.bookmarks.len() >= MAX_BOOKMARKS {
            return Err(format!(
                "at most {MAX_BOOKMARKS} bookmarks can be set; delete one first"
            ));
        }
        self.bookmarks.insert(name, point);
        self.session_store_mark_dirty();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geom_entry(size: [i32; 2], position: [i64; 2]) -> SessionEntry {
        SessionEntry {
            id: 1,
            app_id: "app".into(),
            desktop_id: "app.desktop".into(),
            display_name: "App".into(),
            position,
            size,
            origin: Origin::Explicit,
            csd: false,
            focused: false,
            relaunch_command: None,
            relaunch_label: None,
        }
    }

    #[test]
    fn entry_geometry_rejects_out_of_range() {
        assert!(valid_entry_geometry(&geom_entry([400, 300], [100, 200])));
        assert!(
            !valid_entry_geometry(&geom_entry([-1, 300], [0, 0])),
            "negative size rejected (would panic Size::from in debug)"
        );
        assert!(
            !valid_entry_geometry(&geom_entry([0, 300], [0, 0])),
            "zero size"
        );
        assert!(
            !valid_entry_geometry(&geom_entry([40000, 300], [0, 0])),
            "oversize"
        );
        let cap = crate::decorations::MAX_BUFFER_EXTENT;
        assert!(valid_entry_geometry(&geom_entry([cap, cap], [0, 0])));
        assert!(
            !valid_entry_geometry(&geom_entry([cap + 1, 300], [0, 0])),
            "wider than a stand-in can be"
        );
        assert!(
            !valid_entry_geometry(&geom_entry([400, cap + 1], [0, 0])),
            "taller than a stand-in can be"
        );
        assert!(
            valid_entry_geometry(&geom_entry([400, 300], [POSITION_LIMIT, -POSITION_LIMIT])),
            "a window at the limit is kept"
        );
        assert!(
            !valid_entry_geometry(&geom_entry([400, 300], [POSITION_LIMIT + 1, 0])),
            "a position past the limit is dropped"
        );
        assert!(
            !valid_entry_geometry(&geom_entry([400, 300], [0, -POSITION_LIMIT - 1])),
            "on either axis and either side"
        );
        assert!(!valid_entry_geometry(&geom_entry(
            [400, 300],
            [0, i64::MIN]
        )));
        assert!(
            valid_entry_geometry(&geom_entry([400, 300], [i32::MAX.into(), i32::MIN.into()])),
            "the i32 ends are ordinary positions"
        );
    }

    #[test]
    fn camera_seed_rejects_bad_zoom_and_nonfinite() {
        let cam = Point::from((-960.0, -540.0));
        assert!(valid_camera_seed(cam, 1.0));
        assert!(!valid_camera_seed(cam, 0.0), "zero zoom breaks canvas math");
        assert!(!valid_camera_seed(cam, -1.0));
        assert!(!valid_camera_seed(cam, f64::INFINITY));
        assert!(!valid_camera_seed(cam, f64::NAN));
        assert!(valid_camera_seed(cam, 3.0), "magnified views restore");
        assert!(!valid_camera_seed(cam, 1000.0), "beyond ZOOM_MAX_LIMIT");
        assert!(!valid_camera_seed(Point::from((f64::NAN, 0.0)), 1.0));
        assert!(!valid_camera_seed(Point::from((1e16, 0.0)), 1.0));
        assert!(!valid_camera_seed(Point::from((0.0, -1e16)), 1.0));
        assert!(valid_camera_seed(Point::from((1e12, 0.0)), 1.0));
    }

    #[test]
    fn runtime_camera_wins_over_durable_seed() {
        let mut durable = HashMap::new();
        durable.insert(
            "only-durable".to_string(),
            (CameraSeed::Camera(Point::from((1.0, 2.0))), 1.0),
        );
        durable.insert(
            "shared".to_string(),
            (CameraSeed::Camera(Point::from((3.0, 4.0))), 1.5),
        );

        let mut runtime = HashMap::new();
        runtime.insert(
            "shared".to_string(),
            (CameraSeed::Center { x: 9.0, y: 9.0 }, 1.0),
        );
        runtime.insert(
            "only-runtime".to_string(),
            (CameraSeed::Center { x: 5.0, y: 6.0 }, 0.5),
        );

        let merged = merge_saved_cameras(durable, runtime);
        assert_eq!(
            merged["only-durable"],
            (CameraSeed::Camera(Point::from((1.0, 2.0))), 1.0)
        );
        assert_eq!(
            merged["shared"],
            (CameraSeed::Center { x: 9.0, y: 9.0 }, 1.0)
        );
        assert_eq!(
            merged["only-runtime"],
            (CameraSeed::Center { x: 5.0, y: 6.0 }, 0.5)
        );
    }

    #[test]
    fn resolving_a_center_cannot_smuggle_a_bad_camera_past_validation() {
        let logical = Size::from((1920, 1080));

        let camera = CameraSeed::Center { x: 0.0, y: 0.0 }.resolve(0.0, logical);
        assert!(!camera.x.is_finite() && !camera.y.is_finite());
        assert!(
            !valid_camera_seed(camera, 1.0),
            "a non-finite camera is refused even under a sane zoom"
        );

        let edge = -(POSITION_LIMIT as f64);
        let camera = CameraSeed::Center { x: edge, y: 0.0 }.resolve(0.5, logical);
        assert!(!valid_camera_seed(camera, 0.5));
    }

    #[test]
    fn a_view_left_beside_a_window_past_the_camera_range_is_restored() {
        let camera = Point::from((CAMERA_LIMIT + 2e7, 0.0));
        assert!(valid_camera_seed(camera, 1.0));
    }
}
