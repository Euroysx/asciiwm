use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Once;
use std::time::Duration;

use smithay::{
    backend::{
        allocator::{
            Format, Fourcc, Modifier,
            format::FormatSet,
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        },
        drm::{
            DrmDevice, DrmDeviceFd, DrmDeviceNotifier, DrmError, DrmEvent, DrmNode, NodeType,
            compositor::{DrmCompositor, FrameError, FrameFlags, PrimaryPlaneElement},
            exporter::gbm::GbmFramebufferExporter,
        },
        egl::{EGLContext, EGLDevice, EGLDisplay, context::ContextPriority, fence::EGLFence},
        input::InputEvent,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            ImportDma, RendererSuper,
            gles::GlesRenderer,
            multigpu::{GpuManager, MultiFrame, MultiRenderer, gbm::GbmGlesBackend},
            sync::SyncPoint,
        },
        session::{Event as SessionEvent, Session, libseat::LibSeatSession},
        udev::{self, UdevBackend, UdevEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{
            self, Dispatcher, EventLoop, EventSource, Poll, PostAction, Readiness,
            RegistrationToken, Token, TokenFactory,
            channel::{Event as ChannelEvent, Sender, channel},
            timer::{TimeoutAction, Timer},
        },
        drm::control::{self, connector, crtc},
        input::{
            Device, DeviceCapability, Event as LibinputEvent, Libinput,
            event::{DeviceEvent, EventTrait},
        },
        rustix::fs::OFlags,
    },
    utils::{DeviceFd, Transform},
    wayland::dmabuf::{DmabufFeedback, DmabufFeedbackBuilder},
};
use smithay::reexports::wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_dmabuf_feedback_v1::TrancheFlags;

use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};

use crate::backend::Backend;
use crate::backend::cvt;
use crate::backend::gamma::{GammaProps, set_gamma_for_crtc_legacy};
use crate::input::{PointerDevices, PointerMotionKind, pointer_motion_kind};
use crate::state::{CrtcKey, AsciiWm};
use asciiwm::config::{GpuScope, OutputMode as ConfigOutputMode, RenderGpu};

const SUPPORTED_COLOR_FORMATS: &[Fourcc] = &[
    Fourcc::Xrgb8888,
    Fourcc::Xbgr8888,
    Fourcc::Argb8888,
    Fourcc::Abgr8888,
];

const STALE_SURFACE_FAILURES: u8 = 3;

const REBUILD_SURFACE_FAILURES: u8 = 9;

const REBUILD_RETRY_INTERVAL: Duration = Duration::from_secs(5);

type GbmDrmCompositor = DrmCompositor<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    smithay::desktop::utils::OutputPresentationFeedback,
    DrmDeviceFd,
>;

pub type MultiGpuRenderer<'render> = MultiRenderer<
    'render,
    'render,
    GbmGlesBackend<GlesRenderer, DrmDeviceFd>,
    GbmGlesBackend<GlesRenderer, DrmDeviceFd>,
>;

pub type MultiGpuFrame<'render, 'frame, 'buffer> = MultiFrame<
    'render,
    'render,
    'frame,
    'buffer,
    GbmGlesBackend<GlesRenderer, DrmDeviceFd>,
    GbmGlesBackend<GlesRenderer, DrmDeviceFd>,
>;

pub type MultiGpuRendererError<'render> = <MultiGpuRenderer<'render> as RendererSuper>::Error;

pub struct UdevRenderer {
    pub gpu_manager: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    pub primary_render_node: DrmNode,
    primary_kms_node: DrmNode,
    gfx_probes_in_flight: HashSet<DrmNode>,
    gfx_probe_sender: Sender<GfxProbeResult>,
    default_dmabuf_feedback: DmabufFeedback,
}

struct GfxProbeResult {
    node: DrmNode,
    gfx: Result<DeviceGfx, GfxError>,
}

struct DeviceData {
    kms_node: DrmNode,
    drm: DrmDevice,
    drm_fd: DrmDeviceFd,
    gfx: Option<DeviceGfx>,
    drm_scanner: DrmScanner,
    scan_retries: u8,
    software_only: bool,
    surfaces: HashMap<crtc::Handle, SurfaceData>,
    drm_token: Option<RegistrationToken>,
    rescan_on_resume: bool,
}

struct DeviceGfx {
    gbm: GbmDevice<DrmDeviceFd>,
    render_node: DrmNode,
    scanout_node: Option<DrmNode>,
    render_formats: Vec<Format>,
}

struct SurfaceData {
    compositor: GbmDrmCompositor,
    output: Output,
    connector: connector::Handle,
    gamma_props: Option<GammaProps>,
    pending_gamma_change: Option<Option<Vec<u16>>>,
    dmabuf_feedback: Option<SurfaceDmabufFeedback>,
    frame_failures: u8,
    rebuild_requested: bool,
    last_rebuild_at: Option<Duration>,
    direct_scanout: bool,
    scanout_refused: bool,
}

pub struct SurfaceDmabufFeedback {
    pub render: DmabufFeedback,
    pub scanout: DmabufFeedback,
}

fn surface_dmabuf_feedback(
    compositor: &GbmDrmCompositor,
    default_feedback: &DmabufFeedback,
    primary_formats: FormatSet,
    primary_render_node: DrmNode,
    surface_render_node: DrmNode,
    surface_kms_node: DrmNode,
) -> Result<SurfaceDmabufFeedback, std::io::Error> {
    let surface = compositor.surface();
    let planes = surface.planes();

    let primary_plane_formats = surface.plane_info().formats.clone();
    let primary_or_overlay_plane_formats = primary_plane_formats
        .iter()
        .chain(planes.overlay.iter().flat_map(|p| p.formats.iter()))
        .copied()
        .collect::<FormatSet>();

    let mut primary_scanout_formats = primary_plane_formats
        .intersection(&primary_formats)
        .copied()
        .collect::<Vec<_>>();
    let mut primary_or_overlay_scanout_formats = primary_or_overlay_plane_formats
        .intersection(&primary_formats)
        .copied()
        .collect::<Vec<_>>();

    if surface_render_node != primary_render_node {
        primary_scanout_formats.retain(|f| f.modifier == Modifier::Linear);
        primary_or_overlay_scanout_formats.retain(|f| f.modifier == Modifier::Linear);
    }

    tracing::info!(
        "dmabuf feedback for {surface_kms_node}: {} plane formats, {} render-node formats, \
         scanout tranches {} + {}",
        primary_plane_formats.iter().count(),
        primary_formats.iter().count(),
        primary_scanout_formats.len(),
        primary_or_overlay_scanout_formats.len(),
    );

    let scanout = DmabufFeedbackBuilder::new(primary_render_node.dev_id(), primary_formats)
        .add_preference_tranche(
            surface_kms_node.dev_id(),
            TrancheFlags::Scanout,
            primary_scanout_formats,
            4u32..=6,
        )
        .add_preference_tranche(
            surface_kms_node.dev_id(),
            TrancheFlags::Scanout,
            primary_or_overlay_scanout_formats,
            4u32..=6,
        )
        .build()?;

    let render = default_feedback.clone();

    Ok(SurfaceDmabufFeedback { render, scanout })
}

#[derive(Clone)]
pub(crate) struct UdevDevice(Rc<RefCell<DeviceData>>);

fn apply_gamma(
    surface: &mut SurfaceData,
    drm: &DrmDevice,
    crtc: crtc::Handle,
    ramp: Option<&[u16]>,
) -> Option<()> {
    if let Some(gp) = &mut surface.gamma_props {
        gp.set_gamma(drm, ramp)
    } else {
        set_gamma_for_crtc_legacy(drm, crtc, ramp)
    }
}

impl UdevDevice {
    pub(crate) fn render_node_of_output(&self, output: &Output) -> Option<DrmNode> {
        let dev = self.0.borrow();
        if !dev.surfaces.values().any(|s| s.output == *output) {
            return None;
        }
        dev.gfx.as_ref().map(|g| g.render_node)
    }

    pub(crate) fn crtc_for_output(&self, output: &Output) -> Option<CrtcKey> {
        let dev = self.0.borrow();
        dev.surfaces
            .iter()
            .find(|(_, s)| s.output == *output)
            .map(|(crtc, _)| (dev.kms_node, *crtc))
    }

    pub(crate) fn clear_surface_for_output(
        &self,
        output: &Output,
    ) -> Result<Option<CrtcKey>, DrmError> {
        let mut dev = self.0.borrow_mut();
        let DeviceData {
            kms_node,
            surfaces,
            drm,
            ..
        } = &mut *dev;
        let Some((&crtc, surface)) = surfaces.iter_mut().find(|(_, s)| s.output == *output) else {
            return Ok(None);
        };
        surface.compositor.clear()?;
        surface.direct_scanout = false;
        surface.pending_gamma_change = None;
        reset_gamma(surface, drm, crtc);
        Ok(Some((*kms_node, crtc)))
    }

    pub(crate) fn test_mode(
        &self,
        off: &Output,
        intent: Option<&crate::state::ModeIntent>,
    ) -> Result<(control::Mode, Mode), String> {
        use smithay::reexports::drm::control::Device as ControlDevice;
        let mut dev = self.0.borrow_mut();
        let DeviceData { drm, surfaces, .. } = &mut *dev;
        let Some(surface) = surfaces.values_mut().find(|s| s.output == *off) else {
            return Err("no surface".to_string());
        };
        let staged = surface.compositor.pending_mode();
        let mode = match intent {
            Some(intent) => {
                let connector = ControlDevice::get_connector(drm, surface.connector, false)
                    .map_err(|e| format!("get_connector failed: {e}"))?;
                resolve_pending_mode(intent, &connector, &off.name())
                    .ok_or_else(|| format!("could not resolve {intent:?}"))?
            }
            None => staged,
        };
        surface
            .compositor
            .reset_state()
            .map_err(|e| format!("reset failed: {e:?}"))?;
        if drm.is_atomic() || mode != staged {
            surface
                .compositor
                .use_mode(mode)
                .map_err(|e| format!("{mode:?} refused: {e:?}"))?;
        }
        let mode_now = Mode {
            size: (mode.size().0 as i32, mode.size().1 as i32).into(),
            refresh: (mode.vrefresh() * 1000) as i32,
        };
        Ok((staged, mode_now))
    }

    pub(crate) fn restore_mode(&self, output: &Output, mode: control::Mode) {
        let mut dev = self.0.borrow_mut();
        let Some(surface) = dev.surfaces.values_mut().find(|s| s.output == *output) else {
            return;
        };
        if surface.compositor.pending_mode() != mode
            && let Err(e) = surface.compositor.use_mode(mode)
        {
            tracing::warn!(
                "{}: putting back mode {mode:?} failed: {e:?}",
                output.name()
            );
        }
    }

    pub(crate) fn replace_output(&self, off: &Output, fresh: &Output) {
        let mut dev = self.0.borrow_mut();
        if let Some(surface) = dev.surfaces.values_mut().find(|s| s.output == *off) {
            surface.output = fresh.clone();
            surface.compositor.set_output_mode_source(fresh.into());
            surface.frame_failures = 0;
            surface.scanout_refused = false;
        }
    }

    pub(crate) fn get_gamma_size(&self, output: &Output) -> Option<u32> {
        use smithay::reexports::drm::control::Device as _;
        let dev = self.0.borrow();
        let (crtc, surface) = dev.surfaces.iter().find(|(_, s)| s.output == *output)?;
        let size = if let Some(gp) = &surface.gamma_props {
            gp.gamma_size(&dev.drm)?
        } else {
            dev.drm.get_crtc(*crtc).ok()?.gamma_length()
        };
        (size != 0).then_some(size)
    }

    pub(crate) fn set_gamma(&self, output: &Output, ramp: Option<Vec<u16>>) -> Option<()> {
        let mut dev = self.0.borrow_mut();
        let DeviceData { drm, surfaces, .. } = &mut *dev;
        let (crtc, surface) = surfaces.iter_mut().find(|(_, s)| s.output == *output)?;

        if !drm.is_active() {
            surface.pending_gamma_change = Some(ramp);
            return Some(());
        }

        apply_gamma(surface, drm, *crtc, ramp.as_deref())
    }
}

pub(crate) fn direct_scanout_outputs(data: &AsciiWm) -> usize {
    data.udev_devices
        .values()
        .map(|device| {
            let dev = device.0.borrow();
            dev.surfaces.values().filter(|s| s.direct_scanout).count()
        })
        .sum()
}

pub(crate) fn render_if_needed(data: &mut AsciiWm) {
    let any_chunked_pending = !data.session_lock.renders_lock_frame()
        && (data
            .render
            .cached_tile_chunks
            .values()
            .any(|c| c.has_pending_loads())
            || data
                .render
                .cached_shader_chunks
                .values()
                .any(|c| c.has_pending_bakes()));
    if data.redraws_needed.is_empty()
        && !data.has_active_animations()
        && !data.background_animation_due_any()
        && !data.output_config_dirty
        && data.pending_dpms.is_empty()
        && !any_chunked_pending
    {
        let fps = data.config.background.animate_fps;
        let eligible: Vec<String> = data.background_render_eligible_output_names().collect();
        if data.render.background_is_animated
            && fps > 0
            && !data.render.background_tick_armed
            && !eligible.is_empty()
        {
            let interval = Duration::from_secs_f64(1.0 / fps as f64);
            let elapsed = data
                .render
                .background_last_animate
                .iter()
                .filter(|(name, _)| eligible.contains(name))
                .map(|(_, t)| t.elapsed())
                .max()
                .unwrap_or(interval);
            let wait = interval
                .saturating_sub(elapsed)
                .max(Duration::from_millis(1));
            if data
                .loop_handle
                .insert_source(Timer::from_duration(wait), |_, _, data: &mut AsciiWm| {
                    data.render.background_tick_armed = false;
                    render_if_needed(data);
                    TimeoutAction::Drop
                })
                .is_ok()
            {
                data.render.background_tick_armed = true;
            }
        }
        return;
    }

    data.render
        .evict_idle_capture_state(crate::state::monotonic_now());

    let devices: Vec<UdevDevice> = data.udev_devices.values().cloned().collect();
    if devices.is_empty() {
        return;
    }

    data.tick_all_animations();

    data.refresh_pointer_focus();

    if !devices
        .iter()
        .any(|device| device.0.borrow().drm.is_active())
    {
        return;
    }

    if !data.pending_dpms.is_empty() {
        let pending: Vec<(Output, bool)> = data.pending_dpms.drain().collect();
        for (output, on) in &pending {
            let mut handled = false;
            for device in &devices {
                let mut dev = device.0.borrow_mut();
                let kms_node = dev.kms_node;
                let Some((&crtc, surface)) =
                    dev.surfaces.iter_mut().find(|(_, s)| s.output == *output)
                else {
                    continue;
                };
                let key: CrtcKey = (kms_node, crtc);
                handled = true;
                if *on {
                    data.redraws_needed.insert(output.clone());
                } else {
                    let cleared = surface.compositor.clear();
                    match cleared {
                        Ok(()) => {
                            surface.direct_scanout = false;
                            data.redraws_needed.remove(output);
                            data.frames_pending.remove(&key);
                            data.rejected_flip_retried.remove(&key);
                            if let Some(token) = data.estimated_vblank_timers.remove(&key) {
                                data.loop_handle.remove(token);
                            }
                            data.forget_lock_frame(key);
                            data.stop_awaiting_lock_frame(output);
                        }
                        Err(e) => {
                            tracing::error!(
                                "DPMS off: compositor.clear failed for '{}': {e:?} — leaving it \
                                 lit and awaiting a lock frame",
                                output.name()
                            );
                            data.dpms_off_outputs.remove(output);
                            data.redraws_needed.insert(output.clone());
                        }
                    }
                }
                break;
            }
            if !handled {
                tracing::warn!(
                    "DPMS {}: no DRM surface for '{}', dropping the transition",
                    if *on { "on" } else { "off" },
                    output.name()
                );
            }
        }
        asciiwm::protocols::output_power::OutputPowerState::refresh(data);
    }

    let renders_lock_frame = data.session_lock.renders_lock_frame();
    for device in &devices {
        let dev = device.0.borrow();
        if !dev.drm.is_active() {
            continue;
        }
        for surface in dev.surfaces.values() {
            if data.dpms_off_outputs.contains(&surface.output)
                || data.disabled_outputs.contains_key(&surface.output.name())
            {
                continue;
            }
            if data.output_has_active_animations(&surface.output) {
                data.redraws_needed.insert(surface.output.clone());
            }
            if !renders_lock_frame
                && let Some(cache) = data.render.cached_tile_chunks.get(&surface.output.name())
                && cache.has_pending_loads()
            {
                data.redraws_needed.insert(surface.output.clone());
            }
            if !renders_lock_frame
                && let Some(cache) = data.render.cached_shader_chunks.get(&surface.output.name())
                && cache.has_pending_bakes()
            {
                data.redraws_needed.insert(surface.output.clone());
            }
        }
    }

    if data.held_action.is_some()
        || data.cursor.exec_cursor_show_at.is_some()
        || data.cursor.exec_cursor_deadline.is_some()
        || data.cursor_is_animated()
    {
        data.mark_all_dirty();
    } else if data.render.background_is_animated {
        let dirty: Vec<_> = data
            .background_render_eligible_outputs()
            .filter(|o| data.background_animation_due(&o.name()))
            .cloned()
            .collect();
        data.redraws_needed.extend(dirty);
    }

    crate::render::refresh_foreign_toplevels(data);
    crate::render::refresh_ext_workspaces(data);

    if data
        .pending_mode_changes
        .keys()
        .any(|name| !data.disabled_outputs.contains_key(name))
    {
        let (waiting, mut pending): (HashMap<_, _>, HashMap<_, _>) =
            std::mem::take(&mut data.pending_mode_changes)
                .into_iter()
                .partition(|(name, _)| data.disabled_outputs.contains_key(name));
        data.pending_mode_changes = waiting;
        for device in &devices {
            if pending.is_empty() {
                break;
            }
            let mut dev = device.0.borrow_mut();
            let DeviceData { drm, surfaces, .. } = &mut *dev;
            pending = apply_pending_mode_changes(drm, surfaces, data, pending);
        }
        for (name, _) in pending {
            tracing::warn!("Mode change for '{name}' dropped: output no longer present");
        }
    }

    if data.output_config_dirty {
        data.output_config_dirty = false;
        let head_state = collect_all_head_states(data);
        asciiwm::protocols::output_management::notify_changes::<AsciiWm>(
            &mut data.output_management_state,
            head_state,
        );
    }

    for device in &devices {
        let mut dev = device.0.borrow_mut();
        let DeviceData {
            kms_node,
            drm,
            gfx,
            surfaces,
            ..
        } = &mut *dev;
        if !drm.is_active() {
            continue;
        }
        let Some(DeviceGfx {
            gbm,
            render_node,
            scanout_node,
            render_formats,
        }) = gfx.as_ref()
        else {
            continue;
        };
        let (kms_node, render_node) = (*kms_node, *render_node);
        let own_outputs = surfaces.len();
        for (&crtc, surface) in surfaces.iter_mut() {
            let key: CrtcKey = (kms_node, crtc);
            if data.dpms_off_outputs.contains(&surface.output)
                || data.disabled_outputs.contains_key(&surface.output.name())
            {
                data.redraws_needed.remove(&surface.output);
                continue;
            }
            if surface.rebuild_requested {
                if !data.frames_pending.contains(&key)
                    && rebuild_surface_compositor(
                        data,
                        drm,
                        gbm,
                        render_formats,
                        *scanout_node,
                        kms_node,
                        crtc,
                        surface,
                    )
                {
                    continue;
                }
                surface.rebuild_requested = false;
                surface.frame_failures = 0;
            }
            if data.redraws_needed.contains(&surface.output)
                && !data.frames_pending.contains(&key)
                && !data.estimated_vblank_timers.contains_key(&key)
            {
                let shared_staging =
                    shares_staging_buffer(data, kms_node, render_node, own_outputs);
                render_frame(data, surface, key, render_node, shared_staging);
            }
        }
    }
}

const MAX_PASSES: usize = 2;

struct LibinputBatches<S> {
    source: S,
    resume: Option<Token>,
}

impl<S: EventSource<Ret = ()>> EventSource for LibinputBatches<S> {
    type Event = Vec<S::Event>;
    type Metadata = ();
    type Ret = ();
    type Error = S::Error;

    fn process_events<F>(
        &mut self,
        readiness: Readiness,
        token: Token,
        mut callback: F,
    ) -> Result<PostAction, S::Error>
    where
        F: FnMut(Self::Event, &mut Self::Metadata) -> Self::Ret,
    {
        for _ in 0..MAX_PASSES {
            let mut batch = Vec::new();
            let action = self
                .source
                .process_events(readiness, token, |event, _| batch.push(event))?;
            if batch.is_empty() {
                return Ok(action);
            }
            callback(batch, &mut ());
        }
        self.resume = Some(token);
        Ok(PostAction::Continue)
    }

    fn register(
        &mut self,
        poll: &mut Poll,
        token_factory: &mut TokenFactory,
    ) -> calloop::Result<()> {
        self.source.register(poll, token_factory)
    }

    fn reregister(
        &mut self,
        poll: &mut Poll,
        token_factory: &mut TokenFactory,
    ) -> calloop::Result<()> {
        self.source.reregister(poll, token_factory)
    }

    fn unregister(&mut self, poll: &mut Poll) -> calloop::Result<()> {
        self.source.unregister(poll)
    }

    const NEEDS_EXTRA_LIFECYCLE_EVENTS: bool = true;

    fn before_sleep(&mut self) -> calloop::Result<Option<(Readiness, Token)>> {
        Ok(self.resume.take().map(|token| (Readiness::EMPTY, token)))
    }
}

fn track_libinput_device(data: &mut AsciiWm, event: &mut InputEvent<LibinputInputBackend>) {
    match event {
        InputEvent::DeviceAdded { device } => {
            data.configure_libinput_device(device);
            data.input_devices.push(device.clone());
            if device.has_capability(DeviceCapability::Pointer) {
                let kind = libinput_pointer_kind(device);
                tracing::info!(
                    "Pointer device {}: {}",
                    device.name(),
                    match kind {
                        Some(PointerMotionKind::Relative) => "relative",
                        Some(PointerMotionKind::Absolute) => "absolute",
                        None => "moves nothing, not counted",
                    }
                );
            }
        }
        InputEvent::DeviceRemoved { device } => {
            data.input_devices.retain(|d| d != device);
        }
        _ => return,
    }
    data.pointer_devices = count_pointer_devices(&data.input_devices);
}

fn libinput_pointer_kind(device: &Device) -> Option<PointerMotionKind> {
    pointer_motion_kind(
        device.has_capability(DeviceCapability::Pointer),
        device.config_accel_is_available(),
        device.config_calibration_has_matrix(),
    )
}

fn count_pointer_devices(devices: &[Device]) -> PointerDevices {
    let mut counts = PointerDevices::default();
    for device in devices {
        match libinput_pointer_kind(device) {
            Some(PointerMotionKind::Relative) => counts.relative += 1,
            Some(PointerMotionKind::Absolute) => counts.absolute += 1,
            None => {}
        }
    }
    counts
}

fn take_startup_devices(libinput: &mut Libinput) -> Vec<InputEvent<LibinputInputBackend>> {
    libinput
        .filter_map(|event| match event {
            LibinputEvent::Device(DeviceEvent::Added(added)) => {
                let device = added.device();
                tracing::info!("New device {:?}", device.sysname());
                Some(InputEvent::DeviceAdded { device })
            }
            _ => None,
        })
        .collect()
}

pub fn init_udev(
    event_loop: &mut EventLoop<'static, AsciiWm>,
    data: &mut AsciiWm,
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut session, session_notifier) = LibSeatSession::new()
        .map_err(|e| format!("Failed to create session (are you running from a TTY?): {e}"))?;
    let seat_name = session.seat();
    tracing::info!("Session created on seat: {seat_name}");
    tracing::info!(
        "Backend config: wait_for_frame_completion={}, disable_direct_scanout={}, disable_hardware_cursor={}",
        data.config.backend.wait_for_frame_completion,
        data.config.backend.disable_direct_scanout,
        data.config.backend.disable_hardware_cursor,
    );

    let udev_backend = UdevBackend::new(&seat_name)?;
    let primary_gpu_path = udev::primary_gpu(&seat_name).ok().flatten();
    if let Some(ref p) = primary_gpu_path {
        tracing::info!("System primary GPU: {}", p.display());
    }

    let gpu_paths: Vec<PathBuf> = {
        let mut paths = Vec::new();
        if let Some(ref p) = primary_gpu_path {
            paths.push(p.clone());
        }
        for (_dev_id, path) in udev_backend.device_list() {
            let p = path.to_path_buf();
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
        paths
    };
    tracing::info!("GPU candidates: {gpu_paths:?}");

    if gpu_paths.is_empty() {
        return Err("No GPUs found".into());
    }


    let mut gpu_manager: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>> =
        GpuManager::new(GbmGlesBackend::with_context_priority(ContextPriority::High))
            .map_err(|e| format!("Failed to create GPU manager: {e}"))?;

    let render_only = data.config.backend.gpus == GpuScope::RenderOnly;
    let (gpu_paths, unmatched) = super::gpu_select::order_candidates(
        gpu_paths,
        &data.config.backend.render_gpu,
        super::gpu_select::classify,
    );
    let explicit = data.config.backend.render_gpu != RenderGpu::Auto && unmatched.is_none();
    if let Some(msg) = unmatched {
        tracing::warn!("{msg}");
    }
    let mut primary: Option<OpenedGpu> = None;
    let mut primary_is_explicit = false;
    let mut secondary: Vec<OpenedGpu> = Vec::new();
    let mut software: Option<(usize, bool, OpenedGpu)> = None;
    for (i, path) in gpu_paths.iter().enumerate() {
        if primary.is_some() && render_only {
            break;
        }
        let Some(mut gpu) = open_drm(&mut session, path) else {
            continue;
        };
        if primary.is_none() {
            let explicit_choice = explicit && i == 0;
            if explicit_choice || gpu_has_connected_displays(&gpu.drm) {
                match init_gfx(&mut gpu_manager, gpu.node, &gpu.drm_fd, false) {
                    Ok(gfx) => {
                        tracing::info!(
                            "Primary render GPU: {} (render node {})",
                            gpu.node,
                            gfx.render_node
                        );
                        gpu.gfx = Some(gfx);
                        primary = Some(gpu);
                        primary_is_explicit = explicit_choice;
                        continue;
                    }
                    Err(GfxError::Software) if software.is_none() => {
                        software = Some((secondary.len(), explicit_choice, gpu));
                        continue;
                    }
                    Err(_) => {}
                }
            } else {
                tracing::info!("{}: no connected displays, trying next GPU", path.display());
            }
            if render_only {
                continue;
            }
        }
        tracing::info!("Secondary GPU: {}", path.display());
        secondary.push(gpu);
    }
    if primary.is_none()
        && let Some((_, explicit_choice, mut gpu)) = software.take()
        && let Ok(gfx) = init_gfx(&mut gpu_manager, gpu.node, &gpu.drm_fd, true)
    {
        tracing::warn!(
            "No GPU renders in hardware; rendering in software on {}",
            gpu.node
        );
        gpu.gfx = Some(gfx);
        primary = Some(gpu);
        primary_is_explicit = explicit_choice;
    }
    let Some(primary) = primary else {
        return Err("No GPU with connected displays found (are you running from a TTY?)".into());
    };
    if let Some((_, true, gpu)) = &software {
        tracing::warn!(
            "render_gpu picks {}, which renders only in software; passing it over",
            gpu.node
        );
    }
    if let Some((at, _, gpu)) = software
        && !render_only
    {
        tracing::info!("Secondary GPU: {}", gpu.node);
        secondary.insert(at, gpu);
    }
    let primary_gfx = primary.gfx.as_ref().unwrap();
    let primary_render_node = primary_gfx.render_node;
    let primary_render_formats = primary_gfx.render_formats.clone();

    if primary_is_explicit
        && !gpu_has_connected_displays(&primary.drm)
        && let Some(gpu) = secondary
            .iter_mut()
            .find(|gpu| gpu_has_connected_displays(&gpu.drm))
        && let Ok(gfx) = init_gfx(&mut gpu_manager, gpu.node, &gpu.drm_fd, false)
    {
        gpu.gfx = Some(gfx);
    }
    let mut opened = vec![primary];
    opened.extend(secondary);

    let formats = gpu_manager
        .single_renderer(&primary_render_node)
        .expect("primary renderer available at init")
        .dmabuf_formats();
    let default_feedback = DmabufFeedbackBuilder::new(primary_render_node.dev_id(), formats)
        .build()
        .expect("failed to build dmabuf feedback");
    let (gfx_probe_sender, gfx_probe_channel) = channel::<GfxProbeResult>();
    data.backend = Some(Backend::Udev(Box::new(UdevRenderer {
        gpu_manager,
        primary_render_node,
        primary_kms_node: opened[0].node,
        gfx_probes_in_flight: HashSet::new(),
        gfx_probe_sender,
        default_dmabuf_feedback: default_feedback.clone(),
    })));
    data.render_device = Some(primary_render_node.dev_id());
    data.render_dmabuf_formats = Some(primary_render_formats.iter().copied().collect());
    let dmabuf_global = data
        .dmabuf_state
        .create_global_with_default_feedback::<AsciiWm>(&data.display_handle, &default_feedback);
    data.dmabuf_global = Some(dmabuf_global);

    {
        let mut backend = data.backend.take().unwrap();
        let limit = backend
            .with_renderer(|r| {
                data.render.compile_shaders(r);
                crate::render::max_texture_size(r)
            })
            .expect("primary renderer available at init");
        data.backend = Some(backend);
        if let Some(limit) = limit {
            data.set_texture_limit(limit);
        }
    }

    let libinput_session = LibinputSessionInterface::from(session.clone());
    let mut libinput = Libinput::new_with_udev(libinput_session);
    libinput
        .udev_assign_seat(&seat_name)
        .map_err(|_| "Failed to assign libinput seat")?;
    let startup_devices = take_startup_devices(&mut libinput);
    data.process_input_batch(startup_devices, track_libinput_device);
    let libinput_backend = LibinputBatches {
        source: LibinputInputBackend::new(libinput.clone()),
        resume: None,
    };

    event_loop
        .handle()
        .insert_source(libinput_backend, |batch, _, data| {
            data.process_input_batch(batch, track_libinput_device);
        })?;

    data.session = Some(session);

    event_loop
        .handle()
        .insert_source(session_notifier, move |event, _, data: &mut AsciiWm| {
            match event {
                SessionEvent::PauseSession => {
                    tracing::info!("Session paused (VT switch away)");
                    libinput.suspend();
                    for device in data.udev_devices.values() {
                        device.0.borrow_mut().drm.pause();
                    }
                    for (_, token) in data.estimated_vblank_timers.drain() {
                        data.loop_handle.remove(token);
                    }
                    data.clear_lock_frames();
                    data.confirm_lock_on_session_pause();
                    data.reset_held_input_state();
                }
                SessionEvent::ActivateSession => {
                    tracing::info!("Session resumed (VT switch back)");
                    if libinput.resume().is_err() {
                        tracing::warn!("Failed to resume libinput");
                    }
                    let mut devices: Vec<UdevDevice> = Vec::new();
                    for device in data.udev_devices.values() {
                        let activated = device.0.borrow_mut().drm.activate(false);
                        match activated {
                            Ok(()) => devices.push(device.clone()),
                            Err(e) => tracing::error!("Failed to activate DRM: {e}"),
                        }
                    }
                    if devices.is_empty() {
                        return;
                    }
                    data.frames_pending.clear();
                    data.rejected_flip_retried.clear();
                    data.fence_failures.clear();
                    data.clear_lock_frames();
                    for (_, token) in data.estimated_vblank_timers.drain() {
                        data.loop_handle.remove(token);
                    }
                    data.dpms_off_outputs.clear();
                    data.pending_dpms.clear();
                    asciiwm::protocols::output_power::OutputPowerState::refresh(data);
                    for device in &devices {
                        let mut dev = device.0.borrow_mut();
                        let kms_node = dev.kms_node;
                        let render_node = dev.gfx.as_ref().map(|g| g.render_node);
                        let DeviceData {
                            drm,
                            surfaces,
                            rescan_on_resume,
                            ..
                        } = &mut *dev;
                        let mut changes = Vec::new();
                        if drm.is_atomic() {
                            let ours: Vec<_> = surfaces
                                .iter()
                                .map(|(&crtc, s)| (s.connector, crtc))
                                .collect();
                            changes = match kernel_routes(drm) {
                                Ok(routes) => {
                                    routing_changes(&ours, &routes, |c| connector_name(drm, c))
                                }
                                Err(e) => vec![format!("connectors unreadable ({e})")],
                            };
                        }
                        if changes.is_empty() {
                            for surface in surfaces.values_mut() {
                                let name = surface.output.name();
                                if !data.disabled_outputs.contains_key(&name) {
                                    continue;
                                }
                                if !drm.is_atomic() {
                                    changes.push(format!("{name} is off on a legacy device"));
                                } else if let Err(e) = surface
                                    .compositor
                                    .reset_state()
                                    .and_then(|()| surface.compositor.clear())
                                {
                                    changes.push(format!("{name} would not go dark ({e})"));
                                }
                            }
                        }
                        if !changes.is_empty() {
                            tracing::info!(
                                "Displays changed while away: {}; resetting all outputs",
                                changes.join(", ")
                            );
                            if let Err(e) = drm.reset_state() {
                                tracing::warn!("Failed to reset DRM device state: {e}");
                            }
                        }
                        use smithay::reexports::drm::control::Device as _;
                        for (&crtc, surface) in surfaces.iter_mut() {
                            let gone = |surface: &SurfaceData| {
                                drm.get_connector(surface.connector, false)
                                    .map_or(true, |info| info.state() == connector::State::Disconnected)
                            };
                            if data.disabled_outputs.contains_key(&surface.output.name()) {
                                if gone(surface) {
                                    *rescan_on_resume = true;
                                }
                                data.redraws_needed.remove(&surface.output);
                                continue;
                            }
                            if let Err(e) = surface.compositor.reset_state() {
                                tracing::warn!("Failed to reset DRM surface state: {e}");
                            }
                            let _ = surface.compositor.frame_submitted();
                            surface.scanout_refused = false;
                            if let Some(ramp) = surface.pending_gamma_change.take() {
                                if apply_gamma(surface, drm, crtc, ramp.as_deref()).is_none() {
                                    tracing::warn!(
                                        "failed to re-apply gamma on session resume for crtc {crtc:?}"
                                    );
                                }
                            } else if let Some(gp) = &mut surface.gamma_props
                                && gp.has_previous_blob()
                            {
                                if gp.restore_gamma(drm).is_none() {
                                    tracing::warn!(
                                        "failed to restore gamma on session resume for crtc {crtc:?}"
                                    );
                                }
                            }
                            if gone(surface) {
                                *rescan_on_resume = true;
                                data.redraws_needed.insert(surface.output.clone());
                            } else if let Some(render_node) = render_node {
                                let cross_gpu = cross_gpu_frame(data, render_node);
                                render_frame(
                                    data,
                                    surface,
                                    (kms_node, crtc),
                                    render_node,
                                    cross_gpu,
                                );
                            }
                        }
                        let rescan = std::mem::take(&mut dev.rescan_on_resume);
                        drop(dev);
                        if rescan {
                            scan_device_connectors(data, device);
                        }
                    }
                }
            }
        })?;

    event_loop
        .handle()
        .insert_source(gfx_probe_channel, move |event, _, data: &mut AsciiWm| {
            let ChannelEvent::Msg(GfxProbeResult { node, gfx }) = event else {
                return;
            };
            let Some(Backend::Udev(udev)) = data.backend.as_mut() else {
                return;
            };
            udev.gfx_probes_in_flight.remove(&node);
            let Some(device) = data.udev_devices.get(&node).cloned() else {
                tracing::debug!("gfx probe finished for a now-removed device {node}");
                return;
            };
            match gfx {
                Ok(probed) => {
                    let Some(Backend::Udev(udev)) = data.backend.as_mut() else {
                        return;
                    };
                    if let Some(ready) = register_gfx(&mut udev.gpu_manager, node, probed) {
                        device.0.borrow_mut().gfx = Some(ready);
                    }
                }
                Err(GfxError::Software) if !is_primary_device(data, node) => {
                    tracing::warn!("{node}: renders only in software; its displays stay dark");
                    device.0.borrow_mut().software_only = true;
                }
                Err(_) => {}
            }
            scan_device_connectors(data, &device);
        })?;

    let udev_dispatcher = Dispatcher::new(
        udev_backend,
        move |event: UdevEvent, _, data: &mut AsciiWm| match event {
            UdevEvent::Changed { device_id } => {
                let Ok(node) = DrmNode::from_dev_id(device_id) else {
                    return;
                };
                let Some(device) = data.udev_devices.get(&node).cloned() else {
                    tracing::debug!("udev change for unknown device {device_id:?}");
                    return;
                };
                tracing::debug!("Udev device changed: {device_id:?}");
                if !scan_device_connectors(data, &device) && !is_primary_device(data, node) {
                    reinit_device_surfaces(data, &device);
                }
            }
            UdevEvent::Added { device_id, path } => {
                let Ok(node) = DrmNode::from_dev_id(device_id) else {
                    return;
                };
                if data.udev_devices.contains_key(&node) {
                    return;
                }
                tracing::info!("Udev device added: {}", path.display());
                gpu_added(data, &path);
            }
            UdevEvent::Removed { device_id } => {
                let Ok(node) = DrmNode::from_dev_id(device_id) else {
                    return;
                };
                gpu_removed(data, node);
            }
        },
    );
    event_loop.handle().register_dispatcher(udev_dispatcher)?;

    for gpu in opened {
        attach_gpu(data, gpu);
    }

    let total_surfaces: usize = data
        .udev_devices
        .values()
        .map(|d| d.0.borrow().surfaces.len())
        .sum();
    if total_surfaces == 0 {
        return Err("No GPU with connected displays found (are you running from a TTY?)".into());
    }

    Ok(())
}

struct OpenedGpu {
    node: DrmNode,
    drm: DrmDevice,
    drm_notifier: DrmDeviceNotifier,
    drm_fd: DrmDeviceFd,
    gfx: Option<DeviceGfx>,
}

fn open_drm(session: &mut LibSeatSession, path: &Path) -> Option<OpenedGpu> {
    let open_flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;

    let node = match DrmNode::from_path(path) {
        Ok(n) => n,
        Err(e) => {
            tracing::debug!("{}: not a DRM node ({e}), skipping", path.display());
            return None;
        }
    };
    if node.ty() != NodeType::Primary {
        tracing::debug!("{}: not a primary node, skipping", path.display());
        return None;
    }

    let fd = match session.open(path, open_flags) {
        Ok(fd) => fd,
        Err(e) => {
            tracing::warn!("{}: failed to open ({e})", path.display());
            return None;
        }
    };
    let drm_fd = DrmDeviceFd::new(DeviceFd::from(fd));

    let (drm, drm_notifier) = match DrmDevice::new(drm_fd.clone(), true) {
        Ok(pair) => pair,
        Err(e) => {
            tracing::warn!("{}: failed to create DRM device ({e})", path.display());
            return None;
        }
    };

    Some(OpenedGpu {
        node,
        drm,
        drm_notifier,
        drm_fd,
        gfx: None,
    })
}

enum GfxError {
    Software,
    Failed,
}

fn init_gfx(
    gpu_manager: &mut GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    node: DrmNode,
    drm_fd: &DrmDeviceFd,
    allow_software: bool,
) -> Result<DeviceGfx, GfxError> {
    let gbm = probe_gfx(node, drm_fd, allow_software)?;
    register_gfx(gpu_manager, node, gbm).ok_or(GfxError::Failed)
}

fn probe_gfx(
    node: DrmNode,
    drm_fd: &DrmDeviceFd,
    allow_software: bool,
) -> Result<DeviceGfx, GfxError> {
    let gbm = match GbmDevice::new(drm_fd.clone()) {
        Ok(g) => g,
        Err(e) => {
            tracing::warn!("{node}: failed to create GBM device ({e})");
            return Err(GfxError::Failed);
        }
    };

    let egl_display = match unsafe { EGLDisplay::new(gbm.clone()) } {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!("{node}: failed to create EGL display ({e})");
            return Err(GfxError::Failed);
        }
    };
    let software = EGLDevice::device_for_display(&egl_display).is_ok_and(|d| d.is_software());
    if !allow_software && software {
        tracing::debug!("{node}: software EGL device, skipping");
        return Err(GfxError::Software);
    }
    let egl_context = match EGLContext::new_with_priority(&egl_display, ContextPriority::High) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("{}: failed to create EGL context ({e})", node);
            return Err(GfxError::Failed);
        }
    };
    let render_formats: Vec<Format> = egl_context
        .dmabuf_render_formats()
        .iter()
        .copied()
        .filter(|f| {
            let is_ccs = matches!(
                f.modifier,
                Modifier::I915_y_tiled_ccs
                    | Modifier::I915_y_tiled_gen12_rc_ccs
                    | Modifier::I915_y_tiled_gen12_mc_ccs
                    | Modifier::Unrecognized(0x100000000000005)
                    | Modifier::Unrecognized(0x100000000000008)
                    | Modifier::Unrecognized(0x10000000000000a)
                    | Modifier::Unrecognized(0x10000000000000b)
                    | Modifier::Unrecognized(0x10000000000000c)
            );
            !is_ccs
        })
        .collect();
    let render_node = EGLDevice::device_for_display(&egl_display)
        .ok()
        .and_then(|d| d.try_get_render_node().ok().flatten())
        .or_else(|| node.node_with_type(NodeType::Render).and_then(|n| n.ok()))
        .unwrap_or_else(|| {
            tracing::warn!(
                "could not resolve a DRM render node; falling back to KMS node {node:?} \
                 — capture clients may misbehave"
            );
            node
        });
    let scanout_node = (!software).then_some(render_node);

    drop(egl_context);

    Ok(DeviceGfx {
        gbm,
        render_node,
        scanout_node,
        render_formats,
    })
}

fn register_gfx(
    gpu_manager: &mut GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    node: DrmNode,
    gfx: DeviceGfx,
) -> Option<DeviceGfx> {
    if let Err(e) = gpu_manager
        .as_mut()
        .add_node(gfx.render_node, gfx.gbm.clone())
    {
        tracing::warn!("{node}: failed to add render node to GPU manager ({e})");
        return None;
    }
    if let Err(e) = gpu_manager.single_renderer(&gfx.render_node) {
        tracing::warn!(
            "{node}: GLES renderer unavailable on {} ({e:?})",
            gfx.render_node
        );
        gpu_manager.as_mut().remove_node(&gfx.render_node);
        let _ = gpu_manager.devices();
        return None;
    }
    Some(gfx)
}

fn attach_gpu(data: &mut AsciiWm, gpu: OpenedGpu) {
    let OpenedGpu {
        node,
        drm,
        drm_notifier,
        drm_fd,
        gfx,
    } = gpu;

    log_drm_connectors(&drm);

    let device = UdevDevice(Rc::new(RefCell::new(DeviceData {
        kms_node: node,
        drm,
        drm_fd,
        gfx,
        drm_scanner: DrmScanner::new(),
        scan_retries: 0,
        software_only: false,
        surfaces: HashMap::new(),
        drm_token: None,
        rescan_on_resume: false,
    })));

    let device_for_drm = device.clone();
    let token =
        data.loop_handle
            .insert_source(drm_notifier, move |event, meta, data: &mut AsciiWm| {
                let mut dev = device_for_drm.0.borrow_mut();
                let kms_node = dev.kms_node;
                let Some(render_node) = dev.gfx.as_ref().map(|g| g.render_node) else {
                    return;
                };
                match event {
                    DrmEvent::VBlank(crtc) => {
                        let key: CrtcKey = (kms_node, crtc);
                        let own_outputs = dev.surfaces.len();
                        let Some(surface) = dev.surfaces.get_mut(&crtc) else {
                            return;
                        };
                        match surface.compositor.frame_submitted() {
                            Ok(Some(mut feedback)) => {
                                deliver_presentation(&mut feedback, &surface.output, meta.as_ref());
                            }
                            Ok(None) => {}
                            Err(e) => tracing::warn!("frame_submitted error: {e:?}"),
                        }
                        data.frames_pending.remove(&key);
                        if data.lock_frame_queued.remove(&key) {
                            data.lock_frame_on_screen.insert(key);
                            data.stop_awaiting_lock_frame(&surface.output);
                        } else {
                            data.lock_frame_on_screen.remove(&key);
                        }
                        if let Some(token) = data.estimated_vblank_timers.remove(&key) {
                            data.loop_handle.remove(token);
                        }
                        if data.dpms_off_outputs.contains(&surface.output)
                            || data.disabled_outputs.contains_key(&surface.output.name())
                        {
                            data.redraws_needed.remove(&surface.output);
                        } else if data.redraws_needed.contains(&surface.output) {
                            let shared_staging =
                                shares_staging_buffer(data, kms_node, render_node, own_outputs);
                            render_frame(
                                data,
                                surface,
                                (kms_node, crtc),
                                render_node,
                                shared_staging,
                            );
                        }
                    }
                    DrmEvent::Error(err) => {
                        tracing::error!("DRM error: {err}");
                    }
                }
            });
    match token {
        Ok(token) => device.0.borrow_mut().drm_token = Some(token),
        Err(e) => tracing::error!("Failed to register DRM event source for {node}: {e}"),
    }

    data.udev_devices.insert(node, device.clone());
    scan_device_connectors(data, &device);
}

fn scan_device_connectors(data: &mut AsciiWm, device: &UdevDevice) -> bool {
    let mut saw_connector_event = false;
    {
        let mut dev = device.0.borrow_mut();
        if !dev.drm.is_active() {
            tracing::debug!(
                "Display change while the session is paused; scanning connectors when it resumes"
            );
            dev.rescan_on_resume = true;
            return false;
        }
        let DeviceData {
            kms_node,
            ref mut drm_scanner,
            ref mut scan_retries,
            ref mut software_only,
            ref mut drm,
            ref drm_fd,
            ref mut gfx,
            ref mut surfaces,
            ..
        } = *dev;
        let scan_result = match drm_scanner.scan_connectors(&*drm) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("Failed to scan connectors: {e}");
                return false;
            }
        };
        let mut retry = false;
        let mut saved = None;
        for scan_event in scan_result {
            saw_connector_event = true;
            let modes_changed = matches!(scan_event, DrmScanEvent::Changed { .. });
            match scan_event {
                DrmScanEvent::Connected {
                    connector,
                    crtc: Some(crtc),
                }
                | DrmScanEvent::Changed {
                    connector,
                    crtc: Some(crtc),
                } => {
                    if let Some(surface) = surfaces.get(&crtc) {
                        let mode = surface.compositor.pending_mode();
                        if !data.disabled_outputs.contains_key(&surface.output.name())
                            && modes_changed
                            && !mode.mode_type().contains(control::ModeTypeFlags::USERDEF)
                            && !connector.modes().is_empty()
                            && !connector
                                .modes()
                                .iter()
                                .any(|m| m.size() == mode.size() && m.vrefresh() == mode.vrefresh())
                        {
                            tracing::warn!(
                                "Output {}-{}: its mode list changed and does not offer the \
                                 mode in use ({}x{}@{}Hz)",
                                connector.interface().as_str(),
                                connector.interface_id(),
                                mode.size().0,
                                mode.size().1,
                                mode.vrefresh(),
                            );
                        }
                        continue;
                    }
                    tracing::info!(
                        "Connector {}: {}-{} (CRTC {:?})",
                        if modes_changed {
                            "modes changed"
                        } else {
                            "connected"
                        },
                        connector.interface().as_str(),
                        connector.interface_id(),
                        crtc,
                    );
                    if gfx.is_none() {
                        if *software_only {
                            continue;
                        }
                        let Some(Backend::Udev(udev)) = data.backend.as_mut() else {
                            continue;
                        };
                        if !udev.gfx_probes_in_flight.contains(&kms_node) {
                            udev.gfx_probes_in_flight.insert(kms_node);
                            let sender = udev.gfx_probe_sender.clone();
                            let probe_drm_fd = drm_fd.clone();
                            std::thread::spawn(move || {
                                let gfx = probe_gfx(kms_node, &probe_drm_fd, false);
                                let _ = sender.send(GfxProbeResult {
                                    node: kms_node,
                                    gfx,
                                });
                            });
                        }
                        retry = true;
                        continue;
                    }
                    let Some(DeviceGfx {
                        gbm,
                        render_node,
                        scanout_node,
                        render_formats,
                    }) = gfx.as_ref()
                    else {
                        tracing::warn!("{kms_node}: graphics init failed for this connector");
                        retry = true;
                        continue;
                    };
                    let render_node = *render_node;
                    let dh = data.display_handle.clone();
                    let saved = saved.get_or_insert_with(|| data.saved_camera_state());
                    if let Some(sd) = create_surface(
                        drm,
                        gbm,
                        render_formats,
                        *scanout_node,
                        kms_node,
                        &connector,
                        crtc,
                        &dh,
                        data,
                    ) {
                        surfaces.insert(crtc, sd);
                        let new_output = surfaces[&crtc].output.clone();
                        data.output_connected(&new_output, saved);
                        data.active_outputs.insert(new_output);
                        let own_outputs = surfaces.len();
                        let surface = surfaces.get_mut(&crtc).unwrap();
                        let shared_staging =
                            shares_staging_buffer(data, kms_node, render_node, own_outputs);
                        render_frame(data, surface, (kms_node, crtc), render_node, shared_staging);
                        *scan_retries = 0;
                    } else {
                        retry = true;
                    }
                }
                DrmScanEvent::Connected {
                    connector,
                    crtc: None,
                } => {
                    tracing::warn!(
                        "Connector {}-{} has no available CRTC",
                        connector.interface().as_str(),
                        connector.interface_id()
                    );
                }
                DrmScanEvent::Disconnected {
                    crtc: Some(crtc), ..
                } => {
                    tracing::info!("Hotplug: CRTC {crtc:?} disconnected");
                    *software_only = false;
                    if let Some(surface) = surfaces.remove(&crtc) {
                        teardown_output(data, surface);
                    }
                    let key: CrtcKey = (kms_node, crtc);
                    data.frames_pending.remove(&key);
                    data.rejected_flip_retried.remove(&key);
                    data.fence_failures.remove(&key);
                    data.forget_lock_frame(key);
                    if let Some(token) = data.estimated_vblank_timers.remove(&key) {
                        data.loop_handle.remove(token);
                    }
                }
                _ => {}
            }
        }
        if surfaces.is_empty()
            && let Some(released) = gfx.as_ref().map(|g| g.render_node)
            && let Some(Backend::Udev(udev)) = data.backend.as_mut()
            && released != udev.primary_render_node
        {
            let shared = data
                .udev_devices
                .values()
                .filter(|d| !Rc::ptr_eq(&d.0, &device.0))
                .any(|d| {
                    d.0.borrow()
                        .gfx
                        .as_ref()
                        .is_some_and(|g| g.render_node == released)
                });
            if !shared {
                tracing::info!("{kms_node}: no outputs left, releasing render node {released}");
                udev.gpu_manager.as_mut().remove_node(&released);
                let _ = udev.gpu_manager.devices();
            }
            *gfx = None;
        }
        if retry && *scan_retries < 5 && !is_primary_device(data, kms_node) {
            *scan_retries += 1;
            *drm_scanner = DrmScanner::new();
            let device = device.clone();
            let timer = Timer::from_duration(Duration::from_secs(3));
            let _ = data
                .loop_handle
                .insert_source(timer, move |_, _, data: &mut AsciiWm| {
                    let alive = data
                        .udev_devices
                        .values()
                        .any(|d| Rc::ptr_eq(&d.0, &device.0));
                    if alive {
                        scan_device_connectors(data, &device);
                    }
                    TimeoutAction::Drop
                });
        }
    }
    let head_state = collect_all_head_states(data);
    asciiwm::protocols::output_management::notify_changes::<AsciiWm>(
        &mut data.output_management_state,
        head_state,
    );
    saw_connector_event
}

fn is_primary_device(data: &AsciiWm, kms_node: DrmNode) -> bool {
    matches!(&data.backend, Some(Backend::Udev(udev)) if udev.primary_kms_node == kms_node)
}

fn reinit_device_surfaces(data: &mut AsciiWm, device: &UdevDevice) {
    let mut dev = device.0.borrow_mut();
    let DeviceData { drm, surfaces, .. } = &mut *dev;
    if !drm.is_active() || surfaces.is_empty() {
        return;
    }
    tracing::info!("DRM device changed without a connector change; re-initialising output state");
    for surface in surfaces.values_mut() {
        reset_surface_state(surface);
        surface.frame_failures = 0;
        data.redraws_needed.insert(surface.output.clone());
    }
}

fn gpu_added(data: &mut AsciiWm, path: &Path) {
    if !matches!(data.backend, Some(Backend::Udev(_)))
        || data.config.backend.gpus == GpuScope::RenderOnly
    {
        return;
    }
    let Some(session) = data.session.as_mut() else {
        return;
    };
    let Some(gpu) = open_drm(session, path) else {
        return;
    };
    attach_gpu(data, gpu);
}

fn gpu_removed(data: &mut AsciiWm, node: DrmNode) {
    let Some(device) = data.udev_devices.remove(&node) else {
        tracing::debug!("udev removal for unknown device {node}");
        return;
    };
    tracing::info!("GPU removed: {node}");

    let (surfaces, token, render_node) = {
        let mut dev = device.0.borrow_mut();
        let surfaces: Vec<(crtc::Handle, SurfaceData)> = dev.surfaces.drain().collect();
        let render_node = dev.gfx.as_ref().map(|g| g.render_node);
        (surfaces, dev.drm_token.take(), render_node)
    };
    if let Some(token) = token {
        data.loop_handle.remove(token);
    }

    for (crtc, surface) in surfaces {
        let key: CrtcKey = (node, crtc);
        data.frames_pending.remove(&key);
        data.fence_failures.remove(&key);
        data.forget_lock_frame(key);
        if let Some(t) = data.estimated_vblank_timers.remove(&key) {
            data.loop_handle.remove(t);
        }
        teardown_output(data, surface);
    }

    let render_node_still_used = render_node.is_none_or(|rn| {
        data.udev_devices.values().any(|d| {
            d.0.borrow()
                .gfx
                .as_ref()
                .is_some_and(|g| g.render_node == rn)
        })
    });
    if let Some(Backend::Udev(udev)) = data.backend.as_mut()
        && let Some(render_node) = render_node
        && !render_node_still_used
    {
        if render_node == udev.primary_render_node {
            tracing::error!(
                "Primary render GPU {render_node} removed — rendering is unavailable \
                 until restart"
            );
            if let Some(global) = data.dmabuf_global.take() {
                data.dmabuf_state
                    .disable_global::<AsciiWm>(&data.display_handle, &global);
                let timer = Timer::from_duration(Duration::from_secs(10));
                let _ = data
                    .loop_handle
                    .insert_source(timer, move |_, _, data: &mut AsciiWm| {
                        let dh = data.display_handle.clone();
                        data.dmabuf_state.destroy_global::<AsciiWm>(&dh, global);
                        TimeoutAction::Drop
                    });
            }
            data.render_device = None;
            data.render_dmabuf_formats = None;
            for device in data.udev_devices.values() {
                for surface in device.0.borrow_mut().surfaces.values_mut() {
                    surface.dmabuf_feedback = None;
                }
            }
        }
        udev.gpu_manager.as_mut().remove_node(&render_node);
        let _ = udev.gpu_manager.devices();
    }

    let head_state = collect_all_head_states(data);
    asciiwm::protocols::output_management::notify_changes::<AsciiWm>(
        &mut data.output_management_state,
        head_state,
    );
}

fn gpu_has_connected_displays(drm: &DrmDevice) -> bool {
    use smithay::reexports::drm::control::Device as ControlDevice;
    let Ok(res) = ControlDevice::resource_handles(drm) else {
        return false;
    };
    res.connectors().iter().any(|&handle| {
        ControlDevice::get_connector(drm, handle, true)
            .is_ok_and(|c| c.state() == connector::State::Connected)
    })
}

struct KernelRoute {
    connector: connector::Handle,
    crtc: io::Result<Option<crtc::Handle>>,
}

fn kernel_routes(drm: &DrmDevice) -> io::Result<Vec<KernelRoute>> {
    use smithay::reexports::drm::control::Device as ControlDevice;
    let res = ControlDevice::resource_handles(drm)?;
    Ok(res
        .connectors()
        .iter()
        .map(|&connector| KernelRoute {
            connector,
            crtc: connector_crtc(drm, connector),
        })
        .collect())
}

fn connector_crtc(
    drm: &DrmDevice,
    connector: connector::Handle,
) -> io::Result<Option<crtc::Handle>> {
    use smithay::reexports::drm::control::Device as ControlDevice;
    for (&prop, &raw) in &ControlDevice::get_properties(drm, connector)? {
        let info = ControlDevice::get_property(drm, prop)?;
        if info.name() == c"CRTC_ID" {
            if let control::property::Value::CRTC(crtc) = info.value_type().convert_value(raw) {
                return Ok(crtc);
            }
            break;
        }
    }
    Err(io::Error::other("no CRTC_ID property"))
}

fn connector_name(drm: &DrmDevice, connector: connector::Handle) -> String {
    use smithay::reexports::drm::control::Device as ControlDevice;
    match ControlDevice::get_connector(drm, connector, false) {
        Ok(info) => format!("{}-{}", info.interface().as_str(), info.interface_id()),
        Err(_) => format!("{connector:?}"),
    }
}

fn routing_changes(
    ours: &[(connector::Handle, crtc::Handle)],
    kernel: &[KernelRoute],
    name: impl Fn(connector::Handle) -> String,
) -> Vec<String> {
    kernel
        .iter()
        .filter_map(|route| match &route.crtc {
            Err(e) => Some(format!("{} unreadable ({e})", name(route.connector))),
            Ok(None) => None,
            Ok(Some(c)) => match ours.iter().find(|(conn, _)| *conn == route.connector) {
                Some((_, x)) if x == c => None,
                Some((_, x)) => Some(format!("{} on {c:?}, ours on {x:?}", name(route.connector))),
                None => Some(format!("{} on {c:?}, not ours", name(route.connector))),
            },
        })
        .collect()
}

fn log_drm_connectors(drm: &DrmDevice) {
    use smithay::reexports::drm::control::Device as ControlDevice;
    let Ok(res) = ControlDevice::resource_handles(drm) else {
        return;
    };
    tracing::info!(
        "DRM resources: {} connectors, {} CRTCs, {} encoders",
        res.connectors().len(),
        res.crtcs().len(),
        res.encoders().len(),
    );
    for &handle in res.connectors() {
        if let Ok(info) = ControlDevice::get_connector(drm, handle, true) {
            tracing::info!(
                "  connector {}-{}: state={:?}, modes={}",
                info.interface().as_str(),
                info.interface_id(),
                info.state(),
                info.modes().len(),
            );
        }
    }
}

fn pick_max_mode(modes: &[control::Mode]) -> Option<control::Mode> {
    modes
        .iter()
        .max_by_key(|m| {
            let (w, h) = m.size();
            (w as u64 * h as u64, m.vrefresh() as u64)
        })
        .copied()
}

fn pick_preferred_mode(modes: &[control::Mode]) -> Option<control::Mode> {
    if let Some(preferred) = modes
        .iter()
        .find(|m| m.mode_type().contains(control::ModeTypeFlags::PREFERRED))
    {
        return Some(*preferred);
    }
    pick_max_mode(modes)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ModeSource {
    Edid,
    SynthesizedCvt,
}

pub(crate) fn pick_mode_for_config(
    modes: &[control::Mode],
    config: &ConfigOutputMode,
    connector_name: &str,
) -> Option<(control::Mode, ModeSource)> {
    match config {
        ConfigOutputMode::Preferred => pick_preferred_mode(modes).map(|m| (m, ModeSource::Edid)),
        ConfigOutputMode::Max => pick_max_mode(modes).map(|m| (m, ModeSource::Edid)),
        ConfigOutputMode::Size(w, h) => {
            let matched = modes
                .iter()
                .filter(|m| m.size() == (*w as u16, *h as u16))
                .max_by_key(|m| m.vrefresh() as u64);
            if matched.is_none() {
                tracing::warn!("No mode matching {w}x{h}, falling back to preferred");
            }
            matched
                .copied()
                .map(|m| (m, ModeSource::Edid))
                .or_else(|| pick_preferred_mode(modes).map(|m| (m, ModeSource::Edid)))
        }
        ConfigOutputMode::SizeRefresh(w, h, hz) => {
            if let Some(m) = modes
                .iter()
                .find(|m| m.size() == (*w as u16, *h as u16) && m.vrefresh() == *hz)
            {
                return Some((*m, ModeSource::Edid));
            }
            tracing::warn!(
                "Output {connector_name}: mode {w}x{h}@{hz}Hz not in EDID, synthesizing CVT modeline"
            );
            match cvt::synth_cvt(*w as u16, *h as u16, *hz) {
                Ok(raw) => Some((control::Mode::from(raw), ModeSource::SynthesizedCvt)),
                Err(e) => {
                    tracing::error!(
                        "Output {connector_name}: CVT synthesis failed ({e}), falling back to preferred"
                    );
                    pick_preferred_mode(modes).map(|m| (m, ModeSource::Edid))
                }
            }
        }
    }
}

fn resolve_pending_mode(
    intent: &crate::state::ModeIntent,
    connector: &connector::Info,
    connector_name: &str,
) -> Option<control::Mode> {
    match intent {
        crate::state::ModeIntent::EdidIndex(idx) => connector.modes().get(*idx).copied(),
        crate::state::ModeIntent::Custom { w, h, refresh_mhz } => {
            let hz = (*refresh_mhz / 1000) as u32;
            if let Some(m) = connector
                .modes()
                .iter()
                .find(|m| m.size() == (*w as u16, *h as u16) && m.vrefresh() == hz)
            {
                return Some(*m);
            }
            match cvt::synth_cvt(*w as u16, *h as u16, hz) {
                Ok(raw) => Some(control::Mode::from(raw)),
                Err(e) => {
                    tracing::error!(
                        "Output {connector_name}: CVT synthesis failed ({e}) for {w}x{h}@{hz}Hz"
                    );
                    None
                }
            }
        }
        crate::state::ModeIntent::Preferred => pick_preferred_mode(connector.modes()),
        crate::state::ModeIntent::Max => pick_max_mode(connector.modes()),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_compositor(
    output: &Output,
    drm: &mut DrmDevice,
    gbm: &GbmDevice<DrmDeviceFd>,
    render_formats: &[Format],
    scanout_node: Option<DrmNode>,
    drm_surface: smithay::backend::drm::DrmSurface,
    crtc: crtc::Handle,
    mode: control::Mode,
    connector: connector::Handle,
) -> Option<GbmDrmCompositor> {
    let allocator = GbmAllocator::new(
        gbm.clone(),
        GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
    );
    match DrmCompositor::new(
        output,
        drm_surface,
        None,
        allocator.clone(),
        GbmFramebufferExporter::new(gbm.clone(), scanout_node.into()),
        SUPPORTED_COLOR_FORMATS.iter().copied(),
        render_formats.iter().copied(),
        drm.cursor_size(),
        Some(gbm.clone()),
    ) {
        Ok(c) => Some(c),
        Err(e) => {
            tracing::warn!("DrmCompositor failed ({e:?}), retrying with implicit modifier");

            let fallback_surface = match drm.create_surface(crtc, mode, &[connector]) {
                Ok(s) => s,
                Err(e2) => {
                    tracing::error!("Failed to recreate DRM surface: {e2}");
                    return None;
                }
            };
            let fallback_formats: Vec<Format> = render_formats
                .iter()
                .copied()
                .filter(|f| f.modifier == Modifier::Invalid)
                .collect();

            match DrmCompositor::new(
                output,
                fallback_surface,
                None,
                allocator,
                GbmFramebufferExporter::new(gbm.clone(), scanout_node.into()),
                SUPPORTED_COLOR_FORMATS.iter().copied(),
                fallback_formats,
                drm.cursor_size(),
                Some(gbm.clone()),
            ) {
                Ok(c) => Some(c),
                Err(e2) => {
                    tracing::error!("DrmCompositor failed even with implicit modifier: {e2:?}");
                    None
                }
            }
        }
    }
}

fn surface_dmabuf_feedback_for(
    state: &mut AsciiWm,
    compositor: &GbmDrmCompositor,
    scanout_node: Option<DrmNode>,
    kms_node: DrmNode,
    connector_name: &str,
) -> Option<SurfaceDmabufFeedback> {
    let scanout_node = scanout_node?;
    let Some(Backend::Udev(udev)) = state.backend.as_mut() else {
        return None;
    };
    let primary_render_node = udev.primary_render_node;
    let Ok(renderer) = udev.gpu_manager.single_renderer(&primary_render_node) else {
        return None;
    };
    let primary_formats = renderer.dmabuf_formats();
    drop(renderer);
    match surface_dmabuf_feedback(
        compositor,
        &udev.default_dmabuf_feedback,
        primary_formats,
        primary_render_node,
        scanout_node,
        kms_node,
    ) {
        Ok(f) => Some(f),
        Err(e) => {
            tracing::warn!("Failed to build dmabuf feedback for {connector_name}: {e}");
            None
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn create_surface(
    drm: &mut DrmDevice,
    gbm: &GbmDevice<DrmDeviceFd>,
    render_formats: &[Format],
    scanout_node: Option<DrmNode>,
    kms_node: DrmNode,
    connector: &connector::Info,
    crtc: crtc::Handle,
    dh: &smithay::reexports::wayland_server::DisplayHandle,
    state: &mut AsciiWm,
) -> Option<SurfaceData> {
    let connector_name = format!(
        "{}-{}",
        connector.interface().as_str(),
        connector.interface_id()
    );

    let output_cfg = state.config.output_config(&connector_name);

    let config_mode = output_cfg
        .map(|c| &c.mode)
        .unwrap_or(&ConfigOutputMode::Preferred);
    let Some((mode, mode_source)) =
        pick_mode_for_config(connector.modes(), config_mode, &connector_name)
    else {
        tracing::warn!("Output {connector_name}: reports no modes");
        return None;
    };
    tracing::info!(
        "Output {connector_name}: mode {}x{}@{}Hz ({:?})",
        mode.size().0,
        mode.size().1,
        mode.vrefresh(),
        mode_source,
    );

    let (drm_surface, mode) = match drm.create_surface(crtc, mode, &[connector.handle()]) {
        Ok(s) => (s, mode),
        Err(e) if mode_source == ModeSource::SynthesizedCvt => {
            tracing::error!(
                "Output {connector_name}: synthesized CVT mode rejected by kernel ({e}), falling back to preferred"
            );
            let Some(fallback) = pick_preferred_mode(connector.modes()) else {
                tracing::warn!("Output {connector_name}: reports no modes to fall back to");
                return None;
            };
            match drm.create_surface(crtc, fallback, &[connector.handle()]) {
                Ok(s) => (s, fallback),
                Err(e2) => {
                    tracing::error!("FAILED: drm.create_surface (preferred fallback): {e2}");
                    return None;
                }
            }
        }
        Err(e) => {
            tracing::error!("FAILED: drm.create_surface: {e}");
            return None;
        }
    };

    let (phys_w, phys_h) = connector.size().unwrap_or((0, 0));
    let edid = connector_display_info(drm, connector.handle());
    let make = edid
        .as_ref()
        .and_then(|i| i.make())
        .unwrap_or_else(|| "Unknown".to_string());
    let model = edid
        .as_ref()
        .and_then(|i| i.model())
        .unwrap_or_else(|| connector_name.clone());
    let serial_number = edid.as_ref().and_then(|i| i.serial()).unwrap_or_default();
    let output = Output::new(
        connector_name.clone(),
        PhysicalProperties {
            size: (phys_w as i32, phys_h as i32).into(),
            subpixel: convert_subpixel(connector.subpixel()),
            make,
            model,
            serial_number,
        },
    );

    let output_mode = Mode {
        size: (mode.size().0 as i32, mode.size().1 as i32).into(),
        refresh: (mode.vrefresh() * 1000) as i32,
    };
    let scale = smithay::output::Scale::Fractional(state.connect_scale(&output, output_mode));
    let transform = output_cfg
        .and_then(|c| c.transform)
        .unwrap_or(Transform::Normal);
    output.change_current_state(Some(output_mode), Some(transform), Some(scale), None);
    output.set_preferred(output_mode);

    let compositor = build_compositor(
        &output,
        drm,
        gbm,
        render_formats,
        scanout_node,
        drm_surface,
        crtc,
        mode,
        connector.handle(),
    )?;

    let gamma_props = GammaProps::new(drm, crtc);
    if gamma_props.is_none() {
        tracing::info!(
            "GAMMA_LUT atomic property unavailable on CRTC {crtc:?} — falling back to legacy \
             drmModeCrtcSetGamma ioctl. Driver may not expose GAMMA_LUT/GAMMA_LUT_SIZE properties."
        );
    }

    let dmabuf_feedback =
        surface_dmabuf_feedback_for(state, &compositor, scanout_node, kms_node, &connector_name);

    let global = output.create_global::<AsciiWm>(dh);
    state.output_globals.insert(output.name(), global);
    let mut surface = SurfaceData {
        compositor,
        output,
        connector: connector.handle(),
        gamma_props,
        pending_gamma_change: None,
        dmabuf_feedback,
        frame_failures: 0,
        rebuild_requested: false,
        last_rebuild_at: None,
        direct_scanout: false,
        scanout_refused: false,
    };
    reset_gamma(&mut surface, drm, crtc);
    Some(surface)
}

fn connector_display_info(
    drm: &impl control::Device,
    connector: connector::Handle,
) -> Option<libdisplay_info::info::Info> {
    let props = drm.get_properties(connector).ok()?;
    let (info, value) = props
        .into_iter()
        .filter_map(|(handle, value)| Some((drm.get_property(handle).ok()?, value)))
        .find(|(info, _)| info.name().to_str() == Ok("EDID"))?;
    let blob = info.value_type().convert_value(value).as_blob()?;
    let edid = drm.get_property_blob(blob).ok()?;
    libdisplay_info::info::Info::parse_edid(&edid).ok()
}

fn reset_gamma(surface: &mut SurfaceData, drm: &DrmDevice, crtc: crtc::Handle) {
    use smithay::reexports::drm::control::Device as _;
    let has_lut = surface.gamma_props.is_some()
        || drm.get_crtc(crtc).is_ok_and(|info| info.gamma_length() > 0);
    if has_lut && apply_gamma(surface, drm, crtc, None).is_none() {
        tracing::debug!("Output {}: could not reset gamma", surface.output.name());
    }
}

fn teardown_output(data: &mut AsciiWm, surface: SurfaceData) {
    let SurfaceData { output, .. } = surface;
    let name = output.name();
    if data.disabled_outputs.remove(&name).is_some() {
        data.pending_mode_changes.remove(&name);
        return;
    }

    let is_last = data.space.outputs().count() <= 1;
    data.output_disconnected(&output, is_last);
    if let Some(global) = data.output_globals.remove(&name) {
        data.remove_output_global(global);
    }
    data.active_outputs.remove(&output);
}

const FENCE_WAIT_BUDGET: Duration = Duration::from_secs(2);

const FENCE_WAIT_SUSPECT: Duration = Duration::from_millis(250);

const FENCE_WAIT_WEDGED: Duration = Duration::from_millis(50);

const FENCE_REPROBE_INTERVAL: u32 = 8;

static UNKNOWN_FENCE_SEEN: Once = Once::new();

fn wait_for_fence(data: &mut AsciiWm, key: CrtcKey, sync: &SyncPoint, output: &Output) {
    let Some(fence) = sync.get::<EGLFence>() else {
        if sync.contains_fence() {
            UNKNOWN_FENCE_SEEN.call_once(|| {
                tracing::warn!(
                    "render fence on {} is not an EGL fence — waiting on it unbounded, which \
                     a wedged GPU can turn into a session that needs a power cycle",
                    output.name()
                );
            });
            let _ = sync.wait();
        }
        return;
    };
    let failures = data.fence_failures.get(&key).copied().unwrap_or(0);
    let budget = match failures {
        0 => FENCE_WAIT_BUDGET,
        n if n == 1 || n % FENCE_REPROBE_INTERVAL == 0 => FENCE_WAIT_SUSPECT,
        _ => FENCE_WAIT_WEDGED,
    };
    let failed = match fence.client_wait(Some(budget), true) {
        Ok(true) => false,
        Ok(false) => {
            report_fence_failure(
                output,
                &format!("still unsignalled after {budget:?}"),
                failures == 0,
            );
            true
        }
        Err(err) => {
            report_fence_failure(output, &format!("wait failed: {err}"), failures == 0);
            true
        }
    };
    if failed {
        data.fence_failures.insert(key, failures + 1);
    } else {
        data.fence_failures.remove(&key);
    }
}

fn report_fence_failure(output: &Output, what: &str, first: bool) {
    if !first {
        tracing::debug!("render fence on {}: {what}", output.name());
        return;
    }
    tracing::warn!(
        "render fence on {}: {what}. Flipping without it — the GPU is not \
         completing work, so expect missing or corrupt frames.",
        output.name()
    );
}

fn reset_surface_state(surface: &mut SurfaceData) {
    tracing::info!(
        "output {}: re-initialising surface state",
        surface.output.name()
    );
    if let Err(e) = surface.compositor.reset_state() {
        tracing::warn!(
            "output {}: failed to reset DRM surface state: {e}",
            surface.output.name()
        );
    }
    surface.compositor.reset_buffers();
}

fn on_frame_failure(data: &mut AsciiWm, surface: &mut SurfaceData) {
    surface.frame_failures = surface.frame_failures.saturating_add(1);
    match frame_recovery(surface.frame_failures) {
        FrameRecovery::KeepTrying => {}
        FrameRecovery::ResetState => reset_surface_state(surface),
        FrameRecovery::Rebuild => {
            let now = data.start_time.elapsed();
            if surface
                .last_rebuild_at
                .is_none_or(|last| now.saturating_sub(last) >= REBUILD_RETRY_INTERVAL)
            {
                tracing::warn!(
                    "output {}: commits still failing after a state reset; rebuilding the surface",
                    surface.output.name()
                );
                surface.rebuild_requested = true;
                surface.last_rebuild_at = Some(now);
            } else {
                surface.frame_failures = 0;
                return;
            }
        }
    }
    data.redraws_needed.insert(surface.output.clone());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameRecovery {
    KeepTrying,
    ResetState,
    Rebuild,
}

fn frame_recovery(consecutive_failures: u8) -> FrameRecovery {
    match consecutive_failures {
        STALE_SURFACE_FAILURES => FrameRecovery::ResetState,
        REBUILD_SURFACE_FAILURES => FrameRecovery::Rebuild,
        _ => FrameRecovery::KeepTrying,
    }
}

#[allow(clippy::too_many_arguments)]
fn rebuild_surface_compositor(
    data: &mut AsciiWm,
    drm: &mut DrmDevice,
    gbm: &GbmDevice<DrmDeviceFd>,
    render_formats: &[Format],
    scanout_node: Option<DrmNode>,
    kms_node: DrmNode,
    crtc: crtc::Handle,
    surface: &mut SurfaceData,
) -> bool {
    use smithay::reexports::drm::control::Device as _;

    let name = surface.output.name();
    let Ok(connector) = drm.get_connector(surface.connector, false) else {
        tracing::warn!("cannot rebuild {name}: connector no longer exists");
        return false;
    };
    if connector.state() != connector::State::Connected {
        tracing::warn!("cannot rebuild {name}: connector disconnected");
        return false;
    }

    let mode = surface.compositor.pending_mode();
    let drm_surface = match drm.create_surface(crtc, mode, &[connector.handle()]) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("cannot rebuild {name}: failed to create DRM surface: {e}");
            return false;
        }
    };
    let Some(compositor) = build_compositor(
        &surface.output,
        drm,
        gbm,
        render_formats,
        scanout_node,
        drm_surface,
        crtc,
        mode,
        connector.handle(),
    ) else {
        tracing::warn!("cannot rebuild {name}: failed to build compositor");
        return false;
    };

    tracing::info!("output {name}: surface rebuilt");
    surface.compositor = compositor;
    surface.frame_failures = 0;
    surface.rebuild_requested = false;
    surface.direct_scanout = false;
    surface.dmabuf_feedback =
        surface_dmabuf_feedback_for(data, &surface.compositor, scanout_node, kms_node, &name);

    if let Some(ramp) = surface.pending_gamma_change.take() {
        if apply_gamma(surface, drm, crtc, ramp.as_deref()).is_none() {
            tracing::warn!("failed to re-apply gamma after rebuilding {name}");
        }
    } else if let Some(gp) = &mut surface.gamma_props
        && gp.has_previous_blob()
        && gp.restore_gamma(drm).is_none()
    {
        tracing::warn!("failed to restore gamma after rebuilding {name}");
    }

    data.frames_pending.remove(&(kms_node, crtc));
    data.redraws_needed.insert(surface.output.clone());
    true
}

fn cross_gpu_frame(data: &AsciiWm, render_node: DrmNode) -> bool {
    matches!(
        data.backend.as_ref(),
        Some(Backend::Udev(udev)) if udev.primary_render_node != render_node
    )
}

fn shares_staging_buffer(
    data: &AsciiWm,
    kms_node: DrmNode,
    render_node: DrmNode,
    own_outputs: usize,
) -> bool {
    if !cross_gpu_frame(data, render_node) {
        return false;
    }
    let others: usize = data
        .udev_devices
        .iter()
        .filter(|(node, _)| **node != kms_node)
        .map(|(_, device)| {
            let dev = device.0.borrow();
            match dev.gfx.as_ref() {
                Some(gfx) if gfx.render_node == render_node => dev.surfaces.len(),
                _ => 0,
            }
        })
        .sum();
    own_outputs + others > 1
}

fn render_frame(
    data: &mut AsciiWm,
    surface: &mut SurfaceData,
    key: CrtcKey,
    render_node: DrmNode,
    shared_staging: bool,
) {
    render_frame_inner(data, surface, key, render_node, shared_staging);
    set_frame_cross_gpu(data, false);
}

fn set_frame_cross_gpu(data: &mut AsciiWm, cross_gpu: bool) {
    data.render.frame_is_cross_gpu = cross_gpu;
    crate::render::CROSS_GPU_FRAME.set(cross_gpu);
}

fn render_frame_inner(
    data: &mut AsciiWm,
    surface: &mut SurfaceData,
    key: CrtcKey,
    render_node: DrmNode,
    shared_staging: bool,
) {
    #[cfg(feature = "profile-with-tracy")]
    let _span = tracy_client::span!("udev::render_frame");

    let output = surface.output.clone();
    let output = &output;

    #[cfg(feature = "profile-with-tracy")]
    {
        static COMMITS_PLOT: std::sync::OnceLock<tracy_client::PlotName> =
            std::sync::OnceLock::new();
        let commits = COMMITS_PLOT
            .get_or_init(|| tracy_client::PlotName::new_leak("frame.commits".to_string()));
        if let Some(client) = tracy_client::Client::running() {
            client.plot(*commits, data.commits_since_render as f64);
        }
    }
    data.commits_since_render = 0;

    if data.disabled_outputs.contains_key(&output.name()) {
        data.redraws_needed.remove(output);
        return;
    }
    data.redraws_needed.remove(output);

    data.display_handle.flush_clients().ok();

    let (camera_moved, zoom_changed, bg_animated) =
        crate::render::prepare_background_frame(data, output, std::time::Instant::now());

    if camera_moved || zoom_changed {
        surface.compositor.reset_buffer_ages();
    }

    if bg_animated && !data.session_lock.renders_lock_frame() {
        let focused = data.focus_root_window();
        let has_transparent = data
            .stage
            .windows()
            .filter_map(|w| w.client())
            .any(|w| data.effective_opacity_of(w, focused.as_ref()) < 1.0);
        if has_transparent {
            surface.compositor.reset_buffer_ages();
        }
    }

    let on_primary_device = is_primary_device(data, key.0);

    let mut backend = data.backend.take().unwrap();
    let Backend::Udev(udev) = &mut backend else {
        data.backend = Some(backend);
        return;
    };
    set_frame_cross_gpu(data, render_node != udev.primary_render_node);
    let renderer = if render_node == udev.primary_render_node {
        udev.gpu_manager.single_renderer(&udev.primary_render_node)
    } else {
        udev.gpu_manager.renderer(
            &udev.primary_render_node,
            &render_node,
            surface.compositor.format(),
        )
    };
    let mut renderer = match renderer {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("Failed to acquire renderer for {render_node}: {e:?}");
            data.backend = Some(backend);
            queue_estimated_vblank_timer(data, output, key);
            return;
        }
    };

    let cursor_alpha = if data.active_output().as_ref() == Some(output) {
        1.0
    } else if data.is_output_fullscreen(output)
        || data.is_fullscreen()
        || data.session_lock.is_locked()
    {
        0.0
    } else {
        data.config.inactive_cursor_opacity as f32
    };
    #[cfg(feature = "profile-with-tracy")]
    let _cursor_span = tracy_client::span!("udev::build_cursor_elements");
    let (cursor_camera, cursor_zoom) = {
        let os = crate::state::output_state(output);
        (os.camera, os.zoom)
    };
    let cursor_elements = crate::render::build_cursor_elements(
        data,
        &mut renderer,
        output,
        cursor_camera,
        cursor_zoom,
        output.current_scale().fractional_scale(),
        cursor_alpha,
    );
    #[cfg(feature = "profile-with-tracy")]
    drop(_cursor_span);
    let lock_frame = data.session_lock.renders_lock_frame();
    let elements = crate::render::compose_frame(data, &mut renderer, output, cursor_elements);

    let conceals_canvas = data.fullscreen_conceals_canvas(output);
    if !conceals_canvas {
        surface.scanout_refused = false;
    }
    let fullscreen_window_drawn = !data.visually_fullscreen_windows_on(output).is_empty();
    let overlay_layer_mapped = smithay::desktop::layer_map_for_output(output)
        .layers_on(smithay::wayland::shell::wlr_layer::Layer::Overlay)
        .any(crate::state::layer_is_mapped);
    let modeset_pending = surface.compositor.surface().commit_pending();
    let mut frame_flags = primary_plane_flags(
        data.config.backend.disable_direct_scanout,
        conceals_canvas,
        fullscreen_window_drawn,
        overlay_layer_mapped,
        lock_frame,
        surface.scanout_refused,
        modeset_pending,
    );
    if cursor_alpha >= 1.0 && !data.config.backend.disable_hardware_cursor {
        frame_flags |= FrameFlags::ALLOW_CURSOR_PLANE_SCANOUT;
    }

    #[cfg(feature = "profile-with-tracy")]
    let _composite_span = tracy_client::span!("udev::compositor_render_frame");
    let render_result = surface.compositor.render_frame(
        &mut renderer,
        &elements,
        [0.0f32, 0.0, 0.0, 1.0],
        frame_flags,
    );
    #[cfg(feature = "profile-with-tracy")]
    drop(_composite_span);

    if let Ok(ref rr) = render_result
        && (rr.needs_sync() || data.config.backend.wait_for_frame_completion || shared_staging)
        && let PrimaryPlaneElement::Swapchain(ref element) = rr.primary_element
    {
        tracing::debug!(
            "Fence wait: needs_sync={}, force={}, shared_staging={}, has_fence={}",
            rr.needs_sync(),
            data.config.backend.wait_for_frame_completion,
            shared_staging,
            element.sync.contains_fence(),
        );
        wait_for_fence(data, key, &element.sync, output);
    }

    match render_result {
        Ok(render_result) => {
            let client_buffer_on_primary = matches!(
                render_result.primary_element,
                PrimaryPlaneElement::Element(_)
            );
            crate::render::update_primary_scanout_output(data, output, &render_result.states);
            if !modeset_pending && let Some(surface_feedback) = surface.dmabuf_feedback.as_ref() {
                crate::render::send_dmabuf_feedbacks(
                    data,
                    output,
                    surface_feedback,
                    &render_result.states,
                );
            }
            let feedback =
                crate::render::take_presentation_feedback(data, output, &render_result.states);
            let queue_result = {
                #[cfg(feature = "profile-with-tracy")]
                let _span = tracy_client::span!("udev::queue_frame");
                surface.compositor.queue_frame(feedback)
            };
            match queue_result {
                Ok(()) => {
                    surface.frame_failures = 0;
                    surface.direct_scanout = client_buffer_on_primary;
                    data.frames_pending.insert(key);
                    data.rejected_flip_retried.remove(&key);
                    if lock_frame {
                        data.lock_frame_queued.insert(key);
                    } else {
                        data.lock_frame_queued.remove(&key);
                    }
                }
                Err(FrameError::EmptyFrame) => {
                    surface.direct_scanout = client_buffer_on_primary;
                    if lock_frame && data.lock_frame_on_screen.contains(&key) {
                        data.stop_awaiting_lock_frame(output);
                    }
                    queue_estimated_vblank_timer(data, output, key);
                }
                Err(e) => {
                    tracing::warn!("Failed to queue frame: {e:?}");
                    surface.direct_scanout = false;
                    if client_buffer_on_primary {
                        surface.scanout_refused = true;
                        tracing::warn!(
                            "output {}: the kernel refused a client buffer on the primary plane; \
                             its fullscreen window is composited from here on",
                            output.name()
                        );
                        data.redraws_needed.insert(output.clone());
                    }
                    if flip_rejected(&e) {
                        drop(render_result);
                        surface.compositor.reset_buffer_ages();
                        if data.rejected_flip_retried.insert(key) {
                            data.redraws_needed.insert(output.clone());
                        }
                    }
                    retry_dropped_lock_frame(data, output);
                    queue_estimated_vblank_timer(data, output, key);
                    if !on_primary_device {
                        on_frame_failure(data, surface);
                    }
                }
            }
        }
        Err(e) => {
            tracing::warn!("Render frame error: {e:?}");
            surface.direct_scanout = false;
            retry_dropped_lock_frame(data, output);
            queue_estimated_vblank_timer(data, output, key);
            if !on_primary_device {
                on_frame_failure(data, surface);
            }
        }
    }

    #[cfg(feature = "profile-with-tracy")]
    let _captures_span = tracy_client::span!("udev::captures");
    if data.render.frame_is_cross_gpu {
        crate::render::promote_output_captures(data, output, &elements);
        drop(elements);
        drop(renderer);
        let work = crate::render::capture_work_pending(data, output);
        if work.output || work.toplevel {
            set_frame_cross_gpu(data, false);
            match udev.gpu_manager.single_renderer(&udev.primary_render_node) {
                Ok(mut primary) => {
                    if work.output {
                        let cursor = crate::render::build_cursor_elements(
                            data,
                            &mut primary,
                            output,
                            cursor_camera,
                            cursor_zoom,
                            output.current_scale().fractional_scale(),
                            cursor_alpha,
                        );
                        let elements =
                            crate::render::compose_frame(data, &mut primary, output, cursor);
                        crate::render::render_screencopy(data, &mut primary, output, &elements);
                        crate::render::render_capture_frames(data, &mut primary, output, &elements);
                    }
                    crate::render::render_toplevel_captures(data, &mut primary, output);
                }
                Err(e) => tracing::warn!("Capture skipped, primary renderer unavailable: {e:?}"),
            }
        }
    } else {
        run_captures(data, &mut renderer, output, &elements);
        drop(elements);
        drop(renderer);
    }
    #[cfg(feature = "profile-with-tracy")]
    drop(_captures_span);

    data.backend = Some(backend);
    finish_frame(data, output);

    #[cfg(feature = "profile-with-tracy")]
    {
        drop(_span);
        tracy_client::Client::running().map(|c| c.frame_mark());
    }
}

fn run_captures<R: crate::render::AsciiRenderer>(
    data: &mut AsciiWm,
    renderer: &mut R,
    output: &Output,
    elements: &[crate::render::OutputRenderElements<R>],
) where
    crate::render::OutputRenderElements<R>: smithay::backend::renderer::element::RenderElement<R>,
{
    crate::render::render_screencopy(data, renderer, output, elements);
    crate::render::promote_output_captures(data, output, elements);
    crate::render::render_capture_frames(data, renderer, output, elements);
    crate::render::render_toplevel_captures(data, renderer, output);
}

fn finish_frame(data: &mut AsciiWm, output: &Output) {
    {
        let (camera, zoom) = data.world_view(output);
        let mut os = crate::state::output_state(output);
        os.last_rendered_camera = camera;
        os.last_rendered_zoom = zoom;
    }
    data.write_state_file_if_dirty();

    #[cfg(feature = "profile-with-tracy")]
    let _post_span = tracy_client::span!("udev::post_render");
    crate::render::post_render(data, output);
    data.display_handle.flush_clients().ok();
    #[cfg(feature = "profile-with-tracy")]
    drop(_post_span);
}

fn deliver_presentation(
    feedback: &mut smithay::desktop::utils::OutputPresentationFeedback,
    output: &Output,
    meta: Option<&smithay::backend::drm::DrmEventMetadata>,
) {
    use smithay::backend::drm::DrmEventTime as DrmTime;
    use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback;
    use smithay::wayland::presentation::Refresh;

    let Some(meta) = meta else {
        feedback.discarded();
        return;
    };

    let refresh_picos = output
        .current_mode()
        .map(|m| (1_000_000_000_000u64 / (m.refresh.max(1) as u64)) as u32)
        .unwrap_or(0);
    let refresh = Refresh::Fixed(Duration::from_nanos(refresh_picos as u64));

    let flags = wp_presentation_feedback::Kind::Vsync
        | wp_presentation_feedback::Kind::HwClock
        | wp_presentation_feedback::Kind::HwCompletion;

    match meta.time {
        DrmTime::Monotonic(time) => {
            feedback.presented::<_, smithay::utils::Monotonic>(
                time,
                refresh,
                meta.sequence as u64,
                flags,
            );
        }
        DrmTime::Realtime(_) => {
            feedback.discarded();
        }
    }
}

fn retry_dropped_lock_frame(data: &mut AsciiWm, output: &Output) {
    if data.is_awaiting_lock_frame(output) {
        data.redraws_needed.insert(output.clone());
    }
}

fn is_einval(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::InvalidInput
}

fn flip_rejected<A, B, F>(e: &FrameError<A, B, F>) -> bool
where
    A: std::error::Error + Send + Sync + 'static,
    B: std::error::Error + Send + Sync + 'static,
    F: std::error::Error + Send + Sync + 'static,
{
    match e {
        FrameError::DrmError(DrmError::TestFailed(_)) => true,
        FrameError::DrmError(DrmError::Access(a)) => is_einval(&a.source),
        _ => false,
    }
}

fn primary_plane_flags(
    disabled: bool,
    fullscreen_conceals_canvas: bool,
    fullscreen_window_drawn: bool,
    overlay_layer_mapped: bool,
    lock_frame: bool,
    refused: bool,
    modeset_pending: bool,
) -> FrameFlags {
    if !disabled
        && fullscreen_conceals_canvas
        && fullscreen_window_drawn
        && !overlay_layer_mapped
        && !lock_frame
        && !refused
        && !modeset_pending
    {
        FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY
    } else {
        FrameFlags::empty()
    }
}

fn queue_estimated_vblank_timer(data: &mut AsciiWm, output: &Output, key: CrtcKey) {
    if data.estimated_vblank_timers.contains_key(&key) {
        return;
    }
    let timer = Timer::from_duration(crate::state::output_refresh_interval(output));
    match data
        .loop_handle
        .insert_source(timer, move |_, _, data: &mut AsciiWm| {
            data.estimated_vblank_timers.remove(&key);
            TimeoutAction::Drop
        }) {
        Ok(tok) => {
            data.estimated_vblank_timers.insert(key, tok);
        }
        Err(e) => tracing::warn!("Failed to insert estimated VBlank timer: {e:?}"),
    }
}

use asciiwm::protocols::output_management::{ModeInfo, OutputHeadState};

fn apply_pending_mode_changes(
    drm: &DrmDevice,
    surfaces: &mut HashMap<crtc::Handle, SurfaceData>,
    data: &mut AsciiWm,
    pending: HashMap<String, crate::state::ModeIntent>,
) -> HashMap<String, crate::state::ModeIntent> {
    use smithay::reexports::drm::control::Device as ControlDevice;

    let mut unclaimed = HashMap::new();
    for (name, intent) in pending {
        let Some((_, surface)) = surfaces.iter_mut().find(|(_, s)| s.output.name() == name) else {
            unclaimed.insert(name, intent);
            continue;
        };

        let connector = match ControlDevice::get_connector(drm, surface.connector, false) {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("Mode change for '{name}': get_connector failed: {e}");
                continue;
            }
        };

        let Some(mode) = resolve_pending_mode(&intent, &connector, &name) else {
            tracing::error!("Mode change for '{name}': could not resolve intent {intent:?}");
            continue;
        };

        let new_smithay_mode = Mode {
            size: (mode.size().0 as i32, mode.size().1 as i32).into(),
            refresh: (mode.vrefresh() * 1000) as i32,
        };

        if matches!(
            intent,
            crate::state::ModeIntent::Preferred | crate::state::ModeIntent::Max
        ) && surface.output.current_mode() == Some(new_smithay_mode)
        {
            tracing::debug!("Mode change for '{name}': already at requested mode, skipping");
            continue;
        }

        match surface.compositor.use_mode(mode) {
            Ok(_) => {
                data.mode_landed(&surface.output, new_smithay_mode);
                tracing::info!(
                    "Mode change applied to '{name}': {}x{}@{}Hz",
                    mode.size().0,
                    mode.size().1,
                    mode.vrefresh(),
                );
            }
            Err(e) => {
                tracing::error!("Mode change rejected by kernel for '{name}': {e:?}");
                data.output_config_dirty = true;
            }
        }
    }
    unclaimed
}

fn collect_all_head_states(data: &AsciiWm) -> HashMap<String, OutputHeadState> {
    let mut head_state = HashMap::new();
    for device in data.udev_devices.values() {
        let dev = device.0.borrow();
        head_state.extend(collect_output_state_from_surfaces(
            data,
            &dev.surfaces,
            &dev.drm,
        ));
    }
    head_state
}

fn collect_output_state_from_surfaces(
    data: &AsciiWm,
    surfaces: &HashMap<crtc::Handle, SurfaceData>,
    drm: &DrmDevice,
) -> HashMap<String, OutputHeadState> {
    use smithay::reexports::drm::control::Device as ControlDevice;
    let mut result = HashMap::new();
    for surface in surfaces.values() {
        let modes: Vec<ModeInfo> = match ControlDevice::get_connector(drm, surface.connector, false)
        {
            Ok(info) => info
                .modes()
                .iter()
                .map(|m| ModeInfo {
                    width: m.size().0 as i32,
                    height: m.size().1 as i32,
                    refresh: (m.vrefresh() as i32) * 1000,
                    preferred: m.mode_type().contains(control::ModeTypeFlags::PREFERRED),
                })
                .collect(),
            Err(_) => vec![],
        };
        result.insert(
            surface.output.name(),
            data.output_head_state(&surface.output, modes),
        );
    }
    result
}

fn convert_subpixel(sp: connector::SubPixel) -> Subpixel {
    match sp {
        connector::SubPixel::Unknown => Subpixel::Unknown,
        connector::SubPixel::HorizontalRgb => Subpixel::HorizontalRgb,
        connector::SubPixel::HorizontalBgr => Subpixel::HorizontalBgr,
        connector::SubPixel::VerticalRgb => Subpixel::VerticalRgb,
        connector::SubPixel::VerticalBgr => Subpixel::VerticalBgr,
        connector::SubPixel::None => Subpixel::None,
        _ => Subpixel::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay::reexports::calloop::generic::Generic;
    use std::cell::Cell;
    use std::collections::VecDeque;
    use std::io::Write;
    use std::num::NonZeroU32;
    use std::os::unix::net::UnixStream;

    #[test]
    fn only_einval_is_einval() {
        let errno = io::Error::from_raw_os_error;
        assert!(is_einval(&errno(libc::EINVAL)));
        assert!(!is_einval(&errno(libc::EACCES)));
        assert!(!is_einval(&errno(libc::EBUSY)));
    }

    #[test]
    fn a_failed_test_commit_is_a_rejection_but_an_empty_frame_or_paused_device_is_not() {
        let rejected = flip_rejected::<io::Error, io::Error, io::Error>;
        let crtc = crtc::Handle::from(NonZeroU32::new(1).unwrap());

        assert!(rejected(&FrameError::DrmError(DrmError::TestFailed(crtc))));
        assert!(!rejected(&FrameError::EmptyFrame));
        assert!(!rejected(&FrameError::DrmError(DrmError::DeviceInactive)));
    }

    #[test]
    fn only_a_concealing_fullscreen_window_with_nothing_against_it_may_scan_out() {
        let allowed =
            FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY;
        let none = FrameFlags::empty();
        let table = [
            ((false, true, true, false, false, false, false), allowed),
            ((true, true, true, false, false, false, false), none),
            ((false, false, true, false, false, false, false), none),
            ((false, true, false, false, false, false, false), none),
            ((false, true, true, true, false, false, false), none),
            ((false, true, true, false, true, false, false), none),
            ((false, true, true, false, false, true, false), none),
            ((false, true, true, false, false, false, true), none),
        ];
        for (inputs, flags) in table {
            let (disabled, conceals, drawn, overlay, lock_frame, refused, modeset) = inputs;
            assert_eq!(
                primary_plane_flags(
                    disabled, conceals, drawn, overlay, lock_frame, refused, modeset
                ),
                flags,
                "{inputs:?}"
            );
        }
    }

    fn conn(n: u32) -> connector::Handle {
        connector::Handle::from(NonZeroU32::new(n).unwrap())
    }

    fn crtc_h(n: u32) -> crtc::Handle {
        crtc::Handle::from(NonZeroU32::new(n).unwrap())
    }

    fn route(connector: u32, crtc: Option<u32>) -> KernelRoute {
        KernelRoute {
            connector: conn(connector),
            crtc: Ok(crtc.map(crtc_h)),
        }
    }

    fn ours_ab() -> Vec<(connector::Handle, crtc::Handle)> {
        vec![(conn(1), crtc_h(1)), (conn(2), crtc_h(2))]
    }

    fn should_reset(ours: &[(connector::Handle, crtc::Handle)], kernel: &[KernelRoute]) -> bool {
        !routing_changes(ours, kernel, |c| format!("{c:?}")).is_empty()
    }

    #[test]
    fn an_identical_routing_needs_no_reset() {
        let kernel = [route(1, Some(1)), route(2, Some(2))];
        assert!(!should_reset(&ours_ab(), &kernel));
    }

    #[test]
    fn a_swapped_routing_needs_a_reset() {
        let kernel = [route(1, Some(2)), route(2, Some(1))];
        assert!(should_reset(&ours_ab(), &kernel));
    }

    #[test]
    fn an_output_moved_to_a_third_crtc_needs_a_reset() {
        let kernel = [route(1, Some(3)), route(2, Some(2))];
        assert!(should_reset(&ours_ab(), &kernel));
    }

    #[test]
    fn two_connectors_cloned_on_one_crtc_need_a_reset() {
        let kernel = [route(1, Some(1)), route(2, Some(1))];
        assert!(should_reset(&ours_ab(), &kernel));
    }

    #[test]
    fn a_routed_connector_we_do_not_drive_resets() {
        let kernel = [route(1, Some(1)), route(2, Some(2)), route(3, Some(3))];
        assert!(should_reset(&ours_ab(), &kernel));
    }

    #[test]
    fn an_all_unrouted_kernel_needs_no_reset() {
        let kernel = [route(1, None), route(2, None), route(3, None)];
        assert!(!should_reset(&ours_ab(), &kernel));
    }

    #[test]
    fn a_kernel_routing_that_is_a_subset_of_ours_needs_no_reset() {
        let kernel = [route(1, Some(1)), route(2, None)];
        assert!(!should_reset(&ours_ab(), &kernel));
    }

    #[test]
    fn without_surfaces_any_routed_connector_needs_a_reset() {
        assert!(should_reset(&[], &[route(1, Some(1))]));
    }

    #[test]
    fn without_surfaces_an_unrouted_kernel_needs_no_reset() {
        assert!(!should_reset(&[], &[route(1, None), route(2, None)]));
    }

    #[test]
    fn an_unreadable_connector_needs_a_reset() {
        let unreadable = KernelRoute {
            connector: conn(2),
            crtc: Err(io::Error::from_raw_os_error(libc::EIO)),
        };
        let kernel = [route(1, Some(1)), unreadable];
        assert!(should_reset(&ours_ab(), &kernel));
    }

    #[test]
    fn a_reset_description_names_the_offending_connector() {
        let kernel = [route(1, Some(1)), route(2, Some(1))];
        let changes = routing_changes(&ours_ab(), &kernel, |c| format!("DP-{}", u32::from(c)));
        assert!(changes.iter().any(|c| c.contains("DP-2")));
        assert!(!changes.iter().any(|c| c.contains("DP-1")));
    }

    struct FakeLibinput {
        fd: Generic<UnixStream>,
        queue: Rc<RefCell<VecDeque<u32>>>,
        chatty: Rc<Cell<bool>>,
        passes: Rc<Cell<usize>>,
    }

    impl EventSource for FakeLibinput {
        type Event = u32;
        type Metadata = ();
        type Ret = ();
        type Error = io::Error;

        fn process_events<F>(
            &mut self,
            readiness: Readiness,
            token: Token,
            mut callback: F,
        ) -> io::Result<PostAction>
        where
            F: FnMut(Self::Event, &mut Self::Metadata) -> Self::Ret,
        {
            let mut ours = false;
            self.fd.process_events(readiness, token, |_, _| {
                ours = true;
                Ok(PostAction::Continue)
            })?;
            if !ours {
                return Ok(PostAction::Continue);
            }
            self.passes.set(self.passes.get() + 1);
            if self.chatty.get() {
                self.queue.borrow_mut().push_back(0);
            }
            for event in self.queue.take() {
                callback(event, &mut ());
            }
            Ok(PostAction::Continue)
        }

        fn register(
            &mut self,
            poll: &mut Poll,
            token_factory: &mut TokenFactory,
        ) -> calloop::Result<()> {
            self.fd.register(poll, token_factory)
        }

        fn reregister(
            &mut self,
            poll: &mut Poll,
            token_factory: &mut TokenFactory,
        ) -> calloop::Result<()> {
            self.fd.reregister(poll, token_factory)
        }

        fn unregister(&mut self, poll: &mut Poll) -> calloop::Result<()> {
            self.fd.unregister(poll)
        }
    }

    struct Harness {
        event_loop: EventLoop<'static, Vec<Vec<u32>>>,
        tx: UnixStream,
        queue: Rc<RefCell<VecDeque<u32>>>,
        chatty: Rc<Cell<bool>>,
        passes: Rc<Cell<usize>>,
        batches: Vec<Vec<u32>>,
    }

    impl Harness {
        fn new() -> Self {
            Self::replying(|_| None)
        }

        fn replying(reply: impl Fn(u32) -> Option<u32> + 'static) -> Self {
            let (rx, tx) = UnixStream::pair().unwrap();
            let queue: Rc<RefCell<VecDeque<u32>>> = Rc::default();
            let chatty: Rc<Cell<bool>> = Rc::default();
            let passes: Rc<Cell<usize>> = Rc::default();
            let source = LibinputBatches {
                source: FakeLibinput {
                    fd: Generic::new(rx, calloop::Interest::READ, calloop::Mode::Edge),
                    queue: queue.clone(),
                    chatty: chatty.clone(),
                    passes: passes.clone(),
                },
                resume: None,
            };
            let event_loop = EventLoop::try_new().unwrap();
            let replies = queue.clone();
            event_loop
                .handle()
                .insert_source(source, move |batch, _, batches: &mut Vec<Vec<u32>>| {
                    replies
                        .borrow_mut()
                        .extend(batch.iter().filter_map(|&event| reply(event)));
                    batches.push(batch);
                })
                .unwrap();
            Self {
                event_loop,
                tx,
                queue,
                chatty,
                passes,
                batches: Vec::new(),
            }
        }

        fn wake(&mut self) {
            self.tx.write_all(&[0]).unwrap();
        }

        fn dispatch(&mut self) -> usize {
            self.passes.set(0);
            self.event_loop
                .dispatch(Some(Duration::ZERO), &mut self.batches)
                .unwrap();
            self.passes.get()
        }
    }

    #[test]
    fn one_drain_arrives_as_one_batch_in_order() {
        let mut harness = Harness::new();
        harness.queue.borrow_mut().extend([1, 2, 3]);
        harness.wake();
        harness.dispatch();
        assert_eq!(harness.batches, [vec![1, 2, 3]]);
    }

    #[test]
    fn events_queued_while_handling_a_batch_arrive_in_the_same_dispatch() {
        let mut harness = Harness::replying(|event| (event == 1).then_some(2));
        harness.queue.borrow_mut().push_back(1);
        harness.wake();
        harness.dispatch();
        assert_eq!(harness.batches, [vec![1], vec![2]]);
    }

    #[test]
    fn a_chatty_source_gets_two_passes_per_readiness() {
        let mut harness = Harness::new();
        harness.chatty.set(true);
        harness.wake();
        assert_eq!(harness.dispatch(), 2, "passes in the dispatch");
    }

    #[test]
    fn a_chatty_source_gets_another_turn_without_a_new_readiness() {
        let mut harness = Harness::new();
        harness.chatty.set(true);
        harness.wake();
        harness.dispatch();
        assert_ne!(harness.dispatch(), 0, "passes in the next dispatch");
    }

    #[test]
    fn the_turns_stop_after_an_empty_pass() {
        let mut harness = Harness::new();
        harness.chatty.set(true);
        harness.wake();
        harness.dispatch();
        harness.chatty.set(false);
        let quieted = harness.dispatch();
        let idle = harness.dispatch();
        assert_eq!(
            (quieted, idle),
            (1, 0),
            "passes once the source goes quiet, then in the next dispatch"
        );
    }

    #[test]
    fn recovery_ladder_escalates_once_per_threshold() {
        assert_eq!(frame_recovery(0), FrameRecovery::KeepTrying);
        assert_eq!(
            frame_recovery(STALE_SURFACE_FAILURES - 1),
            FrameRecovery::KeepTrying
        );
        assert_eq!(
            frame_recovery(STALE_SURFACE_FAILURES),
            FrameRecovery::ResetState
        );
        assert_eq!(
            frame_recovery(REBUILD_SURFACE_FAILURES - 1),
            FrameRecovery::KeepTrying
        );
        assert_eq!(
            frame_recovery(REBUILD_SURFACE_FAILURES),
            FrameRecovery::Rebuild
        );
        assert_eq!(frame_recovery(u8::MAX), FrameRecovery::KeepTrying);
    }
}
