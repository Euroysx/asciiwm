use std::collections::HashSet;
use std::time::Duration;

use asciiwm::protocols::output_power::OutputPowerHandler;
use smithay::{
    output::Output,
    reexports::{
        calloop::{
            RegistrationToken,
            timer::{TimeoutAction, Timer},
        },
        wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1,
    },
    wayland::session_lock::SessionLocker,
};

use super::{AsciiWm, FocusTarget, SessionLock};

pub const LOCK_CONFIRM_TIMEOUT: Duration = Duration::from_secs(1);

pub const PENDING_LOCK_DEADLINE: Duration = Duration::from_secs(1);

impl AsciiWm {
    pub fn enter_locked(&mut self, locker: SessionLocker) {
        let lock = locker.ext_session_lock().clone();
        #[allow(clippy::mutable_key_type)]
        let awaiting_present: HashSet<Output> = self
            .active_outputs
            .iter()
            .filter(|o| !self.confirmed_dark(o))
            .cloned()
            .collect();
        self.mark_all_dirty();
        self.cancel_lock_confirm_timer();

        if awaiting_present.is_empty() {
            locker.lock();
            self.session_lock = SessionLock::Locked {
                lock,
                pending_confirmation: None,
                awaiting_present,
            };
            self.focus_lock_surface();
            tracing::info!("Session lock confirmed: no outputs to wait on");
            return;
        }

        self.session_lock = SessionLock::Locked {
            lock: lock.clone(),
            pending_confirmation: Some(locker),
            awaiting_present,
        };
        self.focus_lock_surface();
        self.arm_lock_confirm_timer(lock);
    }

    pub fn focus_lock_surface(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        if let Some(focus) = keyboard.current_focus()
            && self
                .lock_surfaces
                .values()
                .any(|ls| ls.wl_surface() == &focus.0)
        {
            return;
        }

        let surface = self
            .active_output()
            .and_then(|output| self.lock_surfaces.get(&output))
            .or_else(|| self.lock_surfaces.values().next())
            .map(|ls| ls.wl_surface().clone());
        let Some(surface) = surface else {
            return;
        };
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        self.set_keyboard_focus(Some(FocusTarget(surface)), serial);
    }

    pub fn clear_seat_focus(&mut self) {
        self.touch_state.lock_slots.clear();
        let pointer = self.seat.get_pointer().unwrap();
        let location = pointer.current_location();
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        let time = crate::input::monotonic_time();
        self.dispatch_pointer_motion(None, location, serial, time);
        pointer.frame(self);
        self.set_keyboard_focus(None, smithay::utils::SERIAL_COUNTER.next_serial());
    }

    fn confirmed_dark(&self, output: &Output) -> bool {
        self.dpms_off_outputs.contains(output) && !self.pending_dpms.contains_key(output)
    }

    pub fn is_awaiting_lock_frame(&self, output: &Output) -> bool {
        matches!(
            &self.session_lock,
            SessionLock::Locked { awaiting_present, .. } if awaiting_present.contains(output)
        )
    }

    pub fn stop_awaiting_lock_frame(&mut self, output: &Output) {
        let SessionLock::Locked {
            pending_confirmation,
            awaiting_present,
            ..
        } = &mut self.session_lock
        else {
            return;
        };
        if !awaiting_present.remove(output) || !awaiting_present.is_empty() {
            return;
        }
        let locker = pending_confirmation.take();
        self.finish_lock_confirmation(locker, "every awaited output reported in");
    }

    pub fn confirm_lock_on_session_pause(&mut self) {
        let SessionLock::Locked {
            pending_confirmation,
            awaiting_present,
            ..
        } = &mut self.session_lock
        else {
            return;
        };
        if awaiting_present.is_empty() {
            return;
        }
        awaiting_present.clear();
        let locker = pending_confirmation.take();
        self.finish_lock_confirmation(locker, "another session took the CRTCs");
    }

    pub fn forget_lock_frame(&mut self, key: super::CrtcKey) {
        self.lock_frame_queued.remove(&key);
        self.lock_frame_on_screen.remove(&key);
    }

    pub fn clear_lock_frames(&mut self) {
        self.lock_frame_queued.clear();
        self.lock_frame_on_screen.clear();
    }

    fn finish_lock_confirmation(&mut self, locker: Option<SessionLocker>, reason: &str) {
        self.cancel_lock_confirm_timer();
        if let Some(locker) = locker {
            locker.lock();
            tracing::info!("Session lock confirmed: {reason}");
        }
    }

    pub fn cancel_lock_confirm_timer(&mut self) {
        if let Some(token) = self.lock_confirm_timer.take() {
            self.loop_handle.remove(token);
        }
    }

    pub fn keep_lock_frames_while_pending(&mut self) {
        if let SessionLock::Pending {
            keep_lock_frames, ..
        } = &mut self.session_lock
            && !*keep_lock_frames
        {
            *keep_lock_frames = true;
            self.mark_all_dirty();
        }
    }

    pub fn cancel_pending_deadline(&mut self) {
        if let SessionLock::Pending { deadline_token, .. } = &mut self.session_lock
            && let Some(token) = deadline_token.take()
        {
            self.loop_handle.remove(token);
        }
    }

    pub fn arm_pending_deadline(&mut self) -> Option<RegistrationToken> {
        match self.loop_handle.insert_source(
            Timer::from_duration(PENDING_LOCK_DEADLINE),
            |_, _, data: &mut AsciiWm| {
                if !matches!(data.session_lock, SessionLock::Pending { .. }) {
                    return TimeoutAction::Drop;
                }
                let old = std::mem::replace(&mut data.session_lock, SessionLock::Unlocked);
                if let SessionLock::Pending { locker, .. } = old {
                    data.enter_locked(locker);
                }
                TimeoutAction::Drop
            },
        ) {
            Ok(token) => {
                tracing::trace!("Pending lock deadline armed ({PENDING_LOCK_DEADLINE:?})");
                Some(token)
            }
            Err(e) => {
                tracing::error!("Failed to arm pending lock deadline: {e:?}");
                None
            }
        }
    }

    fn arm_lock_confirm_timer(&mut self, lock: ExtSessionLockV1) {
        let timer = self.loop_handle.insert_source(
            Timer::from_duration(LOCK_CONFIRM_TIMEOUT),
            move |_, _, data: &mut AsciiWm| {
                data.blank_outputs_owing_lock_frames(&lock);
                TimeoutAction::ToDuration(LOCK_CONFIRM_TIMEOUT)
            },
        );
        match timer {
            Ok(token) => self.lock_confirm_timer = Some(token),
            Err(e) => tracing::error!(
                "Session lock: failed to arm the confirmation backstop ({e:?}) — an output that \
                 never presents a lock frame will now leave the lock unconfirmed indefinitely"
            ),
        }
    }

    fn blank_outputs_owing_lock_frames(&mut self, lock: &ExtSessionLockV1) {
        let SessionLock::Locked {
            lock: live,
            awaiting_present,
            ..
        } = &self.session_lock
        else {
            return;
        };
        if live != lock {
            return;
        }

        for output in awaiting_present.iter().cloned().collect::<Vec<_>>() {
            let crtc = self
                .udev_devices
                .values()
                .find_map(|dev| dev.crtc_for_output(&output));
            tracing::warn!(
                "Session lock: '{}' presented no lock frame within {LOCK_CONFIRM_TIMEOUT:?}, \
                 blanking it (redraw_pending={}, frame_in_flight={}, vblank_timer={}, dpms_off={})",
                output.name(),
                self.redraws_needed.contains(&output),
                crtc.is_some_and(|c| self.frames_pending.contains(&c)),
                crtc.is_some_and(|c| self.estimated_vblank_timers.contains_key(&c)),
                self.dpms_off_outputs.contains(&output),
            );
            if !self.dpms_off_outputs.contains(&output) {
                if self.session.is_none() {
                    tracing::error!(
                        "Session lock: cannot blank '{}' with no seat session — the confirmation \
                         backstop is inert and this lock cannot be confirmed",
                        output.name()
                    );
                } else {
                    OutputPowerHandler::set_dpms(self, &output, false);
                }
            }
        }
    }
}
