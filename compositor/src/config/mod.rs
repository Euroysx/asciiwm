mod defaults;
mod display;

mod parse;
mod parse_helpers;
mod system_keyboard;
mod toml;
mod types;

pub use parse::{
    ACTION_NAMES, mouse_action_fits, parse_action, parse_direction, parse_gesture_binding,
    parse_gesture_config_entry, parse_gesture_trigger, parse_key_combo, parse_mouse_action,
    parse_mouse_binding, parse_tap_combo, parse_touch_config_entry, parse_touch_trigger,
};
pub use system_keyboard::{LOCALE1_PROPERTIES, SystemKeyboard, parse_locale1_json};
pub use toml::{config_path, config_path_in, set_config_path};
pub use types::*;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use smithay::backend::input::AxisSource;
use smithay::input::keyboard::{Keysym, ModifiersState};
use smithay::utils::{Logical, Point};

use crate::canvas::{CAMERA_LIMIT, NATIVE_ZOOM, ZOOM_MAX_LIMIT};
use defaults::{
    default_bindings, default_gesture_bindings, default_mouse_bindings, default_touch_bindings,
};
use parse::names_modifier;
use parse_helpers::{
    Warnings, clamp_warn, collect_warn, corrected_warn, finite_non_negative, non_negative,
    non_negative_or_inf, parse_backend_config, parse_canvas_size, parse_decoration_config,
    parse_effects_config, parse_focus_placement, parse_output_outline, parse_output_rule,
    parse_pattern, parse_restore_windows, parse_window_rule, parse_zoom_min, positive_or_default,
};
use system_keyboard::switch_chord;
use toml::{ConfigFile, PassListFile, expand_tilde};

pub const TOOLKIT_DEFAULTS: &[(&str, &str)] = &[
    ("MOZ_ENABLE_WAYLAND", "1"),
    ("QT_QPA_PLATFORM", "wayland;xcb"),
    ("SDL_VIDEODRIVER", "wayland,x11"),
    ("GDK_BACKEND", "wayland,x11"),
    ("ELECTRON_OZONE_PLATFORM_HINT", "wayland"),
];

const DEFAULT_BOOKMARKS: &[(&str, [f64; 2])] = &[
    ("1", [-1750.0, 1750.0]),
    ("2", [1750.0, 1750.0]),
    ("3", [1750.0, -1750.0]),
    ("4", [-1750.0, -1750.0]),
];

fn swipe_direction_fingers(trigger: &GestureTrigger) -> Option<u32> {
    match trigger {
        GestureTrigger::SwipeUp { fingers }
        | GestureTrigger::SwipeDown { fingers }
        | GestureTrigger::SwipeLeft { fingers }
        | GestureTrigger::SwipeRight { fingers } => Some(*fingers),
        _ => None,
    }
}

fn base_swipe_str(combo: &str) -> String {
    let lower = combo.to_lowercase();
    for suffix in ["-up", "-down", "-left", "-right"] {
        if lower.ends_with(suffix) {
            return combo[..combo.len() - suffix.len()].to_string();
        }
    }
    combo.to_string()
}

fn shadowed_direction_bindings<K: Eq + Hash + Clone>(
    bindings: &ContextBindings<K, GestureConfigEntry>,
    candidates: &[(BindingContext, K, String)],
    base_key: impl Fn(&K) -> Option<K>,
) -> Vec<(BindingContext, String, String)> {
    let mut warned: HashSet<(BindingContext, String)> = HashSet::new();
    let mut out = Vec::new();
    for (ctx, key, combo) in candidates {
        let Some(base) = base_key(key) else {
            continue;
        };
        let present = match ctx {
            BindingContext::OnWindow => bindings.on_window.contains_key(key),
            BindingContext::OnCanvas => bindings.on_canvas.contains_key(key),
            BindingContext::Anywhere => bindings.anywhere.contains_key(key),
        };
        if !present {
            continue;
        }
        let reachable = match ctx {
            BindingContext::Anywhere => vec![BindingContext::OnWindow, BindingContext::OnCanvas],
            other => vec![*other],
        };
        let shadowed = reachable.iter().all(|cc| {
            matches!(
                bindings.lookup(&base, *cc),
                Some(GestureConfigEntry::Continuous(_))
            )
        });
        if shadowed && warned.insert((*ctx, combo.clone())) {
            out.push((*ctx, combo.clone(), base_swipe_str(combo)));
        }
    }
    out
}

fn merge_context_bindings<K: Eq + Hash + Clone, V>(
    bindings: &mut ContextBindings<K, V>,
    tables: [(BindingContext, Option<HashMap<String, String>>); 3],
    parse_key: impl Fn(&str) -> Result<K, String>,
    parse_value: impl Fn(&K, &str, &str) -> Result<V, String>,
    errors: &mut Warnings,
) -> Vec<(BindingContext, K, String)> {
    let mut inserted = Vec::new();
    for (ctx, table) in tables {
        let Some(entries) = table else {
            continue;
        };
        for (key_str, action_str) in &in_apply_order(entries) {
            let key = match parse_key(key_str) {
                Ok(key) => key,
                Err(msg) => {
                    collect_warn(errors, msg);
                    continue;
                }
            };
            if action_str == "none" {
                bindings.remove(ctx, &key);
                continue;
            }
            match parse_value(&key, key_str, action_str) {
                Ok(value) => {
                    inserted.push((ctx, key.clone(), key_str.clone()));
                    bindings.insert(ctx, key, value);
                }
                Err(msg) => collect_warn(errors, msg),
            }
        }
    }
    inserted
}

fn in_apply_order(table: HashMap<String, String>) -> Vec<(String, String)> {
    let mut entries: Vec<_> = table.into_iter().collect();
    entries.sort_by_cached_key(|(combo, _)| (names_modifier(combo, "alt"), combo.clone()));
    entries
}

fn skip_mod_alt_combos(raw: &mut ConfigFile, warn: bool, errors: &mut Warnings) {
    let mut skipped = BTreeSet::new();
    let mut keep = |combo: &str| {
        let keep = !(names_modifier(combo, "mod") && names_modifier(combo, "alt"));
        if !keep {
            skipped.insert(combo.to_owned());
        }
        keep
    };
    for table in [
        &mut raw.keybindings,
        &mut raw.mouse.on_window,
        &mut raw.mouse.on_canvas,
        &mut raw.mouse.anywhere,
        &mut raw.gestures.on_window,
        &mut raw.gestures.on_canvas,
        &mut raw.gestures.anywhere,
    ]
    .into_iter()
    .flatten()
    {
        table.retain(|combo, _| keep(combo));
    }
    for rule in raw.window_rules.iter_mut().flatten() {
        for pass in [&mut rule.pass_keys, &mut rule.pass_mouse] {
            if let Some(PassListFile::List(combos)) = pass {
                combos.retain(|combo| keep(combo));
            }
        }
    }
    for combo in skipped {
        let msg = format!(
            "config: '{combo}' names both mod and alt, the same key while mod is alt; skipping it"
        );
        if warn {
            collect_warn(errors, msg);
        } else {
            tracing::warn!("{msg}");
        }
    }
}

fn context_table(context: BindingContext) -> &'static str {
    match context {
        BindingContext::OnWindow => "on-window",
        BindingContext::OnCanvas => "on-canvas",
        BindingContext::Anywhere => "anywhere",
    }
}

#[derive(Debug, PartialEq)]
pub struct SessionConfig {
    pub suspend_on_close: bool,
    pub restore_windows: RestoreWindows,
    pub restore_camera: bool,
    pub restore_bookmarks: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TabletSettings {
    pub map_to_output: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct Config {
    pub mod_key: ModKey,
    pub focus_follows_mouse: bool,
    pub session: SessionConfig,
    pub trackpad_speed: f64,
    pub mouse_speed: f64,
    pub touch_speed: f64,
    pub drift: f64,
    pub nudge_step: i32,
    pub resize_step: i32,
    pub pan_step: f64,
    pub repeat_delay: i32,
    pub repeat_rate: i32,
    pub edge_zone: f64,
    pub edge_pan_min: f64,
    pub edge_pan_max: f64,
    pub edge_pan_cursor: bool,
    pub edge_pan_cursor_zone: f64,
    pub edge_pan_latency_ms: u64,
    pub camera_speed: f64,
    pub auto_navigate_on_close: bool,
    pub auto_navigate_on_click: bool,
    pub cycle_hold: Modifiers,
    pub zoom_step: f64,
    pub zoom_touch_speed: f64,
    pub zoom_trackpad_speed: f64,
    pub zoom_mouse_speed: f64,
    pub zoom_fit_padding: f64,
    pub zoom_reset_on_new_window: bool,
    pub zoom_reset_on_activation: bool,
    pub zoom_interact_min: f64,
    pub zoom_max: f64,
    pub zoom_min: ZoomMin,
    pub snap_enabled: bool,
    pub snap_gap: f64,
    snap_outer_gap: f64,
    pub snap_distance: f64,
    pub snap_break_force: f64,
    pub snap_corners: bool,
    pub snap_centers: bool,
    pub background: BackgroundConfig,
    pub trackpad: TrackpadSettings,
    pub mouse_device: MouseDeviceSettings,
    pub touch: TouchSettings,
    pub tablet: TabletSettings,
    pub gesture_thresholds: GestureThresholds,
    pub touch_thresholds: TouchThresholds,
    pub layout_independent: bool,
    pub keyboard_layout: KeyboardLayout,
    pub keyboard_layout_unset: bool,
    layout_from_system: bool,
    pub remember_layout_per_window: bool,
    pub autostart: Vec<String>,
    pub cursor_theme: Option<String>,
    pub cursor_size: Option<u32>,
    pub inactive_cursor_opacity: f64,
    pub decorations: DecorationConfig,
    pub output_outline: OutputOutlineSettings,
    pub nav_anchors: Vec<Point<f64, Logical>>,
    pub home: Point<f64, Logical>,
    pub canvas_size: CanvasSize,
    pub canvas_void: bool,
    pub canvas_outline: OutputOutlineSettings,
    pub navigation_bookmarks: BTreeMap<String, [f64; 2]>,
    pub backend: BackendConfig,
    pub effects: EffectsConfig,
    pub window_rules: Vec<WindowRule>,
    pub xwayland_enabled: bool,
    pub xwayland_path: String,
    pub window_placement: WindowPlacement,
    pub focus_placement: FocusPlacement,
    pub env: HashMap<String, String>,
    pub child_env: HashMap<String, String>,
    pub output_configs: Vec<OutputConfig>,
    bindings: HashMap<KeyCombo, Action>,
    tap_bindings: HashMap<Modifiers, Action>,
    named_taps: HashSet<Modifiers>,
    pub mouse: ContextBindings<MouseBinding, MouseAction>,
    pub resize_on_border: bool,
    pub decoration_resize_snapped: bool,
    pub decoration_fit_snapped: bool,
    pub gestures: ContextBindings<GestureBinding, GestureConfigEntry>,
    pub touch_gestures: ContextBindings<GestureTrigger, GestureConfigEntry>,
    pub num_lock: bool,
    pub caps_lock: bool,
}

impl Config {
    pub fn outer_gap_on(&self, connector_name: &str) -> f64 {
        self.output_config(connector_name)
            .and_then(|c| c.outer_gap)
            .unwrap_or(self.snap_outer_gap)
    }

    pub fn outer_frame_inset(&self, connector_name: &str, border_width: i32) -> f64 {
        self.outer_gap_on(connector_name) - border_width as f64
    }

    pub fn lookup(&self, modifiers: &ModifiersState, sym: Keysym) -> Option<&Action> {
        let mut combo = KeyCombo {
            modifiers: Modifiers::from_state(modifiers),
            sym,
        };
        combo.normalize();
        self.bindings.get(&combo)
    }

    pub fn iter_key_bindings(&self) -> impl Iterator<Item = (&KeyCombo, &Action)> {
        self.bindings.iter()
    }

    pub fn iter_tap_bindings(&self) -> impl Iterator<Item = (&Modifiers, &Action)> {
        self.tap_bindings.iter()
    }

    pub fn tap_lookup(&self, mods: &Modifiers) -> Option<&Action> {
        self.tap_bindings.get(mods)
    }

    pub fn mouse_button_lookup_ctx(
        &self,
        modifiers: &ModifiersState,
        button: u32,
        context: BindingContext,
    ) -> Option<&MouseAction> {
        let binding = MouseBinding {
            modifiers: Modifiers::from_state(modifiers),
            trigger: MouseTrigger::for_button(button),
        };
        self.mouse.lookup(&binding, context)
    }

    pub fn mouse_wheel_step_lookup_ctx(
        &self,
        modifiers: &ModifiersState,
        up: bool,
        context: BindingContext,
    ) -> Option<&MouseAction> {
        let binding = MouseBinding {
            modifiers: Modifiers::from_state(modifiers),
            trigger: MouseTrigger::for_wheel_step(up),
        };
        self.mouse.lookup(&binding, context)
    }

    pub fn mouse_scroll_lookup_ctx(
        &self,
        modifiers: &ModifiersState,
        source: AxisSource,
        context: BindingContext,
    ) -> Option<&MouseAction> {
        let binding = MouseBinding {
            modifiers: Modifiers::from_state(modifiers),
            trigger: MouseTrigger::for_axis_source(source),
        };
        self.mouse.lookup(&binding, context)
    }

    pub fn gesture_lookup(
        &self,
        modifiers: &ModifiersState,
        trigger: &GestureTrigger,
        context: BindingContext,
    ) -> Option<&GestureConfigEntry> {
        let binding = GestureBinding {
            modifiers: Modifiers::from_state(modifiers),
            trigger: trigger.clone(),
        };
        self.gestures.lookup(&binding, context)
    }

    pub fn gesture_bound_on_window(
        &self,
        modifiers: &ModifiersState,
        trigger: &GestureTrigger,
    ) -> bool {
        let binding = GestureBinding {
            modifiers: Modifiers::from_state(modifiers),
            trigger: trigger.clone(),
        };
        self.gestures.on_window.contains_key(&binding)
    }

    pub fn touch_lookup(
        &self,
        trigger: &GestureTrigger,
        context: BindingContext,
    ) -> Option<&GestureConfigEntry> {
        self.touch_gestures.lookup(trigger, context)
    }

    pub fn output_config(&self, connector_name: &str) -> Option<&OutputConfig> {
        self.output_configs
            .iter()
            .find(|c| c.name == connector_name)
            .or_else(|| self.output_configs.iter().find(|c| c.name == "*"))
    }

    pub fn from_toml(toml_str: &str) -> Result<Self, ::toml::de::Error> {
        Self::from_toml_collect(toml_str).map(|(c, _)| c)
    }

    pub fn from_toml_collect(toml_str: &str) -> Result<(Self, Vec<String>), ::toml::de::Error> {
        Self::from_toml_collect_for(toml_str, false)
    }

    pub fn from_toml_collect_for(
        toml_str: &str,
        nested: bool,
    ) -> Result<(Self, Vec<String>), ::toml::de::Error> {
        let raw: ConfigFile = ::toml::from_str(toml_str)?;
        Ok(Self::from_raw_collect(raw, nested))
    }

    pub fn load() -> Self {
        Self::load_from(&config_path())
    }

    pub fn load_collect(nested: bool) -> (Self, Vec<String>) {
        Self::load_from_collect(&config_path(), nested)
    }

    pub fn load_from(config_path: &std::path::Path) -> Self {
        Self::load_from_collect(config_path, false).0
    }

    pub fn load_from_collect(config_path: &std::path::Path, nested: bool) -> (Self, Vec<String>) {
        let (raw, mut warnings) = match std::fs::read_to_string(config_path) {
            Ok(contents) => {
                tracing::info!("Loaded config from {}", config_path.display());
                match ::toml::from_str::<ConfigFile>(&contents) {
                    Ok(cf) => (cf, vec![]),
                    Err(e) => {
                        let msg = format!("config error: {e}");
                        tracing::error!("{msg}");
                        (ConfigFile::default(), vec![msg])
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::info!("No config file found, using defaults");
                (ConfigFile::default(), vec![])
            }
            Err(e) => {
                let msg = format!("config: failed to read {}: {e}", config_path.display());
                tracing::error!("{msg}");
                (ConfigFile::default(), vec![msg])
            }
        };
        let (cfg, extra) = Self::from_raw_collect(raw, nested);
        warnings.extend(extra);
        (cfg, warnings)
    }

    pub fn check_from(path: &std::path::Path) -> Result<Vec<String>, String> {
        let contents = match std::fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(format!("config: failed to read {}: {e}", path.display())),
        };
        Self::from_toml_collect(&contents)
            .map(|(_, warnings)| warnings)
            .map_err(|e| format!("config error: {e}"))
    }

    fn from_raw(raw: ConfigFile) -> Self {
        Self::from_raw_collect(raw, false).0
    }

    fn from_raw_collect(mut raw: ConfigFile, nested: bool) -> (Self, Vec<String>) {
        let mut errors: Warnings = Vec::new();

        macro_rules! warn_and_collect {
            ($fmt:literal $(, $arg:expr)* $(,)?) => {
                collect_warn(&mut errors, format!($fmt $(, $arg)*))
            };
        }

        let (default_mod_key, default_name) = if nested {
            (ModKey::Alt, "alt")
        } else {
            (ModKey::Super, "super")
        };
        let mod_key = match raw.mod_key.as_deref() {
            None => default_mod_key,
            Some("alt") => ModKey::Alt,
            Some("super") => ModKey::Super,
            Some("mod3") => ModKey::Mod3,
            Some(other) => {
                warn_and_collect!("config: unknown mod_key '{other}', using {default_name}");
                default_mod_key
            }
        };
        if mod_key == ModKey::Alt {
            let written = raw.mod_key.as_deref() == Some("alt");
            skip_mod_alt_combos(&mut raw, written, &mut errors);
        }

        let window_placement = match raw.window_placement.as_deref() {
            Some("cursor") => WindowPlacement::Cursor,
            Some("center") => WindowPlacement::Center,
            Some("auto") | None => WindowPlacement::Auto,
            Some(other) => {
                warn_and_collect!("config: unknown window_placement '{other}', using auto");
                WindowPlacement::Auto
            }
        };

        let focus_placement = match raw.focus_placement.as_deref() {
            None => FocusPlacement::Center,
            Some(s) => match parse_focus_placement(s) {
                Some(p) => p,
                None => {
                    warn_and_collect!("config: unknown focus_placement '{s}', using center");
                    FocusPlacement::Center
                }
            },
        };

        let mut disable_keys = false;
        let mut disable_mouse = false;
        let mut disable_gestures = false;
        let mut disable_touch = false;
        for cat in raw.bindings.disable_defaults.into_iter().flatten() {
            match cat.as_str() {
                "keys" => disable_keys = true,
                "mouse" => disable_mouse = true,
                "gestures" => disable_gestures = true,
                "touch" => disable_touch = true,
                other => warn_and_collect!(
                    "config: unknown bindings.disable_defaults category '{other}' \
                     (expected \"keys\", \"mouse\", \"gestures\", or \"touch\")"
                ),
            }
        }

        let mut bindings: HashMap<KeyCombo, Action> = if disable_keys {
            HashMap::new()
        } else {
            default_bindings(mod_key)
                .into_iter()
                .map(|(mut k, v)| {
                    k.normalize();
                    (k, v)
                })
                .collect()
        };

        if nested && !disable_keys {
            let combo = parse_key_combo("mod+F11", mod_key).expect("valid canvas shortcut");
            bindings.insert(combo, Action::ToggleCanvasFullscreen);
        }
        let mut tap_bindings: HashMap<Modifiers, Action> = HashMap::new();
        let mut named_taps: HashSet<Modifiers> = HashSet::new();
        if let Some(user_bindings) = raw.keybindings {
            for (key_str, action_str) in &in_apply_order(user_bindings) {
                if let Some(tap_result) = parse::parse_tap_combo(key_str, mod_key) {
                    match tap_result {
                        Ok(mods) => {
                            named_taps.insert(mods.clone());
                            if action_str == "none" {
                                tap_bindings.remove(&mods);
                            } else {
                                match parse_action(action_str) {
                                    Ok(action) => {
                                        tap_bindings.insert(mods, action);
                                    }
                                    Err(e) => warn_and_collect!(
                                        "config: invalid tap binding '{key_str}' = '{action_str}': {e}"
                                    ),
                                }
                            }
                        }
                        Err(e) => warn_and_collect!("config: invalid tap binding '{key_str}': {e}"),
                    }
                    continue;
                }
                match parse_key_combo(key_str, mod_key) {
                    Ok(mut combo) => {
                        combo.normalize();
                        if action_str == "none" {
                            bindings.remove(&combo);
                        } else {
                            match parse_action(action_str) {
                                Ok(action) => {
                                    bindings.insert(combo, action);
                                }
                                Err(e) => {
                                    warn_and_collect!(
                                        "config: invalid key binding '{key_str}' = '{action_str}': {e}"
                                    );
                                }
                            }
                        }
                    }
                    Err(e) => warn_and_collect!("config: invalid key binding '{key_str}': {e}"),
                }
            }
        }

        if !nested {
            bindings.retain(|_, action| !matches!(action, Action::ToggleCanvasFullscreen));
        }
        let cycle_hold = bindings
            .iter()
            .find(|(_, action)| matches!(action, Action::CycleWindows { backward: false }))
            .map(|(combo, _)| combo.modifiers.clone())
            .filter(|m| !m.is_empty())
            .unwrap_or(Modifiers {
                alt: true,
                ..Modifiers::EMPTY
            });

        let resize_on_border = raw.mouse.resize_on_border.unwrap_or(true);
        let decoration_resize_snapped = raw.mouse.decoration_resize_snapped.unwrap_or(true);
        let decoration_fit_snapped = raw
            .mouse
            .decoration_maximize_snapped
            .or(raw.mouse.decoration_fit_snapped)
            .unwrap_or(true);
        let mut mouse_bindings = if disable_mouse {
            ContextBindings::empty()
        } else {
            default_mouse_bindings(mod_key)
        };
        merge_context_bindings(
            &mut mouse_bindings,
            [
                (BindingContext::OnWindow, raw.mouse.on_window),
                (BindingContext::OnCanvas, raw.mouse.on_canvas),
                (BindingContext::Anywhere, raw.mouse.anywhere),
            ],
            |key| {
                parse_mouse_binding(key, mod_key)
                    .map_err(|e| format!("config: invalid mouse binding '{key}': {e}"))
            },
            |binding, key, action| {
                parse_mouse_action(action)
                    .and_then(|parsed| {
                        mouse_action_fits(&binding.trigger, &parsed).map(|()| parsed)
                    })
                    .map_err(|e| format!("config: invalid mouse binding '{key}' = '{action}': {e}"))
            },
            &mut errors,
        );

        let mut gesture_bindings = if disable_gestures {
            ContextBindings::empty()
        } else {
            default_gesture_bindings(mod_key)
        };
        let gesture_inserted = merge_context_bindings(
            &mut gesture_bindings,
            [
                (BindingContext::OnWindow, raw.gestures.on_window),
                (BindingContext::OnCanvas, raw.gestures.on_canvas),
                (BindingContext::Anywhere, raw.gestures.anywhere),
            ],
            |key| {
                parse_gesture_binding(key, mod_key)
                    .map_err(|e| format!("config: invalid gesture binding '{key}': {e}"))
            },
            |binding, key, action| {
                parse_gesture_config_entry(&binding.trigger, action).map_err(|e| {
                    format!("config: invalid gesture binding '{key}' = '{action}': {e}")
                })
            },
            &mut errors,
        );

        let mut touch_bindings = if disable_touch {
            ContextBindings::empty()
        } else {
            default_touch_bindings()
        };
        let touch_inserted = merge_context_bindings(
            &mut touch_bindings,
            [
                (BindingContext::OnWindow, raw.touch.on_window),
                (BindingContext::OnCanvas, raw.touch.on_canvas),
                (BindingContext::Anywhere, raw.touch.anywhere),
            ],
            |key| {
                parse_touch_trigger(key)
                    .map_err(|e| format!("config: invalid touch binding '{key}': {e}"))
            },
            |trigger, key, action| {
                parse_touch_config_entry(trigger, action)
                    .map_err(|e| format!("config: invalid touch binding '{key}' = '{action}': {e}"))
            },
            &mut errors,
        );

        let gesture_shadows =
            shadowed_direction_bindings(&gesture_bindings, &gesture_inserted, |b| {
                swipe_direction_fingers(&b.trigger).map(|fingers| GestureBinding {
                    modifiers: b.modifiers.clone(),
                    trigger: GestureTrigger::Swipe { fingers },
                })
            });
        let touch_shadows = shadowed_direction_bindings(&touch_bindings, &touch_inserted, |t| {
            swipe_direction_fingers(t).map(|fingers| GestureTrigger::Swipe { fingers })
        });
        for (section, (ctx, combo, base)) in gesture_shadows
            .into_iter()
            .map(|s| ("gestures", s))
            .chain(touch_shadows.into_iter().map(|s| ("touch", s)))
        {
            let table = context_table(ctx);
            warn_and_collect!(
                "config: [{section}.{table}] \"{combo}\" will never fire: \
                 \"{base}\" is bound to a continuous action"
            );
        }

        let background = BackgroundConfig {
            mirror_tile: raw.background.mirror_tile.unwrap_or(false),
            cache_shader: raw.background.cache_shader.unwrap_or(false),
            transparent_shader: raw.background.transparent_shader.unwrap_or(false),
            cache_budget_mb: raw.background.cache_budget_mb.unwrap_or(128),
            animate_fps: raw.background.animate_fps.unwrap_or(0).min(1000),
            kind: resolve_background_kind(raw.background, &mut errors),
        };

        let trackpad = {
            let t = &raw.input.trackpad;
            let accel_profile = match t.accel_profile.as_deref() {
                Some("flat") => AccelProfile::Flat,
                Some("adaptive") | None => AccelProfile::Adaptive,
                Some(other) => {
                    warn_and_collect!(
                        "config: unknown trackpad accel_profile '{other}', using adaptive"
                    );
                    AccelProfile::Adaptive
                }
            };
            TrackpadSettings {
                tap_to_click: t.tap_to_click.unwrap_or(true),
                natural_scroll: t.natural_scroll.unwrap_or(true),
                tap_and_drag: t.tap_and_drag.unwrap_or(true),
                accel_speed: clamp_warn(
                    t.accel_speed.unwrap_or(0.0),
                    -1.0,
                    1.0,
                    "trackpad.accel_speed",
                    &mut errors,
                ),
                accel_profile,
                click_method: t.click_method.clone().filter(|m| m.as_str() != "none"),
                disable_while_typing: t.disable_while_typing.unwrap_or(true),
                scroll_liftoff_damping: t.scroll_liftoff_damping.unwrap_or(false),
                send_events: match (
                    t.enable.unwrap_or(true),
                    t.disable_on_external_mouse.unwrap_or(false),
                ) {
                    (false, _) => SendEvents::Disabled,
                    (true, true) => SendEvents::DisabledOnExternalMouse,
                    (true, false) => SendEvents::Enabled,
                },
            }
        };

        let mouse_device = {
            let m = &raw.input.mouse;
            let accel_profile = match m.accel_profile.as_deref() {
                Some("adaptive") => AccelProfile::Adaptive,
                Some("flat") | None => AccelProfile::Flat,
                Some(other) => {
                    warn_and_collect!("config: unknown mouse accel_profile '{other}', using flat");
                    AccelProfile::Flat
                }
            };
            MouseDeviceSettings {
                accel_speed: clamp_warn(
                    m.accel_speed.unwrap_or(0.0),
                    -1.0,
                    1.0,
                    "mouse.accel_speed",
                    &mut errors,
                ),
                accel_profile,
                natural_scroll: m.natural_scroll.unwrap_or(false),
                left_handed: m.left_handed.unwrap_or(false),
            }
        };

        let touch = {
            let t = &raw.input.touch;
            TouchSettings {
                enable: t.enable.unwrap_or(true),
                map_to_output: t.map_to_output.clone().filter(|o| o.as_str() != "none"),
                devices: t
                    .devices
                    .iter()
                    .flatten()
                    .filter_map(|d| {
                        let Some(name) = d.name.as_deref().map(str::trim).filter(|n| !n.is_empty())
                        else {
                            warn_and_collect!(
                                "config: [[input.touch.devices]] entry with no name, ignoring"
                            );
                            return None;
                        };
                        Some(TouchDeviceMapping {
                            name: parse_pattern(name.to_string(), &mut errors),
                            map_to_output: d.map_to_output.clone().filter(|o| o.as_str() != "none"),
                        })
                    })
                    .collect(),
            }
        };

        let tablet = {
            let t = &raw.input.tablet;
            TabletSettings {
                map_to_output: t.map_to_output.clone().filter(|o| o.as_str() != "none"),
            }
        };

        let gesture_thresholds = GestureThresholds {
            swipe_distance: non_negative_or_inf(
                raw.gestures.swipe_threshold,
                "gestures.swipe_threshold",
                12.0,
                &mut errors,
            ),
            pinch_in_scale: non_negative_or_inf(
                raw.gestures.pinch_in_threshold,
                "gestures.pinch_in_threshold",
                0.85,
                &mut errors,
            ),
            pinch_out_scale: non_negative_or_inf(
                raw.gestures.pinch_out_threshold,
                "gestures.pinch_out_threshold",
                1.15,
                &mut errors,
            ),
        };

        let fallback = TouchThresholds::default();
        let touch_thresholds = TouchThresholds {
            swipe_distance_mm: positive_or_default(
                raw.touch.swipe_threshold,
                "touch.swipe_threshold",
                fallback.swipe_distance_mm,
                &mut errors,
            ),
            pinch_in_scale: non_negative_or_inf(
                raw.touch.pinch_in_threshold,
                "touch.pinch_in_threshold",
                fallback.pinch_in_scale,
                &mut errors,
            ),
            pinch_out_scale: non_negative_or_inf(
                raw.touch.pinch_out_threshold,
                "touch.pinch_out_threshold",
                fallback.pinch_out_scale,
                &mut errors,
            ),
            tap_max_ms: non_negative(
                raw.touch.tap_time.unwrap_or(fallback.tap_max_ms as i32),
                "touch.tap_time",
                &mut errors,
            ) as u32,
            double_tap_ms: non_negative(
                raw.touch
                    .double_tap_time
                    .unwrap_or(fallback.double_tap_ms as i32),
                "touch.double_tap_time",
                &mut errors,
            ) as u32,
            hold_ms: non_negative(
                raw.touch.hold_time.unwrap_or(fallback.hold_ms as i32),
                "touch.hold_time",
                &mut errors,
            ) as u32,
            dead_zone_mm: non_negative_or_inf(
                raw.touch.tap_travel,
                "touch.tap_travel",
                fallback.dead_zone_mm,
                &mut errors,
            ),
        };

        let k = &raw.input.keyboard;
        let keyboard_layout_unset =
            k.layout.is_none() && k.variant.is_none() && k.options.is_none() && k.model.is_none();
        let keyboard_layout = KeyboardLayout {
            layout: k.layout.clone().unwrap_or_else(|| "us".into()),
            variant: k.variant.clone().unwrap_or_default(),
            options: k.options.clone().filter(|options| !options.is_empty()),
            model: k.model.clone().unwrap_or_default(),
        };

        for mods in tap_bindings.keys() {
            if let Some(opt) =
                tap_option_conflict(mods, keyboard_layout.options.as_deref().unwrap_or_default())
            {
                warn_and_collect!(
                    "config: tap binding '{}' will never fire while [input.keyboard] options has \
                     {} (it consumes those modifiers for layout switching) — remove the option \
                     and use this tap binding for layout switching instead",
                    tap_combo_label(mods),
                    opt,
                );
            }
        }

        let decorations = parse_decoration_config(raw.decorations, &mut errors);

        let window_rules: Vec<WindowRule> = raw
            .window_rules
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| parse_window_rule(r, mod_key, &mut errors))
            .collect();

        let output_configs = {
            let mut configs: Vec<OutputConfig> = Vec::new();
            for rule in raw.outputs.unwrap_or_default() {
                match parse_output_rule(rule, &mut errors) {
                    Ok(config) => {
                        if configs.iter().any(|c| c.name == config.name) {
                            warn_and_collect!(
                                "config: duplicate [[outputs]] name '{}', keeping first",
                                config.name
                            );
                        } else {
                            configs.push(config);
                        }
                    }
                    Err(e) => warn_and_collect!("config: bad [[outputs]] entry: {e}"),
                }
            }
            configs
        };

        let effects = parse_effects_config(raw.effects, &mut errors);
        let backend = parse_backend_config(raw.backend, &mut errors);

        let trackpad_speed = finite_non_negative(
            raw.navigation.trackpad_speed,
            "navigation.trackpad_speed",
            1.5,
            &mut errors,
        );
        let mouse_speed = finite_non_negative(
            raw.navigation.mouse_speed,
            "navigation.mouse_speed",
            1.0,
            &mut errors,
        );
        let touch_speed = finite_non_negative(
            raw.navigation.touch_speed,
            "navigation.touch_speed",
            1.0,
            &mut errors,
        );
        let drift = clamp_warn(
            raw.navigation.drift.unwrap_or(0.5),
            0.0,
            1.0,
            "navigation.drift",
            &mut errors,
        );
        let camera_speed = match raw.navigation.camera_speed {
            Some(v) if v <= 0.0 || v.is_nan() => {
                warn_and_collect!(
                    "config: navigation.camera_speed {v} must be in (0, 1] (0 freezes the camera), using 0.3"
                );
                0.3
            }
            other => clamp_warn(
                other.unwrap_or(0.3),
                0.0,
                1.0,
                "navigation.camera_speed",
                &mut errors,
            ),
        };
        if raw.navigation.animation_speed.is_some() {
            warn_and_collect!(
                "config: [navigation] animation_speed was renamed to camera_speed — window effects are tuned separately via [effects] animation_speed"
            );
        }
        if raw.navigation.friction.is_some() {
            warn_and_collect!(
                "config: [navigation] friction was renamed to drift — use 0 (off) to 1 (floatiest), default 0.5"
            );
        }
        if raw.snap.same_edge.is_some() {
            warn_and_collect!("config: [snap] same_edge was renamed to corners");
        }
        if raw.snap.edge_center.is_some() {
            warn_and_collect!("config: [snap] edge_center was renamed to centers");
        }

        let cursor_theme = raw.cursor.theme.filter(|t| t.as_str() != "none");
        let cursor_size = raw.cursor.size.filter(|s| *s != 0);

        let mut child_env: HashMap<String, String> = TOOLKIT_DEFAULTS
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        if let Some(theme) = &cursor_theme {
            child_env.insert("XCURSOR_THEME".into(), theme.clone());
        }
        if let Some(size) = cursor_size {
            child_env.insert("XCURSOR_SIZE".into(), size.to_string());
        }
        for (k, v) in &raw.env {
            child_env.insert(k.clone(), v.clone());
        }

        let navigation_bookmarks: BTreeMap<String, [f64; 2]> = match raw.navigation.bookmarks {
            Some(map) => map
                .into_iter()
                .filter(|(name, [x, y])| {
                    if !x.is_finite() || !y.is_finite() {
                        warn_and_collect!(
                            "config: [navigation.bookmarks] \"{name}\" has a non-finite \
                             coordinate, ignoring"
                        );
                        return false;
                    }
                    if x.abs() > CAMERA_LIMIT || y.abs() > CAMERA_LIMIT {
                        warn_and_collect!(
                            "config: [navigation.bookmarks] \"{name}\" must be within \
                             ±{CAMERA_LIMIT:e}, ignoring"
                        );
                        return false;
                    }
                    true
                })
                .collect(),
            None => DEFAULT_BOOKMARKS
                .iter()
                .map(|(k, v)| (k.to_string(), *v))
                .collect(),
        };

        let home = match raw.navigation.home {
            Some([x, y]) if !x.is_finite() || !y.is_finite() => {
                warn_and_collect!(
                    "config: [navigation] home has a non-finite coordinate, ignoring"
                );
                Point::from((0.0, 0.0))
            }
            Some([x, y]) if x.abs() > CAMERA_LIMIT || y.abs() > CAMERA_LIMIT => {
                warn_and_collect!(
                    "config: [navigation] home must be within ±{CAMERA_LIMIT:e}, ignoring"
                );
                Point::from((0.0, 0.0))
            }
            Some([x, y]) => Point::from((x, -y)),
            None => Point::from((0.0, 0.0)),
        };

        let canvas_size = parse_canvas_size(raw.canvas.size, &mut errors);
        if let CanvasSize::Fixed(bounds) = canvas_size
            && !bounds.contains(home)
        {
            corrected_warn(
                &mut errors,
                "config: [navigation] home lies outside canvas.size; home-toggle still goes \
                 there, a new monitor starts at the nearest point inside"
                    .to_string(),
            );
        }

        let restore_windows = match raw.session.restore_windows.map(parse_restore_windows) {
            None => RestoreWindows::StandIn,
            Some(Ok(mode)) => mode,
            Some(Err(other)) => {
                warn_and_collect!("config: unknown restore_windows '{other}', using true");
                RestoreWindows::StandIn
            }
        };

        let zoom_max = clamp_warn(
            raw.zoom.max.unwrap_or(NATIVE_ZOOM),
            NATIVE_ZOOM,
            ZOOM_MAX_LIMIT,
            "zoom.max",
            &mut errors,
        );
        let zoom_min = match raw.zoom.min.map(parse_zoom_min) {
            None => ZoomMin::Fit,
            Some(Ok(ZoomMin::Fixed(floor))) if floor.is_nan() => {
                warn_and_collect!("config: zoom.min is not a number, using \"fit\"");
                ZoomMin::Fit
            }
            Some(Ok(ZoomMin::Fixed(floor))) => {
                ZoomMin::Fixed(clamp_warn(floor, 0.0, NATIVE_ZOOM, "zoom.min", &mut errors))
            }
            Some(Ok(fit)) => fit,
            Some(Err(other)) => {
                warn_and_collect!("config: unknown zoom.min '{other}', using \"fit\"");
                ZoomMin::Fit
            }
        };
        let interact_min = clamp_warn(
            raw.zoom.interact_min.unwrap_or(0.5),
            0.0,
            NATIVE_ZOOM,
            "zoom.interact_min",
            &mut errors,
        );
        if raw.zoom.interact_min.is_some()
            && interact_min > 0.0
            && let ZoomMin::Fixed(floor) = zoom_min
            && interact_min <= floor
        {
            corrected_warn(
                &mut errors,
                format!(
                    "config: zoom.interact_min {interact_min} is never reached: zoom.min \
                     {floor} keeps the view at or above it (0 turns it off)"
                ),
            );
        }

        let config = Self {
            mod_key,
            focus_follows_mouse: raw.focus_follows_mouse.unwrap_or(false),
            session: SessionConfig {
                suspend_on_close: raw.session.suspend_on_close.unwrap_or(false),
                restore_windows,
                restore_camera: raw.session.restore_camera.unwrap_or(true),
                restore_bookmarks: raw.session.restore_bookmarks.unwrap_or(true),
            },
            trackpad_speed,
            mouse_speed,
            touch_speed,
            drift,
            nudge_step: non_negative(
                raw.navigation.nudge_step.unwrap_or(20),
                "navigation.nudge_step",
                &mut errors,
            ),
            resize_step: non_negative(
                raw.navigation.resize_step.unwrap_or(20),
                "navigation.resize_step",
                &mut errors,
            ),
            pan_step: finite_non_negative(
                raw.navigation.pan_step,
                "navigation.pan_step",
                100.0,
                &mut errors,
            ),
            repeat_delay: non_negative(
                raw.input.keyboard.repeat_delay.unwrap_or(200),
                "input.keyboard.repeat_delay",
                &mut errors,
            ),
            repeat_rate: non_negative(
                raw.input.keyboard.repeat_rate.unwrap_or(25),
                "input.keyboard.repeat_rate",
                &mut errors,
            ),
            edge_zone: non_negative_or_inf(
                raw.navigation.edge_pan.zone,
                "navigation.edge_pan.zone",
                100.0,
                &mut errors,
            ),
            edge_pan_min: finite_non_negative(
                raw.navigation.edge_pan.speed_min,
                "navigation.edge_pan.speed_min",
                4.0,
                &mut errors,
            ),
            edge_pan_max: finite_non_negative(
                raw.navigation.edge_pan.speed_max,
                "navigation.edge_pan.speed_max",
                10.0,
                &mut errors,
            ),
            edge_pan_cursor: raw.navigation.edge_pan.cursor_pan.unwrap_or(false),
            edge_pan_cursor_zone: non_negative_or_inf(
                raw.navigation.edge_pan.cursor_zone,
                "navigation.edge_pan.cursor_zone",
                20.0,
                &mut errors,
            ),
            edge_pan_latency_ms: raw.navigation.edge_pan.latency_ms.unwrap_or(120),
            camera_speed,
            auto_navigate_on_close: raw.navigation.auto_navigate_on_close.unwrap_or(true),
            auto_navigate_on_click: raw.navigation.auto_navigate_on_click.unwrap_or(false),
            cycle_hold,
            zoom_step: positive_or_default(raw.zoom.step, "zoom.step", 1.1, &mut errors),
            zoom_touch_speed: finite_non_negative(
                raw.zoom.touch_speed,
                "zoom.touch_speed",
                1.0,
                &mut errors,
            ),
            zoom_trackpad_speed: finite_non_negative(
                raw.zoom.trackpad_speed,
                "zoom.trackpad_speed",
                1.0,
                &mut errors,
            ),
            zoom_mouse_speed: non_negative_or_inf(
                raw.zoom.mouse_speed,
                "zoom.mouse_speed",
                1.0,
                &mut errors,
            ),
            zoom_fit_padding: finite_non_negative(
                raw.zoom.fit_padding,
                "zoom.fit_padding",
                80.0,
                &mut errors,
            ),
            zoom_reset_on_new_window: raw.zoom.reset_on_new_window.unwrap_or(false),
            zoom_reset_on_activation: raw.zoom.reset_on_activation.unwrap_or(true),
            zoom_interact_min: interact_min,
            zoom_max,
            zoom_min,
            snap_enabled: raw.snap.enabled.unwrap_or(true),
            snap_gap: finite_non_negative(raw.snap.gap, "snap.gap", 12.0, &mut errors),
            snap_outer_gap: finite_non_negative(
                raw.snap.outer_gap,
                "snap.outer_gap",
                12.0,
                &mut errors,
            ),
            snap_distance: non_negative_or_inf(
                raw.snap.distance,
                "snap.distance",
                24.0,
                &mut errors,
            ),
            snap_break_force: non_negative_or_inf(
                raw.snap.break_force,
                "snap.break_force",
                32.0,
                &mut errors,
            ),
            snap_corners: raw.snap.corners.unwrap_or(true),
            snap_centers: raw.snap.centers.unwrap_or(false),
            background,
            decorations,
            effects,
            backend,
            trackpad,
            mouse_device,
            touch,
            tablet,
            gesture_thresholds,
            touch_thresholds,
            layout_independent: raw.input.keyboard.layout_independent.unwrap_or(true),
            keyboard_layout,
            keyboard_layout_unset,
            layout_from_system: false,
            remember_layout_per_window: raw
                .input
                .keyboard
                .remember_layout_per_window
                .unwrap_or(false),
            cursor_theme,
            cursor_size,
            inactive_cursor_opacity: clamp_warn(
                raw.cursor.inactive_opacity.unwrap_or(0.5),
                0.0,
                1.0,
                "cursor.inactive_opacity",
                &mut errors,
            ),
            output_outline: parse_output_outline(
                raw.output.outline.unwrap_or_default(),
                "output.outline",
                &mut errors,
            ),
            nav_anchors: raw
                .navigation
                .anchors
                .unwrap_or_default()
                .into_iter()
                .filter(|[x, y]| {
                    if !x.is_finite() || !y.is_finite() {
                        warn_and_collect!(
                            "config: [navigation] anchors entry [{x}, {y}] has a non-finite \
                             coordinate, ignoring"
                        );
                        return false;
                    }
                    if x.abs() > CAMERA_LIMIT || y.abs() > CAMERA_LIMIT {
                        warn_and_collect!(
                            "config: [navigation] anchors entry [{x}, {y}] must be within \
                             ±{CAMERA_LIMIT:e}, ignoring"
                        );
                        return false;
                    }
                    true
                })
                .map(|[x, y]| Point::from((x, -y)))
                .collect(),
            home,
            canvas_size,
            canvas_void: raw.canvas.void.unwrap_or(true),
            canvas_outline: parse_output_outline(raw.canvas.outline, "canvas.outline", &mut errors),
            navigation_bookmarks,
            autostart: raw.autostart.unwrap_or_default(),
            env: raw.env,
            child_env,
            window_rules,
            xwayland_enabled: raw.xwayland.enabled,
            xwayland_path: expand_tilde(&raw.xwayland.path),
            window_placement,
            focus_placement,
            output_configs,
            bindings,
            tap_bindings,
            named_taps,
            mouse: mouse_bindings,
            resize_on_border,
            decoration_resize_snapped,
            decoration_fit_snapped,
            gestures: gesture_bindings,
            touch_gestures: touch_bindings,
            num_lock: raw.input.keyboard.num_lock.unwrap_or(true),
            caps_lock: raw.input.keyboard.caps_lock.unwrap_or(false),
        };
        errors.sort_by_key(|(severity, _)| *severity);
        let errors = errors.into_iter().map(|(_, msg)| msg).collect();
        (config, errors)
    }

    pub fn match_window_rule(&self, app_id: &str, title: &str) -> Option<&WindowRule> {
        self.window_rules
            .iter()
            .find(|rule| rule.matches(app_id, title))
    }

    pub fn match_window_rule_nth(
        &self,
        app_id: &str,
        title: &str,
        n: usize,
    ) -> Option<&WindowRule> {
        self.window_rules
            .iter()
            .filter(|rule| rule.position.is_some() && rule.matches(app_id, title))
            .nth(n)
    }

    pub fn resolve_window_rules(&self, app_id: &str, title: &str) -> Option<AppliedWindowRule> {
        let mut result: Option<AppliedWindowRule> = None;
        for rule in &self.window_rules {
            if rule.matches(app_id, title) {
                match &mut result {
                    None => result = Some(AppliedWindowRule::from(rule)),
                    Some(r) => r.merge_from(rule),
                }
            }
        }
        result
    }

    pub fn widest_border(&self) -> i32 {
        self.window_rules
            .iter()
            .filter_map(|rule| rule.border_width)
            .fold(self.decorations.border_width, i32::max)
    }

    pub fn resolve_window_rules_for_layer_instance(
        &self,
        app_id: &str,
        title: &str,
        instance_idx: usize,
    ) -> Option<AppliedWindowRule> {
        let nth_positioned_index: Option<usize> = self
            .window_rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.position.is_some() && r.matches(app_id, title))
            .map(|(i, _)| i)
            .nth(instance_idx);

        let mut result: Option<AppliedWindowRule> = None;
        for (i, rule) in self.window_rules.iter().enumerate() {
            if !rule.matches(app_id, title) {
                continue;
            }
            if rule.position.is_some() && Some(i) != nth_positioned_index {
                continue;
            }
            match &mut result {
                None => result = Some(AppliedWindowRule::from(rule)),
                Some(r) => r.merge_from(rule),
            }
        }
        result
    }
}

fn tap_combo_label(m: &Modifiers) -> String {
    let mut parts = Vec::new();
    if m.ctrl {
        parts.push("ctrl");
    }
    if m.alt {
        parts.push("alt");
    }
    if m.shift {
        parts.push("shift");
    }
    if m.logo {
        parts.push("super");
    }
    if m.mod3 {
        parts.push("mod3");
    }
    parts.join("+")
}

fn tap_option_conflict<'a>(mods: &Modifiers, options: &'a str) -> Option<&'a str> {
    options
        .split(',')
        .map(str::trim)
        .find(|option| switch_chord(option).is_some_and(|pair| mods.union(&pair) == *mods))
}

fn resolve_background_kind(
    raw: toml::BackgroundFileConfig,
    errors: &mut Warnings,
) -> BackgroundKind {
    let toml::BackgroundFileConfig {
        kind,
        path,
        texture,
        mirror_tile: _,
        cache_shader: _,
        transparent_shader: _,
        cache_budget_mb: _,
        animate_fps: _,
    } = raw;
    let texture = texture.as_deref().map(expand_tilde);
    if let Some(t) = kind.as_deref() {
        return match (t, path) {
            ("shader", Some(p)) => BackgroundKind::Shader {
                path: expand_tilde(&p),
                texture,
            },
            ("tile", Some(p)) => BackgroundKind::Tile(expand_tilde(&p)),
            ("wallpaper", Some(p)) => BackgroundKind::Wallpaper(expand_tilde(&p)),
            ("default", _) => BackgroundKind::Default,
            ("none", _) => BackgroundKind::None,
            (_, None) => {
                collect_warn(
                    errors,
                    format!("config: [background] type=\"{t}\" requires `path`, using default"),
                );
                BackgroundKind::Default
            }
            (other, _) => {
                collect_warn(
                    errors,
                    format!("config: [background] unknown type \"{other}\", using default"),
                );
                BackgroundKind::Default
            }
        };
    }
    BackgroundKind::Default
}

impl Default for Config {
    fn default() -> Self {
        Self::from_raw(ConfigFile::default())
    }
}

#[cfg(test)]
mod tests;
