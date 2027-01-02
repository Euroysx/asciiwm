mod beat;
mod backend;
mod decorations;
mod grabs;
mod handlers;
mod input;
mod ipc;
mod listener;
mod region;
mod render;
mod signals;
mod state;
mod surface_tree;
mod title_glow;
mod title_letters;
#[cfg(test)]
mod tests;
mod xwayland;

use clap::Parser;
use state::AsciiWm;

#[doc = " A trackpad-first infinite canvas Wayland compositor."]
#[doc = ""]
#[doc = " Without a subcommand it starts the compositor, with the udev backend on a TTY"]
#[doc = " and the winit one in a window on another desktop. `msg` controls a running"]
#[doc = " asciiwm over its IPC socket."]
#[derive(Parser)]
#[command(
    name = "asciiwm",
    version,
    after_help = concat!("Documentation & source: ", env!("CARGO_PKG_REPOSITORY"))
)]
struct Cli {
    #[doc = " Backend to use (default: udev on a TTY, winit in a window on another"]
    #[doc = " desktop)"]
    #[arg(long, value_name = "udev|winit")]
    backend: Option<String>,
    #[doc = " Use this config file instead of the default one"]
    #[arg(long, value_name = "PATH")]
    config: Option<std::path::PathBuf>,
    #[doc = " Check the config and exit"]
    #[arg(long)]
    check_config: bool,
    #[doc = " Use this session file instead of the default one. With it, asciiwm in a"]
    #[doc = " window on another desktop saves and restores the session too, which it"]
    #[doc = " skips otherwise"]
    #[arg(long, value_name = "PATH")]
    session_file: Option<std::path::PathBuf>,
    #[command(subcommand)]
    command: Option<Sub>,
}

#[derive(clap::Subcommand)]
enum Sub {
    #[doc = " Send a command to the running asciiwm over its IPC socket."]
    #[doc = ""]
    #[doc = " Reaches the asciiwm of the session it runs in (`WAYLAND_DISPLAY`)."]
    #[doc = " `ASCIIWM_SOCKET` names another socket and wins."]
    #[doc = ""]
    #[doc = " Most window commands find their window by part of its `app_id` (upper"]
    #[doc = " and lower case are the same) or by `--id <n>`, the number `state`"]
    #[doc = " prints. `move`, `resize`, `opacity` and `pin` take `--id` only. With"]
    #[doc = " neither, a command acts on the focused window, except"]
    #[doc = " `relaunch-command`. An `app_id` never finds a widget: use `--id`."]
    #[doc = ""]
    #[doc = " `--json` prints the JSON reply. A command that fails prints an error and"]
    #[doc = " exits with a code other than 0. Without `--json` the error goes to"]
    #[doc = " stderr, with `--json` the `{\"Err\":...}` reply goes to stdout."]
    Msg {
        #[doc = " Print the JSON reply"]
        #[arg(long, global = true)]
        json: bool,
        #[command(subcommand)]
        msg: ipc::client::Msg,
    },
}

#[cfg(feature = "profile-with-tracy-allocations")]
#[global_allocator]
static GLOBAL: tracy_client::ProfiledAllocator<std::alloc::System> =
    tracy_client::ProfiledAllocator::new(std::alloc::System, 100);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    if let Some(Sub::Msg { json, msg }) = &cli.command {
        if let Err(e) = ipc::client::run(msg, *json) {
            eprintln!("asciiwm msg: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }

    signals::block_early()?;

    #[cfg(feature = "profile-with-tracy")]
    tracy_client::Client::start();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::builder()
                .with_default_directive(tracing_subscriber::filter::LevelFilter::INFO.into())
                .from_env_lossy(),
        )
        .init();

    state::raise_nofile_limit();

    if let Some(path) = &cli.config {
        asciiwm::config::set_config_path(path);
        let resolved = asciiwm::config::config_path();
        let problem = match std::fs::metadata(&resolved) {
            Ok(m) if m.is_dir() => Some("is a directory".to_string()),
            Ok(_) => None,
            Err(e) => Some(e.to_string()),
        };
        if let Some(problem) = problem {
            eprintln!("asciiwm: --config {}: {problem}", resolved.display());
            std::process::exit(1);
        }
    }

    if cli.check_config {
        let warnings = match asciiwm::config::Config::check_from(&asciiwm::config::config_path()) {
            Ok(warnings) => warnings,
            Err(e) => {
                eprintln!("asciiwm: {e}");
                std::process::exit(1);
            }
        };
        match warnings.len() {
            0 => println!("Config OK"),
            n => println!("Config OK, {n} warning(s)"),
        }
        return Ok(());
    }

    let backend_name = cli.backend.clone().unwrap_or_else(|| {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some() {
            "winit".to_string()
        } else {
            "udev".to_string()
        }
    });
    let nested = backend_name != "udev";

    let mut event_loop: smithay::reexports::calloop::EventLoop<AsciiWm> =
        smithay::reexports::calloop::EventLoop::try_new()?;

    signals::listen(&event_loop.handle());

    let display = smithay::reexports::wayland_server::Display::<AsciiWm>::new()?;

    let mut data = AsciiWm::new(
        display.handle(),
        event_loop.handle(),
        event_loop.get_signal(),
        nested,
    );

    data.warm_desktop_entry_cache();

    data.session_store.path = match &cli.session_file {
        Some(path) => Some(path.clone()),
        None if !nested => asciiwm::session::default_session_path(),
        None => None,
    };
    data.state_file.dir = state::state_file_dir_for(
        &backend_name,
        std::env::var("XDG_RUNTIME_DIR")
            .ok()
            .map(std::path::PathBuf::from),
    );
    data.load_session();

    match backend_name.as_str() {
        "udev" => backend::udev::init_udev(&mut event_loop, &mut data)?,
        _ => backend::winit::init_winit(&mut event_loop, &mut data)?,
    }

    data.apply_restored_focus();

    let display_source = smithay::reexports::calloop::generic::Generic::new(
        display,
        smithay::reexports::calloop::Interest::READ,
        smithay::reexports::calloop::Mode::Level,
    );
    event_loop
        .handle()
        .insert_source(display_source, |_, display, data: &mut AsciiWm| {
            unsafe { display.get_mut() }.dispatch_clients(data).ok();
            Ok(smithay::reexports::calloop::PostAction::Continue)
        })?;

    let listening_socket =
        smithay::reexports::wayland_server::ListeningSocket::bind_auto("wayland", 1..33)?;
    let socket_name = listening_socket
        .socket_name()
        .expect("a socket bound by name has one")
        .to_string_lossy()
        .into_owned();
    tracing::info!("Listening on WAYLAND_DISPLAY={socket_name}");
    data.set_session_env(&socket_name);

    match crate::ipc::IpcServer::new(&event_loop.handle(), &socket_name) {
        Ok(server) => data.ipc_server = Some(server),
        Err(e) => tracing::warn!("IPC server failed to start: {e}"),
    }

    let export_to_session = !nested;

    if export_to_session {
        let session_vars = [
            "WAYLAND_DISPLAY",
            "XDG_CURRENT_DESKTOP",
            "XDG_SESSION_TYPE",
            "XDG_SESSION_DESKTOP",
        ]
        .map(|name| (name, data.session_env[name].as_str()));
        let names = session_vars
            .iter()
            .map(|(k, _)| *k)
            .collect::<Vec<_>>()
            .join(" ");
        let cmd = format!(
            "systemctl --user import-environment {names}; \
             hash dbus-update-activation-environment 2>/dev/null && \
             dbus-update-activation-environment {names}"
        );
        match std::process::Command::new("/bin/sh")
            .args(["-c", &cmd])
            .envs(session_vars.iter().copied())
            .spawn()
        {
            Ok(mut child) => {
                if let Err(e) = child.wait() {
                    tracing::warn!("Error waiting for environment import: {e}");
                }
            }
            Err(e) => tracing::warn!("Failed to import environment: {e}"),
        }
    }

    if let Err(e) = sd_notify::notify(true, &[sd_notify::NotifyState::Ready]) {
        tracing::warn!("Failed to send READY=1 to systemd: {e}");
    }

    listener::listen_wayland(&event_loop.handle(), listening_socket)?;

    data.watch_config(asciiwm::config::config_path());

    event_loop.handle().insert_source(
        smithay::reexports::calloop::timer::Timer::from_duration(std::time::Duration::from_secs(1)),
        |_, _, data: &mut AsciiWm| {
            crate::render::send_frame_callbacks_fallback(data);
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(
                std::time::Duration::from_secs(1),
            )
        },
    )?;

    xwayland::setup(&mut data, export_to_session);

    unsafe { libc::signal(libc::SIGCHLD, libc::SIG_IGN) };

    let autostart = data.autostart.clone();
    event_loop.handle().insert_source(
        smithay::reexports::calloop::timer::Timer::from_duration(std::time::Duration::from_millis(
            100,
        )),
        move |_, _, data: &mut AsciiWm| {
            data.start_restored_relaunches();
            for cmd in &autostart {
                tracing::info!("Autostart: {cmd}");
                state::spawn_command(cmd, &data.config.child_env);
            }
            smithay::reexports::calloop::timer::TimeoutAction::Drop
        },
    )?;

    tracing::info!("Starting event loop — launch apps with: WAYLAND_DISPLAY={socket_name} <app>");
    let run_result = event_loop.run(None, &mut data, |data| {
        data.keep_up_canvas_box();
        data.settle_sharp_zoom(std::time::Instant::now());
        backend::udev::render_if_needed(data);
        let now = std::time::Instant::now();
        data.sweep_marks(now);
        data.sweep_pending_relaunches(now);
        data.refresh_and_flush_clients();
        data.session_store_watch_cameras();
    });

    data.remove_state_file();

    run_result?;
    Ok(())
}
