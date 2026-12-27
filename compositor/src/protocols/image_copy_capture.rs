use std::sync::Mutex;
use std::time::Duration;

use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::Element;
use smithay::output::{Output, OutputModeSource};
use smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::{
    ext_image_copy_capture_cursor_session_v1, ext_image_copy_capture_frame_v1,
    ext_image_copy_capture_manager_v1, ext_image_copy_capture_session_v1,
};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_shm::Format;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::{Physical, Scale, Size, Transform};
use smithay::wayland::image_capture_source::ImageCaptureSource;

use ext_image_copy_capture_cursor_session_v1::ExtImageCopyCaptureCursorSessionV1;
use ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1;
use ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1;
use ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1;

use super::image_capture_source::SourceKind;

const VERSION: u32 = 1;

#[derive(Debug, Clone)]
pub enum PendingCaptureKind {
    Output(Output),
    Toplevel(WlSurface),
}

pub struct PendingCapture {
    pub frame: ExtImageCopyCaptureFrameV1,
    pub buffer: WlBuffer,
    pub kind: PendingCaptureKind,
    pub paint_cursors: bool,
    pub buffer_size: Size<i32, Physical>,
}

pub struct DueFrame {
    session: ExtImageCopyCaptureSessionV1,
    pub kind: PendingCaptureKind,
    pub paint_cursors: bool,
}

struct SessionData {
    source: SourceKind,
    paint_cursors: bool,
    buffer_size: Size<i32, Physical>,
    has_active_frame: bool,
    stopped: bool,
    waiting_frame: Option<WaitingFrame>,
    has_captured_once: bool,
    last_frame_time: Option<Duration>,
    damage_tracker: Option<OutputDamageTracker>,
}

struct WaitingFrame {
    frame: ExtImageCopyCaptureFrameV1,
    buffer: WlBuffer,
}

pub struct CaptureFrameData {
    pub session: ExtImageCopyCaptureSessionV1,
    buffer: Option<WlBuffer>,
    captured: bool,
}

pub struct ImageCopyCaptureState {
    sessions: Vec<(ExtImageCopyCaptureSessionV1, SessionData)>,
}

pub struct ImageCopyCaptureGlobalData {
    filter: Box<dyn for<'c> Fn(&'c Client) -> bool + Send + Sync>,
}

fn capture_due_in(
    last: Option<Duration>,
    now: Duration,
    min_interval: Option<Duration>,
) -> Option<Duration> {
    match (min_interval, last) {
        (Some(iv), Some(last)) => {
            let due = last.saturating_add(iv).saturating_sub(now);
            (!due.is_zero()).then_some(due)
        }
        _ => None,
    }
}

fn content_changed<E: Element>(
    tracker: &mut Option<OutputDamageTracker>,
    size: Size<i32, Physical>,
    scale: Scale<f64>,
    transform: Transform,
    elements: &[E],
) -> bool {
    let mode = OutputModeSource::Static {
        size,
        scale,
        transform,
    };
    let tracker = match tracker {
        Some(tracker) if *tracker.mode() == mode => tracker,
        slot => slot.insert(OutputDamageTracker::new(size, scale, transform)),
    };
    !matches!(tracker.damage_output(1, elements), Ok((None, _)))
}

impl ImageCopyCaptureState {
    pub fn new<D, F>(display: &DisplayHandle, filter: F) -> Self
    where
        D: GlobalDispatch<ExtImageCopyCaptureManagerV1, ImageCopyCaptureGlobalData>,
        D: Dispatch<ExtImageCopyCaptureManagerV1, ()>,
        D: Dispatch<ExtImageCopyCaptureSessionV1, ()>,
        D: Dispatch<ExtImageCopyCaptureFrameV1, Mutex<CaptureFrameData>>,
        D: Dispatch<ExtImageCopyCaptureCursorSessionV1, ()>,
        D: ImageCopyCaptureHandler,
        D: 'static,
        F: for<'c> Fn(&'c Client) -> bool + Send + Sync + 'static,
    {
        let global_data = ImageCopyCaptureGlobalData {
            filter: Box::new(filter),
        };
        display.create_global::<D, ExtImageCopyCaptureManagerV1, _>(VERSION, global_data);
        Self {
            sessions: Vec::new(),
        }
    }

    pub fn due_output_frames(
        &self,
        output: &Output,
        now: Duration,
        min_interval: Option<Duration>,
    ) -> (Vec<DueFrame>, Option<Duration>) {
        self.due_frames(now, min_interval, |source| match source {
            SourceKind::Output(o) if o == output => Some(PendingCaptureKind::Output(o.clone())),
            _ => None,
        })
    }

    pub fn due_toplevel_frames(
        &self,
        now: Duration,
        min_interval: Option<Duration>,
    ) -> (Vec<DueFrame>, Option<Duration>) {
        self.due_frames(now, min_interval, |source| match source {
            SourceKind::Toplevel { surface, .. } if surface.is_alive() => {
                Some(PendingCaptureKind::Toplevel(surface.clone()))
            }
            _ => None,
        })
    }

    fn due_frames(
        &self,
        now: Duration,
        min_interval: Option<Duration>,
        kind_of: impl Fn(&SourceKind) -> Option<PendingCaptureKind>,
    ) -> (Vec<DueFrame>, Option<Duration>) {
        let mut due = Vec::new();
        let mut retry = None;
        for (session_obj, session) in &self.sessions {
            if session.stopped || session.waiting_frame.is_none() {
                continue;
            }
            let Some(kind) = kind_of(&session.source) else {
                continue;
            };
            if let Some(delay) = capture_due_in(session.last_frame_time, now, min_interval) {
                retry = Some(retry.map_or(delay, |r: Duration| r.min(delay)));
                continue;
            }
            due.push(DueFrame {
                session: session_obj.clone(),
                kind,
                paint_cursors: session.paint_cursors,
            });
        }
        (due, retry)
    }

    pub fn promote_if_changed<E: Element>(
        &mut self,
        due: DueFrame,
        elements: &[E],
        scale: Scale<f64>,
        transform: Transform,
        now: Duration,
    ) -> Option<PendingCapture> {
        let (_, session) = self.sessions.iter_mut().find(|(s, _)| *s == due.session)?;
        if session.waiting_frame.is_none()
            || !content_changed(
                &mut session.damage_tracker,
                session.buffer_size,
                scale,
                transform,
                elements,
            )
        {
            return None;
        }
        let waiting = session.waiting_frame.take()?;
        session.last_frame_time = Some(now);
        Some(PendingCapture {
            frame: waiting.frame,
            buffer: waiting.buffer,
            kind: due.kind,
            paint_cursors: session.paint_cursors,
            buffer_size: session.buffer_size,
        })
    }

    pub fn frame_rendered<E: Element>(
        &mut self,
        frame: &ExtImageCopyCaptureFrameV1,
        elements: &[E],
        scale: Scale<f64>,
        transform: Transform,
    ) {
        if let Some(session) = self.session_of(frame)
            && session.damage_tracker.is_none()
        {
            content_changed(
                &mut session.damage_tracker,
                session.buffer_size,
                scale,
                transform,
                elements,
            );
        }
    }

    pub fn frame_failed(&mut self, frame: &ExtImageCopyCaptureFrameV1) {
        if let Some(session) = self.session_of(frame) {
            session.damage_tracker = None;
        }
    }

    fn session_of(&mut self, frame: &ExtImageCopyCaptureFrameV1) -> Option<&mut SessionData> {
        let session_obj = frame
            .data::<Mutex<CaptureFrameData>>()?
            .lock()
            .ok()?
            .session
            .clone();
        self.sessions
            .iter_mut()
            .find(|(s, _)| *s == session_obj)
            .map(|(_, session)| session)
    }

    pub fn has_parked_toplevel_frame(&self, surface: &WlSurface) -> bool {
        self.sessions.iter().any(|(_, session)| {
            !session.stopped
                && session.waiting_frame.is_some()
                && matches!(&session.source, SourceKind::Toplevel { surface: s, .. } if s == surface)
        })
    }

    pub fn frame_done(&mut self, session_obj: &ExtImageCopyCaptureSessionV1) {
        if let Some((_, session)) = self.sessions.iter_mut().find(|(s, _)| s == session_obj) {
            session.has_active_frame = false;
            session.has_captured_once = true;
        }
    }

    pub fn remove_output(&mut self, output: &Output) {
        self.sessions.retain(|(session_obj, session)| {
            let SourceKind::Output(ref session_output) = session.source else {
                return true;
            };
            if session_output == output {
                if session_obj.is_alive() {
                    session_obj.stopped();
                }
                false
            } else {
                true
            }
        });
    }

    pub fn remove_toplevel(&mut self, surface: &WlSurface) {
        self.sessions.retain(|(session_obj, session)| {
            let SourceKind::Toplevel {
                surface: ref session_surface,
                ..
            } = session.source
            else {
                return true;
            };
            if session_surface == surface {
                if session_obj.is_alive() {
                    session_obj.stopped();
                }
                false
            } else {
                true
            }
        });
    }

    pub fn cleanup(&mut self) {
        self.sessions.retain(|(s, _)| s.is_alive());
    }
}

pub trait ImageCopyCaptureHandler {
    fn image_copy_capture_state(&mut self) -> &mut ImageCopyCaptureState;
    fn capture_frame(&mut self, capture: PendingCapture);

    fn wake_capture(&mut self, kind: &PendingCaptureKind) {
        let _ = kind;
    }

    fn output_capturable(&self, output: &Output) -> bool;

    fn dmabuf_constraints(&self) -> Option<(u64, smithay::backend::allocator::format::FormatSet)> {
        None
    }
}

impl<D> GlobalDispatch<ExtImageCopyCaptureManagerV1, ImageCopyCaptureGlobalData, D>
    for ImageCopyCaptureState
where
    D: GlobalDispatch<ExtImageCopyCaptureManagerV1, ImageCopyCaptureGlobalData>,
    D: Dispatch<ExtImageCopyCaptureManagerV1, ()>,
    D: Dispatch<ExtImageCopyCaptureSessionV1, ()>,
    D: Dispatch<ExtImageCopyCaptureFrameV1, Mutex<CaptureFrameData>>,
    D: Dispatch<ExtImageCopyCaptureCursorSessionV1, ()>,
    D: ImageCopyCaptureHandler,
    D: 'static,
{
    fn bind(
        _state: &mut D,
        _dh: &DisplayHandle,
        _client: &Client,
        manager: New<ExtImageCopyCaptureManagerV1>,
        _global_data: &ImageCopyCaptureGlobalData,
        data_init: &mut DataInit<'_, D>,
    ) {
        data_init.init(manager, ());
    }

    fn can_view(client: Client, global_data: &ImageCopyCaptureGlobalData) -> bool {
        (global_data.filter)(&client)
    }
}

impl<D> Dispatch<ExtImageCopyCaptureManagerV1, (), D> for ImageCopyCaptureState
where
    D: Dispatch<ExtImageCopyCaptureManagerV1, ()>,
    D: Dispatch<ExtImageCopyCaptureSessionV1, ()>,
    D: Dispatch<ExtImageCopyCaptureFrameV1, Mutex<CaptureFrameData>>,
    D: Dispatch<ExtImageCopyCaptureCursorSessionV1, ()>,
    D: ImageCopyCaptureHandler,
    D: 'static,
{
    fn request(
        state: &mut D,
        _client: &Client,
        _manager: &ExtImageCopyCaptureManagerV1,
        request: ext_image_copy_capture_manager_v1::Request,
        _data: &(),
        _display: &DisplayHandle,
        data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            ext_image_copy_capture_manager_v1::Request::CreateSession {
                session,
                source,
                options,
            } => {
                let kind = ImageCaptureSource::from_resource(&source)
                    .and_then(|s| s.user_data().get::<SourceKind>().cloned())
                    .unwrap_or(SourceKind::Destroyed);
                let paint_cursors = options.into_result().is_ok_and(|o| {
                    o.contains(ext_image_copy_capture_manager_v1::Options::PaintCursors)
                });

                let buffer_size = match &kind {
                    SourceKind::Output(output) => output
                        .current_mode()
                        .map(|m| m.size)
                        .unwrap_or((1, 1).into()),
                    SourceKind::Toplevel { initial_size, .. } => *initial_size,
                    SourceKind::Destroyed => (1, 1).into(),
                };

                let dmabuf_info = state.dmabuf_constraints();

                let session_obj = data_init.init(session, ());

                session_obj.buffer_size(buffer_size.w as u32, buffer_size.h as u32);
                session_obj.shm_format(Format::Xrgb8888);
                session_obj.shm_format(Format::Argb8888);

                if let Some((dev_t, formats)) = dmabuf_info {
                    session_obj.dmabuf_device(dev_t.to_ne_bytes().to_vec());

                    let mut by_fourcc: std::collections::BTreeMap<u32, Vec<u64>> =
                        std::collections::BTreeMap::new();
                    for fmt in formats.iter() {
                        by_fourcc
                            .entry(fmt.code as u32)
                            .or_default()
                            .push(u64::from(fmt.modifier));
                    }
                    for (fourcc, mods) in by_fourcc {
                        let mods_bytes: Vec<u8> =
                            mods.iter().flat_map(|m| m.to_ne_bytes()).collect();
                        session_obj.dmabuf_format(fourcc, mods_bytes);
                    }
                }
                session_obj.done();

                let stopped = match &kind {
                    SourceKind::Destroyed => true,
                    SourceKind::Toplevel { surface, .. } => !surface.is_alive(),
                    SourceKind::Output(output) => !state.output_capturable(output),
                };
                if stopped {
                    session_obj.stopped();
                }

                let cap_state = state.image_copy_capture_state();
                cap_state.sessions.push((
                    session_obj,
                    SessionData {
                        source: kind,
                        paint_cursors,
                        buffer_size,
                        has_active_frame: false,
                        stopped,
                        waiting_frame: None,
                        has_captured_once: false,
                        last_frame_time: None,
                        damage_tracker: None,
                    },
                ));
            }
            ext_image_copy_capture_manager_v1::Request::CreatePointerCursorSession {
                session,
                ..
            } => {
                data_init.init(session, ());
            }
            ext_image_copy_capture_manager_v1::Request::Destroy => {}
            _ => unreachable!(),
        }
    }
}

impl<D> Dispatch<ExtImageCopyCaptureSessionV1, (), D> for ImageCopyCaptureState
where
    D: Dispatch<ExtImageCopyCaptureSessionV1, ()>,
    D: Dispatch<ExtImageCopyCaptureFrameV1, Mutex<CaptureFrameData>>,
    D: ImageCopyCaptureHandler,
    D: 'static,
{
    fn request(
        state: &mut D,
        _client: &Client,
        session: &ExtImageCopyCaptureSessionV1,
        request: ext_image_copy_capture_session_v1::Request,
        _data: &(),
        _display: &DisplayHandle,
        data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            ext_image_copy_capture_session_v1::Request::CreateFrame { frame } => {
                let cap_state = state.image_copy_capture_state();
                let session_entry = cap_state.sessions.iter_mut().find(|(s, _)| s == session);

                if let Some((_, session_data)) = session_entry {
                    if session_data.has_active_frame {
                        session.post_error(
                            ext_image_copy_capture_session_v1::Error::DuplicateFrame,
                            "create_frame sent before destroying previous frame",
                        );
                        return;
                    }
                    session_data.has_active_frame = true;
                }

                data_init.init(
                    frame,
                    Mutex::new(CaptureFrameData {
                        session: session.clone(),
                        buffer: None,
                        captured: false,
                    }),
                );
            }
            ext_image_copy_capture_session_v1::Request::Destroy => {
                let cap_state = state.image_copy_capture_state();
                if let Some((_, session_data)) =
                    cap_state.sessions.iter_mut().find(|(s, _)| s == session)
                {
                    session_data.stopped = true;
                    session_data.waiting_frame = None;
                }
            }
            _ => unreachable!(),
        }
    }

    fn destroyed(
        state: &mut D,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        session: &ExtImageCopyCaptureSessionV1,
        _data: &(),
    ) {
        let cap_state = state.image_copy_capture_state();
        cap_state.sessions.retain(|(s, _)| s != session);
    }
}

impl<D> Dispatch<ExtImageCopyCaptureFrameV1, Mutex<CaptureFrameData>, D> for ImageCopyCaptureState
where
    D: Dispatch<ExtImageCopyCaptureFrameV1, Mutex<CaptureFrameData>>,
    D: ImageCopyCaptureHandler,
    D: 'static,
{
    fn request(
        state: &mut D,
        _client: &Client,
        frame: &ExtImageCopyCaptureFrameV1,
        request: ext_image_copy_capture_frame_v1::Request,
        data: &Mutex<CaptureFrameData>,
        _display: &DisplayHandle,
        _data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            ext_image_copy_capture_frame_v1::Request::Destroy => {}
            ext_image_copy_capture_frame_v1::Request::AttachBuffer { buffer } => {
                let mut fd = data.lock().unwrap();
                if fd.captured {
                    frame.post_error(
                        ext_image_copy_capture_frame_v1::Error::AlreadyCaptured,
                        "attach_buffer after capture",
                    );
                    return;
                }
                fd.buffer = Some(buffer);
            }
            ext_image_copy_capture_frame_v1::Request::DamageBuffer { .. } => {
                let fd = data.lock().unwrap();
                if fd.captured {
                    frame.post_error(
                        ext_image_copy_capture_frame_v1::Error::AlreadyCaptured,
                        "damage_buffer after capture",
                    );
                }
            }
            ext_image_copy_capture_frame_v1::Request::Capture => {
                let mut fd = data.lock().unwrap();
                if fd.captured {
                    frame.post_error(
                        ext_image_copy_capture_frame_v1::Error::AlreadyCaptured,
                        "capture already requested",
                    );
                    return;
                }
                let Some(buffer) = fd.buffer.take() else {
                    frame.post_error(
                        ext_image_copy_capture_frame_v1::Error::NoBuffer,
                        "no buffer attached",
                    );
                    return;
                };
                fd.captured = true;
                let session_obj = fd.session.clone();
                drop(fd);

                let cap_state = state.image_copy_capture_state();
                let session_entry = cap_state
                    .sessions
                    .iter_mut()
                    .find(|(s, _)| *s == session_obj);

                let Some((_, session_data)) = session_entry else {
                    frame.failed(ext_image_copy_capture_frame_v1::FailureReason::Unknown);
                    return;
                };

                if session_data.stopped {
                    frame.failed(ext_image_copy_capture_frame_v1::FailureReason::Stopped);
                    return;
                }

                let kind = match &session_data.source {
                    SourceKind::Output(o) => PendingCaptureKind::Output(o.clone()),
                    SourceKind::Toplevel { surface, .. } if surface.is_alive() => {
                        PendingCaptureKind::Toplevel(surface.clone())
                    }
                    SourceKind::Toplevel { .. } | SourceKind::Destroyed => {
                        session_data.stopped = true;
                        if session_obj.is_alive() {
                            session_obj.stopped();
                        }
                        frame.failed(ext_image_copy_capture_frame_v1::FailureReason::Stopped);
                        return;
                    }
                };

                if !session_data.has_captured_once {
                    let capture = PendingCapture {
                        frame: frame.clone(),
                        buffer,
                        kind,
                        paint_cursors: session_data.paint_cursors,
                        buffer_size: session_data.buffer_size,
                    };
                    state.capture_frame(capture);
                } else {
                    let parked = {
                        let cap_state = state.image_copy_capture_state();
                        let session_entry = cap_state
                            .sessions
                            .iter_mut()
                            .find(|(s, _)| *s == session_obj);
                        if let Some((_, session_data)) = session_entry {
                            session_data.waiting_frame = Some(WaitingFrame {
                                frame: frame.clone(),
                                buffer,
                            });
                            true
                        } else {
                            false
                        }
                    };
                    if parked {
                        state.wake_capture(&kind);
                    }
                }
            }
            _ => unreachable!(),
        }
    }

    fn destroyed(
        state: &mut D,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        _frame: &ExtImageCopyCaptureFrameV1,
        data: &Mutex<CaptureFrameData>,
    ) {
        let fd = data.lock().unwrap();
        let session_obj = fd.session.clone();
        drop(fd);

        let cap_state = state.image_copy_capture_state();
        if let Some((_, session_data)) = cap_state
            .sessions
            .iter_mut()
            .find(|(s, _)| *s == session_obj)
        {
            session_data.has_active_frame = false;
            session_data.waiting_frame = None;
        }
    }
}

impl<D> Dispatch<ExtImageCopyCaptureCursorSessionV1, (), D> for ImageCopyCaptureState
where
    D: Dispatch<ExtImageCopyCaptureSessionV1, ()>,
    D: Dispatch<ExtImageCopyCaptureFrameV1, Mutex<CaptureFrameData>>,
    D: ImageCopyCaptureHandler,
    D: 'static,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        _session: &ExtImageCopyCaptureCursorSessionV1,
        request: ext_image_copy_capture_cursor_session_v1::Request,
        _data: &(),
        _display: &DisplayHandle,
        data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            ext_image_copy_capture_cursor_session_v1::Request::Destroy => {}
            ext_image_copy_capture_cursor_session_v1::Request::GetCaptureSession { session } => {
                let session_obj = data_init.init(session, ());
                session_obj.stopped();
            }
            _ => unreachable!(),
        }
    }
}

#[macro_export]
macro_rules! delegate_image_copy_capture {
    ($(@<$( $lt:tt $( : $clt:tt $(+ $dlt:tt )* )? ),+>)? $ty: ty) => {
        smithay::reexports::wayland_server::delegate_global_dispatch!($(@< $( $lt $( : $clt $(+ $dlt )* )? ),+ >)? $ty: [
            smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1: $crate::protocols::image_copy_capture::ImageCopyCaptureGlobalData
        ] => $crate::protocols::image_copy_capture::ImageCopyCaptureState);

        smithay::reexports::wayland_server::delegate_dispatch!($(@< $( $lt $( : $clt $(+ $dlt )* )? ),+ >)? $ty: [
            smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1: ()
        ] => $crate::protocols::image_copy_capture::ImageCopyCaptureState);

        smithay::reexports::wayland_server::delegate_dispatch!($(@< $( $lt $( : $clt $(+ $dlt )* )? ),+ >)? $ty: [
            smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1: ()
        ] => $crate::protocols::image_copy_capture::ImageCopyCaptureState);

        smithay::reexports::wayland_server::delegate_dispatch!($(@< $( $lt $( : $clt $(+ $dlt )* )? ),+ >)? $ty: [
            smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1: std::sync::Mutex<$crate::protocols::image_copy_capture::CaptureFrameData>
        ] => $crate::protocols::image_copy_capture::ImageCopyCaptureState);

        smithay::reexports::wayland_server::delegate_dispatch!($(@< $( $lt $( : $clt $(+ $dlt )* )? ),+ >)? $ty: [
            smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::ext_image_copy_capture_cursor_session_v1::ExtImageCopyCaptureCursorSessionV1: ()
        ] => $crate::protocols::image_copy_capture::ImageCopyCaptureState);
    };
}

#[cfg(test)]
mod tests {
    use super::capture_due_in;
    use std::time::Duration;

    #[test]
    fn uncapped_is_due_now() {
        assert_eq!(
            capture_due_in(Some(Duration::from_secs(1)), Duration::from_secs(1), None),
            None
        );
    }

    #[test]
    fn first_frame_is_due_now() {
        assert_eq!(
            capture_due_in(
                None,
                Duration::from_secs(1),
                Some(Duration::from_millis(16))
            ),
            None
        );
    }

    #[test]
    fn within_interval_reports_remaining_delay() {
        assert_eq!(
            capture_due_in(
                Some(Duration::from_millis(100)),
                Duration::from_millis(110),
                Some(Duration::from_millis(16))
            ),
            Some(Duration::from_millis(6))
        );
    }

    #[test]
    fn at_or_past_interval_is_due_now() {
        assert_eq!(
            capture_due_in(
                Some(Duration::from_millis(100)),
                Duration::from_millis(116),
                Some(Duration::from_millis(16))
            ),
            None
        );
        assert_eq!(
            capture_due_in(
                Some(Duration::from_millis(100)),
                Duration::from_millis(200),
                Some(Duration::from_millis(16))
            ),
            None
        );
    }
}
