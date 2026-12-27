use smithay::output::Output;
use smithay::utils::Point;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;

use super::client::{ClientId, LayerConfigureProps, PopupProps};
use super::layer_hide_focus::{hide, show};
use super::zoomed_membership::view;
use super::{Fixture, config};

const WIDGET_AT_ORIGIN: &str = r#"
[[window_rules]]
app_id = "widget"
position = [0, 0]

[[window_rules]]
app_id = "gadget"
position = [0, 0]
"#;

const AWAY: (f64, f64) = (100_000.0, 0.0);

fn two_outputs() -> (Fixture, Output, Output, ClientId) {
    let mut f = Fixture::with_config(config(WIDGET_AT_ORIGIN));
    let coarse = f.add_output_scaled(1, (1920, 1080), 1.0);
    let fine = f.add_output_scaled(2, (2880, 1800), 2.0);
    let id = f.add_client();
    f.roundtrip(id);
    (f, coarse, fine, id)
}

fn views(f: &mut Fixture, cameras: [(&Output, (f64, f64)); 2]) {
    for (output, camera) in cameras {
        view(output, camera, 1.0);
    }
    f.state().update_output_from_camera();
}

pub(super) fn create_layer_for(
    f: &mut Fixture,
    id: ClientId,
    output: &Output,
    layer_namespace: &str,
) -> WlSurface {
    let wl_output = f.client(id).output(&output.name());
    let layer = f
        .client(id)
        .create_layer(Some(&wl_output), Layer::Overlay, layer_namespace);
    let surface = layer.surface.clone();
    layer.set_configure_props(LayerConfigureProps {
        size: Some((400, 300)),
        ..Default::default()
    });
    f.client(id).get_fractional_scale(&surface);
    f.double_roundtrip(id);
    surface
}

pub(super) fn commit(f: &mut Fixture, id: ClientId, surface: &WlSurface) {
    f.client(id).layer(surface).commit();
    f.double_roundtrip(id);
}

fn commit_new_buffer(f: &mut Fixture, id: ClientId, surface: &WlSurface) {
    let layer = f.client(id).layer(surface);
    layer.attach_new_buffer();
    layer.commit();
    f.double_roundtrip(id);
}

fn shown_widget(f: &mut Fixture, id: ClientId, output: &Output) -> WlSurface {
    let surface = create_layer_for(f, id, output, "widget");
    commit(f, id, &surface);
    show(f, id, &surface);
    assert_eq!(
        f.state()
            .canvas_layers
            .iter()
            .map(|cl| cl.position.map(|p| p.to_f64()))
            .collect::<Vec<_>>(),
        [Some(Point::from((-200.0, -150.0)))],
        "test setup bug: the rule places the widget on the canvas"
    );
    surface
}

fn logs(f: &mut Fixture, id: ClientId, surface: &WlSurface) -> (Vec<(String, bool)>, Vec<u32>) {
    let client = f.client(id);
    (
        client.output_events_of(surface),
        client.preferred_scales_for(surface),
    )
}

#[test]
fn a_canvas_layer_shown_mostly_on_a_second_output_is_entered_on_both_and_told_its_scale() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(&mut f, [(&coarse, (-960.0, -540.0)), (&fine, AWAY)]);
    let surface = shown_widget(&mut f, id, &coarse);
    assert_eq!(
        logs(&mut f, id, &surface),
        (vec![(coarse.name(), true)], vec![120]),
        "test setup bug: the widget is shown on the coarse output alone"
    );

    views(
        &mut f,
        [(&coarse, (100.0, -540.0)), (&fine, (-1340.0, -450.0))],
    );
    f.double_roundtrip(id);

    assert_eq!(
        logs(&mut f, id, &surface),
        (
            vec![(coarse.name(), true), (fine.name(), true)],
            vec![120, 240]
        )
    );
}

#[test]
fn a_canvas_layers_popup_is_entered_on_an_output_that_shows_only_the_popup() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(
        &mut f,
        [(&coarse, (-200.0, -540.0)), (&fine, (-1640.0, -650.0))],
    );
    let surface = shown_widget(&mut f, id, &coarse);
    assert_eq!(
        logs(&mut f, id, &surface),
        (vec![(coarse.name(), true)], vec![120]),
        "test setup bug: the widget is shown on the coarse output alone"
    );

    let popup = f
        .client(id)
        .create_layer_popup_with(&surface, PopupProps::default())
        .surface
        .clone();
    f.client(id).popup(&popup).commit();
    f.roundtrip(id);
    let mapped = f.client(id).popup(&popup);
    mapped.set_size(200, 100);
    mapped.attach_new_buffer();
    mapped.ack_last_and_commit();
    f.double_roundtrip(id);
    assert_eq!(
        f.client(id).popup(&popup).pending_configure.pos,
        (-100, -50),
        "test setup bug: the popup's place on the widget"
    );

    assert_eq!(
        [
            f.client(id).output_events_of(&surface),
            f.client(id).output_events_of(&popup)
        ],
        [
            vec![(coarse.name(), true)],
            vec![(coarse.name(), true), (fine.name(), true)]
        ]
    );

    f.client(id).popup(&popup).destroy();
    f.double_roundtrip(id);
}

#[test]
fn a_canvas_layers_popup_on_another_output_is_told_that_outputs_scale() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(
        &mut f,
        [(&coarse, (-200.0, -540.0)), (&fine, (-1640.0, -650.0))],
    );
    let surface = shown_widget(&mut f, id, &coarse);

    let popup = f
        .client(id)
        .create_layer_popup_with(
            &surface,
            PopupProps {
                offset: (-200, 50),
                ..Default::default()
            },
        )
        .surface
        .clone();
    f.client(id).get_fractional_scale(&popup);
    f.client(id).popup(&popup).commit();
    f.roundtrip(id);
    let mapped = f.client(id).popup(&popup);
    mapped.set_size(200, 100);
    mapped.attach_new_buffer();
    mapped.ack_last_and_commit();
    f.double_roundtrip(id);
    assert_eq!(
        f.client(id).popup(&popup).pending_configure.pos,
        (-300, 0),
        "test setup bug: the popup's place on the widget"
    );

    assert_eq!(
        [logs(&mut f, id, &surface).1, logs(&mut f, id, &popup).1],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn a_canvas_layer_first_shown_only_on_another_output_leaves_the_output_it_was_created_for() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(&mut f, [(&coarse, AWAY), (&fine, (-720.0, -450.0))]);
    let surface = create_layer_for(&mut f, id, &coarse, "widget");
    commit(&mut f, id, &surface);
    assert_eq!(
        logs(&mut f, id, &surface),
        (vec![(coarse.name(), true)], vec![120]),
        "test setup bug: created for the coarse output, the widget is entered there"
    );

    show(&mut f, id, &surface);

    assert_eq!(
        logs(&mut f, id, &surface),
        (
            vec![
                (coarse.name(), true),
                (fine.name(), true),
                (coarse.name(), false)
            ],
            vec![120, 240]
        )
    );
}

#[test]
fn a_canvas_layer_whose_first_output_is_unplugged_takes_the_remaining_scale_and_no_more_from_commits()
 {
    let (mut f, coarse, fine, id) = two_outputs();
    views(
        &mut f,
        [(&coarse, (-960.0, -540.0)), (&fine, (100.0, -450.0))],
    );
    let surface = shown_widget(&mut f, id, &coarse);
    assert_eq!(
        logs(&mut f, id, &surface),
        (vec![(coarse.name(), true), (fine.name(), true)], vec![120]),
        "test setup bug: shown on both, the widget takes the coarse output's scale"
    );

    f.remove_output(&coarse);
    f.double_roundtrip(id);
    let unplugged = (
        vec![
            (coarse.name(), true),
            (fine.name(), true),
            (coarse.name(), false),
        ],
        vec![120, 240],
    );
    assert_eq!(logs(&mut f, id, &surface), unplugged);

    commit_new_buffer(&mut f, id, &surface);
    assert_eq!(logs(&mut f, id, &surface), unplugged);
}

#[test]
fn a_canvas_layer_panned_off_every_screen_is_left_everywhere_and_keeps_its_scale() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(
        &mut f,
        [(&coarse, (100.0, -540.0)), (&fine, (-1340.0, -450.0))],
    );
    let surface = shown_widget(&mut f, id, &coarse);
    assert_eq!(
        logs(&mut f, id, &surface),
        (
            vec![(coarse.name(), true), (fine.name(), true)],
            vec![120, 240]
        ),
        "test setup bug: shown on both, the widget takes the fine output's scale"
    );

    views(&mut f, [(&coarse, AWAY), (&fine, AWAY)]);
    f.double_roundtrip(id);

    assert_eq!(
        logs(&mut f, id, &surface),
        (
            vec![
                (coarse.name(), true),
                (fine.name(), true),
                (coarse.name(), false),
                (fine.name(), false)
            ],
            vec![120, 240]
        )
    );
}

#[test]
fn a_hidden_canvas_layer_keeps_its_outputs_and_its_scale() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(
        &mut f,
        [(&coarse, (100.0, -540.0)), (&fine, (-1340.0, -450.0))],
    );
    let surface = shown_widget(&mut f, id, &coarse);
    let shown = (
        vec![(coarse.name(), true), (fine.name(), true)],
        vec![120, 240],
    );
    assert_eq!(
        logs(&mut f, id, &surface),
        shown,
        "test setup bug: shown on both, the widget takes the fine output's scale"
    );

    hide(&mut f, id, &surface);

    assert_eq!(logs(&mut f, id, &surface), shown);
}

#[test]
fn before_its_first_sized_commit_a_canvas_layer_stays_on_its_creation_output_and_is_told_its_scale()
{
    let (mut f, coarse, fine, id) = two_outputs();
    views(
        &mut f,
        [(&coarse, (-960.0, -540.0)), (&fine, (-720.0, -450.0))],
    );
    let surface = create_layer_for(&mut f, id, &fine, "widget");
    assert_eq!(
        f.state()
            .canvas_layers
            .iter()
            .map(|cl| (cl.output.name(), cl.position))
            .collect::<Vec<_>>(),
        [(fine.name(), None)],
        "test setup bug: a canvas layer created for the fine output, not placed yet"
    );

    commit(&mut f, id, &surface);

    assert_eq!(
        logs(&mut f, id, &surface),
        (vec![(fine.name(), true)], vec![120, 240])
    );
}

#[test]
fn a_placed_canvas_layers_commit_tells_it_no_scale() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(&mut f, [(&coarse, AWAY), (&fine, (-720.0, -450.0))]);
    let surface = shown_widget(&mut f, id, &coarse);
    assert_eq!(
        f.client(id).preferred_scales_for(&surface),
        [120, 240],
        "test setup bug: shown on the fine output alone, the widget takes its scale"
    );

    commit_new_buffer(&mut f, id, &surface);

    assert_eq!(f.client(id).preferred_scales_for(&surface), [120, 240]);
}

#[test]
fn a_screen_anchored_layer_stays_on_its_output_whatever_the_views_show() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(&mut f, [(&coarse, (-960.0, -540.0)), (&fine, AWAY)]);
    let surface = create_layer_for(&mut f, id, &fine, "panel");
    commit(&mut f, id, &surface);
    show(&mut f, id, &surface);
    assert!(
        f.state().canvas_layers.is_empty(),
        "test setup bug: no rule places the panel on the canvas"
    );
    let on_fine = (vec![(fine.name(), true)], vec![120, 240]);
    assert_eq!(
        logs(&mut f, id, &surface),
        on_fine,
        "test setup bug: anchored to the fine output, the panel is entered there"
    );

    views(&mut f, [(&coarse, AWAY), (&fine, (-720.0, -450.0))]);
    f.double_roundtrip(id);

    assert_eq!(logs(&mut f, id, &surface), on_fine);
}

#[test]
fn a_canvas_layer_in_the_far_part_of_a_zoomed_out_view_is_entered_and_told_its_scale() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(&mut f, [(&coarse, (-960.0, -540.0)), (&fine, AWAY)]);
    let surface = shown_widget(&mut f, id, &coarse);
    assert_eq!(
        logs(&mut f, id, &surface),
        (vec![(coarse.name(), true)], vec![120]),
        "test setup bug: the widget is shown on the coarse output alone"
    );

    view(&coarse, AWAY, 1.0);
    view(&fine, (-2000.0, -1200.0), 0.5);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        logs(&mut f, id, &surface),
        (
            vec![
                (coarse.name(), true),
                (fine.name(), true),
                (coarse.name(), false)
            ],
            vec![120, 240]
        )
    );
}

#[test]
fn an_overview_does_not_win_a_canvas_layer_from_the_output_showing_most_of_it_at_full_size() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(&mut f, [(&coarse, AWAY), (&fine, (-720.0, -450.0))]);
    let surface = shown_widget(&mut f, id, &fine);
    assert_eq!(
        logs(&mut f, id, &surface),
        (vec![(fine.name(), true)], vec![120, 240]),
        "test setup bug: the widget is shown on the fine output alone"
    );

    view(&fine, (-2000.0, -1500.0), 0.25);
    view(&coarse, (0.0, -540.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(
        logs(&mut f, id, &surface),
        (
            vec![(fine.name(), true), (coarse.name(), true)],
            vec![120, 240, 120]
        )
    );
}

#[test]
fn a_subsurface_added_to_an_entered_canvas_layer_is_entered() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(&mut f, [(&coarse, (-960.0, -540.0)), (&fine, AWAY)]);
    let surface = shown_widget(&mut f, id, &coarse);
    assert_eq!(
        f.client(id).output_events_of(&surface),
        [(coarse.name(), true)],
        "test setup bug: the widget is entered on the coarse output"
    );

    let sub = f
        .client(id)
        .create_subsurface(&surface, (50, 50), (100, 100));
    f.double_roundtrip(id);

    assert_eq!(f.client(id).output_events_of(&sub), [(coarse.name(), true)]);
}

#[test]
fn destroying_a_canvas_layer_entered_on_two_outputs_leaves_another_one_working() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(
        &mut f,
        [(&coarse, (100.0, -540.0)), (&fine, (-1340.0, -450.0))],
    );
    let doomed = shown_widget(&mut f, id, &coarse);
    let survivor = create_layer_for(&mut f, id, &coarse, "gadget");
    commit(&mut f, id, &survivor);
    show(&mut f, id, &survivor);
    assert_eq!(
        (
            f.client(id).outputs_of(&doomed),
            f.client(id).outputs_of(&survivor)
        ),
        (
            vec![coarse.name(), fine.name()],
            vec![coarse.name(), fine.name()]
        ),
        "test setup bug: both widgets are shown on both outputs"
    );

    f.client(id).layer(&doomed).layer_surface.destroy();
    f.client(id).layer(&doomed).surface.destroy();
    f.double_roundtrip(id);
    views(&mut f, [(&coarse, AWAY), (&fine, (-1340.0, -450.0))]);
    f.double_roundtrip(id);

    assert_eq!(
        logs(&mut f, id, &survivor),
        (
            vec![
                (coarse.name(), true),
                (fine.name(), true),
                (coarse.name(), false)
            ],
            vec![120, 240]
        )
    );
}

#[test]
fn destroying_the_role_of_a_canvas_layer_leaves_every_output_for_its_whole_tree() {
    let (mut f, coarse, fine, id) = two_outputs();
    views(
        &mut f,
        [(&coarse, (100.0, -540.0)), (&fine, (-1340.0, -450.0))],
    );
    let surface = shown_widget(&mut f, id, &coarse);
    let sub = f
        .client(id)
        .create_subsurface(&surface, (270, 50), (60, 60));
    f.double_roundtrip(id);
    let entered_on_both = vec![(coarse.name(), true), (fine.name(), true)];
    assert_eq!(
        (
            f.client(id).output_events_of(&surface),
            f.client(id).output_events_of(&sub)
        ),
        (entered_on_both.clone(), entered_on_both),
        "test setup bug: the widget and its subsurface are entered on both outputs"
    );

    f.client(id).layer(&surface).layer_surface.destroy();
    f.double_roundtrip(id);

    let entered_then_left = vec![
        (coarse.name(), true),
        (fine.name(), true),
        (coarse.name(), false),
        (fine.name(), false),
    ];
    assert_eq!(
        (
            f.client(id).output_events_of(&surface),
            f.client(id).output_events_of(&sub)
        ),
        (entered_then_left.clone(), entered_then_left)
    );
}
