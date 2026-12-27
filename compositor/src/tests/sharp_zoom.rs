use std::time::{Duration, Instant};

use smithay::backend::input::AxisSource;
use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::{Element, Id, Kind};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::output::Output;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Point, Size};
use smithay::wayland::seat::WaylandFocus;
use wayland_client::protocol::wl_surface::WlSurface;

use asciiwm::config::Action;

use super::canvas_layer_membership::{commit as layer_commit, create_layer_for};
use super::client::{ClientId, LayerConfigureProps, PopupProps};
use super::far_pixels::wait_for_fonts;
use super::input_backend::{
    FakeDevice, axis_at, pointer_to, touch_cancel, touch_down_screen_at, touch_motion_screen_at,
    touch_up, trackpad_pinch_begin, trackpad_pinch_end, trackpad_pinch_update, trackpad_swipe,
};
use super::layer_hide_focus::{hide, show};
use super::popup_membership::{open_popup, popup_at};
use super::popups::grow_popup;
use super::zoom_bakes::bake_scales;
use super::zoomed_membership::view;
use super::{
    Fixture, TICK, config, gl, map_layer_popup_with, map_popup_with, map_window, settle,
    settle_popup, window_by_app_id,
};
use crate::decorations::DecorationKey;
use crate::state::{NavZoom, output_logical_size};

const MAX_4: &str = "[zoom]\nmax = 4\n";

pub(super) fn fixture(scale: f64) -> (Fixture, Output, ClientId) {
    let mut f = Fixture::with_config(config(MAX_4));
    let output = add_output(&mut f, 1, scale);
    let id = f.add_client();
    (f, output, id)
}

fn add_output(f: &mut Fixture, n: u8, scale: f64) -> Output {
    let mode = (
        (1920.0 * scale).round() as u16,
        (1080.0 * scale).round() as u16,
    );
    f.add_output_scaled(n, mode, scale)
}

pub(super) fn place(f: &mut Fixture, app_id: &str, at: (i32, i32)) {
    let window = window_by_app_id(f, app_id).unwrap();
    f.state().map_window(window, at, false);
}

pub(super) fn window_sized(
    f: &mut Fixture,
    id: ClientId,
    app_id: &str,
    at: (i32, i32),
    size: (u16, u16),
) -> WlSurface {
    let surface = map_window(f, id, app_id, size);
    place(f, app_id, at);
    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);
    surface
}

fn window_at(f: &mut Fixture, id: ClientId, app_id: &str, at: (i32, i32)) -> WlSurface {
    window_sized(f, id, app_id, at, (400, 300))
}

pub(super) fn centred(f: &mut Fixture, id: ClientId, app_id: &str) -> WlSurface {
    window_at(f, id, app_id, (-200, -150))
}

fn look_at(f: &mut Fixture, output: &Output, centre: (f64, f64), zoom: f64) {
    let size = output_logical_size(output);
    let camera = (
        centre.0 - f64::from(size.w) / 2.0 / zoom,
        centre.1 - f64::from(size.h) / 2.0 / zoom,
    );
    view(output, camera, zoom);
    f.state().update_output_from_camera();
}

pub(super) fn zoom_to(f: &mut Fixture, output: &Output, zoom: f64) {
    look_at(f, output, (0.0, 0.0), zoom);
}

fn wait(f: &mut Fixture, id: ClientId, ms: u64) {
    f.state.server.clock += Duration::from_millis(ms);
    f.double_roundtrip(id);
}

pub(super) fn rest_at(f: &mut Fixture, output: &Output, id: ClientId, zoom: f64) {
    zoom_to(f, output, zoom);
    f.double_roundtrip(id);
    wait(f, id, 250);
}

fn land(f: &mut Fixture, id: ClientId) {
    settle(f);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
}

pub(super) fn scales(f: &mut Fixture, id: ClientId, surface: &WlSurface) -> Vec<u32> {
    f.client(id).preferred_scales_for(surface)
}

fn armed_for(f: &mut Fixture) -> Option<Instant> {
    f.state().sharp_timer.map(|(_, at)| at)
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

#[test]
fn with_the_default_max_every_scale_log_is_the_one_before_sharp_zoom() {
    let mut f = Fixture::new();
    let coarse = f.add_output(1, (1920, 1080));
    view(&coarse, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    let id = f.add_client();
    let near = map_window(&mut f, id, "near", (400, 300));
    let far = map_window(&mut f, id, "far", (400, 300));
    place(&mut f, "near", (100, 100));
    place(&mut f, "far", (2600, 1500));
    f.client(id).get_fractional_scale(&near);
    f.client(id).get_fractional_scale(&far);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    let fine = f.add_output_scaled(2, (2880, 1800), 2.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    for output in [&coarse, &fine] {
        f.state().focused_output = Some(output.clone());
        trackpad_pinch_begin(&mut f, 3);
        trackpad_pinch_update(&mut f, 0.5);
        trackpad_pinch_end(&mut f);
        f.double_roundtrip(id);
        wait(&mut f, id, 1000);
    }

    f.state().focused_output = Some(coarse.clone());
    f.state().execute_action(&Action::ZoomToFit);
    land(&mut f, id);
    wait(&mut f, id, 1000);

    trackpad_swipe(&mut f, 3, Point::from((-200.0, -100.0)), 4);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    view(&fine, (2400.0, 1400.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    f.remove_output(&fine);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    assert_eq!(
        [scales(&mut f, id, &near), scales(&mut f, id, &far)],
        [vec![120, 240, 120, 240, 120], vec![120, 240, 120]]
    );
}

#[test]
fn a_still_machine_arms_no_timer() {
    let (mut f, output, id) = fixture(1.0);
    centred(&mut f, id, "app");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    assert_eq!(armed_for(&mut f), None);
}

#[test]
fn a_pinch_held_still_rests_after_a_second_not_after_300_ms() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);

    trackpad_pinch_begin(&mut f, 3);
    trackpad_pinch_update(&mut f, 1.5);
    assert!(
        f.state().zoom() > 1.0,
        "test setup bug: the pinch zoomed in"
    );
    f.double_roundtrip(id);
    wait(&mut f, id, 300);
    let after_300 = scales(&mut f, id, &surface);
    wait(&mut f, id, 700);

    assert_eq!(
        [after_300, scales(&mut f, id, &surface)],
        [vec![120], vec![120, 240]]
    );
    trackpad_pinch_end(&mut f);
}

#[test]
fn a_pinch_ended_rests_250_ms_after_its_last_change() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);

    trackpad_pinch_begin(&mut f, 3);
    trackpad_pinch_update(&mut f, 1.5);
    f.double_roundtrip(id);
    trackpad_pinch_end(&mut f);
    f.double_roundtrip(id);
    wait(&mut f, id, 200);
    let after_200 = scales(&mut f, id, &surface);
    wait(&mut f, id, 50);

    assert_eq!(
        [after_200, scales(&mut f, id, &surface)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn fingers_lifting_while_the_timer_waits_bring_it_forward_to_the_rest() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    let start = f.state.server.clock;

    trackpad_pinch_begin(&mut f, 3);
    trackpad_pinch_update(&mut f, 1.5);
    f.double_roundtrip(id);
    let held = armed_for(&mut f);
    wait(&mut f, id, 100);
    trackpad_pinch_end(&mut f);
    f.double_roundtrip(id);
    let lifted = armed_for(&mut f);
    wait(&mut f, id, 150);

    assert_eq!(
        [held, lifted],
        [Some(start + ms(1000)), Some(start + ms(250))]
    );
    assert_eq!(scales(&mut f, id, &surface), [120, 240]);
}

#[test]
fn the_rest_timer_clears_its_record_and_a_later_deadline_is_armed_after_it() {
    let (mut f, output, id) = fixture(1.0);
    centred(&mut f, id, "app");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    let start = Instant::now() - Duration::from_secs(60);
    f.state.server.clock = start;

    trackpad_pinch_begin(&mut f, 3);
    trackpad_pinch_update(&mut f, 1.3);
    f.state().settle_sharp_zoom(start);
    assert_eq!(
        armed_for(&mut f),
        Some(start + ms(1000)),
        "test setup bug: armed for a second of stillness"
    );
    let server = &mut f.state.server;
    server
        .event_loop
        .dispatch(Duration::ZERO, &mut server.state)
        .unwrap();
    let fired = armed_for(&mut f);

    trackpad_pinch_update(&mut f, 1.6);
    f.state.server.clock = start + ms(500);
    f.pump(1);

    assert_eq!([fired, armed_for(&mut f)], [None, Some(start + ms(1500))]);
    trackpad_pinch_end(&mut f);
}

fn touch_spread(f: &mut Fixture) {
    let row = |x: f64| Point::from((x, 950.0));
    touch_down_screen_at(f, row(810.0), 0, 1000);
    touch_down_screen_at(f, row(1110.0), 1, 1000);
    for step in 1..=6u32 {
        let d = f64::from(step) * 15.0;
        touch_motion_screen_at(f, row(810.0 - d), 0, 1000 + step * 10);
        touch_motion_screen_at(f, row(1110.0 + d), 1, 1000 + step * 10);
    }
}

fn touch_pinch_ended_by(end: fn(&mut Fixture)) -> [Vec<u32>; 2] {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);

    touch_spread(&mut f);
    assert!(
        f.state().zoom() > 1.0,
        "test setup bug: the spread zoomed in"
    );
    f.double_roundtrip(id);
    wait(&mut f, id, 300);
    let held = scales(&mut f, id, &surface);
    end(&mut f);
    f.double_roundtrip(id);
    let ended = scales(&mut f, id, &surface);
    touch_up(&mut f, 0);
    touch_up(&mut f, 1);
    [held, ended]
}

#[test]
fn a_touch_pinch_down_to_one_finger_rests_like_a_lifted_hand() {
    let logs = touch_pinch_ended_by(|f| touch_up(f, 1));

    assert_eq!(logs, [vec![120], vec![120, 240]]);
}

#[test]
fn a_touch_pinch_whose_grab_is_cancelled_rests_like_a_lifted_hand() {
    let logs = touch_pinch_ended_by(touch_cancel);

    assert_eq!(logs, [vec![120], vec![120, 240]]);
}

fn wheel(f: &mut Fixture, notch: f64, time: u32) {
    axis_at(
        f,
        &FakeDevice::mouse(),
        AxisSource::Wheel,
        (None, Some(15.0 * notch)),
        Some(120.0 * notch),
        time,
    );
}

fn two_wheel_steps(gap: u64) -> Vec<u32> {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    pointer_to(&mut f, &FakeDevice::mouse(), Point::from((600.0, 300.0)));

    wheel(&mut f, -1.0, 1000);
    land(&mut f, id);
    assert!(f.state().zoom() > 1.0, "test setup bug: the step zoomed in");
    wait(&mut f, id, gap);
    wheel(&mut f, 1.0, 2000);
    land(&mut f, id);
    assert_eq!(f.state().zoom(), 1.0, "test setup bug: the step came back");
    wait(&mut f, id, 1000);
    scales(&mut f, id, &surface)
}

#[test]
fn a_second_wheel_step_100_ms_after_the_first_lands_finds_no_rest_between() {
    assert_eq!(two_wheel_steps(100), [120]);
}

#[test]
fn a_second_wheel_step_400_ms_after_the_first_lands_finds_a_rest_between() {
    assert_eq!(two_wheel_steps(400), [120, 240, 120]);
}

#[test]
fn a_zoom_flight_never_rests_however_long_it_lasts() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);

    f.state().execute_action(&Action::ZoomIn);
    f.state().tick_viewports(TICK);
    f.state().update_output_from_camera();
    let zoom = f.state().zoom();
    assert!(
        zoom > 1.0 && f.state().zoom_target().is_some_and(|t| t != zoom),
        "test setup bug: the flight is under way"
    );
    f.double_roundtrip(id);
    wait(&mut f, id, 60_000);
    let flying = scales(&mut f, id, &surface);
    land(&mut f, id);
    wait(&mut f, id, 250);

    assert_eq!(
        [flying, scales(&mut f, id, &surface)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn a_camera_flight_at_a_sharp_rest_is_not_a_zoom_moving() {
    let (mut f, output, id) = fixture(1.0);
    let near = centred(&mut f, id, "near");
    let far = window_at(&mut f, id, "far", (3000, -150));
    rest_at(&mut f, &output, id, 1.5);
    assert_eq!(
        [scales(&mut f, id, &near), scales(&mut f, id, &far)],
        [vec![120, 240], vec![120]],
        "test setup bug: only the near window is in view"
    );

    let window = window_by_app_id(&mut f, "far").unwrap();
    f.state().navigate_to_window(&window, NavZoom::Keep);
    let mut told_in_flight = false;
    for _ in 0..600 {
        if f.state().camera_target().is_none() && f.state().zoom_target().is_none() {
            break;
        }
        f.state().tick_viewports(TICK);
        f.state().update_output_from_camera();
        f.double_roundtrip(id);
        let flying = f.state().camera_target().is_some() || f.state().zoom_target().is_some();
        if flying && scales(&mut f, id, &far).len() > 1 {
            told_in_flight = true;
        }
    }

    assert!(told_in_flight);
    assert_eq!(
        [scales(&mut f, id, &near), scales(&mut f, id, &far)],
        [vec![120, 240], vec![120, 240]]
    );
}

#[test]
fn a_view_restored_above_100_percent_is_sharp_at_once() {
    let mut f = Fixture::with_config(config(MAX_4));
    let first = add_output(&mut f, 1, 1.0);
    let second = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    look_at(&mut f, &first, (0.0, 0.0), 1.0);
    look_at(&mut f, &second, (5000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    f.remove_output(&second);
    let surface = window_at(&mut f, id, "app", (4800, -150));
    let unplugged = scales(&mut f, id, &surface);

    f.hotplug_output(2, (1920, 1080));
    f.double_roundtrip(id);

    assert_eq!(
        [unplugged, scales(&mut f, id, &surface)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn the_placeholder_of_the_last_output_unplugged_never_settles() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 1.5);
    f.remove_output(&output);

    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    assert_eq!(scales(&mut f, id, &surface), [120, 240]);
    f.hotplug_output(1, (1920, 1080));
}

#[test]
fn fullscreen_entry_and_exit_at_a_sharp_rest_tell_the_windows_behind_nothing() {
    let (mut f, output, id) = fixture(1.0);
    let behind = centred(&mut f, id, "behind");
    let video = window_at(&mut f, id, "video", (-450, -250));
    let edge = window_at(&mut f, id, "edge", (700, 300));
    let away = centred(&mut f, id, "away");
    rest_at(&mut f, &output, id, 2.0);
    place(&mut f, "away", (10_000, 0));
    f.double_roundtrip(id);
    let logs = |f: &mut Fixture| {
        [
            scales(f, id, &behind),
            scales(f, id, &video),
            scales(f, id, &edge),
            scales(f, id, &away),
        ]
    };
    let before = logs(&mut f);

    let window = window_by_app_id(&mut f, "video").unwrap();
    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 5000);
    let during = logs(&mut f);
    f.state().exit_fullscreen_on(&output);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    let after = logs(&mut f);

    assert_eq!(
        [before, during, after],
        [
            [vec![120, 240], vec![120, 240], vec![120], vec![120, 240]],
            [
                vec![120, 240],
                vec![120, 240, 120],
                vec![120],
                vec![120, 240]
            ],
            [
                vec![120, 240],
                vec![120, 240, 120, 240],
                vec![120],
                vec![120, 240]
            ],
        ]
    );
}

fn behind_a_fullscreen_ended_by(end: fn(&mut Fixture, ClientId, &WlSurface)) -> Vec<u32> {
    let (mut f, output, id) = fixture(1.0);
    let behind = centred(&mut f, id, "behind");
    let player = f.add_client();
    let video = window_at(&mut f, player, "video", (-450, -250));
    rest_at(&mut f, &output, id, 2.0);
    let window = window_by_app_id(&mut f, "video").unwrap();
    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.state().update_output_from_camera();
    f.double_roundtrip(player);
    wait(&mut f, id, 1000);
    assert!(f.state().is_fullscreen(), "test setup bug: fullscreen");

    end(&mut f, player, &video);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);
    assert!(
        !f.state().is_fullscreen(),
        "test setup bug: the fullscreen ended"
    );
    scales(&mut f, id, &behind)
}

#[test]
fn a_fullscreen_ended_by_its_window_closing_tells_the_sharp_windows_behind_nothing() {
    let log = behind_a_fullscreen_ended_by(|f, player, video| {
        f.client(player).window(video).destroy();
        f.double_roundtrip(player);
    });

    assert_eq!(log, [120, 240]);
}

#[test]
fn a_fullscreen_ended_by_its_client_dying_tells_the_sharp_windows_behind_nothing() {
    let log = behind_a_fullscreen_ended_by(|f, player, _| {
        f.kill_client(player);
        f.pump(4);
    });

    assert_eq!(log, [120, 240]);
}

#[test]
fn a_sharp_window_shown_only_behind_a_fullscreen_keeps_its_scale_until_it_ends() {
    let mut f = Fixture::with_config(config(MAX_4));
    let playing = add_output(&mut f, 1, 1.0);
    let zoomed = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    let surface = window_at(&mut f, id, "app", (200, 100));
    window_at(&mut f, id, "video", (-200, -150));
    look_at(&mut f, &playing, (0.0, 0.0), 1.0);
    look_at(&mut f, &zoomed, (400.0, 250.0), 2.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    let video = window_by_app_id(&mut f, "video").unwrap();
    f.state().enter_fullscreen(&video, Some(playing.clone()));
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    look_at(&mut f, &zoomed, (-10_000.0, 0.0), 2.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);
    let during = scales(&mut f, id, &surface);
    f.state().exit_fullscreen_on(&playing);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        [during, scales(&mut f, id, &surface)],
        [vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn the_home_toggle_into_a_fullscreen_at_150_percent_leaves_windows_sharp_after_it() {
    let (mut f, output, id) = fixture(1.0);
    let behind = centred(&mut f, id, "behind");
    window_at(&mut f, id, "video", (-450, -250));
    rest_at(&mut f, &output, id, 1.5);
    let video = window_by_app_id(&mut f, "video").unwrap();
    f.state().enter_fullscreen(&video, Some(output.clone()));
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    f.state().execute_action(&Action::HomeToggle);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    assert_eq!(f.state().zoom(), 1.0, "test setup bug: went home");
    let home = scales(&mut f, id, &behind);

    f.state().execute_action(&Action::HomeToggle);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    assert!(
        f.state().is_fullscreen(),
        "test setup bug: back in fullscreen"
    );
    f.state().exit_fullscreen_on(&output);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        [home, scales(&mut f, id, &behind)],
        [vec![120, 240, 120], vec![120, 240, 120, 240]]
    );
}

#[test]
fn a_fullscreen_entered_just_after_a_zoom_out_to_100_percent_leaves_windows_plain() {
    let (mut f, output, id) = fixture(1.0);
    let behind = centred(&mut f, id, "behind");
    window_at(&mut f, id, "video", (-450, -250));
    rest_at(&mut f, &output, id, 1.5);
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 100);

    let video = window_by_app_id(&mut f, "video").unwrap();
    f.state().enter_fullscreen(&video, Some(output.clone()));
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);
    f.state().exit_fullscreen_on(&output);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(scales(&mut f, id, &behind), [120, 240, 120]);
}

#[test]
fn a_reload_lowering_max_below_a_sharp_rest_tells_nothing() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 2.0);

    f.state().reload_config_from_contents("");
    f.state().pending_mode_changes.clear();
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    assert_eq!(f.state().zoom(), 2.0, "test setup bug: the view stays");
    assert_eq!(scales(&mut f, id, &surface), [120, 240]);
}

#[test]
fn two_outputs_rest_each_on_its_own_clock() {
    let mut f = Fixture::with_config(config(MAX_4));
    let left = add_output(&mut f, 1, 1.0);
    let right = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    let a = centred(&mut f, id, "a");
    let b = window_at(&mut f, id, "b", (9800, -150));
    look_at(&mut f, &left, (0.0, 0.0), 1.0);
    look_at(&mut f, &right, (10_000.0, 0.0), 1.0);
    f.double_roundtrip(id);

    look_at(&mut f, &left, (0.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 200);
    look_at(&mut f, &right, (10_000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 50);
    let left_rested = [scales(&mut f, id, &a), scales(&mut f, id, &b)];
    wait(&mut f, id, 200);

    assert_eq!(
        [
            left_rested,
            [scales(&mut f, id, &a), scales(&mut f, id, &b)]
        ],
        [
            [vec![120, 240], vec![120]],
            [vec![120, 240], vec![120, 240]]
        ]
    );
}

#[test]
fn a_pinch_held_on_one_output_leaves_another_outputs_rest_on_the_short_delay() {
    let mut f = Fixture::with_config(config(MAX_4));
    let held = add_output(&mut f, 1, 1.0);
    let other = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    centred(&mut f, id, "a");
    let b = window_at(&mut f, id, "b", (9800, -150));
    look_at(&mut f, &held, (0.0, 0.0), 1.0);
    look_at(&mut f, &other, (10_000.0, 0.0), 1.0);
    f.double_roundtrip(id);

    f.state().focused_output = Some(held.clone());
    trackpad_pinch_begin(&mut f, 3);
    trackpad_pinch_update(&mut f, 1.5);
    look_at(&mut f, &other, (10_000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 300);

    assert_eq!(scales(&mut f, id, &b), [120, 240]);
    trackpad_pinch_end(&mut f);
}

#[test]
fn on_a_scale_1_output_every_rest_above_100_percent_tells_2() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");

    rest_at(&mut f, &output, id, 1.1);
    let at_110 = scales(&mut f, id, &surface);
    rest_at(&mut f, &output, id, 1.5);
    rest_at(&mut f, &output, id, 2.0);
    let at_200 = scales(&mut f, id, &surface);
    rest_at(&mut f, &output, id, 1.0);

    assert_eq!(
        [at_110, at_200, scales(&mut f, id, &surface)],
        [vec![120, 240], vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn on_a_scale_2_output_rests_tell_3_up_to_150_percent_and_4_above() {
    let (mut f, output, id) = fixture(2.0);
    let surface = centred(&mut f, id, "app");

    let logs = [1.25, 1.5, 1.75, 3.0].map(|zoom| {
        rest_at(&mut f, &output, id, zoom);
        scales(&mut f, id, &surface)
    });

    assert_eq!(
        logs,
        [
            vec![240, 360],
            vec![240, 360],
            vec![240, 360, 480],
            vec![240, 360, 480]
        ]
    );
}

#[test]
fn a_fractional_output_scale_is_told_as_it_is_at_100_percent() {
    let (mut f, output, id) = fixture(1.2);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 1.0);
    let plain = scales(&mut f, id, &surface);
    rest_at(&mut f, &output, id, 1.5);

    assert_eq!(
        [plain, scales(&mut f, id, &surface)],
        [vec![144], vec![144, 240]]
    );
}

#[test]
fn a_scale_whole_on_paper_is_not_rounded_up_past_it() {
    let (mut f, output, id) = fixture(1.5);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 4.0 / 3.0);

    assert_eq!(scales(&mut f, id, &surface), [180, 240]);
}

#[test]
fn the_texture_limit_lowers_the_sharp_scale_in_whole_steps_and_never_below_plain() {
    let (mut f, output, id) = fixture(2.0);
    let surface = window_sized(&mut f, id, "wide", (-500, -150), (1000, 300));
    f.state().set_texture_limit(3000);
    rest_at(&mut f, &output, id, 2.0);
    let at_3000 = scales(&mut f, id, &surface);

    f.state().set_texture_limit(1500);
    f.double_roundtrip(id);

    assert_eq!(
        [at_3000, scales(&mut f, id, &surface)],
        [vec![240, 360], vec![240, 360, 240]]
    );
}

#[test]
fn a_menu_opened_on_a_window_at_the_texture_limit_changes_nothing() {
    let (mut f, output, id) = fixture(2.0);
    let surface = window_sized(&mut f, id, "wide", (-500, -150), (1000, 300));
    f.state().set_texture_limit(3000);
    rest_at(&mut f, &output, id, 2.0);

    let menu = map_popup_with(
        &mut f,
        id,
        &surface,
        PopupProps {
            size: (600, 200),
            offset: (900, 0),
            ..Default::default()
        },
    );
    grow_popup(&mut f, id, &menu, (600, 200));

    assert_eq!(scales(&mut f, id, &surface), [240, 360]);
}

#[test]
fn before_any_backend_reports_a_limit_a_window_past_8192_px_stays_plain() {
    let (mut f, output, id) = fixture(1.0);
    let fits = window_sized(&mut f, id, "fits", (-2000, -150), (4000, 300));
    let past = window_sized(&mut f, id, "past", (-2500, 200), (5000, 300));
    rest_at(&mut f, &output, id, 2.0);

    assert_eq!(
        [scales(&mut f, id, &fits), scales(&mut f, id, &past)],
        [vec![120, 240], vec![120]]
    );
}

#[test]
fn a_reported_texture_limit_guards_the_sharp_scale_up_to_16384_px() {
    let (mut f, output, id) = fixture(1.0);
    let wide = window_sized(&mut f, id, "wide", (-4500, -150), (9000, 300));
    let small = window_sized(&mut f, id, "small", (-1500, 200), (3000, 300));
    f.state().set_texture_limit(20_000);
    rest_at(&mut f, &output, id, 2.0);
    let unbounded = [scales(&mut f, id, &wide), scales(&mut f, id, &small)];

    f.state().set_texture_limit(4096);
    f.double_roundtrip(id);

    assert_eq!(
        [
            unbounded,
            [scales(&mut f, id, &wide), scales(&mut f, id, &small)]
        ],
        [
            [vec![120], vec![120, 240]],
            [vec![120], vec![120, 240, 120]]
        ]
    );
}

#[test]
fn a_zoom_out_keeps_the_sharp_scale_until_it_rests() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 2.0);

    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 200);
    let moving = scales(&mut f, id, &surface);
    wait(&mut f, id, 50);

    assert_eq!(
        [moving, scales(&mut f, id, &surface)],
        [vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn a_window_coming_into_view_while_the_zoom_moves_stays_plain_until_it_rests() {
    let (mut f, output, id) = fixture(1.0);
    centred(&mut f, id, "a");
    let newcomer = window_at(&mut f, id, "b", (500, -150));
    rest_at(&mut f, &output, id, 2.0);
    assert_eq!(
        scales(&mut f, id, &newcomer),
        [120],
        "test setup bug: out of the 200% view"
    );

    zoom_to(&mut f, &output, 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 200);
    let moving = scales(&mut f, id, &newcomer);
    wait(&mut f, id, 50);

    assert_eq!(
        [moving, scales(&mut f, id, &newcomer)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn a_window_brought_into_view_by_a_zoom_outs_first_frame_is_not_told_sharp() {
    let (mut f, output, id) = fixture(1.0);
    centred(&mut f, id, "a");
    let newcomer = window_at(&mut f, id, "b", (500, -150));
    rest_at(&mut f, &output, id, 2.0);

    zoom_to(&mut f, &output, 1.5);
    f.state().refresh_window_outputs();
    f.double_roundtrip(id);

    assert_eq!(scales(&mut f, id, &newcomer), [120]);
}

#[test]
fn a_window_unmapped_and_mapped_again_while_its_sharp_scale_is_held_keeps_it() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 2.0);
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);

    f.client(id).window(&surface).attach_null();
    f.client(id).window(&surface).commit();
    f.double_roundtrip(id);
    let window = f.client(id).window(&surface);
    window.set_size(400, 300);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(id);
    wait(&mut f, id, 200);

    assert_eq!(scales(&mut f, id, &surface), [120, 240]);
}

#[test]
fn a_zoom_in_tells_nothing_before_it_rests() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");

    let logs = [1.2, 1.4, 1.6].map(|zoom| {
        zoom_to(&mut f, &output, zoom);
        f.double_roundtrip(id);
        wait(&mut f, id, 100);
        scales(&mut f, id, &surface)
    });
    wait(&mut f, id, 150);

    assert_eq!(logs, [vec![120], vec![120], vec![120]]);
    assert_eq!(scales(&mut f, id, &surface), [120, 240]);
}

#[test]
fn a_held_scale_below_a_sharper_moving_outputs_own_gives_way_to_it() {
    let mut f = Fixture::with_config(config(MAX_4));
    let coarse = add_output(&mut f, 1, 1.0);
    let fine = add_output(&mut f, 2, 3.0);
    let id = f.add_client();
    let surface = centred(&mut f, id, "app");
    look_at(&mut f, &coarse, (0.0, 0.0), 2.0);
    look_at(&mut f, &fine, (10_000.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    look_at(&mut f, &fine, (10_000.0, 0.0), 1.2);
    place(&mut f, "app", (9800, -150));
    f.double_roundtrip(id);

    assert_eq!(scales(&mut f, id, &surface), [360, 120, 240, 360]);
}

#[test]
fn the_hold_never_drops_a_scale_when_a_moving_output_takes_the_window() {
    let mut f = Fixture::with_config(config(MAX_4));
    let first = add_output(&mut f, 1, 1.0);
    let second = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    let surface = centred(&mut f, id, "app");
    look_at(&mut f, &first, (0.0, 0.0), 1.5);
    look_at(&mut f, &second, (0.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    let logs = [1.2, 1.4, 1.6, 1.8].map(|zoom| {
        look_at(&mut f, &second, (0.0, 0.0), zoom);
        f.double_roundtrip(id);
        wait(&mut f, id, 100);
        scales(&mut f, id, &surface)
    });
    wait(&mut f, id, 250);

    assert_eq!(
        logs,
        [
            vec![120, 240],
            vec![120, 240],
            vec![120, 240],
            vec![120, 240]
        ]
    );
    assert_eq!(scales(&mut f, id, &surface), [120, 240]);
}

#[test]
fn the_hold_never_drops_a_scale_when_the_window_comes_back_into_a_moving_view() {
    let (mut f, output, id) = fixture(2.0);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 2.0);
    look_at(&mut f, &output, (10_000.0, 0.0), 2.0);
    f.double_roundtrip(id);
    look_at(&mut f, &output, (10_000.0, 0.0), 1.3);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    let logs = [(1.45, 600.0), (1.6, 300.0), (1.8, 0.0)].map(|(zoom, x)| {
        look_at(&mut f, &output, (x, 0.0), zoom);
        f.double_roundtrip(id);
        wait(&mut f, id, 100);
        scales(&mut f, id, &surface)
    });
    wait(&mut f, id, 250);

    assert_eq!(logs, [vec![240, 480], vec![240, 480], vec![240, 480]]);
    assert_eq!(scales(&mut f, id, &surface), [240, 480]);
}

#[test]
fn a_window_first_judged_at_a_sharp_rest_returns_to_its_outputs_plain_scale() {
    let (mut f, output, id) = fixture(1.25);
    rest_at(&mut f, &output, id, 1.5);
    let surface = centred(&mut f, id, "app");
    look_at(&mut f, &output, (10_000.0, 0.0), 1.5);
    f.double_roundtrip(id);

    look_at(&mut f, &output, (10_000.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    assert_eq!(scales(&mut f, id, &surface), [240, 150]);
}

#[test]
fn a_window_moved_to_a_2x_output_returns_to_that_outputs_plain_scale() {
    let mut f = Fixture::with_config(config(MAX_4));
    let one = add_output(&mut f, 1, 1.0);
    let two = add_output(&mut f, 2, 2.0);
    let id = f.add_client();
    let surface = centred(&mut f, id, "app");
    look_at(&mut f, &one, (0.0, 0.0), 1.5);
    look_at(&mut f, &two, (10_000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    place(&mut f, "app", (9800, -150));
    f.double_roundtrip(id);

    look_at(&mut f, &one, (-20_000.0, 0.0), 1.5);
    look_at(&mut f, &two, (20_000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    let off_screen = scales(&mut f, id, &surface);
    look_at(&mut f, &one, (-20_000.0, 0.0), 1.0);
    look_at(&mut f, &two, (20_000.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    assert_eq!(
        [off_screen, scales(&mut f, id, &surface)],
        [vec![240, 120, 240, 360], vec![240, 120, 240, 360, 240]]
    );
}

#[test]
fn a_tie_goes_to_the_output_that_tells_the_sharper_scale() {
    let mut f = Fixture::with_config(config(MAX_4));
    let resting = add_output(&mut f, 1, 1.0);
    let moving = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    let surface = window_at(&mut f, id, "app", (9800, -150));
    look_at(&mut f, &resting, (0.0, 0.0), 1.5);
    look_at(&mut f, &moving, (0.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    look_at(&mut f, &moving, (0.0, 0.0), 1.5);
    place(&mut f, "app", (-200, -150));
    f.double_roundtrip(id);

    assert_eq!(scales(&mut f, id, &surface), [120, 240]);
}

#[test]
fn the_output_showing_most_of_a_window_decides_its_sharp_scale() {
    let mut f = Fixture::with_config(config(MAX_4));
    let plain = add_output(&mut f, 1, 1.0);
    let zoomed = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    let surface = window_at(&mut f, id, "app", (1700, 400));
    view(&plain, (0.0, 0.0), 1.0);
    view(&zoomed, (2050.0, 300.0), 1.5);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    let sliver = scales(&mut f, id, &surface);

    view(&zoomed, (1800.0, 300.0), 1.5);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        [sliver, scales(&mut f, id, &surface)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn a_subsurface_and_a_popup_of_a_sharp_window_are_told_its_scale() {
    let (mut f, output, id) = fixture(1.0);
    let parent = centred(&mut f, id, "app");
    let sub = f
        .client(id)
        .create_subsurface(&parent, (50, 50), (100, 100));
    f.client(id).get_fractional_scale(&sub);
    f.double_roundtrip(id);
    rest_at(&mut f, &output, id, 1.5);

    let popup = map_popup_with(&mut f, id, &parent, PopupProps::default());
    f.client(id).get_fractional_scale(&popup);
    f.double_roundtrip(id);

    assert_eq!(
        [
            scales(&mut f, id, &parent),
            scales(&mut f, id, &sub),
            scales(&mut f, id, &popup)
        ],
        [vec![120, 240], vec![120, 240], vec![240]]
    );
}

fn open_and_close_a_tall_menu(f: &mut Fixture, id: ClientId, surface: &WlSurface) {
    let menu = map_popup_with(
        f,
        id,
        surface,
        PopupProps {
            size: (300, 600),
            offset: (850, 400),
            ..Default::default()
        },
    );
    grow_popup(f, id, &menu, (300, 600));
    assert_eq!(
        f.client(id).popup(&menu).pending_configure.pos,
        (700, 100),
        "test setup bug: the menu's place on the window"
    );
    f.client(id).popup(&menu).destroy();
    f.double_roundtrip(id);
}

#[test]
fn a_menu_reaching_onto_another_view_does_not_change_the_windows_scale() {
    let mut f = Fixture::with_config(config(MAX_4));
    let zoomed = add_output(&mut f, 1, 1.0);
    let plain = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    let surface = window_sized(&mut f, id, "app", (900, 100), (400, 200));
    view(&zoomed, (0.0, 0.0), 1.5);
    view(&plain, (1000.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    let sharp = scales(&mut f, id, &surface);

    open_and_close_a_tall_menu(&mut f, id, &surface);

    assert_eq!(
        [sharp, scales(&mut f, id, &surface)],
        [vec![120, 240], vec![120, 240]]
    );
}

#[test]
fn with_the_default_max_a_menu_reaching_onto_a_finer_output_does_not_change_the_windows_scale() {
    let mut f = Fixture::new();
    let coarse = f.add_output(1, (1920, 1080));
    let fine = add_output(&mut f, 2, 2.0);
    let id = f.add_client();
    let surface = window_sized(&mut f, id, "app", (1300, 100), (400, 200));
    view(&coarse, (0.0, 0.0), 1.0);
    view(&fine, (1500.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    let before = scales(&mut f, id, &surface);
    assert_eq!(
        before.last(),
        Some(&120),
        "test setup bug: the coarse output decides"
    );

    open_and_close_a_tall_menu(&mut f, id, &surface);

    assert_eq!(scales(&mut f, id, &surface), before);
}

#[test]
fn a_subsurface_whose_scale_object_was_bound_before_its_role_hears_plain_then_sharp() {
    let (mut f, output, id) = fixture(1.0);
    let parent = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 1.5);

    let sub = f.client(id).create_icon_surface();
    f.client(id).get_fractional_scale(&sub);
    f.client(id)
        .adopt_as_subsurface(&sub, &parent, (50, 50), (100, 100));
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    assert_eq!(scales(&mut f, id, &sub), [120, 240]);
}

#[test]
fn a_popup_whose_scale_object_was_bound_before_its_role_hears_plain_then_sharp() {
    let (mut f, output, id) = fixture(1.0);
    let parent = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 1.5);

    let popup = f.client(id).create_icon_surface();
    f.client(id).get_fractional_scale(&popup);
    f.client(id)
        .adopt_as_popup(&popup, &parent, PopupProps::default());
    f.client(id).popup(&popup).commit();
    f.roundtrip(id);
    let surface = f.client(id).popup(&popup);
    surface.attach_new_buffer();
    surface.ack_last_and_commit();
    f.double_roundtrip(id);

    assert_eq!(scales(&mut f, id, &popup), [120, 240]);
}

#[test]
fn a_menu_on_a_view_resting_zoomed_in_is_told_its_sharp_scale_and_keeps_it_while_the_view_moves() {
    let mut f = Fixture::with_config(config(MAX_4));
    let plain = add_output(&mut f, 1, 1.0);
    let zoomed = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    view(&plain, (-1920.0, -540.0), 1.0);
    view(&zoomed, (0.0, -360.0), 1.5);
    f.state().update_output_from_camera();
    let surface = window_sized(&mut f, id, "app", (-500, -150), (400, 300));
    wait(&mut f, id, 250);
    let menu = open_popup(&mut f, id, &surface, popup_at((300, 200), (600, 0)));
    let rested = scales(&mut f, id, &menu);

    view(&zoomed, (0.0, -540.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    let moving = scales(&mut f, id, &menu);
    wait(&mut f, id, 250);

    assert_eq!(
        [
            rested,
            moving,
            scales(&mut f, id, &menu),
            scales(&mut f, id, &surface)
        ],
        [
            vec![120, 240],
            vec![120, 240],
            vec![120, 240, 120],
            vec![120]
        ]
    );
}

#[test]
fn a_menu_opened_on_a_moving_view_is_told_what_its_window_holds_then_its_own_scale_at_rest() {
    let mut f = Fixture::with_config(config(MAX_4));
    let zoomed = add_output(&mut f, 1, 1.0);
    let moving = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    view(&zoomed, (0.0, -360.0), 1.5);
    view(&moving, (-1920.0, -540.0), 1.0);
    f.state().update_output_from_camera();
    let surface = window_sized(&mut f, id, "app", (100, -150), (400, 300));
    wait(&mut f, id, 250);

    view(&moving, (-2400.0, -675.0), 0.8);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    let menu = open_popup(&mut f, id, &surface, popup_at((300, 200), (-500, 0)));
    let opened = scales(&mut f, id, &menu);
    wait(&mut f, id, 250);

    assert_eq!(
        [
            opened,
            scales(&mut f, id, &menu),
            scales(&mut f, id, &surface)
        ],
        [vec![120, 240], vec![120, 240, 120], vec![120, 240]]
    );
}

#[test]
fn a_menu_shown_again_on_its_old_surface_while_the_view_moves_starts_from_its_windows_hold() {
    let mut f = Fixture::with_config(config(MAX_4));
    let plain = add_output(&mut f, 1, 1.0);
    let zoomed = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    view(&plain, (-1920.0, -540.0), 1.0);
    view(&zoomed, (0.0, -360.0), 1.5);
    f.state().update_output_from_camera();
    let surface = window_sized(&mut f, id, "app", (-500, -150), (400, 300));
    wait(&mut f, id, 250);
    let props = popup_at((300, 200), (600, 0));
    let menu = open_popup(&mut f, id, &surface, props);
    let sharp = scales(&mut f, id, &menu);

    f.client(id).drop_popup_role(&menu);
    menu.attach(None, 0, 0);
    menu.commit();
    f.double_roundtrip(id);
    view(&zoomed, (0.0, -540.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    f.client(id).adopt_as_popup(&menu, &surface, props).commit();
    f.roundtrip(id);
    let shown = f.client(id).popup(&menu);
    shown.set_size(300, 200);
    shown.attach_new_buffer();
    shown.ack_last_and_commit();
    f.double_roundtrip(id);

    assert_eq!(
        [sharp, scales(&mut f, id, &menu)],
        [vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn a_pinned_window_stays_plain_at_a_sharp_rest() {
    let (mut f, output, id) = fixture(1.0);
    let pinned = centred(&mut f, id, "pin");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    let window = window_by_app_id(&mut f, "pin").unwrap();
    f.state().pin_window(&window).unwrap();
    rest_at(&mut f, &output, id, 2.0);

    assert_eq!(scales(&mut f, id, &pinned), [120]);
}

#[test]
fn a_pinned_windows_menu_stays_plain_at_a_sharp_rest() {
    let (mut f, output, id) = fixture(1.0);
    let pinned = centred(&mut f, id, "pin");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    let window = window_by_app_id(&mut f, "pin").unwrap();
    f.state().pin_window(&window).unwrap();
    rest_at(&mut f, &output, id, 2.0);

    let menu = open_popup(&mut f, id, &pinned, popup_at((100, 50), (50, 50)));
    wait(&mut f, id, 1000);

    assert_eq!(scales(&mut f, id, &menu), [120]);
}

#[test]
fn a_fullscreen_windows_menu_is_told_plain() {
    let (mut f, output, id) = fixture(1.0);
    let video = centred(&mut f, id, "video");
    rest_at(&mut f, &output, id, 2.0);
    let menu = open_popup(&mut f, id, &video, popup_at((100, 50), (50, 50)));
    let sharp = scales(&mut f, id, &menu);

    let window = window_by_app_id(&mut f, "video").unwrap();
    f.state().enter_fullscreen(&window, Some(output.clone()));
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    assert_eq!(
        [sharp, scales(&mut f, id, &menu), scales(&mut f, id, &video)],
        [vec![120, 240], vec![120, 240, 120], vec![120, 240, 120]]
    );
}

#[test]
fn a_menu_out_of_view_is_told_plain_once_no_view_is_zoomed_in() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 1.5);
    let menu = open_popup(&mut f, id, &surface, popup_at((100, 50), (50, 50)));

    look_at(&mut f, &output, (10_000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);
    let panned_away = scales(&mut f, id, &menu);
    look_at(&mut f, &output, (10_000.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    wait(&mut f, id, 1000);

    assert_eq!(
        [
            panned_away,
            scales(&mut f, id, &menu),
            scales(&mut f, id, &surface)
        ],
        [vec![120, 240], vec![120, 240, 120], vec![120, 240, 120]]
    );
}

#[test]
fn an_x_bridge_window_stays_plain_at_a_sharp_rest_beside_a_sharp_native_one() {
    let (mut f, output, native_id) = fixture(1.0);
    let bridge_id = f.add_x_bridge_client();
    let native = window_at(&mut f, native_id, "native", (-450, -150));
    let x11 = window_at(&mut f, bridge_id, "x11", (50, -150));

    rest_at(&mut f, &output, native_id, 2.0);
    f.double_roundtrip(bridge_id);

    assert_eq!(
        [
            scales(&mut f, native_id, &native),
            scales(&mut f, bridge_id, &x11)
        ],
        [vec![120, 240], vec![120]]
    );
    assert_eq!(
        [bake_scales(&mut f, "native"), bake_scales(&mut f, "x11")],
        [(2.0, 2.0), (1.0, 1.0)]
    );
}

#[test]
fn a_window_out_of_view_keeps_its_sharp_scale_while_a_view_is_zoomed_in() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 1.5);

    look_at(&mut f, &output, (10_000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);
    let panned_away = scales(&mut f, id, &surface);
    look_at(&mut f, &output, (10_000.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 200);
    let moving = scales(&mut f, id, &surface);
    wait(&mut f, id, 50);

    assert_eq!(
        [panned_away, moving, scales(&mut f, id, &surface)],
        [vec![120, 240], vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn a_window_out_of_view_is_told_plain_when_the_zoomed_output_is_unplugged() {
    let mut f = Fixture::with_config(config(MAX_4));
    let first = add_output(&mut f, 1, 1.0);
    let second = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    let surface = window_at(&mut f, id, "app", (9800, -150));
    look_at(&mut f, &first, (0.0, 0.0), 1.0);
    look_at(&mut f, &second, (10_000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    f.remove_output(&second);
    f.double_roundtrip(id);

    assert_eq!(scales(&mut f, id, &surface), [120, 240, 120]);
}

const WIDGETS: &str = r#"
[[window_rules]]
app_id = "widget"
position = [0, 0]

[[window_rules]]
app_id = "gadget"
position = [700, 0]
"#;

fn layer(f: &mut Fixture, id: ClientId, output: &Output, namespace: &str) -> WlSurface {
    let surface = create_layer_for(f, id, output, namespace);
    layer_commit(f, id, &surface);
    show(f, id, &surface);
    surface
}

fn show_again(f: &mut Fixture, id: ClientId, surface: &WlSurface) {
    let layer = f.client(id).layer(surface);
    layer.set_configure_props(LayerConfigureProps {
        size: Some((400, 300)),
        ..Default::default()
    });
    layer.commit();
    f.double_roundtrip(id);
    show(f, id, surface);
}

#[test]
fn with_the_default_max_a_canvas_layers_scale_log_is_the_one_before_sharp_zoom() {
    let mut f = Fixture::with_config(config(WIDGETS));
    let coarse = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    f.roundtrip(id);
    view(&coarse, (-960.0, -540.0), 1.0);
    f.state().update_output_from_camera();
    let widget = layer(&mut f, id, &coarse, "widget");
    wait(&mut f, id, 1000);

    let fine = f.add_output_scaled(2, (2880, 1800), 2.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    for (output, scale) in [(&coarse, 0.5), (&fine, 0.5), (&coarse, 2.0)] {
        f.state().focused_output = Some(output.clone());
        trackpad_pinch_begin(&mut f, 3);
        trackpad_pinch_update(&mut f, scale);
        trackpad_pinch_end(&mut f);
        f.double_roundtrip(id);
        wait(&mut f, id, 1000);
    }

    trackpad_swipe(&mut f, 3, Point::from((-200.0, -100.0)), 4);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    view(&coarse, (100_000.0, 0.0), 1.0);
    view(&fine, (-720.0, -450.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    f.remove_output(&fine);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    assert_eq!(scales(&mut f, id, &widget), [120, 240, 120, 240]);
}

fn layer_fixture(scale: f64) -> (Fixture, Output, ClientId) {
    let mut f = Fixture::with_config(config(&format!("{MAX_4}{WIDGETS}")));
    let output = add_output(&mut f, 1, scale);
    let id = f.add_client();
    f.roundtrip(id);
    zoom_to(&mut f, &output, 1.0);
    (f, output, id)
}

#[test]
fn a_canvas_layer_at_a_rest_above_100_percent_is_told_the_sharp_scale() {
    let (mut f, output, id) = layer_fixture(1.0);
    let widget = layer(&mut f, id, &output, "widget");

    rest_at(&mut f, &output, id, 1.5);
    let at_150 = scales(&mut f, id, &widget);
    rest_at(&mut f, &output, id, 2.0);
    rest_at(&mut f, &output, id, 1.0);

    assert_eq!(
        [at_150, scales(&mut f, id, &widget)],
        [vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn a_zoom_out_keeps_a_canvas_layers_sharp_scale_until_it_rests() {
    let (mut f, output, id) = layer_fixture(1.0);
    let widget = layer(&mut f, id, &output, "widget");
    rest_at(&mut f, &output, id, 2.0);

    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 200);
    let moving = scales(&mut f, id, &widget);
    wait(&mut f, id, 50);

    assert_eq!(
        [moving, scales(&mut f, id, &widget)],
        [vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn a_canvas_layer_coming_into_view_while_the_zoom_moves_stays_plain_until_it_rests() {
    let (mut f, output, id) = layer_fixture(1.0);
    layer(&mut f, id, &output, "widget");
    let gadget = layer(&mut f, id, &output, "gadget");
    rest_at(&mut f, &output, id, 2.0);
    assert_eq!(
        scales(&mut f, id, &gadget),
        [120],
        "test setup bug: out of the 200% view"
    );

    zoom_to(&mut f, &output, 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 200);
    let moving = scales(&mut f, id, &gadget);
    wait(&mut f, id, 50);

    assert_eq!(
        [moving, scales(&mut f, id, &gadget)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn the_texture_limit_guards_a_canvas_layers_sharp_scale() {
    let (mut f, output, id) = layer_fixture(1.0);
    let widget = layer(&mut f, id, &output, "widget");
    f.state().set_texture_limit(600);
    rest_at(&mut f, &output, id, 2.0);
    let at_600 = scales(&mut f, id, &widget);

    f.state().set_texture_limit(900);
    f.double_roundtrip(id);

    assert_eq!(
        [at_600, scales(&mut f, id, &widget)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn a_menu_opened_on_a_canvas_layer_at_the_texture_limit_changes_nothing() {
    let (mut f, output, id) = layer_fixture(1.0);
    let widget = layer(&mut f, id, &output, "widget");
    f.state().set_texture_limit(900);
    rest_at(&mut f, &output, id, 2.0);

    let menu = map_layer_popup_with(
        &mut f,
        id,
        &widget,
        PopupProps {
            offset: (450, 150),
            ..Default::default()
        },
    );
    grow_popup(&mut f, id, &menu, (200, 100));
    assert_eq!(
        f.client(id).popup(&menu).pending_configure.pos,
        (350, 100),
        "test setup bug: the menu's place on the widget"
    );

    assert_eq!(scales(&mut f, id, &widget), [120, 240]);
}

#[test]
fn a_canvas_layer_out_of_view_keeps_its_sharp_scale_until_no_view_is_zoomed_in() {
    let (mut f, output, id) = layer_fixture(1.0);
    let widget = layer(&mut f, id, &output, "widget");
    rest_at(&mut f, &output, id, 1.5);

    look_at(&mut f, &output, (10_000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);
    let panned_away = scales(&mut f, id, &widget);
    look_at(&mut f, &output, (10_000.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    assert_eq!(
        [panned_away, scales(&mut f, id, &widget)],
        [vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn a_canvas_layer_out_of_view_is_told_plain_when_the_zoomed_output_is_unplugged() {
    let mut f = Fixture::with_config(config(&format!("{MAX_4}{WIDGETS}")));
    let zoomed = add_output(&mut f, 1, 1.0);
    let plain = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    f.roundtrip(id);
    look_at(&mut f, &zoomed, (0.0, 0.0), 1.0);
    look_at(&mut f, &plain, (-10_000.0, 0.0), 1.0);
    let widget = layer(&mut f, id, &zoomed, "widget");
    rest_at(&mut f, &zoomed, id, 1.5);
    look_at(&mut f, &zoomed, (10_000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);
    let before = scales(&mut f, id, &widget);

    f.remove_output(&zoomed);
    f.double_roundtrip(id);

    assert_eq!(
        [before, scales(&mut f, id, &widget)],
        [vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn a_hidden_canvas_layer_is_told_plain_once_no_view_is_zoomed_in_and_hears_nothing_when_shown() {
    let (mut f, output, id) = layer_fixture(1.0);
    let widget = layer(&mut f, id, &output, "widget");
    rest_at(&mut f, &output, id, 1.5);

    hide(&mut f, id, &widget);
    wait(&mut f, id, 1000);
    let hidden_zoomed = scales(&mut f, id, &widget);
    rest_at(&mut f, &output, id, 1.0);
    let hidden_plain = scales(&mut f, id, &widget);
    show_again(&mut f, id, &widget);

    assert_eq!(
        [hidden_zoomed, hidden_plain, scales(&mut f, id, &widget)],
        [vec![120, 240], vec![120, 240, 120], vec![120, 240, 120]]
    );
}

#[test]
fn a_canvas_layer_hidden_and_shown_within_one_sharp_rest_hears_nothing() {
    let (mut f, output, id) = layer_fixture(1.0);
    let widget = layer(&mut f, id, &output, "widget");
    rest_at(&mut f, &output, id, 1.5);

    hide(&mut f, id, &widget);
    wait(&mut f, id, 1000);
    show_again(&mut f, id, &widget);
    wait(&mut f, id, 1000);

    assert_eq!(scales(&mut f, id, &widget), [120, 240]);
}

#[test]
fn a_menu_reaching_onto_another_view_does_not_change_a_canvas_layers_scale() {
    let mut f = Fixture::with_config(config(&format!("{MAX_4}{WIDGETS}")));
    let zoomed = add_output(&mut f, 1, 1.0);
    let plain = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    f.roundtrip(id);
    let widget = layer(&mut f, id, &zoomed, "widget");
    assert_eq!(
        f.state().canvas_layers[0].position.map(|p| p.to_f64()),
        Some(Point::from((-200.0, -150.0))),
        "test setup bug: the widget's place"
    );
    view(&zoomed, (-1080.0, -360.0), 1.5);
    view(&plain, (100.0, -540.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    let sharp = scales(&mut f, id, &widget);

    let menu = map_layer_popup_with(
        &mut f,
        id,
        &widget,
        PopupProps {
            size: (800, 900),
            offset: (900, 450),
            ..Default::default()
        },
    );
    grow_popup(&mut f, id, &menu, (800, 900));
    assert_eq!(
        f.client(id).popup(&menu).pending_configure.pos,
        (500, 0),
        "test setup bug: the menu's place on the widget"
    );

    assert_eq!(
        [sharp, scales(&mut f, id, &widget)],
        [vec![120, 240], vec![120, 240]]
    );
}

#[test]
fn a_tie_over_a_canvas_layer_goes_to_the_output_that_tells_the_sharper_scale() {
    let mut f = Fixture::with_config(config(&format!("{MAX_4}{WIDGETS}")));
    let resting = add_output(&mut f, 1, 1.0);
    let moving = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    f.roundtrip(id);
    look_at(&mut f, &resting, (10_000.0, 0.0), 1.5);
    look_at(&mut f, &moving, (-10_000.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    let widget = layer(&mut f, id, &resting, "widget");

    look_at(&mut f, &resting, (0.0, 0.0), 1.5);
    look_at(&mut f, &moving, (0.0, 0.0), 1.5);
    f.double_roundtrip(id);

    assert_eq!(scales(&mut f, id, &widget), [120, 240]);
}

#[test]
fn a_subsurface_and_a_popup_of_a_sharp_canvas_layer_are_told_its_scale() {
    let (mut f, output, id) = layer_fixture(1.0);
    let widget = layer(&mut f, id, &output, "widget");
    let sub = f
        .client(id)
        .create_subsurface(&widget, (50, 50), (100, 100));
    f.client(id).get_fractional_scale(&sub);
    f.double_roundtrip(id);
    rest_at(&mut f, &output, id, 1.5);

    let popup = map_layer_popup_with(&mut f, id, &widget, PopupProps::default());
    f.client(id).get_fractional_scale(&popup);
    f.double_roundtrip(id);

    assert_eq!(
        [
            scales(&mut f, id, &widget),
            scales(&mut f, id, &sub),
            scales(&mut f, id, &popup)
        ],
        [vec![120, 240], vec![120, 240], vec![240]]
    );
}

#[test]
fn a_canvas_layer_not_yet_placed_is_told_its_creation_outputs_plain_scale_at_a_sharp_rest() {
    let (mut f, output, id) = layer_fixture(1.0);
    rest_at(&mut f, &output, id, 1.5);

    let widget = create_layer_for(&mut f, id, &output, "widget");
    layer_commit(&mut f, id, &widget);
    wait(&mut f, id, 1000);
    let unplaced = scales(&mut f, id, &widget);
    show(&mut f, id, &widget);

    assert_eq!(
        [unplaced, scales(&mut f, id, &widget)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn a_screen_anchored_layer_stays_plain_at_a_sharp_rest() {
    let (mut f, output, id) = layer_fixture(1.0);
    let panel = layer(&mut f, id, &output, "panel");
    assert!(
        f.state().canvas_layers.is_empty(),
        "test setup bug: no rule places the panel on the canvas"
    );

    rest_at(&mut f, &output, id, 2.0);
    wait(&mut f, id, 1000);

    assert_eq!(scales(&mut f, id, &panel), [120]);
}

#[test]
fn a_screen_anchored_layers_menu_stays_plain_at_a_sharp_rest() {
    let (mut f, output, id) = layer_fixture(1.0);
    let panel = layer(&mut f, id, &output, "panel");
    assert!(
        f.state().canvas_layers.is_empty(),
        "test setup bug: no rule places the panel on the canvas"
    );
    let menu = f
        .client(id)
        .create_layer_popup_with(&panel, PopupProps::default())
        .surface
        .clone();
    f.client(id).get_fractional_scale(&menu);
    let menu = settle_popup(&mut f, id, menu);

    rest_at(&mut f, &output, id, 2.0);
    wait(&mut f, id, 1000);

    assert_eq!(scales(&mut f, id, &menu), [120]);
}

#[test]
fn a_lock_surface_stays_plain_at_a_sharp_rest() {
    let (mut f, output, id) = fixture(1.0);
    rest_at(&mut f, &output, id, 2.0);

    f.client(id).lock_session();
    f.roundtrip(id);
    let wl_output = f.client(id).output(&output.name());
    let surface = f.client(id).create_lock_surface(&wl_output).surface.clone();
    f.client(id).get_fractional_scale(&surface);
    f.roundtrip(id);
    let lock_surface = f.client(id).lock_surface(&surface);
    let (w, h) = lock_surface.configures_received.last().unwrap().1;
    lock_surface.set_size(w, h);
    lock_surface.attach_new_buffer();
    lock_surface.ack_last_and_commit();
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    assert_eq!(scales(&mut f, id, &surface), [120]);
}

#[test]
fn a_pinch_out_to_100_percent_tells_plain_only_at_the_rest() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 2.0);

    trackpad_pinch_begin(&mut f, 3);
    trackpad_pinch_update(&mut f, 0.3);
    assert_eq!(
        f.state().zoom(),
        1.0,
        "test setup bug: a pinch stops at 100% on the way through"
    );
    f.double_roundtrip(id);
    wait(&mut f, id, 100);
    let fingers_down = scales(&mut f, id, &surface);
    trackpad_pinch_end(&mut f);
    f.double_roundtrip(id);
    wait(&mut f, id, 100);
    let just_lifted = scales(&mut f, id, &surface);
    wait(&mut f, id, 50);

    assert_eq!(
        [fingers_down, just_lifted, scales(&mut f, id, &surface)],
        [vec![120, 240], vec![120, 240], vec![120, 240, 120]]
    );
}

#[test]
fn zoom_to_fit_from_a_sharp_rest_and_back_changes_scales_only_at_each_rest() {
    let (mut f, output, id) = fixture(1.0);
    let near = centred(&mut f, id, "near");
    let far = window_at(&mut f, id, "far", (4000, -150));
    rest_at(&mut f, &output, id, 1.5);

    f.state().execute_action(&Action::ZoomToFit);
    land(&mut f, id);
    assert!(
        f.state().zoom() < 1.0,
        "test setup bug: the fit zoomed out below 100%"
    );
    let flown_out = scales(&mut f, id, &near);
    wait(&mut f, id, 250);
    let out = scales(&mut f, id, &near);

    f.state().execute_action(&Action::ZoomToFit);
    land(&mut f, id);
    assert_eq!(f.state().zoom(), 1.5, "test setup bug: back at 150%");
    let flown_back = scales(&mut f, id, &near);
    wait(&mut f, id, 250);

    assert_eq!(
        [flown_out, out, flown_back, scales(&mut f, id, &near)],
        [
            vec![120, 240],
            vec![120, 240, 120],
            vec![120, 240, 120],
            vec![120, 240, 120, 240]
        ]
    );
    assert_eq!(scales(&mut f, id, &far), [120]);
}

#[test]
fn a_window_pinned_at_a_sharp_rest_is_told_plain_and_sharp_again_when_unpinned() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 1.5);
    let window = window_by_app_id(&mut f, "app").unwrap();

    f.state().pin_window(&window).unwrap();
    f.double_roundtrip(id);
    let pinned = scales(&mut f, id, &surface);
    f.state().unpin_window(&window, false);
    f.double_roundtrip(id);

    assert_eq!(
        [pinned, scales(&mut f, id, &surface)],
        [vec![120, 240, 120], vec![120, 240, 120, 240]]
    );
}

#[test]
fn a_window_moved_between_outputs_of_different_scales_is_told_each_ones_plain_scale() {
    let mut f = Fixture::with_config(config(MAX_4));
    let coarse = add_output(&mut f, 1, 1.0);
    let fine = add_output(&mut f, 2, 3.0);
    let id = f.add_client();
    let surface = centred(&mut f, id, "app");
    look_at(&mut f, &coarse, (0.0, 0.0), 1.5);
    look_at(&mut f, &fine, (10_000.0, 0.0), 1.0);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    place(&mut f, "app", (9800, -150));
    f.double_roundtrip(id);

    look_at(&mut f, &coarse, (0.0, 0.0), 1.2);
    place(&mut f, "app", (-200, -150));
    f.double_roundtrip(id);
    wait(&mut f, id, 100);
    let moving = scales(&mut f, id, &surface);
    wait(&mut f, id, 150);

    assert_eq!(
        [moving, scales(&mut f, id, &surface)],
        [
            vec![360, 120, 240, 360, 120],
            vec![360, 120, 240, 360, 120, 240]
        ]
    );
}

#[test]
fn a_scale_object_bound_after_the_window_was_sharpened_hears_the_sharp_scale_once() {
    let (mut f, output, id) = fixture(1.0);
    let surface = map_window(&mut f, id, "app", (400, 300));
    place(&mut f, "app", (-200, -150));
    rest_at(&mut f, &output, id, 1.5);

    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);
    let bound = scales(&mut f, id, &surface);
    rest_at(&mut f, &output, id, 1.0);

    assert_eq!(
        [bound, scales(&mut f, id, &surface)],
        [vec![240], vec![240, 120]]
    );
}

#[test]
fn a_subsurface_created_at_a_sharp_rest_ends_on_the_sharp_scale() {
    let (mut f, output, id) = fixture(1.0);
    let parent = centred(&mut f, id, "app");
    rest_at(&mut f, &output, id, 1.5);

    let sub = f
        .client(id)
        .create_subsurface(&parent, (50, 50), (100, 100));
    f.client(id).get_fractional_scale(&sub);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);

    assert_eq!(scales(&mut f, id, &sub), [120, 240]);
}

#[test]
fn the_only_output_unplugged_and_replugged_tells_windows_in_and_out_of_view_nothing() {
    let (mut f, output, id) = fixture(1.0);
    let shown = centred(&mut f, id, "shown");
    let away = window_at(&mut f, id, "away", (500, -150));
    rest_at(&mut f, &output, id, 1.5);
    place(&mut f, "away", (10_000, 0));
    f.double_roundtrip(id);
    let logs = |f: &mut Fixture| [scales(f, id, &shown), scales(f, id, &away)];
    let before = logs(&mut f);

    f.remove_output(&output);
    wait(&mut f, id, 1000);
    let unplugged = logs(&mut f);
    f.hotplug_output(1, (1920, 1080));
    f.double_roundtrip(id);
    wait(&mut f, id, 1000);

    assert_eq!(
        [before, unplugged, logs(&mut f)],
        [
            [vec![120, 240], vec![120, 240]],
            [vec![120, 240], vec![120, 240]],
            [vec![120, 240], vec![120, 240]]
        ]
    );
}

#[test]
fn a_window_resized_across_the_texture_limit_at_a_sharp_rest_changes_step() {
    let (mut f, output, id) = fixture(2.0);
    let surface = window_sized(&mut f, id, "wide", (-500, -150), (1000, 300));
    f.state().set_texture_limit(3000);
    rest_at(&mut f, &output, id, 2.0);
    let resize = |f: &mut Fixture, width: u16| {
        let window = f.client(id).window(&surface);
        window.set_size(width, 300);
        window.attach_new_buffer();
        window.commit();
        f.double_roundtrip(id);
    };

    resize(&mut f, 1600);
    let grown = scales(&mut f, id, &surface);
    resize(&mut f, 1000);

    assert_eq!(
        [grown, scales(&mut f, id, &surface)],
        [vec![240, 360, 240], vec![240, 360, 240, 360]]
    );
}

#[test]
fn a_session_lock_during_a_pinch_takes_the_hand_off_the_zoom() {
    let (mut f, output, id) = fixture(1.0);
    let surface = centred(&mut f, id, "app");
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    trackpad_pinch_begin(&mut f, 3);
    trackpad_pinch_update(&mut f, 1.5);
    f.double_roundtrip(id);

    f.client(id).lock_session();
    f.roundtrip(id);
    wait(&mut f, id, 300);

    assert_eq!(scales(&mut f, id, &surface), [120, 240]);
}

fn bar_densities(f: &mut Fixture) -> (i32, i32) {
    let state = f.state();
    (state.canvas_decoration_scale, state.decoration_scale)
}

#[test]
fn canvas_bars_are_as_dense_as_a_sharp_rest_and_the_plain_density_stays() {
    let (mut f, output, id) = fixture(1.0);
    rest_at(&mut f, &output, id, 1.5);
    let sharp = bar_densities(&mut f);
    rest_at(&mut f, &output, id, 1.0);

    assert_eq!([sharp, bar_densities(&mut f)], [(2, 1), (1, 1)]);
}

#[test]
fn with_every_factor_at_1_canvas_bars_are_as_dense_as_plain_ones() {
    for scale in [1.0, 1.05, 1.5, 2.05] {
        let (mut f, output, id) = fixture(scale);
        rest_at(&mut f, &output, id, 0.5);
        let zoomed_out = bar_densities(&mut f);
        rest_at(&mut f, &output, id, 1.0);

        let plain = scale.ceil() as i32;
        assert_eq!(
            [zoomed_out, bar_densities(&mut f)],
            [(plain, plain); 2],
            "at {scale}x"
        );
    }
}

fn a_rest_marks_a_redraw(f: &mut Fixture, output: &Output, id: ClientId, zoom: f64) -> bool {
    zoom_to(f, output, zoom);
    f.double_roundtrip(id);
    f.state().redraws_needed.clear();
    wait(f, id, 250);
    !f.state().redraws_needed.is_empty()
}

#[test]
fn a_rest_that_changes_the_bars_density_marks_a_redraw_and_one_that_keeps_it_does_not() {
    let (mut f, output, id) = fixture(1.0);
    f.state().active_outputs.insert(output.clone());

    let marked = [1.5, 1.7, 1.0].map(|zoom| a_rest_marks_a_redraw(&mut f, &output, id, zoom));

    assert_eq!(marked, [true, false, true]);
}

#[test]
fn with_the_default_max_no_rest_marks_a_redraw() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(output.clone());
    let id = f.add_client();

    let marked = [0.5, 0.3, 1.0].map(|zoom| a_rest_marks_a_redraw(&mut f, &output, id, zoom));

    assert_eq!(marked, [false; 3]);
}

#[test]
fn a_fullscreen_ending_on_a_sharp_view_makes_canvas_bars_sharp_and_redraws_them() {
    let (mut f, output, id) = fixture(1.0);
    f.state().active_outputs.insert(output.clone());
    window_at(&mut f, id, "video", (-450, -250));
    rest_at(&mut f, &output, id, 1.5);
    let video = window_by_app_id(&mut f, "video").unwrap();
    f.state().enter_fullscreen(&video, Some(output.clone()));
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    f.state().execute_action(&Action::HomeToggle);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    let home = bar_densities(&mut f);
    f.state().execute_action(&Action::HomeToggle);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    assert!(
        f.state().is_fullscreen(),
        "test setup bug: back in fullscreen"
    );

    f.state().redraws_needed.clear();
    f.state().exit_fullscreen_on(&output);
    let marked = f.state().redraws_needed.contains(&output);

    assert_eq!([home, bar_densities(&mut f)], [(1, 1), (2, 1)], "densities");
    assert!(marked, "the exit marks a redraw");
}

#[test]
fn a_stand_in_name_is_drawn_at_3_and_4_at_150_and_200_percent_on_a_scale_2_output() {
    let (mut f, output, id) = fixture(2.0);
    let sid = f.state().insert_suspended_for_test(
        1,
        (-200, -150),
        Size::from((400, 300)),
        "kitty",
        "Kitty Terminal",
    );

    let mut drawn = Vec::new();
    for zoom in [1.5, 2.0] {
        rest_at(&mut f, &output, id, zoom);
        let (.., scale, _, _) = f
            .state()
            .build_suspended_chrome_for_test(sid, false, true)
            .unwrap();
        drawn.push(scale);
    }

    assert_eq!(drawn, [3, 4]);
    f.state().dismiss_suspended(sid);
}

const SSD_MAX_4: &str = "[zoom]\n\
    max = 4\n\
    \n\
    [background]\n\
    type = \"none\"\n\
    \n\
    [[window_rules]]\n\
    app_id = \"ssd\"\n\
    decoration = \"server\"\n\
    \n\
    [[window_rules]]\n\
    app_id = \"pin\"\n\
    decoration = \"server\"\n";

const SSD: &str = "[background]\n\
    type = \"none\"\n\
    \n\
    [[window_rules]]\n\
    app_id = \"ssd\"\n\
    decoration = \"server\"\n";

fn drawn_fixture(toml: &str) -> Option<(Fixture, Output, ClientId)> {
    let renderer = gl::surfaceless_renderer("sharp bars")?;
    let mut f = Fixture::with_config(config(toml));
    let output = add_output(&mut f, 1, 1.0);
    gl::install(&mut f, renderer);
    wait_for_fonts();
    let id = f.add_client();
    Some((f, output, id))
}

fn draw(f: &mut Fixture, output: &Output) {
    let mut backend = f.state().backend.take().expect("renderer installed");
    crate::render::compose_frame(f.state(), backend.renderer(), output, Vec::new());
    f.state().backend = Some(backend);
}

fn picture_id(
    f: &mut Fixture,
    buffer: &smithay::backend::renderer::element::memory::MemoryRenderBuffer,
) -> Id {
    let mut backend = f.state().backend.take().expect("renderer installed");
    let picture = MemoryRenderBufferRenderElement::<GlesRenderer>::from_buffer(
        backend.renderer(),
        (0.0, 0.0),
        buffer,
        None,
        None,
        None,
        Kind::Unspecified,
    )
    .unwrap();
    f.state().backend = Some(backend);
    picture.id().clone()
}

fn bar(f: &mut Fixture, key: &DecorationKey) -> (i32, Id) {
    let deco = &f.state().decorations[key];
    let (scale, buffer) = (deco.scale, deco.title_bar.clone());
    (scale, picture_id(f, &buffer))
}

fn bar_key(f: &mut Fixture, app_id: &str) -> DecorationKey {
    let window = window_by_app_id(f, app_id).unwrap();
    DecorationKey::from(window.wl_surface().unwrap().id())
}

fn teardown_drawn(mut f: Fixture, output: &Output, sid: crate::state::SuspendedId) {
    f.state().render.remove_output(&output.name());
    gl::uninstall(&mut f);
    f.state().dismiss_suspended(sid);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn canvas_bars_are_redrawn_once_at_each_rest_that_changes_their_density() {
    let _gl = gl::lock();
    let Some((mut f, output, id)) = drawn_fixture(SSD_MAX_4) else {
        return;
    };
    window_sized(&mut f, id, "ssd", (-450, -250), (400, 300));
    window_sized(&mut f, id, "pin", (500, 250), (300, 200));
    zoom_to(&mut f, &output, 1.0);
    f.double_roundtrip(id);
    let pin = window_by_app_id(&mut f, "pin").unwrap();
    f.state().pin_window(&pin).unwrap();
    let sid = f.state().insert_suspended_for_test(
        1,
        (50, -100),
        Size::from((300, 200)),
        "kitty",
        "kitty",
    );
    let keys = [
        bar_key(&mut f, "ssd"),
        DecorationKey::from(sid),
        bar_key(&mut f, "pin"),
    ];
    let bars = |f: &mut Fixture| {
        draw(f, &output);
        keys.iter().map(|key| bar(f, key)).collect::<Vec<_>>()
    };
    let scales_of = |bars: &[(i32, Id)]| bars.iter().map(|b| b.0).collect::<Vec<_>>();
    let redrawn = |before: &[(i32, Id)], after: &[(i32, Id)]| {
        before
            .iter()
            .zip(after)
            .map(|(a, b)| a.1 != b.1)
            .collect::<Vec<_>>()
    };

    let plain = bars(&mut f);
    rest_at(&mut f, &output, id, 1.5);
    let sharp = bars(&mut f);
    let next_frame = bars(&mut f);
    rest_at(&mut f, &output, id, 2.0);
    let sharper = bars(&mut f);
    rest_at(&mut f, &output, id, 1.0);
    let back = bars(&mut f);

    assert_eq!(
        [&plain, &sharp, &sharper, &back].map(|b| scales_of(b)),
        [vec![1, 1, 1], vec![2, 2, 1], vec![2, 2, 1], vec![1, 1, 1]]
    );
    assert_eq!(
        [
            redrawn(&plain, &sharp),
            redrawn(&sharp, &next_frame),
            redrawn(&next_frame, &sharper),
            redrawn(&sharper, &back),
        ],
        [
            vec![true, true, false],
            vec![false; 3],
            vec![false; 3],
            vec![true, true, false],
        ]
    );
    teardown_drawn(f, &output, sid);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn with_the_default_max_no_bar_is_redrawn_through_zoom_outs_and_back() {
    let _gl = gl::lock();
    let Some((mut f, output, id)) = drawn_fixture(SSD) else {
        return;
    };
    window_sized(&mut f, id, "ssd", (-450, -250), (400, 300));
    let sid = f.state().insert_suspended_for_test(
        1,
        (50, -100),
        Size::from((300, 200)),
        "kitty",
        "kitty",
    );
    let window_bar = bar_key(&mut f, "ssd");
    let stand_in_bar = DecorationKey::from(sid);
    let drawn = |f: &mut Fixture| {
        draw(f, &output);
        let s = f.state().find_suspended(sid).unwrap();
        let (label_key, label) = {
            let chrome = s.chrome.borrow();
            (chrome.label_key, chrome.label.clone())
        };
        (
            bar_densities(f),
            bar(f, &window_bar),
            bar(f, &stand_in_bar),
            label_key,
            label.map(|label| picture_id(f, &label)),
        )
    };

    rest_at(&mut f, &output, id, 1.0);
    let before = drawn(&mut f);
    let mut after = Vec::new();
    for zoom in [0.5, 0.3, 1.0] {
        rest_at(&mut f, &output, id, zoom);
        after.push(drawn(&mut f));
    }

    assert_eq!(after, vec![before.clone(); 3]);
    teardown_drawn(f, &output, sid);
}

fn label(f: &mut Fixture, sid: crate::state::SuspendedId) -> (i32, Id) {
    let s = f.state().find_suspended(sid).unwrap();
    let (key, buffer) = {
        let chrome = s.chrome.borrow();
        (chrome.label_key.unwrap(), chrome.label.clone().unwrap())
    };
    (key.2, picture_id(f, &buffer))
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn a_bar_too_wide_for_the_texture_limit_at_the_canvas_density_is_drawn_at_the_plain_one() {
    let _gl = gl::lock();
    let Some((mut f, output, id)) = drawn_fixture(SSD_MAX_4) else {
        return;
    };
    f.state().set_texture_limit(8192);
    window_sized(&mut f, id, "ssd", (-2500, -150), (5000, 300));
    window_sized(&mut f, id, "pin", (-1500, 200), (3000, 300));
    let keys = [bar_key(&mut f, "ssd"), bar_key(&mut f, "pin")];
    rest_at(&mut f, &output, id, 2.0);

    draw(&mut f, &output);
    let drawn: Vec<_> = keys.iter().map(|key| bar(&mut f, key)).collect();
    draw(&mut f, &output);
    let next_frame: Vec<_> = keys.iter().map(|key| bar(&mut f, key)).collect();

    assert_eq!(drawn.iter().map(|b| b.0).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(next_frame, drawn);
    f.state().render.remove_output(&output.name());
    gl::uninstall(&mut f);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn a_stand_in_too_wide_for_the_texture_limit_at_the_canvas_density_has_its_label_and_bar_drawn_at_the_plain_one()
 {
    if !super::relaunch_line::fonts_loaded() {
        return;
    }
    let _gl = gl::lock();
    let Some((mut f, output, id)) = drawn_fixture(SSD_MAX_4) else {
        return;
    };
    f.state().set_texture_limit(8192);
    let wide = f.state().insert_suspended_for_test(
        1,
        (-2100, -400),
        Size::from((4200, 200)),
        "kitty",
        "kitty",
    );
    let narrow = f.state().insert_suspended_for_test(
        2,
        (-1000, 200),
        Size::from((2000, 200)),
        "foot",
        "foot",
    );
    rest_at(&mut f, &output, id, 2.0);

    draw(&mut f, &output);
    let drawn: Vec<_> = [wide, narrow]
        .into_iter()
        .map(|sid| (label(&mut f, sid), bar(&mut f, &DecorationKey::from(sid))))
        .collect();
    draw(&mut f, &output);
    let next_frame: Vec<_> = [wide, narrow]
        .into_iter()
        .map(|sid| (label(&mut f, sid), bar(&mut f, &DecorationKey::from(sid))))
        .collect();

    assert_eq!(
        drawn.iter().map(|(l, b)| (l.0, b.0)).collect::<Vec<_>>(),
        [(1, 1), (2, 2)]
    );
    assert_eq!(next_frame, drawn);
    f.state().render.remove_output(&output.name());
    gl::uninstall(&mut f);
    f.state().dismiss_suspended(wide);
    f.state().dismiss_suspended(narrow);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn two_outputs_drawing_one_bar_in_turn_redraw_it_once_when_a_rest_changes_its_density() {
    let _gl = gl::lock();
    let Some((mut f, zoomed, id)) = drawn_fixture(SSD_MAX_4) else {
        return;
    };
    let other = add_output(&mut f, 2, 1.0);
    window_sized(&mut f, id, "ssd", (-200, -150), (400, 300));
    look_at(&mut f, &other, (0.0, 0.0), 1.0);
    let key = bar_key(&mut f, "ssd");
    let both = |f: &mut Fixture| {
        [&zoomed, &other, &zoomed, &other].map(|output| {
            draw(f, output);
            bar(f, &key)
        })
    };

    let plain = both(&mut f);
    rest_at(&mut f, &zoomed, id, 2.0);
    let sharp = both(&mut f);

    let scales_of = |bars: &[(i32, Id)]| bars.iter().map(|b| b.0).collect::<Vec<_>>();
    let same_picture = |bars: &[(i32, Id)]| bars.iter().all(|b| b.1 == bars[0].1);
    assert_eq!([scales_of(&plain), scales_of(&sharp)], [[1; 4], [2; 4]]);
    assert!(same_picture(&plain) && same_picture(&sharp));
    assert_ne!(plain[0].1, sharp[0].1);
    f.state().render.remove_output(&zoomed.name());
    f.state().render.remove_output(&other.name());
    gl::uninstall(&mut f);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn a_stand_ins_label_is_redrawn_once_when_a_rest_changes_the_density() {
    if !super::relaunch_line::fonts_loaded() {
        return;
    }
    let _gl = gl::lock();
    let Some((mut f, output, id)) = drawn_fixture(SSD_MAX_4) else {
        return;
    };
    let sid = f.state().insert_suspended_for_test(
        1,
        (-200, -100),
        Size::from((400, 200)),
        "kitty",
        "kitty",
    );
    draw(&mut f, &output);
    let plain = label(&mut f, sid);
    rest_at(&mut f, &output, id, 1.5);
    draw(&mut f, &output);
    let sharp = label(&mut f, sid);
    draw(&mut f, &output);
    let next_frame = label(&mut f, sid);

    assert_eq!([plain.0, sharp.0, next_frame.0], [1, 2, 2]);
    assert_ne!(plain.1, sharp.1);
    assert_eq!(sharp, next_frame);
    teardown_drawn(f, &output, sid);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn a_capture_at_a_sharp_rest_redraws_no_stand_in_bar_and_no_label() {
    if !super::relaunch_line::fonts_loaded() {
        return;
    }
    let _gl = gl::lock();
    let Some((mut f, output, id)) = drawn_fixture(SSD_MAX_4) else {
        return;
    };
    let sid = f.state().insert_suspended_for_test(
        1,
        (50, -100),
        Size::from((300, 200)),
        "kitty",
        "kitty",
    );
    let stand_in_bar = DecorationKey::from(sid);
    rest_at(&mut f, &output, id, 1.5);
    draw(&mut f, &output);
    let drawn = |f: &mut Fixture| (bar(f, &stand_in_bar), label(f, sid));
    let frame = drawn(&mut f);

    let temp = super::real::TempDir::new();
    let mut backend = f.state().backend.take().expect("renderer installed");
    let captured = crate::render::capture_region_to_png(
        f.state(),
        backend.renderer(),
        asciiwm::canvas::CanvasRect::new((-500, -300).into(), (1000, 600).into()),
        1.0,
        false,
        None,
        &temp.path().join("capture.png"),
    );
    f.state().backend = Some(backend);
    captured.unwrap();

    assert_eq!(frame.0.0, 2);
    assert_eq!(drawn(&mut f), frame);
    teardown_drawn(f, &output, sid);
}

#[test]
fn the_canvas_density_drops_to_the_plain_one_when_the_zoomed_in_output_is_unplugged() {
    let mut f = Fixture::with_config(config(MAX_4));
    let first = add_output(&mut f, 1, 1.0);
    let second = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    look_at(&mut f, &first, (0.0, 0.0), 1.0);
    look_at(&mut f, &second, (0.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    let both = bar_densities(&mut f);

    f.remove_output(&second);
    f.double_roundtrip(id);

    assert_eq!([both, bar_densities(&mut f)], [(2, 1), (1, 1)]);
}

#[test]
fn an_output_connected_with_a_restored_zoom_above_100_percent_makes_the_canvas_density_sharp_at_once()
 {
    let mut f = Fixture::with_config(config(MAX_4));
    let first = add_output(&mut f, 1, 1.0);
    let second = add_output(&mut f, 2, 1.0);
    let id = f.add_client();
    look_at(&mut f, &first, (0.0, 0.0), 1.0);
    look_at(&mut f, &second, (5000.0, 0.0), 1.5);
    f.double_roundtrip(id);
    wait(&mut f, id, 250);
    f.remove_output(&second);
    f.double_roundtrip(id);
    let unplugged = bar_densities(&mut f);

    f.hotplug_output(2, (1920, 1080));

    assert_eq!([unplugged, bar_densities(&mut f)], [(1, 1), (2, 1)]);
}
