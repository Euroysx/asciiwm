#![allow(dead_code)]

use std::cmp::min;
use std::collections::HashMap;
use std::fmt;
use std::fmt::Write as _;
use std::io::Write as _;
use std::os::fd::AsFd as _;
use std::os::unix::fs::FileExt as _;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use smithay::reexports::calloop::EventLoop;

use calloop_wayland_source::WaylandSource;
use wayland_client::backend::Backend;
use wayland_client::backend::protocol::ProtocolError;
use wayland_client::globals::Global;
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::WlDataOffer;
use wayland_client::protocol::wl_data_source::{self, WlDataSource};
use wayland_client::protocol::wl_display::WlDisplay;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_subcompositor::WlSubcompositor;
use wayland_client::protocol::wl_subsurface::WlSubsurface;
use wayland_client::protocol::wl_surface::{self, WlSurface};
use wayland_client::protocol::wl_touch::{self, WlTouch};
use wayland_client::{Connection, Dispatch, Proxy as _, QueueHandle, WEnum};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1::ExtSessionLockManagerV1,
    ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
    ext_session_lock_v1::{self, ExtSessionLockV1},
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_confined_pointer_v1::{
    self, ZwpConfinedPointerV1,
};
use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_locked_pointer_v1::{
    self, ZwpLockedPointerV1,
};
use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_pointer_constraints_v1::{
    Lifetime, ZwpPointerConstraintsV1,
};
use wayland_protocols::wp::relative_pointer::zv1::client::{
    zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
    zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
};
use wayland_protocols::wp::single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1;
use wayland_protocols::wp::tablet::zv2::client::{
    zwp_tablet_manager_v2::ZwpTabletManagerV2,
    zwp_tablet_pad_v2::ZwpTabletPadV2,
    zwp_tablet_seat_v2::{self, ZwpTabletSeatV2},
    zwp_tablet_tool_v2::{self, ZwpTabletToolV2},
    zwp_tablet_v2::{self, ZwpTabletV2},
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols::xdg::activation::v1::client::xdg_activation_token_v1::{
    self, XdgActivationTokenV1,
};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;
use wayland_protocols::xdg::dialog::v1::client::xdg_dialog_v1::XdgDialogV1;
use wayland_protocols::xdg::dialog::v1::client::xdg_wm_dialog_v1::XdgWmDialogV1;
use wayland_protocols::xdg::shell::client::xdg_popup::{self, XdgPopup};
use wayland_protocols::xdg::shell::client::xdg_positioner::{
    Anchor, ConstraintAdjustment, Gravity, XdgPositioner,
};
use wayland_protocols::xdg::shell::client::xdg_surface::{self, XdgSurface};
use wayland_protocols::xdg::shell::client::xdg_toplevel::{self, XdgToplevel};
use wayland_protocols::xdg::shell::client::xdg_wm_base::{self, XdgWmBase};
use wayland_protocols_misc::server_decoration::client::org_kde_kwin_server_decoration::{
    self, OrgKdeKwinServerDecoration,
};
use wayland_protocols_misc::server_decoration::client::org_kde_kwin_server_decoration_manager::{
    self, OrgKdeKwinServerDecorationManager,
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{self, ZwlrLayerShellV1};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, ZwlrLayerSurfaceV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1;
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_configuration_v1::{
    self, ZwlrOutputConfigurationV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_head_v1::{
    self, ZwlrOutputHeadV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_manager_v1::{
    self, ZwlrOutputManagerV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_mode_v1::ZwlrOutputModeV1;

pub struct Client {
    pub id: ClientId,
    pub event_loop: EventLoop<'static, State>,
    pub connection: Connection,
    pub qh: QueueHandle<State>,
    pub display: WlDisplay,
    pub state: State,
}

pub struct State {
    pub qh: QueueHandle<State>,

    pub globals: Vec<Global>,
    pub outputs: HashMap<WlOutput, String>,

    pub compositor: Option<WlCompositor>,
    pub subcompositor: Option<WlSubcompositor>,
    pub xdg_wm_base: Option<XdgWmBase>,
    pub layer_shell: Option<ZwlrLayerShellV1>,
    pub spbm: Option<WpSinglePixelBufferManagerV1>,
    pub shm: Option<WlShm>,
    pub viewporter: Option<WpViewporter>,
    pub fractional_scale_manager: Option<WpFractionalScaleManagerV1>,
    pub seat: Option<WlSeat>,
    pub touch: Option<WlTouch>,
    pub pointer: Option<WlPointer>,
    pub keyboard: Option<WlKeyboard>,
    pub pointer_constraints: Option<ZwpPointerConstraintsV1>,
    pub xdg_activation: Option<XdgActivationV1>,
    pub xdg_wm_dialog: Option<XdgWmDialogV1>,
    pub ext_session_lock_manager: Option<ExtSessionLockManagerV1>,
    pub idle_notifier: Option<ExtIdleNotifierV1>,
    pub virtual_keyboard_manager: Option<ZwpVirtualKeyboardManagerV1>,
    pub tablet_manager: Option<ZwpTabletManagerV2>,
    pub data_device_manager: Option<WlDataDeviceManager>,
    pub data_device: Option<WlDataDevice>,
    pub kde_decoration_manager: Option<OrgKdeKwinServerDecorationManager>,
    pub background_effect_manager: Option<ExtBackgroundEffectManagerV1>,
    pub background_effects: Vec<ExtBackgroundEffectSurfaceV1>,
    pub output_management: OutputManagement,

    pub windows: Vec<Window>,
    pub layers: Vec<LayerSurface>,
    pub popups: Vec<Popup>,
    pub session_locks: Vec<Lock>,
    pub touch_events: Vec<TouchEvent>,
    pub touch_ids: Vec<(TouchEvent, i32)>,
    pub touch_positions: Vec<(TouchEvent, i32, (f64, f64))>,
    pub touch_down_serials: Vec<(i32, u32)>,
    pub idle_events: Vec<IdleEvent>,
    pub constraint_events: Vec<ConstraintEvent>,
    pub pointer_positions: Vec<(f64, f64)>,
    pub pointer_frames: usize,
    pub pointer_buttons: Vec<(u32, u32)>,
    pub pointer_axes: Vec<f64>,
    pub pointer_axes_h: Vec<f64>,
    pub keyboard_events: Vec<KeyboardEvent>,
    pub tablet_tool_events: Vec<TabletToolEvent>,
    pub tablet_events: Vec<TabletEvent>,
    pub tablet_down_serial: Option<u32>,
    pub pointer_enter_serial: Option<u32>,
    pub pointer_button_serial: Option<u32>,
    pub keyboard_enter_serial: Option<u32>,
    pub data_device_events: Vec<DataDeviceEvent>,
    pub data_device_positions: Vec<(f64, f64)>,
    pub data_source_events: Vec<DataSourceEvent>,
    pub kde_default_modes: Vec<org_kde_kwin_server_decoration_manager::Mode>,
    pub kde_decoration_modes: Vec<org_kde_kwin_server_decoration::Mode>,
    pub preferred_scales: Vec<(WlSurface, u32)>,
    pub surface_output_events: Vec<(WlSurface, WlOutput, bool)>,

    pub activation_token: Option<String>,

    pub ext_workspace: ExtWorkspace,
}

#[derive(Default)]
pub struct ExtWorkspace {
    pub manager: Option<ExtWorkspaceManagerV1>,
    pub group: Option<ExtWorkspaceGroupHandleV1>,
    pub group_capabilities: Option<u32>,
    pub done_count: usize,
    pub finished: bool,
    pub output_enters: Vec<WlOutput>,
    pub output_leaves: Vec<WlOutput>,
    pub workspace_enters: Vec<ExtWorkspaceHandleV1>,
    pub workspace_leaves: Vec<ExtWorkspaceHandleV1>,
    pub workspaces: Vec<WorkspaceRecord>,
}

pub struct WorkspaceRecord {
    pub handle: ExtWorkspaceHandleV1,
    pub id: Option<String>,
    pub name: Option<String>,
    pub capabilities: Option<u32>,
    pub state: Option<u32>,
    pub removed: bool,
}

impl ExtWorkspace {
    pub fn names(&self) -> Vec<String> {
        self.workspaces
            .iter()
            .filter(|w| !w.removed)
            .filter_map(|w| w.name.clone())
            .collect()
    }

    pub fn workspace(&self, name: &str) -> Option<&WorkspaceRecord> {
        self.workspaces
            .iter()
            .find(|w| !w.removed && w.name.as_deref() == Some(name))
    }

    pub fn active(&self) -> Option<&str> {
        let active_bit = ext_workspace_handle_v1::State::Active.bits();
        self.workspaces
            .iter()
            .find(|w| !w.removed && w.state.is_some_and(|s| s & active_bit != 0))
            .and_then(|w| w.name.as_deref())
    }

    pub fn entered(&self, name: &str) -> bool {
        self.workspaces
            .iter()
            .any(|w| w.name.as_deref() == Some(name) && self.workspace_enters.contains(&w.handle))
    }
}

#[derive(Default)]
pub struct OutputManagement {
    pub manager: Option<ZwlrOutputManagerV1>,
    pub serial: Option<u32>,
    pub heads: HashMap<ZwlrOutputHeadV1, HeadRecord>,
    pub outcomes: Vec<ConfOutcome>,
    pub finished: bool,
}

#[derive(Default)]
pub struct HeadRecord {
    pub name: String,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfOutcome {
    Succeeded,
    Failed,
    Cancelled,
}

impl OutputManagement {
    pub fn head(&self, name: &str) -> Option<ZwlrOutputHeadV1> {
        self.heads
            .iter()
            .find(|(_, record)| record.name == name)
            .map(|(head, _)| head.clone())
    }

    pub fn enabled(&self, name: &str) -> Option<bool> {
        self.heads
            .values()
            .find(|record| record.name == name)
            .and_then(|record| record.enabled)
    }

    pub fn last_outcome(&self) -> Option<ConfOutcome> {
        self.outcomes.last().copied()
    }
}

pub struct Window {
    pub qh: QueueHandle<State>,
    pub spbm: WpSinglePixelBufferManagerV1,
    pub shm: WlShm,
    pub seat: WlSeat,

    pub surface: WlSurface,
    pub xdg_surface: XdgSurface,
    pub xdg_toplevel: XdgToplevel,
    pub viewport: WpViewport,
    pub pending_configure: Configure,
    pub configures_received: Vec<(u32, Configure)>,
    pub close_requested: bool,
    shm_buffer: Option<(std::fs::File, WlShmPool, WlBuffer)>,

    pub configures_looked_at: usize,
}

pub struct LayerSurface {
    pub qh: QueueHandle<State>,
    pub spbm: WpSinglePixelBufferManagerV1,
    pub shm: WlShm,

    pub surface: WlSurface,
    pub layer_surface: ZwlrLayerSurfaceV1,
    pub viewport: WpViewport,
    pub configures_received: Vec<(u32, LayerConfigure)>,
    pub close_requested: bool,

    shm_buffer: Option<(std::fs::File, WlShmPool, WlBuffer)>,

    pub configures_looked_at: usize,
}

pub struct Popup {
    pub qh: QueueHandle<State>,
    pub spbm: WpSinglePixelBufferManagerV1,
    pub seat: WlSeat,

    pub surface: WlSurface,
    pub xdg_surface: XdgSurface,
    pub xdg_popup: XdgPopup,
    pub viewport: WpViewport,
    pub pending_configure: PopupConfigure,
    pub configures_received: Vec<(u32, PopupConfigure)>,
    pub popup_done: bool,

    pub configures_looked_at: usize,
}

pub struct Lock {
    pub qh: QueueHandle<State>,
    pub spbm: WpSinglePixelBufferManagerV1,
    pub lock: ExtSessionLockV1,
    pub events: Vec<LockEvent>,
    pub surfaces: Vec<LockSurface>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockEvent {
    Locked,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleEvent {
    Idled,
    Resumed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintEvent {
    Locked,
    Unlocked,
    Confined,
    Unconfined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchEvent {
    Down,
    Up,
    Motion,
    Frame,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyboardEvent {
    Keymap(String),
    Key {
        key: u32,
        state: u32,
    },
    Modifiers {
        mods_depressed: u32,
        mods_locked: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum DataDeviceEvent {
    Enter { surface: WlSurface },
    Leave,
    Drop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSourceEvent {
    Cancelled,
    DropPerformed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabletEvent {
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TabletToolEvent {
    Type(u32),
    Capability(u32),
    Done,
    Removed,
    ProximityIn {
        surface: WlSurface,
    },
    ProximityOut,
    Down,
    Up,
    Motion {
        x: f64,
        y: f64,
    },
    Pressure(u32),
    Distance(u32),
    Tilt {
        x: f64,
        y: f64,
    },
    Rotation(f64),
    Slider(i32),
    Wheel {
        degrees: f64,
        clicks: i32,
    },
    Button {
        button: u32,
        state: u32,
    },
    Frame,
}

pub struct LockSurface {
    pub qh: QueueHandle<State>,
    pub spbm: WpSinglePixelBufferManagerV1,

    pub surface: WlSurface,
    pub lock_surface: ExtSessionLockSurfaceV1,
    pub viewport: WpViewport,
    pub configures_received: Vec<(u32, (u32, u32))>,
}

#[derive(Debug, Clone, Default)]
pub struct Configure {
    pub size: (i32, i32),
    pub bounds: Option<(i32, i32)>,
    pub states: Vec<xdg_toplevel::State>,
}

#[derive(Debug, Clone, Copy)]
pub struct LayerConfigure {
    pub size: (u32, u32),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PopupConfigure {
    pub pos: (i32, i32),
    pub size: (i32, i32),
}

#[derive(Clone, Copy, Default)]
pub struct LayerMargin {
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub left: i32,
}

#[derive(Clone, Copy, Default)]
pub struct LayerConfigureProps {
    pub size: Option<(u32, u32)>,
    pub anchor: Option<zwlr_layer_surface_v1::Anchor>,
    pub exclusive_zone: Option<i32>,
    pub margin: Option<LayerMargin>,
    pub kb_interactivity: Option<zwlr_layer_surface_v1::KeyboardInteractivity>,
    pub layer: Option<zwlr_layer_shell_v1::Layer>,
    pub exclusive_edge: Option<zwlr_layer_surface_v1::Anchor>,
}

#[derive(Clone, Copy)]
pub struct PopupProps {
    pub size: (i32, i32),
    pub anchor_rect: (i32, i32, i32, i32),
    pub anchor: Anchor,
    pub gravity: Gravity,
    pub offset: (i32, i32),
    pub constraint_adjustment: ConstraintAdjustment,
}

impl Default for PopupProps {
    fn default() -> Self {
        Self {
            size: (200, 100),
            anchor_rect: (0, 0, 1, 1),
            anchor: Anchor::None,
            gravity: Gravity::None,
            offset: (0, 0),
            constraint_adjustment: ConstraintAdjustment::empty(),
        }
    }
}

#[derive(Default)]
pub struct SyncData {
    pub done: AtomicBool,
}

static CLIENT_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClientId(u64);

impl ClientId {
    fn next() -> ClientId {
        ClientId(CLIENT_ID_COUNTER.fetch_add(1, Ordering::Relaxed))
    }
}

impl fmt::Display for Configure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "size: {} × {}, ", self.size.0, self.size.1)?;
        if let Some(bounds) = self.bounds {
            write!(f, "bounds: {} × {}, ", bounds.0, bounds.1)?;
        } else {
            write!(f, "bounds: none, ")?;
        }
        write!(f, "states: {:?}", self.states)?;
        Ok(())
    }
}

impl fmt::Display for LayerConfigure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "size: {} × {}", self.size.0, self.size.1)?;
        Ok(())
    }
}

impl fmt::Display for PopupConfigure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "pos: {} , {}, size: {} × {}",
            self.pos.0, self.pos.1, self.size.0, self.size.1
        )?;
        Ok(())
    }
}

impl Client {
    pub fn new(stream: UnixStream) -> Self {
        let id = ClientId::next();

        let event_loop = EventLoop::try_new().unwrap();
        let backend = Backend::connect(stream).unwrap();
        let connection = Connection::from_backend(backend);
        let queue = connection.new_event_queue();
        let qh = queue.handle();
        WaylandSource::new(connection.clone(), queue)
            .insert(event_loop.handle())
            .unwrap();

        let display = connection.display();
        let _registry = display.get_registry(&qh, ());
        connection.flush().unwrap();

        let state = State {
            qh: qh.clone(),
            globals: Vec::new(),
            outputs: HashMap::new(),
            compositor: None,
            subcompositor: None,
            xdg_wm_base: None,
            layer_shell: None,
            spbm: None,
            shm: None,
            viewporter: None,
            fractional_scale_manager: None,
            seat: None,
            touch: None,
            pointer: None,
            keyboard: None,
            pointer_constraints: None,
            xdg_activation: None,
            xdg_wm_dialog: None,
            ext_session_lock_manager: None,
            idle_notifier: None,
            virtual_keyboard_manager: None,
            tablet_manager: None,
            data_device_manager: None,
            data_device: None,
            kde_decoration_manager: None,
            background_effect_manager: None,
            background_effects: Vec::new(),
            output_management: OutputManagement::default(),
            windows: Vec::new(),
            layers: Vec::new(),
            popups: Vec::new(),
            session_locks: Vec::new(),
            touch_events: Vec::new(),
            touch_ids: Vec::new(),
            touch_positions: Vec::new(),
            touch_down_serials: Vec::new(),
            idle_events: Vec::new(),
            constraint_events: Vec::new(),
            pointer_positions: Vec::new(),
            pointer_frames: 0,
            pointer_buttons: Vec::new(),
            pointer_axes: Vec::new(),
            pointer_axes_h: Vec::new(),
            keyboard_events: Vec::new(),
            tablet_tool_events: Vec::new(),
            tablet_events: Vec::new(),
            tablet_down_serial: None,
            pointer_enter_serial: None,
            pointer_button_serial: None,
            keyboard_enter_serial: None,
            data_device_events: Vec::new(),
            data_device_positions: Vec::new(),
            data_source_events: Vec::new(),
            kde_default_modes: Vec::new(),
            kde_decoration_modes: Vec::new(),
            preferred_scales: Vec::new(),
            surface_output_events: Vec::new(),
            activation_token: None,
            ext_workspace: ExtWorkspace::default(),
        };

        Self {
            id,
            event_loop,
            connection,
            qh,
            display,
            state,
        }
    }

    pub fn dispatch(&mut self) {
        let result = self.event_loop.dispatch(Duration::ZERO, &mut self.state);

        if let Some(error) = self.connection.protocol_error() {
            panic!("{error}");
        }

        result.unwrap();
    }

    pub fn flush(&self) {
        self.connection.flush().unwrap();
    }

    pub fn protocol_error(&mut self) -> Option<ProtocolError> {
        let result = self.event_loop.dispatch(Duration::ZERO, &mut self.state);
        let error = self.connection.protocol_error();
        if error.is_none()
            && let Err(err) = result
        {
            eprintln!(
                "Client::protocol_error: dispatch failed with no protocol error latched: {err}"
            );
        }
        error
    }

    pub fn send_sync(&self) -> Arc<SyncData> {
        let data = Arc::new(SyncData::default());
        self.display.sync(&self.qh, data.clone());
        self.connection.flush().unwrap();
        data
    }

    pub fn frame(&self, surface: &WlSurface) -> Arc<SyncData> {
        let data = Arc::new(SyncData::default());
        surface.frame(&self.qh, data.clone());
        surface.commit();
        self.connection.flush().unwrap();
        data
    }

    pub fn create_window(&mut self) -> &mut Window {
        self.state.create_window()
    }

    pub fn window(&mut self, surface: &WlSurface) -> &mut Window {
        self.state.window(surface)
    }

    pub fn create_subsurface(
        &mut self,
        parent: &WlSurface,
        position: (i32, i32),
        size: (u16, u16),
    ) -> WlSurface {
        self.state.create_subsurface(parent, position, size)
    }

    pub fn create_subsurface_with_role(
        &mut self,
        parent: &WlSurface,
        position: (i32, i32),
        size: (u16, u16),
    ) -> (WlSurface, WlSubsurface) {
        self.state
            .create_subsurface_with_role(parent, position, size)
    }

    pub fn adopt_as_subsurface(
        &mut self,
        surface: &WlSurface,
        parent: &WlSurface,
        position: (i32, i32),
        size: (u16, u16),
    ) {
        self.state
            .adopt_as_subsurface(surface, parent, position, size);
    }

    pub fn adopt_as_popup(
        &mut self,
        surface: &WlSurface,
        parent: &WlSurface,
        props: PopupProps,
    ) -> &mut Popup {
        self.state.adopt_as_popup(surface, parent, props)
    }

    pub fn set_opaque_region(&mut self, surface: &WlSurface, rects: &[(i32, i32, i32, i32)]) {
        self.state.set_opaque_region(surface, rects);
    }

    pub fn set_input_region(&mut self, surface: &WlSurface, rects: &[(i32, i32, i32, i32)]) {
        self.state.set_input_region(surface, rects);
    }

    pub fn set_blur_region(&mut self, surface: &WlSurface, rects: &[(i32, i32, i32, i32)]) {
        self.state.set_blur_region(surface, rects);
    }

    pub fn create_layer(
        &mut self,
        output: Option<&WlOutput>,
        layer: zwlr_layer_shell_v1::Layer,
        namespace: &str,
    ) -> &mut LayerSurface {
        self.state.create_layer(output, layer, namespace.to_owned())
    }

    pub fn recreate_layer(
        &mut self,
        surface: &WlSurface,
        output: Option<&WlOutput>,
        layer: zwlr_layer_shell_v1::Layer,
        namespace: &str,
    ) -> &mut LayerSurface {
        self.state
            .recreate_layer(surface, output, layer, namespace.to_owned())
    }

    pub fn layer(&mut self, surface: &WlSurface) -> &mut LayerSurface {
        self.state.layer(surface)
    }

    pub fn create_popup(&mut self, parent: &WlSurface) -> &mut Popup {
        self.state.create_popup(parent)
    }

    pub fn create_popup_with(&mut self, parent: &WlSurface, props: PopupProps) -> &mut Popup {
        self.state.create_popup_with(parent, props)
    }

    pub fn create_layer_popup(&mut self, parent: &WlSurface) -> &mut Popup {
        self.state.create_layer_popup(parent)
    }

    pub fn create_layer_popup_with(&mut self, parent: &WlSurface, props: PopupProps) -> &mut Popup {
        self.state.create_layer_popup_with(parent, props)
    }

    pub fn popup(&mut self, surface: &WlSurface) -> &mut Popup {
        self.state.popup(surface)
    }

    pub fn reposition_popup(&mut self, surface: &WlSurface, props: PopupProps) {
        self.state.reposition_popup(surface, props);
    }

    pub fn drop_popup_role(&mut self, surface: &WlSurface) {
        self.state.drop_popup_role(surface);
    }

    pub fn request_activation_token(&mut self, requester: &WlSurface, with_serial: bool) {
        self.state
            .request_activation_token(requester, with_serial.then_some(1));
    }

    pub fn request_activation_token_with_serial(&mut self, requester: &WlSurface, serial: u32) {
        self.state.request_activation_token(requester, Some(serial));
    }

    pub fn get_dialog(&mut self, toplevel: &XdgToplevel) -> XdgDialogV1 {
        let wm_dialog = self.state.xdg_wm_dialog.as_ref().unwrap();
        wm_dialog.get_xdg_dialog(toplevel, &self.qh, ())
    }

    pub fn activate(&mut self, target: &WlSurface) {
        self.state.activate(target);
    }

    pub fn output(&mut self, name: &str) -> WlOutput {
        self.state
            .outputs
            .iter()
            .find(|(_, v)| *v == name)
            .unwrap()
            .0
            .clone()
    }

    pub fn lock_pointer(&mut self, surface: &WlSurface) -> ZwpLockedPointerV1 {
        self.state.lock_pointer(surface)
    }

    pub fn lock_pointer_oneshot(&mut self, surface: &WlSurface) -> ZwpLockedPointerV1 {
        self.state.lock_pointer_oneshot(surface)
    }

    pub fn confine_pointer(&mut self, surface: &WlSurface) -> ZwpConfinedPointerV1 {
        self.state.confine_pointer(surface)
    }

    pub fn lock_pointer_with_region(
        &mut self,
        surface: &WlSurface,
        rects: &[(i32, i32, i32, i32)],
    ) -> ZwpLockedPointerV1 {
        self.state.lock_pointer_with_region(surface, rects)
    }

    pub fn confine_pointer_with_region(
        &mut self,
        surface: &WlSurface,
        rects: &[(i32, i32, i32, i32)],
    ) -> ZwpConfinedPointerV1 {
        self.state.confine_pointer_with_region(surface, rects)
    }

    pub fn set_confine_region(
        &mut self,
        confine: &ZwpConfinedPointerV1,
        rects: &[(i32, i32, i32, i32)],
    ) {
        self.state.set_confine_region(confine, rects);
    }

    pub fn get_idle_notification(&mut self, timeout_ms: u32) -> ExtIdleNotificationV1 {
        let notifier = self.state.idle_notifier.as_ref().unwrap();
        let seat = self.state.seat.as_ref().unwrap();
        notifier.get_idle_notification(timeout_ms, seat, &self.state.qh, ())
    }

    pub fn lock_session(&mut self) {
        self.state.lock_session();
    }

    pub fn lock_events(&mut self) -> &[LockEvent] {
        &self.state.session_locks.last().unwrap().events
    }

    pub fn create_lock_surface(&mut self, output: &WlOutput) -> &mut LockSurface {
        self.state.create_lock_surface(output)
    }

    pub fn destroy_lock_object(&mut self) {
        self.state.destroy_lock_object();
    }

    pub fn unlock_session(&mut self) {
        self.state.unlock_session();
    }

    pub fn retake_lock_surface(
        &mut self,
        surface: &WlSurface,
        output: &WlOutput,
    ) -> &mut LockSurface {
        self.state.retake_lock_surface(surface, output)
    }

    pub fn lock_surface(&mut self, surface: &WlSurface) -> &mut LockSurface {
        self.state.lock_surface(surface)
    }

    pub fn last_lock_surface(&mut self) -> &mut LockSurface {
        self.state.last_lock_surface()
    }

    pub fn keyboard_events(&self) -> &[KeyboardEvent] {
        &self.state.keyboard_events
    }

    pub fn drain_keyboard_events(&mut self) -> Vec<KeyboardEvent> {
        std::mem::take(&mut self.state.keyboard_events)
    }

    pub fn get_fractional_scale(&mut self, surface: &WlSurface) -> WpFractionalScaleV1 {
        let manager = self.state.fractional_scale_manager.as_ref().unwrap();
        manager.get_fractional_scale(surface, &self.qh, surface.clone())
    }

    pub fn preferred_scales_for(&self, surface: &WlSurface) -> Vec<u32> {
        self.state
            .preferred_scales
            .iter()
            .filter(|(s, _)| s == surface)
            .map(|(_, scale)| *scale)
            .collect()
    }

    pub fn outputs_of(&self, surface: &WlSurface) -> Vec<String> {
        let mut on: Vec<&WlOutput> = Vec::new();
        for (s, output, entered) in &self.state.surface_output_events {
            if s != surface {
                continue;
            }
            on.retain(|o| *o != output);
            if *entered {
                on.push(output);
            }
        }
        on.into_iter()
            .map(|o| self.state.outputs[o].clone())
            .collect()
    }

    pub fn output_events_of(&self, surface: &WlSurface) -> Vec<(String, bool)> {
        self.state
            .surface_output_events
            .iter()
            .filter(|(s, ..)| s == surface)
            .map(|(_, output, entered)| (self.state.outputs[output].clone(), *entered))
            .collect()
    }

    pub fn create_kde_decoration(&mut self, surface: &WlSurface) -> OrgKdeKwinServerDecoration {
        let manager = self.state.kde_decoration_manager.as_ref().unwrap();
        let decoration = manager.create(surface, &self.qh, ());
        self.connection.flush().unwrap();
        decoration
    }

    pub fn create_virtual_keyboard(&mut self) -> ZwpVirtualKeyboardV1 {
        let manager = self.state.virtual_keyboard_manager.as_ref().unwrap();
        let seat = self.state.seat.as_ref().unwrap();
        let keyboard = manager.create_virtual_keyboard(seat, &self.qh, ());
        self.connection.flush().unwrap();
        keyboard
    }

    pub fn get_tablet_seat(&mut self) -> ZwpTabletSeatV2 {
        let manager = self.state.tablet_manager.as_ref().unwrap();
        let seat = self.state.seat.as_ref().unwrap();
        let tablet_seat = manager.get_tablet_seat(seat, &self.qh, ());
        self.connection.flush().unwrap();
        tablet_seat
    }

    pub fn get_data_device(&mut self) {
        let manager = self.state.data_device_manager.as_ref().unwrap();
        let seat = self.state.seat.as_ref().unwrap();
        self.state.data_device = Some(manager.get_data_device(seat, &self.qh, ()));
        self.connection.flush().unwrap();
    }

    pub fn start_drag(&mut self, origin: &WlSurface, serial: u32) {
        self.start_drag_with_icon(origin, None, serial);
    }

    pub fn start_drag_with_icon(
        &mut self,
        origin: &WlSurface,
        icon: Option<&WlSurface>,
        serial: u32,
    ) {
        let manager = self.state.data_device_manager.as_ref().unwrap();
        let source = manager.create_data_source(&self.qh, ());
        source.offer("text/plain".to_owned());
        source.set_actions(DndAction::Copy);
        let device = self.state.data_device.as_ref().unwrap();
        device.start_drag(Some(&source), origin, icon, serial);
        self.connection.flush().unwrap();
    }

    pub fn start_local_drag(&mut self, origin: &WlSurface, icon: Option<&WlSurface>, serial: u32) {
        let device = self.state.data_device.as_ref().unwrap();
        device.start_drag(None, origin, icon, serial);
        self.connection.flush().unwrap();
    }

    pub fn create_icon_surface(&mut self) -> WlSurface {
        let compositor = self.state.compositor.as_ref().unwrap();
        let surface = compositor.create_surface(&self.qh, ());
        self.connection.flush().unwrap();
        surface
    }

    pub fn hide_pointer_cursor(&mut self) {
        let serial = self.state.pointer_enter_serial.unwrap();
        self.state
            .pointer
            .as_ref()
            .unwrap()
            .set_cursor(serial, None, 0, 0);
        self.connection.flush().unwrap();
    }

    pub fn drain_tablet_tool_events(&mut self) -> Vec<TabletToolEvent> {
        std::mem::take(&mut self.state.tablet_tool_events)
    }

    pub fn virtual_keyboard_keymap(&mut self, keyboard: &ZwpVirtualKeyboardV1, text: &str) {
        let file = shm_file(text.as_bytes());
        keyboard.keymap(
            wl_keyboard::KeymapFormat::XkbV1 as u32,
            file.as_fd(),
            text.len() as u32,
        );
        self.connection.flush().unwrap();
    }

    pub fn virtual_keyboard_key(
        &mut self,
        keyboard: &ZwpVirtualKeyboardV1,
        time: u32,
        key: u32,
        pressed: bool,
    ) {
        keyboard.key(time, key, pressed as u32);
        self.connection.flush().unwrap();
    }

    pub fn virtual_keyboard_modifiers(
        &mut self,
        keyboard: &ZwpVirtualKeyboardV1,
        mods_depressed: u32,
    ) {
        self.virtual_keyboard_modifiers_in_group(keyboard, mods_depressed, 0);
    }

    pub fn virtual_keyboard_modifiers_in_group(
        &mut self,
        keyboard: &ZwpVirtualKeyboardV1,
        mods_depressed: u32,
        group: u32,
    ) {
        keyboard.modifiers(mods_depressed, 0, 0, group);
        self.connection.flush().unwrap();
    }

    pub fn virtual_keyboard_destroy(&mut self, keyboard: &ZwpVirtualKeyboardV1) {
        keyboard.destroy();
        self.connection.flush().unwrap();
    }
}

impl State {
    pub fn create_window(&mut self) -> &mut Window {
        let compositor = self.compositor.as_ref().unwrap();
        let xdg_wm_base = self.xdg_wm_base.as_ref().unwrap();
        let viewporter = self.viewporter.as_ref().unwrap();

        let surface = compositor.create_surface(&self.qh, ());
        let xdg_surface = xdg_wm_base.get_xdg_surface(&surface, &self.qh, ());
        let xdg_toplevel = xdg_surface.get_toplevel(&self.qh, ());
        let viewport = viewporter.get_viewport(&surface, &self.qh, ());

        let window = Window {
            qh: self.qh.clone(),
            spbm: self.spbm.clone().unwrap(),
            shm: self.shm.clone().unwrap(),
            seat: self.seat.clone().unwrap(),

            surface,
            xdg_surface,
            xdg_toplevel,
            viewport,
            pending_configure: Configure::default(),
            configures_received: Vec::new(),
            close_requested: false,
            shm_buffer: None,

            configures_looked_at: 0,
        };

        self.windows.push(window);
        self.windows.last_mut().unwrap()
    }

    pub fn window(&mut self, surface: &WlSurface) -> &mut Window {
        self.windows
            .iter_mut()
            .find(|w| w.surface == *surface)
            .unwrap()
    }

    pub fn create_subsurface(
        &mut self,
        parent: &WlSurface,
        position: (i32, i32),
        size: (u16, u16),
    ) -> WlSurface {
        self.create_subsurface_with_role(parent, position, size).0
    }

    pub fn create_subsurface_with_role(
        &mut self,
        parent: &WlSurface,
        position: (i32, i32),
        size: (u16, u16),
    ) -> (WlSurface, WlSubsurface) {
        let surface = self
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&self.qh, ());
        let subsurface = self.adopt_as_subsurface(&surface, parent, position, size);
        (surface, subsurface)
    }

    pub fn adopt_as_subsurface(
        &mut self,
        surface: &WlSurface,
        parent: &WlSurface,
        position: (i32, i32),
        size: (u16, u16),
    ) -> WlSubsurface {
        let subcompositor = self.subcompositor.as_ref().unwrap();
        let viewporter = self.viewporter.as_ref().unwrap();
        let spbm = self.spbm.as_ref().unwrap();

        let subsurface = subcompositor.get_subsurface(surface, parent, &self.qh, ());
        subsurface.set_position(position.0, position.1);
        let viewport = viewporter.get_viewport(surface, &self.qh, ());
        viewport.set_destination(i32::from(size.0), i32::from(size.1));
        let buffer = spbm.create_u32_rgba_buffer(0, 0, 0, 0, &self.qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.commit();
        parent.commit();
        subsurface
    }

    pub fn set_opaque_region(&mut self, surface: &WlSurface, rects: &[(i32, i32, i32, i32)]) {
        let region = self.region_from(rects);
        surface.set_opaque_region(Some(&region));
        region.destroy();
    }

    pub fn set_input_region(&mut self, surface: &WlSurface, rects: &[(i32, i32, i32, i32)]) {
        let region = self.region_from(rects);
        surface.set_input_region(Some(&region));
        region.destroy();
    }

    pub fn set_blur_region(&mut self, surface: &WlSurface, rects: &[(i32, i32, i32, i32)]) {
        let region = self.region_from(rects);
        let effect = self
            .background_effect_manager
            .as_ref()
            .unwrap()
            .get_background_effect(surface, &self.qh, ());
        effect.set_blur_region(Some(&region));
        region.destroy();
        self.background_effects.push(effect);
    }

    fn region_from(&self, rects: &[(i32, i32, i32, i32)]) -> WlRegion {
        let region = self
            .compositor
            .as_ref()
            .unwrap()
            .create_region(&self.qh, ());
        for &(x, y, w, h) in rects {
            region.add(x, y, w, h);
        }
        region
    }

    pub fn create_layer(
        &mut self,
        output: Option<&WlOutput>,
        layer: zwlr_layer_shell_v1::Layer,
        namespace: String,
    ) -> &mut LayerSurface {
        let compositor = self.compositor.as_ref().unwrap();
        let layer_shell = self.layer_shell.as_ref().unwrap();
        let viewporter = self.viewporter.as_ref().unwrap();

        let surface = compositor.create_surface(&self.qh, ());
        let layer_surface =
            layer_shell.get_layer_surface(&surface, output, layer, namespace, &self.qh, ());
        let viewport = viewporter.get_viewport(&surface, &self.qh, ());

        let layer_surface = LayerSurface {
            qh: self.qh.clone(),
            spbm: self.spbm.clone().unwrap(),
            shm: self.shm.clone().unwrap(),

            surface,
            layer_surface,
            viewport,
            configures_received: Vec::new(),
            close_requested: false,

            shm_buffer: None,

            configures_looked_at: 0,
        };

        self.layers.push(layer_surface);
        self.layers.last_mut().unwrap()
    }

    pub fn recreate_layer(
        &mut self,
        surface: &WlSurface,
        output: Option<&WlOutput>,
        layer: zwlr_layer_shell_v1::Layer,
        namespace: String,
    ) -> &mut LayerSurface {
        let shell = self.layer_shell.clone().unwrap();
        let entry = self
            .layers
            .iter_mut()
            .find(|l| l.surface == *surface)
            .unwrap();
        entry.layer_surface.destroy();
        entry.layer_surface =
            shell.get_layer_surface(surface, output, layer, namespace, &self.qh, ());
        entry.configures_received.clear();
        entry.configures_looked_at = 0;
        entry.close_requested = false;
        entry
    }

    pub fn layer(&mut self, surface: &WlSurface) -> &mut LayerSurface {
        self.layers
            .iter_mut()
            .find(|w| w.surface == *surface)
            .unwrap()
    }

    fn build_positioner(&self, props: PopupProps) -> XdgPositioner {
        let xdg_wm_base = self.xdg_wm_base.as_ref().unwrap();
        let positioner = xdg_wm_base.create_positioner(&self.qh, ());
        positioner.set_size(props.size.0, props.size.1);
        let (x, y, w, h) = props.anchor_rect;
        positioner.set_anchor_rect(x, y, w, h);
        positioner.set_anchor(props.anchor);
        positioner.set_gravity(props.gravity);
        positioner.set_constraint_adjustment(props.constraint_adjustment);
        positioner.set_offset(props.offset.0, props.offset.1);
        positioner
    }

    pub fn create_popup(&mut self, parent: &WlSurface) -> &mut Popup {
        self.create_popup_with(parent, PopupProps::default())
    }

    pub fn create_popup_with(&mut self, parent: &WlSurface, props: PopupProps) -> &mut Popup {
        let parent_xdg = self
            .windows
            .iter()
            .find(|w| w.surface == *parent)
            .map(|w| w.xdg_surface.clone())
            .or_else(|| {
                self.popups
                    .iter()
                    .find(|p| p.surface == *parent)
                    .map(|p| p.xdg_surface.clone())
            })
            .unwrap();

        let surface = self
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&self.qh, ());
        self.create_popup_on(surface, &parent_xdg, props)
    }

    pub fn adopt_as_popup(
        &mut self,
        surface: &WlSurface,
        parent: &WlSurface,
        props: PopupProps,
    ) -> &mut Popup {
        let parent_xdg = self
            .windows
            .iter()
            .find(|w| w.surface == *parent)
            .unwrap()
            .xdg_surface
            .clone();
        self.create_popup_on(surface.clone(), &parent_xdg, props)
    }

    fn create_popup_on(
        &mut self,
        surface: WlSurface,
        parent_xdg: &XdgSurface,
        props: PopupProps,
    ) -> &mut Popup {
        let positioner = self.build_positioner(props);

        let xdg_wm_base = self.xdg_wm_base.as_ref().unwrap();
        let xdg_surface = xdg_wm_base.get_xdg_surface(&surface, &self.qh, ());
        let xdg_popup = xdg_surface.get_popup(Some(parent_xdg), &positioner, &self.qh, ());
        positioner.destroy();

        self.finish_popup(surface, xdg_surface, xdg_popup)
    }

    pub fn create_layer_popup(&mut self, parent: &WlSurface) -> &mut Popup {
        self.create_layer_popup_with(parent, PopupProps::default())
    }

    pub fn create_layer_popup_with(&mut self, parent: &WlSurface, props: PopupProps) -> &mut Popup {
        let parent_layer = self
            .layers
            .iter()
            .find(|l| l.surface == *parent)
            .unwrap()
            .layer_surface
            .clone();

        let positioner = self.build_positioner(props);

        let compositor = self.compositor.as_ref().unwrap();
        let xdg_wm_base = self.xdg_wm_base.as_ref().unwrap();
        let surface = compositor.create_surface(&self.qh, ());
        let xdg_surface = xdg_wm_base.get_xdg_surface(&surface, &self.qh, ());
        let xdg_popup = xdg_surface.get_popup(None, &positioner, &self.qh, ());
        positioner.destroy();
        parent_layer.get_popup(&xdg_popup);

        self.finish_popup(surface, xdg_surface, xdg_popup)
    }

    fn finish_popup(
        &mut self,
        surface: WlSurface,
        xdg_surface: XdgSurface,
        xdg_popup: XdgPopup,
    ) -> &mut Popup {
        let viewport = self
            .viewporter
            .as_ref()
            .unwrap()
            .get_viewport(&surface, &self.qh, ());

        let popup = Popup {
            qh: self.qh.clone(),
            spbm: self.spbm.clone().unwrap(),
            seat: self.seat.clone().unwrap(),

            surface,
            xdg_surface,
            xdg_popup,
            viewport,
            pending_configure: PopupConfigure::default(),
            configures_received: Vec::new(),
            popup_done: false,

            configures_looked_at: 0,
        };

        self.popups.push(popup);
        self.popups.last_mut().unwrap()
    }

    pub fn popup(&mut self, surface: &WlSurface) -> &mut Popup {
        self.popups
            .iter_mut()
            .find(|p| p.surface == *surface)
            .unwrap()
    }

    pub fn reposition_popup(&mut self, surface: &WlSurface, props: PopupProps) {
        let positioner = self.build_positioner(props);
        let popup = self.popups.iter().find(|p| p.surface == *surface).unwrap();
        popup.xdg_popup.reposition(&positioner, 0);
        positioner.destroy();
    }

    pub fn drop_popup_role(&mut self, surface: &WlSurface) {
        let index = self.popups.iter().position(|p| p.surface == *surface);
        let popup = self.popups.remove(index.unwrap());
        popup.xdg_popup.destroy();
        popup.xdg_surface.destroy();
        popup.viewport.destroy();
    }

    pub fn request_activation_token(&mut self, requester: &WlSurface, serial: Option<u32>) {
        let activation = self.xdg_activation.as_ref().unwrap();
        let token = activation.get_activation_token(&self.qh, ());
        if let Some(serial) = serial {
            let seat = self.seat.as_ref().unwrap();
            token.set_serial(serial, seat);
        }
        token.set_surface(requester);
        token.commit();

        self.activation_token = None;
    }

    pub fn activate(&mut self, target: &WlSurface) {
        let activation = self.xdg_activation.as_ref().unwrap();
        let token = self.activation_token.clone().unwrap();
        activation.activate(token, target);
    }

    pub fn lock_pointer(&mut self, surface: &WlSurface) -> ZwpLockedPointerV1 {
        let constraints = self.pointer_constraints.as_ref().unwrap();
        let pointer = self.pointer.as_ref().unwrap();
        constraints.lock_pointer(surface, pointer, None, Lifetime::Persistent, &self.qh, ())
    }

    pub fn lock_pointer_oneshot(&mut self, surface: &WlSurface) -> ZwpLockedPointerV1 {
        let constraints = self.pointer_constraints.as_ref().unwrap();
        let pointer = self.pointer.as_ref().unwrap();
        constraints.lock_pointer(surface, pointer, None, Lifetime::Oneshot, &self.qh, ())
    }

    pub fn confine_pointer(&mut self, surface: &WlSurface) -> ZwpConfinedPointerV1 {
        let constraints = self.pointer_constraints.as_ref().unwrap();
        let pointer = self.pointer.as_ref().unwrap();
        constraints.confine_pointer(surface, pointer, None, Lifetime::Persistent, &self.qh, ())
    }

    pub fn lock_pointer_with_region(
        &mut self,
        surface: &WlSurface,
        rects: &[(i32, i32, i32, i32)],
    ) -> ZwpLockedPointerV1 {
        let constraints = self.pointer_constraints.as_ref().unwrap();
        let pointer = self.pointer.as_ref().unwrap();
        let region = self.region_from(rects);
        let lock = constraints.lock_pointer(
            surface,
            pointer,
            Some(&region),
            Lifetime::Persistent,
            &self.qh,
            (),
        );
        region.destroy();
        lock
    }

    pub fn confine_pointer_with_region(
        &mut self,
        surface: &WlSurface,
        rects: &[(i32, i32, i32, i32)],
    ) -> ZwpConfinedPointerV1 {
        let constraints = self.pointer_constraints.as_ref().unwrap();
        let pointer = self.pointer.as_ref().unwrap();
        let region = self.region_from(rects);
        let confine = constraints.confine_pointer(
            surface,
            pointer,
            Some(&region),
            Lifetime::Persistent,
            &self.qh,
            (),
        );
        region.destroy();
        confine
    }

    pub fn set_confine_region(
        &mut self,
        confine: &ZwpConfinedPointerV1,
        rects: &[(i32, i32, i32, i32)],
    ) {
        let region = self.region_from(rects);
        confine.set_region(Some(&region));
        region.destroy();
    }

    pub fn lock_session(&mut self) {
        let manager = self.ext_session_lock_manager.as_ref().unwrap();
        let lock = manager.lock(&self.qh, ());
        self.session_locks.push(Lock {
            qh: self.qh.clone(),
            spbm: self.spbm.clone().unwrap(),
            lock,
            events: Vec::new(),
            surfaces: Vec::new(),
        });
    }

    pub fn create_lock_surface(&mut self, output: &WlOutput) -> &mut LockSurface {
        let compositor = self.compositor.as_ref().unwrap();
        let viewporter = self.viewporter.as_ref().unwrap();
        let lock = self.session_locks.last().unwrap().lock.clone();

        let surface = compositor.create_surface(&self.qh, ());
        let lock_surface = lock.get_lock_surface(&surface, output, &self.qh, ());
        let viewport = viewporter.get_viewport(&surface, &self.qh, ());

        let lock_surface = LockSurface {
            qh: self.qh.clone(),
            spbm: self.spbm.clone().unwrap(),

            surface,
            lock_surface,
            viewport,
            configures_received: Vec::new(),
        };

        let lock = self.session_locks.last_mut().unwrap();
        lock.surfaces.push(lock_surface);
        lock.surfaces.last_mut().unwrap()
    }

    pub fn retake_lock_surface(
        &mut self,
        surface: &WlSurface,
        output: &WlOutput,
    ) -> &mut LockSurface {
        let lock = self.session_locks.last().unwrap().lock.clone();
        let (index, position) = self
            .session_locks
            .iter()
            .enumerate()
            .find_map(|(index, l)| {
                let position = l.surfaces.iter().position(|s| s.surface == *surface)?;
                Some((index, position))
            })
            .unwrap();
        let mut entry = self.session_locks[index].surfaces.remove(position);

        entry.lock_surface.destroy();
        entry.lock_surface = lock.get_lock_surface(surface, output, &self.qh, ());
        entry.configures_received.clear();

        let lock = self.session_locks.last_mut().unwrap();
        lock.surfaces.push(entry);
        lock.surfaces.last_mut().unwrap()
    }

    pub fn lock_surface(&mut self, surface: &WlSurface) -> &mut LockSurface {
        self.session_locks
            .iter_mut()
            .flat_map(|l| l.surfaces.iter_mut())
            .find(|s| s.surface == *surface)
            .unwrap()
    }

    pub fn last_lock_surface(&mut self) -> &mut LockSurface {
        self.session_locks
            .last_mut()
            .unwrap()
            .surfaces
            .last_mut()
            .unwrap()
    }

    pub fn destroy_lock_object(&mut self) {
        self.session_locks.last().unwrap().lock.destroy();
    }

    pub fn unlock_session(&mut self) {
        self.session_locks.last().unwrap().lock.unlock_and_destroy();
    }
}

pub(super) fn shm_file(pixels: &[u8]) -> std::fs::File {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("asciiwm-test-shm-{}-{n}", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .expect("create shm file");
    std::fs::remove_file(&path).expect("unlink shm file");
    file.write_all(pixels).expect("write shm pixels");
    file.flush().expect("flush shm pixels");
    file
}

impl Window {
    pub fn commit(&self) {
        self.surface.commit();
    }

    pub fn destroy(&self) {
        self.xdg_toplevel.destroy();
        self.xdg_surface.destroy();
        self.viewport.destroy();
        self.surface.destroy();
    }

    pub fn ack_last(&self) {
        let serial = self.configures_received.last().unwrap().0;
        self.xdg_surface.ack_configure(serial);
    }

    pub fn ack_last_and_commit(&self) {
        self.ack_last();
        self.commit();
    }

    pub fn attach_new_buffer(&self) {
        let buffer = self.spbm.create_u32_rgba_buffer(0, 0, 0, 0, &self.qh, ());
        self.surface.attach(Some(&buffer), 0, 0);
    }

    pub fn attach_shm_buffer(&mut self, size: (i32, i32), pixels: &[u8]) {
        let (w, h) = size;
        let stride = w * 4;
        assert_eq!(
            pixels.len(),
            (stride * h) as usize,
            "an Argb8888 buffer of {w}x{h} texels is {} bytes",
            stride * h
        );
        let file = shm_file(pixels);
        let pool = self
            .shm
            .create_pool(file.as_fd(), pixels.len() as i32, &self.qh, ());
        let buffer = pool.create_buffer(0, w, h, stride, wl_shm::Format::Argb8888, &self.qh, ());
        self.surface.attach(Some(&buffer), 0, 0);
        self.surface.damage_buffer(0, 0, w, h);
        self.shm_buffer = Some((file, pool, buffer));
    }

    pub fn attach_shm_buffer_changed(
        &mut self,
        size: (i32, i32),
        pixels: &[u8],
        changed: (i32, i32, i32, i32),
    ) {
        let (w, h) = size;
        let file = shm_file(pixels);
        let pool = self
            .shm
            .create_pool(file.as_fd(), pixels.len() as i32, &self.qh, ());
        let buffer = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &self.qh, ());
        self.surface.attach(Some(&buffer), 0, 0);
        self.surface
            .damage_buffer(changed.0, changed.1, changed.2, changed.3);
        self.shm_buffer = Some((file, pool, buffer));
    }

    pub fn attach_null(&self) {
        self.surface.attach(None, 0, 0);
    }

    pub fn set_size(&self, w: u16, h: u16) {
        self.viewport.set_destination(i32::from(w), i32::from(h));
    }

    pub fn set_min_size(&self, w: i32, h: i32) {
        self.xdg_toplevel.set_min_size(w, h);
    }

    pub fn set_max_size(&self, w: i32, h: i32) {
        self.xdg_toplevel.set_max_size(w, h);
    }

    pub fn set_geometry(&self, x: i32, y: i32, w: i32, h: i32) {
        self.xdg_surface.set_window_geometry(x, y, w, h);
    }

    pub fn set_fullscreen(&self, output: Option<&WlOutput>) {
        self.xdg_toplevel.set_fullscreen(output);
    }

    pub fn unset_fullscreen(&self) {
        self.xdg_toplevel.unset_fullscreen();
    }

    pub fn set_maximized(&self) {
        self.xdg_toplevel.set_maximized();
    }

    pub fn unset_maximized(&self) {
        self.xdg_toplevel.unset_maximized();
    }

    pub fn move_(&self, serial: u32) {
        self.xdg_toplevel._move(&self.seat, serial);
    }

    pub fn resize(&self, edges: xdg_toplevel::ResizeEdge, serial: u32) {
        self.xdg_toplevel.resize(&self.seat, serial, edges);
    }

    pub fn set_parent(&self, parent: Option<&XdgToplevel>) {
        self.xdg_toplevel.set_parent(parent);
    }

    pub fn set_title(&self, title: &str) {
        self.xdg_toplevel.set_title(title.to_owned());
    }

    pub fn set_app_id(&self, app_id: &str) {
        self.xdg_toplevel.set_app_id(app_id.to_owned());
    }

    pub fn recent_configures(&mut self) -> impl Iterator<Item = &Configure> {
        let start = self.configures_looked_at;
        self.configures_looked_at = self.configures_received.len();
        self.configures_received[start..].iter().map(|(_, c)| c)
    }

    pub fn format_recent_configures(&mut self) -> String {
        let mut buf = String::new();
        for configure in self.recent_configures() {
            if !buf.is_empty() {
                buf.push('\n');
            }
            write!(buf, "{configure}").unwrap();
        }
        buf
    }
}

impl LayerSurface {
    pub fn commit(&self) {
        self.surface.commit();
    }

    pub fn ack_last(&self) {
        let serial = self.configures_received.last().unwrap().0;
        self.layer_surface.ack_configure(serial);
    }

    pub fn ack_last_and_commit(&self) {
        self.ack_last();
        self.commit();
    }

    pub fn set_configure_props(&self, props: LayerConfigureProps) {
        let LayerConfigureProps {
            size,
            anchor,
            exclusive_zone,
            margin,
            kb_interactivity,
            layer,
            exclusive_edge,
        } = props;

        if let Some(x) = size {
            self.layer_surface.set_size(x.0, x.1);
        }
        if let Some(x) = anchor {
            self.layer_surface.set_anchor(x);
        }
        if let Some(x) = exclusive_zone {
            self.layer_surface.set_exclusive_zone(x);
        }
        if let Some(x) = margin {
            self.layer_surface
                .set_margin(x.top, x.right, x.bottom, x.left);
        }
        if let Some(x) = kb_interactivity {
            self.layer_surface.set_keyboard_interactivity(x);
        }
        if let Some(x) = layer {
            self.layer_surface.set_layer(x);
        }
        if let Some(x) = exclusive_edge {
            self.layer_surface.set_exclusive_edge(x);
        }
    }

    pub fn attach_new_buffer(&self) {
        let buffer = self.spbm.create_u32_rgba_buffer(0, 0, 0, 0, &self.qh, ());
        self.surface.attach(Some(&buffer), 0, 0);
    }

    pub fn attach_shm_buffer(&mut self, size: (i32, i32), pixels: &[u8]) {
        let (w, h) = size;
        let stride = w * 4;
        assert_eq!(
            pixels.len(),
            (stride * h) as usize,
            "an Argb8888 buffer of {w}x{h} texels is {} bytes",
            stride * h
        );
        let file = shm_file(pixels);
        let pool = self
            .shm
            .create_pool(file.as_fd(), pixels.len() as i32, &self.qh, ());
        let buffer = pool.create_buffer(0, w, h, stride, wl_shm::Format::Argb8888, &self.qh, ());
        self.surface.attach(Some(&buffer), 0, 0);
        self.surface.damage_buffer(0, 0, w, h);
        self.shm_buffer = Some((file, pool, buffer));
    }

    pub fn attach_null(&self) {
        self.surface.attach(None, 0, 0);
    }

    pub fn set_size(&self, w: u16, h: u16) {
        self.viewport.set_destination(i32::from(w), i32::from(h));
    }

    pub fn recent_configures(&mut self) -> impl Iterator<Item = &LayerConfigure> {
        let start = self.configures_looked_at;
        self.configures_looked_at = self.configures_received.len();
        self.configures_received[start..].iter().map(|(_, c)| c)
    }

    pub fn format_recent_configures(&mut self) -> String {
        let mut buf = String::new();
        for configure in self.recent_configures() {
            if !buf.is_empty() {
                buf.push('\n');
            }
            write!(buf, "{configure}").unwrap();
        }
        buf
    }
}

impl Popup {
    pub fn commit(&self) {
        self.surface.commit();
    }

    pub fn destroy(&self) {
        self.xdg_popup.destroy();
        self.xdg_surface.destroy();
        self.viewport.destroy();
        self.surface.destroy();
    }

    pub fn grab(&self, serial: u32) {
        self.xdg_popup.grab(&self.seat, serial);
    }

    pub fn ack_last(&self) {
        let serial = self.configures_received.last().unwrap().0;
        self.xdg_surface.ack_configure(serial);
    }

    pub fn ack_last_and_commit(&self) {
        self.ack_last();
        self.commit();
    }

    pub fn attach_new_buffer(&self) {
        let buffer = self.spbm.create_u32_rgba_buffer(0, 0, 0, 0, &self.qh, ());
        self.surface.attach(Some(&buffer), 0, 0);
    }

    pub fn set_size(&self, w: u16, h: u16) {
        self.viewport.set_destination(i32::from(w), i32::from(h));
    }

    pub fn set_geometry(&self, x: i32, y: i32, w: i32, h: i32) {
        self.xdg_surface.set_window_geometry(x, y, w, h);
    }

    pub fn recent_configures(&mut self) -> impl Iterator<Item = &PopupConfigure> {
        let start = self.configures_looked_at;
        self.configures_looked_at = self.configures_received.len();
        self.configures_received[start..].iter().map(|(_, c)| c)
    }

    pub fn format_recent_configures(&mut self) -> String {
        let mut buf = String::new();
        for configure in self.recent_configures() {
            if !buf.is_empty() {
                buf.push('\n');
            }
            write!(buf, "{configure}").unwrap();
        }
        buf
    }
}

impl LockSurface {
    pub fn commit(&self) {
        self.surface.commit();
    }

    pub fn ack_last(&self) {
        let serial = self.configures_received.last().unwrap().0;
        self.lock_surface.ack_configure(serial);
    }

    pub fn ack_last_and_commit(&self) {
        self.ack_last();
        self.commit();
    }

    pub fn attach_new_buffer(&self) {
        let buffer = self.spbm.create_u32_rgba_buffer(0, 0, 0, 0, &self.qh, ());
        self.surface.attach(Some(&buffer), 0, 0);
    }

    pub fn attach_null(&self) {
        self.surface.attach(None, 0, 0);
    }

    pub fn destroy_role(&self) {
        self.lock_surface.destroy();
    }

    pub fn set_size(&self, w: u32, h: u32) {
        self.viewport.set_destination(w as i32, h as i32);
    }
}

impl Dispatch<WlCallback, Arc<SyncData>> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlCallback,
        event: <WlCallback as wayland_client::Proxy>::Event,
        data: &Arc<SyncData>,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_callback::Event::Done { .. } => data.done.store(true, Ordering::Relaxed),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: <WlRegistry as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => {
                if interface == WlCompositor::interface().name {
                    let version = min(version, WlCompositor::interface().version);
                    state.compositor = Some(registry.bind(name, version, qh, ()));
                } else if interface == WlSubcompositor::interface().name {
                    let version = min(version, WlSubcompositor::interface().version);
                    state.subcompositor = Some(registry.bind(name, version, qh, ()));
                } else if interface == XdgWmBase::interface().name {
                    let version = min(version, XdgWmBase::interface().version);
                    state.xdg_wm_base = Some(registry.bind(name, version, qh, ()));
                } else if interface == ZwlrLayerShellV1::interface().name {
                    let version = min(version, ZwlrLayerShellV1::interface().version);
                    state.layer_shell = Some(registry.bind(name, version, qh, ()));
                } else if interface == WpSinglePixelBufferManagerV1::interface().name {
                    let version = min(version, WpSinglePixelBufferManagerV1::interface().version);
                    state.spbm = Some(registry.bind(name, version, qh, ()));
                } else if interface == WlShm::interface().name {
                    let version = min(version, WlShm::interface().version);
                    state.shm = Some(registry.bind(name, version, qh, ()));
                } else if interface == WpViewporter::interface().name {
                    let version = min(version, WpViewporter::interface().version);
                    state.viewporter = Some(registry.bind(name, version, qh, ()));
                } else if interface == WlSeat::interface().name {
                    let version = min(version, WlSeat::interface().version);
                    let seat: WlSeat = registry.bind(name, version, qh, ());
                    state.touch = Some(seat.get_touch(qh, ()));
                    state.pointer = Some(seat.get_pointer(qh, ()));
                    state.keyboard = Some(seat.get_keyboard(qh, ()));
                    state.seat = Some(seat);
                } else if interface == ZwpPointerConstraintsV1::interface().name {
                    let version = min(version, ZwpPointerConstraintsV1::interface().version);
                    state.pointer_constraints = Some(registry.bind(name, version, qh, ()));
                } else if interface == XdgActivationV1::interface().name {
                    let version = min(version, XdgActivationV1::interface().version);
                    state.xdg_activation = Some(registry.bind(name, version, qh, ()));
                } else if interface == XdgWmDialogV1::interface().name {
                    let version = min(version, XdgWmDialogV1::interface().version);
                    state.xdg_wm_dialog = Some(registry.bind(name, version, qh, ()));
                } else if interface == WlOutput::interface().name {
                    let version = min(version, WlOutput::interface().version);
                    let output = registry.bind(name, version, qh, ());
                    state.outputs.insert(output, String::new());
                } else if interface == ZwlrOutputManagerV1::interface().name {
                    let version = min(version, ZwlrOutputManagerV1::interface().version);
                    state.output_management.manager = Some(registry.bind(name, version, qh, ()));
                } else if interface == ExtWorkspaceManagerV1::interface().name {
                    let version = min(version, ExtWorkspaceManagerV1::interface().version);
                    state.ext_workspace.manager = Some(registry.bind(name, version, qh, ()));
                } else if interface == ExtSessionLockManagerV1::interface().name {
                    let version = min(version, ExtSessionLockManagerV1::interface().version);
                    state.ext_session_lock_manager = Some(registry.bind(name, version, qh, ()));
                } else if interface == ExtIdleNotifierV1::interface().name {
                    let version = min(version, ExtIdleNotifierV1::interface().version);
                    state.idle_notifier = Some(registry.bind(name, version, qh, ()));
                } else if interface == ZwpVirtualKeyboardManagerV1::interface().name {
                    let version = min(version, ZwpVirtualKeyboardManagerV1::interface().version);
                    state.virtual_keyboard_manager = Some(registry.bind(name, version, qh, ()));
                } else if interface == WlDataDeviceManager::interface().name {
                    let version = min(version, WlDataDeviceManager::interface().version);
                    state.data_device_manager = Some(registry.bind(name, version, qh, ()));
                } else if interface == ZwpTabletManagerV2::interface().name {
                    let version = min(version, ZwpTabletManagerV2::interface().version);
                    state.tablet_manager = Some(registry.bind(name, version, qh, ()));
                } else if interface == OrgKdeKwinServerDecorationManager::interface().name {
                    let version = min(
                        version,
                        OrgKdeKwinServerDecorationManager::interface().version,
                    );
                    state.kde_decoration_manager = Some(registry.bind(name, version, qh, ()));
                } else if interface == WpFractionalScaleManagerV1::interface().name {
                    let version = min(version, WpFractionalScaleManagerV1::interface().version);
                    state.fractional_scale_manager = Some(registry.bind(name, version, qh, ()));
                } else if interface == ExtBackgroundEffectManagerV1::interface().name {
                    let version = min(version, ExtBackgroundEffectManagerV1::interface().version);
                    state.background_effect_manager = Some(registry.bind(name, version, qh, ()));
                }

                let global = Global {
                    name,
                    interface,
                    version,
                };
                state.globals.push(global);
            }
            wl_registry::Event::GlobalRemove { .. } => (),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        output: &WlOutput,
        event: <WlOutput as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_output::Event::Geometry { .. } => (),
            wl_output::Event::Mode { .. } => (),
            wl_output::Event::Done => (),
            wl_output::Event::Scale { .. } => (),
            wl_output::Event::Name { name } => {
                *state.outputs.get_mut(output).unwrap() = name;
            }
            wl_output::Event::Description { .. } => (),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _manager: &ZwlrOutputManagerV1,
        event: <ZwlrOutputManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_output_manager_v1::Event::Head { head } => {
                state
                    .output_management
                    .heads
                    .insert(head, HeadRecord::default());
            }
            zwlr_output_manager_v1::Event::Done { serial } => {
                state.output_management.serial = Some(serial);
            }
            zwlr_output_manager_v1::Event::Finished => state.output_management.finished = true,
            _ => unreachable!(),
        }
    }

    wayland_client::event_created_child!(State, ZwlrOutputManagerV1, [
        zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for State {
    fn event(
        state: &mut Self,
        head: &ZwlrOutputHeadV1,
        event: <ZwlrOutputHeadV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_output_head_v1::Event::Name { name } => {
                if let Some(record) = state.output_management.heads.get_mut(head) {
                    record.name = name;
                }
            }
            zwlr_output_head_v1::Event::Enabled { enabled } => {
                if let Some(record) = state.output_management.heads.get_mut(head) {
                    record.enabled = Some(enabled != 0);
                }
            }
            zwlr_output_head_v1::Event::Finished => {
                state.output_management.heads.remove(head);
            }
            _ => (),
        }
    }

    wayland_client::event_created_child!(State, ZwlrOutputHeadV1, [
        zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputModeV1, ()> for State {
    fn event(
        _state: &mut Self,
        _mode: &ZwlrOutputModeV1,
        _event: <ZwlrOutputModeV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrOutputConfigurationV1, ()> for State {
    fn event(
        state: &mut Self,
        _conf: &ZwlrOutputConfigurationV1,
        event: <ZwlrOutputConfigurationV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        let outcome = match event {
            zwlr_output_configuration_v1::Event::Succeeded => ConfOutcome::Succeeded,
            zwlr_output_configuration_v1::Event::Failed => ConfOutcome::Failed,
            zwlr_output_configuration_v1::Event::Cancelled => ConfOutcome::Cancelled,
            _ => unreachable!(),
        };
        state.output_management.outcomes.push(outcome);
    }
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, ()> for State {
    fn event(
        _state: &mut Self,
        _conf_head: &ZwlrOutputConfigurationHeadV1,
        _event: <ZwlrOutputConfigurationHeadV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _manager: &ExtWorkspaceManagerV1,
        event: <ExtWorkspaceManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            ext_workspace_manager_v1::Event::WorkspaceGroup { workspace_group } => {
                state.ext_workspace.group = Some(workspace_group);
            }
            ext_workspace_manager_v1::Event::Workspace { workspace } => {
                state.ext_workspace.workspaces.push(WorkspaceRecord {
                    handle: workspace,
                    id: None,
                    name: None,
                    capabilities: None,
                    state: None,
                    removed: false,
                });
            }
            ext_workspace_manager_v1::Event::Done => state.ext_workspace.done_count += 1,
            ext_workspace_manager_v1::Event::Finished => state.ext_workspace.finished = true,
            _ => unreachable!(),
        }
    }

    wayland_client::event_created_child!(State, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ()),
    ]);
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        _group: &ExtWorkspaceGroupHandleV1,
        event: <ExtWorkspaceGroupHandleV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            ext_workspace_group_handle_v1::Event::Capabilities { capabilities } => {
                state.ext_workspace.group_capabilities = Some(capabilities.into());
            }
            ext_workspace_group_handle_v1::Event::OutputEnter { output } => {
                state.ext_workspace.output_enters.push(output);
            }
            ext_workspace_group_handle_v1::Event::OutputLeave { output } => {
                state.ext_workspace.output_leaves.push(output);
            }
            ext_workspace_group_handle_v1::Event::WorkspaceEnter { workspace } => {
                state.ext_workspace.workspace_enters.push(workspace);
            }
            ext_workspace_group_handle_v1::Event::WorkspaceLeave { workspace } => {
                state.ext_workspace.workspace_leaves.push(workspace);
            }
            ext_workspace_group_handle_v1::Event::Removed => {
                state.ext_workspace.group = None;
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ExtWorkspaceHandleV1,
        event: <ExtWorkspaceHandleV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        let Some(record) = state
            .ext_workspace
            .workspaces
            .iter_mut()
            .find(|w| &w.handle == handle)
        else {
            return;
        };
        match event {
            ext_workspace_handle_v1::Event::Id { id } => record.id = Some(id),
            ext_workspace_handle_v1::Event::Name { name } => record.name = Some(name),
            ext_workspace_handle_v1::Event::Capabilities { capabilities } => {
                record.capabilities = Some(capabilities.into());
            }
            ext_workspace_handle_v1::Event::State { state } => {
                record.state = Some(state.into());
            }
            ext_workspace_handle_v1::Event::Coordinates { .. } => (),
            ext_workspace_handle_v1::Event::Removed => record.removed = true,
            _ => unreachable!(),
        }
    }
}

impl Dispatch<WlCompositor, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlCompositor,
        _event: <WlCompositor as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WlSubcompositor, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlSubcompositor,
        _event: <WlSubcompositor as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WlSubsurface, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlSubsurface,
        _event: <WlSubsurface as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WlRegion, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlRegion,
        _event: <WlRegion as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<XdgWmBase, ()> for State {
    fn event(
        _state: &mut Self,
        xdg_wm_base: &XdgWmBase,
        event: <XdgWmBase as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            xdg_wm_base::Event::Ping { serial } => {
                xdg_wm_base.pong(serial);
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ZwlrLayerShellV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ZwlrLayerShellV1,
        _event: <ZwlrLayerShellV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WlSurface, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &WlSurface,
        event: <WlSurface as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_surface::Event::Enter { output } => {
                state
                    .surface_output_events
                    .push((proxy.clone(), output, true));
            }
            wl_surface::Event::Leave { output } => {
                state
                    .surface_output_events
                    .push((proxy.clone(), output, false));
            }
            wl_surface::Event::PreferredBufferScale { .. } => (),
            wl_surface::Event::PreferredBufferTransform { .. } => (),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        xdg_surface: &XdgSurface,
        event: <XdgSurface as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            xdg_surface::Event::Configure { serial } => {
                if let Some(window) = state
                    .windows
                    .iter_mut()
                    .find(|w| w.xdg_surface == *xdg_surface)
                {
                    let configure = window.pending_configure.clone();
                    window.configures_received.push((serial, configure));
                } else if let Some(popup) = state
                    .popups
                    .iter_mut()
                    .find(|p| p.xdg_surface == *xdg_surface)
                {
                    let configure = popup.pending_configure;
                    popup.configures_received.push((serial, configure));
                } else {
                    unreachable!();
                }
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<XdgToplevel, ()> for State {
    fn event(
        state: &mut Self,
        xdg_toplevel: &XdgToplevel,
        event: <XdgToplevel as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        let window = state
            .windows
            .iter_mut()
            .find(|w| w.xdg_toplevel == *xdg_toplevel)
            .unwrap();

        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                let configure = &mut window.pending_configure;
                configure.size = (width, height);
                configure.states = states
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .copied()
                    .map(u32::from_ne_bytes)
                    .flat_map(xdg_toplevel::State::try_from)
                    .collect();
            }
            xdg_toplevel::Event::Close => {
                window.close_requested = true;
            }
            xdg_toplevel::Event::ConfigureBounds { width, height } => {
                window.pending_configure.bounds = Some((width, height));
            }
            xdg_toplevel::Event::WmCapabilities { .. } => (),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        layer_surface: &ZwlrLayerSurfaceV1,
        event: <ZwlrLayerSurfaceV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        let layer_surface = state
            .layers
            .iter_mut()
            .find(|w| w.layer_surface == *layer_surface)
            .unwrap();

        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                let configure = LayerConfigure {
                    size: (width, height),
                };
                layer_surface.configures_received.push((serial, configure));
            }
            zwlr_layer_surface_v1::Event::Closed => layer_surface.close_requested = true,
            _ => unreachable!(),
        }
    }
}

impl Dispatch<WlBuffer, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlBuffer,
        event: <WlBuffer as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_buffer::Event::Release => (),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<WlShm, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlShm,
        _event: <WlShm as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlShmPool, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlShmPool,
        _event: <WlShmPool as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WpSinglePixelBufferManagerV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WpSinglePixelBufferManagerV1,
        _event: <WpSinglePixelBufferManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ExtBackgroundEffectManagerV1,
        _event: <ExtBackgroundEffectManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtBackgroundEffectSurfaceV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ExtBackgroundEffectSurfaceV1,
        _event: <ExtBackgroundEffectSurfaceV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WpViewporter, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WpViewporter,
        _event: <WpViewporter as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WpViewport, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WpViewport,
        _event: <WpViewport as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlSeat,
        event: <WlSeat as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_seat::Event::Capabilities { .. } => (),
            wl_seat::Event::Name { .. } => (),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<WlTouch, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &WlTouch,
        event: <WlTouch as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        let (recorded, id) = match event {
            wl_touch::Event::Down { id, .. } => (TouchEvent::Down, Some(id)),
            wl_touch::Event::Up { id, .. } => (TouchEvent::Up, Some(id)),
            wl_touch::Event::Motion { id, .. } => (TouchEvent::Motion, Some(id)),
            wl_touch::Event::Frame => (TouchEvent::Frame, None),
            wl_touch::Event::Cancel => (TouchEvent::Cancel, None),
            _ => unreachable!(),
        };
        if let wl_touch::Event::Down { serial, id, .. } = event {
            state.touch_down_serials.push((id, serial));
        }
        if let wl_touch::Event::Down { id, x, y, .. } | wl_touch::Event::Motion { id, x, y, .. } =
            event
        {
            state.touch_positions.push((recorded, id, (x, y)));
        }
        state.touch_events.push(recorded);
        if let Some(id) = id {
            state.touch_ids.push((recorded, id));
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &WlPointer,
        event: <WlPointer as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Enter { serial, .. } = &event {
            state.pointer_enter_serial = Some(*serial);
        }
        match event {
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            }
            | wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            } => state.pointer_positions.push((surface_x, surface_y)),
            wl_pointer::Event::Button {
                serial,
                button,
                state: s,
                ..
            } => {
                state.pointer_button_serial = Some(serial);
                state.pointer_buttons.push((button, u32::from(s)));
            }
            wl_pointer::Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => state.pointer_axes.push(value),
            wl_pointer::Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::HorizontalScroll),
                value,
                ..
            } => state.pointer_axes_h.push(value),
            wl_pointer::Event::Frame => state.pointer_frames += 1,
            _ => (),
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &WlKeyboard,
        event: <WlKeyboard as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { fd, size, .. } => {
                let file = std::fs::File::from(fd);
                let mut buf = vec![0u8; size as usize];
                file.read_exact_at(&mut buf, 0).expect("read keymap fd");
                let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                let text = String::from_utf8(buf[..len].to_vec()).expect("keymap must be UTF-8");
                state.keyboard_events.push(KeyboardEvent::Keymap(text));
            }
            wl_keyboard::Event::Key { key, state: s, .. } => {
                state.keyboard_events.push(KeyboardEvent::Key {
                    key,
                    state: u32::from(s),
                });
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_locked,
                ..
            } => {
                state.keyboard_events.push(KeyboardEvent::Modifiers {
                    mods_depressed,
                    mods_locked,
                });
            }
            wl_keyboard::Event::Enter { serial, .. } => state.keyboard_enter_serial = Some(serial),
            _ => (),
        }
    }
}

impl Dispatch<ZwpPointerConstraintsV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpPointerConstraintsV1,
        _event: <ZwpPointerConstraintsV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<ZwpLockedPointerV1, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &ZwpLockedPointerV1,
        event: <ZwpLockedPointerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            zwp_locked_pointer_v1::Event::Locked => {
                state.constraint_events.push(ConstraintEvent::Locked)
            }
            zwp_locked_pointer_v1::Event::Unlocked => {
                state.constraint_events.push(ConstraintEvent::Unlocked)
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ZwpConfinedPointerV1, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &ZwpConfinedPointerV1,
        event: <ZwpConfinedPointerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            zwp_confined_pointer_v1::Event::Confined => {
                state.constraint_events.push(ConstraintEvent::Confined)
            }
            zwp_confined_pointer_v1::Event::Unconfined => {
                state.constraint_events.push(ConstraintEvent::Unconfined)
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<XdgPositioner, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &XdgPositioner,
        _event: <XdgPositioner as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<XdgPopup, ()> for State {
    fn event(
        state: &mut Self,
        xdg_popup: &XdgPopup,
        event: <XdgPopup as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        let popup = state
            .popups
            .iter_mut()
            .find(|p| p.xdg_popup == *xdg_popup)
            .unwrap();

        match event {
            xdg_popup::Event::Configure {
                x,
                y,
                width,
                height,
            } => {
                popup.pending_configure.pos = (x, y);
                popup.pending_configure.size = (width, height);
            }
            xdg_popup::Event::PopupDone => popup.popup_done = true,
            xdg_popup::Event::Repositioned { .. } => (),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ExtIdleNotifierV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ExtIdleNotifierV1,
        _event: <ExtIdleNotifierV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &ExtIdleNotificationV1,
        event: <ExtIdleNotificationV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => state.idle_events.push(IdleEvent::Idled),
            ext_idle_notification_v1::Event::Resumed => state.idle_events.push(IdleEvent::Resumed),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ExtSessionLockManagerV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ExtSessionLockManagerV1,
        _event: <ExtSessionLockManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<ExtSessionLockV1, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ExtSessionLockV1,
        event: <ExtSessionLockV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        let lock = state
            .session_locks
            .iter_mut()
            .find(|l| l.lock == *proxy)
            .unwrap();

        match event {
            ext_session_lock_v1::Event::Locked => lock.events.push(LockEvent::Locked),
            ext_session_lock_v1::Event::Finished => lock.events.push(LockEvent::Finished),
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        lock_surface: &ExtSessionLockSurfaceV1,
        event: <ExtSessionLockSurfaceV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        let lock_surface = state
            .session_locks
            .iter_mut()
            .flat_map(|l| l.surfaces.iter_mut())
            .find(|s| s.lock_surface == *lock_surface)
            .unwrap();

        match event {
            ext_session_lock_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                lock_surface
                    .configures_received
                    .push((serial, (width, height)));
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<XdgActivationV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &XdgActivationV1,
        _event: <XdgActivationV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<XdgWmDialogV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &XdgWmDialogV1,
        _event: <XdgWmDialogV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<XdgDialogV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &XdgDialogV1,
        _event: <XdgDialogV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<XdgActivationTokenV1, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &XdgActivationTokenV1,
        event: <XdgActivationTokenV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            xdg_activation_token_v1::Event::Done { token } => {
                state.activation_token = Some(token);
                proxy.destroy();
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ZwpVirtualKeyboardManagerV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpVirtualKeyboardManagerV1,
        _event: <ZwpVirtualKeyboardManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<ZwpVirtualKeyboardV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpVirtualKeyboardV1,
        _event: <ZwpVirtualKeyboardV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WpFractionalScaleManagerV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WpFractionalScaleManagerV1,
        _event: <WpFractionalScaleManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpFractionalScaleV1, WlSurface> for State {
    fn event(
        state: &mut Self,
        _proxy: &WpFractionalScaleV1,
        event: <WpFractionalScaleV1 as wayland_client::Proxy>::Event,
        surface: &WlSurface,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wp_fractional_scale_v1::Event::PreferredScale { scale } => {
                state.preferred_scales.push((surface.clone(), scale));
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<OrgKdeKwinServerDecorationManager, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &OrgKdeKwinServerDecorationManager,
        event: <OrgKdeKwinServerDecorationManager as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            org_kde_kwin_server_decoration_manager::Event::DefaultMode { mode } => {
                state.kde_default_modes.push(mode.into_result().unwrap());
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<OrgKdeKwinServerDecoration, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &OrgKdeKwinServerDecoration,
        event: <OrgKdeKwinServerDecoration as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            org_kde_kwin_server_decoration::Event::Mode { mode } => {
                state.kde_decoration_modes.push(mode.into_result().unwrap());
            }
            _ => unreachable!(),
        }
    }
}

impl Dispatch<ZwpTabletManagerV2, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpTabletManagerV2,
        _event: <ZwpTabletManagerV2 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<ZwpTabletSeatV2, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &ZwpTabletSeatV2,
        event: <ZwpTabletSeatV2 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            zwp_tablet_seat_v2::Event::TabletAdded { .. } => {
                state.tablet_events.push(TabletEvent::Added);
            }
            zwp_tablet_seat_v2::Event::ToolAdded { .. } => (),
            zwp_tablet_seat_v2::Event::PadAdded { .. } => (),
            _ => unreachable!(),
        }
    }

    wayland_client::event_created_child!(State, ZwpTabletSeatV2, [
        zwp_tablet_seat_v2::EVT_TABLET_ADDED_OPCODE => (ZwpTabletV2, ()),
        zwp_tablet_seat_v2::EVT_TOOL_ADDED_OPCODE => (ZwpTabletToolV2, ()),
        zwp_tablet_seat_v2::EVT_PAD_ADDED_OPCODE => (ZwpTabletPadV2, ()),
    ]);
}

impl Dispatch<ZwpTabletV2, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &ZwpTabletV2,
        event: <ZwpTabletV2 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        if let zwp_tablet_v2::Event::Removed = event {
            state.tablet_events.push(TabletEvent::Removed);
        }
    }
}

impl Dispatch<ZwpTabletToolV2, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &ZwpTabletToolV2,
        event: <ZwpTabletToolV2 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        let recorded = match event {
            zwp_tablet_tool_v2::Event::Type { tool_type } => {
                TabletToolEvent::Type(u32::from(tool_type))
            }
            zwp_tablet_tool_v2::Event::HardwareSerial { .. }
            | zwp_tablet_tool_v2::Event::HardwareIdWacom { .. } => return,
            zwp_tablet_tool_v2::Event::Capability { capability } => {
                TabletToolEvent::Capability(u32::from(capability))
            }
            zwp_tablet_tool_v2::Event::Done => TabletToolEvent::Done,
            zwp_tablet_tool_v2::Event::Removed => TabletToolEvent::Removed,
            zwp_tablet_tool_v2::Event::ProximityIn { surface, .. } => {
                TabletToolEvent::ProximityIn { surface }
            }
            zwp_tablet_tool_v2::Event::ProximityOut => TabletToolEvent::ProximityOut,
            zwp_tablet_tool_v2::Event::Down { serial } => {
                state.tablet_down_serial = Some(serial);
                TabletToolEvent::Down
            }
            zwp_tablet_tool_v2::Event::Up => TabletToolEvent::Up,
            zwp_tablet_tool_v2::Event::Motion { x, y } => TabletToolEvent::Motion { x, y },
            zwp_tablet_tool_v2::Event::Pressure { pressure } => TabletToolEvent::Pressure(pressure),
            zwp_tablet_tool_v2::Event::Distance { distance } => TabletToolEvent::Distance(distance),
            zwp_tablet_tool_v2::Event::Tilt { tilt_x, tilt_y } => TabletToolEvent::Tilt {
                x: tilt_x,
                y: tilt_y,
            },
            zwp_tablet_tool_v2::Event::Rotation { degrees } => TabletToolEvent::Rotation(degrees),
            zwp_tablet_tool_v2::Event::Slider { position } => TabletToolEvent::Slider(position),
            zwp_tablet_tool_v2::Event::Wheel { degrees, clicks } => {
                TabletToolEvent::Wheel { degrees, clicks }
            }
            zwp_tablet_tool_v2::Event::Button {
                button, state: s, ..
            } => TabletToolEvent::Button {
                button,
                state: u32::from(s),
            },
            zwp_tablet_tool_v2::Event::Frame { .. } => TabletToolEvent::Frame,
            _ => unreachable!(),
        };
        state.tablet_tool_events.push(recorded);
    }
}

impl Dispatch<ZwpTabletPadV2, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpTabletPadV2,
        _event: <ZwpTabletPadV2 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlDataDeviceManager, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlDataDeviceManager,
        _event: <WlDataDeviceManager as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlDataSource, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &WlDataSource,
        event: <WlDataSource as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Cancelled => {
                state.data_source_events.push(DataSourceEvent::Cancelled);
            }
            wl_data_source::Event::DndDropPerformed => {
                state
                    .data_source_events
                    .push(DataSourceEvent::DropPerformed);
            }
            _ => (),
        }
    }
}

impl Dispatch<WlDataOffer, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlDataOffer,
        _event: <WlDataOffer as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &WlDataDevice,
        event: <WlDataDevice as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id,
            } => {
                if let Some(offer) = id {
                    offer.accept(serial, Some("text/plain".to_owned()));
                    offer.set_actions(DndAction::Copy, DndAction::Copy);
                }
                state
                    .data_device_events
                    .push(DataDeviceEvent::Enter { surface });
                state.data_device_positions.push((x, y));
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                state.data_device_positions.push((x, y));
            }
            wl_data_device::Event::Leave => state.data_device_events.push(DataDeviceEvent::Leave),
            wl_data_device::Event::Drop => state.data_device_events.push(DataDeviceEvent::Drop),
            _ => (),
        }
    }

    wayland_client::event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerLogEvent {
    Enter {
        x: f64,
        y: f64,
    },
    Leave,
    Motion {
        x: f64,
        y: f64,
    },
    RelativeMotion {
        dx: f64,
        dy: f64,
        dx_unaccel: f64,
        dy_unaccel: f64,
    },
    Button {
        button: u32,
        state: u32,
    },
    Axis,
}

#[derive(Clone, Default)]
pub struct PointerLog(Arc<Mutex<PointerLogFrames>>);

#[derive(Default)]
struct PointerLogFrames {
    closed: Vec<Vec<PointerLogEvent>>,
    open: Vec<PointerLogEvent>,
}

impl PointerLog {
    pub fn frames(&self) -> Vec<Vec<PointerLogEvent>> {
        let log = self.0.lock().unwrap();
        let mut frames = log.closed.clone();
        if !log.open.is_empty() {
            frames.push(log.open.clone());
        }
        frames
    }

    pub fn unframed(&self) -> Vec<PointerLogEvent> {
        self.0.lock().unwrap().open.clone()
    }

    pub fn clear(&self) {
        *self.0.lock().unwrap() = PointerLogFrames::default();
    }

    fn push(&self, event: PointerLogEvent) {
        self.0.lock().unwrap().open.push(event);
    }

    fn close_frame(&self) {
        let mut log = self.0.lock().unwrap();
        let frame = std::mem::take(&mut log.open);
        log.closed.push(frame);
    }
}

pub struct LateBindRegistry;

impl Client {
    pub fn relative_pointer_log(&mut self) -> PointerLog {
        let interface = ZwpRelativePointerManagerV1::interface();
        let global = self
            .state
            .globals
            .iter()
            .find(|g| g.interface == interface.name)
            .expect("the compositor advertises the relative pointer manager");
        let registry = self.display.get_registry(&self.qh, LateBindRegistry);
        let manager: ZwpRelativePointerManagerV1 = registry.bind(
            global.name,
            min(global.version, interface.version),
            &self.qh,
            (),
        );
        let log = PointerLog::default();
        let seat = self.state.seat.as_ref().unwrap();
        let pointer = seat.get_pointer(&self.qh, log.clone());
        manager.get_relative_pointer(&pointer, &self.qh, log.clone());
        self.connection.flush().unwrap();
        log
    }
}

impl Dispatch<WlRegistry, LateBindRegistry> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlRegistry,
        _event: <WlRegistry as wayland_client::Proxy>::Event,
        _data: &LateBindRegistry,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpRelativePointerManagerV1, ()> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpRelativePointerManagerV1,
        _event: <ZwpRelativePointerManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        unreachable!()
    }
}

impl Dispatch<WlPointer, PointerLog> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlPointer,
        event: <WlPointer as wayland_client::Proxy>::Event,
        log: &PointerLog,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            } => log.push(PointerLogEvent::Enter {
                x: surface_x,
                y: surface_y,
            }),
            wl_pointer::Event::Leave { .. } => log.push(PointerLogEvent::Leave),
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => log.push(PointerLogEvent::Motion {
                x: surface_x,
                y: surface_y,
            }),
            wl_pointer::Event::Button {
                button, state: s, ..
            } => log.push(PointerLogEvent::Button {
                button,
                state: u32::from(s),
            }),
            wl_pointer::Event::Axis { .. }
            | wl_pointer::Event::AxisDiscrete { .. }
            | wl_pointer::Event::AxisValue120 { .. } => log.push(PointerLogEvent::Axis),
            wl_pointer::Event::Frame => log.close_frame(),
            _ => (),
        }
    }
}

impl Dispatch<ZwpRelativePointerV1, PointerLog> for State {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpRelativePointerV1,
        event: <ZwpRelativePointerV1 as wayland_client::Proxy>::Event,
        log: &PointerLog,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            zwp_relative_pointer_v1::Event::RelativeMotion {
                dx,
                dy,
                dx_unaccel,
                dy_unaccel,
                ..
            } => log.push(PointerLogEvent::RelativeMotion {
                dx,
                dy,
                dx_unaccel,
                dy_unaccel,
            }),
            _ => unreachable!(),
        }
    }
}
