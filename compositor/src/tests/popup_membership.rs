use smithay::output::Output;
use smithay::utils::Point;
use wayland_client::protocol::wl_surface::WlSurface;

use super::client::{ClientId, PopupProps};
use super::sharp_zoom::{scales, window_sized};
use super::zoomed_membership::{outputs, place, view};
use super::{Fixture, config, map_window, window_by_app_id};

fn two_outputs() -> (Fixture, Output, Output, ClientId) {
    let mut f = Fixture::new();
    let first = f.add_output(1, (1920, 1080));
    let second = f.add_output(2, (1920, 1080));
    let id = f.add_client();
    (f, first, second, id)
}

fn stacked(f: &mut Fixture, top: &Output, bottom: &Output, seam: f64) {
    view(top, (0.0, seam - 1080.0), 1.0);
    view(bottom, (0.0, seam), 1.0);
    f.state().update_output_from_camera();
}

fn side_by_side(f: &mut Fixture, left: &Output, right: &Output) {
    view(left, (-1920.0, 0.0), 1.0);
    view(right, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
}

fn coarse_and_fine() -> (Fixture, Output, Output, ClientId) {
    let mut f = Fixture::new();
    let coarse = f.add_output(1, (1920, 1080));
    let fine = f.add_output_scaled(2, (3840, 2160), 2.0);
    let id = f.add_client();
    side_by_side(&mut f, &coarse, &fine);
    (f, coarse, fine, id)
}

pub(super) fn popup_at(size: (i32, i32), at: (i32, i32)) -> PopupProps {
    PopupProps {
        size,
        offset: (at.0 + size.0 / 2, at.1 + size.1 / 2),
        ..Default::default()
    }
}

pub(super) fn open_popup(
    f: &mut Fixture,
    id: ClientId,
    parent: &WlSurface,
    props: PopupProps,
) -> WlSurface {
    open_popover(f, id, parent, props, 0)
}

fn open_popover(
    f: &mut Fixture,
    id: ClientId,
    parent: &WlSurface,
    props: PopupProps,
    margin: i32,
) -> WlSurface {
    let surface = f
        .client(id)
        .create_popup_with(parent, props)
        .surface
        .clone();
    f.client(id).get_fractional_scale(&surface);
    f.client(id).popup(&surface).commit();
    f.roundtrip(id);
    let popup = f.client(id).popup(&surface);
    let (w, h) = props.size;
    popup.set_size((w + 2 * margin) as u16, (h + 2 * margin) as u16);
    if margin > 0 {
        popup.set_geometry(margin, margin, w, h);
    }
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);
    surface
}

fn events(f: &mut Fixture, id: ClientId, surface: &WlSurface) -> Vec<(String, bool)> {
    f.client(id).output_events_of(surface)
}

fn assert_popup_at(f: &mut Fixture, id: ClientId, popup: &WlSurface, at: (i32, i32)) {
    assert_eq!(
        f.client(id).popup(popup).pending_configure.pos,
        at,
        "test setup bug: the popup's place on its parent"
    );
}

#[test]
fn a_popup_above_its_window_is_entered_on_the_output_that_shows_it() {
    let (mut f, top, bottom, id) = two_outputs();
    let parent = map_window(&mut f, id, "app", (400, 300));
    stacked(&mut f, &top, &bottom, 0.0);
    place(&mut f, "app", (500, 100));

    let popup = open_popup(&mut f, id, &parent, popup_at((200, 100), (50, -250)));
    assert_popup_at(&mut f, id, &popup, (50, -250));

    assert_eq!(
        (outputs(&mut f, id, &parent), events(&mut f, id, &popup)),
        (vec![bottom.name()], vec![(top.name(), true)])
    );
}

#[test]
fn a_popup_left_of_its_window_is_entered_on_the_output_that_shows_it() {
    let (mut f, left, right, id) = two_outputs();
    let parent = map_window(&mut f, id, "app", (400, 300));
    side_by_side(&mut f, &left, &right);
    place(&mut f, "app", (100, 300));

    let popup = open_popup(&mut f, id, &parent, popup_at((200, 100), (-350, 50)));
    assert_popup_at(&mut f, id, &popup, (-350, 50));

    assert_eq!(
        (outputs(&mut f, id, &parent), events(&mut f, id, &popup)),
        (vec![right.name()], vec![(left.name(), true)])
    );
}

#[test]
fn a_popup_below_right_of_its_window_is_entered_on_the_output_that_shows_it() {
    let (mut f, top, bottom, id) = two_outputs();
    let parent = map_window(&mut f, id, "app", (400, 300));
    stacked(&mut f, &top, &bottom, 0.0);
    place(&mut f, "app", (500, -450));

    let popup = open_popup(&mut f, id, &parent, popup_at((200, 100), (250, 500)));
    assert_popup_at(&mut f, id, &popup, (250, 500));

    assert_eq!(
        (outputs(&mut f, id, &parent), events(&mut f, id, &popup)),
        (vec![top.name()], vec![(bottom.name(), true)])
    );
}

#[test]
fn a_popup_above_a_window_with_client_side_margins_is_entered_where_it_reaches() {
    let (mut f, top, bottom, id) = two_outputs();
    let parent = map_window(&mut f, id, "app", (440, 340));
    f.client(id).window(&parent).set_geometry(20, 20, 400, 300);
    f.client(id).window(&parent).commit();
    f.double_roundtrip(id);
    assert_eq!(
        window_by_app_id(&mut f, "app").unwrap().geometry().loc,
        Point::from((20, 20)),
        "test setup bug: the window carries its shadow margins"
    );
    stacked(&mut f, &top, &bottom, -60.0);
    place(&mut f, "app", (500, 100));

    let popup = open_popup(&mut f, id, &parent, popup_at((200, 100), (50, -250)));
    assert_popup_at(&mut f, id, &popup, (50, -250));

    assert_eq!(
        (outputs(&mut f, id, &parent), events(&mut f, id, &popup)),
        (
            vec![bottom.name()],
            vec![(top.name(), true), (bottom.name(), true)]
        )
    );
}

#[test]
fn a_submenu_above_its_menu_is_entered_on_the_output_that_shows_it() {
    let (mut f, top, bottom, id) = two_outputs();
    let parent = map_window(&mut f, id, "app", (400, 300));
    stacked(&mut f, &top, &bottom, 0.0);
    place(&mut f, "app", (500, 100));
    let menu = open_popup(&mut f, id, &parent, popup_at((200, 100), (50, -80)));
    assert_popup_at(&mut f, id, &menu, (50, -80));

    let submenu = open_popup(&mut f, id, &menu, popup_at((150, 100), (20, -200)));
    assert_popup_at(&mut f, id, &submenu, (20, -200));

    assert_eq!(
        [events(&mut f, id, &menu), events(&mut f, id, &submenu)],
        [vec![(bottom.name(), true)], vec![(top.name(), true)]]
    );
}

#[test]
fn a_popup_inside_its_windows_box_is_entered_as_it_maps_and_stays_entered() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let parent = map_window(&mut f, id, "app", (400, 300));
    view(&output, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    place(&mut f, "app", (500, 300));

    let popup = open_popup(&mut f, id, &parent, popup_at((100, 50), (50, 50)));
    assert_popup_at(&mut f, id, &popup, (50, 50));
    let entered = vec![(output.name(), true)];
    assert_eq!(events(&mut f, id, &popup), entered);

    view(&output, (100.0, 100.0), 1.0);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);
    f.double_roundtrip(id);

    assert_eq!(events(&mut f, id, &popup), entered);
}

#[test]
fn a_window_leaving_an_output_takes_its_popup_with_it() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let parent = map_window(&mut f, id, "app", (400, 300));
    view(&output, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    place(&mut f, "app", (500, 300));
    let popup = open_popup(&mut f, id, &parent, popup_at((200, 100), (50, -150)));
    assert_popup_at(&mut f, id, &popup, (50, -150));

    place(&mut f, "app", (5000, 300));
    f.double_roundtrip(id);

    assert_eq!(
        events(&mut f, id, &popup),
        [(output.name(), true), (output.name(), false)]
    );
}

#[test]
fn a_pins_popup_above_it_stays_entered_at_any_zoom() {
    let mut f = Fixture::with_config(config("[zoom]\nmax = 2\n"));
    let output = f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let parent = map_window(&mut f, id, "pin", (400, 300));
    view(&output, (0.0, 0.0), 1.0);
    f.state().update_output_from_camera();
    place(&mut f, "pin", (1400, 400));
    let window = window_by_app_id(&mut f, "pin").unwrap();
    f.state().pin_window(&window).unwrap();
    assert_eq!(
        f.state().stage.pin_of(&window).unwrap().screen_pos,
        Point::from((1400, 400)),
        "test setup bug: the pin site"
    );
    let popup = open_popup(&mut f, id, &parent, popup_at((200, 100), (50, -150)));
    assert_popup_at(&mut f, id, &popup, (50, -150));

    for zoom in [0.5, 2.0] {
        view(&output, (0.0, 0.0), zoom);
        f.state().update_output_from_camera();
        f.double_roundtrip(id);
        assert_eq!(
            events(&mut f, id, &popup),
            [(output.name(), true)],
            "at zoom {zoom}"
        );
    }
}

#[test]
fn a_popup_repositioned_onto_another_outputs_part_of_the_canvas_moves_over_to_it() {
    let (mut f, left, right, id) = two_outputs();
    let parent = map_window(&mut f, id, "app", (400, 300));
    side_by_side(&mut f, &left, &right);
    place(&mut f, "app", (100, 300));
    let popup = open_popup(&mut f, id, &parent, popup_at((200, 100), (50, 50)));
    assert_popup_at(&mut f, id, &popup, (50, 50));

    f.client(id)
        .reposition_popup(&popup, popup_at((200, 100), (-350, 50)));
    f.roundtrip(id);
    f.client(id).popup(&popup).ack_last_and_commit();
    f.double_roundtrip(id);
    assert_popup_at(&mut f, id, &popup, (-350, 50));

    assert_eq!(
        events(&mut f, id, &popup),
        [
            (right.name(), true),
            (left.name(), true),
            (right.name(), false)
        ]
    );
}

#[test]
fn a_popup_moves_across_outputs_with_its_window_and_hears_nothing_once_destroyed() {
    let (mut f, left, right, id) = two_outputs();
    let parent = map_window(&mut f, id, "app", (400, 300));
    side_by_side(&mut f, &left, &right);
    place(&mut f, "app", (100, 300));
    let popup = open_popup(&mut f, id, &parent, popup_at((200, 100), (50, -150)));
    assert_popup_at(&mut f, id, &popup, (50, -150));

    place(&mut f, "app", (-1000, 300));
    f.double_roundtrip(id);
    let moved = vec![
        (right.name(), true),
        (left.name(), true),
        (right.name(), false),
    ];
    assert_eq!(events(&mut f, id, &popup), moved);

    f.client(id).popup(&popup).destroy();
    f.double_roundtrip(id);
    place(&mut f, "app", (100, 300));
    f.double_roundtrip(id);

    assert_eq!(
        (outputs(&mut f, id, &parent), events(&mut f, id, &popup)),
        (vec![right.name()], moved)
    );
}

#[test]
fn a_menu_on_a_finer_output_than_its_window_is_told_that_outputs_scale() {
    let (mut f, _coarse, _fine, id) = coarse_and_fine();
    let window = window_sized(&mut f, id, "app", (-500, 100), (400, 300));
    let menu = open_popup(&mut f, id, &window, popup_at((300, 200), (600, 0)));
    assert_popup_at(&mut f, id, &menu, (600, 0));

    assert_eq!(
        [scales(&mut f, id, &window), scales(&mut f, id, &menu)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn a_menu_on_a_coarser_output_than_its_window_is_told_that_outputs_scale() {
    let (mut f, _coarse, _fine, id) = coarse_and_fine();
    let window = window_sized(&mut f, id, "app", (100, 100), (400, 300));
    let menu = open_popup(&mut f, id, &window, popup_at((300, 200), (-700, 0)));
    assert_popup_at(&mut f, id, &menu, (-700, 0));

    assert_eq!(
        [scales(&mut f, id, &window), scales(&mut f, id, &menu)],
        [vec![120, 240], vec![120]]
    );
}

#[test]
fn a_submenu_on_another_output_than_its_menu_is_told_its_own_scale() {
    let (mut f, _coarse, _fine, id) = coarse_and_fine();
    let window = window_sized(&mut f, id, "app", (-900, 100), (400, 300));
    let menu = open_popup(&mut f, id, &window, popup_at((300, 200), (500, 0)));
    assert_popup_at(&mut f, id, &menu, (500, 0));
    let submenu = open_popup(&mut f, id, &menu, popup_at((300, 200), (400, 0)));
    assert_popup_at(&mut f, id, &submenu, (400, 0));

    assert_eq!(
        [
            scales(&mut f, id, &window),
            scales(&mut f, id, &menu),
            scales(&mut f, id, &submenu)
        ],
        [vec![120], vec![120], vec![120, 240]]
    );
}

#[test]
fn a_menu_repositioned_onto_the_finer_output_is_told_its_scale() {
    let (mut f, _coarse, _fine, id) = coarse_and_fine();
    let window = window_sized(&mut f, id, "app", (-900, 100), (400, 300));
    let menu = open_popup(&mut f, id, &window, popup_at((300, 200), (500, 0)));
    let coarse_log = scales(&mut f, id, &menu);

    f.client(id)
        .reposition_popup(&menu, popup_at((300, 200), (1000, 0)));
    f.roundtrip(id);
    f.client(id).popup(&menu).ack_last_and_commit();
    f.double_roundtrip(id);
    assert_popup_at(&mut f, id, &menu, (1000, 0));

    assert_eq!(
        [coarse_log, scales(&mut f, id, &menu)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn a_popup_before_its_first_buffer_is_told_the_scale_where_its_configure_places_it() {
    let (mut f, _coarse, _fine, id) = coarse_and_fine();
    let window = window_sized(&mut f, id, "app", (-500, 100), (400, 300));

    let menu = f
        .client(id)
        .create_popup_with(&window, popup_at((300, 200), (600, 0)))
        .surface
        .clone();
    f.client(id).get_fractional_scale(&menu);
    f.client(id).popup(&menu).commit();
    f.double_roundtrip(id);

    assert_eq!(
        [scales(&mut f, id, &window), scales(&mut f, id, &menu)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn an_acked_menu_without_a_buffer_is_told_the_scale_where_its_configure_places_it() {
    let (mut f, _coarse, _fine, id) = coarse_and_fine();
    let window = window_sized(&mut f, id, "app", (-900, 100), (400, 300));
    let menu = f
        .client(id)
        .create_popup_with(&window, popup_at((300, 200), (500, 0)))
        .surface
        .clone();
    f.client(id).get_fractional_scale(&menu);
    f.client(id).popup(&menu).commit();
    f.roundtrip(id);
    f.client(id).popup(&menu).ack_last_and_commit();
    f.double_roundtrip(id);
    f.state().update_output_from_camera();
    f.double_roundtrip(id);

    assert_eq!(scales(&mut f, id, &menu), vec![120]);
}

#[test]
fn an_undrawn_submenu_is_told_the_scale_where_its_configure_places_it() {
    let (mut f, _coarse, _fine, id) = coarse_and_fine();
    let window = window_sized(&mut f, id, "app", (-900, 100), (400, 300));
    let menu = open_popup(&mut f, id, &window, popup_at((300, 200), (500, 0)));

    let submenu = f
        .client(id)
        .create_popup_with(&menu, popup_at((300, 200), (400, 0)))
        .surface
        .clone();
    f.client(id).get_fractional_scale(&submenu);
    f.client(id).popup(&submenu).commit();
    f.double_roundtrip(id);

    assert_eq!(
        [scales(&mut f, id, &menu), scales(&mut f, id, &submenu)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn an_x_bridge_windows_menu_is_told_its_windows_scale() {
    let (mut f, _coarse, _fine, _) = coarse_and_fine();
    let id = f.add_x_bridge_client();
    let window = window_sized(&mut f, id, "x11", (-500, 100), (400, 300));
    let menu = open_popup(&mut f, id, &window, popup_at((300, 200), (600, 0)));
    assert_popup_at(&mut f, id, &menu, (600, 0));

    assert_eq!(
        [scales(&mut f, id, &window), scales(&mut f, id, &menu)],
        [vec![120], vec![120]]
    );
}

#[test]
fn a_popovers_shadow_reaching_across_a_seam_is_entered_on_both_outputs() {
    let (mut f, left, right, id) = two_outputs();
    let parent = map_window(&mut f, id, "app", (400, 300));
    side_by_side(&mut f, &left, &right);
    place(&mut f, "app", (100, 300));
    let popover = open_popover(&mut f, id, &parent, popup_at((200, 100), (-90, 50)), 20);
    assert_popup_at(&mut f, id, &popover, (-90, 50));

    let mut both = vec![left.name(), right.name()];
    both.sort();
    assert_eq!(outputs(&mut f, id, &popover), both);
}

#[test]
fn a_popover_is_told_the_scale_of_the_output_showing_most_of_its_surface() {
    let (mut f, coarse, fine, id) = coarse_and_fine();
    side_by_side(&mut f, &fine, &coarse);
    let window = window_sized(&mut f, id, "app", (500, 100), (400, 300));
    let popover = open_popover(&mut f, id, &window, popup_at((260, 160), (-640, 0)), 20);
    assert_popup_at(&mut f, id, &popover, (-640, 0));

    assert_eq!(
        [scales(&mut f, id, &window), scales(&mut f, id, &popover)],
        [vec![120], vec![120, 240]]
    );
}

#[test]
fn a_popup_whose_role_is_destroyed_leaves_its_output_while_its_surface_lives() {
    let (mut f, left, right, id) = two_outputs();
    let parent = map_window(&mut f, id, "app", (400, 300));
    side_by_side(&mut f, &left, &right);
    place(&mut f, "app", (100, 300));
    let popup = open_popup(&mut f, id, &parent, popup_at((200, 100), (50, 50)));

    f.client(id).drop_popup_role(&popup);
    f.double_roundtrip(id);

    assert_eq!(
        events(&mut f, id, &popup),
        [(right.name(), true), (right.name(), false)]
    );
}
