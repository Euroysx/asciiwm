use serde::Serialize;
use smithay::utils::{Logical, Point, Size};
use smithay::wayland::seat::WaylandFocus;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use asciiwm::window_ext::WindowExt;

use crate::ipc::protocol::{
    CanvasInfo, CanvasLayerInfo, OutputFullscreen, OutputPinned, WindowInfo, WindowMode,
};

use super::{CameraSeed, AsciiWm, StageWindow, output_logical_size, output_state};

pub(crate) const STATE_FILE_NAME: &str = "state";

pub(crate) const STATE_FILE_WRITE_INTERVAL: Duration = Duration::from_millis(100);

pub struct StateFileBaseline {
    pub cameras: HashMap<String, (Point<f64, Logical>, f64)>,
    pub last_write: Instant,
    pub layout: String,
    pub locks: (bool, bool),
    pub windows: Vec<WindowInfo>,
    pub layer_count: usize,
    pub pinned: Vec<(u64, String, [i32; 2], [i32; 2])>,
    pub fullscreen: Vec<(String, u64, String)>,
    pub canvas_layers: Vec<(String, [i64; 2], [i32; 2])>,
    pub active_output: Option<String>,
    pub canvas: CanvasInfo,
    pub dir: Option<std::path::PathBuf>,
}

impl StateFileBaseline {
    pub fn new() -> Self {
        Self {
            cameras: HashMap::new(),
            last_write: Instant::now(),
            layout: String::new(),
            locks: (false, false),
            windows: Vec::new(),
            layer_count: 0,
            pinned: Vec::new(),
            fullscreen: Vec::new(),
            canvas_layers: Vec::new(),
            active_output: None,
            canvas: CanvasInfo::default(),
            dir: None,
        }
    }
}

pub(crate) fn viewport_moved(
    (was_camera, was_zoom): (Point<f64, Logical>, f64),
    (camera, zoom): (Point<f64, Logical>, f64),
) -> bool {
    const CAMERA_EPSILON: f64 = 0.5;
    const ZOOM_EPSILON: f64 = 0.001;
    (camera.x - was_camera.x).abs() >= CAMERA_EPSILON
        || (camera.y - was_camera.y).abs() >= CAMERA_EPSILON
        || (zoom - was_zoom).abs() >= ZOOM_EPSILON
}

#[derive(Serialize)]
struct FullscreenInfo {
    id: u64,
    app_id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pid: Option<u32>,
}

#[derive(Serialize)]
struct PinnedInfo {
    id: u64,
    app_id: String,
    title: String,
    position: [i32; 2],
    size: [i32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pid: Option<u32>,
}

fn window_app_id_title(
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
) -> (String, String) {
    smithay::wayland::compositor::with_states(surface, |states| {
        states
            .data_map
            .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
            .and_then(|d| d.lock().ok())
            .map(|g| {
                (
                    g.app_id.clone().unwrap_or_default(),
                    g.title.clone().unwrap_or_default(),
                )
            })
            .unwrap_or_default()
    })
}

fn window_list_changed(a: &[WindowInfo], b: &[WindowInfo]) -> bool {
    a.len() != b.len()
        || a.iter().zip(b).any(|(x, y)| {
            x.id != y.id
                || x.app_id != y.app_id
                || x.position != y.position
                || x.size != y.size
                || x.is_focused != y.is_focused
                || x.is_widget != y.is_widget
                || x.suspended != y.suspended
                || x.mode != y.mode
                || x.pid != y.pid
        })
}

fn window_titles_changed(a: &[WindowInfo], b: &[WindowInfo]) -> bool {
    a.iter().zip(b).any(|(x, y)| x.title != y.title)
}

impl AsciiWm {
    fn window_mode(&self, window: &StageWindow) -> WindowMode {
        let fit = self.stage.is_fit(window);
        let fill = self.stage.is_fill(window);
        if fit {
            WindowMode::Fit
        } else if fill {
            WindowMode::Fill
        } else {
            WindowMode::Normal
        }
    }

    pub(crate) fn client_pid(
        &self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) -> Option<u32> {
        use smithay::reexports::wayland_server::Resource;
        let credentials = surface
            .client()?
            .get_credentials(&self.display_handle)
            .ok()?;
        u32::try_from(credentials.pid).ok()
    }

    pub fn window_inventory(&self) -> Vec<WindowInfo> {
        let focused = self.focused_window();
        let focused_suspended = self.gated_suspended_focus();
        let mut windows: Vec<WindowInfo> = Vec::new();
        for window in self.stage.windows() {
            if let Some(s) = window.suspended() {
                let loc = self.stage.position_of(window).unwrap_or_default();
                let chrome = self.element_chrome(window);
                let (rx, ry) = asciiwm::canvas::content_to_rule(loc, s.size.get(), chrome);
                let size = chrome.frame_size(s.size.get());
                windows.push(WindowInfo {
                    id: self
                        .stage
                        .id_of(window)
                        .expect("window from stage.windows() has an id")
                        .0,
                    app_id: s.identity.app_id.clone(),
                    title: String::new(),
                    position: [rx, ry],
                    size: [size.w, size.h],
                    is_focused: focused_suspended == Some(s.id),
                    is_widget: false,
                    suspended: true,
                    mode: self.window_mode(window),
                    pid: None,
                });
                continue;
            }
            let Some(surface) = window.wl_surface() else {
                continue;
            };
            if self.is_pinned(window) || self.is_window_fullscreen(window) {
                continue;
            }
            if self.queues_geometry_request(&surface) {
                continue;
            }
            let (app_id, title) = window_app_id_title(&surface);
            let loc = self.stage.position_of(window).unwrap_or_default();
            let chrome = self.element_chrome(window);
            let (rx, ry) = asciiwm::canvas::content_to_rule(loc, window.geometry().size, chrome);
            let size = chrome.frame_size(window.geometry().size);
            windows.push(WindowInfo {
                id: self
                    .stage
                    .id_of(window)
                    .expect("window from stage.windows() has an id")
                    .0,
                app_id,
                title,
                position: [rx, ry],
                size: [size.w, size.h],
                is_focused: focused.as_ref().is_some_and(|f| window == f),
                is_widget: window.is_widget(),
                suspended: false,
                mode: self.window_mode(window),
                pid: self.client_pid(&surface),
            });
        }
        if let Some(idx) = windows.iter().position(|w| w.is_focused) {
            let w = windows.remove(idx);
            windows.insert(0, w);
        }
        windows
    }

    pub fn layer_inventory(&self) -> (Vec<String>, Vec<CanvasLayerInfo>) {
        let mut layers: Vec<String> = Vec::new();
        for output in self.space.outputs() {
            let layer_map = smithay::desktop::layer_map_for_output(output);
            for layer in layer_map.layers() {
                let ns = layer.namespace().to_string();
                if !ns.is_empty() && !layers.contains(&ns) {
                    layers.push(ns);
                }
            }
        }

        let mut canvas_layers: Vec<CanvasLayerInfo> = self
            .canvas_layers
            .iter()
            .enumerate()
            .filter_map(|(idx, cl)| {
                let pos = cl.position?;
                let chrome = self.canvas_layer_chrome(idx);
                let (rx, ry) =
                    asciiwm::canvas::content_to_rule(pos, cl.surface.bbox().size, chrome);
                let size = chrome.frame_size(cl.surface.bbox().size);
                Some(CanvasLayerInfo {
                    app_id: cl.namespace.clone(),
                    position: [rx, ry],
                    size: [size.w, size.h],
                })
            })
            .collect();
        canvas_layers.sort_by(|a, b| (&a.app_id, a.position).cmp(&(&b.app_id, b.position)));
        (layers, canvas_layers)
    }

    pub fn screen_space_inventory(&self) -> (Vec<OutputFullscreen>, Vec<OutputPinned>) {
        let mut fullscreen: Vec<OutputFullscreen> = Vec::new();
        for (output, fs) in self.stage.fullscreen_entries() {
            let Some(id) = self.stage.id_of(&fs.window) else {
                continue;
            };
            if let Some(surface) = fs.window.wl_surface() {
                let (app_id, title) = window_app_id_title(&surface);
                fullscreen.push(OutputFullscreen {
                    id: id.0,
                    output: output.clone(),
                    app_id,
                    title,
                    pid: self.client_pid(&surface),
                });
            }
        }
        fullscreen.sort_by(|a, b| (&a.output, &a.app_id).cmp(&(&b.output, &b.app_id)));

        let mut pinned: Vec<OutputPinned> = Vec::new();
        for window in self.stage.windows() {
            let Some(surface) = window.wl_surface() else {
                continue;
            };
            let Some(p) = self.stage.pin_of(window) else {
                continue;
            };
            let (app_id, title) = window_app_id_title(&surface);
            let chrome = self.element_chrome(window);
            let Some((rx, ry)) = self.pinned_rule_coords(p, window.geometry().size, chrome) else {
                continue;
            };
            let size = chrome.frame_size(window.geometry().size);
            pinned.push(OutputPinned {
                id: self
                    .stage
                    .id_of(window)
                    .expect("window from stage.windows() has an id")
                    .0,
                output: p.output.clone(),
                app_id,
                title,
                position: [rx, ry],
                size: [size.w, size.h],
                pid: self.client_pid(&surface),
            });
        }
        pinned.sort_by(|a, b| (&a.output, a.position).cmp(&(&b.output, b.position)));

        (fullscreen, pinned)
    }

    fn pinned_rule_coords(
        &self,
        pin: &asciiwm::stage::PinnedSite,
        size: Size<i32, Logical>,
        chrome: asciiwm::canvas::Chrome,
    ) -> Option<(i32, i32)> {
        let output = self.output_by_name(&pin.output)?;
        let out_size = output_logical_size(&output);
        Some(asciiwm::canvas::screen_top_left_to_rule(
            chrome.frame_loc(pin.screen_pos),
            chrome.frame_size(size),
            out_size,
        ))
    }

    pub(crate) fn lock_state(&self) -> (bool, bool) {
        let mods = self.seat.get_keyboard().unwrap().modifier_state();
        (mods.caps_lock, mods.num_lock)
    }

    pub fn write_state_file_if_dirty(&mut self) {
        let throttle_elapsed = self.state_file.last_write.elapsed() >= STATE_FILE_WRITE_INTERVAL;
        if !throttle_elapsed && self.ipc_subscribers.is_empty() {
            return;
        }

        crate::ipc::flush_subscriber_outboxes(self);

        let window_fps = self.window_inventory();

        let (layers, canvas_layer_infos) = self.layer_inventory();
        let canvas_sig: Vec<(String, [i64; 2], [i32; 2])> = canvas_layer_infos
            .iter()
            .map(|c| (c.app_id.clone(), c.position, c.size))
            .collect();

        let mut pinned_by_output: HashMap<String, Vec<PinnedInfo>> = HashMap::new();
        for window in self.stage.windows() {
            let Some(surface) = window.wl_surface() else {
                continue;
            };
            let Some(p) = self.stage.pin_of(window) else {
                continue;
            };
            let (app_id, title) = window_app_id_title(&surface);
            let chrome = self.element_chrome(window);
            let Some((rx, ry)) = self.pinned_rule_coords(p, window.geometry().size, chrome) else {
                continue;
            };
            let size = chrome.frame_size(window.geometry().size);
            let id = self
                .stage
                .id_of(window)
                .expect("window from stage.windows() has an id")
                .0;
            pinned_by_output
                .entry(p.output.clone())
                .or_default()
                .push(PinnedInfo {
                    id,
                    app_id,
                    title,
                    position: [rx, ry],
                    size: [size.w, size.h],
                    pid: self.client_pid(&surface),
                });
        }

        let mut fullscreen_by_output: HashMap<String, FullscreenInfo> = HashMap::new();
        for (output, fs) in self.stage.fullscreen_entries() {
            let Some(id) = self.stage.id_of(&fs.window) else {
                continue;
            };
            if let Some(surface) = fs.window.wl_surface() {
                let (app_id, title) = window_app_id_title(&surface);
                fullscreen_by_output.insert(
                    output.clone(),
                    FullscreenInfo {
                        id: id.0,
                        app_id,
                        title,
                        pid: self.client_pid(&surface),
                    },
                );
            }
        }

        let mut pinned_sig: Vec<(u64, String, [i32; 2], [i32; 2])> = Vec::new();
        for (name, pins) in &pinned_by_output {
            for p in pins {
                pinned_sig.push((p.id, name.clone(), p.position, p.size));
            }
        }
        pinned_sig.sort();
        let mut fullscreen_sig: Vec<(String, u64, String)> = fullscreen_by_output
            .iter()
            .map(|(name, f)| (name.clone(), f.id, f.app_id.clone()))
            .collect();
        fullscreen_sig.sort();

        let keyboard_dirty = self.state_file.layout != self.active_layout
            || self.state_file.locks != self.lock_state();
        let mut any_output_dirty = false;
        for output in self.space.outputs() {
            let os = output_state(output);
            let name = output.name();
            let (cam, z) = (os.camera, os.zoom);
            drop(os);
            if let Some(&cached) = self.state_file.cameras.get(&name) {
                if viewport_moved(cached, (cam, z)) {
                    any_output_dirty = true;
                    break;
                }
            } else {
                any_output_dirty = true;
                break;
            }
        }
        let windows_dirty = window_list_changed(&window_fps, &self.state_file.windows)
            || layers.len() != self.state_file.layer_count
            || canvas_sig != self.state_file.canvas_layers;
        let screen_space_dirty =
            pinned_sig != self.state_file.pinned || fullscreen_sig != self.state_file.fullscreen;

        let titles_dirty = window_titles_changed(&window_fps, &self.state_file.windows);
        let active_name = self.active_output().map(|o| o.name());
        let active_dirty = active_name != self.state_file.active_output;
        let incumbent_dirty = std::mem::take(&mut self.active_bookmark_dirty);
        let canvas = crate::ipc::canvas_info(self);
        let canvas_dirty = canvas != self.state_file.canvas;
        self.state_file.canvas = canvas;

        if !keyboard_dirty
            && !any_output_dirty
            && !windows_dirty
            && !screen_space_dirty
            && !active_dirty
        {
            if titles_dirty || incumbent_dirty || canvas_dirty {
                crate::ipc::broadcast_state_event(self);
                if titles_dirty {
                    self.state_file.windows = window_fps;
                }
            }
            return;
        }
        crate::ipc::broadcast_state_event(self);

        if !throttle_elapsed {
            return;
        }
        self.state_file.last_write = Instant::now();

        let z = self.zoom();
        let vp = self.get_viewport_size();
        let (cx, cy) = asciiwm::canvas::viewport_center(self.camera(), z, vp);

        let layout_short = crate::ipc::active_layout_short(self);
        let on_off = |on: bool| if on { "on" } else { "off" };
        let (caps_lock, num_lock) = self.lock_state();
        let mut content = format!(
            "x={cx:.0}\ny={cy:.0}\nzoom={z:.3}\nlayout={}\nlayout_short={layout_short}\ncaps_lock={}\nnum_lock={}\n",
            self.active_layout,
            on_off(caps_lock),
            on_off(num_lock),
        );

        if let Some(output) = self.active_output() {
            let home_return = output_state(&output).home_return.clone();
            if let Some(ref ret) = home_return {
                let sz = ret.zoom;
                let (sx, sy) = asciiwm::canvas::viewport_center(ret.camera, sz, vp);
                content += &format!("saved_x={sx:.0}\nsaved_y={sy:.0}\nsaved_zoom={sz:.3}\n");
            }
        }

        if !window_fps.is_empty()
            && let Ok(json) = serde_json::to_string(&window_fps)
        {
            content += "windows=";
            content += &json;
            content.push('\n');
        }

        let layers_line = state_file_layers(&layers);
        if !layers_line.is_empty() {
            content += &format!("layers={layers_line}\n");
        }

        if !canvas_layer_infos.is_empty()
            && let Ok(json) = serde_json::to_string(&canvas_layer_infos)
        {
            content += &format!("canvas_layers={json}\n");
        }

        for output in self.space.outputs() {
            let name = output.name();
            let (cam, z) = {
                let os = output_state(output);
                (os.camera, os.zoom)
            };
            content += &per_output_camera_lines(&name, cam, z, output_logical_size(output));

            if let Some(info) = fullscreen_by_output.get(&name)
                && let Ok(json) = serde_json::to_string(info)
            {
                content += &format!("outputs.{name}.fullscreen={json}\n");
            }

            if let Some(pins) = pinned_by_output.get(&name)
                && let Ok(json) = serde_json::to_string(pins)
            {
                content += &format!("outputs.{name}.pinned={json}\n");
            }
        }

        let written = match &self.state_file.dir {
            Some(dir) => {
                std::fs::create_dir_all(dir).is_ok()
                    && asciiwm::session::write_private(
                        &state_tmp_path(dir),
                        &dir.join(STATE_FILE_NAME),
                        content.as_bytes(),
                        false,
                    )
                    .is_ok()
            }
            None => true,
        };
        if written {
            self.state_file.layer_count = layers.len();
            for output in self.space.outputs() {
                let os = output_state(output);
                self.state_file
                    .cameras
                    .insert(output.name(), (os.camera, os.zoom));
            }
            self.state_file.layout = self.active_layout.clone();
            self.state_file.locks = self.lock_state();
            self.state_file.windows = window_fps;
            self.state_file.pinned = pinned_sig;
            self.state_file.fullscreen = fullscreen_sig;
            self.state_file.canvas_layers = canvas_sig;
            self.state_file.active_output = active_name;
        }
    }
}

fn state_file_layers(layers: &[String]) -> String {
    layers
        .iter()
        .map(|ns| {
            ns.chars()
                .filter(|c| !c.is_control() && *c != ',')
                .collect::<String>()
        })
        .filter(|ns| !ns.is_empty())
        .collect::<Vec<_>>()
        .join(",")
}

fn per_output_camera_lines(
    name: &str,
    camera: Point<f64, Logical>,
    zoom: f64,
    logical: Size<i32, Logical>,
) -> String {
    let (cx, cy) = asciiwm::canvas::viewport_center(camera, zoom, logical);
    format!(
        "outputs.{name}.camera_x={cx:.1}\noutputs.{name}.camera_y={cy:.1}\noutputs.{name}.zoom={zoom:.3}\n"
    )
}

pub fn state_file_dir_for(
    backend: &str,
    runtime_dir: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    if backend != "udev" {
        return None;
    }
    runtime_dir.map(|dir| dir.join("asciiwm"))
}

fn state_tmp_path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join(format!("{STATE_FILE_NAME}.{}.tmp", std::process::id()))
}

fn state_file_dir() -> Option<std::path::PathBuf> {
    std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .map(|d| std::path::PathBuf::from(d).join("asciiwm"))
}

impl AsciiWm {
    pub fn remove_state_file(&self) {
        if let Some(dir) = &self.state_file.dir {
            let _ = std::fs::remove_file(dir.join(STATE_FILE_NAME));
            let _ = std::fs::remove_file(state_tmp_path(dir));
        }
    }
}

pub fn read_all_per_output_state() -> HashMap<String, (CameraSeed, f64)> {
    let Some(dir) = state_file_dir() else {
        return HashMap::new();
    };
    let Ok(content) = std::fs::read_to_string(dir.join(STATE_FILE_NAME)) else {
        return HashMap::new();
    };
    parse_per_output_state(&content)
}

fn parse_per_output_state(content: &str) -> HashMap<String, (CameraSeed, f64)> {
    let mut result = HashMap::new();
    type Partial = (Option<f64>, Option<f64>, Option<f64>);
    let mut entries: HashMap<String, Partial> = HashMap::new();
    for line in content.lines() {
        let Some(rest) = line.strip_prefix("outputs.") else {
            continue;
        };
        let Some((name_and_key, val_str)) = rest.split_once('=') else {
            continue;
        };
        let Ok(val) = val_str.parse::<f64>() else {
            continue;
        };
        if let Some(name) = name_and_key.strip_suffix(".camera_x") {
            entries.entry(name.to_string()).or_default().0 = Some(val);
        } else if let Some(name) = name_and_key.strip_suffix(".camera_y") {
            entries.entry(name.to_string()).or_default().1 = Some(val);
        } else if let Some(name) = name_and_key.strip_suffix(".zoom") {
            entries.entry(name.to_string()).or_default().2 = Some(val);
        }
    }
    for (name, (cx, cy, z)) in entries {
        if let (Some(x), Some(y), Some(zoom)) = (cx, cy, z) {
            result.insert(name, (CameraSeed::Center { x, y }, zoom));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_udev_backend_keeps_a_state_file() {
        let runtime = || Some(std::path::PathBuf::from("/run/user/1000"));
        assert_eq!(
            state_file_dir_for("udev", runtime()),
            Some(std::path::PathBuf::from("/run/user/1000/asciiwm"))
        );
        for nested in ["winit", "x11", "Udev"] {
            assert_eq!(
                state_file_dir_for(nested, runtime()),
                None,
                "a nested instance ({nested}) must leave the session's file alone"
            );
        }
        assert_eq!(state_file_dir_for("udev", None), None);
    }

    #[test]
    fn layer_namespaces_cannot_forge_or_split_state_file_lines() {
        let layers = [
            "waybar".to_string(),
            "evil\nx=1e9".to_string(),
            "a,b".to_string(),
            "\u{7}\r".to_string(),
        ];
        assert_eq!(state_file_layers(&layers), "waybar,evilx=1e9,ab");
    }

    fn win(id: u64, title: &str) -> WindowInfo {
        WindowInfo {
            id,
            app_id: "app".into(),
            title: title.into(),
            position: [0, 0],
            size: [100, 100],
            is_focused: false,
            is_widget: false,
            suspended: false,
            mode: WindowMode::Normal,
            pid: None,
        }
    }

    #[test]
    fn viewport_motion_thresholds_hold_for_both_detectors() {
        let at = |x: f64, y: f64, zoom: f64| (Point::from((x, y)), zoom);
        let origin = at(0.0, 0.0, 1.0);

        assert!(viewport_moved(origin, at(0.5, 0.0, 1.0)));
        assert!(viewport_moved(origin, at(0.0, -0.5, 1.0)));
        assert!(!viewport_moved(origin, at(0.49, 0.49, 1.0)));
        assert!(viewport_moved(origin, at(0.0, 0.0, 0.999)));
        assert!(!viewport_moved(origin, at(0.0, 0.0, 0.9995)));

        let nan = at(f64::NAN, 0.0, 1.0);
        assert!(!viewport_moved(origin, nan));
        assert!(!viewport_moved(nan, nan));
    }

    #[test]
    fn titles_changed_detects_title_only_diff() {
        let a = vec![win(1, "one"), win(2, "two")];
        let b = vec![win(1, "one"), win(2, "TWO")];
        assert!(window_titles_changed(&a, &b));
    }

    #[test]
    fn titles_changed_ignores_equal_titles() {
        let a = vec![win(1, "one"), win(2, "two")];
        let b = vec![win(1, "one"), win(2, "two")];
        assert!(!window_titles_changed(&a, &b));
    }

    #[test]
    fn per_output_camera_publishes_the_viewport_center() {
        let logical = Size::from((1920, 1080));
        let camera = Point::from((-1234.0, -5678.0));
        let zoom = 0.75;

        let content = per_output_camera_lines("eDP-1", camera, zoom, logical);
        assert!(
            content.contains("outputs.eDP-1.camera_x=46.0\n")
                && content.contains("outputs.eDP-1.camera_y=4958.0\n"),
            "camera is published as the Y-up viewport centre, not the internal \
             top-left camera: {content}"
        );
        assert!(content.contains("outputs.eDP-1.zoom=0.750\n"));

        let (seed, parsed_zoom) = parse_per_output_state(&content)["eDP-1"];
        assert_eq!(parsed_zoom, zoom);
        let resolved = seed.resolve(parsed_zoom, logical);
        assert!(
            (resolved.x - camera.x).abs() < 0.1 && (resolved.y - camera.y).abs() < 0.1,
            "round trip landed at {resolved:?}"
        );
    }

    #[test]
    fn list_changed_detects_suspend_transition() {
        let a = vec![win(1, "one")];
        let mut b = a.clone();
        b[0].suspended = true;
        assert!(window_list_changed(&a, &b));
    }

    #[test]
    fn list_changed_detects_mode_only_diff() {
        let a = vec![win(1, "one")];
        let mut b = a.clone();
        b[0].mode = WindowMode::Fill;
        assert!(window_list_changed(&a, &b));
    }

    #[test]
    fn list_changed_detects_pid_only_diff() {
        let mut a = vec![win(1, "one")];
        a[0].pid = Some(4242);
        let mut b = a.clone();
        b[0].pid = None;
        assert!(window_list_changed(&a, &b));
    }
}
