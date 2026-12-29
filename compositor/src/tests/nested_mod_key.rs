use asciiwm::config::{BTN_LEFT, BTN_MIDDLE, Config};
use smithay::desktop::Window;
use smithay::utils::{Logical, Point};

use crate::grabs::{MoveGrab, PanGrab};
use crate::state::{AsciiWm, capture_spawns, take_captured_spawns};

use super::input_backend::{FakeDevice, key_press, key_release, pointer_to, press, release};
use super::{Fixture, PositionOfI32, map_window, window_by_app_id};

const KEY_MINUS: u32 = 12;
const KEY_Q: u32 = 16;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_LEFTALT: u32 = 56;
const KEY_LEFTMETA: u32 = 125;

fn nested_config(toml: &str) -> Config {
    let (config, warnings) = Config::from_toml_collect_for(toml, true).unwrap();
    assert!(warnings.is_empty(), "test config warns: {warnings:#?}");
    config
}

#[test]
fn canvas_fullscreen_is_nested_only_and_can_be_rebound() {
    use asciiwm::config::Action;
    let bound = |cfg: &Config| {
        cfg.iter_key_bindings()
            .any(|(_, action)| *action == Action::ToggleCanvasFullscreen)
    };
    let template = r#"[bindings]
disable_defaults = ["keys"]
[keybindings]
"mod+F11" = "toggle-canvas-fullscreen""#;
    assert!(bound(&nested_config("")));
    assert!(bound(&nested_config(template)));
    assert!(!bound(&nested_config("[keybindings]\n'mod+F11' = 'none'")));
    let (session, errors) = Config::from_toml_collect_for(template, false).unwrap();
    assert!(errors.is_empty());
    assert!(!bound(&session));
    assert!(!Action::ToggleCanvasFullscreen.ends_fullscreen());
}

fn nested_fixture(toml: &str) -> Fixture {
    Fixture::with_config_for(nested_config(toml), true)
}

fn center_of(f: &mut Fixture, window: &Window) -> Point<f64, Logical> {
    let pos = f.state().stage.position_of_i32(window).expect("staged");
    let size = window.geometry().size;
    Point::from((
        pos.x as f64 + size.w as f64 / 2.0,
        pos.y as f64 + size.h as f64 / 2.0,
    ))
}

fn window_under_pointer(f: &mut Fixture) -> Window {
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(f, id, "app", (400, 300));
    let window = window_by_app_id(f, "app").unwrap();
    f.state().with_output_state(|os| {
        os.camera_target = None;
        os.zoom_target = None;
    });
    let center = center_of(f, &window);
    pointer_to(f, &FakeDevice::mouse(), center);
    window
}

fn pointer_on_empty_canvas(f: &mut Fixture) {
    f.add_output(1, (1920, 1080));
    f.state().with_output_state(|os| {
        os.camera_target = None;
        os.zoom_target = None;
    });
    pointer_to(f, &FakeDevice::mouse(), Point::from((600.0, 450.0)));
}

fn zooms_out_with(f: &mut Fixture, modifier: u32) -> bool {
    let resting = f.state().zoom_target();
    key_press(f, modifier);
    key_press(f, KEY_MINUS);
    let moved = f.state().zoom_target() != resting;
    key_release(f, KEY_MINUS);
    key_release(f, modifier);
    f.state().with_output_state(|os| os.zoom_target = None);
    moved
}

fn pans_with(f: &mut Fixture, modifier: u32) -> bool {
    let mouse = FakeDevice::mouse();
    key_press(f, modifier);
    press(f, &mouse, BTN_LEFT);
    let panning = grab_is::<PanGrab>(f);
    release(f, &mouse, BTN_LEFT);
    key_release(f, modifier);
    panning
}

fn grab_is<G: smithay::input::pointer::PointerGrab<AsciiWm>>(f: &mut Fixture) -> bool {
    f.state()
        .seat
        .get_pointer()
        .unwrap()
        .with_grab(|_, g| g.is::<G>())
        .unwrap_or(false)
}

#[test]
fn nested_with_no_mod_key_a_key_binding_takes_alt() {
    let mut f = nested_fixture("");
    window_under_pointer(&mut f);

    assert!(zooms_out_with(&mut f, KEY_LEFTALT), "alt+minus zooms out");
    assert!(
        !zooms_out_with(&mut f, KEY_LEFTMETA),
        "super is left to the host desktop"
    );
}

#[test]
fn nested_with_no_mod_key_a_mouse_binding_takes_alt() {
    let mut f = nested_fixture("");
    pointer_on_empty_canvas(&mut f);

    assert!(pans_with(&mut f, KEY_LEFTALT), "alt+left pans anywhere");
    assert!(!pans_with(&mut f, KEY_LEFTMETA), "super+left does not");
}

#[test]
fn nested_with_mod_key_super_keeps_super() {
    let mut f = nested_fixture("mod_key = \"super\"\n");
    window_under_pointer(&mut f);

    assert!(zooms_out_with(&mut f, KEY_LEFTMETA));
    assert!(!zooms_out_with(&mut f, KEY_LEFTALT));
}

#[test]
fn not_nested_with_no_mod_key_is_super() {
    let mut f = Fixture::new();
    window_under_pointer(&mut f);

    assert!(zooms_out_with(&mut f, KEY_LEFTMETA));
    assert!(!zooms_out_with(&mut f, KEY_LEFTALT));
}

#[test]
fn a_reload_in_a_nested_session_keeps_alt() {
    let mut f = nested_fixture("");
    window_under_pointer(&mut f);

    f.state()
        .reload_config_from_contents("[navigation]\ndrift = 0.5\n");
    f.state().pending_mode_changes.clear();

    assert!(zooms_out_with(&mut f, KEY_LEFTALT));
    assert!(!zooms_out_with(&mut f, KEY_LEFTMETA));
}

#[test]
fn a_reload_in_a_nested_session_honours_a_mod_key_it_now_sets() {
    let mut f = nested_fixture("");
    window_under_pointer(&mut f);
    assert!(
        !zooms_out_with(&mut f, KEY_LEFTMETA),
        "test setup: super is the host's"
    );

    f.state()
        .reload_config_from_contents("mod_key = \"super\"\n");
    f.state().pending_mode_changes.clear();

    assert!(zooms_out_with(&mut f, KEY_LEFTMETA));
    assert!(!zooms_out_with(&mut f, KEY_LEFTALT));
}

#[test]
fn with_alt_as_mod_alt_middle_still_maximizes_the_window() {
    let mut f = nested_fixture("");
    let window = window_under_pointer(&mut f);
    let mouse = FakeDevice::mouse();

    key_press(&mut f, KEY_LEFTALT);
    press(&mut f, &mouse, BTN_MIDDLE);

    assert!(
        f.state().stage.is_fit(&window),
        "alt+middle is maximize-window-snapped"
    );
    assert!(
        !f.state().stage.is_fill(&window),
        "mod+middle must not take the combo over"
    );
    release(&mut f, &mouse, BTN_MIDDLE);
    key_release(&mut f, KEY_LEFTALT);
}

#[test]
fn with_alt_as_mod_alt_left_on_a_window_still_moves_it() {
    let mut f = nested_fixture("");
    window_under_pointer(&mut f);
    let mouse = FakeDevice::mouse();

    key_press(&mut f, KEY_LEFTALT);
    press(&mut f, &mouse, BTN_LEFT);

    assert!(
        grab_is::<MoveGrab>(&mut f),
        "alt+left on a window moves it; the mod+left pan applies off windows"
    );
    release(&mut f, &mouse, BTN_LEFT);
    key_release(&mut f, KEY_LEFTALT);
}

#[test]
fn nested_a_mod_alt_shift_q_binding_leaves_alt_shift_q_to_suspend_window() {
    let _capture = capture_spawns();
    let mut f =
        nested_fixture("[keybindings]\n\"mod+alt+shift+q\" = \"exec systemctl poweroff\"\n");
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "app", (400, 300));

    for key in [KEY_LEFTALT, KEY_LEFTSHIFT, KEY_Q] {
        key_press(&mut f, key);
    }
    for key in [KEY_Q, KEY_LEFTSHIFT, KEY_LEFTALT] {
        key_release(&mut f, key);
    }
    f.roundtrip(id);

    assert_eq!(take_captured_spawns(), Vec::<String>::new());
    assert!(f.client(id).window(&surface).close_requested);
}
