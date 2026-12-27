use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use asciiwm::config::{Config, RestoreWindows};
use asciiwm::desktop_entry::DesktopEntryCache;
use asciiwm::session::{self, Origin, SessionEntry, SessionEnvelope, SessionOutput};
use smithay::utils::{Point, Rectangle, SERIAL_COUNTER, Size};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::decorations::DecorationHit;
use crate::input::DecoTarget;
use crate::state::{
    CameraSeed, FocusTarget, RelaunchCommand, StageWindow, SuspendedWindow, WRITE_DEBOUNCE,
};

use super::real::TempDir;
use super::relaunch::{begin_window, finish_window, present_token};
use super::{
    Fixture, PositionOfI32, TICK, ack_with_size, adopt_last_configure, config, map_window,
    server_surface, window_by_app_id,
};

fn config_restore(on: bool) -> Config {
    config(&format!("[session]\nrestore_windows = {on}\n"))
}

fn config_camera_off() -> Config {
    config("[session]\nrestore_camera = false\n")
}

fn restore_toml(on: bool, rules_toml: &str) -> String {
    format!("[session]\nrestore_windows = {on}\n{rules_toml}")
}

fn config_restore_with_rule(on: bool, rules_toml: &str) -> Config {
    config(&restore_toml(on, rules_toml))
}

fn inject_cache(f: &mut Fixture, tmp: &TempDir, stems: &[&str]) {
    for stem in stems {
        let contents = format!("[Desktop Entry]\nType=Application\nName={stem}\nExec={stem}\n");
        std::fs::write(tmp.path().join(format!("{stem}.desktop")), contents).unwrap();
    }
    f.state().desktop_entry_cache = Some(DesktopEntryCache::new(vec![tmp.path().to_path_buf()]));
}

fn map_at(
    f: &mut Fixture,
    id: super::client::ClientId,
    app_id: &str,
    size: (u16, u16),
    pos: (i32, i32),
) -> wayland_client::protocol::wl_surface::WlSurface {
    let surface = map_window(f, id, app_id, size);
    let window = window_by_app_id(f, app_id).unwrap();
    f.state().map_window(StageWindow::Client(window), pos, true);
    surface
}

fn map_titled_at(
    f: &mut Fixture,
    id: super::client::ClientId,
    app_id: &str,
    title: &str,
    size: (u16, u16),
    pos: (i32, i32),
) {
    let surface = map_at(f, id, app_id, size, pos);
    let window = f.client(id).window(&surface);
    window.set_title(title);
    window.commit();
    f.roundtrip(id);
}

fn suspended_in_order(
    f: &mut Fixture,
) -> Vec<(Rc<SuspendedWindow>, Point<i32, smithay::utils::Logical>)> {
    let stage = &f.state().stage;
    stage
        .windows()
        .filter_map(|w| {
            let s = w.suspended()?;
            let pos = stage.position_of_i32(w).unwrap_or_default();
            Some((s.clone(), pos))
        })
        .collect()
}

fn entry(id: u64, app: &str, origin: Origin) -> SessionEntry {
    SessionEntry {
        id,
        app_id: app.to_string(),
        desktop_id: format!("{app}.desktop"),
        display_name: app.to_uppercase(),
        position: [100, 200],
        size: [400, 300],
        origin,
        csd: false,
        focused: false,
        relaunch_command: None,
        relaunch_label: None,
    }
}

#[test]
fn quit_serialize_round_trip() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    {
        let cache = TempDir::new();
        let mut f = Fixture::with_config(config_restore(true));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &["alpha", "beta"]);
        f.state().session_store.path = Some(path.clone());

        let a = f.add_client();
        map_at(&mut f, a, "alpha", (400, 300), (500, 500));
        let b = f.add_client();
        map_at(&mut f, b, "beta", (200, 200), (-300, 100));

        f.state().session_store_write_now();
    }

    let saved = session::read(&path);
    assert_eq!(saved.entries.len(), 2);
    assert_eq!(saved.entries[0].app_id, "alpha");
    assert_eq!(saved.entries[1].app_id, "beta");
    assert!(saved.entries.iter().all(|e| e.origin == Origin::Quit));

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 2);
    assert_eq!(restored[0].0.identity.app_id, "alpha");
    assert_eq!(restored[0].1, Point::from((500, 525)));
    assert_eq!(restored[0].0.size.get(), Size::from((400, 275)));
    assert_eq!(restored[0].0.origin, Origin::Quit);
    assert_eq!(restored[1].0.identity.app_id, "beta");
    assert_eq!(restored[1].1, Point::from((-300, 125)));
    assert_eq!(restored[1].0.size.get(), Size::from((200, 175)));

    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn relaunch_command_round_trips_through_the_session_file() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let cmd = vec![
        "alpha".to_string(),
        "--resume".to_string(),
        "x y".to_string(),
    ];
    let command = RelaunchCommand::new(cmd.clone(), Some("notes".into())).unwrap();

    {
        let cache = TempDir::new();
        let mut f = Fixture::with_config(config_restore(true));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &["alpha", "beta"]);
        f.state().session_store.path = Some(path.clone());

        let a = f.add_client();
        map_at(&mut f, a, "alpha", (400, 300), (500, 500));
        let b = f.add_client();
        map_at(&mut f, b, "beta", (200, 200), (-300, 100));
        let alpha = window_by_app_id(&mut f, "alpha").unwrap();
        RelaunchCommand::set(&alpha, Some(command.clone()));

        f.state().session_store_write_now();
    }

    let saved = session::read(&path);
    assert_eq!(saved.entries[0].relaunch_command, Some(cmd));
    assert_eq!(saved.entries[0].relaunch_label.as_deref(), Some("notes"));
    assert_eq!(saved.entries[1].relaunch_command, None);
    assert_eq!(saved.entries[1].relaunch_label, None);

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(*restored[0].0.relaunch_command.borrow(), Some(command));
    assert_eq!(*restored[1].0.relaunch_command.borrow(), None);
    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn a_window_with_only_a_relaunch_command_is_saved_and_restored() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let argv = vec!["noentry".to_string(), "--resume".to_string()];
    let command = RelaunchCommand::new(argv.clone(), None).unwrap();

    {
        let cache = TempDir::new();
        let mut f = Fixture::with_config(config_restore(true));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &[]);
        f.state().session_store.path = Some(path.clone());

        let id = f.add_client();
        map_at(&mut f, id, "noentry", (400, 300), (500, 500));
        let window = window_by_app_id(&mut f, "noentry").unwrap();
        RelaunchCommand::set(&window, Some(command.clone()));

        f.state().session_store_write_now();
    }

    let saved = session::read(&path);
    let [entry] = saved.entries.as_slice() else {
        panic!("one saved window, got {:?}", saved.entries);
    };
    assert_eq!(
        (
            entry.app_id.as_str(),
            entry.desktop_id.as_str(),
            entry.display_name.as_str(),
            entry.relaunch_command.clone(),
        ),
        ("noentry", "noentry", "noentry", Some(argv))
    );

    let cache = TempDir::new();
    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &[]);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    let [(stand_in, _)] = restored.as_slice() else {
        panic!("one restored stand-in, got {}", restored.len());
    };
    assert_eq!(stand_in.identity.app_id, "noentry");
    assert_eq!(*stand_in.relaunch_command.borrow(), Some(command));

    f.state().take_relaunch_spawns_for_test();
    assert!(f.state().relaunch_suspended(stand_in.id));
    let spawned: Vec<String> = f
        .state()
        .take_relaunch_spawns_for_test()
        .into_iter()
        .map(|(command, _)| command)
        .collect();
    assert_eq!(spawned, ["'noentry' '--resume'"]);
    f.state().dismiss_suspended(stand_in.id);
}

#[test]
fn a_window_waiting_for_its_first_placement_is_saved_once_it_maps() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let cache = TempDir::new();
    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "pending"]);
    f.state().session_store.path = Some(path.clone());
    let saved_apps = |path: &std::path::Path| -> Vec<String> {
        session::read(path)
            .entries
            .into_iter()
            .map(|e| e.app_id)
            .collect()
    };

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let p = f.add_client();
    let surface = begin_window(&mut f, p, "pending");
    f.state().session_store_write_now();
    assert_eq!(
        saved_apps(&path),
        ["alpha"],
        "the window waiting for its placement must not be saved, the mapped one must"
    );

    finish_window(&mut f, p, &surface, (300, 200));
    f.state().session_store_write_now();
    assert_eq!(
        saved_apps(&path),
        ["alpha", "pending"],
        "the window must be saved once it is placed"
    );
}

fn entry_with_command(id: u64, app: &str, command: Vec<&str>) -> SessionEntry {
    SessionEntry {
        desktop_id: app.to_string(),
        relaunch_command: Some(command.into_iter().map(String::from).collect()),
        ..entry(id, app, Origin::Explicit)
    }
}

#[test]
fn an_empty_relaunch_command_in_the_file_relaunches_from_the_desktop_entry() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![
            entry_with_command(1, "alpha", vec![]),
            entry_with_command(2, "beta", vec!["", "--resume"]),
        ],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let cache = TempDir::new();
    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 2, "both windows are restored");
    assert!(
        restored
            .iter()
            .all(|(s, _)| s.relaunch_command.borrow().is_none())
    );

    f.state().session_store_write_now();
    assert!(
        session::read(&path)
            .entries
            .iter()
            .all(|e| e.relaunch_command.is_none()),
        "the next write drops the empty commands"
    );

    for (s, _) in &restored {
        assert!(f.state().relaunch_suspended(s.id));
    }
    let spawned: Vec<String> = f
        .state()
        .take_relaunch_spawns_for_test()
        .into_iter()
        .map(|(command, _)| command)
        .collect();
    assert_eq!(spawned, ["'alpha'", "'beta'"]);
    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn a_carried_entry_loses_its_empty_relaunch_command() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let carried = SessionEntry {
        origin: Origin::Quit,
        ..entry_with_command(1, "alpha", vec![""])
    };
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![carried],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(false));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    assert!(
        suspended_in_order(&mut f).is_empty(),
        "precondition: the record is carried, not materialized"
    );

    f.state().session_store_write_now();
    let after = session::read(&path);
    assert_eq!(after.entries.len(), 1);
    assert_eq!(after.entries[0].relaunch_command, None);
}

#[test]
fn a_stray_or_empty_relaunch_label_loads_as_none() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let stray = |id, app, origin| SessionEntry {
        origin,
        relaunch_command: None,
        relaunch_label: Some("notes".into()),
        ..entry(id, app, origin)
    };
    let empty = |id, app: &str, origin| SessionEntry {
        origin,
        relaunch_label: Some(String::new()),
        ..entry_with_command(id, app, vec![app, "--resume"])
    };
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![
            stray(1, "alpha", Origin::Explicit),
            empty(2, "beta", Origin::Explicit),
            stray(3, "gamma", Origin::Quit),
            empty(4, "delta", Origin::Quit),
        ],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(false));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 2);
    assert_eq!(*restored[0].0.relaunch_command.borrow(), None);
    assert_eq!(
        *restored[1].0.relaunch_command.borrow(),
        RelaunchCommand::new(vec!["beta".into(), "--resume".into()], None)
    );

    f.state().session_store_write_now();
    let after = session::read(&path);
    assert_eq!(after.entries.len(), 4);
    assert!(
        after.entries.iter().all(|e| e.relaunch_label.is_none()),
        "the next write drops the stray and empty labels"
    );
    let delta = after.entries.iter().find(|e| e.app_id == "delta").unwrap();
    assert_eq!(
        delta.relaunch_command,
        Some(vec!["delta".into(), "--resume".into()]),
        "an empty label costs the carried record nothing else"
    );
    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn a_stand_in_past_the_cap_is_saved_at_the_cap() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    let cap = crate::decorations::MAX_BUFFER_EXTENT;
    let sid = f
        .state()
        .insert_suspended_for_test(1, (100, 100), Size::from((cap, cap)), "s", "S");
    let chrome = f.state().suspended_chrome();

    f.state().session_store_write_now();

    let saved = session::read(&path);
    assert_eq!(saved.entries[0].size, [cap, cap]);
    let body = chrome.content_size(Size::from((cap, cap)));
    let (x, y) = asciiwm::canvas::content_to_rule(
        asciiwm::canvas::CanvasLoc::from((100, 100)),
        body,
        chrome,
    );
    assert_eq!(saved.entries[0].position, [x, y]);
    f.state().dismiss_suspended(sid);
}

#[test]
fn restored_stand_in_has_clickable_label() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(1, "myapp", Origin::Explicit)],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1);
    let (s, pos) = (restored[0].0.clone(), restored[0].1);
    let sid = s.id;
    assert!(
        !s.identity.display_name.is_empty(),
        "restored display name is non-empty"
    );

    let cold = f
        .state()
        .build_suspended_chrome_for_test(sid, false, false)
        .unwrap();
    assert!(!cold.4, "cold key marks fonts-not-ready");
    let warm = f
        .state()
        .build_suspended_chrome_for_test(sid, false, true)
        .unwrap();
    assert!(warm.4, "warm key marks fonts-ready");
    assert_ne!(cold, warm, "font readiness invalidates the label cache");

    s.chrome.borrow_mut().label_rect = Some(Rectangle::new(
        Point::from((150, 130)),
        Size::from((100, 40)),
    ));
    let body_center = Point::from((pos.x as f64 + 200.0, pos.y as f64 + 150.0));
    assert!(
        matches!(
            f.state().decoration_under(body_center),
            Some((DecoTarget::Suspended(_), DecorationHit::Label))
        ),
        "the restored stand-in's centered name is clickable"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn focus_round_trips_onto_the_restored_stand_in() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    {
        let cache = TempDir::new();
        let mut f = Fixture::with_config(config_restore(true));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &["alpha", "beta"]);
        f.state().session_store.path = Some(path.clone());

        let a = f.add_client();
        map_at(&mut f, a, "alpha", (400, 300), (-500, -200));
        let b = f.add_client();
        map_at(&mut f, b, "beta", (200, 200), (100, -200));

        let alpha = window_by_app_id(&mut f, "alpha").unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        f.state()
            .set_window_focus(Some(FocusTarget(server_surface(&alpha))), serial);

        f.state().session_store_write_now();
    }

    let saved = session::read(&path);
    let flagged: Vec<&str> = saved
        .entries
        .iter()
        .filter(|e| e.focused)
        .map(|e| e.app_id.as_str())
        .collect();
    assert_eq!(flagged, vec!["alpha"], "only the focused window is flagged");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    f.state().apply_restored_focus();

    let restored = suspended_in_order(&mut f);
    let alpha = restored
        .iter()
        .find(|(s, _)| s.identity.app_id == "alpha")
        .expect("alpha came back")
        .0
        .clone();
    assert_eq!(
        f.state().gated_suspended_focus(),
        Some(alpha.id),
        "the focused window's stand-in holds the focus"
    );
    assert!(
        matches!(
            f.state().focused_anchor_element(),
            Some(StageWindow::Suspended(s)) if s.id == alpha.id
        ),
        "the restored focus is the auto-placement anchor"
    );
    let order: Vec<&str> = restored
        .iter()
        .map(|(s, _)| s.identity.app_id.as_str())
        .collect();
    assert_eq!(
        order,
        vec!["alpha", "beta"],
        "granting the focus does not raise the stand-in — the saved z-order stands"
    );

    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn an_unfocused_session_restores_unfocused() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    {
        let cache = TempDir::new();
        let mut f = Fixture::with_config(config_restore(true));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &["alpha"]);
        f.state().session_store.path = Some(path.clone());

        let a = f.add_client();
        map_at(&mut f, a, "alpha", (400, 300), (-500, -200));
        let serial = SERIAL_COUNTER.next_serial();
        f.state().set_window_focus(None, serial);

        f.state().session_store_write_now();
    }

    let saved = session::read(&path);
    assert!(
        saved.entries.iter().all(|e| !e.focused),
        "nothing is flagged when nothing was focused"
    );

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    f.state().apply_restored_focus();

    assert_eq!(f.state().gated_suspended_focus(), None);
    for (s, _) in suspended_in_order(&mut f) {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn an_off_screen_restored_focus_is_withheld() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut far = entry(1, "faraway", Origin::Explicit);
    far.position = [40_000, 40_000];
    far.focused = true;
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![far],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    f.state().apply_restored_focus();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1, "the stand-in itself still comes back");
    assert_eq!(
        f.state().gated_suspended_focus(),
        None,
        "focus is not handed to a stand-in outside the viewport"
    );

    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn a_withheld_restored_focus_survives_to_the_next_boot() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut far = entry(1, "faraway", Origin::Explicit);
    far.position = [40_000, 40_000];
    far.focused = true;
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![far],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    {
        let mut f = Fixture::with_config(config_restore(true));
        f.skip_baseline_check();
        f.add_output(1, (1920, 1080));
        f.state().session_store.path = Some(path.clone());
        f.state().load_session();
        f.state().apply_restored_focus();
        assert_eq!(
            f.state().gated_suspended_focus(),
            None,
            "the off-screen stand-in is not focused"
        );
        f.state().session_store_write_now();
    }

    let rewritten = session::read(&path);
    let flagged: Vec<&str> = rewritten
        .entries
        .iter()
        .filter(|e| e.focused)
        .map(|e| e.app_id.as_str())
        .collect();
    assert_eq!(
        flagged,
        vec!["faraway"],
        "the rewrite keeps the record a withheld hand-over left pending"
    );

    let mut f = Fixture::with_config(config_restore(true));
    let saved = HashMap::from([(
        "HEADLESS-1".to_string(),
        (CameraSeed::Camera(Point::from((39_600.0, -40_350.0))), 1.0),
    )]);
    super::headless::add_output_with_saved(f.state(), 1, (1920, 1080), &saved);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    f.state().apply_restored_focus();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1);
    assert_eq!(
        f.state().gated_suspended_focus(),
        Some(restored[0].0.id),
        "the next boot that can see the stand-in grants the focus"
    );

    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn a_carried_entry_loses_its_stale_focus_flag() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut stale = entry(2, "onlyquit", Origin::Quit);
    stale.focused = true;
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(1, "keepme", Origin::Explicit), stale],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(false));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    f.state().apply_restored_focus();
    assert_eq!(
        f.state().gated_suspended_focus(),
        None,
        "a carried entry's flag restores no focus — it never materialized"
    );

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].0.identity.app_id, "keepme");
    f.state().dismiss_suspended(restored[0].0.id);
    f.state().session_store_write_now();

    let after = session::read(&path);
    assert_eq!(after.entries.len(), 1);
    assert_eq!(after.entries[0].app_id, "onlyquit");
    assert!(
        !after.entries[0].focused,
        "the carried entry is re-emitted unflagged"
    );
}

#[test]
fn flag_off_materializes_explicit_and_carries_quit() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![
            entry(1, "keepme", Origin::Explicit),
            entry(2, "onlyquit", Origin::Quit),
        ],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(false));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].0.identity.app_id, "keepme");

    f.state().dismiss_suspended(restored[0].0.id);
    f.state().session_store_write_now();
    let after = session::read(&path);
    assert_eq!(after.entries.len(), 1);
    assert_eq!(after.entries[0].app_id, "onlyquit");
    assert_eq!(after.entries[0].origin, Origin::Quit);
}

#[test]
fn restore_flip_on_drops_carried_quit_for_relaunched_app() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(2, "onlyquit", Origin::Quit)],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(false));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["onlyquit"]);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    assert_eq!(
        suspended_in_order(&mut f).len(),
        0,
        "nothing materializes while restore is off"
    );

    let id = f.add_client();
    map_at(&mut f, id, "onlyquit", (400, 300), (300, 300));

    f.state().config.session.restore_windows = RestoreWindows::StandIn;
    f.state().session_store_write_now();

    let after = session::read(&path);
    let count = after
        .entries
        .iter()
        .filter(|e| e.app_id == "onlyquit")
        .count();
    assert_eq!(
        count, 1,
        "the relaunched app serializes once, with no carried duplicate"
    );
}

#[test]
fn restore_flip_on_preserves_unrelaunched_carried_quit() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![
            entry(1, "appa", Origin::Quit),
            entry(2, "appb", Origin::Quit),
        ],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(false));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["appa", "appb"]);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let id = f.add_client();
    map_at(&mut f, id, "appa", (400, 300), (300, 300));

    f.state().config.session.restore_windows = RestoreWindows::StandIn;
    f.state().session_store_write_now();

    let after = session::read(&path);
    assert_eq!(
        after.entries.iter().filter(|e| e.app_id == "appa").count(),
        1,
        "the relaunched app is serialized once"
    );
    assert!(
        after
            .entries
            .iter()
            .any(|e| e.app_id == "appb" && e.origin == Origin::Quit),
        "the un-relaunched carried quit entry is preserved, not destroyed"
    );
}

#[test]
fn durable_camera_seeds_fresh_boot() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut outputs = BTreeMap::new();
    outputs.insert(
        "HEADLESS-1".to_string(),
        SessionOutput {
            camera: [-1234.0, -5678.0],
            zoom: 0.75,
        },
    );
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: Vec::new(),
        outputs,
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(false));
    f.state().config.session.restore_camera = true;
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let seed = f.state().saved_camera_state_over(HashMap::new());
    let (output, _global) =
        super::headless::add_output_with_saved(f.state(), 1, (1920, 1080), &seed);
    let (camera, zoom) = {
        let os = crate::state::output_state(&output);
        (os.camera, os.zoom)
    };
    assert_eq!(camera, Point::from((-1234.0, -5678.0)));
    assert_eq!(zoom, 0.75);
}

fn camera_restoring(path: &std::path::Path) -> Fixture {
    let mut f = Fixture::with_config(config_restore(false));
    f.state().config.session.restore_camera = true;
    f.state().session_store.path = Some(path.to_path_buf());
    f.state().load_session();
    f
}

fn park(output: &smithay::output::Output, view: SessionOutput) {
    let mut os = crate::state::output_state(output);
    os.camera = Point::from((view.camera[0], view.camera[1]));
    os.camera_target = None;
    os.zoom = view.zoom;
    os.zoom_target = None;
    os.zoom_animation_anchor = None;
}

fn view_of(output: &smithay::output::Output) -> SessionOutput {
    let os = crate::state::output_state(output);
    SessionOutput {
        camera: [os.camera.x, os.camera.y],
        zoom: os.zoom,
    }
}

fn saved_view(path: &std::path::Path, name: &str) -> Option<SessionOutput> {
    session::read(path).outputs.get(name).copied()
}

const VIEW_A: SessionOutput = SessionOutput {
    camera: [-1234.0, -5678.0],
    zoom: 0.75,
};
const VIEW_B: SessionOutput = SessionOutput {
    camera: [2048.0, 512.0],
    zoom: 0.5,
};

#[test]
fn an_unplugged_monitor_is_saved_at_its_last_view() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let envelope = SessionEnvelope {
        outputs: BTreeMap::from([("HEADLESS-2".to_string(), VIEW_A)]),
        ..SessionEnvelope::empty()
    };
    session::write(&path, &envelope, false).unwrap();

    {
        let mut f = camera_restoring(&path);
        f.add_output(1, (1920, 1080));
        let out2 = f.hotplug_output(2, (1920, 1080));
        assert_eq!(view_of(&out2), VIEW_A, "precondition: seeded from the file");
        park(&out2, VIEW_B);

        f.remove_output(&out2);
        f.state().session_store_write_now();
    }
    assert_eq!(saved_view(&path, "HEADLESS-2"), Some(VIEW_B));

    let mut f = camera_restoring(&path);
    let back = f.hotplug_output(2, (1920, 1080));
    assert_eq!(view_of(&back), VIEW_B);
}

#[test]
fn a_monitor_first_seen_this_session_is_saved_after_its_unplug() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = camera_restoring(&path);
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    park(&out2, VIEW_B);

    f.remove_output(&out2);
    f.state().session_store_write_now();

    assert_eq!(saved_view(&path, "HEADLESS-2"), Some(VIEW_B));
}

#[test]
fn a_monitor_unplugged_mid_flight_is_saved_at_its_landing() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = camera_restoring(&path);
    f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    park(&out2, VIEW_A);
    let landing = SessionOutput {
        camera: [-2840.0, -160.0],
        zoom: 0.25,
    };
    f.state().set_camera_anchor(
        &out2,
        Point::from((1000.0, 2000.0)),
        Point::from((960.0, 540.0)),
        landing.zoom,
    );
    f.state().tick_viewports(TICK);
    let now = view_of(&out2);
    assert!(
        now != VIEW_A && now != landing,
        "precondition: the flight is under way, at {now:?}"
    );

    f.remove_output(&out2);
    f.state().session_store_write_now();

    assert_eq!(saved_view(&path, "HEADLESS-2"), Some(landing));
}

#[test]
fn a_connected_monitor_is_saved_at_its_live_view() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    {
        let mut f = camera_restoring(&path);
        let out = f.add_output(1, (1920, 1080));
        park(&out, VIEW_B);
        f.state().session_store_write_now();
    }
    assert_eq!(saved_view(&path, "HEADLESS-1"), Some(VIEW_B));

    let mut f = camera_restoring(&path);
    let back = f.hotplug_output(1, (1920, 1080));
    assert_eq!(view_of(&back), VIEW_B);
}

#[test]
fn the_last_monitor_unplugged_is_saved_at_its_placeholders_live_view() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = camera_restoring(&path);
    let out = f.add_output(1, (1920, 1080));
    park(&out, VIEW_A);
    f.remove_output(&out);
    park(&out, VIEW_B);

    f.state().session_store_write_now();

    assert_eq!(saved_view(&path, "HEADLESS-1"), Some(VIEW_B));
    f.hotplug_output(1, (1920, 1080));
}

#[test]
fn the_last_monitor_replaced_by_another_is_saved_at_its_last_view() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = camera_restoring(&path);
    let out = f.add_output(1, (1920, 1080));
    park(&out, VIEW_B);
    f.remove_output(&out);
    f.hotplug_output(2, (1920, 1080));

    f.state().session_store_write_now();

    assert_eq!(saved_view(&path, "HEADLESS-1"), Some(VIEW_B));
}

#[test]
fn the_last_monitor_plugged_back_in_is_saved_at_its_placeholders_view() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = camera_restoring(&path);
    let out = f.add_output(1, (1920, 1080));
    park(&out, VIEW_A);
    f.remove_output(&out);
    park(&out, VIEW_B);
    f.hotplug_output(1, (1920, 1080));

    f.state().session_store_write_now();

    assert_eq!(saved_view(&path, "HEADLESS-1"), Some(VIEW_B));
}

#[test]
fn a_monitor_replacing_the_last_one_leaves_it_at_its_placeholders_view() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = camera_restoring(&path);
    let out = f.add_output(1, (1920, 1080));
    park(&out, VIEW_A);
    f.remove_output(&out);
    park(&out, VIEW_B);

    let other = f.hotplug_output(2, (1920, 1080));
    assert_eq!(
        view_of(&other),
        SessionOutput {
            camera: [-960.0, -540.0],
            zoom: 1.0,
        },
        "a monitor never seen before starts at the default view"
    );
    f.state().session_store_write_now();
    assert_eq!(saved_view(&path, "HEADLESS-1"), Some(VIEW_B));

    let back = f.hotplug_output(1, (1920, 1080));
    assert_eq!(view_of(&back), VIEW_B);
}

#[test]
fn center_seed_restores_the_framed_viewport() {
    let mut f = Fixture::with_config(Config::default());
    let logical = Size::from((1920, 1080));
    let camera = Point::from((-1234.0, -5678.0));
    let zoom = 0.75;
    let (x, y) = asciiwm::canvas::viewport_center(camera, zoom, logical);

    let saved = HashMap::from([(
        "HEADLESS-1".to_string(),
        (CameraSeed::Center { x, y }, zoom),
    )]);
    let (output, _global) =
        super::headless::add_output_with_saved(f.state(), 1, (1920, 1080), &saved);

    let (restored, restored_zoom) = {
        let os = crate::state::output_state(&output);
        (os.camera, os.zoom)
    };
    assert!(
        (restored.x - camera.x).abs() < 1e-6 && (restored.y - camera.y).abs() < 1e-6,
        "restored camera {restored:?} does not frame the published centre"
    );
    assert_eq!(restored_zoom, zoom);
}

#[test]
fn a_center_seed_resolving_out_of_range_is_refused() {
    let mut f = Fixture::with_config(Config::default());
    let saved = HashMap::from([(
        "HEADLESS-1".to_string(),
        (
            CameraSeed::Center {
                x: -(crate::state::POSITION_LIMIT as f64),
                y: 0.0,
            },
            0.5,
        ),
    )]);
    let (output, _global) =
        super::headless::add_output_with_saved(f.state(), 1, (1920, 1080), &saved);

    let (camera, zoom) = {
        let os = crate::state::output_state(&output);
        (os.camera, os.zoom)
    };
    assert_eq!(camera, Point::from((-960.0, -540.0)), "default camera");
    assert_eq!(zoom, 1.0, "default zoom");
}

#[test]
fn a_corrupt_zoom_center_seed_is_refused() {
    let mut f = Fixture::with_config(Config::default());
    let saved = HashMap::from([(
        "HEADLESS-1".to_string(),
        (CameraSeed::Center { x: 0.0, y: 0.0 }, 0.0),
    )]);
    let (output, _global) =
        super::headless::add_output_with_saved(f.state(), 1, (1920, 1080), &saved);

    let (camera, zoom) = {
        let os = crate::state::output_state(&output);
        (os.camera, os.zoom)
    };
    assert_eq!(camera, Point::from((-960.0, -540.0)), "default camera");
    assert_eq!(zoom, 1.0, "default zoom");
}

#[test]
fn out_of_range_entry_is_dropped_and_not_carried() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut bad = entry(1, "bad", Origin::Explicit);
    bad.size = [-1, 300];
    let good = entry(2, "good", Origin::Explicit);
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![bad, good],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1, "the negative-size entry was dropped");
    assert_eq!(restored[0].0.identity.app_id, "good");

    f.state().session_store_write_now();
    let after = session::read(&path);
    assert!(
        after.entries.iter().all(|e| e.app_id != "bad"),
        "the dropped entry does not reappear"
    );
    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn v1_session_entry_converts_body_to_frame_on_load() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    std::fs::write(
        &path,
        r#"{"version":1,"saved_at":0,"outputs":{},"entries":[
            {"id":1,"app_id":"legacy","desktop_id":"legacy.desktop","display_name":"Legacy",
             "position":[100,200],"size":[400,300],"origin":"explicit"}]}"#,
    )
    .unwrap();

    let mut f = Fixture::with_config(config("[decorations]\nborder_width = 4\n"));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1);
    let (s, pos) = (restored[0].0.clone(), restored[0].1);

    assert_eq!(
        s.size.get(),
        Size::from((400, 300)),
        "the stand-in's body is the v1 size verbatim, not shrunk by the chrome"
    );
    assert_eq!(pos, Point::from((-100, -350)));

    f.state().dismiss_suspended(s.id);
}

#[test]
fn v2_session_entry_round_trips_unchanged() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![SessionEntry {
            id: 1,
            app_id: "current".to_string(),
            desktop_id: "current.desktop".to_string(),
            display_name: "Current".to_string(),
            position: [100, 213],
            size: [408, 333],
            origin: Origin::Explicit,
            csd: false,
            focused: false,
            relaunch_command: None,
            relaunch_label: None,
        }],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config("[decorations]\nborder_width = 4\n"));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1);
    let (s, pos) = (restored[0].0.clone(), restored[0].1);
    assert_eq!(s.size.get(), Size::from((400, 300)));
    assert_eq!(pos, Point::from((-100, -350)));

    f.state().dismiss_suspended(s.id);
}

#[test]
fn unknown_session_version_is_quarantined_on_load() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    std::fs::write(
        &path,
        r#"{"version":999,"saved_at":0,"outputs":{},"entries":[]}"#,
    )
    .unwrap();

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    assert_eq!(suspended_in_order(&mut f).len(), 0);
    assert!(
        !path.exists(),
        "a future-version file is quarantined, not silently misread"
    );
}

#[test]
fn invalid_zoom_seed_is_ignored_and_reserializes_sane() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut outputs = BTreeMap::new();
    outputs.insert(
        "HEADLESS-1".to_string(),
        SessionOutput {
            camera: [-960.0, -540.0],
            zoom: 0.0,
        },
    );
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: Vec::new(),
        outputs,
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_restore(false));
    f.state().config.session.restore_camera = true;
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    assert!(
        !f.state()
            .session_store
            .durable_cameras
            .contains_key("HEADLESS-1"),
        "zoom 0.0 seed filtered out"
    );

    let seed = f.state().saved_camera_state_over(HashMap::new());
    let (output, _global) =
        super::headless::add_output_with_saved(f.state(), 1, (1920, 1080), &seed);
    let (camera, zoom) = {
        let os = crate::state::output_state(&output);
        (os.camera, os.zoom)
    };
    assert_eq!(zoom, 1.0, "default zoom, not 0.0");
    assert_eq!(camera, Point::from((-960.0, -540.0)));

    f.state().session_store.path = Some(path.clone());
    f.state().session_store_write_now();
    let after = session::read(&path);
    assert_eq!(
        after.outputs.get("HEADLESS-1").map(|o| o.zoom),
        Some(1.0),
        "the corrupt zoom self-healed on the next write"
    );
}

#[test]
fn restore_camera_off_skips_seed_but_materializes_windows() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut outputs = BTreeMap::new();
    outputs.insert(
        "HEADLESS-1".to_string(),
        SessionOutput {
            camera: [-1234.0, -5678.0],
            zoom: 0.75,
        },
    );
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(1, "good", Origin::Explicit)],
        outputs,
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_camera_off());
    assert!(!f.state().config.session.restore_camera);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    assert!(
        f.state()
            .session_store
            .durable_cameras
            .contains_key("HEADLESS-1"),
        "the durable camera is carried for the write side even with restore off"
    );
    assert!(
        !f.state()
            .saved_camera_state_over(HashMap::new())
            .contains_key("HEADLESS-1"),
        "restore off withholds the durable seed from a connecting output"
    );
    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1, "the saved window materialized");
    assert_eq!(restored[0].0.identity.app_id, "good");

    let seed = f.state().saved_camera_state_over(HashMap::new());
    let (output, _global) =
        super::headless::add_output_with_saved(f.state(), 1, (1920, 1080), &seed);
    let (camera, zoom) = {
        let os = crate::state::output_state(&output);
        (os.camera, os.zoom)
    };
    assert_eq!(
        camera,
        Point::from((-960.0, -540.0)),
        "default centered camera"
    );
    assert_eq!(zoom, 1.0, "default zoom");

    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn restore_camera_off_preserves_disconnected_output_camera() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut outputs = BTreeMap::new();
    outputs.insert(
        "HEADLESS-2".to_string(),
        SessionOutput {
            camera: [-1234.0, -5678.0],
            zoom: 0.75,
        },
    );
    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: Vec::new(),
        outputs,
    };
    session::write(&path, &envelope, false).unwrap();

    let mut f = Fixture::with_config(config_camera_off());
    assert!(!f.state().config.session.restore_camera);
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    f.state().session_store_write_now();

    let after = session::read(&path);
    let saved = after
        .outputs
        .get("HEADLESS-2")
        .expect("the disconnected output's camera survived the rewrite");
    assert_eq!(saved.camera, [-1234.0, -5678.0]);
    assert_eq!(saved.zoom, 0.75);
}

fn pan_output(output: &smithay::output::Output, dx: f64, dy: f64) {
    let mut os = crate::state::output_state(output);
    os.camera += Point::from((dx, dy));
}

#[test]
fn a_pan_arms_the_debounce_and_a_jitter_nudge_does_not() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);

    f.state().session_store_write_now();
    pan_output(&output, 40.0, -25.0);
    f.pump(1);
    assert!(
        f.state().session_store_dirty(),
        "a pan is durable session state: the envelope always serializes cameras"
    );

    f.state().session_store_write_now();
    pan_output(&output, 0.4, 0.4);
    f.pump(1);
    assert!(
        !f.state().session_store_dirty(),
        "a sub-threshold nudge is jitter — arming on it would rewrite the file \
         once a second on an idle desktop"
    );
}

#[test]
fn a_zoom_change_arms_the_debounce_and_a_finer_one_does_not() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);

    f.state().session_store_write_now();
    crate::state::output_state(&output).zoom = 0.998;
    f.pump(1);
    assert!(
        f.state().session_store_dirty(),
        "a zoom past the threshold arms the durable write"
    );

    f.state().session_store_write_now();
    crate::state::output_state(&output).zoom = 0.9975;
    f.pump(1);
    assert!(
        !f.state().session_store_dirty(),
        "a zoom delta under 0.001 is jitter"
    );
}

#[test]
fn sub_threshold_drift_accumulates_until_it_arms() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);
    f.state().session_store_write_now();

    for step in 1..=2 {
        pan_output(&output, 0.2, 0.0);
        f.pump(1);
        assert!(
            !f.state().session_store_dirty(),
            "{step} steps of 0.2px is still under the 0.5px threshold"
        );
    }
    pan_output(&output, 0.2, 0.0);
    f.pump(1);
    assert!(
        f.state().session_store_dirty(),
        "0.6px of accumulated drift crosses the threshold"
    );

    f.state().session_store_write_now();
}

#[test]
fn a_pan_arms_the_long_camera_debounce() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);

    f.state().session_store_write_now();
    pan_output(&output, 40.0, -25.0);
    f.pump(1);
    let remaining = f.state().session_store_debounce_remaining();
    assert!(
        remaining.is_some_and(|left| left > WRITE_DEBOUNCE),
        "a pan alone waits out the camera interval, not the window one"
    );

    f.state().session_store_write_now();
}

#[test]
fn a_window_mutation_arms_the_short_debounce() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let sid = f
        .state()
        .insert_suspended_for_test(1, (0, 0), Size::from((300, 200)), "s1", "S1");
    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);
    f.state().session_store_write_now();

    f.state().dismiss_suspended(sid);
    let remaining = f.state().session_store_debounce_remaining();
    assert!(
        remaining.is_some_and(|left| left <= WRITE_DEBOUNCE),
        "losing a dismiss to a crash is losing the user's own action"
    );

    f.state().session_store_write_now();
}

#[test]
fn a_window_mutation_shortens_a_pending_camera_debounce() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let sid = f
        .state()
        .insert_suspended_for_test(1, (0, 0), Size::from((300, 200)), "s1", "S1");
    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);
    f.state().session_store_write_now();

    pan_output(&output, 40.0, -25.0);
    f.pump(1);
    let after_the_pan = f.state().session_store_debounce_remaining();
    assert!(
        after_the_pan.is_some_and(|left| left > WRITE_DEBOUNCE),
        "precondition: the pan armed the camera interval"
    );

    f.state().dismiss_suspended(sid);
    let remaining = f.state().session_store_debounce_remaining();
    assert!(
        remaining.is_some_and(|left| left <= WRITE_DEBOUNCE),
        "the dismiss re-armed the pending write at the window interval"
    );

    f.state().session_store_write_now();
}

#[test]
fn a_pan_does_not_extend_a_pending_window_debounce() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let sid = f
        .state()
        .insert_suspended_for_test(1, (0, 0), Size::from((300, 200)), "s1", "S1");
    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);
    f.state().session_store_write_now();

    f.state().dismiss_suspended(sid);
    let after_the_dismiss = f.state().session_store_debounce_remaining();
    assert!(
        after_the_dismiss.is_some_and(|left| left <= WRITE_DEBOUNCE),
        "precondition: the dismiss armed the window interval"
    );

    pan_output(&output, 400.0, 300.0);
    f.pump(1);
    let remaining = f.state().session_store_debounce_remaining();
    assert!(
        remaining.is_some_and(|left| left <= WRITE_DEBOUNCE),
        "the pan rides the pending flush rather than deferring it"
    );

    f.state().session_store_write_now();
}

#[test]
fn a_connecting_output_seeds_the_watcher_without_arming() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.state().session_store_write_now();

    f.add_output(1, (1920, 1080));
    f.pump(1);
    assert!(
        !f.state().session_store_dirty(),
        "the output's camera is a first sight, not motion"
    );
}

#[test]
fn no_session_path_never_arms_on_a_pan() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    assert!(f.state().session_store.path.is_none());

    pan_output(&output, 500.0, 500.0);
    f.pump(1);
    assert!(
        !f.state().session_store_dirty(),
        "persistence is off entirely — a pan must not arm a timer that can never write"
    );
}

#[test]
fn a_pan_alone_reaches_the_file() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_camera_off());
    assert!(!f.state().config.session.restore_camera);
    let output = f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.pump(1);

    f.state().session_store_write_now();
    pan_output(&output, 400.0, 300.0);
    f.pump(1);
    assert!(f.state().session_store_dirty(), "the pan armed the write");
    f.state().session_store_write_now();

    let saved = session::read(&path);
    let saved_output = saved
        .outputs
        .get("HEADLESS-1")
        .expect("the panned output is in the envelope");
    assert_eq!(saved_output.camera, [-560.0, -240.0]);
    assert!(saved.entries.is_empty(), "no window was ever touched");
}

#[test]
fn a_second_output_arms_on_its_own_pan_and_re_seeds_after_a_replug() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let second = f.add_output(2, (1920, 1080));
    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);

    f.state().session_store_write_now();
    pan_output(&second, 40.0, -25.0);
    f.pump(1);
    assert!(
        f.state().session_store_dirty(),
        "the envelope carries every output's camera, not just the active one's"
    );

    f.state().session_store_write_now();
    f.remove_output(&second);
    assert!(
        !f.state().session_store_dirty(),
        "a disconnect is not viewport motion, and the focus hand-over that \
         comes with one — which arms the write on its own — has no window to \
         hand focus to here"
    );

    let second = f.add_output(2, (1920, 1080));
    f.pump(1);
    assert!(
        !f.state().session_store_dirty(),
        "the replugged output is a first sight again — its default camera is \
         not diffed against the one it had before the unplug"
    );

    f.state().session_store_write_now();
    pan_output(&second, 40.0, -25.0);
    f.pump(1);
    assert!(
        f.state().session_store_dirty(),
        "and it is watched from there on"
    );

    f.state().session_store_write_now();
}

#[test]
fn focusing_another_window_arms_the_debounce_and_re_focusing_does_not() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (-500, -200));
    let b = f.add_client();
    map_at(&mut f, b, "beta", (200, 200), (100, -200));
    let alpha = window_by_app_id(&mut f, "alpha").unwrap();

    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);

    f.state().session_store_write_now();
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&alpha, serial);
    f.pump(1);
    assert!(
        f.state().session_store_dirty(),
        "the envelope flags which entry held the focus — a focus change is a \
         durable change"
    );

    f.state().session_store_write_now();
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&alpha, serial);
    f.pump(1);
    assert!(
        !f.state().session_store_dirty(),
        "the intent did not change, so there is nothing new to write"
    );
}

#[test]
fn focusing_a_stand_in_arms_the_debounce_and_re_focusing_does_not() {
    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let first = f
        .state()
        .insert_suspended_for_test(1, (0, 0), Size::from((300, 200)), "s1", "S1");
    let second =
        f.state()
            .insert_suspended_for_test(2, (500, 0), Size::from((300, 200)), "s2", "S2");
    f.state().focus_and_raise_suspended(first);

    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);

    f.state().session_store_write_now();
    f.state().focus_and_raise_suspended(second);
    f.pump(1);
    assert!(
        f.state().session_store_dirty(),
        "focus moved to the other stand-in"
    );

    f.state().session_store_write_now();
    f.state().focus_and_raise_suspended(second);
    f.pump(1);
    assert!(
        !f.state().session_store_dirty(),
        "the intent did not change, so there is nothing new to write"
    );

    f.state().dismiss_suspended(first);
    f.state().dismiss_suspended(second);
    f.state().session_store_write_now();
}

#[test]
fn the_history_recovery_after_a_layer_teardown_arms_the_debounce() {
    use smithay::utils::IsAlive;

    let tmp = TempDir::new();
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    map_at(&mut f, id, "survivor", (400, 300), (-500, -200));
    let doomed_surface = map_at(&mut f, id, "doomed", (200, 200), (100, -200));
    let survivor = window_by_app_id(&mut f, "survivor").unwrap();
    let doomed = window_by_app_id(&mut f, "doomed").unwrap();

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&survivor, serial);

    let launcher = f
        .client(id)
        .create_layer(None, zwlr_layer_shell_v1::Layer::Overlay, "launcher");
    let ls = launcher.surface.clone();
    launcher.set_configure_props(super::client::LayerConfigureProps {
        size: Some((400, 300)),
        kb_interactivity: Some(zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive),
        ..Default::default()
    });
    launcher.commit();
    f.roundtrip(id);
    let layer = f.client(id).layer(&ls);
    layer.set_size(400, 300);
    layer.attach_new_buffer();
    layer.ack_last_and_commit();
    f.double_roundtrip(id);

    let serial = SERIAL_COUNTER.next_serial();
    f.state()
        .set_window_focus(Some(FocusTarget(server_surface(&doomed))), serial);
    f.client(id).window(&doomed_surface).destroy();
    f.double_roundtrip(id);
    assert!(
        f.state()
            .window_focus_surface()
            .is_some_and(|t| !t.0.alive()),
        "the intent is left pointing at the window that died under the launcher"
    );

    f.state().session_store.path = Some(tmp.path().join("session.json"));
    f.pump(1);
    f.state().session_store_write_now();

    f.client(id).layer(&ls).layer_surface.destroy();
    f.double_roundtrip(id);
    assert_eq!(
        f.state().focused_window().as_ref(),
        Some(&survivor),
        "the recovery landed on the surviving window"
    );
    assert!(
        f.state().session_store_dirty(),
        "the recovery's rewrite is a focus change like any other"
    );

    f.client(id).layer(&ls).surface.destroy();
    f.double_roundtrip(id);
    f.state().session_store_write_now();
}

#[test]
fn create_and_dismiss_arm_the_debounce() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(false));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["myapp"]);
    f.state().session_store.path = Some(path.clone());

    let id = f.add_client();
    map_at(&mut f, id, "myapp", (400, 300), (300, 300));
    let window = window_by_app_id(&mut f, "myapp").unwrap();
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);
    let surface = f.client(id).state.windows[0].surface.clone();

    f.state().session_store_write_now();

    f.state()
        .execute_action(&asciiwm::config::Action::SuspendWindow);
    f.client(id).window(&surface).destroy();
    f.roundtrip(id);
    f.dispatch();
    assert!(
        f.state().session_store_dirty(),
        "the conversion armed the debounce rather than writing from the \
         destroy handler"
    );

    f.state().session_store_write_now();
    let after_create = session::read(&path);
    assert_eq!(after_create.entries.len(), 1);
    assert_eq!(after_create.entries[0].app_id, "myapp");
    assert_eq!(after_create.entries[0].origin, Origin::Explicit);
    assert!(
        after_create.entries[0].focused,
        "the stand-in inherited the closed window's focus, and the flush kept it"
    );

    let sid = after_create.entries[0].id;
    f.state().dismiss_suspended(crate::state::SuspendedId(sid));
    assert!(f.state().session_store_dirty(), "the dismiss armed it too");

    f.state().session_store_write_now();
    assert!(
        session::read(&path).entries.is_empty(),
        "and that flush drops the dismissed stand-in"
    );
}

#[test]
fn steady_state_flush_writes_live_windows() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);
    f.state().session_store.path = Some(path.clone());

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let b = f.add_client();
    map_at(&mut f, b, "beta", (200, 200), (-300, 100));

    f.state().session_store_write_now();

    let saved = session::read(&path);
    assert_eq!(saved.entries.len(), 2);
    assert_eq!(saved.entries[0].app_id, "alpha");
    assert_eq!(saved.entries[0].position, [700, -650]);
    assert_eq!(saved.entries[0].size, [400, 300]);
    assert_eq!(saved.entries[1].app_id, "beta");
    assert_eq!(saved.entries[1].position, [-200, -200]);
    assert_eq!(saved.entries[1].size, [200, 200]);
    assert!(saved.entries.iter().all(|e| e.origin == Origin::Quit));

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 2);
    assert_eq!(restored[0].0.identity.app_id, "alpha");
    assert_eq!(restored[0].1, Point::from((500, 525)));
    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn closing_a_live_window_drops_it_from_the_steady_state_file() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);
    f.state().session_store.path = Some(path.clone());

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let b = f.add_client();
    let b_surface = map_at(&mut f, b, "beta", (200, 200), (-300, 100));
    f.state().session_store_write_now();
    assert_eq!(session::read(&path).entries.len(), 2);

    f.client(b).window(&b_surface).destroy();
    f.roundtrip(b);
    f.dispatch();
    f.state().session_store_write_now();

    let saved = session::read(&path);
    assert_eq!(saved.entries.len(), 1);
    assert_eq!(saved.entries[0].app_id, "alpha");
    assert_eq!(saved.entries[0].position, [700, -650]);
}

#[test]
fn a_teardown_that_kills_clients_leaves_the_saved_session_intact() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let config = config("[session]\nrestore_windows = true\nrestore_bookmarks = true\n");
    let mut f = Fixture::with_config(config);
    let output = f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta", "gamma"]);
    f.state().session_store.path = Some(path.clone());
    f.state().bookmarks.insert("desk".into(), [12.0, -34.0]);

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let b = f.add_client();
    map_at(&mut f, b, "beta", (200, 200), (-300, 100));
    let c = f.add_client();
    map_at(&mut f, c, "gamma", (300, 300), (900, -400));
    pan_output(&output, 120.0, -80.0);
    f.pump(1);

    f.state().session_store_write_now();
    let before = session::read(&path);
    assert_eq!(before.entries.len(), 3, "precondition: all three are saved");
    let camera = crate::state::output_state(&output).camera;

    f.kill_client(a);
    f.kill_client(b);
    f.pump(10);
    assert_eq!(
        f.state().stage.windows().count(),
        1,
        "precondition: the two disconnects drained the stage down to gamma"
    );

    let after = session::read(&path);
    assert_eq!(
        after.entries, before.entries,
        "the teardown wrote nothing: all three windows are still in the file"
    );
    assert!(
        f.state().session_store_dirty(),
        "it armed the debounce instead — a synchronous rebuild would have \
         cleared this and dropped the two killed windows"
    );
    assert_eq!(
        after.outputs["HEADLESS-1"].camera,
        [camera.x, camera.y],
        "the rest of the envelope is untouched too"
    );
    assert_eq!(after.bookmarks["desk"], [12.0, -34.0]);

    f.state().session_store_write_now();
}

#[test]
fn a_suspend_on_close_conversion_during_teardown_does_not_rewrite_the_file() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let config = config_restore_with_rule(
        true,
        "[[window_rules]]\napp_id = \"beta\"\nsuspend_on_close = true\n",
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta", "gamma"]);
    f.state().session_store.path = Some(path.clone());

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let b = f.add_client();
    map_at(&mut f, b, "beta", (200, 200), (-300, 100));
    let c = f.add_client();
    map_at(&mut f, c, "gamma", (300, 300), (900, -400));
    f.touch_all_windows();

    f.state().session_store_write_now();
    let before = session::read(&path);
    assert_eq!(before.entries.len(), 3, "precondition: all three are saved");

    f.kill_client(a);
    f.pump(10);
    assert_eq!(
        f.state().stage.windows().count(),
        2,
        "precondition: the unruled app really closed instead of converting"
    );

    f.kill_client(b);
    f.pump(10);
    let sid = suspended_in_order(&mut f)
        .first()
        .map(|(s, _)| s.id)
        .expect("precondition: beta converted to a stand-in");

    let after = session::read(&path);
    assert_eq!(
        after.entries, before.entries,
        "the conversion armed the debounce instead of rebuilding the envelope \
         from the drained stage, which would have lost alpha"
    );
    assert!(f.state().session_store_dirty());

    f.state().dismiss_suspended(sid);
    f.state().session_store_write_now();
}

#[test]
fn a_debounce_armed_before_a_kill_flushes_without_the_killed_window() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);
    f.state().session_store.path = Some(path.clone());

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let b = f.add_client();
    map_at(&mut f, b, "beta", (200, 200), (-300, 100));
    f.state().session_store_write_now();

    let beta = window_by_app_id(&mut f, "beta").unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&beta, serial);
    f.state()
        .execute_action(&asciiwm::config::Action::NudgeWindow(
            asciiwm::config::Direction::Right,
        ));
    assert!(
        f.state().session_store_dirty(),
        "precondition: the nudge armed the debounce"
    );

    f.kill_client(b);
    f.pump(10);
    f.state().session_store_write_now();

    let saved = session::read(&path);
    assert_eq!(
        saved.entries.len(),
        1,
        "the pending write records the stage it flushes from, not the one that \
         armed it"
    );
    assert_eq!(saved.entries[0].app_id, "alpha");
    assert_eq!(saved.entries[0].position, [700, -650]);
}

#[test]
fn a_view_moved_just_before_quit_comes_back_at_the_next_start() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    {
        let mut f = camera_restoring(&path);
        let out = f.add_output(1, (1920, 1080));
        f.pump(1);
        f.state().session_store_write_now();
        park(&out, VIEW_B);
        f.pump(1);
        assert!(
            f.state().session_store_dirty(),
            "precondition: the move left a write pending"
        );

        f.state().execute_action(&asciiwm::config::Action::Quit);
    }
    assert_eq!(saved_view(&path, "HEADLESS-1"), Some(VIEW_B));

    let mut f = camera_restoring(&path);
    let back = f.hotplug_output(1, (1920, 1080));
    assert_eq!(view_of(&back), VIEW_B);
}

#[test]
fn quit_after_recorded_windows_died_keeps_the_file() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta", "gamma"]);
    f.state().session_store.path = Some(path.clone());

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let b = f.add_client();
    map_at(&mut f, b, "beta", (200, 200), (-300, 100));
    let c = f.add_client();
    map_at(&mut f, c, "gamma", (300, 300), (900, -400));
    f.state().session_store_write_now();
    let before = session::read(&path);
    assert_eq!(before.entries.len(), 3, "precondition: all three are saved");

    f.kill_client(a);
    f.kill_client(b);
    f.pump(10);
    assert!(
        f.state().session_store_dirty(),
        "precondition: the teardown left a write pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert_eq!(
        session::read(&path).entries,
        before.entries,
        "the two killed windows are still in the file"
    );
}

#[test]
fn a_window_moved_just_before_quit_is_restored_where_it_was_left() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha"]);
    f.state().session_store.path = Some(path.clone());

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    f.state().session_store_write_now();
    let before = session::read(&path).entries[0].position;
    let alpha = window_by_app_id(&mut f, "alpha").unwrap();
    let x_before = f.state().stage.position_of_i32(&alpha).unwrap().x;

    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&alpha, serial);
    f.state()
        .execute_action(&asciiwm::config::Action::NudgeWindow(
            asciiwm::config::Direction::Right,
        ));
    let moved = f.state().stage.position_of_i32(&alpha).unwrap().x - x_before;
    assert!(
        moved > 0 && f.state().session_store_dirty(),
        "precondition: the nudge moved the window and left a write pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    let saved = session::read(&path).entries;
    assert_eq!(saved[0].position, [before[0] + i64::from(moved), before[1]]);
}

#[test]
fn a_pan_in_the_same_iteration_as_quit_is_saved() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = camera_restoring(&path);
    let out = f.add_output(1, (1920, 1080));
    f.pump(1);
    f.state().session_store_write_now();

    park(&out, VIEW_B);
    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert_eq!(saved_view(&path, "HEADLESS-1"), Some(VIEW_B));
}

#[test]
fn quit_after_a_suspend_on_close_conversion_keeps_the_file() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let config = config_restore_with_rule(
        true,
        "[[window_rules]]\napp_id = \"beta\"\nsuspend_on_close = true\n",
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);
    f.state().session_store.path = Some(path.clone());

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let b = f.add_client();
    map_at(&mut f, b, "beta", (200, 200), (-300, 100));
    f.touch_all_windows();
    f.state().session_store_write_now();
    let before = session::read(&path);
    assert_eq!(before.entries.len(), 2, "precondition: both are saved");

    f.kill_client(b);
    f.pump(10);
    assert_eq!(
        suspended_in_order(&mut f).len(),
        1,
        "precondition: beta converted to a stand-in"
    );
    assert!(
        f.state().session_store_dirty(),
        "precondition: the conversion left a write pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert_eq!(session::read(&path).entries, before.entries);

    let sid = suspended_in_order(&mut f)[0].0.id;
    f.state().dismiss_suspended(sid);
}

#[test]
fn a_relaunched_window_killed_before_the_first_write_keeps_its_record() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    {
        let mut f = Fixture::with_config(config_restore(true));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &["alpha"]);
        f.state().session_store.path = Some(path.clone());
        let a = f.add_client();
        map_at(&mut f, a, "alpha", (400, 300), (500, 500));
        f.state().session_store_write_now();
    }
    let before = session::read(&path);
    assert_eq!(before.entries.len(), 1, "precondition: alpha is saved");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha"]);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    let sid = suspended_in_order(&mut f)[0].0.id;
    assert!(f.state().relaunch_suspended(sid));
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    let a = f.add_client();
    let surface = begin_window(&mut f, a, "alpha");
    present_token(&mut f, a, &surface, token);
    finish_window(&mut f, a, &surface, (400, 300));
    assert!(
        window_by_app_id(&mut f, "alpha").is_some() && suspended_in_order(&mut f).is_empty(),
        "precondition: the relaunched window adopted the stand-in's slot"
    );
    f.touch_all_windows();

    f.kill_client(a);
    f.pump(10);
    assert!(
        f.state().session_store_dirty(),
        "precondition: the close left a write pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert_eq!(session::read(&path).entries, before.entries);
}

#[test]
fn a_restored_stand_in_replaced_by_another_before_the_first_write_keeps_its_record() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    {
        let mut f = Fixture::with_config(config_restore(true));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &["alpha"]);
        f.state().session_store.path = Some(path.clone());
        let a = f.add_client();
        map_at(&mut f, a, "alpha", (400, 300), (500, 500));
        f.state().session_store_write_now();
    }
    let before = session::read(&path);

    let config = config("[session]\nrestore_windows = \"relaunch\"\nsuspend_on_close = true\n");
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha"]);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    let restored = suspended_in_order(&mut f)[0].0.id;
    assert!(f.state().relaunch_suspended(restored));
    let token = f.state().pending_relaunch_token_for_test(restored).unwrap();

    let a = f.add_client();
    let surface = begin_window(&mut f, a, "alpha");
    present_token(&mut f, a, &surface, token);
    finish_window(&mut f, a, &surface, (400, 300));
    f.touch_all_windows();
    f.kill_client(a);
    f.pump(10);
    let standins = suspended_in_order(&mut f);
    assert!(
        standins.len() == 1 && standins[0].0.id != restored && f.state().session_store_dirty(),
        "precondition: a new stand-in took the slot, a write pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert_eq!(
        session::read(&path).entries,
        before.entries,
        "the file keeps the relaunching record"
    );

    f.state().dismiss_suspended(standins[0].0.id);
}

#[test]
fn quit_with_nothing_pending_writes_nothing() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha"]);
    f.state().session_store.path = Some(path.clone());
    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    f.state().session_store_write_now();
    std::fs::remove_file(&path).unwrap();
    assert!(
        !f.state().session_store_dirty(),
        "precondition: nothing is pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert!(!path.exists());
}

#[test]
fn quit_from_fullscreen_saves_the_windowed_rect() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha"]);
    f.state().session_store.path = Some(path.clone());
    let a = f.add_client();
    let surface = map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let alpha = window_by_app_id(&mut f, "alpha").unwrap();
    f.state().session_store_write_now();
    let before = session::read(&path).entries[0].clone();

    f.client(a).window(&surface).set_fullscreen(None);
    f.double_roundtrip(a);
    adopt_last_configure(&mut f, a, &surface);
    assert!(
        f.state().is_window_fullscreen(&alpha),
        "precondition: the window is fullscreen"
    );
    f.state().session_store_mark_dirty();
    std::fs::remove_file(&path).unwrap();

    f.state().execute_action(&asciiwm::config::Action::Quit);

    let saved = session::read(&path).entries;
    let saved = saved.first().expect("Quit wrote the session");
    assert_eq!((saved.position, saved.size), (before.position, before.size));
}

#[test]
fn quit_right_after_leaving_fullscreen_keeps_the_file() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    let out = f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha"]);
    f.state().session_store.path = Some(path.clone());
    let a = f.add_client();
    let surface = map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let alpha = window_by_app_id(&mut f, "alpha").unwrap();
    f.state().session_store_write_now();
    let before = session::read(&path);

    f.client(a).window(&surface).set_fullscreen(None);
    f.double_roundtrip(a);
    adopt_last_configure(&mut f, a, &surface);
    f.client(a).window(&surface).unset_fullscreen();
    f.double_roundtrip(a);
    park(&out, VIEW_B);
    f.pump(1);
    assert!(
        !f.state().is_window_fullscreen(&alpha)
            && alpha.geometry().size == Size::from((1920, 1080))
            && f.state().session_store_dirty(),
        "precondition: out of fullscreen, still at the screen size, a pan pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert_eq!(
        session::read(&path).entries,
        before.entries,
        "the window is still saved at its windowed rect"
    );
}

#[test]
fn a_size_settled_after_leaving_fullscreen_is_saved_by_quit() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha"]);
    f.state().session_store.path = Some(path.clone());
    let a = f.add_client();
    let surface = map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    f.client(a).window(&surface).set_fullscreen(None);
    f.double_roundtrip(a);
    adopt_last_configure(&mut f, a, &surface);
    f.state().session_store_write_now();
    assert_eq!(
        session::read(&path).entries[0].size,
        [400, 300],
        "precondition: saved at the windowed size"
    );

    f.client(a).window(&surface).unset_fullscreen();
    ack_with_size(&mut f, a, &surface, (500, 350));

    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert_eq!(session::read(&path).entries[0].size, [500, 350]);
}

#[test]
fn an_adopted_window_that_never_settled_does_not_stop_the_save() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    {
        let mut f = Fixture::with_config(config_restore(true));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &["alpha"]);
        f.state().session_store.path = Some(path.clone());
        let a = f.add_client();
        map_at(&mut f, a, "alpha", (400, 300), (500, 500));
        f.state().session_store_write_now();
    }

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha"]);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    let sid = suspended_in_order(&mut f)[0].0.id;
    assert!(f.state().relaunch_suspended(sid));
    let token = f.state().pending_relaunch_token_for_test(sid).unwrap();

    let a = f.add_client();
    let surface = begin_window(&mut f, a, "alpha");
    present_token(&mut f, a, &surface, token);
    finish_window(&mut f, a, &surface, (700, 500));
    ack_with_size(&mut f, a, &surface, (800, 600));
    assert!(
        suspended_in_order(&mut f).is_empty()
            && !f.state().pending_adopt_settle.is_empty()
            && f.state().session_store_dirty(),
        "precondition: adopted, its settle still owed, a write pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    let saved = session::read(&path).entries;
    assert_eq!(
        saved
            .iter()
            .map(|e| (e.app_id.as_str(), e.size))
            .collect::<Vec<_>>(),
        [("alpha", [800, 600])],
        "Quit saved the window at the size it draws"
    );
    f.touch_all_windows();
}

#[test]
fn closes_that_leave_stand_ins_behind_keep_the_file() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let config = config("[session]\nrestore_windows = false\nsuspend_on_close = true\n");
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);
    f.state().session_store.path = Some(path.clone());
    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    let b = f.add_client();
    map_at(&mut f, b, "beta", (200, 200), (-300, 100));
    f.touch_all_windows();
    f.state().session_store_write_now();
    let before = session::read(&path);
    assert!(before.entries.is_empty(), "precondition: nothing is saved");

    f.kill_client(a);
    f.kill_client(b);
    f.pump(10);
    assert!(
        suspended_in_order(&mut f).len() == 2 && f.state().session_store_dirty(),
        "precondition: both converted to stand-ins, a write pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert_eq!(
        session::read(&path).entries,
        before.entries,
        "no stand-in is saved for the apps the logout closed"
    );

    for (s, _) in suspended_in_order(&mut f) {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn a_never_saved_window_closing_before_quit_does_not_stop_the_save() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);
    f.state().session_store.path = Some(path.clone());
    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (500, 500));
    f.state().session_store_write_now();
    let before = session::read(&path).entries[0].position;

    let b = f.add_client();
    map_at(&mut f, b, "beta", (200, 200), (-300, 100));
    let alpha = window_by_app_id(&mut f, "alpha").unwrap();
    let x_before = f.state().stage.position_of_i32(&alpha).unwrap().x;
    f.state()
        .raise_and_focus(&alpha, SERIAL_COUNTER.next_serial());
    f.state()
        .execute_action(&asciiwm::config::Action::NudgeWindow(
            asciiwm::config::Direction::Right,
        ));
    let moved = f.state().stage.position_of_i32(&alpha).unwrap().x - x_before;
    f.kill_client(b);
    f.pump(10);
    assert!(
        moved > 0 && f.state().stage.windows().count() == 1,
        "precondition: alpha moved and beta left the stage"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    let saved = session::read(&path).entries;
    assert_eq!(
        saved
            .iter()
            .map(|e| (e.app_id.as_str(), e.position))
            .collect::<Vec<_>>(),
        [("alpha", [before[0] + i64::from(moved), before[1]])]
    );
}

#[test]
fn quit_from_fullscreen_opens_the_next_start_on_the_view_from_before_it() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    {
        let mut f = camera_restoring(&path);
        let out = f.add_output(1, (1920, 1080));
        let a = f.add_client();
        let surface = map_window(&mut f, a, "alpha", (400, 300));
        f.state().session_store_write_now();
        park(&out, VIEW_B);
        f.pump(1);
        f.client(a).window(&surface).set_fullscreen(None);
        f.double_roundtrip(a);
        adopt_last_configure(&mut f, a, &surface);
        assert!(
            view_of(&out) != VIEW_B,
            "precondition: the fullscreen parked the view"
        );

        f.state().session_store_write_now();
        assert_eq!(
            saved_view(&path, "HEADLESS-1"),
            Some(VIEW_B),
            "the debounced write"
        );

        std::fs::remove_file(&path).unwrap();
        let reply = crate::ipc::dispatch(
            crate::ipc::protocol::Request::Bookmark {
                name: Some("desk".into()),
                to: Some((12.0, -34.0)),
                delete: false,
            },
            f.state(),
        );
        assert!(
            reply.is_ok() && f.state().session_store_dirty(),
            "precondition: a bookmark set from a script left a write pending"
        );
        f.state().execute_action(&asciiwm::config::Action::Quit);
        assert_eq!(saved_view(&path, "HEADLESS-1"), Some(VIEW_B), "Quit");
    }

    let mut f = camera_restoring(&path);
    let back = f.hotplug_output(1, (1920, 1080));
    assert_eq!(view_of(&back), VIEW_B);
}

#[test]
fn a_pan_beside_a_fullscreen_output_is_saved_with_both_views() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = camera_restoring(&path);
    let out1 = f.add_output(1, (1920, 1080));
    let out2 = f.add_output(2, (1920, 1080));
    let a = f.add_client();
    let surface = map_window(&mut f, a, "alpha", (400, 300));
    park(&out1, VIEW_B);
    f.pump(1);
    f.state().session_store_write_now();
    let target = f.client(a).output("HEADLESS-1");
    f.client(a).window(&surface).set_fullscreen(Some(&target));
    f.double_roundtrip(a);
    adopt_last_configure(&mut f, a, &surface);

    park(&out2, VIEW_A);
    f.pump(1);
    assert!(
        view_of(&out1) != VIEW_B && f.state().session_store_dirty(),
        "precondition: HEADLESS-1 is parked by the fullscreen, the pan is pending"
    );

    f.state().execute_action(&asciiwm::config::Action::Quit);

    assert_eq!(
        (
            saved_view(&path, "HEADLESS-1"),
            saved_view(&path, "HEADLESS-2")
        ),
        (Some(VIEW_B), Some(VIEW_A))
    );
}

#[test]
fn entering_fullscreen_does_not_arm_the_debounce() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");
    let mut f = camera_restoring(&path);
    let out = f.add_output(1, (1920, 1080));
    let a = f.add_client();
    let surface = map_window(&mut f, a, "alpha", (400, 300));
    park(&out, VIEW_B);
    f.pump(1);
    f.state().session_store_write_now();

    f.client(a).window(&surface).set_fullscreen(None);
    f.double_roundtrip(a);
    adopt_last_configure(&mut f, a, &surface);
    assert!(
        view_of(&out) != VIEW_B,
        "precondition: the fullscreen parked the view"
    );

    assert!(
        !f.state().session_store_dirty(),
        "entering fullscreen left a write pending"
    );
}

#[test]
fn a_pin_is_saved_in_the_same_place_while_another_window_is_fullscreen() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    let out = f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);
    f.state().session_store.path = Some(path.clone());
    park(&out, VIEW_B);
    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (3000, 1000));
    let b = f.add_client();
    let beta_surface = map_at(&mut f, b, "beta", (200, 200), (4000, 1500));
    let alpha = window_by_app_id(&mut f, "alpha").unwrap();
    f.state()
        .raise_and_focus(&alpha, SERIAL_COUNTER.next_serial());
    f.state()
        .execute_action(&asciiwm::config::Action::TogglePinToScreen);
    f.state().session_store_write_now();
    let pinned_at = |path: &std::path::Path| {
        session::read(path)
            .entries
            .iter()
            .find(|e| e.app_id == "alpha")
            .map(|e| e.position)
    };
    let before = pinned_at(&path);

    f.client(b).window(&beta_surface).set_fullscreen(None);
    f.double_roundtrip(b);
    adopt_last_configure(&mut f, b, &beta_surface);
    assert!(
        f.state().is_pinned(&alpha) && view_of(&out) != VIEW_B,
        "precondition: alpha is pinned and beta's fullscreen parked the view"
    );
    f.state().session_store_write_now();

    assert_eq!(pinned_at(&path), before);
}

#[test]
fn ipc_resize_of_a_live_window_persists_at_steady_state() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha"]);
    f.state().session_store.path = Some(path.clone());

    let id = f.add_client();
    let surface = map_at(&mut f, id, "alpha", (400, 300), (500, 500));
    f.state().session_store_write_now();
    assert_eq!(session::read(&path).entries[0].size, [400, 300]);

    assert_eq!(
        crate::ipc::dispatch(
            crate::ipc::protocol::Request::Resize {
                window: None,
                to: Some((600, 500)),
            },
            f.state(),
        ),
        Ok(crate::ipc::protocol::Response::Size {
            width: 600,
            height: 500,
        })
    );
    f.roundtrip(id);
    super::adopt_last_configure(&mut f, id, &surface);
    f.dispatch();

    f.state().session_store_write_now();
    let saved = session::read(&path);
    assert_eq!(saved.entries.len(), 1);
    assert_eq!(saved.entries[0].size, [600, 500]);
}

#[test]
fn csd_flag_round_trips_through_session() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    {
        let mut f = Fixture::with_config(config("[decorations]\ndefault_mode = \"client\"\n"));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &["myapp"]);
        f.state().session_store.path = Some(path.clone());
        let id = f.add_client();
        map_at(&mut f, id, "myapp", (400, 300), (300, 300));
        let window = window_by_app_id(&mut f, "myapp").unwrap();
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        f.state().raise_and_focus(&window, serial);
        let surface = f.client(id).state.windows[0].surface.clone();
        f.state()
            .execute_action(&asciiwm::config::Action::SuspendWindow);
        f.client(id).window(&surface).destroy();
        f.roundtrip(id);
        f.dispatch();
        f.state().session_store_write_now();

        let sid = suspended_in_order(&mut f)[0].0.id;
        f.state().session_store.path = None;
        f.state().dismiss_suspended(sid);
    }

    let saved = session::read(&path);
    assert_eq!(saved.entries.len(), 1);
    assert!(
        saved.entries[0].csd,
        "the file records the CSD-origin stand-in"
    );

    let mut f = Fixture::with_config(config(
        "[session]\nrestore_windows = true\n[decorations]\ndefault_mode = \"minimal\"\n",
    ));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();
    let restored = suspended_in_order(&mut f);
    assert_eq!(restored.len(), 1);
    assert!(restored[0].0.csd, "the restored stand-in stays CSD-origin");

    f.state().dismiss_suspended(restored[0].0.id);
}

#[test]
fn no_path_disables_persistence() {
    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = None;
    f.state().session_store_write_now();
    f.state().session_store_mark_dirty();
    assert!(
        !f.state().session_store_dirty(),
        "an arm with nowhere to write must not queue one"
    );
}

#[test]
fn restore_windows_false_rule_excludes_matching_app_from_the_durable_save() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let config = config_restore_with_rule(
        true,
        "[[window_rules]]\napp_id = \"excluded\"\nrestore_windows = false\n",
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["excluded", "included"]);
    f.state().session_store.path = Some(path.clone());

    let a = f.add_client();
    map_at(&mut f, a, "excluded", (400, 300), (300, 300));
    let b = f.add_client();
    map_at(&mut f, b, "included", (400, 300), (800, 300));

    f.state().session_store_write_now();

    let saved = session::read(&path);
    assert!(
        saved.entries.iter().all(|e| e.app_id != "excluded"),
        "the ruled-out app's live window is not saved despite the global flag being on"
    );
    assert!(
        saved.entries.iter().any(|e| e.app_id == "included"),
        "the unruled app's live window still saves"
    );
}

#[test]
fn restore_windows_false_rule_quit_record_carries_forward_inert() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![
            entry(1, "alpha", Origin::Quit),
            entry(2, "excluded", Origin::Quit),
            entry(3, "beta", Origin::Quit),
        ],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let config = config_restore_with_rule(
        true,
        "[[window_rules]]\napp_id = \"excluded\"\nrestore_windows = false\n",
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(
        restored.len(),
        2,
        "the ruled-out quit record never materializes"
    );
    assert_eq!(
        restored
            .iter()
            .map(|(s, _)| s.identity.app_id.clone())
            .collect::<Vec<_>>(),
        vec!["alpha", "beta"],
        "the surviving records keep their original relative order"
    );

    f.state().session_store_write_now();
    let after = session::read(&path);
    assert!(
        after.entries.iter().any(|e| e.app_id == "excluded"),
        "the ruled-out quit record is carried forward, not destroyed"
    );

    for (s, _) in restored {
        f.state().dismiss_suspended(s.id);
    }
}

#[test]
fn restore_windows_false_rule_removed_rematerializes_carried_quit() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(1, "excluded", Origin::Quit)],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    {
        let config = config_restore_with_rule(
            true,
            "[[window_rules]]\napp_id = \"excluded\"\nrestore_windows = false\n",
        );
        let mut f = Fixture::with_config(config);
        f.add_output(1, (1920, 1080));
        f.state().session_store.path = Some(path.clone());
        f.state().load_session();
        assert_eq!(
            suspended_in_order(&mut f).len(),
            0,
            "excluded while the rule is present"
        );
        f.state().session_store_write_now();
    }

    let mut f = Fixture::with_config(config_restore(true));
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(
        restored.len(),
        1,
        "dropping the rule restores the previously-excluded record"
    );
    assert_eq!(restored[0].0.identity.app_id, "excluded");

    f.state().dismiss_suspended(restored[0].0.id);
}

#[test]
fn restore_windows_false_rule_with_title_excludes_records_by_app_id() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(1, "excluded", Origin::Quit)],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let config = config_restore_with_rule(
        true,
        "[[window_rules]]\napp_id = \"excluded\"\ntitle = \"Some Window\"\nrestore_windows = false\n",
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["excluded"]);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    assert_eq!(
        suspended_in_order(&mut f).len(),
        0,
        "a record the rule can't tell apart by title is excluded on its app_id"
    );

    let id = f.add_client();
    map_titled_at(
        &mut f,
        id,
        "excluded",
        "Some Window",
        (400, 300),
        (300, 300),
    );

    f.state().session_store_write_now();
    let after = session::read(&path);
    assert_eq!(
        after
            .entries
            .iter()
            .filter(|e| e.app_id == "excluded")
            .count(),
        1,
        "the live window stays out of the save, leaving just the carried record"
    );
    assert_eq!(
        after.entries[0].position,
        [100, 200],
        "that one record is the untouched carry, not a fresh save of the live window"
    );
}

#[test]
fn a_title_only_restore_windows_rule_does_not_govern_what_comes_back() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(1, "someapp", Origin::Quit)],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let config = config_restore_with_rule(
        true,
        "[[window_rules]]\ntitle = \"Some Window\"\nrestore_windows = false\n",
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(
        restored.len(),
        1,
        "an unkeyable rule leaves the record to the section key"
    );

    f.state().dismiss_suspended(restored[0].0.id);
}

#[test]
fn restore_windows_false_rule_still_saves_an_explicit_stand_in() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let config = config_restore_with_rule(
        true,
        "[[window_rules]]\napp_id = \"excluded\"\nrestore_windows = false\n",
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["excluded"]);
    f.state().session_store.path = Some(path.clone());

    let id = f.add_client();
    let surface = map_at(&mut f, id, "excluded", (400, 300), (300, 300));
    let window = window_by_app_id(&mut f, "excluded").unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);
    f.state()
        .execute_action(&asciiwm::config::Action::SuspendWindow);
    f.client(id).window(&surface).destroy();
    f.roundtrip(id);
    f.dispatch();

    f.state().session_store_write_now();

    let saved = session::read(&path);
    assert_eq!(saved.entries.len(), 1);
    assert_eq!(saved.entries[0].app_id, "excluded");
    assert_eq!(
        saved.entries[0].origin,
        Origin::Explicit,
        "the deliberate stand-in is saved despite the rule"
    );

    let sid = suspended_in_order(&mut f)[0].0.id;
    f.state().dismiss_suspended(sid);
}

#[test]
fn a_hot_reloaded_restore_windows_rule_decides_the_next_save() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let rule_for =
        |app: &str| format!("[[window_rules]]\napp_id = \"{app}\"\nrestore_windows = false\n");

    let mut f = Fixture::with_config(config_restore_with_rule(true, &rule_for("alpha")));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["alpha", "beta"]);
    f.state().session_store.path = Some(path.clone());

    let a = f.add_client();
    map_at(&mut f, a, "alpha", (400, 300), (300, 300));
    let b = f.add_client();
    map_at(&mut f, b, "beta", (400, 300), (800, 300));

    f.state()
        .reload_config_from_contents(&restore_toml(true, &rule_for("beta")));

    f.state().session_store_write_now();

    let saved = session::read(&path);
    assert!(
        saved.entries.iter().any(|e| e.app_id == "alpha"),
        "the app the reload stopped excluding is saved"
    );
    assert!(
        saved.entries.iter().all(|e| e.app_id != "beta"),
        "the app the reload started excluding is not"
    );

    f.state().pending_mode_changes.clear();
}

#[test]
fn restore_windows_false_rule_still_materializes_explicit_entry() {
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(1, "excluded", Origin::Explicit)],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let config = config_restore_with_rule(
        true,
        "[[window_rules]]\napp_id = \"excluded\"\nrestore_windows = false\n",
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    let restored = suspended_in_order(&mut f);
    assert_eq!(
        restored.len(),
        1,
        "an explicit entry materializes regardless of the restore_windows rule"
    );
    assert_eq!(restored[0].0.identity.app_id, "excluded");

    f.state().dismiss_suspended(restored[0].0.id);
}

#[test]
fn restore_windows_true_rule_saves_and_materializes_with_global_off() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(1, "untouched", Origin::Quit)],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let rules_toml = "[[window_rules]]\napp_id = \"included\"\nrestore_windows = true\n";
    let mut f = Fixture::with_config(config_restore_with_rule(false, rules_toml));
    f.add_output(1, (1920, 1080));
    inject_cache(&mut f, &cache, &["included", "excluded", "untouched"]);
    f.state().session_store.path = Some(path.clone());
    f.state().load_session();

    assert_eq!(
        suspended_in_order(&mut f).len(),
        0,
        "nothing materializes at load"
    );

    let a = f.add_client();
    map_at(&mut f, a, "included", (400, 300), (300, 300));
    let b = f.add_client();
    map_at(&mut f, b, "excluded", (400, 300), (800, 300));

    f.state().session_store_write_now();

    let after = session::read(&path);
    assert!(
        after
            .entries
            .iter()
            .any(|e| e.app_id == "included" && e.origin == Origin::Quit),
        "the ruled-in app's live window is saved despite the global flag being off"
    );
    assert!(
        after.entries.iter().all(|e| e.app_id != "excluded"),
        "the unruled app's live window is not saved while the global flag is off"
    );
    assert!(
        after
            .entries
            .iter()
            .any(|e| e.app_id == "untouched" && e.origin == Origin::Quit),
        "the unrelated carried quit record is preserved"
    );

    let mut f2 = Fixture::with_config(config_restore_with_rule(false, rules_toml));
    f2.add_output(1, (1920, 1080));
    f2.state().session_store.path = Some(path.clone());
    f2.state().load_session();
    let restored = suspended_in_order(&mut f2);
    assert!(
        restored
            .iter()
            .any(|(s, _)| s.identity.app_id == "included"),
        "the ruled-in app materializes on the next load despite the global flag being off"
    );

    for (s, _) in restored {
        f2.state().dismiss_suspended(s.id);
    }
}

#[test]
fn restore_windows_false_rule_carried_record_does_not_grow_across_cycles() {
    let cache = TempDir::new();
    let tmp = TempDir::new();
    let path = tmp.path().join("session.json");

    let envelope = SessionEnvelope {
        version: session::VERSION,
        bookmarks: BTreeMap::new(),
        saved_at: 0,
        entries: vec![entry(1, "excluded", Origin::Quit)],
        outputs: BTreeMap::new(),
    };
    session::write(&path, &envelope, false).unwrap();

    let rules_toml = "[[window_rules]]\napp_id = \"excluded\"\nrestore_windows = false\n";

    for cycle in 0..3 {
        let included_app = format!("included-{cycle}");
        let mut f = Fixture::with_config(config_restore_with_rule(true, rules_toml));
        f.add_output(1, (1920, 1080));
        inject_cache(&mut f, &cache, &["excluded", included_app.as_str()]);
        f.state().session_store.path = Some(path.clone());
        f.state().load_session();
        let leftover = suspended_in_order(&mut f);

        let a = f.add_client();
        map_at(&mut f, a, "excluded", (400, 300), (300, 300));
        let b = f.add_client();
        map_at(&mut f, b, &included_app, (400, 300), (800, 300));

        f.state().session_store_write_now();

        let after = session::read(&path);
        let excluded_count = after
            .entries
            .iter()
            .filter(|e| e.app_id == "excluded")
            .count();
        assert_eq!(
            excluded_count, 1,
            "cycle {cycle}: the ruled-out app's carried record count stays fixed, not growing"
        );
        assert!(
            after
                .entries
                .iter()
                .any(|e| e.app_id == included_app && e.origin == Origin::Quit),
            "cycle {cycle}: the unruled app's live window is saved"
        );

        for (s, _) in leftover {
            f.state().dismiss_suspended(s.id);
        }
    }
}
