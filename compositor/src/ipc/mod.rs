use std::fmt::Display;
use std::hash::Hash;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use smithay::utils::{Logical, Point, Rectangle, Size};
use smithay::wayland::seat::WaylandFocus;

use crate::state::{AsciiWm, NavZoom, RelaunchCommand, RevealPan, StageWindow, SuspendedId};
use asciiwm::canvas::{CanvasLoc, CanvasRect, REL_I32_BOUND};
use asciiwm::config::{CanvasSize, Config, ContextBindings, ModKey};
use asciiwm::window_ext::WindowExt;

pub mod client;
pub mod protocol;

use self::protocol::{
    BindingInfo, BindingsInfo, CanvasInfo, CanvasMode, CanvasPoint, Event, OutputInfo,
    RelaunchCommandInfo, Reply, Request, Response, ScreenshotTarget, StateInfo, WindowSelector,
    socket_path,
};

pub(crate) const MAX_COMMAND_SIZE: usize = 1 << 20;

pub(crate) const MAX_CONNECTIONS: usize = 1024;

pub(crate) const WRITE_TIMEOUT: Duration = Duration::from_secs(1);

pub(crate) const SIZE_LIMIT: i32 = 32767;

pub(crate) const SCREEN_COORD_LIMIT: i64 = i32::MAX as i64;

fn check_point(x: i64, y: i64) -> Result<(), String> {
    let limit = crate::state::POSITION_LIMIT;
    let range = -limit..=limit;
    if range.contains(&x) && range.contains(&y) {
        Ok(())
    } else {
        Err(format!("coordinates must be within ±{limit}"))
    }
}

fn check_size(w: i32, h: i32) -> Result<(), String> {
    if w <= SIZE_LIMIT && h <= SIZE_LIMIT {
        Ok(())
    } else {
        Err(format!("sizes must be at most {SIZE_LIMIT}"))
    }
}

pub struct IpcServer {
    socket_path: PathBuf,
}

impl IpcServer {
    pub fn new(
        event_loop: &LoopHandle<'static, AsciiWm>,
        wayland_display: &str,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::new_at(event_loop, socket_path(wayland_display)?)
    }

    pub fn new_at(
        event_loop: &LoopHandle<'static, AsciiWm>,
        socket_path: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::with_cap(event_loop, socket_path, MAX_CONNECTIONS)
    }

    pub(crate) fn with_cap(
        event_loop: &LoopHandle<'static, AsciiWm>,
        socket_path: PathBuf,
        max_connections: usize,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        std::fs::remove_file(&socket_path).ok();
        if let Some(parent) = socket_path.parent() {
            std::fs::create_dir_all(parent)?;
            std::fs::set_permissions(parent, PermissionsExt::from_mode(0o700))?;
        }

        let listener = UnixListener::bind(&socket_path)?;
        listener.set_nonblocking(true)?;
        std::fs::set_permissions(&socket_path, PermissionsExt::from_mode(0o600))?;

        tracing::info!("IPC socket started at {}", socket_path.display());

        let slots = Rc::new(());
        crate::listener::insert_listener(event_loop, "IPC", listener, move |listener, state| {
            loop {
                match listener.accept() {
                    Ok((stream, _)) if Rc::strong_count(&slots) > max_connections => {
                        tracing::debug!(
                            "IPC: {max_connections} connections open, closing a new one"
                        );
                        refuse_connection(stream, max_connections);
                    }
                    Ok((stream, _)) => accept_client(state, stream, slots.clone()),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
                    Err(e) if crate::listener::out_of_resources(&e) => return Err(e),
                    Err(e) => {
                        tracing::warn!("IPC accept error: {e}");
                        return Ok(());
                    }
                }
            }
        })?;

        Ok(Self { socket_path })
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        std::fs::remove_file(&self.socket_path).ok();
        tracing::debug!("IPC socket cleaned up");
    }
}

fn refuse_connection(stream: UnixStream, max_connections: usize) {
    let _ = stream.set_nonblocking(true);
    let reply: Reply = Err(format!(
        "{max_connections} IPC connections are already open"
    ));
    if let Ok(mut line) = serde_json::to_vec(&reply) {
        line.push(b'\n');
        let _ = (&stream).write_all(&line);
    }
}

fn accept_client(state: &mut AsciiWm, stream: UnixStream, slot: Rc<()>) {
    if let Err(e) = stream.set_nonblocking(true) {
        tracing::warn!("IPC: failed to set client nonblocking: {e}");
        return;
    }
    let mut buffer: Vec<u8> = Vec::with_capacity(256);
    let source = Generic::new(stream, Interest::READ, Mode::Level);
    let registered = state
        .loop_handle
        .insert_source(source, move |_, stream, state| {
            let _slot = &slot;
            Ok(serve_connection(stream, &mut buffer, state))
        });
    if let Err(e) = registered {
        tracing::warn!("IPC: failed to register client connection: {e}");
    }
}

fn serve_connection(
    mut stream: &UnixStream,
    buffer: &mut Vec<u8>,
    state: &mut AsciiWm,
) -> PostAction {
    let mut chunk = [0u8; 1024];
    let n = match stream.read(&mut chunk) {
        Ok(0) => return disconnect(stream, state),
        Ok(n) => n,
        Err(e) if e.kind() == ErrorKind::WouldBlock => return PostAction::Continue,
        Err(e) => {
            tracing::warn!("IPC read error: {e}");
            return disconnect(stream, state);
        }
    };
    buffer.extend_from_slice(&chunk[..n]);
    if buffer.len() > MAX_COMMAND_SIZE {
        tracing::warn!("IPC command too large, disconnecting");
        return disconnect(stream, state);
    }
    if !chunk[..n].contains(&b'\n') {
        return PostAction::Continue;
    }
    while let Some(nl) = buffer.iter().position(|&b| b == b'\n') {
        let line: Vec<u8> = buffer.drain(..=nl).collect();
        if flush_pending_events(stream, state).is_err() {
            return disconnect(stream, state);
        }
        let written = match serde_json::from_slice::<Request>(&line[..nl]) {
            Ok(Request::Subscribe) => subscribe(stream, state),
            Ok(request) => write_reply(stream, &dispatch(request, state)),
            Err(e) => write_reply(stream, &Err(format!("invalid request: {e}"))),
        };
        if written.is_err() {
            return disconnect(stream, state);
        }
    }
    buffer.shrink_to(4096);
    PostAction::Continue
}

fn disconnect(stream: &UnixStream, state: &mut AsciiWm) -> PostAction {
    let fd = stream.as_raw_fd();
    state.ipc_subscribers.retain(|s| s.fd != fd);
    PostAction::Remove
}

fn flush_pending_events(stream: &UnixStream, state: &mut AsciiWm) -> std::io::Result<()> {
    let fd = stream.as_raw_fd();
    let Some(sub) = state.ipc_subscribers.iter_mut().find(|s| s.fd == fd) else {
        return Ok(());
    };
    let partial = std::mem::take(&mut sub.partial);
    let queued = sub.queued.take();
    let deadline = Instant::now() + WRITE_TIMEOUT;
    if !partial.is_empty() {
        write_line(stream, &partial, deadline)?;
    }
    if let Some(event) = queued {
        write_line(stream, &event, deadline)?;
    }
    Ok(())
}

pub(crate) fn dispatch(request: Request, state: &mut AsciiWm) -> Reply {
    if is_mutating(&request) {
        state.mark_all_dirty();
    }

    match request {
        Request::Camera(arg) => cmd_camera(arg, state),
        Request::Zoom(arg) => cmd_zoom(arg, state),
        Request::Landing => Ok(cmd_landing(state)),
        Request::Layout { short } => cmd_layout(short, state),
        Request::Cursor => cmd_cursor(state),
        Request::State => Ok(cmd_state(state)),
        Request::Bindings => Ok(Response::Bindings(bindings_info(&state.config))),
        Request::DebugCounters => Ok(Response::DebugCounters(state.debug_counters())),
        Request::Subscribe => unreachable!("Subscribe is handled before dispatch"),
        Request::Focus(arg) => cmd_focus(arg, state),
        Request::Move { window, to } => cmd_move(window, to, state),
        Request::Resize { window, to } => cmd_resize(window, to, state),
        Request::Opacity { window, value } => cmd_opacity(window, value, state),
        Request::Pin { window, value } => cmd_pin(window, value, state),
        Request::Close(sel) => cmd_close(sel, state),
        Request::Suspend(sel) => cmd_suspend(sel, state),
        Request::Relaunch(sel) => cmd_relaunch(sel, state),
        Request::RelaunchCommand {
            window,
            pids,
            command,
            label,
            clear,
        } => cmd_relaunch_command(window, &pids, command, label, clear, state),
        Request::Action(spec) => cmd_action(&spec, state),
        Request::Bookmark { name, to, delete } => cmd_bookmark(name, to, delete, state),
        Request::Screenshot {
            target,
            scale,
            path,
        } => cmd_screenshot(&target, scale, &path, state),
        Request::Beat { levels, hit, color } => cmd_beat(&levels, hit, color, state),
    }
}

fn is_mutating(request: &Request) -> bool {
    matches!(
        request,
        Request::Camera(Some(_))
            | Request::Zoom(Some(_))
            | Request::Focus(Some(_))
            | Request::Move { to: Some(_), .. }
            | Request::Resize { to: Some(_), .. }
            | Request::Opacity { value: Some(_), .. }
            | Request::Pin { value: Some(_), .. }
            | Request::Close(_)
            | Request::Suspend(_)
            | Request::Relaunch(_)
            | Request::Action(_)
            | Request::RelaunchCommand { command: Some(_), .. }
            | Request::RelaunchCommand { clear: true, .. }
            | Request::Bookmark { to: Some(_), .. }
            | Request::Bookmark { delete: true, .. }
    )
}

fn cmd_camera(arg: Option<(f64, f64)>, state: &mut AsciiWm) -> Reply {
    match arg {
        None => {
            let (x, y) = camera_center(state);
            Ok(Response::Camera { x, y })
        }
        Some((x, y)) => {
            if !x.is_finite() || !y.is_finite() {
                return Err("camera coordinates must be finite numbers".to_string());
            }
            if !crate::state::valid_canvas_point(x, y) {
                return Err(format!(
                    "camera coordinates must be within ±{:e}",
                    crate::state::CAMERA_LIMIT
                ));
            }
            if state.is_fullscreen() {
                state.exit_fullscreen();
            }
            if let Some(output) = state.active_output() {
                let size = state.get_viewport_size();
                let center = Point::from((size.w as f64 / 2.0, size.h as f64 / 2.0));
                let zoom = state.navigation_target_zoom(&output, false);
                state.user_moved_camera();
                state.set_camera_anchor(&output, Point::from((x, -y)), center, zoom);
            }
            Ok(Response::Camera { x, y })
        }
    }
}

fn cmd_zoom(arg: Option<f64>, state: &mut AsciiWm) -> Reply {
    match arg {
        None => Ok(Response::Zoom(state.zoom())),
        Some(zoom) => {
            if !zoom.is_finite() || zoom <= 0.0 {
                return Err("zoom must be a positive number".to_string());
            }
            if state.is_fullscreen() {
                state.exit_fullscreen();
            }
            let clamped = zoom.clamp(state.min_zoom(), state.config.zoom_max);
            state.zoom_to_anchored(clamped);
            Ok(Response::Zoom(clamped))
        }
    }
}

fn cmd_landing(state: &AsciiWm) -> Response {
    let (camera, zoom) = state.landing_view();
    let (x, y) = asciiwm::canvas::viewport_center(camera, zoom, state.get_viewport_size());
    Response::Landing { x, y, zoom }
}

fn cmd_beat(levels: &[f32], hit: f32, color: Option<String>, state: &mut AsciiWm) -> Reply {
    if levels.len() > 64 || !hit.is_finite() || !levels.iter().all(|l| l.is_finite()) {
        return Err("a beat is at most 64 finite levels and a finite hit".to_string());
    }
    let color = match color {
        Some(text) => {
            Some(asciiwm::config::parse_color(&text).ok_or("the color must be like #9fe8ff")?)
        }
        None => None,
    };
    state.hear_beat(levels, hit, color);
    Ok(Response::Ok)
}

fn cmd_cursor(state: &mut AsciiWm) -> Reply {
    let pointer = state.seat.get_pointer().ok_or("no pointer")?;
    let output = state.active_output().ok_or("no output")?;
    let location = pointer.current_location();
    let (camera, zoom, origin) = {
        let os = crate::state::output_state(&output);
        (os.camera, os.zoom, os.layout_position)
    };
    let (screen, canvas) = if state.session_lock.is_locked() {
        (location, None)
    } else {
        (
            asciiwm::canvas::canvas_to_screen(asciiwm::canvas::CanvasPos(location), camera, zoom).0,
            Some(CanvasPoint {
                x: location.x,
                y: -location.y,
            }),
        )
    };
    Ok(Response::Cursor {
        x: origin.x as f64 + screen.x,
        y: origin.y as f64 + screen.y,
        output: output.name(),
        canvas,
    })
}

fn cmd_layout(short: bool, state: &mut AsciiWm) -> Reply {
    if !short {
        return Ok(Response::Layout(state.active_layout.clone()));
    }
    Ok(Response::Layout(active_layout_short(state)))
}

pub(crate) fn active_layout_short(state: &mut AsciiWm) -> String {
    let Some(keyboard) = state.seat.get_keyboard() else {
        return state.active_layout.clone();
    };
    let index =
        keyboard.with_xkb_state(state, |ctx| ctx.xkb().lock().unwrap().active_layout().0) as usize;
    layout_code(&state.config.keyboard_layout.layout, index)
        .unwrap_or_else(|| state.active_layout.clone())
}

fn layout_code(layout_list: &str, index: usize) -> Option<String> {
    layout_list
        .split(',')
        .nth(index)
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(str::to_owned)
}

fn bindings_info(config: &Config) -> BindingsInfo {
    fn sorted(mut list: Vec<BindingInfo>) -> Vec<BindingInfo> {
        list.sort_by(|a, b| (&a.trigger, &a.context).cmp(&(&b.trigger, &b.context)));
        list
    }
    fn binding(trigger: String, context: Option<&str>, action: String) -> BindingInfo {
        BindingInfo {
            trigger,
            context: context.map(str::to_owned),
            action,
        }
    }
    fn by_context<K: Display + Eq + Hash, V: Display>(
        bindings: &ContextBindings<K, V>,
    ) -> Vec<BindingInfo> {
        [
            (&bindings.anywhere, None),
            (&bindings.on_window, Some("on-window")),
            (&bindings.on_canvas, Some("on-canvas")),
        ]
        .into_iter()
        .flat_map(|(map, context)| {
            map.iter().map(move |(trigger, action)| {
                binding(trigger.to_string(), context, action.to_string())
            })
        })
        .collect()
    }

    let keys = config
        .iter_key_bindings()
        .map(|(combo, action)| binding(combo.to_string(), None, action.to_string()))
        .collect();
    let taps = config
        .iter_tap_bindings()
        .map(|(mods, action)| binding(mods.to_string(), None, action.to_string()))
        .collect();

    BindingsInfo {
        mod_key: match config.mod_key {
            ModKey::Alt => "alt",
            ModKey::Super => "super",
            ModKey::Mod3 => "mod3",
        }
        .to_owned(),
        keys: sorted(keys),
        taps: sorted(taps),
        mouse: sorted(by_context(&config.mouse)),
        gestures: sorted(by_context(&config.gestures)),
        touch: sorted(by_context(&config.touch_gestures)),
    }
}

fn cmd_state(state: &mut AsciiWm) -> Response {
    Response::State(Box::new(state_info(state)))
}

pub(crate) fn state_info(state: &mut AsciiWm) -> StateInfo {
    let windows = state.window_inventory();
    let (fullscreen, pinned) = state.screen_space_inventory();
    let (layers, canvas_layers) = state.layer_inventory();
    let layout = state.active_layout.clone();
    let layout_short = active_layout_short(state);
    let (caps_lock, num_lock) = state.lock_state();
    let camera = camera_center(state);
    let zoom = state.zoom();

    let active = state.active_output();
    let outputs = state
        .space
        .outputs()
        .map(|output| {
            let (cam, z, active_bookmark) = {
                let os = crate::state::output_state(output);
                (os.camera, os.zoom, os.active_bookmark.clone())
            };
            let logical = crate::state::output_logical_size(output);
            OutputInfo {
                name: output.name(),
                camera: asciiwm::canvas::viewport_center(cam, z, logical),
                zoom: z,
                size: [logical.w, logical.h],
                active: active.as_ref() == Some(output),
                active_bookmark,
            }
        })
        .collect();

    let active_bookmark =
        active.and_then(|o| crate::state::output_state(&o).active_bookmark.clone());

    StateInfo {
        camera,
        zoom,
        canvas: canvas_info(state),
        layout,
        layout_short,
        caps_lock,
        num_lock,
        windows,
        fullscreen,
        pinned,
        layers,
        canvas_layers,
        outputs,
        active_bookmark,
    }
}

pub(crate) fn canvas_info(state: &AsciiWm) -> CanvasInfo {
    let mode = match state.config.canvas_size {
        CanvasSize::Infinite => CanvasMode::Infinite,
        CanvasSize::Fixed(_) => CanvasMode::Fixed,
        CanvasSize::Windows => CanvasMode::Windows,
    };
    let rule = state.canvas_bounds().map(|rect| rect.to_rule());
    CanvasInfo {
        mode,
        position: rule.map(|(position, _)| position),
        size: rule.map(|(_, size)| size),
    }
}

fn window_by_selector(
    state: &AsciiWm,
    selector: Option<&WindowSelector>,
) -> Result<smithay::desktop::Window, String> {
    match selector {
        None => state
            .focused_window()
            .ok_or_else(|| "no focused window".to_string()),
        Some(WindowSelector::Id(n)) => state
            .stage
            .window_by_id(asciiwm::stage::ElementId(*n))
            .and_then(|w| w.client())
            .cloned()
            .ok_or_else(|| format!("no window with id {n}")),
        Some(WindowSelector::AppId(s)) => {
            let needle = s.to_lowercase();
            state
                .stage
                .windows()
                .filter_map(|w| w.client())
                .find(|w| {
                    !w.is_widget()
                        && w.app_id_or_class()
                            .is_some_and(|a| a.to_lowercase().contains(&needle))
                })
                .cloned()
                .ok_or_else(|| format!("no window matching '{needle}'"))
        }
    }
}

fn not_on_screen_yet(state: &AsciiWm, window: &smithay::desktop::Window) -> bool {
    window
        .wl_surface()
        .is_some_and(|s| state.queues_geometry_request(&s))
}

fn suspended_by_selector(
    state: &AsciiWm,
    selector: Option<&WindowSelector>,
) -> Option<SuspendedId> {
    match selector {
        None => state.gated_suspended_focus(),
        Some(WindowSelector::Id(n)) => state
            .stage
            .window_by_id(asciiwm::stage::ElementId(*n))
            .and_then(|w| w.suspended())
            .map(|s| s.id),
        Some(WindowSelector::AppId(s)) => {
            let needle = s.to_lowercase();
            state
                .stage
                .windows()
                .filter_map(|w| w.suspended())
                .find(|s| s.identity.app_id.to_lowercase().contains(&needle))
                .map(|s| s.id)
        }
    }
}

fn suspended_focused_info(state: &AsciiWm, id: SuspendedId) -> Option<protocol::FocusedWindow> {
    let element = state
        .stage
        .windows()
        .find(|w| w.suspended().is_some_and(|s| s.id == id))?;
    Some(protocol::FocusedWindow {
        id: state.stage.id_of(element)?.0,
        app_id: element.app_id_or_class(),
    })
}

fn cmd_focus(arg: Option<WindowSelector>, state: &mut AsciiWm) -> Reply {
    let Some(selector) = arg else {
        if let Some(w) = state.focused_window() {
            return Ok(Response::Focused(Some(focused_window_info(state, &w))));
        }
        let info = state
            .gated_suspended_focus()
            .and_then(|id| suspended_focused_info(state, id));
        return Ok(Response::Focused(info));
    };
    let window = match window_by_selector(state, Some(&selector)) {
        Ok(window) => window,
        Err(e) => {
            let Some(id) = suspended_by_selector(state, Some(&selector)) else {
                return Err(e);
            };
            let info = suspended_focused_info(state, id);
            if let Some(s) = state.find_suspended(id) {
                state.reveal_element(&StageWindow::Suspended(s), RevealPan::Park(NavZoom::Keep));
            }
            return Ok(Response::Focused(info));
        }
    };
    state.touch_young_window(&window);
    if window.is_widget() {
        let id = focused_window_info(state, &window).id;
        return Err(format!("window #{id} is a widget and cannot be focused"));
    }
    if not_on_screen_yet(state, &window) {
        let id = focused_window_info(state, &window).id;
        return Err(format!(
            "window #{id} is not on screen yet and cannot be focused"
        ));
    }
    let info = focused_window_info(state, &window);
    let zoom = NavZoom::from_reset(state.config.zoom_reset_on_activation);
    state.reveal_element(&StageWindow::Client(window), RevealPan::Park(zoom));
    Ok(Response::Focused(Some(info)))
}

fn focused_window_info(
    state: &AsciiWm,
    window: &smithay::desktop::Window,
) -> protocol::FocusedWindow {
    protocol::FocusedWindow {
        id: state
            .stage
            .id_of(window)
            .expect("window from the stage has an id")
            .0,
        app_id: window.app_id_or_class(),
    }
}

fn cmd_action(spec: &str, state: &mut AsciiWm) -> Reply {
    let action = asciiwm::config::parse_action(spec)?;
    if let Some(window) = state.focused_window() {
        state.touch_young_window(&window);
    }
    state.execute_action(&action);
    Ok(Response::Ok)
}

fn cmd_bookmark(
    name: Option<String>,
    to: Option<(f64, f64)>,
    delete: bool,
    state: &mut AsciiWm,
) -> Reply {
    if delete {
        let name = name.ok_or_else(|| "bookmark delete requires a name".to_string())?;
        if to.is_some() {
            return Err("bookmark delete does not take coordinates".to_string());
        }
        if state.bookmarks.remove(&name).is_none() {
            return Err(format!("no bookmark named '{name}'"));
        }
        state.session_store_mark_dirty();
        return Ok(Response::Ok);
    }
    match (name, to) {
        (None, None) => Ok(Response::Bookmarks(state.bookmarks.clone())),
        (None, Some(_)) => Err("bookmark coordinates require a name".to_string()),
        (Some(name), None) => {
            let &[x, y] = state
                .bookmarks
                .get(&name)
                .ok_or_else(|| format!("no bookmark named '{name}'"))?;
            Ok(Response::Bookmark { x, y })
        }
        (Some(name), Some((x, y))) => {
            state.set_bookmark(name, [x, y])?;
            Ok(Response::Bookmark { x, y })
        }
    }
}

fn element_by_selector(
    state: &AsciiWm,
    selector: Option<&WindowSelector>,
) -> Result<StageWindow, String> {
    match window_by_selector(state, selector) {
        Ok(window) => Ok(StageWindow::Client(window)),
        Err(e) => {
            let Some(id) = suspended_by_selector(state, selector) else {
                return Err(e);
            };
            state
                .find_suspended(id)
                .map(StageWindow::Suspended)
                .ok_or_else(|| "suspended window is gone".to_string())
        }
    }
}

fn cmd_move(window: Option<WindowSelector>, to: Option<(i64, i64)>, state: &mut AsciiWm) -> Reply {
    if let Some((x, y)) = to {
        check_point(x, y)?;
    }
    let window = match element_by_selector(state, window.as_ref())? {
        StageWindow::Client(window) => window,
        element @ StageWindow::Suspended(_) => {
            let size = asciiwm::stage::StageElement::size(&element);
            let chrome = state.element_chrome(&element);
            return match to {
                None => {
                    let loc = state.stage.position_of(&element).unwrap_or_default();
                    let (x, y) = asciiwm::canvas::content_to_rule(loc, size, chrome);
                    Ok(Response::Position { x, y })
                }
                Some(to) => {
                    let cur = state.stage.position_of(&element);
                    let (loc, (x, y)) = state.fenced_rule_point(cur, to, size, chrome);
                    state.stage.set_position(&element, loc);
                    let centre = Point::from((x as f64, -(y as f64)));
                    state.user_moved(&element, crate::state::Settle::Centre(centre));
                    Ok(Response::Position { x, y })
                }
            };
        }
    };
    match to {
        None => {
            if not_on_screen_yet(state, &window) {
                return Err("this window is not on screen yet".to_string());
            }
            let size = window.geometry().size;
            let loc = state.stage.position_of(&window).unwrap_or_default();
            let chrome = state.reported_chrome(&window);
            let (x, y) = asciiwm::canvas::content_to_rule(loc, size, chrome);
            Ok(Response::Position { x, y })
        }
        Some((x, y)) => {
            state.touch_young_window(&window);
            if state.is_pinned(&window)
                || state.is_window_fullscreen(&window)
                || not_on_screen_yet(state, &window)
            {
                return Err(
                    "this window has no canvas position to move: it is pinned, fullscreen, or \
                     not on screen yet"
                        .into(),
                );
            }
            let activate = state.focused_window().as_ref() == Some(&window) && !window.is_widget();
            let (x, y) = state.map_window_to_rule_point(&window, x, y, activate);
            if window.is_widget() {
                state.enforce_below_windows();
            }
            Ok(Response::Position { x, y })
        }
    }
}

fn cmd_resize(
    window: Option<WindowSelector>,
    to: Option<(i32, i32)>,
    state: &mut AsciiWm,
) -> Reply {
    let element = element_by_selector(state, window.as_ref())?;

    let chrome = state.reported_chrome(&element);

    let Some((width, height)) = to else {
        if let StageWindow::Client(window) = &element
            && not_on_screen_yet(state, window)
        {
            return Err("this window is not on screen yet".to_string());
        }
        let size = chrome.frame_size(asciiwm::stage::StageElement::size(&element));
        return Ok(Response::Size {
            width: size.w,
            height: size.h,
        });
    };

    if let StageWindow::Client(window) = &element {
        state.touch_young_window(window);
    }
    if width <= 0 || height <= 0 {
        return Err("size must be positive".to_string());
    }
    check_size(width, height)?;
    if !state.is_movable_window(&element) {
        return Err(
            "this window has no canvas size to set: it is pinned, fullscreen, an immovable \
             widget, or not on screen yet"
                .into(),
        );
    }
    if state.element_under_interactive_grab(&element) {
        return Err(
            "this window is under an interactive move or resize, or still settling one".to_string(),
        );
    }

    let requested = chrome.content_size(Size::from((width, height)));
    let (width, height) =
        crate::state::resize_constraints(&element, chrome).clamp(requested.w, requested.h);
    let current = state.requested_element_size(&element);
    let loc = state.stage.position_of(&element).unwrap_or_default();
    let loc = loc + Point::from(((current.w - width) / 2, (current.h - height) / 2));
    let raise = matches!(element, StageWindow::Client(_));
    let given = state.resize_element_to(&element, Size::from((width, height)), loc, raise, None);
    let echo = chrome.frame_size(given);
    Ok(Response::Size {
        width: echo.w,
        height: echo.h,
    })
}

fn cmd_opacity(window: Option<WindowSelector>, value: Option<f64>, state: &mut AsciiWm) -> Reply {
    let window = window_by_selector(state, window.as_ref())?;
    let surface = window
        .wl_surface()
        .ok_or_else(|| "window has no surface".to_string())?;
    match value {
        None => {
            let focused = state.focus_root_window();
            Ok(Response::Opacity(
                state.effective_opacity_of(&window, focused.as_ref()),
            ))
        }
        Some(v) => {
            state.touch_young_window(&window);
            if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                return Err("opacity must be between 0.0 and 1.0".to_string());
            }
            if not_on_screen_yet(state, &window) {
                return Err("this window is not on screen yet".to_string());
            }
            smithay::wayland::compositor::with_states(&surface, |states| {
                states.data_map.insert_if_missing_threadsafe(|| {
                    std::sync::Mutex::new(asciiwm::config::AppliedWindowRule::default())
                });
                states
                    .data_map
                    .get::<std::sync::Mutex<asciiwm::config::AppliedWindowRule>>()
                    .unwrap()
                    .lock()
                    .unwrap()
                    .opacity = Some(v);
            });
            Ok(Response::Opacity(v))
        }
    }
}

fn cmd_pin(window: Option<WindowSelector>, value: Option<bool>, state: &mut AsciiWm) -> Reply {
    let window = match element_by_selector(state, window.as_ref())? {
        StageWindow::Client(window) => window,
        StageWindow::Suspended(_) => return Err("stand-ins can't be pinned".to_string()),
    };
    let pinned = state.is_pinned(&window);
    let Some(value) = value else {
        return Ok(Response::Pin(pinned));
    };
    state.touch_young_window(&window);
    if state.is_window_fullscreen(&window) {
        return Err("fullscreen windows can't be pinned".to_string());
    }
    if value == pinned {
        return Ok(Response::Pin(value));
    }
    if value {
        if not_on_screen_yet(state, &window) {
            return Err("this window is not on screen yet".to_string());
        }
        state.pin_window(&window)?;
    } else {
        let activate = state.focused_window().as_ref() == Some(&window) && !window.is_widget();
        state.unpin_window(&window, activate);
        if window.is_widget() {
            state.enforce_below_windows();
        }
    }
    Ok(Response::Pin(value))
}

fn cmd_close(sel: Option<WindowSelector>, state: &mut AsciiWm) -> Reply {
    match window_by_selector(state, sel.as_ref()) {
        Ok(window) => {
            state.touch_young_window(&window);
            state.mark_real_close(&window);
            window.send_close();
            Ok(Response::Ok)
        }
        Err(e) => match suspended_by_selector(state, sel.as_ref()) {
            Some(id) => {
                state.dismiss_suspended(id);
                Ok(Response::Ok)
            }
            None => Err(e),
        },
    }
}

fn cmd_suspend(sel: Option<WindowSelector>, state: &mut AsciiWm) -> Reply {
    let window = match window_by_selector(state, sel.as_ref()) {
        Ok(window) => window,
        Err(e) => {
            return match suspended_by_selector(state, sel.as_ref()) {
                Some(_) => Err("window is already suspended".to_string()),
                None => Err(e),
            };
        }
    };
    state.touch_young_window(&window);
    if window.is_widget() {
        return Err("widgets cannot be suspended".to_string());
    }
    if window.parent_surface().is_some() || window.is_modal() {
        return Err("cannot suspend a dialog".to_string());
    }
    if state.topmost_modal_child(&window).is_some() {
        return Err("window has an open modal dialog".to_string());
    }
    if !state.hidden_by_deferred_adopt(&window) && not_on_screen_yet(state, &window) {
        return Err("this window is not on screen yet".to_string());
    }
    let restore_rect = state.fullscreen_restore_rect(&window);
    state.suspend_window(&window, restore_rect);
    Ok(Response::Ok)
}

fn cmd_relaunch(sel: Option<WindowSelector>, state: &mut AsciiWm) -> Reply {
    let id = suspended_by_selector(state, sel.as_ref())
        .ok_or_else(|| "no suspended window matching selector".to_string())?;
    let name = state
        .find_suspended(id)
        .map(|s| s.identity.display_name.clone());
    if state.relaunch_suspended(id) {
        Ok(Response::Ok)
    } else {
        let name = name.unwrap_or_else(|| "the app".to_string());
        Err(format!("{name} is no longer installed"))
    }
}

enum RelaunchTarget {
    Live(smithay::desktop::Window),
    Suspended(std::rc::Rc<crate::state::SuspendedWindow>),
}

fn cmd_relaunch_command(
    sel: Option<WindowSelector>,
    pids: &[u32],
    command: Option<Vec<String>>,
    label: Option<String>,
    clear: bool,
    state: &mut AsciiWm,
) -> Reply {
    let label = label.filter(|label| !label.trim().is_empty());
    if label.is_some() && command.is_none() {
        return Err("a label needs a command".to_string());
    }
    let command = match command {
        Some(argv) => Some(RelaunchCommand::new(argv, label).ok_or("relaunch command is empty")?),
        None => None,
    };
    let target = if sel.is_some() {
        match window_by_selector(state, sel.as_ref()) {
            Ok(window) => RelaunchTarget::Live(window),
            Err(e) => suspended_by_selector(state, sel.as_ref())
                .and_then(|id| state.find_suspended(id))
                .map(RelaunchTarget::Suspended)
                .ok_or(e)?,
        }
    } else {
        let owned = |pid: u32| -> Vec<smithay::desktop::Window> {
            state
                .stage
                .windows()
                .filter_map(|w| w.client())
                .filter(|w| {
                    w.wl_surface()
                        .is_some_and(|s| state.client_pid(&s) == Some(pid))
                })
                .cloned()
                .collect()
        };
        let Some((pid, windows)) = pids
            .iter()
            .map(|&pid| (pid, owned(pid)))
            .find(|(_, windows)| !windows.is_empty())
        else {
            return Err("no window owned by this process or its ancestors".to_string());
        };
        let mut eligible: Vec<_> = windows
            .into_iter()
            .filter(|w| !w.is_widget() && w.parent_surface().is_none() && !w.is_modal())
            .collect();
        match eligible.len() {
            0 => {
                return Err(format!(
                    "process {pid} owns no window that can be suspended; pick one with --id"
                ));
            }
            1 => RelaunchTarget::Live(eligible.remove(0)),
            n => {
                return Err(format!(
                    "process {pid} owns {n} windows; pick one with --id"
                ));
            }
        }
    };

    let update = clear || command.is_some();
    match target {
        RelaunchTarget::Live(window) => {
            if update {
                RelaunchCommand::set(&window, command);
            } else {
                return Ok(relaunch_command_reply(RelaunchCommand::get(&window)));
            }
        }
        RelaunchTarget::Suspended(s) => {
            if update {
                *s.relaunch_command.borrow_mut() = command;
            } else {
                return Ok(relaunch_command_reply(s.relaunch_command.borrow().clone()));
            }
        }
    }
    state.session_store_mark_dirty();
    Ok(Response::Ok)
}

fn relaunch_command_reply(command: Option<RelaunchCommand>) -> Response {
    Response::RelaunchCommand(command.map(|command| RelaunchCommandInfo {
        command: command.argv().to_vec(),
        label: command.label().map(String::from),
    }))
}

fn cmd_screenshot(target: &ScreenshotTarget, scale: f64, path: &str, state: &mut AsciiWm) -> Reply {
    if !std::path::Path::new(path).is_absolute() {
        return Err("screenshot path must be absolute".to_string());
    }
    let (region, isolate) = resolve_screenshot_region(target, state)?;
    let include_background = !matches!(target, ScreenshotTarget::Window { .. });

    let mut backend = state
        .backend
        .take()
        .ok_or("no renderer available for capture")?;
    let result = backend.with_renderer(|renderer| {
        crate::render::capture_region_to_png(
            state,
            renderer,
            region,
            scale,
            include_background,
            isolate.as_ref(),
            std::path::Path::new(path),
        )
    });
    state.backend = Some(backend);

    let cap = result.ok_or("primary GPU renderer unavailable")??;
    Ok(Response::Screenshot {
        path: path.to_string(),
        width: cap.width,
        height: cap.height,
    })
}

pub(crate) fn resolve_screenshot_region(
    target: &ScreenshotTarget,
    state: &AsciiWm,
) -> Result<(CanvasRect, Option<crate::state::StageWindow>), String> {
    let (rect, isolate) = screenshot_target_rect(target, state)?;
    if rect.size.w > REL_I32_BOUND || rect.size.h > REL_I32_BOUND {
        return Err(format!(
            "region width and height must be at most {REL_I32_BOUND} canvas pixels"
        ));
    }
    let region = CanvasRect::new(
        CanvasLoc::rounded(rect.loc),
        Size::from((rect.size.w as i32, rect.size.h as i32)),
    );
    Ok((region, isolate))
}

fn screenshot_target_rect(
    target: &ScreenshotTarget,
    state: &AsciiWm,
) -> Result<(Rectangle<f64, Logical>, Option<crate::state::StageWindow>), String> {
    use crate::state::StageWindow;
    match target {
        ScreenshotTarget::Viewport => {
            let output = state.active_output().ok_or("no active output to capture")?;
            Ok((crate::state::output_viewport_rect(&output).to_f64(), None))
        }
        ScreenshotTarget::Window { window } => {
            let element = element_by_selector(state, window.as_ref())?;
            let rect = match &element {
                StageWindow::Client(w) => window_visual_rect(state, w)
                    .ok_or_else(|| "window has no capturable area".to_string())?,
                StageWindow::Suspended(_) => state
                    .visual_frame_rect(&element)
                    .map(snap_rect_to_rect)
                    .ok_or_else(|| "suspended window has no capturable area".to_string())?,
            };
            Ok((rect, Some(element)))
        }
        ScreenshotTarget::All => {
            let mut acc: Option<Rectangle<f64, Logical>> = None;
            for element in state.stage.windows() {
                let r = match element {
                    StageWindow::Client(w) if state.is_canvas_window(w) => {
                        window_visual_rect(state, w)
                    }
                    StageWindow::Suspended(_) => {
                        state.visual_frame_rect(element).map(snap_rect_to_rect)
                    }
                    _ => None,
                };
                let Some(r) = r else {
                    continue;
                };
                acc = Some(match acc {
                    Some(a) => union_rect(a, r),
                    None => r,
                });
            }
            let rect = acc.ok_or_else(|| "no windows to capture".to_string())?;
            let pad = state.config.zoom_fit_padding.max(0.0).round();
            Ok((
                Rectangle::new(
                    Point::from((rect.loc.x - pad, rect.loc.y - pad)),
                    Size::from((rect.size.w + 2.0 * pad, rect.size.h + 2.0 * pad)),
                ),
                None,
            ))
        }
        ScreenshotTarget::Region {
            x,
            y,
            w,
            h,
            from_screen,
        } => {
            let (x, y, w, h, from_screen) = (*x, *y, *w, *h, *from_screen);
            if w <= 0 || h <= 0 {
                return Err("region width and height must be positive".to_string());
            }
            check_point(x, y)?;
            check_size(w, h)?;
            if from_screen {
                let layout_range = -SCREEN_COORD_LIMIT..=SCREEN_COORD_LIMIT;
                if !layout_range.contains(&x) || !layout_range.contains(&y) {
                    return Err(format!(
                        "screen coordinates must be within ±{SCREEN_COORD_LIMIT}"
                    ));
                }
                let point = Point::<i32, Logical>::from((x as i32, y as i32));
                let output = state
                    .space
                    .outputs()
                    .find(|o| {
                        Rectangle::new(o.current_location(), crate::state::output_logical_size(o))
                            .contains(point)
                    })
                    .cloned()
                    .or_else(|| state.active_output())
                    .ok_or("no output for the screen region")?;
                let layout_pos = output.current_location();
                let (camera, zoom) = {
                    let os = crate::state::output_state(&output);
                    (os.camera, os.zoom)
                };
                let canvas_x = camera.x + (x - i64::from(layout_pos.x)) as f64 / zoom;
                let canvas_y = camera.y + (y - i64::from(layout_pos.y)) as f64 / zoom;
                if !crate::state::within_window_range(canvas_x, canvas_y) {
                    return Err("region lies past the canvas range".to_string());
                }
                let (loc, size) = if zoom > 1.0 {
                    let far_x = canvas_x + w as f64 / zoom;
                    let far_y = canvas_y + h as f64 / zoom;
                    let loc = CanvasLoc::rounded(Point::from((canvas_x.floor(), canvas_y.floor())));
                    (
                        loc,
                        Size::<i32, Logical>::from((
                            (far_x.ceil() - canvas_x.floor()) as i32,
                            (far_y.ceil() - canvas_y.floor()) as i32,
                        )),
                    )
                } else {
                    (
                        CanvasLoc::rounded(Point::from((canvas_x, canvas_y))),
                        Size::<i32, Logical>::from((
                            (w as f64 / zoom).round() as i32,
                            (h as f64 / zoom).round() as i32,
                        )),
                    )
                };
                Ok((CanvasRect::new(loc, size).to_f64(), None))
            } else {
                let size = Size::<i32, Logical>::from((w, h));
                let loc = asciiwm::canvas::rule_to_internal(x, y, size);
                Ok((CanvasRect::new(loc, size).to_f64(), None))
            }
        }
    }
}

fn window_visual_rect(
    state: &AsciiWm,
    window: &smithay::desktop::Window,
) -> Option<Rectangle<f64, Logical>> {
    let loc = state.stage.position_of(window)?;
    let size = window.geometry().size;
    if size.w <= 0 || size.h <= 0 {
        return None;
    }
    let wl_surface = window.wl_surface()?;
    let chrome =
        crate::render::WindowChrome::resolve(state, &wl_surface, state.stage.is_fullscreen(window));
    Some(chrome.reach_around(CanvasRect::new(loc, size).to_f64()))
}

fn snap_rect_to_rect(r: asciiwm::layout::snap::SnapRect) -> Rectangle<f64, Logical> {
    let x = r.x_low.floor();
    let y = r.y_low.floor();
    let w = (r.x_high.ceil() - x).max(1.0);
    let h = (r.y_high.ceil() - y).max(1.0);
    Rectangle::new((x, y).into(), (w, h).into())
}

fn union_rect(a: Rectangle<f64, Logical>, b: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
    let x0 = a.loc.x.min(b.loc.x);
    let y0 = a.loc.y.min(b.loc.y);
    let x1 = (a.loc.x + a.size.w).max(b.loc.x + b.size.w);
    let y1 = (a.loc.y + a.size.h).max(b.loc.y + b.size.h);
    Rectangle::new((x0, y0).into(), (x1 - x0, y1 - y0).into())
}

fn write_reply(stream: &UnixStream, reply: &Reply) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(reply)?;
    bytes.push(b'\n');
    write_line(stream, &bytes, Instant::now() + WRITE_TIMEOUT)
}

fn write_line(mut stream: &UnixStream, mut bytes: &[u8], deadline: Instant) -> std::io::Result<()> {
    while !bytes.is_empty() {
        match stream.write(bytes) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => bytes = &bytes[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => wait_writable(stream, deadline)?,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn wait_writable(stream: &UnixStream, deadline: Instant) -> std::io::Result<()> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(ErrorKind::TimedOut.into());
    }
    let mut pollfd = libc::pollfd {
        fd: stream.as_raw_fd(),
        events: libc::POLLOUT,
        revents: 0,
    };
    let ms = left.as_millis().clamp(1, i32::MAX as u128) as i32;
    match unsafe { libc::poll(&mut pollfd, 1, ms) } {
        0 => Err(ErrorKind::TimedOut.into()),
        -1 => match std::io::Error::last_os_error() {
            e if e.kind() == ErrorKind::Interrupted => Ok(()),
            e => Err(e),
        },
        _ => Ok(()),
    }
}

pub struct Subscriber {
    fd: std::os::fd::RawFd,
    stream: UnixStream,
    partial: Vec<u8>,
    queued: Option<Vec<u8>>,
}

fn subscribe(stream: &UnixStream, state: &mut AsciiWm) -> std::io::Result<()> {
    let clone = match stream.try_clone() {
        Ok(c) => c,
        Err(e) => {
            return write_reply(stream, &Err(format!("cannot subscribe: {e}")));
        }
    };
    write_reply(stream, &Ok(Response::Ok))?;
    let mut bytes = serde_json::to_vec(&Event::State(state_info(state)))?;
    bytes.push(b'\n');
    write_line(stream, &bytes, Instant::now() + WRITE_TIMEOUT)?;
    let fd = stream.as_raw_fd();
    if !state.ipc_subscribers.iter().any(|s| s.fd == fd) {
        state.ipc_subscribers.push(Subscriber {
            fd,
            stream: clone,
            partial: Vec::new(),
            queued: None,
        });
        state.ipc_last_event_hash = None;
    }
    Ok(())
}

pub(crate) fn broadcast_state_event(state: &mut AsciiWm) {
    if state.ipc_subscribers.is_empty() {
        return;
    }
    let Ok(mut bytes) = serde_json::to_vec(&Event::State(state_info(state))) else {
        return;
    };
    bytes.push(b'\n');
    let digest = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut h);
        h.finish()
    };
    if state.ipc_last_event_hash == Some(digest) {
        return;
    }
    state.ipc_last_event_hash = Some(digest);

    let mut subs = std::mem::take(&mut state.ipc_subscribers);
    subs.retain_mut(|sub| {
        if sub.partial.is_empty() {
            sub.partial = bytes.clone();
        } else {
            sub.queued = Some(bytes.clone());
        }
        drain_subscriber(sub)
    });
    state.ipc_subscribers = subs;
}

pub(crate) fn flush_subscriber_outboxes(state: &mut AsciiWm) {
    if state
        .ipc_subscribers
        .iter()
        .all(|s| s.partial.is_empty() && s.queued.is_none())
    {
        return;
    }
    state.ipc_subscribers.retain_mut(drain_subscriber);
}

fn drain_subscriber(sub: &mut Subscriber) -> bool {
    loop {
        if sub.partial.is_empty() {
            match sub.queued.take() {
                Some(next) => sub.partial = next,
                None => return true,
            }
        }
        if !try_drain(&sub.stream, &mut sub.partial) {
            return false;
        }
        if !sub.partial.is_empty() {
            return true;
        }
    }
}

fn try_drain(mut stream: &UnixStream, pending: &mut Vec<u8>) -> bool {
    while !pending.is_empty() {
        match stream.write(pending) {
            Ok(0) => return false,
            Ok(n) => {
                pending.drain(..n);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => return true,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    true
}

fn camera_center(state: &AsciiWm) -> (f64, f64) {
    asciiwm::canvas::viewport_center(state.camera(), state.zoom(), state.get_viewport_size())
}

#[cfg(test)]
mod tests {
    use super::{layout_code, write_line};
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    use std::time::{Duration, Instant};

    #[test]
    fn a_reply_to_a_trickling_reader_gives_up_at_its_deadline_in_total() {
        let (server, mut peer) = UnixStream::pair().unwrap();
        server.set_nonblocking(true).unwrap();
        let reader = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while matches!(peer.read(&mut buf), Ok(n) if n > 0) {
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let start = Instant::now();
        let reply = vec![b'x'; 32 << 20];
        let deadline = start + Duration::from_millis(300);
        assert!(write_line(&server, &reply, deadline).is_err());
        assert!(
            start.elapsed() < Duration::from_millis(1500),
            "gave up after {:?}",
            start.elapsed()
        );
        drop(server);
        reader.join().unwrap();
    }

    #[test]
    fn layout_code_indexes_the_list() {
        assert_eq!(layout_code("us,ru", 0).as_deref(), Some("us"));
        assert_eq!(layout_code("us,ru", 1).as_deref(), Some("ru"));
    }

    #[test]
    fn layout_code_trims_whitespace() {
        assert_eq!(layout_code("us, ru", 1).as_deref(), Some("ru"));
    }

    #[test]
    fn layout_code_rejects_out_of_range_and_empty() {
        assert_eq!(layout_code("us,ru", 2), None);
        assert_eq!(layout_code("us,", 1), None);
    }
}
