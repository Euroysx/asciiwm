mod activation;
mod adoption;
mod canvas_box;
mod cluster_snapshot;
mod cursor;
mod edge_pan;
mod errors;
mod fence;
pub mod fill;
pub mod fit;
mod focus;
mod front_windows;
mod fullscreen;
mod init;
mod interactive_move;
mod keyboard_focus;
mod keyboard_snap;
mod layers;
mod map_pending;
mod membership;
mod navigation;
mod output;
pub mod persistence;
mod pinned;
pub(crate) use pinned::clamp_pin_frame;
mod placement;
mod recenter;
pub(crate) use recenter::Settle;
mod redraw;
mod relaunch;
mod reload;
mod render_cache;
mod resize;
pub(crate) mod session_lock;
mod session_store;
mod sharp_zoom;
mod stage_window;
mod suspend_conversion;
mod suspended;
mod title_glow;
mod viewport;
pub(crate) mod viewport_animation;
pub(crate) mod window_animation;
mod window_animation_driver;
mod window_frame;
mod window_lifecycle;
mod young_windows;
pub use adoption::{AdoptOrigin, DeferredAdopt, RevealCause};
pub use cluster_snapshot::{ClusterMember, ClusterResizeSnapshot};
pub use cursor::CursorState;
use edge_pan::EdgePanDelay;
pub(crate) use edge_pan::{cursor_edge_pan_velocity, edge_pan_velocity, layer_map_output_size};
pub use errors::ErrorSource;
pub use focus::{FocusIntent, FocusTarget, PointerMute};
pub use layers::CanvasLayer;
pub(crate) use layers::{
    layer_awaits_initial_commit, layer_counts_for_exclusive_focus, layer_is_mapped,
    layer_just_mapped, layer_owes_initial_configure, reset_layer_map_record,
};
pub use map_pending::MapPending;
pub(crate) use membership::{end_popup_membership, send_layer_output_leaves};
pub(crate) use navigation::{CLICK_NAVIGATE_SLOP, MinimalPan};
pub use navigation::{NavZoom, RevealPan};
pub use persistence::{StateFileBaseline, read_all_per_output_state, state_file_dir_for};
pub use relaunch::{PendingRelaunch, RelaunchMarker};
pub use render_cache::{BorderCacheEntry, RenderCache, ShadowCacheEntry};
pub(crate) use resize::{owes_a_configured_size, resize_constraints};
pub(crate) use session_store::{
    CAMERA_LIMIT, POSITION_LIMIT, valid_canvas_point, within_window_range,
};
pub use session_store::{CameraSeed, SessionStore};
pub use stage_window::{RelaunchCommand, StageWindow, SuspendedId, SuspendedWindow};
pub use suspend_conversion::{SuspendMark, UnmapSnapshot};
pub(crate) use window_frame::{
    answered_configured_size, configured_window_size, frame_loc_for_center, visual_frame_center,
};

#[cfg(test)]
pub(crate) use relaunch::{FALLBACK_WINDOW, RELAUNCH_TTL};
#[cfg(test)]
pub(crate) use session_store::{
    CAMERA_WRITE_DEBOUNCE, MAX_BOOKMARK_NAME, MAX_BOOKMARKS, WRITE_DEBOUNCE,
};
#[cfg(test)]
pub(crate) use suspend_conversion::MARK_TTL;
#[cfg(test)]
pub(crate) use young_windows::YOUNG_GRACE;

use smithay::{
    desktop::{PopupGrab, PopupManager, Space, Window},
    input::{Seat, SeatState},
    output::Output,
    reexports::{
        calloop::{LoopHandle, LoopSignal},
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            DisplayHandle,
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
        },
    },
    utils::{Logical, Point, Serial, Size},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        cursor_shape::CursorShapeManagerState,
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::xdg::XdgShellState,
        shm::ShmState,
    },
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use asciiwm::protocols::virtual_keyboard::VirtualKeyboardManagerState;
use smithay::backend::input::InputTime;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::GlesTexture;
use smithay::reexports::wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1;
use smithay::utils::Physical;
use smithay::wayland::background_effect::BackgroundEffectState;
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufState};
use smithay::wayland::fractional_scale::FractionalScaleManagerState;
use smithay::wayland::idle_inhibit::IdleInhibitManagerState;
use smithay::wayland::idle_notify::IdleNotifierState;
use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState;
use smithay::wayland::pointer_constraints::PointerConstraintsState;
use smithay::wayland::presentation::PresentationState;
use smithay::wayland::relative_pointer::RelativePointerManagerState;
use smithay::wayland::security_context::SecurityContextState;
use smithay::wayland::selection::ext_data_control::DataControlState as ExtDataControlState;
use smithay::wayland::selection::primary_selection::PrimarySelectionState;
use smithay::wayland::selection::wlr_data_control::DataControlState;
use smithay::wayland::session_lock::{LockSurface, SessionLockManagerState, SessionLocker};
use smithay::wayland::shell::kde::decoration::KdeDecorationState;
use smithay::wayland::shell::wlr_layer::WlrLayerShellState;
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::viewporter::ViewporterState;
use smithay::wayland::xdg_activation::XdgActivationState;
use smithay::wayland::xdg_foreign::XdgForeignState;

use smithay::backend::session::libseat::LibSeatSession;

use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::drm::control::crtc;

pub type CrtcKey = (smithay::backend::drm::DrmNode, crtc::Handle);

use crate::backend::Backend;
use crate::input::gestures::GestureState;
use crate::input::keyboard::TapTracker;
use crate::input::{PointerDevices, PointerMotionKind, RelativeMotionCarry};
use asciiwm::canvas::{CanvasLoc, CanvasRect, MomentumState, ViewVelocity, ZoomDetent};
use asciiwm::config::{Action, Config, Direction, HotCorner, MouseAction};
use asciiwm::sharp_zoom::ZoomRest;

pub(crate) const AUTO_PLACE_CLUSTER_THRESHOLD: f64 = 0.33;

pub struct CaptureOutputState {
    pub damage_tracker: OutputDamageTracker,
    pub offscreen_texture: Option<(GlesTexture, Size<i32, Physical>)>,
    pub age: usize,
    pub last_paint_cursors: bool,
    pub last_used: std::time::Duration,
    pub last_submit: Option<std::time::Duration>,
}

pub struct PendingMiddleClick {
    pub press_time: InputTime,
    pub release_time: Option<InputTime>,
    pub pick: Option<PickTarget>,
    pub timer_token: RegistrationToken,
}

pub struct PendingClickNavigate {
    pub window: Window,
    pub press_screen_pos: Point<f64, Logical>,
    pub button: u32,
    pub output: Output,
    pub defer: bool,
}

#[derive(Clone, PartialEq)]
pub enum PickTarget {
    Client(Window),
    Suspended(SuspendedId),
}

pub struct PendingPick {
    pub target: PickTarget,
    pub press_screen_pos: Point<f64, Logical>,
    pub button: u32,
    pub output: Output,
    pub edge: Option<xdg_toplevel::ResizeEdge>,
}

pub enum BindingDrag {
    Move {
        window: Window,
        cluster: bool,
    },
    Resize {
        window: Window,
        cluster: bool,
        edge: Option<xdg_toplevel::ResizeEdge>,
    },
    PinnedMove(Window),
    Pan {
        from_empty_canvas: bool,
    },
    Navigate(fn(Direction) -> Action),
    AdaptivePan {
        from_empty_canvas: bool,
        action: asciiwm::config::AdaptivePanAction,
    },
    Unresolved {
        action: MouseAction,
        window: Window,
    },
}

impl BindingDrag {
    pub fn window(&self) -> Option<&Window> {
        match self {
            Self::Move { window, .. }
            | Self::Resize { window, .. }
            | Self::PinnedMove(window)
            | Self::Unresolved { window, .. } => Some(window),
            Self::Pan { .. } | Self::Navigate(_) | Self::AdaptivePan { .. } => None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct PressOrigin {
    pub gesture_device: bool,
    pub forward_serial: Option<Serial>,
}

pub struct HeldBackPress {
    pub button: u32,
    pub screen_pos: Point<f64, Logical>,
    pub output: Output,
    pub drag: BindingDrag,
    pub origin: PressOrigin,
}

pub enum SessionLock {
    Unlocked,
    Pending {
        locker: SessionLocker,
        ready_outputs: HashSet<Output>,
        keep_lock_frames: bool,
        deadline_token: Option<RegistrationToken>,
    },
    Locked {
        lock: ExtSessionLockV1,
        pending_confirmation: Option<SessionLocker>,
        awaiting_present: HashSet<Output>,
    },
}

impl SessionLock {
    pub fn is_locked(&self) -> bool {
        !matches!(self, SessionLock::Unlocked)
    }

    pub fn renders_lock_frame(&self) -> bool {
        matches!(
            self,
            SessionLock::Locked { .. }
                | SessionLock::Pending {
                    keep_lock_frames: true,
                    ..
                }
        )
    }

    pub fn confirmation_pending(&self) -> bool {
        matches!(
            self,
            SessionLock::Locked {
                pending_confirmation: Some(_),
                ..
            }
        )
    }

    pub fn incumbent(&self) -> Option<&ExtSessionLockV1> {
        match self {
            SessionLock::Unlocked => None,
            SessionLock::Pending { locker, .. } => Some(locker.ext_session_lock()),
            SessionLock::Locked { lock, .. } => Some(lock),
        }
    }
}

#[inline]
pub(crate) fn log_err(context: &str, result: Result<impl Sized, impl std::fmt::Display>) {
    if let Err(e) = result {
        tracing::error!("{context}: {e}");
    }
}

static ORIGINAL_NOFILE_CUR: AtomicU64 = AtomicU64::new(0);
static ORIGINAL_NOFILE_MAX: AtomicU64 = AtomicU64::new(0);

pub fn raise_nofile_limit() {
    let mut rlim = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut rlim) } != 0 {
        tracing::warn!("getrlimit(NOFILE): {}", std::io::Error::last_os_error());
        return;
    }
    ORIGINAL_NOFILE_CUR.store(rlim.rlim_cur, Ordering::Relaxed);
    ORIGINAL_NOFILE_MAX.store(rlim.rlim_max, Ordering::Relaxed);
    rlim.rlim_cur = rlim.rlim_max;
    if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &rlim) } != 0 {
        tracing::warn!("setrlimit(NOFILE): {}", std::io::Error::last_os_error());
    }
}

pub(crate) fn prepare_child() -> std::io::Result<()> {
    unsafe { libc::signal(libc::SIGCHLD, libc::SIG_DFL) };
    crate::signals::unblock_all()?;
    let cur = ORIGINAL_NOFILE_CUR.load(Ordering::Relaxed);
    if cur != 0 {
        let rlim = libc::rlimit {
            rlim_cur: cur,
            rlim_max: ORIGINAL_NOFILE_MAX.load(Ordering::Relaxed),
        };
        unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &rlim) };
    }
    unsafe {
        libc::syscall(
            libc::SYS_close_range,
            3 as libc::c_uint,
            libc::c_uint::MAX,
            libc::CLOSE_RANGE_CLOEXEC,
        )
    };
    Ok(())
}

pub fn monotonic_now() -> std::time::Duration {
    smithay::utils::Clock::<smithay::utils::Monotonic>::new()
        .now()
        .into()
}

pub fn session_env_for(socket_name: &str) -> HashMap<String, String> {
    [
        ("WAYLAND_DISPLAY", socket_name),
        ("XDG_SESSION_TYPE", "wayland"),
        ("XDG_CURRENT_DESKTOP", "asciiwm"),
        ("XDG_SESSION_CLASS", "user"),
        ("XDG_SESSION_DESKTOP", "asciiwm"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

pub fn layer_session_env(
    child_env: &mut HashMap<String, String>,
    session: &HashMap<String, String>,
) {
    for (k, v) in session {
        if k == "WAYLAND_DISPLAY" {
            child_env.insert(k.clone(), v.clone());
        } else {
            child_env.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    if ["SDL_VIDEODRIVER", "SDL_VIDEO_DRIVER"]
        .iter()
        .all(|key| !child_env.contains_key(*key) && std::env::var_os(key).is_none())
    {
        child_env.insert("SDL_VIDEO_DRIVER".into(), "wayland,x11".into());
    }
}

pub fn spawn_command(cmd: &str, env: &HashMap<String, String>) {
    use std::os::unix::process::CommandExt;
    #[cfg(test)]
    if capture_spawn(cmd) {
        return;
    }
    let mut child = std::process::Command::new("sh");
    child.args(["-c", cmd]).envs(env);
    unsafe {
        child.pre_exec(prepare_child);
    }
    log_err("spawn command", child.spawn());
}

#[cfg(test)]
thread_local! {
    static CAPTURED_SPAWNS: std::cell::RefCell<Option<Vec<String>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
#[must_use]
pub struct SpawnCapture;

#[cfg(test)]
impl Drop for SpawnCapture {
    fn drop(&mut self) {
        CAPTURED_SPAWNS.with(|c| *c.borrow_mut() = None);
    }
}

#[cfg(test)]
pub fn capture_spawns() -> SpawnCapture {
    CAPTURED_SPAWNS.with(|c| *c.borrow_mut() = Some(Vec::new()));
    SpawnCapture
}

#[cfg(test)]
fn capture_spawn(cmd: &str) -> bool {
    CAPTURED_SPAWNS.with(|c| {
        c.borrow_mut()
            .as_mut()
            .map(|v| v.push(cmd.to_string()))
            .is_some()
    })
}

#[cfg(test)]
pub fn take_captured_spawns() -> Vec<String> {
    CAPTURED_SPAWNS.with(|c| {
        c.borrow_mut()
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    })
}

#[derive(Clone)]
pub struct HomeReturn {
    pub camera: Point<f64, Logical>,
    pub zoom: f64,
    pub fullscreen_window: Option<Window>,
}

#[derive(Clone)]
pub struct FullscreenReturn {
    pub camera: Point<f64, Logical>,
    pub zoom: f64,
    pub pinned: Option<asciiwm::stage::PinnedSite>,
}

pub struct PendingRecenter {
    pub target_center: Option<Point<f64, Logical>>,
    pub pre_exit_size: Size<i32, Logical>,
}

pub struct DndIcon {
    pub surface: WlSurface,
    pub offset: Point<i32, Logical>,
    pub touch_slot: Option<smithay::backend::input::TouchSlot>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ModeIntent {
    EdidIndex(usize),
    Custom { w: i32, h: i32, refresh_mhz: i32 },
    Preferred,
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomAnimationAnchor {
    pub canvas: Point<f64, Logical>,
    pub screen: Point<f64, Logical>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PendingView {
    pub output: String,
    pub camera: Point<f64, Logical>,
    pub zoom: f64,
    pub anchor: ZoomAnimationAnchor,
    pub staged_camera: Point<f64, Logical>,
    pub staged_zoom: f64,
}

impl PendingView {
    pub fn would_land(&self, os: &OutputState) -> bool {
        os.camera == self.staged_camera
            && os.zoom == self.staged_zoom
            && os.camera_target.is_none()
            && os.zoom_target.is_none()
    }
}

#[derive(Clone)]
pub struct OutputState {
    pub camera: Point<f64, Logical>,
    pub zoom: f64,
    pub zoom_target: Option<f64>,
    pub zoom_animation_anchor: Option<ZoomAnimationAnchor>,
    pub last_rendered_zoom: f64,
    pub overview_return: Option<(Point<f64, Logical>, f64)>,
    pub camera_target: Option<Point<f64, Logical>>,
    pub flight_age: Option<Duration>,
    pub in_flight: bool,
    pub long_flight: bool,
    pub last_scroll_pan: Option<Instant>,
    pub zoom_step_detent: Option<ZoomDetent>,
    pub wheel_zoom_msec: Option<u32>,
    pub wheel_zoom_flight: Option<(ZoomAnimationAnchor, f64)>,
    pub momentum: MomentumState,
    pub panning: bool,
    pub edge_pan_velocity: Option<Point<f64, Logical>>,
    pub edge_pan_screen_pos: Option<Point<f64, Logical>>,
    pub edge_pan_delay: Option<EdgePanDelay>,
    pub last_rendered_camera: Point<f64, Logical>,
    pub synced_camera: CanvasLoc,
    pub synced_zoom: f64,
    pub layout_position: Point<i32, Logical>,
    pub home_return: Option<HomeReturn>,
    pub fullscreen_return: Option<FullscreenReturn>,
    pub active_bookmark: Option<String>,
    pub backend_owned_mode: bool,
    pub render_only_transform: bool,
    pub view_velocity: ViewVelocity,
    pub sharp_rest: ZoomRest,
    pub touch_hand_on: bool,
}

pub fn init_output_state(
    output: &Output,
    camera: Point<f64, Logical>,
    drift: f64,
    layout_position: Point<i32, Logical>,
) {
    if output.user_data().get::<Mutex<OutputState>>().is_some() {
        tracing::debug!("OutputState already initialized for output, skipping");
        return;
    }
    output.user_data().insert_if_missing_threadsafe(|| {
        Mutex::new(OutputState {
            camera,
            zoom: 1.0,
            zoom_target: None,
            zoom_animation_anchor: None,
            last_rendered_zoom: f64::NAN,
            overview_return: None,
            camera_target: None,
            flight_age: None,
            in_flight: false,
            long_flight: false,
            last_scroll_pan: None,
            zoom_step_detent: None,
            wheel_zoom_msec: None,
            wheel_zoom_flight: None,
            momentum: MomentumState::new(drift),
            panning: false,
            edge_pan_velocity: None,
            edge_pan_screen_pos: None,
            edge_pan_delay: None,
            last_rendered_camera: Point::from((f64::NAN, f64::NAN)),
            synced_camera: CanvasLoc::default(),
            synced_zoom: 1.0,
            layout_position,
            home_return: None,
            fullscreen_return: None,
            active_bookmark: None,
            backend_owned_mode: false,
            render_only_transform: false,
            view_velocity: ViewVelocity::default(),
            sharp_rest: ZoomRest::seeded(1.0),
            touch_hand_on: false,
        })
    });
}

pub fn usable_center_for_output(output: &Output) -> Point<f64, Logical> {
    let map = smithay::desktop::layer_map_for_output(output);
    let zone = map.non_exclusive_zone();
    Point::from((
        zone.loc.x as f64 + zone.size.w as f64 / 2.0,
        zone.loc.y as f64 + zone.size.h as f64 / 2.0,
    ))
}

pub fn output_refresh_interval(output: &Output) -> Duration {
    output
        .current_mode()
        .map(|m| m.refresh.max(1_000) as u64)
        .map(|mhz| Duration::from_nanos(1_000_000_000_000 / mhz))
        .unwrap_or_else(|| Duration::from_micros(16_667))
}

pub fn output_logical_size(output: &Output) -> Size<i32, Logical> {
    let scale = output.current_scale().fractional_scale();
    output
        .current_mode()
        .map(|m| {
            output
                .current_transform()
                .transform_size(m.size)
                .to_f64()
                .to_logical(scale)
                .to_i32_ceil()
        })
        .unwrap_or((1, 1).into())
}

pub fn canvas_render_loc(
    loc: CanvasLoc,
    geom_loc: Point<i32, Logical>,
    camera: Point<f64, Logical>,
) -> Point<f64, Logical> {
    Point::from((
        loc.x() - geom_loc.x as f64 - camera.x,
        loc.y() - geom_loc.y as f64 - camera.y,
    ))
}

pub fn output_state(output: &Output) -> MutexGuard<'_, OutputState> {
    let mutex = output
        .user_data()
        .get::<Mutex<OutputState>>()
        .expect("OutputState not initialized on output");
    match mutex.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::WouldBlock) => panic!("output_state locked re-entrantly"),
        Err(TryLockError::Poisoned(err)) => panic!("OutputState mutex poisoned: {err}"),
    }
}

pub fn output_viewport_rect(output: &Output) -> CanvasRect {
    let (camera, zoom) = {
        let os = output_state(output);
        (os.camera, os.zoom)
    };
    let size = output_logical_size(output);
    CanvasRect::new(
        CanvasLoc::rounded(camera),
        Size::<i32, Logical>::from((
            (size.w as f64 / zoom).round() as i32,
            (size.h as f64 / zoom).round() as i32,
        )),
    )
}

pub struct PopupGrabState {
    pub root: WlSurface,
    pub grab: PopupGrab<AsciiWm>,
    pub has_keyboard_grab: bool,
}

pub type PointerDelivery = (FocusTarget, Point<f64, Logical>, Point<f64, Logical>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerOver {
    Canvas,
    Pinned,
    Layer,
}

impl PointerOver {
    pub fn is_layer(self) -> bool {
        self == Self::Layer
    }

    pub fn is_screen_space(self) -> bool {
        matches!(self, Self::Layer | Self::Pinned)
    }
}

pub struct AsciiWm {
    pub start_time: Instant,
    pub display_handle: DisplayHandle,
    pub loop_handle: LoopHandle<'static, AsciiWm>,
    pub loop_signal: LoopSignal,

    pub stage: asciiwm::stage::Stage<StageWindow>,
    pub space: Space<Window>,
    pub popups: PopupManager,

    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub shm_state: ShmState,
    #[allow(dead_code)]
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<AsciiWm>,
    pub data_device_state: DataDeviceState,

    pub seat: Seat<AsciiWm>,

    pub cursor: CursorState,
    pub dnd_icon: Option<DndIcon>,

    pub backend: Option<Backend>,
    pub ipc_server: Option<crate::ipc::IpcServer>,
    pub ipc_subscribers: Vec<crate::ipc::Subscriber>,
    pub ipc_last_event_hash: Option<u64>,
    pub decorations:
        HashMap<crate::decorations::DecorationKey, crate::decorations::WindowDecoration>,
    pub pending_ssd: HashSet<smithay::reexports::wayland_server::backend::ObjectId>,
    pub decoration_scale: i32,
    pub canvas_decoration_scale: i32,
    pub render: RenderCache,
    pub(crate) window_animations: window_animation::WindowAnimations,
    pub(crate) closing_snapshots: Vec<crate::render::ClosingSnapshot>,
    pub(crate) standin_fades: Vec<crate::render::StandInFade>,
    pub(crate) close_pixels: std::collections::HashMap<
        smithay::reexports::wayland_server::backend::ObjectId,
        crate::render::ClosePixels,
    >,
    pub(crate) resize_captures: crate::render::ResizeCaptures,
    pub(crate) resize_crossfades:
        HashMap<asciiwm::stage::ElementId, crate::render::ResizeCrossfade>,

    pub dmabuf_state: DmabufState,
    pub dmabuf_global: Option<DmabufGlobal>,
    pub render_device: Option<u64>,
    pub render_dmabuf_formats: Option<smithay::backend::allocator::format::FormatSet>,
    #[allow(dead_code)]
    pub cursor_shape_state: CursorShapeManagerState,
    #[allow(dead_code)]
    pub viewporter_state: ViewporterState,
    #[allow(dead_code)]
    pub fractional_scale_state: FractionalScaleManagerState,
    pub xdg_activation_state: XdgActivationState,
    pub primary_selection_state: PrimarySelectionState,
    pub data_control_state: DataControlState,
    pub ext_data_control_state: ExtDataControlState,
    #[allow(dead_code)]
    pub pointer_constraints_state: PointerConstraintsState,
    #[allow(dead_code)]
    pub relative_pointer_state: RelativePointerManagerState,
    #[allow(dead_code)]
    pub keyboard_shortcuts_inhibit_state: KeyboardShortcutsInhibitState,
    #[allow(dead_code)]
    pub virtual_keyboard_state: VirtualKeyboardManagerState,
    pub virtual_kb_bindings: asciiwm::protocols::virtual_keyboard::VirtualKeyboardBindings,
    #[allow(dead_code)]
    pub security_context_state: SecurityContextState,
    #[allow(dead_code)]
    pub idle_inhibit_state: IdleInhibitManagerState,
    pub idle_inhibiting_surfaces: HashSet<WlSurface>,
    pub idle_notifier_state: IdleNotifierState<AsciiWm>,
    #[allow(dead_code)]
    pub presentation_state: PresentationState,
    #[allow(dead_code)]
    pub decoration_state: XdgDecorationState,
    pub layer_shell_state: WlrLayerShellState,
    pub foreign_toplevel_state: asciiwm::protocols::foreign_toplevel::ForeignToplevelManagerState,
    pub foreign_toplevel_list_state:
        smithay::wayland::foreign_toplevel_list::ForeignToplevelListState,
    pub ext_workspace_state: asciiwm::protocols::ext_workspace::ExtWorkspaceManagerState,
    pub screencopy_state: asciiwm::protocols::screencopy::ScreencopyManagerState,
    pub output_management_state: asciiwm::protocols::output_management::OutputManagementState,
    pub output_power_state: asciiwm::protocols::output_power::OutputPowerState,
    pub kde_decoration_state: KdeDecorationState,
    pub dpms_off_outputs: HashSet<Output>,
    pub pending_dpms: HashMap<Output, bool>,
    pub pending_screencopies: Vec<asciiwm::protocols::screencopy::Screencopy>,
    #[allow(dead_code)]
    pub image_capture_source_state: smithay::wayland::image_capture_source::ImageCaptureSourceState,
    pub output_capture_source_state:
        smithay::wayland::image_capture_source::OutputCaptureSourceState,
    pub toplevel_capture_source_state:
        smithay::wayland::image_capture_source::ToplevelCaptureSourceState,
    pub image_copy_capture_state: asciiwm::protocols::image_copy_capture::ImageCopyCaptureState,
    pub pending_captures: Vec<asciiwm::protocols::image_copy_capture::PendingCapture>,
    pub xdg_foreign_state: XdgForeignState,
    #[allow(dead_code)]
    pub background_effect_state: BackgroundEffectState,
    pub session_lock_manager_state: SessionLockManagerState,
    #[allow(dead_code)]
    pub tablet_state: smithay::wayland::tablet_manager::TabletManagerState,
    pub gamma_control_manager_state: asciiwm::protocols::gamma_control::GammaControlManagerState,
    pub session_lock: SessionLock,
    pub lock_surfaces: HashMap<Output, LockSurface>,

    pub pointer_over: PointerOver,
    pub pointer_pen: Option<smithay::backend::input::TabletToolDescriptor>,
    pub pointer_mute: PointerMute,
    pub canvas_layers: Vec<CanvasLayer>,

    pub nested: bool,
    pub config: Config,
    pub system_keyboard: Option<asciiwm::config::KeyboardLayout>,
    pub widest_border: i32,

    pub map_pending: HashMap<WlSurface, MapPending>,
    pub pending_fit: HashSet<WlSurface>,
    pub pending_fullscreen: HashMap<WlSurface, Option<Output>>,
    pub suppress_auto_anchor: bool,
    pub young_windows: young_windows::YoungWindows,
    pub front_windows: HashMap<Window, asciiwm::stage::ElementId>,
    pub pending_recenter:
        HashMap<smithay::reexports::wayland_server::backend::ObjectId, PendingRecenter>,
    pub stable_snap_rects: HashMap<
        smithay::reexports::wayland_server::backend::ObjectId,
        asciiwm::layout::snap::SnapRect,
    >,
    pub(crate) pending_adopt_settle:
        HashMap<smithay::reexports::wayland_server::backend::ObjectId, Size<i32, Logical>>,
    pub(crate) pending_resizes:
        HashMap<smithay::reexports::wayland_server::backend::ObjectId, resize::PendingResize>,

    pub suspend_marks: HashMap<smithay::reexports::wayland_server::backend::ObjectId, SuspendMark>,
    pub real_close_marks:
        HashMap<smithay::reexports::wayland_server::backend::ObjectId, std::time::Instant>,
    pub unmap_snapshots:
        HashMap<smithay::reexports::wayland_server::backend::ObjectId, UnmapSnapshot>,
    pub desktop_entry_cache: Option<asciiwm::desktop_entry::DesktopEntryCache>,
    pub next_suspended_id: u64,
    pub pending_relaunches: BTreeMap<SuspendedId, PendingRelaunch>,
    pub(crate) deferred_adoptions: Vec<DeferredAdopt>,
    pub session_store: SessionStore,
    pub bookmarks: BTreeMap<String, [f64; 2]>,

    pub window_focus: Option<FocusIntent>,
    pub on_demand_layer: Option<WlSurface>,
    pub popup_grab: Option<PopupGrabState>,
    pub interactive_move: Vec<ClusterMember>,
    pub(crate) deferred_views: HashMap<String, PendingView>,

    pub held_action: Option<(u32, asciiwm::config::Action, Instant)>,

    pub wheel_notch_accum: f64,

    pub scroll_window: VecDeque<(Option<f64>, Option<f64>)>,

    pub scroll_window_time: Option<u32>,

    pub scroll_last_frame: Option<(smithay::input::pointer::AxisFrame, Option<FocusTarget>)>,

    pub tap: TapTracker,
    pub pending_tap_action: Option<asciiwm::config::Action>,

    pub suppressed_keys: HashSet<u32>,

    pub held_buttons: HashSet<u32>,

    pub swallowed_buttons: HashSet<u32>,

    pub gesture_state: Option<GestureState>,
    pub pending_middle_click: Option<PendingMiddleClick>,

    pub momentum_timer: Option<RegistrationToken>,
    pub momentum_deadline: Option<(Instant, String)>,

    pub session: Option<LibSeatSession>,
    pub input_devices: Vec<smithay::reexports::input::Device>,

    pub trackpad_send_events: Option<asciiwm::config::SendEvents>,

    pub state_file: StateFileBaseline,
    pub session_env: HashMap<String, String>,
    pub active_layout: String,
    pub active_bookmark_dirty: bool,

    pub autostart: Vec<String>,

    pub active_outputs: HashSet<Output>,
    pub redraws_needed: HashSet<Output>,
    pub frames_pending: HashSet<CrtcKey>,
    pub rejected_flip_retried: HashSet<CrtcKey>,
    pub estimated_vblank_timers: HashMap<CrtcKey, RegistrationToken>,
    pub fence_failures: HashMap<CrtcKey, u32>,
    pub lock_confirm_timer: Option<RegistrationToken>,
    pub lock_frame_queued: HashSet<CrtcKey>,
    pub lock_frame_on_screen: HashSet<CrtcKey>,

    pub last_animation_tick: Instant,
    pub title_glow: title_glow::GlowPointer,
    pub last_pointer_delivery: Option<PointerDelivery>,
    pub last_pointer_under: Option<(FocusTarget, Point<f64, Logical>)>,
    pub last_device_motion: Option<PointerMotionKind>,
    pub relative_motion_carry: Option<RelativeMotionCarry>,
    pub pointer_devices: PointerDevices,
    pub armed_constraint: Option<WlSurface>,
    pub hover_viewport: Option<(Point<f64, Logical>, f64)>,
    pub hover_follows_camera: bool,
    pub commits_since_render: u32,
    pub focused_output: Option<Output>,
    pub gesture_output: Option<Output>,
    pub pre_exited_fullscreen: Option<Window>,
    pub cycle_navigating: bool,
    pub disconnected_outputs: HashSet<String>,
    pub canvas_boxes: canvas_box::CanvasBoxes,
    pub unplugged_cameras: HashMap<String, (CameraSeed, f64)>,
    pub output_config_dirty: bool,
    pub pending_mode_changes: HashMap<String, ModeIntent>,
    pub output_globals: HashMap<String, smithay::reexports::wayland_server::backend::GlobalId>,
    pub disabled_outputs: HashMap<String, Output>,

    pub satellite: Option<crate::xwayland::Satellite>,

    pub udev_devices: HashMap<smithay::backend::drm::DrmNode, crate::backend::udev::UdevDevice>,

    pub last_titlebar_click: Option<(
        Instant,
        smithay::reexports::wayland_server::backend::ObjectId,
    )>,

    pub hot_corner_latch: Option<(Output, HotCorner)>,

    pub pending_click_navigate: Option<PendingClickNavigate>,

    pub pending_pick: Option<PendingPick>,

    pub held_back_press: Option<HeldBackPress>,

    pub replaying_press: bool,

    pub unsent_buttons: HashSet<u32>,

    pub click_navigate_timer: Option<RegistrationToken>,

    pub sharp_timer: Option<(RegistrationToken, Instant)>,

    pub texture_limit: i32,

    pub errors: BTreeMap<ErrorSource, String>,

    pub cursor_edge_pan: bool,
    pub touch_state: crate::input::touch::TouchState,
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
    pub is_restricted: bool,
    pub is_x_bridge: bool,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}

    fn disconnected(&self, client_id: ClientId, reason: DisconnectReason) {
        if let DisconnectReason::ProtocolError(err) = reason {
            tracing::warn!(
                "client {client_id:?} disconnected: {}@{} code={} — {}",
                err.object_interface,
                err.object_id,
                err.code,
                err.message
            );
        }
    }
}

pub(crate) fn client_is_unrestricted(client: &smithay::reexports::wayland_server::Client) -> bool {
    client
        .get_data::<ClientState>()
        .is_none_or(|d| !d.is_restricted)
}

impl AsciiWm {
    pub fn set_session_env(&mut self, socket_name: &str) {
        self.session_env = session_env_for(socket_name);
        layer_session_env(&mut self.config.child_env, &self.session_env);
    }

    pub fn debug_counters(&self) -> BTreeMap<String, usize> {
        [
            ("stage_entries", self.stage.windows().len()),
            ("stage_focus_history", self.stage.focus_history().len()),
            ("stage_fullscreen", self.stage.fullscreen_entries().count()),
            ("stage_pinned", self.stage.pinned_windows().count()),
            ("decorations", self.decorations.len()),
            ("pending_ssd", self.pending_ssd.len()),
            ("map_pending", self.map_pending.len()),
            ("young_windows", self.young_windows.len()),
            ("front_windows", self.front_windows.len()),
            ("pending_fit", self.pending_fit.len()),
            ("pending_fullscreen", self.pending_fullscreen.len()),
            ("pending_recenter", self.pending_recenter.len()),
            ("stable_snap_rects", self.stable_snap_rects.len()),
            ("pending_adopt_settle", self.pending_adopt_settle.len()),
            ("pending_resizes", self.pending_resizes.len()),
            ("suspend_marks", self.suspend_marks.len()),
            ("real_close_marks", self.real_close_marks.len()),
            ("window_animations", self.window_animations.len()),
            ("closing_snapshots", self.closing_snapshots.len()),
            ("standin_fades", self.standin_fades.len()),
            ("close_pixels", self.close_pixels.len()),
            ("resize_captures", self.resize_captures.len()),
            ("resize_crossfades", self.resize_crossfades.len()),
            ("unmap_snapshots", self.unmap_snapshots.len()),
            ("pending_relaunches", self.pending_relaunches.len()),
            ("deferred_adoptions", self.deferred_adoptions.len()),
            (
                "idle_inhibiting_surfaces",
                self.idle_inhibiting_surfaces.len(),
            ),
            ("canvas_layers", self.canvas_layers.len()),
            ("lock_surfaces", self.lock_surfaces.len()),
            ("pending_screencopies", self.pending_screencopies.len()),
            ("pending_captures", self.pending_captures.len()),
            ("ipc_subscribers", self.ipc_subscribers.len()),
            (
                "virtual_kb_bindings",
                self.virtual_kb_bindings.keyboard_count(),
            ),
            (
                "virtual_keymaps_held",
                self.virtual_kb_bindings.held_keymap_count(),
            ),
            ("state_file_cameras", self.state_file.cameras.len()),
            ("disconnected_outputs", self.disconnected_outputs.len()),
            ("disabled_outputs", self.disabled_outputs.len()),
            ("output_globals", self.output_globals.len()),
            ("pending_mode_changes", self.pending_mode_changes.len()),
            ("blur_cache", self.render.blur_cache.len()),
            ("shared_blur", self.render.shared_blur.len()),
            (
                "blur_scratch",
                self.render.blur_scratch.values().map(|p| p.len()).sum(),
            ),
            ("shadow_cache", self.render.shadow_cache.len()),
            ("border_cache", self.render.border_cache.len()),
            ("cached_bg", self.render.cached_bg.len()),
            ("capture_state", self.render.capture_state.len()),
            ("cached_tile_chunks", self.render.cached_tile_chunks.len()),
            (
                "cached_shader_chunks",
                self.render.cached_shader_chunks.len(),
            ),
            (
                "bg_chunk_loads_in_flight",
                self.render
                    .cached_tile_chunks
                    .values()
                    .map(|c| c.in_flight_len())
                    .sum(),
            ),
            (
                "shader_chunk_caches_pending",
                self.render
                    .cached_shader_chunks
                    .values()
                    .filter(|c| c.has_pending_bakes())
                    .count(),
            ),
            ("cached_error_bar", self.render.cached_error_bar.len()),
            ("cached_outlines", self.render.cached_outlines.len()),
            (
                "background_last_animate",
                self.render.background_last_animate.len(),
            ),
            (
                "direct_scanout_outputs",
                crate::backend::udev::direct_scanout_outputs(self),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    #[cfg(debug_assertions)]
    pub fn verify_stage_invariants(&self) {
        use smithay::reexports::wayland_server::Resource;
        use smithay::wayland::seat::WaylandFocus;

        self.stage.verify_invariants();

        for output in self.space.outputs() {
            assert_eq!(
                self.stage.fullscreen_on(&output.name()).is_some(),
                output_state(output).fullscreen_return.is_some(),
                "fullscreen membership and viewport-return presence diverged on {}",
                output.name()
            );
        }
        for (name, _) in self.stage.fullscreen_entries() {
            assert!(
                self.output_by_name(name).is_some(),
                "stage fullscreen entry for {name} outlived its output"
            );
        }
        for (_, site) in self.stage.pinned_windows() {
            assert!(
                self.output_by_name(&site.output).is_some(),
                "pin references dead output {}",
                site.output
            );
        }
        for output in self.space.outputs() {
            if let Some(site) = output_state(output)
                .fullscreen_return
                .as_ref()
                .and_then(|ret| ret.pinned.as_ref())
            {
                assert!(
                    self.output_by_name(&site.output).is_some(),
                    "pin suspended by fullscreen on {} references dead output {}",
                    output.name(),
                    site.output
                );
            }
        }

        for key in self.decorations.keys() {
            let present = match key {
                crate::decorations::DecorationKey::Surface(id) => self
                    .stage
                    .windows()
                    .any(|w| w.wl_surface().is_some_and(|s| s.id() == *id)),
                crate::decorations::DecorationKey::Suspended(sid) => {
                    self.stage
                        .windows()
                        .any(|w| w.suspended().is_some_and(|s| s.id == *sid))
                        || self.standin_fades.iter().any(|f| f.suspended.id == *sid)
                }
            };
            assert!(present, "decoration entry for a window not on the stage");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_state_relock_panics_instead_of_deadlocking() {
        let output = Output::new(
            "relock-test".to_string(),
            smithay::output::PhysicalProperties {
                size: (0, 0).into(),
                subpixel: smithay::output::Subpixel::Unknown,
                make: "test".to_string(),
                model: "test".to_string(),
                serial_number: "0".to_string(),
            },
        );
        init_output_state(&output, Point::from((0.0, 0.0)), 0.96, Point::from((0, 0)));
        let _guard = output_state(&output);
        let relock = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            drop(output_state(&output));
        }));
        assert!(relock.is_err(), "re-entrant lock must panic, not deadlock");
    }
}
