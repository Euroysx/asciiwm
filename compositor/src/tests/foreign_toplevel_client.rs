use std::cmp::min;
use std::sync::{Arc, Mutex};

use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, Proxy as _, QueueHandle};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

use super::client::{Client, State};

#[derive(Debug, Clone, PartialEq)]
pub enum HandleEvent {
    Enter(WlOutput),
    Leave(WlOutput),
    Done,
}

#[derive(Default)]
pub struct HandleLog {
    pub app_id: Option<String>,
    pub events: Vec<HandleEvent>,
    own_in_batch: bool,
    other_in_batch: bool,
}

impl HandleLog {
    fn output_event(&mut self, output: &WlOutput, event: HandleEvent) {
        if output.data::<Taskbar>().is_some() {
            self.own_in_batch = true;
            self.events.push(event);
        } else {
            self.other_in_batch = true;
        }
    }

    fn done(&mut self) {
        if self.own_in_batch || !self.other_in_batch {
            self.events.push(HandleEvent::Done);
        }
        self.own_in_batch = false;
        self.other_in_batch = false;
    }
}

type Handle = Arc<Mutex<HandleLog>>;

pub struct BoundOutput {
    pub registry_name: u32,
    pub wl_output: WlOutput,
    pub name: Option<String>,
}

#[derive(Default)]
pub struct TaskbarLog {
    registry: Option<WlRegistry>,
    manager_global: Option<(u32, u32)>,
    unbound_outputs: Vec<(u32, u32)>,
    outputs_bound: bool,
    pub outputs: Vec<BoundOutput>,
    pub handles: Vec<Handle>,
}

pub type Taskbar = Arc<Mutex<TaskbarLog>>;

impl TaskbarLog {
    pub fn wl_outputs(&self, name: &str) -> Vec<WlOutput> {
        self.outputs
            .iter()
            .filter(|o| o.name.as_deref() == Some(name))
            .map(|o| o.wl_output.clone())
            .collect()
    }

    pub fn registry_name(&self, name: &str) -> u32 {
        self.outputs
            .iter()
            .find(|o| o.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no wl_output named {name}"))
            .registry_name
    }

    pub fn events_of(&self, app_id: &str) -> Vec<HandleEvent> {
        let mut handles = self
            .handles
            .iter()
            .map(|h| h.lock().unwrap())
            .filter(|h| h.app_id.as_deref() == Some(app_id));
        let handle = handles
            .next()
            .unwrap_or_else(|| panic!("no handle for {app_id}"));
        assert!(handles.next().is_none(), "two handles for {app_id}");
        handle.events.clone()
    }
}

impl Client {
    pub fn bind_taskbar_globals(&mut self) -> Taskbar {
        let taskbar = Taskbar::default();
        let registry = self.display.get_registry(&self.qh, taskbar.clone());
        taskbar.lock().unwrap().registry = Some(registry);
        self.flush();
        taskbar
    }

    pub fn bind_taskbar_outputs(&mut self, taskbar: &Taskbar) {
        let mut log = taskbar.lock().unwrap();
        log.outputs_bound = true;
        for (name, version) in std::mem::take(&mut log.unbound_outputs) {
            bind_output(&mut log, taskbar, name, version, &self.qh);
        }
        drop(log);
        self.flush();
    }

    pub fn bind_taskbar_manager(&mut self, taskbar: &Taskbar) {
        let log = taskbar.lock().unwrap();
        let (name, version) = log.manager_global.expect("the manager global is announced");
        let _: ZwlrForeignToplevelManagerV1 = log.registry.as_ref().unwrap().bind(
            name,
            min(version, ZwlrForeignToplevelManagerV1::interface().version),
            &self.qh,
            taskbar.clone(),
        );
        drop(log);
        self.flush();
    }

    pub fn bind_taskbar_output_again(&mut self, taskbar: &Taskbar, registry_name: u32) {
        let mut log = taskbar.lock().unwrap();
        bind_output(&mut log, taskbar, registry_name, 4, &self.qh);
        drop(log);
        self.flush();
    }
}

fn bind_output(
    log: &mut TaskbarLog,
    taskbar: &Taskbar,
    name: u32,
    version: u32,
    qh: &QueueHandle<State>,
) {
    let wl_output = log.registry.as_ref().unwrap().bind(
        name,
        min(version, WlOutput::interface().version),
        qh,
        taskbar.clone(),
    );
    log.outputs.push(BoundOutput {
        registry_name: name,
        wl_output,
        name: None,
    });
}

impl Dispatch<WlRegistry, Taskbar> for State {
    fn event(
        _state: &mut Self,
        _registry: &WlRegistry,
        event: wl_registry::Event,
        taskbar: &Taskbar,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        let mut log = taskbar.lock().unwrap();
        if interface == ZwlrForeignToplevelManagerV1::interface().name {
            log.manager_global = Some((name, version));
        } else if interface == WlOutput::interface().name {
            if log.outputs_bound {
                bind_output(&mut log, taskbar, name, version, qh);
            } else {
                log.unbound_outputs.push((name, version));
            }
        }
    }
}

impl Dispatch<WlOutput, Taskbar> for State {
    fn event(
        _state: &mut Self,
        wl_output: &WlOutput,
        event: wl_output::Event,
        taskbar: &Taskbar,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            let mut log = taskbar.lock().unwrap();
            let bound = log
                .outputs
                .iter_mut()
                .find(|o| &o.wl_output == wl_output)
                .expect("a wl_output this client bound");
            bound.name = Some(name);
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, Taskbar> for State {
    fn event(
        _state: &mut Self,
        _manager: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        taskbar: &Taskbar,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            let handle = toplevel.data::<Handle>().unwrap().clone();
            taskbar.lock().unwrap().handles.push(handle);
        }
    }

    wayland_client::event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, Handle::default()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, Handle> for State {
    fn event(
        _state: &mut Self,
        _handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        log: &Handle,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let mut log = log.lock().unwrap();
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => log.app_id = Some(app_id),
            zwlr_foreign_toplevel_handle_v1::Event::OutputEnter { output } => {
                log.output_event(&output, HandleEvent::Enter(output.clone()));
            }
            zwlr_foreign_toplevel_handle_v1::Event::OutputLeave { output } => {
                log.output_event(&output, HandleEvent::Leave(output.clone()));
            }
            zwlr_foreign_toplevel_handle_v1::Event::Done => log.done(),
            _ => (),
        }
    }
}
