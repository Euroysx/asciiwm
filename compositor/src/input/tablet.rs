use smithay::{
    backend::input::{
        ButtonState, Device, DeviceCapability, Event, InputBackend, InputTime, PointerButtonEvent,
        ProximityState, TabletToolButtonEvent, TabletToolEvent, TabletToolProximityEvent,
        TabletToolTipEvent, TabletToolTipState,
    },
    input::tablet::{TabletDescriptor, TabletSeatTrait, tool},
    output::Output,
    reexports::input::Device as LibinputDevice,
    utils::SERIAL_COUNTER,
};

use crate::input::touch::{as_libinput_device, is_internal_output, physical_size_matches};
use crate::state::{AsciiWm, output_state};
use asciiwm::canvas::{ScreenPos, screen_to_canvas};

pub struct TabletTipButtonEvent<I: InputBackend> {
    event: I::TabletToolTipEvent,
    state: ButtonState,
}

impl<I: InputBackend> TabletTipButtonEvent<I> {
    pub fn new(event: I::TabletToolTipEvent, state: ButtonState) -> Self {
        Self { event, state }
    }
}

impl<I: InputBackend> Event<I> for TabletTipButtonEvent<I> {
    fn time(&self) -> InputTime {
        <I::TabletToolTipEvent as Event<I>>::time(&self.event)
    }
    fn device(&self) -> <I as InputBackend>::Device {
        <I::TabletToolTipEvent as Event<I>>::device(&self.event)
    }
}

impl<I: InputBackend> PointerButtonEvent<I> for TabletTipButtonEvent<I> {
    fn button_code(&self) -> u32 {
        0x110
    }
    fn state(&self) -> ButtonState {
        self.state
    }
}

fn changed_axes<I: InputBackend>(event: &impl TabletToolEvent<I>) -> tool::AxisFrame {
    tool::AxisFrame {
        pressure: event.pressure_has_changed().then(|| event.pressure()),
        distance: event.distance_has_changed().then(|| event.distance()),
        tilt: event.tilt_has_changed().then(|| event.tilt()),
        rotation: event.rotation_has_changed().then(|| event.rotation()),
        slider: event.slider_has_changed().then(|| event.slider_position()),
        wheel: event
            .wheel_has_changed()
            .then(|| (event.wheel_delta(), event.wheel_delta_discrete())),
    }
}

impl AsciiWm {
    pub fn on_device_added<I: InputBackend>(&mut self, device: &I::Device) {
        if device.has_capability(DeviceCapability::TabletTool) {
            let tablet_seat = self.seat.tablet_seat();
            let desc = TabletDescriptor::from(device);
            if tablet_seat.get_tablet(&desc).is_none() {
                tablet_seat.add_wp_tablet(&self.display_handle, &desc);
            }
        }
    }

    pub fn on_device_removed<I: InputBackend>(&mut self, device: &I::Device) {
        if device.has_capability(DeviceCapability::TabletTool) {
            let tablet_seat = self.seat.tablet_seat();
            let desc = TabletDescriptor::from(device);
            tablet_seat.remove_tablet(&desc);
            if tablet_seat.count_tablets() == 0 {
                tablet_seat.clear_tools();
            }
        }
    }

    pub fn on_tablet_tool_axis<I: InputBackend>(&mut self, event: I::TabletToolAxisEvent)
    where
        I::Device: 'static,
    {
        let Some(output) = self.tablet_output_for_device::<I>(&event.device()) else {
            return;
        };
        let Some(output_geo) = self.space.output_geometry(&output) else {
            return;
        };

        let screen_pos = super::event_screen_pos::<I, _>(&output, output_geo.size, &event);

        let (camera, zoom) = {
            let os = output_state(&output);
            (os.camera, os.zoom)
        };
        let canvas_pos = screen_to_canvas(ScreenPos(screen_pos), camera, zoom).0;

        self.focused_output = Some(output.clone());
        self.cursor.hidden_by_touch = false;

        let serial = SERIAL_COUNTER.next_serial();
        let time = event.time();

        self.pointer_pen = Some(event.tool());
        let (under, canvas_pos) =
            self.dispatch_absolute_motion(&output, screen_pos, canvas_pos, serial, time);

        let tablet_seat = self.seat.tablet_seat();
        if let Some(tool) = tablet_seat.get_tool(&event.tool()) {
            tool.axis(self, changed_axes(&event));
            tool.motion(
                self,
                under,
                &tool::MotionEvent {
                    location: canvas_pos,
                    serial,
                    time,
                },
            );
            tool.frame(self, time);
        }
    }

    pub fn on_tablet_tool_proximity<I: InputBackend>(&mut self, event: I::TabletToolProximityEvent)
    where
        I::Device: 'static,
    {
        let Some(output) = self.tablet_output_for_device::<I>(&event.device()) else {
            return;
        };
        let Some(output_geo) = self.space.output_geometry(&output) else {
            return;
        };

        let screen_pos = super::event_screen_pos::<I, _>(&output, output_geo.size, &event);

        let (camera, zoom) = {
            let os = output_state(&output);
            (os.camera, os.zoom)
        };
        let canvas_pos = screen_to_canvas(ScreenPos(screen_pos), camera, zoom).0;

        let serial = SERIAL_COUNTER.next_serial();
        let time = event.time();

        match event.state() {
            ProximityState::In => {
                self.focused_output = Some(output.clone());
                self.cursor.hidden_by_touch = false;
                self.pointer_pen = Some(event.tool());
            }
            ProximityState::Out => self.pointer_pen = None,
        }

        let under = self.pointer_focus_under_pick(screen_pos, canvas_pos);

        let tablet_seat = self.seat.tablet_seat();
        let display_handle = self.display_handle.clone();
        let tool = tablet_seat
            .get_tool(&event.tool())
            .unwrap_or_else(|| tablet_seat.add_wp_tool(self, &display_handle, &event.tool()));
        match event.state() {
            ProximityState::In => {
                let Some(tablet) = tablet_seat.get_tablet(&TabletDescriptor::from(&event.device()))
                else {
                    return;
                };
                tool.proximity_in(
                    self,
                    under,
                    tablet,
                    &tool::ProximityInEvent {
                        location: canvas_pos,
                        axis: Some(changed_axes(&event)),
                        serial,
                        time,
                    },
                );
            }
            ProximityState::Out => {
                tool.proximity_out(self, &tool::ProximityOutEvent { serial, time });
            }
        }
        tool.frame(self, time);
        if event.state() == ProximityState::Out {
            self.reseat_pointer_after_pen(&tool, time);
        }
    }

    pub fn on_tablet_tool_tip<I: InputBackend>(&mut self, event: I::TabletToolTipEvent) {
        let tool = self.seat.tablet_seat().get_tool(&event.tool());
        self.pointer_pen = Some(event.tool());

        let serial = SERIAL_COUNTER.next_serial();
        let time = event.time();

        let button_state = match event.tip_state() {
            TabletToolTipState::Down => {
                if let Some(tool) = &tool {
                    tool.down(self, &tool::DownEvent { serial, time });
                }
                ButtonState::Pressed
            }
            TabletToolTipState::Up => {
                if let Some(tool) = &tool {
                    tool.up(self, &tool::UpEvent { serial, time });
                }
                ButtonState::Released
            }
        };
        if let Some(tool) = &tool {
            tool.frame(self, time);
        }

        self.on_pointer_button::<I, _>(
            TabletTipButtonEvent::new(event, button_state),
            self.pointer_at_pen().then_some(serial),
        );
    }

    pub fn on_tablet_tool_button<I: InputBackend>(&mut self, event: I::TabletToolButtonEvent) {
        let tablet_seat = self.seat.tablet_seat();

        if let Some(tool) = tablet_seat.get_tool(&event.tool()) {
            let time = event.time();
            tool.button(
                self,
                &tool::ButtonEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    button: event.button(),
                    state: event.button_state(),
                    time,
                },
            );
            tool.frame(self, time);
        }
    }

    pub(crate) fn tablet_output_for_device<I: InputBackend>(
        &self,
        device: &I::Device,
    ) -> Option<Output>
    where
        I::Device: 'static,
    {
        if let Some(name) = self.config.tablet.map_to_output.as_deref()
            && let Some(o) = self.output_by_name(name)
        {
            return Some(o);
        }

        let libinput_device = as_libinput_device::<I>(device);

        if let Some(name) = libinput_device.and_then(LibinputDevice::output_name)
            && let Some(o) = self.output_by_name(&name)
        {
            return Some(o);
        }

        let mut outputs = self.space.outputs();
        let first = outputs.next().cloned();
        if outputs.next().is_none() {
            return first;
        }

        if let Some((dev_w, dev_h)) = libinput_device.and_then(LibinputDevice::size)
            && let Some(o) = self.space.outputs().find(|o| {
                let size = o.physical_properties().size;
                physical_size_matches(size.w as f64, size.h as f64, dev_w, dev_h)
            })
        {
            return Some(o.clone());
        }

        if let Some(o) = self.space.outputs().find(|o| is_internal_output(&o.name())) {
            return Some(o.clone());
        }

        first
    }
}
