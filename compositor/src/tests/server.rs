use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{EventLoop, Interest, Mode, PostAction};
use smithay::reexports::wayland_server::Display;

use asciiwm::config::{Config, KeyboardLayout};

use crate::state::{ClientState, AsciiWm};

pub struct Server {
    pub event_loop: EventLoop<'static, AsciiWm>,
    pub state: AsciiWm,
    display: Display<AsciiWm>,
    pub clock: Instant,
}

impl Server {
    pub fn new(config: (Config, Vec<String>), nested: bool) -> Self {
        Self::with_system_keyboard(config, None, nested)
    }

    pub fn with_system_keyboard(
        config: (Config, Vec<String>),
        system_keyboard: Option<KeyboardLayout>,
        nested: bool,
    ) -> Self {
        let event_loop = EventLoop::try_new().unwrap();
        let handle = event_loop.handle();
        let mut display = Display::<AsciiWm>::new().unwrap();
        let dh = display.handle();

        let state = AsciiWm::new_with_config(
            dh,
            handle.clone(),
            event_loop.get_signal(),
            config,
            system_keyboard,
            nested,
        );

        let poll_fd = display.backend().poll_fd().try_clone_to_owned().unwrap();
        let source = Generic::new(poll_fd, Interest::READ, Mode::Level);
        handle
            .insert_source(source, |_, _, _: &mut AsciiWm| Ok(PostAction::Continue))
            .unwrap();

        Self {
            event_loop,
            state,
            display,
            clock: Instant::now() + Duration::from_secs(3600),
        }
    }

    pub fn dispatch(&mut self) {
        self.event_loop
            .dispatch(Duration::ZERO, &mut self.state)
            .unwrap();

        self.display.dispatch_clients(&mut self.state).ok();

        self.state.keep_up_canvas_box();
        self.state.settle_sharp_zoom(self.clock);
        self.state.refresh_and_flush_clients();
        self.state.session_store_watch_cameras();

        #[cfg(debug_assertions)]
        self.state.verify_stage_invariants();
    }

    pub fn dispatch_clients(&mut self) {
        self.display.dispatch_clients(&mut self.state).ok();
    }

    pub fn insert_client(&mut self, stream: UnixStream, data: ClientState) {
        self.state
            .display_handle
            .insert_client(stream, Arc::new(data))
            .unwrap();
    }
}
