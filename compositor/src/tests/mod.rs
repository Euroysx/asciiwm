mod back_pan;
mod capture_client;
mod client;
mod fixture;
mod foreign_toplevel_client;
mod gl;
mod headless;
mod input_backend;
mod real;
mod server;

mod adaptive_pan;
mod auto_navigate_click;
mod auto_placement;
mod auto_scale;
mod blur_pixels;
mod bookmarks;
mod border_ring;
mod button_actions;
mod camera_animation;
mod camera_zoom_ipc;
mod canvas_camera;
mod canvas_edge_pixels;
mod canvas_fence;
mod canvas_layer_membership;
mod canvas_rect_uniform;
mod canvas_state;
mod canvas_windows;
mod capture_pixels;
mod chrome_pixels;
mod cli_docs;
mod client_teardown;
mod config_reload;
mod configure_sequences;
mod cycle_windows;
mod dialog_ends_fullscreen;
mod dialog_focus;
#[path = "../../tests/docs_common/mod.rs"]
mod docs_common;
mod docs_numbers;
mod docs_paths;
mod edge_pan_snap;
mod empty_app_id;
mod exec_detect;
mod exit_creep;
mod ext_workspace;
mod far_background_pixels;
mod far_camera;
mod far_pixels;
mod far_robustness;
mod far_sweep;
mod fd_exhaustion;
mod fill_in_place;
mod fill_moved;
mod fill_output;
mod fit_close;
mod focus_center;
mod focus_nearest;
mod focus_placement;
mod focus_timing;
mod foreign_toplevel;
mod frame_space;
mod front_window;
mod fullscreen_centering;
mod fullscreen_dialogs;
mod fullscreen_exit_cost;
mod fullscreen_handoff;
mod gesture_move;
mod gesture_resize;
mod getting_started;
mod home;
mod hot_corners;
mod hotplug;
mod hover_focus;
mod input_dispatch;
mod interact_min;
mod ipc_bindings;
mod ipc_bounds;
mod ipc_cursor;
mod ipc_docs;
mod ipc_focus;
mod ipc_placed_only;
mod ipc_socket;
mod layer_bindings;
mod layer_destroy_focus;
mod layer_frame_gating;
mod layer_hide_focus;
mod layer_lock_scale;
mod layer_map_focus;
mod layer_popup_focus;
mod layer_resize;
mod lock_bindings;
mod lock_modifiers;
mod lock_resize;
mod lock_state;
mod move_starts;
mod nested_mod_key;
mod nested_state_file;
mod opacity;
mod outer_gap;
mod output_for_window;
mod output_geometry;
mod output_management;
mod pass_mouse;
mod pin_ipc;
mod pinned_phantom;
mod pinned_scroll;
mod pointer_constraints;
mod pointer_motion_dedup;
mod pointer_pull;
mod popup_membership;
mod popups;
mod pull_cost;
mod real_clients;
mod relaunch;
mod relaunch_line;
mod render_pixels;
mod resize_actions;
mod resize_band;
mod resize_ipc;
mod resize_parity;
mod restore_relaunch;
mod rounding_pins;
mod screenshot_write;
mod scroll_liftoff;
mod send_to_output;
mod session_lock;
mod session_restore;
mod shader_docs;
mod sharp_zoom;
mod snap_actions;
mod soak;
mod spawn;
mod splash_handoff;
mod stand_in_parity;
mod step_units;
mod suspend_flows;
mod suspended;
mod system_keyboard;
mod tablet;
mod title_beat;
mod toggle_decoration;
mod touch_drag;
mod touch_layer_chrome;
mod touch_output;
mod trackpad_send_events;
mod translation;
mod translucent_fullscreen;
mod typed_limits;
mod user_moved;
mod view_velocity;
mod virtual_keyboard;
mod widget_snap;
mod widget_stacking;
mod window_animation;
mod window_mode;
mod window_opening;
mod window_pid;
mod window_rules;
mod zero_relative_motion;
mod zoom_bakes;
mod zoom_fixes;
mod zoom_placement;
mod zoom_range;
mod zoom_stop;
mod zoom_to_fit;
mod zoomed_damage;
mod zoomed_membership;

use fixture::Fixture;

use std::time::Duration;

use asciiwm::config::Config;
use asciiwm::window_ext::WindowExt;
use smithay::backend::input::InputTime;
use smithay::desktop::Window;
use smithay::input::pointer::MotionEvent;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use smithay::wayland::seat::WaylandFocus;
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

const TICK: Duration = Duration::from_millis(16);
const MAX_TICKS: usize = 600;

fn settle(f: &mut Fixture) {
    for _ in 0..MAX_TICKS {
        if f.state().camera_target().is_none() && f.state().zoom_target().is_none() {
            return;
        }
        f.state().tick_viewports(TICK);
    }
    panic!("viewport animation did not converge within {MAX_TICKS} ticks");
}

fn park_view(f: &mut Fixture, camera: Point<f64, Logical>, zoom: f64) {
    f.state().with_output_state(|os| {
        os.camera = camera;
        os.camera_target = None;
        os.zoom = zoom;
        os.zoom_target = None;
        os.zoom_animation_anchor = None;
    });
}

fn config(toml: &str) -> Config {
    let (config, warnings) = Config::from_toml_collect(toml).unwrap();
    assert!(warnings.is_empty(), "test config warns: {warnings:#?}");
    config
}

#[test]
#[should_panic(expected = "test config warns")]
fn config_helper_panics_on_a_warning() {
    config(r#"mod_key = "hyper""#);
}

trait PositionOfI32 {
    fn position_of_i32<Q>(&self, window: &Q) -> Option<Point<i32, Logical>>
    where
        crate::state::StageWindow: PartialEq<Q>;
}

impl PositionOfI32 for asciiwm::stage::Stage<crate::state::StageWindow> {
    fn position_of_i32<Q>(&self, window: &Q) -> Option<Point<i32, Logical>>
    where
        crate::state::StageWindow: PartialEq<Q>,
    {
        self.position_of(window).map(|loc| {
            let narrow = |v: f64| {
                assert!(
                    v.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&v),
                    "stage position {loc:?} is not a whole i32 point"
                );
                v as i32
            };
            Point::from((narrow(loc.x()), narrow(loc.y())))
        })
    }
}

fn tick_until_settled(f: &mut Fixture) {
    ticks_to_settle(f);
}

fn ticks_to_settle(f: &mut Fixture) -> usize {
    for n in 0..MAX_TICKS {
        if !f.state().window_animations.is_active() {
            return n;
        }
        f.state().tick_window_animations(TICK);
    }
    panic!("window animations did not converge within {MAX_TICKS} ticks");
}

fn motion(f: &mut Fixture, loc: Point<f64, Logical>) {
    let pointer = f.state().seat.get_pointer().unwrap();
    let event = MotionEvent {
        location: loc,
        serial: SERIAL_COUNTER.next_serial(),
        time: InputTime::from_millis(0),
    };
    pointer.motion(f.state(), None, &event);
}

fn end_grab(f: &mut Fixture) {
    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    pointer.unset_grab(f.state(), serial, InputTime::from_millis(0));
}

fn map_window(
    f: &mut Fixture,
    id: client::ClientId,
    app_id: &str,
    size: (u16, u16),
) -> wayland_client::protocol::wl_surface::WlSurface {
    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id(app_id);
    window.commit();
    f.roundtrip(id);

    let window = f.client(id).window(&surface);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

fn map_window_shm(
    f: &mut Fixture,
    id: client::ClientId,
    app_id: &str,
    logical_size: (u16, u16),
    texels: (i32, i32),
    pixels: &[u8],
) -> wayland_client::protocol::wl_surface::WlSurface {
    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id(app_id);
    window.commit();
    f.roundtrip(id);

    let window = f.client(id).window(&surface);
    window.set_size(logical_size.0, logical_size.1);
    window.attach_shm_buffer(texels, pixels);
    window.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

fn map_window_with_limits(
    f: &mut Fixture,
    id: client::ClientId,
    app_id: &str,
    size: (u16, u16),
    min: (i32, i32),
    max: (i32, i32),
) -> wayland_client::protocol::wl_surface::WlSurface {
    let window = f.client(id).create_window();
    let surface = window.surface.clone();
    window.set_app_id(app_id);
    window.set_min_size(min.0, min.1);
    window.set_max_size(max.0, max.1);
    window.commit();
    f.roundtrip(id);

    let window = f.client(id).window(&surface);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

fn window_position(f: &mut Fixture, window: &Window) -> Point<i32, Logical> {
    f.state().stage.position_of_i32(window).expect("staged")
}

fn canvas_loc(p: Point<i32, Logical>) -> asciiwm::canvas::CanvasLoc {
    asciiwm::canvas::CanvasLoc::from((p.x, p.y))
}

fn assert_widget_below(f: &mut Fixture, widget: &Window, window: &Window, when: &str) {
    let z = |f: &mut Fixture, w: &Window| {
        f.state()
            .stage
            .windows()
            .position(|e| e == w)
            .expect("staged")
    };
    assert!(
        z(f, widget) < z(f, window),
        "{when}: the widget stacks below the window"
    );

    let rect = |f: &mut Fixture, w: &Window| {
        smithay::utils::Rectangle::new(window_position(f, w), w.geometry().size)
    };
    let overlap = rect(f, widget)
        .intersection(rect(f, window))
        .unwrap_or_else(|| panic!("{when}: test setup bug: the widget must overlap the window"));
    let probe = Point::from((
        overlap.loc.x + overlap.size.w / 2,
        overlap.loc.y + overlap.size.h / 2,
    ))
    .to_f64();
    assert_eq!(
        f.state().topmost_client_under(probe).as_ref(),
        Some(window),
        "{when}: the overlap belongs to the window"
    );
}

fn configure_count(
    f: &mut Fixture,
    id: client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) -> usize {
    f.double_roundtrip(id);
    f.client(id).window(surface).configures_received.len()
}

fn last_configured(
    f: &mut Fixture,
    id: client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) -> (i32, i32) {
    f.double_roundtrip(id);
    f.client(id)
        .window(surface)
        .configures_received
        .last()
        .expect("the client was configured")
        .1
        .size
}

fn adopt_last_configure(
    f: &mut Fixture,
    id: client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) {
    let (w, h) = f
        .client(id)
        .window(surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .size;
    let window = f.client(id).window(surface);
    window.set_size(w as u16, h as u16);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
}

fn ack_with_size(
    f: &mut Fixture,
    id: client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
    size: (u16, u16),
) {
    f.double_roundtrip(id);
    let window = f.client(id).window(surface);
    window.set_size(size.0, size.1);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
}

fn ack_but_keep_size(
    f: &mut Fixture,
    id: client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) {
    f.double_roundtrip(id);
    let window = f.client(id).window(surface);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
}

fn map_popup(
    f: &mut Fixture,
    id: client::ClientId,
    parent: &wayland_client::protocol::wl_surface::WlSurface,
) -> wayland_client::protocol::wl_surface::WlSurface {
    map_popup_with(f, id, parent, client::PopupProps::default())
}

fn map_popup_with(
    f: &mut Fixture,
    id: client::ClientId,
    parent: &wayland_client::protocol::wl_surface::WlSurface,
    props: client::PopupProps,
) -> wayland_client::protocol::wl_surface::WlSurface {
    let surface = f
        .client(id)
        .create_popup_with(parent, props)
        .surface
        .clone();
    settle_popup(f, id, surface)
}

fn map_layer_popup_with(
    f: &mut Fixture,
    id: client::ClientId,
    parent: &wayland_client::protocol::wl_surface::WlSurface,
    props: client::PopupProps,
) -> wayland_client::protocol::wl_surface::WlSurface {
    let surface = f
        .client(id)
        .create_layer_popup_with(parent, props)
        .surface
        .clone();
    settle_popup(f, id, surface)
}

fn settle_popup(
    f: &mut Fixture,
    id: client::ClientId,
    surface: wayland_client::protocol::wl_surface::WlSurface,
) -> wayland_client::protocol::wl_surface::WlSurface {
    f.client(id).popup(&surface).commit();
    f.roundtrip(id);

    let popup = f.client(id).popup(&surface);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

fn popups_tracked_on(root: &WlSurface) -> usize {
    smithay::desktop::PopupManager::popups_for_surface(root).count()
}

fn first_popup_surface(root: &WlSurface) -> Option<WlSurface> {
    smithay::desktop::PopupManager::popups_for_surface(root)
        .next()
        .map(|(kind, _)| kind.wl_surface().clone())
}

fn warnings_during(scenario: impl FnOnce()) -> String {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let sink = Sink(Arc::new(Mutex::new(Vec::new())));
    let writer = sink.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, scenario);
    let captured = sink.0.lock().unwrap();
    String::from_utf8_lossy(&captured).into_owned()
}

fn keyboard_focus(f: &mut Fixture) -> Option<WlSurface> {
    f.state()
        .seat
        .get_keyboard()
        .unwrap()
        .current_focus()
        .map(|t| t.0)
}

fn pointer_focus(f: &mut Fixture) -> Option<WlSurface> {
    f.state()
        .seat
        .get_pointer()
        .unwrap()
        .current_focus()
        .map(|t| t.0)
}

fn window_by_app_id(f: &mut Fixture, app_id: &str) -> Option<Window> {
    f.state()
        .stage
        .windows()
        .find(|w| w.app_id_or_class().as_deref() == Some(app_id))
        .and_then(|w| w.client())
        .cloned()
}

fn server_surface(window: &Window) -> WlSurface {
    window.wl_surface().unwrap().into_owned()
}

fn to_canvas(f: &mut Fixture, screen: Point<f64, Logical>) -> Point<f64, Logical> {
    let (camera, zoom) = (f.state().camera(), f.state().zoom());
    asciiwm::canvas::screen_to_canvas(asciiwm::canvas::ScreenPos(screen), camera, zoom).0
}

fn give_ssd(f: &mut Fixture, window: &Window) {
    use smithay::reexports::wayland_server::Resource;
    let width = window.geometry().size.w;
    let id = server_surface(window).id();
    let deco =
        crate::decorations::WindowDecoration::new(width, true, &f.state().config.decorations);
    f.state()
        .decorations
        .insert(crate::decorations::DecorationKey::Surface(id), deco);
}

fn client_sees_maximized(
    f: &mut Fixture,
    id: client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) -> bool {
    f.client(id)
        .window(surface)
        .configures_received
        .last()
        .unwrap()
        .1
        .states
        .contains(&wayland_protocols::xdg::shell::client::xdg_toplevel::State::Maximized)
}

fn fit_and_frame(
    f: &mut Fixture,
    window: &Window,
    id: client::ClientId,
) -> smithay::utils::Point<f64, smithay::utils::Logical> {
    use crate::state::StageWindow;
    use smithay::utils::Point;

    f.state().fit_window(window);
    let loc = f
        .state()
        .stage
        .position_of_i32(&StageWindow::Client(window.clone()))
        .unwrap();
    f.state().with_output_state(|os| {
        os.camera = Point::from((loc.x as f64, loc.y as f64));
        os.camera_target = None;
        os.zoom = 1.0;
        os.zoom_target = None;
    });
    f.double_roundtrip(id);
    let size = window.geometry().size;
    Point::from((
        loc.x as f64 + size.w as f64 - 10.0,
        loc.y as f64 + size.h as f64 / 2.0,
    ))
}

fn seed_fit(f: &mut Fixture, window: &Window) {
    use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;

    let size = window.geometry().size;
    f.state().stage.set_fit(window, size);
    window
        .toplevel()
        .expect("toplevel")
        .with_pending_state(|s| s.states.set(xdg_toplevel::State::Maximized));
}

fn seed_fill(f: &mut Fixture, window: &Window) {
    use asciiwm::canvas::CanvasLoc;
    use asciiwm::layout::snap::SnapRect;
    use asciiwm::stage::FillSaved;

    let loc = f.state().stage.position_of_i32(window).expect("staged");
    let size = window.geometry().size;
    let bounds = SnapRect {
        x_low: 0.0,
        x_high: 1920.0,
        y_low: 0.0,
        y_high: 1080.0,
    };
    let output = f.state().active_output().expect("output").name();
    f.state().stage.set_fill(
        window,
        size,
        FillSaved {
            pre_fill_position: CanvasLoc::from((loc.x, loc.y)),
            filled_size: size,
            viewport_bounds: bounds,
            viewport_output: output,
            filled_at: CanvasLoc::from((loc.x, loc.y)),
        },
    );
}

#[derive(Clone, Copy, Debug)]
struct Edges([f64; 4]);

impl PartialEq for Edges {
    fn eq(&self, other: &Self) -> bool {
        self.0.map(f64::to_bits) == other.0.map(f64::to_bits)
    }
}

impl Edges {
    fn of(r: &asciiwm::layout::snap::SnapRect) -> Self {
        Self([r.x_low, r.y_low, r.x_high, r.y_high])
    }

    fn moved_by(self, d: Point<i32, Logical>) -> Self {
        let [left, top, right, bottom] = self.0;
        let (dx, dy) = (f64::from(d.x), f64::from(d.y));
        Self([left + dx, top + dy, right + dx, bottom + dy])
    }
}

#[derive(Debug, PartialEq)]
struct FillRecord {
    pre_fill_position: asciiwm::canvas::CanvasLoc,
    pre_fill_size: smithay::utils::Size<i32, Logical>,
    viewport_bounds: Edges,
    viewport_output: String,
    filled_at: asciiwm::canvas::CanvasLoc,
}

impl FillRecord {
    fn of(f: &mut Fixture, window: &Window) -> Option<Self> {
        let stage = &f.state().stage;
        let saved = stage.fill_saved(window)?;
        Some(Self {
            pre_fill_position: saved.pre_fill_position,
            pre_fill_size: stage.own_size(window)?,
            viewport_bounds: Edges::of(&saved.viewport_bounds),
            viewport_output: saved.viewport_output.clone(),
            filled_at: saved.filled_at,
        })
    }

    fn moved_by(&self, d: Point<i32, Logical>) -> Self {
        Self {
            pre_fill_position: self.pre_fill_position + d,
            pre_fill_size: self.pre_fill_size,
            viewport_bounds: self.viewport_bounds.moved_by(d),
            viewport_output: self.viewport_output.clone(),
            filled_at: self.filled_at + d,
        }
    }
}

#[derive(Debug, PartialEq)]
struct FitPushRecord {
    fitted: Edges,
    home: Edges,
}

impl FitPushRecord {
    fn of(f: &mut Fixture, window: &Window) -> Option<Self> {
        let push = f.state().stage.fit_push(window)?;
        Some(Self {
            fitted: Edges::of(&push.fitted),
            home: Edges::of(&push.home),
        })
    }

    fn moved_by(&self, d: Point<i32, Logical>) -> Self {
        Self {
            fitted: self.fitted.moved_by(d),
            home: self.home.moved_by(d),
        }
    }
}

fn assert_resize_entered(
    f: &mut Fixture,
    window: &Window,
    edges: smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge,
    size: smithay::utils::Size<i32, smithay::utils::Logical>,
    screen_pos: Option<smithay::utils::Point<i32, smithay::utils::Logical>>,
) {
    use crate::grabs::ResizeState;
    use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
    use smithay::wayland::compositor::with_states;
    use std::cell::RefCell;

    assert_eq!(
        f.state().stage.fit_saved(window),
        None,
        "the resize entry took the window out of fit"
    );
    assert!(
        !f.state().stage.is_fill(window),
        "the resize entry took the window out of fill"
    );

    let state = with_states(&server_surface(window), |states| {
        *states
            .data_map
            .get::<RefCell<ResizeState>>()
            .expect("the resize entry seeded a ResizeState")
            .borrow()
    });
    let ResizeState::Resizing {
        edges: got_edges,
        initial_screen_pos,
        last_committed_size,
    } = state
    else {
        panic!("the resize entry left the surface Resizing");
    };
    assert_eq!(got_edges, edges, "the seeded edge");
    assert_eq!(
        initial_screen_pos, screen_pos,
        "the seeded screen anchor — `Some` only for a pinned resize"
    );
    assert_eq!(
        last_committed_size, size,
        "the settle starts from the size the window already has"
    );

    let toplevel = window.toplevel().expect("toplevel");
    assert!(
        toplevel.with_pending_state(|s| s.states.contains(xdg_toplevel::State::Resizing)),
        "the client was told it is resizing"
    );
    assert!(
        !toplevel.with_pending_state(|s| s.states.contains(xdg_toplevel::State::Maximized)),
        "the fit clear was mirrored to the client, or its restore button is dead"
    );
}

fn resizing_edge(
    window: &Window,
) -> Option<smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge> {
    use crate::grabs::ResizeState;
    use smithay::wayland::compositor::with_states;
    use std::cell::RefCell;

    with_states(&server_surface(window), |states| {
        match *states.data_map.get::<RefCell<ResizeState>>()?.borrow() {
            ResizeState::Resizing { edges, .. } => Some(edges),
            _ => None,
        }
    })
}

fn install_client_resize_grab(
    f: &mut Fixture,
    window: &Window,
    edges: smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge,
    start: Point<f64, Logical>,
    output: smithay::output::Output,
    cluster: crate::state::ClusterResizeSnapshot,
) {
    use crate::grabs::{ResizeGrab, SizeConstraints};
    use crate::state::StageWindow;
    use smithay::input::pointer::{Focus, GrabStartData};

    let initial_window_location = f
        .state()
        .stage
        .position_of(&StageWindow::Client(window.clone()))
        .unwrap();
    let initial_window_size = window.geometry().size;

    let surface = server_surface(window);
    f.state()
        .begin_client_resize(window, &surface, edges, initial_window_size, None);

    let grab = ResizeGrab::new(
        GrabStartData {
            focus: None,
            button: asciiwm::config::BTN_LEFT,
            location: start,
        },
        window.clone(),
        edges,
        initial_window_location,
        initial_window_size,
        output,
        SizeConstraints::for_window(window),
        cluster,
        None,
        None,
    );

    let pointer = f.state().seat.get_pointer().unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    pointer.set_grab(f.state(), grab, serial, Focus::Clear);
}

fn is_activated(window: &Window) -> bool {
    use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
    window
        .toplevel()
        .expect("toplevel")
        .with_pending_state(|s| s.states.contains(xdg_toplevel::State::Activated))
}

fn map_top_panel(f: &mut Fixture, id: client::ClientId, height: u32) {
    let created = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Top, "panel");
    let surface = created.surface.clone();
    created.set_configure_props(client::LayerConfigureProps {
        size: Some((1920, height)),
        anchor: Some(
            zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        ),
        exclusive_zone: Some(height as i32),
        ..Default::default()
    });
    created.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&surface);
    layer.set_size(1920, height as u16);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);
}

fn map_top_layer(
    f: &mut Fixture,
    id: client::ClientId,
    namespace: &str,
    size: (u32, u32),
    anchor: Option<zwlr_layer_surface_v1::Anchor>,
) -> wayland_client::protocol::wl_surface::WlSurface {
    let created = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Top, namespace);
    let surface = created.surface.clone();
    created.set_configure_props(client::LayerConfigureProps {
        size: Some(size),
        anchor,
        exclusive_zone: Some(0),
        ..Default::default()
    });
    created.commit();
    f.roundtrip(id);

    let layer = f.client(id).layer(&surface);
    layer.set_size(size.0 as u16, size.1 as u16);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

fn assert_click_grab(f: &mut Fixture, why: &str) {
    let (pan_grab, click_grab) = f
        .state()
        .seat
        .get_pointer()
        .unwrap()
        .with_grab(|_, g| {
            (
                g.is::<crate::grabs::PanGrab>(),
                g.is::<crate::grabs::ScreenSpaceClickGrab>(),
            )
        })
        .unwrap_or((false, false));
    assert_eq!((pan_grab, click_grab), (false, true), "{why}");
}
