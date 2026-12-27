use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

use smithay::reexports::rustix;
use smithay::reexports::rustix::io::Errno;
use smithay::reexports::rustix::net::sockopt::socket_peercred;
use smithay::reexports::rustix::process::Pid;

use crate::state::AsciiWm;

const MAX_DISPLAY: u32 = 50;

pub struct Satellite {
    child: Child,
}

impl Satellite {
    pub fn opened(&self, stream: &UnixStream) -> bool {
        socket_peercred(stream).is_ok_and(|peer| peer.pid == Pid::from_child(&self.child))
    }
}

pub fn setup(state: &mut AsciiWm, export_to_session: bool) {
    if state.satellite.is_some() {
        return;
    }
    if !state.config.xwayland_enabled {
        return;
    }

    let path = state.config.xwayland_path.clone();
    if !probe_satellite(&path) {
        return;
    }

    let display = match find_free_display() {
        Some(n) => n,
        None => {
            tracing::warn!("no free X11 display number found, disabling xwayland-satellite");
            return;
        }
    };
    let display_name = format!(":{display}");

    let mut process = Command::new(&path);
    process
        .arg(&display_name)
        .envs(&state.config.child_env)
        .env_remove("DISPLAY")
        .env_remove("RUST_BACKTRACE")
        .env_remove("RUST_LIB_BACKTRACE")
        .stdin(Stdio::null())
        .stdout(Stdio::null());

    unsafe {
        process.pre_exec(crate::state::prepare_child);
    }

    let child = match process.spawn() {
        Ok(c) => c,
        Err(err) => {
            tracing::warn!("failed to spawn xwayland-satellite ({path:?}): {err}");
            return;
        }
    };

    tracing::info!(
        "spawned xwayland-satellite pid={} on {display_name}",
        child.id()
    );

    state
        .config
        .child_env
        .insert("DISPLAY".into(), display_name.clone());

    if export_to_session {
        export_display(&display_name);
    }

    state.satellite = Some(Satellite { child });
}

fn probe_satellite(path: &str) -> bool {
    let mut process = Command::new(path);
    process
        .args([":0", "--test-listenfd-support"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("DISPLAY")
        .env_remove("RUST_BACKTRACE")
        .env_remove("RUST_LIB_BACKTRACE");

    let mut child = match process.spawn() {
        Ok(c) => c,
        Err(err) => {
            tracing::warn!(
                "xwayland-satellite not found at {path:?}: {err} — X11 apps disabled \
                 (install xwayland-satellite, or set [xwayland] enabled = false to silence)"
            );
            return false;
        }
    };
    match child.wait() {
        Ok(s) if s.success() => true,
        Ok(_) => {
            tracing::warn!(
                "xwayland-satellite at {path:?} is too old (need >= 0.7) — X11 apps disabled"
            );
            false
        }
        Err(err) => {
            tracing::warn!("error waiting for xwayland-satellite probe: {err}");
            false
        }
    }
}

fn find_free_display() -> Option<u32> {
    (30..MAX_DISPLAY).find(|&n| !display_in_use(n))
}

fn display_in_use(n: u32) -> bool {
    path_present(&format!("/tmp/.X{n}-lock")) || path_present(&format!("/tmp/.X11-unix/X{n}"))
}

fn path_present(path: &str) -> bool {
    match rustix::fs::lstat(path) {
        Ok(_) => true,
        Err(Errno::NOENT) => false,
        Err(_) => true,
    }
}

fn export_display(display_name: &str) {
    let cmd = "systemctl --user import-environment DISPLAY; \
               hash dbus-update-activation-environment 2>/dev/null && \
               dbus-update-activation-environment DISPLAY";
    match Command::new("/bin/sh")
        .args(["-c", cmd])
        .env("DISPLAY", display_name)
        .spawn()
    {
        Ok(mut child) => {
            if let Err(e) = child.wait() {
                tracing::warn!("Error waiting for DISPLAY import: {e}");
            }
        }
        Err(e) => tracing::warn!("Failed to import DISPLAY: {e}"),
    }
}
