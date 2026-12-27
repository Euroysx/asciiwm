use smithay::utils::{Point, Size};

use asciiwm::config::{Action, Direction};

use crate::state::StageWindow;

use super::{Fixture, PositionOfI32, config, map_window, window_by_app_id};

#[test]
fn fullscreen_moves_to_target_output() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let _out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-1")
    );

    let _ = f.client(id).window(&surface).format_recent_configures();

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));
    f.double_roundtrip(id);

    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-2")
    );
    assert!(f.state().fullscreen_window_on(&out1).is_none());
    assert_eq!(f.state().focused_window().as_ref(), Some(&window));

    let post = f.client(id).window(&surface).format_recent_configures();
    assert!(
        post.lines()
            .any(|l| l.contains("Fullscreen") && l.contains("1280") && l.contains("720")),
        "expected a Fullscreen configure at the target size, got:\n{post}"
    );
}

#[test]
fn fullscreen_reassert_stays_on_moved_output() {
    let mut f = Fixture::new();
    let _out1 = f.add_output(1, (1920, 1080));
    let _out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-1")
    );

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-2")
    );
    assert_eq!(
        f.state().active_output().map(|o| o.name()).as_deref(),
        Some("HEADLESS-1")
    );

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-2")
    );
}

#[test]
fn pinned_rebinds_with_clamp() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [320, 240]
"#,
    ));
    let _out1 = f.add_output(1, (1920, 1080));
    let _out2 = f.add_output(2, (800, 600));
    let id = f.add_client();

    map_window(&mut f, id, "pin", (320, 240));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(site.output, "HEADLESS-1");
    assert_eq!(site.screen_pos, Point::from((800, 420)));

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));

    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(site.output, "HEADLESS-2");
    assert_eq!(site.screen_pos, Point::from((480, 360)));
    assert!(f.state().is_pinned(&window));
}

#[test]
fn a_decorated_pin_rebinds_with_its_whole_frame_on_screen() {
    let mut f = Fixture::with_config(config(
        r#"
[decorations]
border_width = 4

[[window_rules]]
app_id = "pin"
pinned_to_screen = true
decoration = "server"
size = [328, 289]
"#,
    ));
    let _out1 = f.add_output(1, (1920, 1080));
    let _out2 = f.add_output(2, (800, 600));
    let id = f.add_client();

    map_window(&mut f, id, "pin", (320, 240));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    let chrome = f.state().element_chrome(&window);
    assert_eq!(
        (chrome.bar, chrome.border),
        (25, 4),
        "precondition: the pin wears a bar and a border"
    );

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));

    let site = f.state().stage.pin_of(&window).cloned().unwrap();
    assert_eq!(site.output, "HEADLESS-2");
    let frame = chrome.frame_loc(site.screen_pos);
    assert_eq!(frame, Point::from((472, 327)));
    let frame_size = chrome.frame_size(Size::from((320, 240)));
    assert_eq!(
        (frame.x + frame_size.w, frame.y + frame_size.h),
        (800, 600),
        "the whole frame stays inside the target output"
    );
}

#[test]
fn single_output_fullscreen_stays() {
    let mut f = Fixture::new();
    let _out1 = f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "fs", (400, 300));
    let window = window_by_app_id(&mut f, "fs").unwrap();

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert!(f.state().is_window_fullscreen(&window));

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));

    assert!(f.state().is_window_fullscreen(&window));
}

#[test]
fn fullscreen_opens_on_pin_output() {
    let mut f = Fixture::with_config(config(
        r#"
[[window_rules]]
app_id = "pin"
pinned_to_screen = true
size = [400, 300]
"#,
    ));
    let _out1 = f.add_output(1, (1920, 1080));
    let _out2 = f.add_output(2, (1280, 720));
    let id = f.add_client();

    let surface = map_window(&mut f, id, "pin", (400, 300));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    assert_eq!(
        f.state().stage.pin_of(&window).unwrap().output,
        "HEADLESS-1"
    );

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));
    assert_eq!(
        f.state().stage.pin_of(&window).unwrap().output,
        "HEADLESS-2"
    );
    assert_eq!(
        f.state().active_output().map(|o| o.name()).as_deref(),
        Some("HEADLESS-1")
    );

    f.client(id).window(&surface).set_fullscreen(None);
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.fullscreen_output_of(&window),
        Some("HEADLESS-2")
    );

    f.client(id).window(&surface).unset_fullscreen();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().stage.pin_of(&window).unwrap().output,
        "HEADLESS-2"
    );
    assert!(f.state().is_pinned(&window));
}

#[test]
fn canvas_window_moves_to_target_output() {
    let mut f = Fixture::new();
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    crate::state::output_state(&out2).camera = Point::from((5000.0, 5000.0));
    let id = f.add_client();

    map_window(&mut f, id, "app", (400, 300));
    let window = window_by_app_id(&mut f, "app").unwrap();
    assert_eq!(
        f.state().output_for_window(&window).map(|o| o.name()),
        Some(out1.name())
    );

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));

    assert_eq!(
        f.state().output_for_window(&window).map(|o| o.name()),
        Some(out2.name())
    );
}

#[test]
fn stand_in_moves_to_target_output() {
    let mut f = Fixture::new();
    let _out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1280, 720));
    crate::state::output_state(&out2).camera = Point::from((5000.0, 5000.0));

    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
    f.state().focus_and_raise_suspended(sid);
    assert_eq!(
        f.state().gated_suspended_focus(),
        Some(sid),
        "precondition: the stand-in holds focus"
    );

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));

    let s = f.state().find_suspended(sid).unwrap();
    let bar = f.state().config.decorations.title_bar_height;
    assert_eq!(
        f.state()
            .stage
            .position_of_i32(&StageWindow::Suspended(s.clone())),
        Some(Point::from((5440, 5210 + bar / 2))),
        "the stand-in centers on the target output's usable area"
    );
    assert_eq!(
        f.state()
            .output_for_window(&StageWindow::Suspended(s))
            .map(|o| o.name()),
        Some(out2.name())
    );
    assert_eq!(
        f.state().gated_suspended_focus(),
        Some(sid),
        "focus follows the stand-in to the target output"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn stand_in_send_to_output_single_output_is_noop() {
    let mut f = Fixture::new();
    let _out1 = f.add_output(1, (1920, 1080));

    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
    f.state().focus_and_raise_suspended(sid);

    f.state()
        .execute_action(&Action::SendToOutput(Direction::Right));

    let s = f.state().find_suspended(sid).unwrap();
    assert_eq!(
        f.state().stage.position_of_i32(&StageWindow::Suspended(s)),
        Some(Point::from((400, 300))),
        "a single output leaves the stand-in in place"
    );

    f.state().dismiss_suspended(sid);
}
