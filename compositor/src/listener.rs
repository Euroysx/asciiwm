use std::cell::Cell;
use std::io;
use std::os::fd::AsFd;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{
    self, Interest, LoopHandle, Mode, PostAction, RegistrationToken,
};
use smithay::reexports::wayland_server::ListeningSocket;

use crate::state::{ClientState, AsciiWm};

const ACCEPT_BACKOFF: Duration = Duration::from_millis(250);

pub fn out_of_resources(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error(),
        Some(libc::EMFILE | libc::ENFILE | libc::ENOBUFS | libc::ENOMEM)
    )
}

pub fn insert_listener<L: AsFd + 'static>(
    handle: &LoopHandle<'static, AsciiWm>,
    name: &'static str,
    listener: L,
    mut accept: impl FnMut(&L, &mut AsciiWm) -> io::Result<()> + 'static,
) -> Result<(), calloop::Error> {
    let token = Rc::new(Cell::new(None));
    let own_token = token.clone();
    let own_loop = handle.downgrade();
    let mut short = false;
    let source = Generic::new(listener, Interest::READ, Mode::Level);
    let registered = handle.insert_source(source, move |_, listener, state| {
        match accept(listener, state) {
            Ok(()) => {
                short = false;
                Ok(PostAction::Continue)
            }
            Err(e) if out_of_resources(&e) => {
                if !short {
                    tracing::warn!(
                        "{name} listener: {e}; retrying every {}ms",
                        ACCEPT_BACKOFF.as_millis()
                    );
                    short = true;
                }
                match (own_loop.upgrade(), own_token.get()) {
                    (Some(handle), Some(token)) => Ok(rest(&handle, name, token)),
                    _ => Ok(PostAction::Continue),
                }
            }
            Err(e) => Err(e),
        }
    })?;
    token.set(Some(registered));
    Ok(())
}

fn rest(
    handle: &LoopHandle<'static, AsciiWm>,
    name: &'static str,
    token: RegistrationToken,
) -> PostAction {
    let own_loop = handle.downgrade();
    let mut failed = false;
    let retry = Timer::from_duration(ACCEPT_BACKOFF);
    let rearm = handle.insert_source(retry, move |_, _, _| {
        let Some(handle) = own_loop.upgrade() else {
            return TimeoutAction::Drop;
        };
        match handle.enable(&token) {
            Ok(()) => TimeoutAction::Drop,
            Err(e) => {
                if !failed {
                    tracing::error!("{name} listener: not re-enabled ({e}), retrying");
                    failed = true;
                }
                TimeoutAction::ToDuration(ACCEPT_BACKOFF)
            }
        }
    });
    match rearm {
        Ok(_) => PostAction::Disable,
        Err(e) => {
            tracing::error!("{name} listener: no retry timer: {e}");
            PostAction::Continue
        }
    }
}

pub fn listen_wayland(
    handle: &LoopHandle<'static, AsciiWm>,
    socket: ListeningSocket,
) -> Result<(), calloop::Error> {
    insert_listener(handle, "Wayland", socket, |socket, data| {
        while let Some(stream) = socket.accept()? {
            tracing::info!("New client connected");
            let client = ClientState {
                is_x_bridge: data.satellite.as_ref().is_some_and(|s| s.opened(&stream)),
                ..ClientState::default()
            };
            if let Err(e) = data.display_handle.insert_client(stream, Arc::new(client)) {
                tracing::warn!("Failed to insert client: {e}");
            }
        }
        Ok(())
    })
}
