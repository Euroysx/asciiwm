use std::collections::{BTreeMap, HashMap};
use std::os::fd::AsFd as _;
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::time::Duration;

use smithay::output::Output;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{
    EventLoop, Interest, LoopHandle, Mode, PostAction, RegistrationToken,
};
use smithay::reexports::wayland_server::backend::GlobalId;

use asciiwm::config::{Config, KeyboardLayout};

use super::client::{Client, ClientId};
use super::headless;
use super::server::Server;
use crate::state::{ClientState, AsciiWm};

pub struct Fixture {
    pub event_loop: EventLoop<'static, FixtureState>,
    pub handle: LoopHandle<'static, FixtureState>,
    pub state: FixtureState,
    client_tokens: HashMap<ClientId, RegistrationToken>,
    output_globals: HashMap<String, GlobalId>,
    baseline: BTreeMap<String, usize>,
    skip_baseline: bool,
}

pub struct FixtureState {
    pub server: Server,
    pub clients: Vec<Client>,
}

impl Fixture {
    pub fn new() -> Self {
        Self::with_config(Config::default())
    }

    pub fn with_config(config: Config) -> Self {
        Self::with_config_for(config, false)
    }

    pub fn with_config_for(config: Config, nested: bool) -> Self {
        Self::with_server(Server::new((config, Vec::new()), nested))
    }

    pub fn with_system_keyboard(config: Config, system: KeyboardLayout) -> Self {
        Self::with_server(Server::with_system_keyboard(
            (config, Vec::new()),
            Some(system),
            false,
        ))
    }

    fn with_server(server: Server) -> Self {
        let event_loop = EventLoop::try_new().unwrap();
        let handle = event_loop.handle();

        let fd = server.event_loop.as_fd().try_clone_to_owned().unwrap();
        let source = Generic::new(fd, Interest::READ, Mode::Level);
        handle
            .insert_source(source, |_, _, state: &mut FixtureState| {
                state.server.dispatch();
                Ok(PostAction::Continue)
            })
            .unwrap();

        let state = FixtureState {
            server,
            clients: Vec::new(),
        };

        let baseline = state.server.state.debug_counters();

        Self {
            event_loop,
            handle,
            state,
            client_tokens: HashMap::new(),
            output_globals: HashMap::new(),
            baseline,
            skip_baseline: false,
        }
    }

    pub fn dispatch(&mut self) {
        self.event_loop
            .dispatch(Duration::ZERO, &mut self.state)
            .unwrap();
    }

    pub fn state(&mut self) -> &mut AsciiWm {
        &mut self.state.server.state
    }

    pub fn counters(&mut self) -> BTreeMap<String, usize> {
        self.state().debug_counters()
    }

    pub fn settle_to(&mut self, target: &BTreeMap<String, usize>) {
        for _ in 0..200 {
            if self.state().debug_counters() == *target {
                return;
            }
            self.pump(1);
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if self.state().debug_counters() == *target {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
            self.pump(1);
        }
    }

    pub fn skip_baseline_check(&mut self) {
        self.skip_baseline = true;
    }

    pub fn touch_all_windows(&mut self) {
        let windows: Vec<_> = self
            .state()
            .stage
            .windows()
            .filter_map(|w| w.client())
            .cloned()
            .collect();
        for window in &windows {
            self.state().touch_young_window(window);
        }
    }

    pub fn add_output(&mut self, n: u8, size: (u16, u16)) -> Output {
        let (output, global) = headless::add_output(self.state(), n, size);
        self.output_globals.insert(output.name(), global);
        output
    }

    pub fn hotplug_output(&mut self, n: u8, size: (u16, u16)) -> Output {
        let saved = self.state().saved_camera_state_over(HashMap::new());
        let (output, global) = headless::add_output_with_saved(self.state(), n, size, &saved);
        self.output_globals.insert(output.name(), global);
        output
    }

    pub fn add_output_scaled(&mut self, n: u8, size: (u16, u16), scale: f64) -> Output {
        let (output, global) = headless::add_output_scaled(self.state(), n, size, scale);
        self.output_globals.insert(output.name(), global);
        output
    }

    pub fn add_output_sized(&mut self, n: u8, size: (u16, u16), size_mm: (i32, i32)) -> Output {
        let (output, global) = headless::add_output_sized(self.state(), n, size, size_mm);
        self.output_globals.insert(output.name(), global);
        output
    }

    pub fn remove_output(&mut self, output: &Output) {
        let is_last = self.state().space.outputs().count() == 1;
        let dh = self.state().display_handle.clone();
        self.state().output_disconnected(output, is_last);
        self.state().output_globals.remove(&output.name());
        let global = self.output_globals.remove(&output.name()).unwrap();
        dh.disable_global::<AsciiWm>(global.clone());
        self.pump(3);
        dh.remove_global::<AsciiWm>(global);
        self.pump(3);
    }

    pub fn add_client(&mut self) -> ClientId {
        self.connect_client(ClientState::default())
    }

    pub fn add_restricted_client(&mut self) -> ClientId {
        self.connect_client(ClientState {
            is_restricted: true,
            ..ClientState::default()
        })
    }

    pub fn add_x_bridge_client(&mut self) -> ClientId {
        self.connect_client(ClientState {
            is_x_bridge: true,
            ..ClientState::default()
        })
    }

    fn connect_client(&mut self, data: ClientState) -> ClientId {
        let (sock1, sock2) = UnixStream::pair().unwrap();
        self.state.server.insert_client(sock1, data);

        let client = Client::new(sock2);
        let id = client.id;

        let fd = client.event_loop.as_fd().try_clone_to_owned().unwrap();
        let source = Generic::new(fd, Interest::READ, Mode::Level);
        let token = self
            .handle
            .insert_source(source, move |_, _, state: &mut FixtureState| {
                state.client(id).dispatch();
                Ok(PostAction::Continue)
            })
            .unwrap();
        self.client_tokens.insert(id, token);

        self.state.clients.push(client);
        self.roundtrip(id);
        id
    }

    pub fn kill_client(&mut self, id: ClientId) {
        if let Some(token) = self.client_tokens.remove(&id) {
            self.handle.remove(token);
        }
        self.state.clients.retain(|c| c.id != id);
    }

    pub fn pump(&mut self, rounds: usize) {
        for _ in 0..rounds {
            self.state.server.dispatch();
        }
    }

    pub fn client(&mut self, id: ClientId) -> &mut Client {
        self.state.client(id)
    }

    pub fn roundtrip(&mut self, id: ClientId) {
        let client = self.state.client(id);
        let data = client.send_sync();
        while !data.done.load(Ordering::Relaxed) {
            self.dispatch();
            self.state.server.dispatch();
            self.state.client(id).dispatch();
        }
    }

    pub fn double_roundtrip(&mut self, id: ClientId) {
        self.roundtrip(id);
        self.roundtrip(id);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if std::thread::panicking() || self.skip_baseline {
            return;
        }

        self.touch_all_windows();
        for id in self.client_tokens.keys().copied().collect::<Vec<_>>() {
            self.kill_client(id);
        }

        let active = self
            .state()
            .space
            .outputs()
            .map(|o| o.name())
            .collect::<std::collections::HashSet<_>>();
        let names = self
            .state()
            .output_globals
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        let dh = self.state().display_handle.clone();
        for name in names {
            if active.contains(&name)
                && let Some(global) = self.state().output_globals.remove(&name)
            {
                dh.disable_global::<AsciiWm>(global.clone());
                dh.remove_global::<AsciiWm>(global);
            }
        }

        let baseline = std::mem::take(&mut self.baseline);
        self.settle_to(&baseline);

        assert_eq!(
            self.state().debug_counters(),
            baseline,
            "fixture teardown left compositor state above baseline — a \
             window/surface/client-keyed collection leaked (see \
             AsciiWm::debug_counters); tear the scenario down cleanly or call \
             skip_baseline_check"
        );
    }
}

impl FixtureState {
    pub fn client(&mut self, id: ClientId) -> &mut Client {
        self.clients.iter_mut().find(|c| c.id == id).unwrap()
    }
}
