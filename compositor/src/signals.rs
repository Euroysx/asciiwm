use std::io;
use std::mem::MaybeUninit;

use smithay::reexports::calloop;

use crate::state::AsciiWm;

const BLOCKED: &[libc::c_int] = &[libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

pub fn block_early() -> io::Result<()> {
    let mut set = empty_sigset()?;
    for &sig in BLOCKED {
        if unsafe { libc::sigaddset(&mut set, sig) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    set_sigmask(&set)
}

pub fn unblock_all() -> io::Result<()> {
    set_sigmask(&empty_sigset()?)
}

pub fn listen(handle: &calloop::LoopHandle<'static, AsciiWm>) {
    use calloop::signals::{Signal, Signals};

    let signals = Signals::new(&[Signal::SIGINT, Signal::SIGTERM, Signal::SIGHUP])
        .expect("failed to create signalfd source");
    handle
        .insert_source(signals, |event, _, state| {
            tracing::info!("received {:?} — stopping compositor", event.signal());
            state.session_store_cancel_debounce();
            state.loop_signal.stop();
        })
        .expect("failed to register signal source on event loop");
}

fn empty_sigset() -> io::Result<libc::sigset_t> {
    let mut set = MaybeUninit::uninit();
    if unsafe { libc::sigemptyset(set.as_mut_ptr()) } == 0 {
        Ok(unsafe { set.assume_init() })
    } else {
        Err(io::Error::last_os_error())
    }
}

fn set_sigmask(set: &libc::sigset_t) -> io::Result<()> {
    if unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, set, std::ptr::null_mut()) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
