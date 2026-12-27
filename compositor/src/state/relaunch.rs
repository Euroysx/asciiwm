use std::collections::HashMap;
use std::time::{Duration, Instant};

use smithay::desktop::Window;
use smithay::utils::{Logical, Size};
use smithay::wayland::xdg_activation::XdgActivationToken;

use asciiwm::desktop_entry::DesktopEntryCache;
use asciiwm::window_ext::WindowExt;

use crate::state::{AsciiWm, SuspendedId};

pub(crate) const FALLBACK_WINDOW: Duration = Duration::from_secs(5);

pub(crate) const RELAUNCH_TTL: Duration = Duration::from_secs(30);

pub struct RelaunchMarker(pub SuspendedId);

pub struct PendingRelaunch {
    pub(super) token: Option<XdgActivationToken>,
    given_back: bool,
    spawned_at: Instant,
    fallback_from: Instant,
    fallback: Duration,
    deadline: Instant,
    pub(super) held: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum RelaunchMatch {
    Adopt(SuspendedId),
    InFront(SuspendedId),
}

#[derive(Clone, Copy, Debug)]
pub struct RelaunchPlace {
    spawned_at: Instant,
    fallback: Duration,
}

impl AsciiWm {
    pub fn relaunch_suspended(&mut self, id: SuspendedId) -> bool {
        self.begin_relaunch(id, FALLBACK_WINDOW)
    }

    pub(crate) fn relaunch_at_startup(&mut self, id: SuspendedId) -> bool {
        self.begin_relaunch(id, RELAUNCH_TTL)
    }

    fn begin_relaunch(&mut self, id: SuspendedId, fallback: Duration) -> bool {
        let Some(s) = self.find_suspended(id) else {
            return true;
        };
        if self.pending_relaunches.contains_key(&id) {
            return true;
        }

        let desktop_id = s.identity.desktop_id.clone();
        let relaunch_command = s
            .relaunch_command
            .borrow()
            .as_ref()
            .map(|command| command.argv().to_vec());
        let argv = relaunch_command.or_else(|| {
            let cache = self.desktop_entry_cache.get_or_insert_with(|| {
                tracing::info!(
                    "desktop-entry cache used before warm completed; building synchronously"
                );
                DesktopEntryCache::from_env()
            });
            cache.refresh();
            cache.launch_command(&desktop_id)
        });
        let Some(argv) = argv else {
            tracing::info!(
                "relaunch of {id:?}: '{desktop_id}' no longer resolves to a launchable entry"
            );
            return false;
        };

        let now = Instant::now();
        let token = {
            let (token, data) = self.xdg_activation_state.create_external_token(None);
            data.user_data
                .insert_if_missing_threadsafe(|| RelaunchMarker(id));
            token.clone()
        };
        self.pending_relaunches.insert(
            id,
            PendingRelaunch {
                token: Some(token.clone()),
                given_back: false,
                spawned_at: now,
                fallback_from: now,
                fallback,
                deadline: now + RELAUNCH_TTL,
                held: false,
            },
        );
        self.session_store
            .startup_relaunches
            .retain(|&queued| queued != id);

        let (command, env) =
            relaunch_command_and_env(&argv, token.as_str(), &self.config.child_env);
        Self::spawn_relaunch(&command, &env);

        self.mark_all_dirty();
        true
    }

    pub fn is_suspended_launching(&self, id: SuspendedId) -> bool {
        self.pending_relaunches.contains_key(&id)
    }

    pub(super) fn cancel_pending_relaunch(&mut self, id: SuspendedId) {
        if let Some(pending) = self.pending_relaunches.remove(&id) {
            if let Some(token) = &pending.token {
                self.xdg_activation_state.remove_token(token);
            }
            self.advance_startup_relaunches();
        }
    }

    pub(super) fn relaunch_place(&self, id: SuspendedId) -> Option<RelaunchPlace> {
        self.pending_relaunches.get(&id).map(|p| RelaunchPlace {
            spawned_at: p.spawned_at,
            fallback: p.fallback,
        })
    }

    pub(super) fn repend_relaunch(&mut self, id: SuspendedId, place: RelaunchPlace) {
        let now = Instant::now();
        let held = self.has_front_window(id);
        self.pending_relaunches.insert(
            id,
            PendingRelaunch {
                token: None,
                given_back: true,
                spawned_at: place.spawned_at,
                fallback_from: now,
                fallback: place.fallback,
                deadline: now + RELAUNCH_TTL,
                held,
            },
        );
        self.mark_all_dirty();
    }

    pub(super) fn hold_relaunch(&mut self, id: SuspendedId) {
        let Some(pending) = self.pending_relaunches.get_mut(&id) else {
            return;
        };
        pending.held = true;
        if let Some(token) = pending.token.take() {
            self.xdg_activation_state.remove_token(&token);
        }
        self.advance_startup_relaunches();
    }

    pub(super) fn let_go_relaunch(&mut self, id: SuspendedId) {
        if let Some(pending) = self.pending_relaunches.get_mut(&id).filter(|p| p.held) {
            let now = Instant::now();
            pending.held = false;
            pending.given_back = false;
            pending.fallback_from = now;
            pending.deadline = now + RELAUNCH_TTL;
        }
    }

    pub(super) fn dismiss_returned_slots(&mut self, app_id: &str) {
        let returned: Vec<SuspendedId> = self
            .pending_relaunches
            .iter()
            .filter(|(_, p)| p.given_back && !p.held)
            .map(|(&id, _)| id)
            .filter(|&id| {
                self.find_suspended(id)
                    .is_some_and(|s| s.identity.app_id == app_id)
            })
            .collect();
        for id in returned {
            self.dismiss_suspended(id);
        }
    }

    pub fn sweep_pending_relaunches(&mut self, now: Instant) {
        let mut expired = Vec::new();
        self.pending_relaunches.retain(|_, p| {
            if !p.held && now >= p.deadline {
                expired.push(p.token.clone());
                false
            } else {
                true
            }
        });
        if expired.is_empty() {
            return;
        }
        for token in expired.iter().flatten() {
            self.xdg_activation_state.remove_token(token);
        }
        self.mark_all_dirty();
        self.advance_startup_relaunches();
    }

    pub(crate) fn adoption_target(
        &self,
        stashed: Option<SuspendedId>,
        window: &Window,
        fixed_at: Option<Size<i32, Logical>>,
    ) -> Option<RelaunchMatch> {
        let secondary = window.parent_surface().is_some()
            || window.is_modal()
            || self.live_rule_for(window).is_some_and(|r| r.is_widget());

        if let Some(sid) = stashed {
            let pending = self
                .pending_relaunches
                .get(&sid)
                .filter(|_| self.find_suspended(sid).is_some())?;
            if secondary || fixed_at.is_none_or(|size| self.sized_as_slot(size, sid)) {
                return Some(RelaunchMatch::Adopt(sid));
            }
            return (!pending.held).then_some(RelaunchMatch::InFront(sid));
        }

        if secondary {
            return None;
        }
        let app_id = window.app_id_or_class().unwrap_or_default();
        if app_id.is_empty() {
            return None;
        }
        let now = Instant::now();
        let mut same_app: Vec<(SuspendedId, &PendingRelaunch)> = self
            .pending_relaunches
            .iter()
            .filter(|(sid, _)| {
                self.find_suspended(**sid)
                    .is_some_and(|s| s.identity.app_id == app_id)
            })
            .map(|(&sid, p)| (sid, p))
            .collect();
        let shared = same_app.iter().filter(|(_, p)| !p.held).count() > 1;
        same_app.retain(|(_, p)| {
            let fallback = if shared {
                p.fallback.min(FALLBACK_WINDOW)
            } else {
                p.fallback
            };
            p.held || now < p.fallback_from + fallback
        });
        same_app.sort_by_key(|(sid, p)| (p.spawned_at, *sid));
        let Some(size) = fixed_at else {
            return same_app.first().map(|(sid, _)| RelaunchMatch::Adopt(*sid));
        };
        if let Some((sid, _)) = same_app
            .iter()
            .find(|(sid, _)| self.sized_as_slot(size, *sid))
        {
            return Some(RelaunchMatch::Adopt(*sid));
        }
        same_app
            .iter()
            .find(|(_, p)| !p.held)
            .map(|(sid, _)| RelaunchMatch::InFront(*sid))
    }

    pub(super) fn sized_as_slot(&self, size: Size<i32, Logical>, sid: SuspendedId) -> bool {
        self.find_suspended(sid).is_some_and(|s| {
            let (_, slot) = self.adopt_rect(&s);
            (size.w - slot.w).abs() <= 1 && (size.h - slot.h).abs() <= 1
        })
    }

    #[cfg(not(test))]
    fn spawn_relaunch(command: &str, env: &HashMap<String, String>) {
        crate::state::spawn_command(command, env);
    }

    #[cfg(test)]
    fn spawn_relaunch(command: &str, env: &HashMap<String, String>) {
        TEST_SPAWNS.with(|spawns| spawns.borrow_mut().push((command.to_string(), env.clone())));
    }
}

fn relaunch_command_and_env(
    argv: &[String],
    token: &str,
    child_env: &HashMap<String, String>,
) -> (String, HashMap<String, String>) {
    let command = argv
        .iter()
        .map(|arg| shell_quote(arg))
        .collect::<Vec<_>>()
        .join(" ");
    let mut env = child_env.clone();
    env.insert("XDG_ACTIVATION_TOKEN".to_string(), token.to_string());
    env.insert("DESKTOP_STARTUP_ID".to_string(), token.to_string());
    (command, env)
}

fn shell_quote(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('\'');
    for c in arg.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
thread_local! {
    static TEST_SPAWNS: std::cell::RefCell<Vec<(String, HashMap<String, String>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
impl AsciiWm {
    pub fn pending_relaunch_token_for_test(&self, id: SuspendedId) -> Option<String> {
        self.pending_relaunches
            .get(&id)
            .and_then(|p| p.token.as_ref())
            .map(|token| token.as_str().to_string())
    }

    pub fn expire_relaunch_fallback_for_test(&mut self, id: SuspendedId) {
        if let Some(p) = self.pending_relaunches.get_mut(&id) {
            p.fallback = Duration::ZERO;
        }
    }

    pub fn age_pending_relaunch_for_test(&mut self, id: SuspendedId, by: Duration) {
        if let Some(p) = self.pending_relaunches.get_mut(&id) {
            p.spawned_at -= by;
            p.fallback_from -= by;
            p.deadline -= by;
        }
    }

    pub fn take_relaunch_spawns_for_test(&self) -> Vec<(String, HashMap<String, String>)> {
        TEST_SPAWNS.with(|spawns| std::mem::take(&mut *spawns.borrow_mut()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relaunch_command_shell_quotes_and_sets_both_token_vars() {
        let mut child_env = HashMap::new();
        child_env.insert("EXISTING".to_string(), "1".to_string());
        let argv = vec![
            "my app".to_string(),
            "--flag".to_string(),
            "a'b".to_string(),
        ];
        let (command, env) = relaunch_command_and_env(&argv, "TOK123", &child_env);
        assert_eq!(command, r#"'my app' '--flag' 'a'\''b'"#);
        assert_eq!(env["XDG_ACTIVATION_TOKEN"], "TOK123");
        assert_eq!(env["DESKTOP_STARTUP_ID"], "TOK123");
        assert_eq!(env["EXISTING"], "1");
    }

    #[test]
    fn shell_quote_wraps_plain_words() {
        assert_eq!(shell_quote("firefox"), "'firefox'");
        assert_eq!(shell_quote(""), "''");
    }
}
