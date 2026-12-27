use std::fs::{self, File};
use std::io::Write as _;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::time::{Duration, Instant};

use wayland_protocols_misc::server_decoration::client::org_kde_kwin_server_decoration_manager::Mode as KdeMode;

use super::real::TempDir;
use super::{Fixture, config, map_window};
use crate::state::{ErrorSource, ModeIntent};

#[test]
fn bad_toml_keeps_old_config_and_raises_error() {
    let mut f = Fixture::with_config(config("[navigation]\ndrift = 0.25\n"));
    assert_eq!(f.state().config.drift, 0.25);

    f.state().reload_config_from_contents("this is [not toml");

    assert_eq!(f.state().config.drift, 0.25);
    assert!(f.state().errors.contains_key(&ErrorSource::Config));
}

#[test]
fn unknown_field_is_a_hard_error() {
    let mut f = Fixture::with_config(config("[navigation]\ndrift = 0.25\n"));

    f.state()
        .reload_config_from_contents("[navigation]\nanimation_speeed = 0.5\n");

    assert_eq!(f.state().config.drift, 0.25);
    assert!(f.state().errors.contains_key(&ErrorSource::Config));
}

#[test]
fn good_reload_applies_and_clears_error() {
    let mut f = Fixture::with_config(config("[navigation]\ndrift = 0.25\n"));

    f.state().reload_config_from_contents("not [valid toml");
    assert!(f.state().errors.contains_key(&ErrorSource::Config));

    f.state()
        .reload_config_from_contents("[navigation]\ndrift = 0.75\n");
    assert_eq!(f.state().config.drift, 0.75);
    assert!(!f.state().errors.contains_key(&ErrorSource::Config));
}

#[test]
fn soft_warnings_surface_without_rejecting() {
    let mut f = Fixture::with_config(config(""));

    f.state()
        .reload_config_from_contents("[navigation]\ndrift = 5.0\n");

    assert_eq!(f.state().config.drift, 1.0);
    assert!(f.state().errors.contains_key(&ErrorSource::Config));
}

#[test]
fn a_nul_in_the_layout_at_startup_falls_back_to_us() {
    let mut f = Fixture::with_config(config("[input.keyboard]\nlayout = \"de\\u0000\"\n"));

    assert!(f.state().errors.contains_key(&ErrorSource::Keyboard));
    assert_eq!(f.state().config.keyboard_layout.layout, "us");
}

#[test]
fn a_nul_in_the_layout_on_reload_keeps_the_previous_layout() {
    let mut f = Fixture::with_config(config("[input.keyboard]\nlayout = \"de\"\n"));

    f.state()
        .reload_config_from_contents("[input.keyboard]\nlayout = \"fr\\u0000\"\n");

    assert!(f.state().errors.contains_key(&ErrorSource::Keyboard));
    assert_eq!(f.state().config.keyboard_layout.layout, "de");
}

#[test]
fn reload_invalidates_suspended_label_cache() {
    use smithay::utils::Size;
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));
    let sid = f
        .state()
        .insert_suspended_for_test(1, (100, 100), Size::from((300, 200)), "s", "S");
    {
        let s = f.state().find_suspended(sid).unwrap();
        s.chrome.borrow_mut().label_key = Some((300, 200, 1, false, true));
    }

    f.state()
        .reload_config_from_contents("[decorations]\nfont_size = 16\n");
    {
        let s = f.state().find_suspended(sid).unwrap();
        let chrome = s.chrome.borrow();
        assert!(
            chrome.label_key.is_none(),
            "reload reset the suspended label cache"
        );
    }

    f.state().pending_mode_changes.clear();
    f.state().dismiss_suspended(sid);
}

#[test]
fn reload_to_preferred_mode_queues_intent() {
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));

    f.state().reload_config_from_contents(
        r#"
[[outputs]]
name = "HEADLESS-1"
mode = "preferred"
"#,
    );

    assert_eq!(
        f.state().pending_mode_changes.get("HEADLESS-1"),
        Some(&ModeIntent::Preferred)
    );

    f.state().pending_mode_changes.clear();
}

#[test]
fn reload_to_max_mode_via_wildcard_queues_intent() {
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));

    f.state().reload_config_from_contents(
        r#"
[[outputs]]
name = "*"
mode = "max"
"#,
    );

    assert_eq!(
        f.state().pending_mode_changes.get("HEADLESS-1"),
        Some(&ModeIntent::Max)
    );

    f.state().pending_mode_changes.clear();
}

#[test]
fn reload_to_matching_explicit_mode_queues_nothing() {
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));

    f.state().reload_config_from_contents(
        r#"
[[outputs]]
name = "HEADLESS-1"
mode = "1920x1080"
"#,
    );

    assert!(f.state().pending_mode_changes.is_empty());
}

const OUTPUT_RULE_ALL_FIELDS: &str = r#"
[[outputs]]
name = "HEADLESS-1"
transform = "180"
scale = 2.0
mode = "1280x720"
position = [500, 300]
"#;

#[test]
fn reload_applies_mode_scale_and_transform_when_the_config_owns_them() {
    use smithay::utils::{Point, Transform};
    let mut f = Fixture::with_config(config(""));
    let output = f.add_output(1, (1920, 1080));

    f.state()
        .reload_config_from_contents(OUTPUT_RULE_ALL_FIELDS);

    assert_eq!(output.current_transform(), Transform::_180);
    assert_eq!(output.current_scale().fractional_scale(), 2.0);
    assert_eq!(
        f.state().pending_mode_changes.get("HEADLESS-1"),
        Some(&ModeIntent::Custom {
            w: 1280,
            h: 720,
            refresh_mhz: 60_000,
        })
    );
    assert_eq!(
        crate::state::output_state(&output).layout_position,
        Point::from((500, 300))
    );

    f.state().pending_mode_changes.clear();
}

#[test]
fn reload_rejects_an_infinite_output_scale_and_the_pointer_still_moves() {
    use super::input_backend::{FakeDevice, pointer_relative_motion};
    use smithay::utils::Point;
    let mut f = Fixture::with_config(config(""));
    let output = f.add_output(1, (1920, 1080));

    f.state()
        .reload_config_from_contents("[[outputs]]\nname = \"HEADLESS-1\"\nscale = inf\n");
    pointer_relative_motion(&mut f, &FakeDevice::mouse(), Point::from((10.0, 0.0)));

    assert_eq!(output.current_scale().fractional_scale(), 1.0);
    assert!(f.state().errors.contains_key(&ErrorSource::Config));

    f.state().pending_mode_changes.clear();
}

#[test]
fn a_zoom_in_after_reloading_a_zero_zoom_step_keeps_the_view_finite() {
    use asciiwm::config::Action;
    use smithay::utils::Point;
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));
    super::park_view(&mut f, Point::from((0.0, 0.0)), 0.5);

    f.state().reload_config_from_contents("[zoom]\nstep = 0\n");
    f.state().execute_action(&Action::ZoomIn);
    super::settle(&mut f);

    let zoom = f.state().zoom();
    let camera = f.state().camera();
    assert!(zoom.is_finite() && zoom > 0.0, "zoom {zoom}");
    assert!(
        camera.x.is_finite() && camera.y.is_finite(),
        "camera {camera:?}"
    );

    f.state().pending_mode_changes.clear();
}

#[test]
fn reload_leaves_mode_scale_and_transform_alone_when_the_backend_owns_them() {
    use smithay::utils::{Point, Transform};
    let mut f = Fixture::with_config(config(""));
    let output = f.add_output(1, (1920, 1080));
    crate::state::output_state(&output).backend_owned_mode = true;

    f.state()
        .reload_config_from_contents(OUTPUT_RULE_ALL_FIELDS);

    assert_eq!(
        output.current_transform(),
        Transform::Normal,
        "a config transform must not override the backend's"
    );
    assert_eq!(
        output.current_scale().fractional_scale(),
        1.0,
        "a config scale must not override the host window's"
    );
    assert!(
        f.state().pending_mode_changes.is_empty(),
        "a mode intent nothing drains must not be queued"
    );
    assert_eq!(
        crate::state::output_state(&output).layout_position,
        Point::from((500, 300)),
        "position still applies on a backend-owned output"
    );
}

#[test]
fn reload_rules_affect_new_windows_not_existing() {
    let mut f = Fixture::with_config(config(""));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();

    let existing = map_window(&mut f, id, "later", (400, 300));
    let _ = f.client(id).window(&existing).format_recent_configures();

    f.state().reload_config_from_contents(
        r#"
[[window_rules]]
app_id = "later"
size = [640, 480]
"#,
    );
    f.state().pending_mode_changes.clear();
    f.double_roundtrip(id);

    f.client(id).window(&existing).commit();
    f.roundtrip(id);

    let existing_configures = f.client(id).window(&existing).format_recent_configures();
    assert!(
        !existing_configures.contains("size: 640 × 480"),
        "reload must not re-force the rule size on an existing window, got:\n{existing_configures}"
    );

    let fresh = map_window(&mut f, id, "later", (400, 300));
    let fresh_configures = f.client(id).window(&fresh).format_recent_configures();
    assert!(
        fresh_configures.contains("size: 640 × 480"),
        "a window mapped after the reload must receive the rule size, got:\n{fresh_configures}"
    );
}

#[test]
fn reload_kde_default_mode_reaches_new_binds_not_existing() {
    let mut f = Fixture::with_config(config("[decorations]\ndefault_mode = \"client\"\n"));
    let early = f.add_client();
    f.roundtrip(early);

    f.state()
        .reload_config_from_contents("[decorations]\ndefault_mode = \"minimal\"\n");
    let late = f.add_client();
    f.roundtrip(late);
    f.roundtrip(early);

    assert_eq!(f.client(late).state.kde_default_modes, [KdeMode::Server]);
    assert_eq!(f.client(early).state.kde_default_modes, [KdeMode::Client]);
}

#[test]
fn reload_keeps_the_displays_children_are_pointed_at() {
    let mut f = Fixture::new();
    f.state().set_session_env("wayland-7");
    f.state()
        .config
        .child_env
        .insert("DISPLAY".into(), ":3".into());

    f.state()
        .reload_config_from_contents("[navigation]\ndrift = 0.5\n");

    let env = &f.state().config.child_env;
    assert_eq!(
        env.get("WAYLAND_DISPLAY").map(String::as_str),
        Some("wayland-7")
    );
    assert_eq!(env.get("DISPLAY").map(String::as_str), Some(":3"));
}

fn watching(path: &Path) -> Fixture {
    let mut f = Fixture::with_config(config("[navigation]\ndrift = 0.25\n"));
    f.state().watch_config(path.to_owned());
    f
}

fn save(path: &Path, drift: &str) {
    fs::write(path, format!("[navigation]\ndrift = {drift}\n")).unwrap();
}

fn pump_until(f: &mut Fixture, time: Duration, done: impl Fn(&mut Fixture) -> bool) {
    let deadline = Instant::now() + time;
    while !done(f) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
        f.pump(1);
    }
}

fn pump_for(f: &mut Fixture, time: Duration) {
    pump_until(f, time, |_| false);
}

#[track_caller]
fn assert_applies(f: &mut Fixture, drift: f64, what: &str) {
    pump_until(f, Duration::from_secs(5), |f| {
        f.state().config.drift == drift
    });
    assert_eq!(f.state().config.drift, drift, "{what} did not apply");
}

#[test]
fn a_config_made_in_a_missing_folder_applies_and_so_does_its_next_save() {
    let base = TempDir::new();
    let path = base.path().join("asciiwm/config.toml");
    let mut f = watching(&path);

    fs::create_dir(base.path().join("asciiwm")).unwrap();
    save(&path, "0.75");
    assert_applies(&mut f, 0.75, "the new config");

    save(&path, "0.125");
    assert_applies(&mut f, 0.125, "the next save");
}

#[test]
fn a_config_two_missing_folders_down_applies() {
    let base = TempDir::new();
    let path = base.path().join("a/b/config.toml");
    let mut f = watching(&path);

    fs::create_dir_all(base.path().join("a/b")).unwrap();
    save(&path, "0.75");

    assert_applies(&mut f, 0.75, "the new config");
}

#[test]
fn a_linked_folder_put_in_place_of_a_missing_one_applies_and_so_do_edits_in_it() {
    let base = TempDir::new();
    let dotfiles = base.path().join("dotfiles");
    fs::create_dir(&dotfiles).unwrap();
    save(&dotfiles.join("config.toml"), "0.75");
    let path = base.path().join("asciiwm/config.toml");
    let mut f = watching(&path);

    symlink(&dotfiles, base.path().join("asciiwm")).unwrap();
    assert_applies(&mut f, 0.75, "the config in the linked folder");

    save(&dotfiles.join("config.toml"), "0.125");
    assert_applies(&mut f, 0.125, "the edit");
}

#[test]
fn a_config_linked_in_later_applies_and_so_do_edits_of_its_target() {
    let folder = TempDir::new();
    let dotfiles = TempDir::new();
    let target = dotfiles.path().join("asciiwm.toml");
    save(&target, "0.75");
    let path = folder.path().join("config.toml");
    let mut f = watching(&path);

    symlink(&target, &path).unwrap();
    assert_applies(&mut f, 0.75, "the link");

    save(&target, "0.125");
    assert_applies(&mut f, 0.125, "the edit of the target");
}

#[test]
fn a_link_pointed_at_a_file_of_the_same_size_and_mtime_applies() {
    let folder = TempDir::new();
    let dotfiles = TempDir::new();
    let first = dotfiles.path().join("first.toml");
    let second = dotfiles.path().join("second.toml");
    save(&first, "0.25");
    save(&second, "0.75");
    let mtime = fs::metadata(&first).unwrap().modified().unwrap();
    File::options()
        .write(true)
        .open(&second)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    let (a, b) = (
        fs::metadata(&first).unwrap(),
        fs::metadata(&second).unwrap(),
    );
    assert_eq!(
        (a.len(), a.modified().unwrap()),
        (b.len(), b.modified().unwrap())
    );
    let path = folder.path().join("config.toml");
    symlink(&first, &path).unwrap();
    let mut f = watching(&path);

    let temporary = folder.path().join("config.toml.new");
    symlink(&second, &temporary).unwrap();
    fs::rename(&temporary, &path).unwrap();

    assert_applies(&mut f, 0.75, "the file the link points at now");
}

#[test]
fn a_new_config_still_open_and_half_written_keeps_the_running_one_until_closed() {
    let folder = TempDir::new();
    let path = folder.path().join("config.toml");
    let mut f = watching(&path);

    let mut file = File::create(&path).unwrap();
    file.write_all(b"[navigation]\ndrift = 0.75\n").unwrap();
    fs::write(folder.path().join(".config.toml.swp"), "x").unwrap();
    pump_for(&mut f, Duration::from_millis(100));
    assert_eq!(
        f.state().config.drift,
        0.25,
        "a file still being written replaced the running config"
    );

    file.write_all(b"[input.keyboard]\nrepeat_rate = 40\n")
        .unwrap();
    drop(file);
    assert_applies(&mut f, 0.75, "the written config");
    assert_eq!(
        f.state().config.repeat_rate,
        40,
        "its second half did not apply"
    );
}

#[test]
fn an_atomic_save_applies() {
    let folder = TempDir::new();
    let path = folder.path().join("config.toml");
    save(&path, "0.25");
    let mut f = watching(&path);

    let temporary = folder.path().join("config.toml.tmp");
    save(&temporary, "0.125");
    fs::rename(&temporary, &path).unwrap();

    assert_applies(&mut f, 0.125, "the save");
}

#[test]
fn an_edit_of_a_linked_configs_target_applies() {
    let folder = TempDir::new();
    let dotfiles = TempDir::new();
    let target = dotfiles.path().join("asciiwm.toml");
    save(&target, "0.25");
    let path = folder.path().join("config.toml");
    symlink(&target, &path).unwrap();
    let mut f = watching(&path);

    save(&target, "0.125");

    assert_applies(&mut f, 0.125, "the edit");
}

#[test]
fn other_files_in_the_folder_do_not_reload() {
    let folder = TempDir::new();
    let path = folder.path().join("config.toml");
    save(&path, "0.25");
    let mut f = watching(&path);
    f.state()
        .reload_config_from_contents("[navigation]\ndrift = 0.75\n");

    for name in ["other.toml", "config.toml~", ".config.toml.swp"] {
        fs::write(folder.path().join(name), "x").unwrap();
    }
    pump_for(&mut f, Duration::from_millis(200));

    assert_eq!(
        f.state().config.drift,
        0.75,
        "a file other than the config reloaded it"
    );

    save(&path, "0.125");
    assert_applies(&mut f, 0.125, "the save after them");
}

#[test]
fn a_plain_config_replaced_by_a_link_applies() {
    let folder = TempDir::new();
    let dotfiles = TempDir::new();
    let target = dotfiles.path().join("asciiwm.toml");
    save(&target, "0.75");
    let path = folder.path().join("config.toml");
    save(&path, "0.25");
    let mut f = watching(&path);

    fs::remove_file(&path).unwrap();
    symlink(&target, &path).unwrap();

    assert_applies(&mut f, 0.75, "the link");
}

#[test]
fn a_config_hard_linked_in_later_applies() {
    let folder = TempDir::new();
    let dotfiles = TempDir::new();
    let target = dotfiles.path().join("asciiwm.toml");
    save(&target, "0.75");
    let path = folder.path().join("config.toml");
    let mut f = watching(&path);

    fs::hard_link(&target, &path).unwrap();

    assert_applies(&mut f, 0.75, "the hard link");
}

#[test]
fn a_save_that_leaves_the_mtime_as_it_was_applies() {
    let folder = TempDir::new();
    let path = folder.path().join("config.toml");
    save(&path, "0.25");
    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let mut f = watching(&path);

    let mut file = File::create(&path).unwrap();
    file.write_all(b"[navigation]\ndrift = 0.125\n").unwrap();
    file.set_modified(mtime).unwrap();
    drop(file);

    assert_applies(&mut f, 0.125, "the save");
}

#[test]
fn a_save_of_the_same_size_applies() {
    let folder = TempDir::new();
    let path = folder.path().join("config.toml");
    save(&path, "0.25");
    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let mut f = watching(&path);

    let mut file = File::create(&path).unwrap();
    file.write_all(b"[navigation]\ndrift = 0.75\n").unwrap();
    file.set_modified(mtime + Duration::from_secs(1)).unwrap();
    drop(file);

    assert_applies(&mut f, 0.75, "the save");
}

#[test]
fn a_linked_sibling_made_anew_and_still_empty_keeps_the_running_config_until_written() {
    let folder = TempDir::new();
    let target = folder.path().join("laptop.toml");
    save(&target, "0.25");
    let path = folder.path().join("config.toml");
    symlink("laptop.toml", &path).unwrap();
    let mut f = watching(&path);

    fs::rename(&target, folder.path().join("laptop.toml~")).unwrap();
    let mut file = File::create(&target).unwrap();
    pump_for(&mut f, Duration::from_millis(100));
    assert_eq!(
        f.state().config.drift,
        0.25,
        "an empty file still being written replaced the running config"
    );

    file.write_all(b"[navigation]\ndrift = 0.125\n").unwrap();
    drop(file);
    assert_applies(&mut f, 0.125, "the written config");
}

fn save_unnamed_then_link(f: &mut Fixture, path: &Path, drift: &str) {
    use smithay::reexports::rustix::fs::{AtFlags, CWD, Mode, OFlags, linkat, open};
    use std::os::fd::AsRawFd;

    let unnamed = open(
        path.parent().unwrap(),
        OFlags::WRONLY | OFlags::TMPFILE | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o644),
    )
    .unwrap();
    let mut file = File::from(unnamed);
    file.write_all(format!("[navigation]\ndrift = {drift}\n").as_bytes())
        .unwrap();
    linkat(
        CWD,
        format!("/proc/self/fd/{}", file.as_raw_fd()),
        CWD,
        path,
        AtFlags::SYMLINK_FOLLOW,
    )
    .unwrap();
    pump_for(f, Duration::from_millis(100));
    drop(file);
}

#[test]
fn a_new_config_given_its_name_once_written_applies() {
    let folder = TempDir::new();
    let path = folder.path().join("config.toml");
    let mut f = watching(&path);

    save_unnamed_then_link(&mut f, &path, "0.75");

    assert_applies(&mut f, 0.75, "the new config");
}

#[test]
fn a_linked_configs_target_made_anew_without_a_name_applies() {
    let folder = TempDir::new();
    let dotfiles = TempDir::new();
    let target = dotfiles.path().join("asciiwm.toml");
    save(&target, "0.25");
    let path = folder.path().join("config.toml");
    symlink(&target, &path).unwrap();
    let mut f = watching(&path);

    fs::remove_file(&target).unwrap();
    save_unnamed_then_link(&mut f, &target, "0.125");

    assert_applies(&mut f, 0.125, "the new target");
}

#[test]
fn a_linked_folder_put_in_place_of_a_removed_one_applies_and_so_do_edits_in_it() {
    let base = TempDir::new();
    let dotfiles = base.path().join("dotfiles");
    fs::create_dir(&dotfiles).unwrap();
    save(&dotfiles.join("config.toml"), "0.75");
    let folder = base.path().join("asciiwm");
    fs::create_dir(&folder).unwrap();
    save(&folder.join("config.toml"), "0.25");
    let mut f = watching(&folder.join("config.toml"));

    fs::remove_dir_all(&folder).unwrap();
    pump_for(&mut f, Duration::from_millis(50));
    symlink(&dotfiles, &folder).unwrap();
    assert_applies(&mut f, 0.75, "the config in the linked folder");

    save(&dotfiles.join("config.toml"), "0.125");
    assert_applies(&mut f, 0.125, "the edit");
}

#[test]
fn a_folder_made_in_place_of_one_renamed_away_applies() {
    let base = TempDir::new();
    let folder = base.path().join("asciiwm");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("config.toml");
    save(&path, "0.25");
    let mut f = watching(&path);

    fs::rename(&folder, base.path().join("asciiwm.bak")).unwrap();
    pump_for(&mut f, Duration::from_millis(50));
    fs::create_dir(&folder).unwrap();
    save(&path, "0.75");

    assert_applies(&mut f, 0.75, "the config in the new folder");
}
