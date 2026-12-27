use std::fs::File;
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::client::Client;
use super::ipc_socket::{answered, connect};
use super::real::TempDir;
use super::{Fixture, warnings_during};

static NOFILE_LIMIT: Mutex<()> = Mutex::new(());

pub(super) fn hold_nofile_limit() -> MutexGuard<'static, ()> {
    NOFILE_LIMIT.lock().unwrap_or_else(|e| e.into_inner())
}

const MAX_FILLABLE: libc::rlim_t = 1 << 21;

fn on_own_fd_table(scenario: impl FnOnce() + Send + 'static) {
    let (loaded, wait) = std::sync::mpsc::channel();
    asciiwm::text::warm_fonts(move || {
        let _ = loaded.send(());
    });
    wait.recv().unwrap();

    let _limit = hold_nofile_limit();
    let mut rlim = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    assert_eq!(
        unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut rlim) },
        0
    );
    if rlim.rlim_cur > MAX_FILLABLE {
        eprintln!(
            "skipping: an open-file limit of {} is too large to fill",
            rlim.rlim_cur
        );
        return;
    }

    let outcome = std::thread::spawn(|| {
        let unshared = unsafe {
            libc::syscall(
                libc::SYS_close_range,
                3 as libc::c_uint,
                libc::c_uint::MAX,
                libc::CLOSE_RANGE_UNSHARE,
            )
        };
        assert_eq!(unshared, 0, "{}", std::io::Error::last_os_error());
        scenario();
    })
    .join();
    if let Err(panic) = outcome {
        std::panic::resume_unwind(panic);
    }
}

fn exhaust() -> Vec<File> {
    let null = File::open("/dev/null").unwrap();
    let mut held = Vec::new();
    loop {
        match null.try_clone() {
            Ok(fd) => held.push(fd),
            Err(e) if e.raw_os_error() == Some(libc::EMFILE) => break,
            Err(e) => panic!("filling the descriptor table: {e}"),
        }
    }
    held.push(null);
    held
}

const SHORTAGE: Duration = Duration::from_millis(600);

fn through_a_shortage(f: &mut Fixture) -> (usize, String) {
    let mut wakeups = 0;
    let warnings = warnings_during(|| {
        let held = exhaust();
        let server = &mut f.state.server;
        let end = Instant::now() + SHORTAGE;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            if let Err(e) = server.event_loop.dispatch(left, &mut server.state) {
                panic!("the loop's dispatch failed after {wakeups} wakeups: {e}");
            }
            wakeups += 1;
        }
        drop(held);
    });
    (wakeups, warnings)
}

#[test]
fn an_ipc_listener_with_no_descriptor_to_accept_into_rests_and_serves_later() {
    on_own_fd_table(|| {
        let temp = TempDir::new();
        let mut f = Fixture::new();
        f.add_output(1, (1920, 1080));
        let ipc = f.start_ipc(temp.path());
        f.pump(2);
        let mut stream = connect(&ipc);

        let (wakeups, warnings) = through_a_shortage(&mut f);
        let warned = warnings.lines().count();
        assert!(
            wakeups <= 10,
            "the loop woke {wakeups} times in {SHORTAGE:?} over one queued connection, \
             warning {warned} times"
        );
        assert_eq!(warned, 1, "one warning for the whole shortage: {warnings}");
        assert!(
            answered(&mut f, &mut stream),
            "the queued connection is served once descriptors free up"
        );
    });
}

#[test]
fn a_second_shortage_after_a_recovery_warns_and_recovers_again() {
    on_own_fd_table(|| {
        let temp = TempDir::new();
        let mut f = Fixture::new();
        f.add_output(1, (1920, 1080));
        let ipc = f.start_ipc(temp.path());
        f.pump(2);

        for shortage in ["first", "second"] {
            let mut stream = connect(&ipc);
            let (_, warnings) = through_a_shortage(&mut f);
            assert_eq!(
                warnings.lines().count(),
                1,
                "one warning for the {shortage} shortage: {warnings}"
            );
            assert!(
                answered(&mut f, &mut stream),
                "the connection queued in the {shortage} shortage is served"
            );
        }
    });
}

#[test]
fn a_wayland_socket_with_no_descriptor_to_accept_into_keeps_the_session_and_serves_later() {
    on_own_fd_table(|| {
        let temp = TempDir::new();
        let mut f = Fixture::new();
        let socket = f.listen(temp.path());
        f.pump(2);
        let mut client = Client::new(UnixStream::connect(&socket).unwrap());

        let (wakeups, warnings) = through_a_shortage(&mut f);
        let warned = warnings.lines().count();
        assert!(
            wakeups <= 10,
            "the loop woke {wakeups} times in {SHORTAGE:?} over one queued client, \
             warning {warned} times"
        );
        assert_eq!(warned, 1, "one warning for the whole shortage: {warnings}");

        let synced = client.send_sync();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !synced.done.load(Ordering::Relaxed) {
            assert!(
                Instant::now() < deadline,
                "the queued client is served once descriptors free up"
            );
            f.pump(1);
            client.dispatch();
        }
    });
}
