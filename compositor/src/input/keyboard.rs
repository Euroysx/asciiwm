use smithay::{
    backend::{
        input::{Event, InputBackend, KeyState, KeyboardKeyEvent},
        session::Session,
    },
    input::keyboard::{FilterResult, KeysymHandle, ModifiersState, keysyms},
    utils::SERIAL_COUNTER,
};

use asciiwm::config::{Action, Modifiers};

use crate::state::AsciiWm;

impl AsciiWm {
    pub(crate) fn reset_held_input_state(&mut self) {
        self.suppressed_keys.clear();
        self.held_buttons.clear();
        if let Some(held) = self.held_back_press.take() {
            self.unsent_buttons.insert(held.button);
        }
        self.held_action = None;
        self.stage.cancel_cycle();
        self.tap.reset();
    }

    fn key_binding(
        &self,
        modifiers: &ModifiersState,
        handle: &KeysymHandle<'_>,
    ) -> Option<&Action> {
        let sym = handle.modified_sym();
        self.config.lookup(modifiers, sym).or_else(|| {
            if !self.config.layout_independent {
                return None;
            }
            let raw_sym = handle.raw_latin_sym_or_raw_current_sym()?;
            if raw_sym == sym {
                return None;
            }
            self.config.lookup(modifiers, raw_sym)
        })
    }

    pub(super) fn on_keyboard<I: InputBackend>(&mut self, event: I::KeyboardKeyEvent) {
        let serial = SERIAL_COUNTER.next_serial();
        let time = Event::time(&event);
        let key_state = event.state();
        let keycode = event.key_code();
        let keycode_u32: u32 = keycode.into();

        let seat = self.seat.clone();
        asciiwm::protocols::virtual_keyboard::restore_seat_keymap(self, &seat);

        if self.session_lock.is_locked() {
            let keyboard = self.seat.get_keyboard().unwrap();
            let mods_before = keyboard.modifier_state();
            let intercepted = keyboard.input::<(), _>(
                self,
                keycode,
                key_state,
                serial,
                time,
                |state, modifiers, handle| {
                    let mods = Modifiers::from_state(modifiers);
                    if let Some(peak) = state.tap.update(
                        key_state,
                        is_modifier_keysym(handle.modified_sym().raw()),
                        &mods,
                    ) && let Some(action @ Action::SwitchLayout(_)) =
                        state.config.tap_lookup(&peak)
                    {
                        state.pending_tap_action = Some(action.clone());
                    }
                    if key_state == KeyState::Released {
                        return if state.suppressed_keys.remove(&keycode_u32) {
                            FilterResult::Intercept(())
                        } else {
                            FilterResult::Forward
                        };
                    }
                    let raw = handle.modified_sym().raw();
                    if (0x1008FE01..=0x1008FE0C).contains(&raw) {
                        let vt = (raw - 0x1008FE01 + 1) as i32;
                        state.reset_held_input_state();
                        if let Some(ref mut session) = state.session
                            && let Err(e) = session.change_vt(vt)
                        {
                            tracing::warn!("Failed to switch to VT{vt}: {e}");
                        }
                        return FilterResult::Forward;
                    }
                    match state.key_binding(modifiers, &handle) {
                        Some(Action::SpawnLocked(cmd)) => {
                            let cmd = cmd.clone();
                            tracing::info!("Spawning (locked): {cmd}");
                            crate::state::spawn_command(&cmd, &state.config.child_env);
                            state.suppressed_keys.insert(keycode_u32);
                            return FilterResult::Intercept(());
                        }
                        Some(action @ Action::SwitchLayout(_)) => {
                            state.pending_tap_action = Some(action.clone());
                            state.suppressed_keys.insert(keycode_u32);
                            return FilterResult::Intercept(());
                        }
                        _ => {}
                    }
                    FilterResult::Forward
                },
            );
            if intercepted.is_some() && keyboard.modifier_state() != mods_before {
                keyboard.advertise_modifier_state(self);
            }
            if let Some(tap_action @ Action::SwitchLayout(_)) = self.pending_tap_action.take() {
                self.execute_action(&tap_action);
            }
            return;
        }

        if key_state == KeyState::Pressed {
            self.touch_focused_young_window();
        }

        if key_state == KeyState::Released
            && let Some((held_keycode, _, _)) = &self.held_action
            && *held_keycode == keycode_u32
        {
            self.held_action = None;
        }

        let keyboard = self.seat.get_keyboard().unwrap();

        let suspended_gate = self.gated_suspended_focus();

        let mods_before = keyboard.modifier_state();
        let action = keyboard.input(
            self,
            keycode,
            key_state,
            serial,
            time,
            |state, modifiers, handle| {
                let sym = handle.modified_sym();

                let mods = Modifiers::from_state(modifiers);
                if let Some(peak) =
                    state
                        .tap
                        .update(key_state, is_modifier_keysym(sym.raw()), &mods)
                    && let Some(action) = state.config.tap_lookup(&peak)
                {
                    state.pending_tap_action = Some(action.clone());
                }

                if state.stage.cycle_state().is_some()
                    && !state.config.cycle_hold.all_held(modifiers)
                {
                    state.end_cycle();
                    return FilterResult::Forward;
                }

                if key_state == KeyState::Released {
                    if state.suppressed_keys.remove(&keycode_u32) {
                        return FilterResult::Intercept(None);
                    }
                    return FilterResult::Forward;
                }

                let raw = sym.raw();
                if (0x1008FE01..=0x1008FE0C).contains(&raw) {
                    let vt = (raw - 0x1008FE01 + 1) as i32;
                    state.reset_held_input_state();
                    if let Some(ref mut session) = state.session
                        && let Err(e) = session.change_vt(vt)
                    {
                        tracing::warn!("Failed to switch to VT{vt}: {e}");
                    }
                    return FilterResult::Intercept(None);
                }

                if suspended_gate.is_none() {
                    let focused_pass_keys = state
                        .focused_window()
                        .and_then(|w| state.live_rule_for(&w))
                        .map(|r| r.pass_keys);
                    if focused_pass_keys
                        .as_ref()
                        .is_some_and(|pk| pk.allows_raw(modifiers, sym))
                    {
                        return FilterResult::Forward;
                    }
                }

                if let Some(action) = state.key_binding(modifiers, &handle).cloned() {
                    state.suppressed_keys.insert(keycode_u32);
                    return FilterResult::Intercept(Some(action));
                }

                if let Some(id) = suspended_gate
                    && key_state == KeyState::Pressed
                    && is_enter_keysym(sym.raw())
                {
                    state.suppressed_keys.insert(keycode_u32);
                    state.relaunch_suspended(id);
                    return FilterResult::Intercept(None);
                }

                FilterResult::Forward
            },
        );

        if action.is_some() && keyboard.modifier_state() != mods_before {
            keyboard.advertise_modifier_state(self);
        }

        let layout_name = keyboard.with_xkb_state(self, |ctx| {
            let xkb = ctx.xkb().lock().unwrap();
            let layout = xkb.active_layout();
            xkb.layout_name(layout).to_owned()
        });
        if self.active_layout != layout_name {
            self.active_layout = layout_name;
        }

        if let Some(ref action) = action.flatten() {
            if action.is_repeatable() {
                let delay = std::time::Duration::from_millis(self.config.repeat_delay as u64);
                self.held_action = Some((
                    keycode_u32,
                    action.clone(),
                    std::time::Instant::now() + delay,
                ));
            } else {
                self.held_action = None;
            }
            self.execute_action(action);
        }

        if let Some(tap_action) = self.pending_tap_action.take() {
            self.execute_action(&tap_action);
        }
    }
}

fn is_enter_keysym(raw: u32) -> bool {
    raw == keysyms::KEY_Return || raw == keysyms::KEY_KP_Enter
}

fn is_modifier_keysym(raw: u32) -> bool {
    (keysyms::KEY_Shift_L..=keysyms::KEY_Hyper_R).contains(&raw)
        && raw != keysyms::KEY_Caps_Lock
        && raw != keysyms::KEY_Shift_Lock
        || raw == keysyms::KEY_ISO_Level5_Shift
}

#[derive(Default)]
pub(crate) struct TapTracker {
    peak: Modifiers,
    tainted: bool,
}

impl TapTracker {
    pub(crate) fn update(
        &mut self,
        key_state: KeyState,
        is_modifier: bool,
        mods: &Modifiers,
    ) -> Option<Modifiers> {
        match key_state {
            KeyState::Pressed => {
                if is_modifier {
                    self.peak = self.peak.union(mods);
                } else {
                    self.tainted = true;
                }
                None
            }
            KeyState::Released => {
                let completed = (is_modifier && !self.tainted && !self.peak.is_empty())
                    .then(|| self.peak.clone());
                if completed.is_some() {
                    self.tainted = true;
                }
                if mods.is_empty() {
                    self.reset();
                }
                completed
            }
        }
    }

    pub(crate) fn taint(&mut self) {
        if !self.peak.is_empty() {
            self.tainted = true;
        }
    }

    pub(crate) fn reset(&mut self) {
        self.peak = Modifiers::EMPTY;
        self.tainted = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(ctrl: bool, alt: bool, shift: bool, logo: bool) -> Modifiers {
        Modifiers {
            ctrl,
            alt,
            shift,
            logo,
            ..Modifiers::EMPTY
        }
    }

    const NONE: Modifiers = Modifiers::EMPTY;

    #[test]
    fn clean_alt_shift_tap_fires_on_release() {
        let mut t = TapTracker::default();
        let alt = m(false, true, false, false);
        let alt_shift = m(false, true, true, false);
        assert_eq!(t.update(KeyState::Pressed, true, &alt), None);
        assert_eq!(t.update(KeyState::Pressed, true, &alt_shift), None);
        assert_eq!(
            t.update(KeyState::Released, true, &alt),
            Some(alt_shift.clone())
        );
        assert_eq!(t.update(KeyState::Released, true, &NONE), None);
    }

    #[test]
    fn key_on_top_taints_the_chord() {
        let mut t = TapTracker::default();
        let alt = m(false, true, false, false);
        let alt_shift = m(false, true, true, false);
        t.update(KeyState::Pressed, true, &alt);
        t.update(KeyState::Pressed, true, &alt_shift);
        t.update(KeyState::Pressed, false, &alt_shift);
        t.update(KeyState::Released, false, &alt_shift);
        assert_eq!(t.update(KeyState::Released, true, &alt), None);
        assert_eq!(t.update(KeyState::Released, true, &NONE), None);
    }

    #[test]
    fn pointer_button_taints_the_chord() {
        let mut t = TapTracker::default();
        let alt = m(false, true, false, false);
        let alt_shift = m(false, true, true, false);
        t.update(KeyState::Pressed, true, &alt);
        t.update(KeyState::Pressed, true, &alt_shift);
        t.taint();
        assert_eq!(t.update(KeyState::Released, true, &alt), None);
    }

    #[test]
    fn single_modifier_tap_fires() {
        let mut t = TapTracker::default();
        let alt = m(false, true, false, false);
        t.update(KeyState::Pressed, true, &alt);
        assert_eq!(t.update(KeyState::Released, true, &NONE), Some(alt));
    }

    #[test]
    fn adding_a_modifier_changes_the_completed_chord() {
        let mut t = TapTracker::default();
        let alt = m(false, true, false, false);
        let alt_shift = m(false, true, true, false);
        t.update(KeyState::Pressed, true, &alt);
        t.update(KeyState::Pressed, true, &alt_shift);
        assert_eq!(
            t.update(KeyState::Released, true, &alt),
            Some(alt_shift),
            "peak chord, not the partial {{alt}}"
        );
    }

    #[test]
    fn reset_clears_a_stale_half_chord() {
        let mut t = TapTracker::default();
        let alt = m(false, true, false, false);
        let alt_shift = m(false, true, true, false);
        t.update(KeyState::Pressed, true, &alt);
        t.update(KeyState::Pressed, true, &alt_shift);
        t.reset();
        t.update(KeyState::Pressed, true, &alt);
        assert_eq!(t.update(KeyState::Released, true, &NONE), Some(alt));
    }

    #[test]
    fn plain_typing_leaves_no_residual_state() {
        let mut t = TapTracker::default();
        let q = NONE;
        t.update(KeyState::Pressed, false, &q);
        t.update(KeyState::Released, false, &q);
        let alt = m(false, true, false, false);
        t.update(KeyState::Pressed, true, &alt);
        assert_eq!(t.update(KeyState::Released, true, &NONE), Some(alt));
    }

    #[test]
    fn mod3_tap_fires_via_is_modifier_keysym() {
        let mut t = TapTracker::default();
        let mod3 = Modifiers {
            mod3: true,
            ..Modifiers::EMPTY
        };
        let is_mod3 = is_modifier_keysym(keysyms::KEY_ISO_Level5_Shift);
        t.update(KeyState::Pressed, is_mod3, &mod3);
        assert_eq!(t.update(KeyState::Released, is_mod3, &NONE), Some(mod3));
    }

    #[test]
    fn mod3_press_would_taint_its_own_chord_if_treated_as_a_normal_key() {
        let mut t = TapTracker::default();
        let mod3 = Modifiers {
            mod3: true,
            ..Modifiers::EMPTY
        };
        t.update(KeyState::Pressed, false, &mod3);
        assert_eq!(t.update(KeyState::Released, false, &NONE), None);
    }
}
