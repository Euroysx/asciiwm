use std::collections::HashSet;
use std::time::Duration;

use asciiwm::config::{BTN_LEFT, Config};
use smithay::backend::input::TouchSlot;
use smithay::input::dnd::DnDGrab;
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_data_source::WlDataSource;
use smithay::utils::{Logical, Physical, Point};
use wayland_client::protocol::wl_surface::WlSurface as ClientSurface;
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use super::client::{ClientId, DataDeviceEvent, DataSourceEvent, LayerConfigureProps, TouchEvent};
use super::input_backend::{
    FakeDevice, pointer_relative_motion, pointer_to, press, touch_cancel, touch_down,
    touch_down_screen_at, touch_down_screen_from, touch_motion, touch_motion_screen_at,
    touch_motion_screen_from, touch_up, touch_up_from,
};
use super::session_lock::confirm_lock;
use super::touch_output::{left_panel, two_panels};
use super::{
    Fixture, canvas_loc, config, give_ssd, map_top_layer, map_window, park_view, window_by_app_id,
};
use crate::state::{AsciiWm, FocusTarget, StageWindow, output_state};

const A_AT: Point<i32, Logical> = Point::new(100, 100);
const B_AT: Point<i32, Logical> = Point::new(1000, 100);
const ON_A: Point<f64, Logical> = Point::new(300.0, 250.0);
const ON_B: Point<f64, Logical> = Point::new(1200.0, 250.0);
const ON_CANVAS: Point<f64, Logical> = Point::new(700.0, 700.0);

struct Scene {
    f: Fixture,
    a: ClientId,
    a_surface: ClientSurface,
    b: ClientId,
    b_surface: ClientSurface,
}

fn scene(config: Config) -> Scene {
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    let a = f.add_client();
    let b = f.add_client();
    let a_surface = map_window(&mut f, a, "a", (400, 300));
    let b_surface = map_window(&mut f, b, "b", (400, 300));
    for (app_id, at) in [("a", A_AT), ("b", B_AT)] {
        let window = window_by_app_id(&mut f, app_id).unwrap();
        f.state()
            .map_window(StageWindow::Client(window), canvas_loc(at), false);
    }
    park_view(&mut f, Point::from((0.0, 0.0)), 1.0);
    for id in [a, b] {
        f.client(id).get_data_device();
        f.double_roundtrip(id);
    }
    Scene {
        f,
        a,
        a_surface,
        b,
        b_surface,
    }
}

fn touch_unbound() -> Config {
    config("[bindings]\ndisable_defaults = [\"touch\"]\n")
}

impl Scene {
    fn past_holdback(&mut self) {
        std::thread::sleep(Duration::from_millis(80));
        self.f.pump(5);
        self.f.roundtrip(self.a);
    }

    fn down_serial(&mut self, id: i32) -> u32 {
        let serials = &self.f.client(self.a).state.touch_down_serials;
        serials
            .iter()
            .rfind(|(down, _)| *down == id)
            .map(|&(_, serial)| serial)
            .unwrap_or_else(|| {
                panic!("precondition: a got no down for touch point {id}: {serials:?}")
            })
    }

    fn start_drag(&mut self, serial: u32) {
        let surface = self.a_surface.clone();
        let icon = self.f.client(self.a).create_icon_surface();
        self.f
            .client(self.a)
            .start_drag_with_icon(&surface, Some(&icon), serial);
        self.f.roundtrip(self.a);
    }

    fn finger_to(&mut self, to: Point<f64, Logical>) {
        touch_motion(&mut self.f, to, 0);
        self.f.state().frame_touch_if_owed();
        self.f.double_roundtrip(self.b);
    }

    fn lift(&mut self) {
        touch_up(&mut self.f, 0);
        self.f.state().frame_touch_if_owed();
        self.f.roundtrip(self.b);
        self.f.roundtrip(self.a);
    }

    fn b_enter(&self) -> DataDeviceEvent {
        DataDeviceEvent::Enter {
            surface: self.b_surface.clone(),
        }
    }

    fn b_drag_events(&mut self) -> Vec<DataDeviceEvent> {
        self.f.client(self.b).state.data_device_events.clone()
    }

    fn assert_drag_over(&mut self) {
        assert!(
            !self.f.state().seat.get_touch().unwrap().is_grabbed(),
            "no touch grab may outlive the drag"
        );
        assert!(
            self.f.state().dnd_icon.is_none(),
            "the drag's icon must go with it"
        );
    }

    fn assert_refused(&mut self, slot: u32) -> Vec<(TouchEvent, i32)> {
        assert_eq!(
            self.f.client(self.a).state.data_source_events,
            [DataSourceEvent::Cancelled],
            "the refused drag's source must be cancelled"
        );
        let output = self.f.state().active_output().unwrap();
        assert_eq!(
            self.f.state().touch_drag_icon_at(&output, 1.0),
            None,
            "a refused drag must leave no icon to draw"
        );
        let seen = self.f.client(self.a).state.touch_ids.len();
        touch_motion(&mut self.f, ON_B, slot);
        self.f.state().frame_touch_if_owed();
        self.f.double_roundtrip(self.b);
        touch_up(&mut self.f, slot);
        self.f.state().frame_touch_if_owed();
        self.f.roundtrip(self.b);
        self.f.roundtrip(self.a);
        for id in [self.a, self.b] {
            let events = &self.f.client(id).state.data_device_events;
            assert!(
                !events
                    .iter()
                    .any(|event| matches!(event, DataDeviceEvent::Enter { .. })),
                "no window may be offered a drop: {events:?}"
            );
        }
        self.f.client(self.a).state.touch_ids[seen..].to_vec()
    }

    fn drag_over_b(&mut self) {
        touch_down(&mut self.f, ON_A, 0);
        self.past_holdback();
        let serial = self.down_serial(0);
        self.start_drag(serial);
        self.finger_to(ON_B);
    }

    fn start_local_drag(&mut self, serial: u32) {
        let surface = self.a_surface.clone();
        let icon = self.f.client(self.a).create_icon_surface();
        self.f
            .client(self.a)
            .start_local_drag(&surface, Some(&icon), serial);
        self.f.roundtrip(self.a);
    }

    fn icons_drawn(&mut self) -> Vec<Point<i32, Physical>> {
        let state = self.f.state();
        let outputs: Vec<Output> = state.space.outputs().cloned().collect();
        outputs
            .iter()
            .filter_map(|output| state.touch_drag_icon_at(output, 1.0))
            .collect()
    }

    fn assert_drag_cancelled(&mut self) {
        self.f.roundtrip(self.a);
        self.f.roundtrip(self.b);
        assert_eq!(
            self.f.client(self.a).state.data_source_events,
            [DataSourceEvent::Cancelled],
            "the drag's source must hear it was cancelled"
        );
        assert_eq!(
            self.b_drag_events(),
            [self.b_enter(), DataDeviceEvent::Leave],
            "the window under the finger must be left, not dropped on"
        );
        assert_eq!(self.icons_drawn(), [], "no output may draw the drag's icon");
        self.assert_drag_over();
    }

    fn assert_a_tap_is_plain(&mut self) {
        let seen = self.f.client(self.a).state.touch_ids.len();
        touch_down(&mut self.f, ON_A, 0);
        self.past_holdback();
        assert_eq!(
            self.icons_drawn(),
            [],
            "an ended drag's icon must not come back under a new finger"
        );
        touch_up(&mut self.f, 0);
        self.f.state().frame_touch_if_owed();
        self.f.roundtrip(self.a);
        assert_eq!(
            self.f.client(self.a).state.touch_ids[seen..],
            [(TouchEvent::Down, 0), (TouchEvent::Up, 0)],
            "a new finger must reach the window like any other"
        );
    }
}

fn drag_slot(f: &mut Fixture) -> Option<TouchSlot> {
    f.state()
        .seat
        .get_touch()
        .unwrap()
        .with_grab(|_, grab| {
            grab.is::<DnDGrab<AsciiWm, WlDataSource, FocusTarget>>()
                .then(|| grab.start_data().slot)
        })
        .flatten()
}

fn slot(n: u32) -> TouchSlot {
    TouchSlot::from(Some(n))
}

#[test]
fn a_held_back_finger_drags_from_one_window_and_drops_on_another() {
    let mut s = scene(Config::default());
    touch_down(&mut s.f, ON_A, 0);
    s.past_holdback();
    let serial = s.down_serial(0);

    s.start_drag(serial);
    assert_eq!(
        drag_slot(&mut s.f),
        Some(slot(0)),
        "the drag must start, following the finger"
    );

    s.finger_to(ON_B);
    assert_eq!(
        s.b_drag_events(),
        [s.b_enter()],
        "the window under the finger must be offered the drop"
    );
    assert!(
        s.f.client(s.b).state.touch_events.is_empty(),
        "the drag reaches it on wl_data_device alone, not on wl_touch: {:?}",
        s.f.client(s.b).state.touch_events
    );

    s.lift();
    let b_events = s.b_drag_events();
    assert!(
        b_events.contains(&DataDeviceEvent::Drop),
        "the lift must drop onto the window under the finger: {b_events:?}"
    );
    assert_eq!(
        s.f.client(s.a).state.data_source_events,
        [DataSourceEvent::DropPerformed]
    );
    s.assert_drag_over();
}

#[test]
fn a_finger_drags_and_drops_with_no_gesture_bound() {
    let mut s = scene(touch_unbound());
    touch_down(&mut s.f, ON_A, 0);
    s.f.roundtrip(s.a);
    let serial = s.down_serial(0);
    s.start_drag(serial);

    s.finger_to(ON_B);
    s.lift();

    assert_eq!(
        s.b_drag_events(),
        [s.b_enter(), DataDeviceEvent::Drop, DataDeviceEvent::Leave]
    );
    assert_eq!(
        s.f.client(s.a).state.data_source_events,
        [DataSourceEvent::DropPerformed]
    );
    s.assert_drag_over();
}

#[test]
fn a_drag_lifted_over_bare_canvas_is_cancelled() {
    let mut s = scene(Config::default());
    touch_down(&mut s.f, ON_A, 0);
    s.past_holdback();
    let serial = s.down_serial(0);
    s.start_drag(serial);

    s.finger_to(ON_B);
    s.finger_to(ON_CANVAS);
    s.lift();

    assert_eq!(s.b_drag_events(), [s.b_enter(), DataDeviceEvent::Leave]);
    assert_eq!(
        s.f.client(s.a).state.data_source_events,
        [DataSourceEvent::Cancelled]
    );
    s.assert_drag_over();
}

#[test]
fn a_drags_lift_ends_the_touch_point_it_started_from() {
    let mut s = scene(Config::default());
    touch_down(&mut s.f, ON_A, 0);
    s.past_holdback();
    let serial = s.down_serial(0);
    s.start_drag(serial);
    s.finger_to(ON_B);

    s.lift();
    let ids = s.f.client(s.a).state.touch_ids.clone();
    assert_eq!(
        ids.last(),
        Some(&(TouchEvent::Up, 0)),
        "the window must see its touch point end: {ids:?}"
    );
    let ups = ids.iter().filter(|e| **e == (TouchEvent::Up, 0)).count();
    assert_eq!(ups, 1, "the touch point must end once: {ids:?}");
    assert!(
        s.f.client(s.b).state.touch_events.is_empty(),
        "the window dropped on gets no touch event from the drag: {:?}",
        s.f.client(s.b).state.touch_events
    );

    touch_down(&mut s.f, ON_A, 0);
    s.past_holdback();
    let mut down = HashSet::new();
    for (event, id) in s.f.client(s.a).state.touch_ids.clone() {
        match event {
            TouchEvent::Down => assert!(down.insert(id), "a second down on live point {id}"),
            TouchEvent::Up => assert!(down.remove(&id), "an up on point {id}, not down"),
            _ => {}
        }
    }
    let serial = s.down_serial(0);
    s.start_drag(serial);
    assert_eq!(
        drag_slot(&mut s.f),
        Some(slot(0)),
        "a second drag must start"
    );
}

struct Panels {
    f: Fixture,
    out1: Output,
    out2: Output,
    a: ClientId,
    a_surface: ClientSurface,
}

fn panels() -> Panels {
    let (mut f, out1, out2) = two_panels();
    let a = f.add_client();
    let a_surface = map_window(&mut f, a, "a", (400, 300));
    let window = window_by_app_id(&mut f, "a").unwrap();
    f.state()
        .map_window(StageWindow::Client(window), canvas_loc(A_AT), false);
    for (output, camera) in [(&out1, (0.0, 0.0)), (&out2, (10000.0, 10000.0))] {
        let mut os = output_state(output);
        os.camera = Point::from(camera);
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
    }
    f.client(a).get_data_device();
    f.double_roundtrip(a);
    Panels {
        f,
        out1,
        out2,
        a,
        a_surface,
    }
}

#[test]
fn a_drag_finds_a_bar_on_the_fingers_output_while_the_mouse_is_on_another() {
    let Panels {
        mut f,
        out1,
        out2,
        a,
        a_surface,
    } = panels();
    let bar = f.add_client();
    f.double_roundtrip(bar);
    let out1_wl = f.client(bar).output(&out1.name());
    let layer = f
        .client(bar)
        .create_layer(Some(&out1_wl), zwlr_layer_shell_v1::Layer::Top, "bar");
    let bar_surface = layer.surface.clone();
    layer.set_configure_props(LayerConfigureProps {
        size: Some((400, 50)),
        anchor: Some(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left),
        ..Default::default()
    });
    layer.commit();
    f.roundtrip(bar);
    let layer = f.client(bar).layer(&bar_surface);
    layer.set_size(400, 50);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(bar);
    f.client(bar).get_data_device();
    f.double_roundtrip(bar);
    let left = left_panel();

    touch_down_screen_from(&mut f, &left, ON_A, 0, 1000);
    std::thread::sleep(Duration::from_millis(80));
    f.pump(5);
    f.roundtrip(a);
    let serial = f.client(a).state.touch_down_serials[0].1;
    f.client(a).start_drag(&a_surface, serial);
    f.roundtrip(a);
    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((2500.0, 0.0)));
    assert_eq!(
        f.state().focused_output.as_ref(),
        Some(&out2),
        "precondition: the mouse took the focused output to the other panel"
    );

    touch_motion_screen_from(&mut f, &left, Point::from((200.0, 25.0)), 0, 1100);
    f.state().frame_touch_if_owed();
    f.double_roundtrip(bar);

    assert_eq!(
        f.client(bar).state.data_device_events,
        [DataDeviceEvent::Enter {
            surface: bar_surface
        }],
        "the bar under the finger must be offered the drop"
    );
}

#[test]
fn a_touch_drags_icon_stays_under_its_finger() {
    let Panels {
        mut f,
        out1,
        out2,
        a,
        a_surface,
    } = panels();
    let left = left_panel();
    let icon_at = |f: &mut Fixture, output: &Output| f.state().touch_drag_icon_at(output, 1.0);

    touch_down_screen_from(&mut f, &left, ON_A, 0, 1000);
    std::thread::sleep(Duration::from_millis(80));
    f.pump(5);
    touch_motion_screen_from(&mut f, &left, Point::from((330.0, 250.0)), 0, 1050);
    f.roundtrip(a);
    let serial = f.client(a).state.touch_down_serials[0].1;
    let icon = f.client(a).create_icon_surface();
    f.client(a)
        .start_drag_with_icon(&a_surface, Some(&icon), serial);
    f.roundtrip(a);
    f.state().dnd_icon.as_mut().unwrap().offset = Point::from((-10, -5));
    assert_eq!(
        icon_at(&mut f, &out1),
        Some(Point::from((320, 245))),
        "the icon starts where the finger is, not where it went down, shifted by its offset"
    );
    assert_eq!(icon_at(&mut f, &out2), None, "no icon on another output");

    touch_motion_screen_from(&mut f, &left, Point::from((800.0, 600.0)), 0, 1100);
    assert_eq!(
        icon_at(&mut f, &out1),
        Some(Point::from((790, 595))),
        "the icon follows the finger"
    );

    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((2500.0, 0.0)));
    assert!(
        !f.state().cursor.hidden_by_touch,
        "precondition: the mouse shows the pointer again"
    );
    assert_eq!(
        icon_at(&mut f, &out1),
        Some(Point::from((790, 595))),
        "the mouse moving on another output leaves the icon at the finger"
    );
    assert_eq!(
        icon_at(&mut f, &out2),
        None,
        "nor does the icon go to the mouse"
    );
    assert!(
        f.state().pointer_drag_icon().is_none(),
        "the pointer, shown again, must not draw the touch drag's icon"
    );

    output_state(&out1).camera = Point::from((200.0, 300.0));
    assert_eq!(
        icon_at(&mut f, &out1),
        Some(Point::from((790, 595))),
        "a camera moving under a still finger leaves the icon under it"
    );

    touch_up_from(&mut f, &left, 0);
    f.roundtrip(a);
    assert_eq!(
        icon_at(&mut f, &out1),
        None,
        "no icon once the drag is over"
    );
}

#[test]
fn a_pointer_drags_icon_is_not_drawn_at_a_finger() {
    let mut s = scene(touch_unbound());
    let output = s.f.state().active_output().unwrap();
    touch_down(&mut s.f, ON_CANVAS, 1);
    pointer_to(&mut s.f, &FakeDevice::mouse(), ON_A);
    press(&mut s.f, &FakeDevice::mouse(), BTN_LEFT);
    s.f.roundtrip(s.a);
    let serial =
        s.f.client(s.a)
            .state
            .pointer_button_serial
            .expect("precondition: the press reached a");

    s.start_drag(serial);

    assert!(
        s.f.state().pointer_drag_icon().is_some(),
        "the pointer must draw its own drag's icon"
    );
    assert_eq!(
        s.f.state().touch_drag_icon_at(&output, 1.0),
        None,
        "no finger may draw it"
    );
}

#[test]
fn a_second_finger_during_a_drag_leaves_it_with_the_first() {
    let mut s = scene(Config::default());
    let output = s.f.state().active_output().unwrap();
    touch_down(&mut s.f, ON_A, 0);
    s.past_holdback();
    let serial = s.down_serial(0);
    s.start_drag(serial);
    let icon_before = s.f.state().touch_drag_icon_at(&output, 1.0);
    assert!(icon_before.is_some(), "precondition: the drag has an icon");

    touch_down(&mut s.f, ON_CANVAS, 1);
    touch_motion(&mut s.f, ON_B, 1);
    touch_up(&mut s.f, 1);
    s.f.state().frame_touch_if_owed();
    s.f.roundtrip(s.a);

    assert_eq!(drag_slot(&mut s.f), Some(slot(0)), "the drag must live on");
    assert_eq!(
        s.f.state().touch_drag_icon_at(&output, 1.0),
        icon_before,
        "the icon must stay with the first finger"
    );
}

#[test]
fn a_finger_held_back_until_another_lifts_can_start_a_drag() {
    let mut s = scene(Config::default());
    touch_down(&mut s.f, ON_A, 0);
    touch_down(&mut s.f, ON_A + Point::from((40.0, 0.0)), 1);
    touch_up(&mut s.f, 1);
    s.f.roundtrip(s.a);
    let serial = s.down_serial(0);

    s.start_drag(serial);

    assert_eq!(
        drag_slot(&mut s.f),
        Some(slot(0)),
        "the drag must start, following the finger still down"
    );
}

#[test]
fn a_drag_citing_a_lifted_finger_is_refused() {
    let mut s = scene(Config::default());
    touch_down(&mut s.f, ON_A, 0);
    touch_down(&mut s.f, ON_A + Point::from((40.0, 0.0)), 1);
    touch_up(&mut s.f, 0);
    s.f.roundtrip(s.a);
    let serial = s.down_serial(0);

    s.start_drag(serial);

    assert_eq!(
        s.assert_refused(1),
        [(TouchEvent::Motion, 1), (TouchEvent::Up, 1)],
        "the window must keep the finger still down"
    );
}

#[test]
fn a_drag_while_a_second_finger_is_down_is_refused() {
    let mut s = scene(Config::default());
    touch_down(&mut s.f, ON_A, 0);
    touch_down(&mut s.f, ON_A + Point::from((40.0, 0.0)), 1);
    s.past_holdback();
    let serial = s.down_serial(0);

    s.start_drag(serial);

    assert_eq!(
        s.assert_refused(0),
        [(TouchEvent::Motion, 0), (TouchEvent::Up, 0)],
        "the window must keep the finger"
    );
}

#[test]
fn a_drag_citing_a_finger_whose_slot_a_new_finger_took_is_refused() {
    let mut s = scene(Config::default());
    touch_down(&mut s.f, ON_A, 0);
    touch_down(&mut s.f, ON_A + Point::from((40.0, 0.0)), 1);
    touch_up(&mut s.f, 0);
    s.f.roundtrip(s.a);
    let serial = s.down_serial(0);
    touch_down(&mut s.f, ON_A + Point::from((80.0, 0.0)), 0);
    touch_up(&mut s.f, 1);
    s.f.roundtrip(s.a);
    assert_ne!(
        s.down_serial(0),
        serial,
        "precondition: the new finger reached the window in the first one's slot"
    );

    s.start_drag(serial);

    assert_eq!(
        s.assert_refused(0),
        [(TouchEvent::Motion, 0), (TouchEvent::Up, 0)],
        "the window must keep the new finger"
    );
}

#[test]
fn a_drag_from_the_last_finger_of_a_claimed_gesture_is_refused() {
    let mut s = scene(Config::default());
    touch_down(&mut s.f, ON_A, 0);
    s.past_holdback();
    let serial = s.down_serial(0);
    touch_down(&mut s.f, ON_A + Point::from((40.0, 0.0)), 1);
    touch_down(&mut s.f, ON_A + Point::from((80.0, 0.0)), 2);
    s.f.roundtrip(s.a);
    assert!(
        s.f.client(s.a)
            .state
            .touch_events
            .contains(&TouchEvent::Cancel),
        "precondition: the gesture took the sequence from the window"
    );
    touch_up(&mut s.f, 1);
    touch_up(&mut s.f, 2);

    s.start_drag(serial);

    assert_eq!(
        s.assert_refused(0),
        [],
        "the finger must stay the gesture's"
    );
}

#[test]
fn a_drag_citing_the_focus_a_pinned_title_bar_touch_gave_is_refused() {
    let mut s = scene(Config::default());
    let window = window_by_app_id(&mut s.f, "a").unwrap();
    give_ssd(&mut s.f, &window);
    s.f.state().pin_window(&window).unwrap();
    touch_down(&mut s.f, Point::from((200.0, 88.0)), 0);
    s.f.roundtrip(s.a);
    let serial =
        s.f.client(s.a)
            .state
            .keyboard_enter_serial
            .expect("precondition: the touch focused a");
    let grab_serial =
        s.f.state()
            .seat
            .get_touch()
            .unwrap()
            .with_grab(|serial, _| u32::from(serial));
    assert_eq!(
        grab_serial,
        Some(serial),
        "precondition: the move grab holds the serial a was focused with"
    );
    let pinned_at = |f: &mut Fixture| f.state().stage.pin_of(&window).unwrap().screen_pos;
    let before = pinned_at(&mut s.f);

    s.start_drag(serial);

    assert_eq!(s.assert_refused(0), [], "the window never had the finger");
    assert_ne!(
        pinned_at(&mut s.f),
        before,
        "the finger must still have moved the window"
    );
}

#[test]
fn a_drag_citing_the_serial_a_move_request_gave_another_fingers_grab_is_refused() {
    let mut s = scene(Config::default());
    touch_down(&mut s.f, ON_A, 0);
    touch_down(&mut s.f, ON_A + Point::from((40.0, 0.0)), 1);
    touch_up(&mut s.f, 0);
    s.f.roundtrip(s.a);
    let serial = s.down_serial(1);
    let surface = s.a_surface.clone();
    s.f.client(s.a).window(&surface).move_(serial);
    s.f.roundtrip(s.a);
    let grab_serial =
        s.f.state()
            .seat
            .get_touch()
            .unwrap()
            .with_grab(|serial, _| u32::from(serial));
    assert_eq!(
        grab_serial,
        Some(serial),
        "precondition: the move grab holds the second finger's serial"
    );

    s.start_drag(serial);

    assert_eq!(
        s.assert_refused(1),
        [(TouchEvent::Motion, 1), (TouchEvent::Up, 1)],
        "the window must keep the finger still down"
    );
}

#[test]
fn a_drag_from_the_lock_screen_is_refused() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let locker = f.add_client();
    f.client(locker).get_data_device();
    f.client(locker).lock_session();
    f.roundtrip(locker);
    confirm_lock(&mut f, locker, &output);
    let lock_surface = f.client(locker).last_lock_surface().surface.clone();
    touch_down_screen_at(&mut f, ON_A, 0, 1000);
    f.roundtrip(locker);
    let serial = f
        .client(locker)
        .state
        .touch_down_serials
        .last()
        .expect("precondition: the finger landed on the lock screen")
        .1;

    let icon = f.client(locker).create_icon_surface();
    f.client(locker)
        .start_drag_with_icon(&lock_surface, Some(&icon), serial);
    f.roundtrip(locker);

    assert_eq!(
        f.client(locker).state.data_source_events,
        [DataSourceEvent::Cancelled],
        "the refused drag's source must be cancelled"
    );
    assert_eq!(
        f.state().touch_drag_icon_at(&output, 1.0),
        None,
        "a refused drag must leave no icon to draw"
    );
    let seen = f.client(locker).state.touch_ids.len();
    touch_motion_screen_at(&mut f, ON_B, 0, 1100);
    touch_up(&mut f, 0);
    f.state().frame_touch_if_owed();
    f.roundtrip(locker);
    assert_eq!(
        f.client(locker).state.touch_ids[seen..],
        [(TouchEvent::Motion, 0), (TouchEvent::Up, 0)],
        "the lock screen must keep its finger"
    );
    assert_eq!(
        f.client(locker).state.data_device_events,
        [],
        "nothing may be offered a drop"
    );
}

const AWAY: Point<f64, Logical> = Point::new(-2000.0, -1000.0);
const ON_A_AWAY: Point<f64, Logical> = Point::new(1100.0, 600.0);

impl Scene {
    fn drag_from_a_away(&mut self) {
        park_view(&mut self.f, AWAY, 0.5);
        touch_down_screen_at(&mut self.f, ON_A_AWAY, 0, 1000);
        self.past_holdback();
        let serial = self.down_serial(0);
        self.start_drag(serial);
    }
}

fn finger_to_screen(f: &mut Fixture, to: Point<f64, Logical>, time: u32, target: ClientId) {
    touch_motion_screen_at(f, to, 0, time);
    f.state().frame_touch_if_owed();
    f.double_roundtrip(target);
}

#[test]
fn a_zoomed_out_drag_tells_a_window_where_the_finger_is_on_it() {
    let mut s = scene(Config::default());
    s.drag_from_a_away();

    finger_to_screen(&mut s.f, Point::from((1520.0, 560.0)), 1100, s.b);
    finger_to_screen(&mut s.f, Point::from((1600.0, 650.0)), 1200, s.b);

    assert_eq!(
        s.f.client(s.b).state.data_device_positions,
        [(40.0, 20.0), (200.0, 200.0)],
        "enter and motion must carry the finger's point on the window"
    );
}

#[test]
fn a_zoomed_out_drag_tells_a_bar_where_the_finger_is_on_it() {
    let mut s = scene(Config::default());
    let bar = s.f.add_client();
    let corner = zwlr_layer_surface_v1::Anchor::Bottom | zwlr_layer_surface_v1::Anchor::Right;
    map_top_layer(&mut s.f, bar, "bar", (400, 50), Some(corner));
    s.f.client(bar).get_data_device();
    s.f.double_roundtrip(bar);
    s.drag_from_a_away();

    finger_to_screen(&mut s.f, Point::from((1600.0, 1050.0)), 1100, bar);
    finger_to_screen(&mut s.f, Point::from((1700.0, 1070.0)), 1200, bar);

    assert_eq!(
        s.f.client(bar).state.data_device_positions,
        [(80.0, 20.0), (180.0, 40.0)],
        "enter and motion must carry the finger's point on the bar"
    );
}

#[test]
fn a_zoomed_out_drag_tells_a_pinned_window_where_the_finger_is_on_it_and_drops_there() {
    let mut s = scene(Config::default());
    let c = s.f.add_client();
    map_window(&mut s.f, c, "c", (400, 300));
    let window = window_by_app_id(&mut s.f, "c").unwrap();
    s.f.state()
        .map_window(StageWindow::Client(window.clone()), (-1600, -800), false);
    s.f.client(c).get_data_device();
    s.f.double_roundtrip(c);
    park_view(&mut s.f, AWAY, 0.5);
    s.f.state().pin_window(&window).unwrap();
    assert_eq!(
        s.f.state().stage.pin_of(&window).unwrap().screen_pos,
        Point::from((200, 100)),
        "precondition: pinned where the view showed it"
    );
    s.drag_from_a_away();

    finger_to_screen(&mut s.f, Point::from((250.0, 130.0)), 1100, c);
    finger_to_screen(&mut s.f, Point::from((450.0, 330.0)), 1200, c);
    assert_eq!(
        s.f.client(c).state.data_device_positions,
        [(50.0, 30.0), (250.0, 230.0)],
        "enter and motion must carry the finger's point on the pinned window"
    );

    s.lift();
    s.f.roundtrip(c);
    let c_events = s.f.client(c).state.data_device_events.clone();
    assert!(
        c_events.contains(&DataDeviceEvent::Drop),
        "the lift must drop onto the pinned window: {c_events:?}"
    );
    assert_eq!(
        s.f.client(s.a).state.data_source_events,
        [DataSourceEvent::DropPerformed]
    );
}

#[test]
fn a_lock_cancels_a_touch_drag() {
    let mut s = scene(Config::default());
    s.drag_over_b();
    let locker = s.f.add_client();

    s.f.client(locker).lock_session();
    s.f.roundtrip(locker);

    s.assert_drag_cancelled();
}

#[test]
fn after_a_lock_cancelled_a_touch_drag_a_tap_and_a_new_drag_work() {
    let mut s = scene(Config::default());
    let output = s.f.state().active_output().unwrap();
    s.drag_over_b();
    let locker = s.f.add_client();
    s.f.client(locker).lock_session();
    s.f.roundtrip(locker);
    confirm_lock(&mut s.f, locker, &output);
    touch_up(&mut s.f, 0);
    s.f.client(locker).unlock_session();
    s.f.roundtrip(locker);
    assert!(
        !s.f.state().session_lock.is_locked(),
        "precondition: the session unlocked"
    );

    s.assert_a_tap_is_plain();

    s.drag_over_b();
    s.lift();
    assert_eq!(
        s.f.client(s.a).state.data_source_events,
        [DataSourceEvent::Cancelled, DataSourceEvent::DropPerformed],
        "a new drag must drop"
    );
    s.assert_drag_over();
}

#[test]
fn a_hardware_cancel_before_a_drags_motion_is_framed_ends_the_drag() {
    let mut s = scene(Config::default());
    s.drag_over_b();
    touch_motion(&mut s.f, ON_B + Point::from((20.0, 0.0)), 0);
    s.f.roundtrip(s.a);
    assert_eq!(
        s.f.client(s.a).state.touch_events.last(),
        Some(&TouchEvent::Motion),
        "precondition: the drag's last motion is not framed"
    );

    touch_cancel(&mut s.f);
    s.f.state().frame_touch_if_owed();

    s.assert_drag_cancelled();
    s.assert_a_tap_is_plain();
}

#[test]
fn a_hardware_cancel_ends_a_touch_drag_with_no_frame_owed() {
    let mut s = scene(Config::default());
    s.drag_over_b();
    s.f.roundtrip(s.a);
    assert_eq!(
        s.f.client(s.a).state.touch_events.last(),
        Some(&TouchEvent::Frame),
        "precondition: the drag's last motion is framed"
    );

    touch_cancel(&mut s.f);
    s.f.state().frame_touch_if_owed();

    s.assert_drag_cancelled();
    s.assert_a_tap_is_plain();
}

#[test]
fn a_held_back_finger_drags_with_no_data_source() {
    let mut s = scene(Config::default());
    let output = s.f.state().active_output().unwrap();
    touch_down(&mut s.f, ON_A, 0);
    s.past_holdback();
    let serial = s.down_serial(0);
    s.start_local_drag(serial);

    touch_motion(&mut s.f, ON_A + Point::from((30.0, 20.0)), 0);
    s.f.state().frame_touch_if_owed();
    s.f.double_roundtrip(s.a);
    assert_eq!(
        s.f.state().touch_drag_icon_at(&output, 1.0),
        Some(Point::from((330, 270))),
        "the icon must follow the finger"
    );
    assert_eq!(
        s.f.client(s.a).state.data_device_events,
        [DataDeviceEvent::Enter {
            surface: s.a_surface.clone()
        }],
        "the drag must be offered to the window it started in"
    );

    s.lift();
    let ids = s.f.client(s.a).state.touch_ids.clone();
    let ups = ids.iter().filter(|e| **e == (TouchEvent::Up, 0)).count();
    assert_eq!(ups, 1, "the touch point must end once: {ids:?}");
}

#[test]
fn a_drag_with_no_data_source_while_a_second_finger_is_down_is_refused() {
    let mut s = scene(Config::default());
    let output = s.f.state().active_output().unwrap();
    touch_down(&mut s.f, ON_A, 0);
    touch_down(&mut s.f, ON_A + Point::from((40.0, 0.0)), 1);
    s.past_holdback();
    let serial = s.down_serial(0);

    s.start_local_drag(serial);

    assert_eq!(
        s.f.state().touch_drag_icon_at(&output, 1.0),
        None,
        "a refused drag must leave no icon to draw"
    );
    let seen = s.f.client(s.a).state.touch_ids.len();
    touch_motion(&mut s.f, ON_A + Point::from((20.0, 20.0)), 0);
    s.f.state().frame_touch_if_owed();
    touch_up(&mut s.f, 0);
    s.f.state().frame_touch_if_owed();
    s.f.roundtrip(s.a);
    assert_eq!(
        s.f.client(s.a).state.touch_ids[seen..],
        [(TouchEvent::Motion, 0), (TouchEvent::Up, 0)],
        "the window must keep the finger"
    );
    assert_eq!(
        s.f.client(s.a).state.data_device_events,
        [],
        "nothing may be offered the drag"
    );
}

impl Scene {
    fn drag_over_b_from_a_client_that_goes_away(&mut self) {
        self.drag_over_b();
        self.f.kill_client(self.a);
        self.f.pump(10);
        assert_eq!(
            self.icons_drawn(),
            [],
            "an icon whose client is gone must not be drawn"
        );
    }

    fn assert_gone_clients_drag_over(&mut self) {
        self.f.roundtrip(self.b);
        assert_eq!(
            self.b_drag_events(),
            [self.b_enter(), DataDeviceEvent::Leave],
            "the window under the finger must be left, not dropped on"
        );
        self.assert_drag_over();

        touch_down(&mut self.f, ON_B, 0);
        std::thread::sleep(Duration::from_millis(80));
        self.f.pump(5);
        touch_up(&mut self.f, 0);
        self.f.state().frame_touch_if_owed();
        self.f.roundtrip(self.b);
        assert_eq!(
            self.f.client(self.b).state.touch_ids,
            [(TouchEvent::Down, 0), (TouchEvent::Up, 0)],
            "a new finger on another window must reach it like any other"
        );
    }
}

#[test]
fn a_drag_whose_client_goes_away_ends_when_its_finger_moves() {
    let mut s = scene(Config::default());
    s.drag_over_b_from_a_client_that_goes_away();

    touch_motion(&mut s.f, ON_B + Point::from((20.0, 0.0)), 0);
    s.f.roundtrip(s.b);
    assert_eq!(drag_slot(&mut s.f), None, "the motion must end the drag");
    assert_eq!(
        s.b_drag_events(),
        [s.b_enter(), DataDeviceEvent::Leave],
        "the motion must leave the window under the finger"
    );

    touch_up(&mut s.f, 0);
    s.f.state().frame_touch_if_owed();

    s.assert_gone_clients_drag_over();
}

#[test]
fn a_drag_whose_client_goes_away_ends_when_its_finger_lifts() {
    let mut s = scene(Config::default());
    s.drag_over_b_from_a_client_that_goes_away();
    assert_eq!(
        drag_slot(&mut s.f),
        Some(slot(0)),
        "precondition: the drag still holds the touch"
    );

    touch_up(&mut s.f, 0);
    s.f.state().frame_touch_if_owed();

    s.assert_gone_clients_drag_over();
}
