use std::collections::BTreeMap;

use super::{Fixture, map_window, window_by_app_id};

fn fd_count() -> usize {
    std::fs::read_dir("/proc/self/fd").unwrap().count()
}

fn rss_kb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap()
}

fn resize_to_last_configure(
    f: &mut Fixture,
    id: super::client::ClientId,
    surface: &wayland_client::protocol::wl_surface::WlSurface,
) {
    let window = f.client(id).window(surface);
    let (w, h) = window.configures_received.last().unwrap().1.size;
    if w > 0 && h > 0 {
        window.set_size(w as u16, h as u16);
    }
    window.ack_last_and_commit();
}

fn run_cycle(f: &mut Fixture, tag: usize, settle_target: &BTreeMap<String, usize>) {
    let id = f.add_client();

    let mut surfaces = Vec::new();
    let mut app_ids = Vec::new();
    for i in 0..8u16 {
        let app_id = format!("soak-{tag}-{i}");
        let size = (300 + i * 37, 200 + i * 29);
        surfaces.push(map_window(f, id, &app_id, size));
        app_ids.push(app_id);
    }

    f.client(id).window(&surfaces[0]).set_fullscreen(None);
    f.double_roundtrip(id);
    f.client(id).window(&surfaces[0]).ack_last_and_commit();
    f.double_roundtrip(id);
    assert_eq!(f.counters()["stage_fullscreen"], 1);
    f.client(id).window(&surfaces[0]).unset_fullscreen();
    f.double_roundtrip(id);
    f.client(id).window(&surfaces[0]).ack_last_and_commit();
    f.double_roundtrip(id);
    assert_eq!(f.counters()["stage_fullscreen"], 0);

    let window = window_by_app_id(f, &app_ids[5]).expect("soak window must be mapped");
    f.state().toggle_fit_window(&window);
    f.double_roundtrip(id);
    resize_to_last_configure(f, id, &surfaces[5]);
    f.double_roundtrip(id);
    assert!(f.state().stage.is_fit(&window));
    f.state().toggle_fit_window(&window);
    f.double_roundtrip(id);
    resize_to_last_configure(f, id, &surfaces[5]);
    f.double_roundtrip(id);
    assert!(!f.state().stage.is_fit(&window));

    let window = window_by_app_id(f, &app_ids[6]).expect("soak window must be mapped");
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);
    f.state()
        .execute_action(&asciiwm::config::Action::TogglePinToScreen);
    f.double_roundtrip(id);
    assert_eq!(f.counters()["stage_pinned"], 1);
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&window, serial);
    f.state()
        .execute_action(&asciiwm::config::Action::TogglePinToScreen);
    f.double_roundtrip(id);
    assert_eq!(f.counters()["stage_pinned"], 0);

    for surface in &surfaces[0..4] {
        f.client(id).window(surface).destroy();
    }
    f.roundtrip(id);
    f.kill_client(id);

    f.settle_to(settle_target);
}

#[test]
#[ignore = "process-wide fd/RSS assertions; run with --include-ignored"]
fn soak_cycles_hold_no_state() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));

    let clean = f.counters();

    for tag in 0..3 {
        run_cycle(&mut f, tag, &clean);
    }

    let fd_base = fd_count();
    let rss_base = rss_kb();
    let counter_base = f.counters();

    for cycle in 0..30 {
        run_cycle(&mut f, 3 + cycle, &counter_base);
        assert_eq!(
            f.counters(),
            counter_base,
            "compositor state above baseline after soak cycle {cycle} — a \
             window/surface-keyed collection leaked (see \
             AsciiWm::debug_counters)"
        );
    }

    let fd_now = fd_count();
    assert!(
        fd_now <= fd_base + 8,
        "file descriptors grew across the soak: {fd_base} -> {fd_now}"
    );
    let rss_now = rss_kb();
    assert!(
        rss_now <= rss_base + 24 * 1024,
        "resident memory grew across the soak: {rss_base} kB -> {rss_now} kB"
    );
}
