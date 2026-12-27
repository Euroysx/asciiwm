use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct ConfigFile {
    pub mod_key: Option<String>,
    pub focus_follows_mouse: Option<bool>,
    pub session: SessionFileConfig,
    pub input: InputConfig,
    pub cursor: CursorConfig,
    pub navigation: NavigationConfig,
    pub canvas: CanvasFileConfig,
    pub zoom: ZoomConfig,
    pub snap: SnapConfig,
    pub output: OutputConfig,
    pub background: BackgroundFileConfig,
    pub decorations: DecorationFileConfig,
    pub effects: EffectsFileConfig,
    pub backend: BackendFileConfig,
    pub autostart: Option<Vec<String>>,
    pub bindings: BindingsFileConfig,
    pub keybindings: Option<HashMap<String, String>>,
    pub mouse: MouseFileConfig,
    pub gestures: GestureFileConfig,
    pub touch: TouchFileConfig,
    pub env: HashMap<String, String>,
    pub xwayland: XwaylandConfig,
    pub window_placement: Option<String>,
    pub focus_placement: Option<String>,
    pub window_rules: Option<Vec<WindowRuleFile>>,
    pub outputs: Option<Vec<OutputRuleFile>>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct BindingsFileConfig {
    pub disable_defaults: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct BackendFileConfig {
    pub render_gpu: Option<String>,
    pub gpus: Option<String>,
    pub wait_for_frame_completion: Option<bool>,
    pub disable_direct_scanout: Option<bool>,
    pub disable_hardware_cursor: Option<bool>,
    pub max_capture_fps: Option<u32>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct EffectsFileConfig {
    pub blur_radius: Option<u32>,
    pub blur_strength: Option<f64>,
    pub animate_blur: Option<bool>,
    pub animate_blur_fps: Option<u32>,
    pub animation_speed: Option<f64>,
    pub animation_scale: Option<f64>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct InputConfig {
    pub keyboard: KeyboardConfig,
    pub trackpad: TrackpadConfig,
    pub mouse: MouseDeviceFileConfig,
    pub touch: TouchDeviceFileConfig,
    pub tablet: TabletDeviceFileConfig,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct TabletDeviceFileConfig {
    pub map_to_output: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct TouchDeviceFileConfig {
    pub enable: Option<bool>,
    pub map_to_output: Option<String>,
    pub devices: Option<Vec<TouchDeviceMapFile>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TouchDeviceMapFile {
    pub name: Option<String>,
    pub map_to_output: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct TrackpadConfig {
    pub tap_to_click: Option<bool>,
    pub natural_scroll: Option<bool>,
    pub tap_and_drag: Option<bool>,
    pub accel_speed: Option<f64>,
    pub accel_profile: Option<String>,
    pub click_method: Option<String>,
    pub disable_while_typing: Option<bool>,
    pub enable: Option<bool>,
    pub disable_on_external_mouse: Option<bool>,
    pub scroll_liftoff_damping: Option<bool>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct MouseDeviceFileConfig {
    pub accel_speed: Option<f64>,
    pub accel_profile: Option<String>,
    pub natural_scroll: Option<bool>,
    pub left_handed: Option<bool>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct KeyboardConfig {
    pub repeat_rate: Option<i32>,
    pub repeat_delay: Option<i32>,
    pub layout: Option<String>,
    pub variant: Option<String>,
    pub options: Option<String>,
    pub model: Option<String>,
    pub layout_independent: Option<bool>,
    pub num_lock: Option<bool>,
    pub caps_lock: Option<bool>,
    pub remember_layout_per_window: Option<bool>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct CursorConfig {
    pub theme: Option<String>,
    pub size: Option<u32>,
    pub inactive_opacity: Option<f64>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct NavigationConfig {
    pub camera_speed: Option<f64>,
    pub animation_speed: Option<f64>,
    pub auto_navigate_on_close: Option<bool>,
    pub auto_navigate_on_click: Option<bool>,
    pub nudge_step: Option<i32>,
    pub resize_step: Option<i32>,
    pub pan_step: Option<f64>,
    pub trackpad_speed: Option<f64>,
    pub mouse_speed: Option<f64>,
    pub touch_speed: Option<f64>,
    pub drift: Option<f64>,
    pub friction: Option<f64>,
    pub anchors: Option<Vec<[f64; 2]>>,
    pub home: Option<[f64; 2]>,
    pub bookmarks: Option<HashMap<String, [f64; 2]>>,
    pub edge_pan: EdgePanConfig,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct EdgePanConfig {
    pub zone: Option<f64>,
    pub speed_min: Option<f64>,
    pub speed_max: Option<f64>,
    pub cursor_pan: Option<bool>,
    pub cursor_zone: Option<f64>,
    pub latency_ms: Option<u64>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct SessionFileConfig {
    pub suspend_on_close: Option<bool>,
    pub restore_windows: Option<RestoreWindowsFile>,
    pub restore_camera: Option<bool>,
    pub restore_bookmarks: Option<bool>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct CanvasFileConfig {
    pub size: Option<CanvasSizeFile>,
    pub void: Option<bool>,
    pub outline: OutputOutlineConfig,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum CanvasSizeFile {
    Fixed([f64; 2]),
    Name(String),
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct ZoomConfig {
    pub step: Option<f64>,
    pub fit_padding: Option<f64>,
    pub reset_on_new_window: Option<bool>,
    pub reset_on_activation: Option<bool>,
    pub touch_speed: Option<f64>,
    pub trackpad_speed: Option<f64>,
    pub mouse_speed: Option<f64>,
    pub interact_min: Option<f64>,
    pub max: Option<f64>,
    pub min: Option<ZoomMinFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum ZoomMinFile {
    Number(f64),
    Name(String),
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct SnapConfig {
    pub enabled: Option<bool>,
    pub gap: Option<f64>,
    pub outer_gap: Option<f64>,
    pub distance: Option<f64>,
    pub break_force: Option<f64>,
    pub corners: Option<bool>,
    pub centers: Option<bool>,
    pub same_edge: Option<bool>,
    pub edge_center: Option<bool>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct OutputConfig {
    pub outline: Option<OutputOutlineConfig>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct OutputOutlineConfig {
    pub color: Option<String>,
    pub thickness: Option<i32>,
    pub opacity: Option<f64>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct BackgroundFileConfig {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub path: Option<String>,
    pub texture: Option<String>,
    pub mirror_tile: Option<bool>,
    pub cache_shader: Option<bool>,
    pub transparent_shader: Option<bool>,
    pub cache_budget_mb: Option<u32>,
    pub animate_fps: Option<u32>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct DecorationFileConfig {
    pub bg_color: Option<String>,
    pub fg_color: Option<String>,
    pub corner_radius: Option<i32>,
    pub default_mode: Option<String>,
    pub border_width: Option<i32>,
    pub border_color: Option<String>,
    pub border_color_focused: Option<String>,
    pub opacity: Option<f64>,
    pub opacity_focused: Option<f64>,
    pub blur: Option<bool>,
    pub shadow: Option<bool>,
    pub title_bar_height: Option<i32>,
    pub font: Option<String>,
    pub font_size: Option<u32>,
    pub font_weight: Option<String>,
    pub title_align: Option<String>,
    pub title_bar_style: Option<String>,
    pub title_bar_glow: Option<String>,
    pub app_background: Option<String>,
    pub app_background_strength: Option<f64>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum PassListFile {
    Bool(bool),
    List(Vec<String>),
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum WidgetFile {
    Bool(bool),
    Name(String),
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum RestoreWindowsFile {
    Bool(bool),
    Name(String),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WindowRuleFile {
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub position: Option<[i64; 2]>,
    pub size: Option<[i32; 2]>,
    pub fullscreen: Option<bool>,
    pub focus_on_open: Option<bool>,
    pub widget: Option<WidgetFile>,
    #[serde(default)]
    pub pinned_to_screen: bool,
    pub suspend_on_close: Option<bool>,
    pub restore_windows: Option<RestoreWindowsFile>,
    #[serde(default)]
    pub preserve_aspect_ratio: bool,
    pub decoration: Option<String>,
    pub blur: Option<bool>,
    pub opacity: Option<f64>,
    pub app_background: Option<String>,
    pub pass_keys: Option<PassListFile>,
    pub pass_mouse: Option<PassListFile>,
    pub border_width: Option<i32>,
    pub border_color: Option<String>,
    pub border_color_focused: Option<String>,
    pub corner_radius: Option<i32>,
    pub shadow: Option<bool>,
    pub output: Option<String>,
    pub layer_order: Option<i32>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct MouseFileConfig {
    pub resize_on_border: Option<bool>,
    pub decoration_resize_snapped: Option<bool>,
    pub decoration_fit_snapped: Option<bool>,
    pub decoration_maximize_snapped: Option<bool>,
    #[serde(rename = "on-window")]
    pub on_window: Option<HashMap<String, String>>,
    #[serde(rename = "on-canvas")]
    pub on_canvas: Option<HashMap<String, String>>,
    pub anywhere: Option<HashMap<String, String>>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct GestureFileConfig {
    pub swipe_threshold: Option<f64>,
    pub pinch_in_threshold: Option<f64>,
    pub pinch_out_threshold: Option<f64>,
    #[serde(rename = "on-window")]
    pub on_window: Option<HashMap<String, String>>,
    #[serde(rename = "on-canvas")]
    pub on_canvas: Option<HashMap<String, String>>,
    pub anywhere: Option<HashMap<String, String>>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct TouchFileConfig {
    pub swipe_threshold: Option<f64>,
    pub pinch_in_threshold: Option<f64>,
    pub pinch_out_threshold: Option<f64>,
    pub tap_time: Option<i32>,
    pub double_tap_time: Option<i32>,
    pub hold_time: Option<i32>,
    pub tap_travel: Option<f64>,
    #[serde(rename = "on-window")]
    pub on_window: Option<HashMap<String, String>>,
    #[serde(rename = "on-canvas")]
    pub on_canvas: Option<HashMap<String, String>>,
    pub anywhere: Option<HashMap<String, String>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OutputRuleFile {
    pub name: String,
    pub scale: Option<f64>,
    pub transform: Option<String>,
    pub position: Option<::toml::Value>,
    pub mode: Option<String>,
    pub hot_corners: Option<HotCornersFile>,
    pub focus_placement: Option<String>,
    pub outer_gap: Option<f64>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct HotCornersFile {
    pub threshold: Option<f64>,
    pub top_left: Option<String>,
    pub top_right: Option<String>,
    pub bottom_left: Option<String>,
    pub bottom_right: Option<String>,
    pub disable_when_fullscreen: Option<bool>,
    pub disable_while_dragging: Option<bool>,
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct XwaylandConfig {
    pub enabled: bool,
    pub path: String,
}

impl Default for XwaylandConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            path: "xwayland-satellite".to_string(),
        }
    }
}

static CONFIG_PATH_OVERRIDE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

pub fn set_config_path(path: &std::path::Path) {
    let _ = CONFIG_PATH_OVERRIDE.set(expand_config_path(path.as_os_str().to_owned()));
}

pub fn config_path() -> std::path::PathBuf {
    if let Some(path) = CONFIG_PATH_OVERRIDE.get() {
        return path.clone();
    }
    if let Some(p) = std::env::var_os("ASCIIWM_CONFIG") {
        return expand_config_path(p);
    }
    config_path_in(
        std::env::var("XDG_CONFIG_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    )
}

pub fn config_path_in(xdg_config_home: Option<&str>, home: Option<&str>) -> std::path::PathBuf {
    let config_dir = match xdg_config_home.filter(|dir| std::path::Path::new(dir).is_absolute()) {
        Some(dir) => dir.to_string(),
        None => format!("{}/.config", home.unwrap_or(".")),
    };
    std::path::PathBuf::from(config_dir).join("asciiwm/config.toml")
}

fn expand_config_path(path: std::ffi::OsString) -> std::path::PathBuf {
    match path.into_string() {
        Ok(p) => std::path::PathBuf::from(expand_tilde(&p)),
        Err(p) => std::path::PathBuf::from(p),
    }
}

pub fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/")
        && let Ok(home) = std::env::var("HOME")
    {
        return format!("{home}/{rest}");
    }
    path.to_string()
}
