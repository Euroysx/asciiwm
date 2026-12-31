use std::collections::HashMap;
use std::f64::consts::FRAC_1_SQRT_2;
use std::hash::Hash;

use smithay::backend::input::AxisSource;
use smithay::input::keyboard::{Keysym, ModifiersState};
use smithay::utils::Transform;

pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;
pub const BTN_MIDDLE: u32 = 0x112;
pub const BTN_SIDE: u32 = 0x113;
pub const BTN_EXTRA: u32 = 0x114;
pub const BTN_FORWARD: u32 = 0x115;
pub const BTN_BACK: u32 = 0x116;

pub const MOUSE_BUTTONS: &[(&str, u32)] = &[
    ("left", BTN_LEFT),
    ("right", BTN_RIGHT),
    ("middle", BTN_MIDDLE),
    ("back", BTN_SIDE),
    ("forward", BTN_EXTRA),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
    UpLeft,
    UpRight,
    DownLeft,
    DownRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutSwitch {
    Next,
    Prev,
    Index(usize),
}

impl Direction {
    pub fn to_unit_vec(&self) -> (f64, f64) {
        match self {
            Direction::Up => (0.0, -1.0),
            Direction::Down => (0.0, 1.0),
            Direction::Left => (-1.0, 0.0),
            Direction::Right => (1.0, 0.0),
            Direction::UpLeft => (-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
            Direction::UpRight => (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
            Direction::DownLeft => (-FRAC_1_SQRT_2, FRAC_1_SQRT_2),
            Direction::DownRight => (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Exec(String),
    ExecTerminal,
    ExecLauncher,
    Spawn(String),
    SpawnLocked(String),
    CloseWindow,
    SuspendWindow,
    NudgeWindow(Direction),
    MoveToSnap(Direction),
    GrowWindow(Direction),
    ShrinkWindow(Direction),
    ResizeToSnap(Direction),
    PanViewport(Direction),
    CenterWindow,
    CenterNearest(Direction),
    FocusNearest(Direction),
    CycleWindows { backward: bool },
    HomeToggle,
    GoToBookmark(String),
    SetBookmark(String),
    MoveToBookmark(String),
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ZoomToFit,
    ZoomToFitSnapped,
    ToggleFullscreen,
    ToggleCanvasFullscreen,
    FitWindow,
    FitWindowSnapped,
    FillWindow,
    SendToOutput(Direction),
    SendCursorToOutput(Direction),
    FocusCenter,
    TogglePinToScreen,
    ToggleDecoration(DecorationMode),
    SwitchLayout(LayoutSwitch),
    ReloadConfig,
    ToggleCursorPan,
    SetTrackpad(TrackpadState),
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackpadState {
    Toggle,
    On,
    Off,
}

impl Action {
    pub fn is_repeatable(&self) -> bool {
        matches!(
            self,
            Action::ZoomIn
                | Action::ZoomOut
                | Action::NudgeWindow(_)
                | Action::MoveToSnap(_)
                | Action::GrowWindow(_)
                | Action::ShrinkWindow(_)
                | Action::ResizeToSnap(_)
                | Action::PanViewport(_)
                | Action::CycleWindows { .. }
                | Action::Spawn(_)
                | Action::SpawnLocked(_)
        )
    }

    pub fn runs_during_fullscreen(&self) -> bool {
        matches!(
            self,
            Action::ToggleFullscreen
                | Action::ToggleCanvasFullscreen
                | Action::Spawn(_)
                | Action::SpawnLocked(_)
                | Action::ReloadConfig
                | Action::SwitchLayout(_)
                | Action::ToggleCursorPan
                | Action::SetTrackpad(_)
                | Action::SendToOutput(_)
                | Action::ToggleDecoration(_)
                | Action::Quit
        )
    }

    pub fn ends_fullscreen(&self) -> bool {
        !self.runs_during_fullscreen() || matches!(self, Action::ToggleFullscreen)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
    pub mod3: bool,
}

impl Modifiers {
    pub const EMPTY: Self = Self {
        ctrl: false,
        alt: false,
        shift: false,
        logo: false,
        mod3: false,
    };

    pub fn from_state(state: &ModifiersState) -> Self {
        Self {
            ctrl: state.ctrl,
            alt: state.alt,
            shift: state.shift,
            logo: state.logo,
            mod3: state.iso_level5_shift,
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::EMPTY
    }

    pub fn union(&self, other: &Self) -> Self {
        Self {
            ctrl: self.ctrl || other.ctrl,
            alt: self.alt || other.alt,
            shift: self.shift || other.shift,
            logo: self.logo || other.logo,
            mod3: self.mod3 || other.mod3,
        }
    }

    pub fn all_held(&self, state: &ModifiersState) -> bool {
        (!self.ctrl || state.ctrl)
            && (!self.alt || state.alt)
            && (!self.shift || state.shift)
            && (!self.logo || state.logo)
            && (!self.mod3 || state.iso_level5_shift)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModKey {
    Alt,
    Super,
    Mod3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WindowPlacement {
    Center,
    Cursor,
    #[default]
    Auto,
}

impl ModKey {
    pub(crate) fn base(self) -> Modifiers {
        match self {
            ModKey::Alt => Modifiers {
                alt: true,
                ..Modifiers::EMPTY
            },
            ModKey::Super => Modifiers {
                logo: true,
                ..Modifiers::EMPTY
            },
            ModKey::Mod3 => Modifiers {
                mod3: true,
                ..Modifiers::EMPTY
            },
        }
    }

    pub fn is_pressed(self, state: &ModifiersState) -> bool {
        match self {
            ModKey::Alt => state.alt,
            ModKey::Super => state.logo,
            ModKey::Mod3 => state.iso_level5_shift,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    pub modifiers: Modifiers,
    pub sym: smithay::input::keyboard::Keysym,
}

impl KeyCombo {
    pub fn normalize(&mut self) {
        use smithay::input::keyboard::keysyms;
        let raw = self.sym.raw();
        if (0x41..=0x5a).contains(&raw) {
            self.sym = smithay::input::keyboard::Keysym::from(raw + 0x20);
        } else if raw == keysyms::KEY_ISO_Left_Tab {
            self.sym = smithay::input::keyboard::Keysym::from(keysyms::KEY_Tab);
            self.modifiers.shift = true;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BindingContext {
    OnWindow,
    OnCanvas,
    Anywhere,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MouseTrigger {
    Button(u32),
    TrackpadScroll,
    WheelScroll,
    WheelUp,
    WheelDown,
}

impl MouseTrigger {
    pub fn for_axis_source(source: AxisSource) -> Self {
        match source {
            AxisSource::Finger => Self::TrackpadScroll,
            _ => Self::WheelScroll,
        }
    }

    pub fn for_wheel_step(up: bool) -> Self {
        if up { Self::WheelUp } else { Self::WheelDown }
    }

    pub fn for_button(code: u32) -> Self {
        Self::Button(match code {
            BTN_BACK => BTN_SIDE,
            BTN_FORWARD => BTN_EXTRA,
            other => other,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MouseBinding {
    pub modifiers: Modifiers,
    pub trigger: MouseTrigger,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MouseAction {
    MoveWindow,
    MoveSnappedWindows,
    ResizeWindow,
    ResizeWindowSnapped,
    PanViewport,
    Zoom,
    CenterNearest,
    FocusNearest,
    Action(Action),
    AdaptivePan(AdaptivePanAction),
}

impl MouseAction {
    pub fn is_drag(&self) -> bool {
        matches!(
            self,
            Self::MoveWindow
                | Self::MoveSnappedWindows
                | Self::ResizeWindow
                | Self::ResizeWindowSnapped
                | Self::PanViewport
                | Self::CenterNearest
                | Self::FocusNearest
                | Self::AdaptivePan(_)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum GestureTrigger {
    Swipe { fingers: u32 },
    SwipeUp { fingers: u32 },
    SwipeDown { fingers: u32 },
    SwipeLeft { fingers: u32 },
    SwipeRight { fingers: u32 },
    DoubletapSwipe { fingers: u32 },
    Pinch { fingers: u32 },
    PinchIn { fingers: u32 },
    PinchOut { fingers: u32 },
    Hold { fingers: u32 },
    Tap { fingers: u32 },
    Doubletap { fingers: u32 },
    HoldSwipe { fingers: u32 },
    DoubletapHoldSwipe { fingers: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GestureBinding {
    pub modifiers: Modifiers,
    pub trigger: GestureTrigger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdaptivePanType {
    Center,
    Focus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdaptivePanAction {
    pub pan_type: AdaptivePanType,
    pub threshold_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContinuousAction {
    PanViewport,
    Zoom,
    MoveWindow,
    MoveSnappedWindows,
    ResizeWindow,
    ResizeWindowSnapped,
    AdaptivePan(AdaptivePanAction),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ThresholdAction {
    CenterNearest,
    FocusNearest,
    Fixed(Action),
}

impl ThresholdAction {
    pub fn ends_fullscreen(&self) -> bool {
        match self {
            ThresholdAction::CenterNearest => true,
            ThresholdAction::FocusNearest => true,
            ThresholdAction::Fixed(a) => a.ends_fullscreen(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum GestureConfigEntry {
    Continuous(ContinuousAction),
    Threshold(ThresholdAction),
}

#[derive(Debug, PartialEq)]
pub struct ContextBindings<K: Eq + Hash, V> {
    pub on_window: HashMap<K, V>,
    pub on_canvas: HashMap<K, V>,
    pub anywhere: HashMap<K, V>,
}

impl<K: Eq + Hash, V> ContextBindings<K, V> {
    pub fn empty() -> Self {
        Self {
            on_window: HashMap::new(),
            on_canvas: HashMap::new(),
            anywhere: HashMap::new(),
        }
    }

    pub fn lookup(&self, key: &K, context: BindingContext) -> Option<&V> {
        let specific = match context {
            BindingContext::OnWindow => &self.on_window,
            BindingContext::OnCanvas => &self.on_canvas,
            BindingContext::Anywhere => return self.anywhere.get(key),
        };
        specific.get(key).or_else(|| self.anywhere.get(key))
    }

    fn context_map_mut(&mut self, context: BindingContext) -> &mut HashMap<K, V> {
        match context {
            BindingContext::OnWindow => &mut self.on_window,
            BindingContext::OnCanvas => &mut self.on_canvas,
            BindingContext::Anywhere => &mut self.anywhere,
        }
    }

    pub fn insert(&mut self, context: BindingContext, key: K, value: V) {
        self.context_map_mut(context).insert(key, value);
    }

    pub fn remove(&mut self, context: BindingContext, key: &K) {
        self.context_map_mut(context).remove(key);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccelProfile {
    Flat,
    Adaptive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendEvents {
    Enabled,
    Disabled,
    DisabledOnExternalMouse,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackpadSettings {
    pub tap_to_click: bool,
    pub natural_scroll: bool,
    pub tap_and_drag: bool,
    pub accel_speed: f64,
    pub accel_profile: AccelProfile,
    pub click_method: Option<String>,
    pub disable_while_typing: bool,
    pub send_events: SendEvents,
    pub scroll_liftoff_damping: bool,
}

impl Default for TrackpadSettings {
    fn default() -> Self {
        Self {
            tap_to_click: true,
            natural_scroll: true,
            tap_and_drag: true,
            accel_speed: 0.0,
            accel_profile: AccelProfile::Adaptive,
            click_method: None,
            disable_while_typing: true,
            scroll_liftoff_damping: false,
            send_events: SendEvents::Enabled,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TouchSettings {
    pub enable: bool,
    pub map_to_output: Option<String>,
    pub devices: Vec<TouchDeviceMapping>,
}

impl Default for TouchSettings {
    fn default() -> Self {
        Self {
            enable: true,
            map_to_output: None,
            devices: Vec::new(),
        }
    }
}

impl TouchSettings {
    pub fn device_mapping_for(&self, device_name: &str) -> Option<&TouchDeviceMapping> {
        self.devices.iter().find(|d| d.name.matches(device_name))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TouchDeviceMapping {
    pub name: Pattern,
    pub map_to_output: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MouseDeviceSettings {
    pub accel_speed: f64,
    pub accel_profile: AccelProfile,
    pub natural_scroll: bool,
    pub left_handed: bool,
}

impl Default for MouseDeviceSettings {
    fn default() -> Self {
        Self {
            accel_speed: 0.0,
            accel_profile: AccelProfile::Flat,
            natural_scroll: false,
            left_handed: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GestureThresholds {
    pub swipe_distance: f64,
    pub pinch_in_scale: f64,
    pub pinch_out_scale: f64,
}

impl Default for GestureThresholds {
    fn default() -> Self {
        Self {
            swipe_distance: 12.0,
            pinch_in_scale: 0.85,
            pinch_out_scale: 1.15,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TouchThresholds {
    pub swipe_distance_mm: f64,
    pub pinch_in_scale: f64,
    pub pinch_out_scale: f64,
    pub tap_max_ms: u32,
    pub double_tap_ms: u32,
    pub hold_ms: u32,
    pub dead_zone_mm: f64,
}

impl Default for TouchThresholds {
    fn default() -> Self {
        Self {
            swipe_distance_mm: 15.0,
            pinch_in_scale: 0.85,
            pinch_out_scale: 1.15,
            tap_max_ms: 250,
            double_tap_ms: 300,
            hold_ms: 350,
            dead_zone_mm: 2.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardLayout {
    pub layout: String,
    pub variant: String,
    pub options: Option<String>,
    pub model: String,
}

impl KeyboardLayout {
    pub fn contains_nul(&self) -> bool {
        [
            &self.layout,
            &self.variant,
            self.options.as_deref().unwrap_or_default(),
            &self.model,
        ]
        .iter()
        .any(|field| field.contains('\0'))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DecorationMode {
    #[default]
    Client,
    Server,
    Minimal,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontWeight {
    Thin,
    ExtraLight,
    Light,
    Normal,
    #[default]
    Medium,
    SemiBold,
    Bold,
    ExtraBold,
    Black,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TitleAlign {
    Left,
    #[default]
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TitleBarStyle {
    #[default]
    Plain,
    Ascii,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppBackground {
    #[default]
    Plain,
    Ascii,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusPlacement {
    #[default]
    Center,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl FocusPlacement {
    pub fn pull(self) -> (i8, i8) {
        match self {
            Self::Center => (0, 0),
            Self::Top => (0, -1),
            Self::Bottom => (0, 1),
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
            Self::TopLeft => (-1, -1),
            Self::TopRight => (1, -1),
            Self::BottomLeft => (-1, 1),
            Self::BottomRight => (1, 1),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Pattern {
    Glob(String),
    Regex(regex::Regex),
}

impl Pattern {
    pub fn matches(&self, value: &str) -> bool {
        match self {
            Pattern::Glob(pat) => glob_matches(pat, value),
            Pattern::Regex(re) => re.is_match(value),
        }
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Pattern::Glob(a), Pattern::Glob(b)) => a == b,
            (Pattern::Regex(a), Pattern::Regex(b)) => a.as_str() == b.as_str(),
            _ => false,
        }
    }
}

pub fn glob_matches(pat: &str, val: &str) -> bool {
    let parts: Vec<&str> = pat.split('*').collect();
    if parts.len() == 1 {
        return pat == val;
    }
    let mut remaining = val;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 {
            if !remaining.starts_with(part) {
                return false;
            }
            remaining = &remaining[part.len()..];
        } else if i == parts.len() - 1 {
            return remaining.ends_with(part);
        } else {
            if let Some(pos) = remaining.find(part) {
                remaining = &remaining[pos + part.len()..];
            } else {
                return false;
            }
        }
    }
    true
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum PassList<C> {
    #[default]
    None,
    All,
    Only(Vec<C>),
}

pub type PassKeys = PassList<KeyCombo>;
pub type PassMouse = PassList<MouseBinding>;

impl<C: Clone + PartialEq> PassList<C> {
    pub fn merge_from(&mut self, other: &PassList<C>) {
        match (&*self, other) {
            (_, PassList::None) => {}
            (PassList::All, _) => {}
            (_, PassList::All) => *self = PassList::All,
            (PassList::None, PassList::Only(v)) => *self = PassList::Only(v.clone()),
            (PassList::Only(existing), PassList::Only(extra)) => {
                let mut merged = existing.clone();
                for c in extra {
                    if !merged.contains(c) {
                        merged.push(c.clone());
                    }
                }
                *self = PassList::Only(merged);
            }
        }
    }
}

impl PassList<KeyCombo> {
    pub fn allows_raw(&self, modifiers: &ModifiersState, sym: Keysym) -> bool {
        match self {
            PassList::None => false,
            PassList::All => true,
            PassList::Only(combos) => {
                let mut current = KeyCombo {
                    modifiers: Modifiers::from_state(modifiers),
                    sym,
                };
                current.normalize();
                combos.iter().any(|c| c == &current)
            }
        }
    }
}

impl PassList<MouseBinding> {
    pub fn allows(&self, modifiers: &ModifiersState, trigger: MouseTrigger) -> bool {
        match self {
            PassList::None => false,
            PassList::All => true,
            PassList::Only(list) => list.contains(&MouseBinding {
                modifiers: Modifiers::from_state(modifiers),
                trigger,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WidgetKind {
    Fixed,
    Movable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreWindows {
    Off,
    StandIn,
    Relaunch,
}

impl RestoreWindows {
    pub fn restores(self) -> bool {
        self != RestoreWindows::Off
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoomMin {
    Fit,
    Fixed(f64),
}

impl ZoomMin {
    pub fn fixed_floor(self) -> Option<f64> {
        match self {
            ZoomMin::Fit => None,
            ZoomMin::Fixed(floor) => Some(floor.max(crate::canvas::MIN_ZOOM_FLOOR)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CanvasSize {
    Infinite,
    Fixed(crate::canvas::CanvasBounds),
    Windows,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowRule {
    pub app_id: Option<Pattern>,
    pub title: Option<Pattern>,
    pub position: Option<(i64, i64)>,
    pub size: Option<(i32, i32)>,
    pub fullscreen: Option<bool>,
    pub focus_on_open: Option<bool>,
    pub widget: Option<WidgetKind>,
    pub pinned_to_screen: bool,
    pub suspend_on_close: Option<bool>,
    pub restore_windows: Option<RestoreWindows>,
    pub preserve_aspect_ratio: bool,
    pub decoration: Option<DecorationMode>,
    pub blur: bool,
    pub opacity: Option<f64>,
    pub app_background: Option<AppBackground>,
    pub pass_keys: PassKeys,
    pub pass_mouse: PassMouse,
    pub border_width: Option<i32>,
    pub border_color: Option<[u8; 4]>,
    pub border_color_focused: Option<[u8; 4]>,
    pub corner_radius: Option<i32>,
    pub shadow: Option<bool>,
    pub output: Option<String>,
    pub layer_order: Option<i32>,
}

impl WindowRule {
    pub fn matches(&self, app_id: &str, title: &str) -> bool {
        let app_ok = self.app_id.as_ref().is_none_or(|p| p.matches(app_id));
        let ttl_ok = self.title.as_ref().is_none_or(|p| p.matches(title));
        app_ok && ttl_ok
    }

    pub fn has_criteria(&self) -> bool {
        self.app_id.is_some() || self.title.is_some()
    }
}

#[derive(Clone, Debug, Default)]
pub struct AppliedWindowRule {
    pub fullscreen: Option<bool>,
    pub focus_on_open: Option<bool>,
    pub widget: Option<WidgetKind>,
    pub pinned_to_screen: bool,
    pub suspend_on_close: Option<bool>,
    pub restore_windows: Option<RestoreWindows>,
    pub preserve_aspect_ratio: bool,
    pub decoration: Option<DecorationMode>,
    pub blur: bool,
    pub opacity: Option<f64>,
    pub app_background: Option<AppBackground>,
    pub pass_keys: PassKeys,
    pub pass_mouse: PassMouse,
    pub position: Option<(i64, i64)>,
    pub size: Option<(i32, i32)>,
    pub border_width: Option<i32>,
    pub border_color: Option<[u8; 4]>,
    pub border_color_focused: Option<[u8; 4]>,
    pub corner_radius: Option<i32>,
    pub shadow: Option<bool>,
    pub output: Option<String>,
    pub layer_order: Option<i32>,
    pub opened_decoration: Option<OpenedDecoration>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedDecoration {
    pub mode: DecorationMode,
    pub rule: Option<DecorationMode>,
}

impl AppliedWindowRule {
    pub fn merge_from(&mut self, rule: &WindowRule) {
        self.widget = self.widget.max(rule.widget);
        if rule.pinned_to_screen {
            self.pinned_to_screen = true;
        }
        if let Some(soc) = rule.suspend_on_close {
            self.suspend_on_close = Some(soc);
        }
        if let Some(rw) = rule.restore_windows {
            self.restore_windows = Some(rw);
        }
        if rule.preserve_aspect_ratio {
            self.preserve_aspect_ratio = true;
        }
        if let Some(f) = rule.focus_on_open {
            self.focus_on_open = Some(f);
        }
        if rule.blur {
            self.blur = true;
        }
        self.pass_keys.merge_from(&rule.pass_keys);
        self.pass_mouse.merge_from(&rule.pass_mouse);
        if rule.decoration.is_some() {
            self.decoration = rule.decoration.clone();
        }
        if let Some(op) = rule.opacity {
            self.opacity = Some(op);
        }
        if rule.app_background.is_some() {
            self.app_background = rule.app_background;
        }
        if let Some(pos) = rule.position {
            self.position = Some(pos);
        }
        if let Some(sz) = rule.size {
            self.size = Some(sz);
        }
        if let Some(fs) = rule.fullscreen {
            self.fullscreen = Some(fs);
        }
        if let Some(bw) = rule.border_width {
            self.border_width = Some(bw);
        }
        if let Some(bc) = rule.border_color {
            self.border_color = Some(bc);
        }
        if let Some(bcf) = rule.border_color_focused {
            self.border_color_focused = Some(bcf);
        }
        if let Some(cr) = rule.corner_radius {
            self.corner_radius = Some(cr);
        }
        if let Some(sh) = rule.shadow {
            self.shadow = Some(sh);
        }
        if rule.output.is_some() {
            self.output = rule.output.clone();
        }
        if let Some(lo) = rule.layer_order {
            self.layer_order = Some(lo);
        }
    }

    pub fn is_widget(&self) -> bool {
        self.widget.is_some()
    }

    pub fn widget_is_immovable(&self) -> bool {
        self.widget == Some(WidgetKind::Fixed)
    }
}

impl From<&WindowRule> for AppliedWindowRule {
    fn from(rule: &WindowRule) -> Self {
        Self {
            focus_on_open: rule.focus_on_open,
            widget: rule.widget,
            pinned_to_screen: rule.pinned_to_screen,
            suspend_on_close: rule.suspend_on_close,
            restore_windows: rule.restore_windows,
            preserve_aspect_ratio: rule.preserve_aspect_ratio,
            decoration: rule.decoration.clone(),
            blur: rule.blur,
            opacity: rule.opacity,
            app_background: rule.app_background,
            pass_keys: rule.pass_keys.clone(),
            pass_mouse: rule.pass_mouse.clone(),
            position: rule.position,
            size: rule.size,
            fullscreen: rule.fullscreen,
            border_width: rule.border_width,
            border_color: rule.border_color,
            border_color_focused: rule.border_color_focused,
            corner_radius: rule.corner_radius,
            shadow: rule.shadow,
            output: rule.output.clone(),
            layer_order: rule.layer_order,
            opened_decoration: None,
        }
    }
}

pub fn effective_decoration_mode<'a>(
    rule_decoration: Option<&'a DecorationMode>,
    default_mode: &'a DecorationMode,
) -> &'a DecorationMode {
    rule_decoration.unwrap_or(default_mode)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RenderGpu {
    #[default]
    Auto,
    Integrated,
    Discrete,
    Path(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GpuScope {
    #[default]
    All,
    RenderOnly,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct BackendConfig {
    pub render_gpu: RenderGpu,
    pub gpus: GpuScope,
    pub wait_for_frame_completion: bool,
    pub disable_direct_scanout: bool,
    pub disable_hardware_cursor: bool,
    pub max_capture_fps: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EffectsConfig {
    pub blur_radius: u32,
    pub blur_strength: f64,
    pub animate_blur_fps: u32,
    pub animation_speed: f64,
    pub animation_scale: f64,
}

impl Default for EffectsConfig {
    fn default() -> Self {
        Self {
            blur_radius: 5,
            blur_strength: 1.5,
            animate_blur_fps: 20,
            animation_speed: 0.5,
            animation_scale: 0.95,
        }
    }
}

pub fn applied_rule(
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
) -> Option<AppliedWindowRule> {
    smithay::wayland::compositor::with_states(surface, |states| {
        states
            .data_map
            .get::<std::sync::Mutex<AppliedWindowRule>>()
            .and_then(|m| m.lock().ok())
            .map(|guard| guard.clone())
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecorationConfig {
    pub bg_color: [u8; 4],
    pub fg_color: [u8; 4],
    pub corner_radius: i32,
    pub default_mode: DecorationMode,
    pub border_width: i32,
    pub border_color: [u8; 4],
    pub border_color_focused: [u8; 4],
    pub opacity: f64,
    pub opacity_focused: f64,
    pub blur: bool,
    pub shadow: bool,
    pub title_bar_height: i32,
    pub font: String,
    pub font_size: u32,
    pub font_weight: FontWeight,
    pub title_align: TitleAlign,
    pub title_bar_style: TitleBarStyle,
    pub title_bar_glow: Option<[u8; 4]>,
    pub beat_glow: Option<[u8; 4]>,
    pub app_background: AppBackground,
    pub app_background_strength: f64,
}

impl Default for DecorationConfig {
    fn default() -> Self {
        Self {
            bg_color: [0xFF, 0xFF, 0xFF, 0xFF],
            fg_color: [0x33, 0x33, 0x33, 0xFF],
            corner_radius: 10,
            default_mode: DecorationMode::Client,
            border_width: 0,
            border_color: [0x33, 0x33, 0x33, 0xFF],
            border_color_focused: [0x33, 0x33, 0x33, 0xFF],
            opacity: 1.0,
            opacity_focused: 1.0,
            blur: false,
            shadow: true,
            title_bar_height: 25,
            font: "Adwaita Sans".to_string(),
            font_size: 11,
            font_weight: FontWeight::Medium,
            title_align: TitleAlign::Center,
            title_bar_style: TitleBarStyle::Plain,
            title_bar_glow: None,
            beat_glow: None,
            app_background: AppBackground::Plain,
            app_background_strength: 0.3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AsciiInk {
    pub light: [u8; 4],
    pub dark: [u8; 4],
    pub strength: f32,
}

impl AsciiInk {
    pub const REACH: (f64, f64) = (22.0, 28.0);

    pub fn mark(&self) -> u8 {
        let colours = (self.light.iter().chain(&self.dark))
            .fold(7u32, |sum, &v| (sum * 31 + u32::from(v)) % 251);
        let strength = (self.strength.clamp(0.0, 1.0) * 250.0).round() as u32;
        ((colours + strength) % 251) as u8 + 1
    }
}

pub fn effective_ascii_ink(
    applied: Option<&AppliedWindowRule>,
    decorations: &DecorationConfig,
    is_fullscreen: bool,
) -> Option<AsciiInk> {
    let wanted = applied
        .and_then(|r| r.app_background)
        .unwrap_or(decorations.app_background);
    if wanted == AppBackground::Plain
        || is_fullscreen
        || applied.is_some_and(|r| r.is_widget())
        || decorations.app_background_strength <= 0.0
    {
        return None;
    }
    let luma = |c: [u8; 4]| 3 * u32::from(c[0]) + 6 * u32::from(c[1]) + u32::from(c[2]);
    let (bg, fg) = (decorations.bg_color, decorations.fg_color);
    let (dark, light) = if luma(bg) < luma(fg) {
        (bg, fg)
    } else {
        (fg, bg)
    };
    Some(AsciiInk {
        light,
        dark,
        strength: decorations.app_background_strength as f32,
    })
}

pub fn effective_border_width(
    applied: Option<&AppliedWindowRule>,
    mode: &DecorationMode,
    decorations: &DecorationConfig,
) -> i32 {
    if matches!(mode, DecorationMode::None) {
        return 0;
    }
    if let Some(bw) = applied.and_then(|r| r.border_width) {
        return bw;
    }
    decorations.border_width
}

pub fn effective_border_color(
    applied: Option<&AppliedWindowRule>,
    decorations: &DecorationConfig,
) -> [u8; 4] {
    applied
        .and_then(|r| r.border_color)
        .unwrap_or(decorations.border_color)
}

pub fn effective_border_color_focused(
    applied: Option<&AppliedWindowRule>,
    decorations: &DecorationConfig,
) -> [u8; 4] {
    applied
        .and_then(|r| r.border_color_focused)
        .unwrap_or(decorations.border_color_focused)
}

pub fn effective_opacity(
    applied: Option<&AppliedWindowRule>,
    decorations: &DecorationConfig,
    is_focused: bool,
    is_fullscreen: bool,
) -> f64 {
    if let Some(pinned) = applied.and_then(|r| r.opacity) {
        return pinned;
    }
    if is_fullscreen || applied.is_some_and(|r| r.is_widget()) {
        return 1.0;
    }
    if is_focused {
        decorations.opacity_focused
    } else {
        decorations.opacity
    }
}

pub fn effective_blur(
    applied: Option<&AppliedWindowRule>,
    decorations: &DecorationConfig,
    is_fullscreen: bool,
) -> bool {
    applied.is_some_and(|r| r.blur) || (decorations.blur && !is_fullscreen)
}

pub fn effective_corner_radius(
    applied: Option<&AppliedWindowRule>,
    mode: &DecorationMode,
    decorations: &DecorationConfig,
) -> i32 {
    if matches!(mode, DecorationMode::None) {
        return 0;
    }
    if let Some(cr) = applied.and_then(|r| r.corner_radius) {
        return cr;
    }
    decorations.corner_radius
}

pub fn effective_shadow_enabled(
    applied: Option<&AppliedWindowRule>,
    mode: &DecorationMode,
    decorations: &DecorationConfig,
) -> bool {
    if matches!(mode, DecorationMode::None) {
        return false;
    }
    if let Some(s) = applied.and_then(|r| r.shadow) {
        return s;
    }
    decorations.shadow
}

impl DecorationConfig {
    pub const SHADOW_RADIUS: f32 = 14.0;
    pub const SHADOW_COLOR: [u8; 4] = [0x00, 0x00, 0x00, 0x66];
    pub const RESIZE_BORDER_WIDTH: i32 = 8;
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutputOutlineSettings {
    pub color: [u8; 4],
    pub thickness: i32,
    pub opacity: f64,
}

impl Default for OutputOutlineSettings {
    fn default() -> Self {
        Self {
            color: [0x77, 0x76, 0x7B, 0xFF],
            thickness: 1,
            opacity: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutputConfig {
    pub name: String,
    pub scale: Option<f64>,
    pub transform: Option<Transform>,
    pub position: OutputPosition,
    pub mode: OutputMode,
    pub hot_corners: HotCorners,
    pub focus_placement: Option<FocusPlacement>,
    pub outer_gap: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl HotCorner {
    pub fn contains(&self, x: f64, y: f64, out_w: f64, out_h: f64, threshold: f64) -> bool {
        let on_left = x < threshold;
        let on_right = x > out_w - threshold;
        let on_top = y < threshold;
        let on_bottom = y > out_h - threshold;
        match self {
            Self::TopLeft => on_left && on_top,
            Self::TopRight => on_right && on_top,
            Self::BottomLeft => on_left && on_bottom,
            Self::BottomRight => on_right && on_bottom,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HotCorners {
    pub bindings: HashMap<HotCorner, Action>,
    pub threshold: f64,
    pub disable_when_fullscreen: bool,
    pub disable_while_dragging: bool,
}

impl Default for HotCorners {
    fn default() -> Self {
        Self {
            bindings: HashMap::new(),
            threshold: Self::DEFAULT_THRESHOLD,
            disable_when_fullscreen: true,
            disable_while_dragging: true,
        }
    }
}

impl HotCorners {
    pub const DEFAULT_THRESHOLD: f64 = 4.0;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum OutputPosition {
    #[default]
    Auto,
    Fixed(i32, i32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum OutputMode {
    #[default]
    Preferred,
    Size(i32, i32),
    SizeRefresh(i32, i32, u32),
    Max,
}

pub const DEFAULT_SHADER: &str = include_str!("../shaders/dot_grid.glsl");

#[derive(Clone, Debug, Default, PartialEq)]
pub enum BackgroundKind {
    Shader {
        path: String,
        texture: Option<String>,
    },
    Tile(String),
    Wallpaper(String),
    None,
    #[default]
    Default,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BackgroundConfig {
    pub kind: BackgroundKind,
    pub mirror_tile: bool,
    pub cache_shader: bool,
    pub transparent_shader: bool,
    pub cache_budget_mb: u32,
    pub animate_fps: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_during_fullscreen_allowlist() {
        assert!(Action::ToggleFullscreen.runs_during_fullscreen());
        assert!(Action::Spawn("foo".into()).runs_during_fullscreen());
        assert!(Action::ReloadConfig.runs_during_fullscreen());
        assert!(Action::SwitchLayout(LayoutSwitch::Next).runs_during_fullscreen());
        assert!(Action::ToggleCursorPan.runs_during_fullscreen());
        assert!(Action::SetTrackpad(TrackpadState::Toggle).runs_during_fullscreen());
        assert!(Action::SendToOutput(Direction::Right).runs_during_fullscreen());
        assert!(Action::ToggleDecoration(DecorationMode::None).runs_during_fullscreen());
        assert!(!Action::CloseWindow.runs_during_fullscreen());
        assert!(!Action::ZoomIn.runs_during_fullscreen());
        assert!(!Action::CenterNearest(Direction::Up).runs_during_fullscreen());
        assert!(!Action::FocusNearest(Direction::Up).runs_during_fullscreen());
    }

    #[test]
    fn action_ends_fullscreen() {
        assert!(Action::ToggleFullscreen.ends_fullscreen());
        assert!(!Action::Spawn("foo".into()).ends_fullscreen());
        assert!(!Action::ToggleDecoration(DecorationMode::Minimal).ends_fullscreen());
        assert!(Action::CloseWindow.ends_fullscreen());
    }

    #[test]
    fn threshold_action_ends_fullscreen() {
        assert!(ThresholdAction::CenterNearest.ends_fullscreen());
        assert!(ThresholdAction::FocusNearest.ends_fullscreen());
        assert!(!ThresholdAction::Fixed(Action::Spawn("foo".into())).ends_fullscreen());
        assert!(ThresholdAction::Fixed(Action::CloseWindow).ends_fullscreen());
    }

    #[test]
    fn all_held_requires_mod3_bit_too() {
        let mod3 = Modifiers {
            mod3: true,
            ..Modifiers::EMPTY
        };
        assert!(!mod3.all_held(&ModifiersState::default()));
        assert!(mod3.all_held(&ModifiersState {
            iso_level5_shift: true,
            ..Default::default()
        }));
    }

    #[test]
    fn focus_placement_default_is_center() {
        assert_eq!(FocusPlacement::default(), FocusPlacement::Center);
    }

    #[test]
    fn focus_placement_pull_all_variants() {
        let cases = [
            (FocusPlacement::Center, (0, 0)),
            (FocusPlacement::Top, (0, -1)),
            (FocusPlacement::Bottom, (0, 1)),
            (FocusPlacement::Left, (-1, 0)),
            (FocusPlacement::Right, (1, 0)),
            (FocusPlacement::TopLeft, (-1, -1)),
            (FocusPlacement::TopRight, (1, -1)),
            (FocusPlacement::BottomLeft, (-1, 1)),
            (FocusPlacement::BottomRight, (1, 1)),
        ];
        for (placement, expected) in cases {
            assert_eq!(placement.pull(), expected, "placement: {placement:?}");
        }
    }

    #[test]
    fn union_combines_mod3_bit() {
        let a = Modifiers {
            mod3: true,
            ..Modifiers::EMPTY
        };
        let b = Modifiers {
            shift: true,
            ..Modifiers::EMPTY
        };
        assert_eq!(
            a.union(&b),
            Modifiers {
                mod3: true,
                shift: true,
                ..Modifiers::EMPTY
            }
        );
    }
}
