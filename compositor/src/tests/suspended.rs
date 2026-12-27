use asciiwm::canvas::{CanvasLoc, Chrome};
use asciiwm::config::{BTN_LEFT, Config};
use asciiwm::layout::snap::SnapState;
use smithay::backend::input::InputTime;
use smithay::input::keyboard::ModifiersState;
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Size};

use crate::decorations::DecorationHit;
use crate::input::DecoTarget;
use crate::state::{FocusIntent, FocusTarget, StageWindow, SuspendedId};

use super::{
    Fixture, PositionOfI32, canvas_loc, config, give_ssd, is_activated, map_window, server_surface,
    window_by_app_id,
};

fn default_config() -> Config {
    config("")
}

fn origin_view(f: &mut Fixture) {
    f.state().set_camera(Point::from((0.0, 0.0)));
    f.state().with_output_state(|os| {
        os.zoom = 1.0;
        os.camera = Point::from((0.0, 0.0));
    });
}

fn pt(x: f64, y: f64) -> Point<f64, smithay::utils::Logical> {
    Point::from((x, y))
}

fn keyboard_focus_none(f: &mut Fixture) -> bool {
    f.state()
        .seat
        .get_keyboard()
        .unwrap()
        .current_focus()
        .is_none()
}

#[test]
fn suspended_body_does_not_leak_to_window_beneath() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "beneath", (400, 300));
    let client = window_by_app_id(&mut f, "beneath").unwrap();
    origin_view(&mut f);
    let pos = f.state().stage.position_of_i32(&client).unwrap();

    let sid = f.state().insert_suspended_for_test(
        1,
        canvas_loc(pos),
        Size::from((400, 300)),
        "beneath",
        "Beneath",
    );
    let center = pt(pos.x as f64 + 200.0, pos.y as f64 + 150.0);

    assert!(
        f.state().surface_under(center, None).is_some(),
        "the client beneath is hittable"
    );
    assert!(matches!(
        f.state().decoration_under(center),
        Some((DecoTarget::Suspended(_), DecorationHit::Body))
    ));

    f.state().warp_pointer(center);
    f.state().refresh_pointer_focus();
    assert!(
        keyboard_focus_none(&mut f)
            || f.state()
                .seat
                .get_pointer()
                .unwrap()
                .current_focus()
                .is_none(),
        "pointer focus must not fall through to the client beneath"
    );
    assert!(
        !f.state().pointer_over.is_layer(),
        "a suspended body is not a layer surface"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_bar_right_pad_strip_is_chrome() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "beneath", (400, 300));
    let client = window_by_app_id(&mut f, "beneath").unwrap();
    origin_view(&mut f);
    f.state()
        .map_window(StageWindow::Client(client), (500, 400), true);

    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 500), Size::from((400, 300)), "s", "S");

    let strip = pt(500.0 + 400.0 - 4.0, 500.0 - 13.0);

    assert!(
        f.state().surface_under(strip, None).is_some(),
        "a client body lies beneath the drawn bar strip"
    );
    assert!(
        matches!(
            f.state().decoration_under(strip),
            Some((DecoTarget::Suspended(_), DecorationHit::TitleBar))
        ),
        "the right-pad strip is a title-bar hit"
    );
    assert!(
        f.state().pointer_focus_under(strip, strip).is_none(),
        "the strip gives no pointer focus to the client beneath"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn client_ssd_bar_right_pad_strip_is_chrome() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "beneath", (400, 300));
    let beneath = window_by_app_id(&mut f, "beneath").unwrap();
    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    give_ssd(&mut f, &window);
    origin_view(&mut f);

    f.state()
        .map_window(StageWindow::Client(window.clone()), (5000, 5000), false);
    f.state()
        .map_window(StageWindow::Client(beneath.clone()), (500, 400), false);

    let strip = pt(500.0 + 400.0 - 4.0, 500.0 - 13.0);
    assert_eq!(
        f.state().surface_under(strip, None).map(|(t, _)| t.0),
        Some(server_surface(&beneath)),
        "the client beneath genuinely owns the strip before the bar covers it"
    );

    f.state()
        .map_window(StageWindow::Client(window.clone()), (500, 500), false);

    assert!(
        matches!(
            f.state().decoration_under(strip),
            Some((DecoTarget::Client(ref w), DecorationHit::TitleBar)) if *w == window
        ),
        "the right-pad strip of a live window's own bar is chrome, not a hole"
    );
    assert!(
        f.state().pointer_focus_under(strip, strip).is_none(),
        "the strip gives no pointer focus to the client beneath or the window"
    );
}

#[test]
fn suspended_chrome_beats_bare_but_not_modifier_move_binding() {
    let config = config(
        r#"
        [mouse.anywhere]
        "left" = "move-window"
        "super+left" = "move-window"
    "#,
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    let close = pt(500.0 + 400.0 - 20.0, 500.0 - 12.0);
    let serial = SERIAL_COUNTER.next_serial();
    let pointer = f.state().seat.get_pointer().unwrap();

    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 500), Size::from((400, 300)), "s", "S");
    assert!(matches!(
        f.state().decoration_under(close),
        Some((DecoTarget::Suspended(_), DecorationHit::CloseButton))
    ));
    let consumed = f.state().try_suspended_button(
        &pointer,
        close,
        BTN_LEFT,
        serial,
        ModifiersState::default(),
    );
    assert!(consumed, "a click over the opaque stand-in is consumed");
    assert!(
        f.state().find_suspended(sid).is_none(),
        "a bare move binding loses to chrome: the close button dismissed the stand-in"
    );

    let sid2 = f
        .state()
        .insert_suspended_for_test(1, (500, 500), Size::from((400, 300)), "s", "S");
    let held = ModifiersState {
        logo: true,
        ..Default::default()
    };
    let serial = SERIAL_COUNTER.next_serial();
    let consumed = f
        .state()
        .try_suspended_button(&pointer, close, BTN_LEFT, serial, held);
    assert!(consumed);
    assert!(
        f.state().find_suspended(sid2).is_some(),
        "a held-modifier move binding does not dismiss the stand-in"
    );
    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid2),
        "the held-modifier move focused + raised the stand-in"
    );

    f.state().dismiss_suspended(sid2);
}

#[test]
fn suspended_body_occludes_gesture_hit_tests_and_focus_center() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "beneath", (400, 300));
    let client = window_by_app_id(&mut f, "beneath").unwrap();
    origin_view(&mut f);
    let cpos = f.state().stage.position_of_i32(&client).unwrap();

    let spos = Point::from((cpos.x + 100, cpos.y + 50));
    let sid = f.state().insert_suspended_for_test(
        1,
        canvas_loc(spos),
        Size::from((400, 300)),
        "sus",
        "Sus",
    );

    let over = pt(spos.x as f64 + 150.0, spos.y as f64 + 150.0);
    assert!(
        f.state().surface_under(over, None).is_some(),
        "the client beneath is genuinely hittable there"
    );
    assert!(
        f.state().element_under(over).is_none(),
        "element_under does not reach the client through the stand-in"
    );
    assert!(
        f.state().element_under_raw(over).is_none(),
        "element_under_raw (touch gesture resize) does not either"
    );

    f.state().warp_pointer(over);
    f.state().refresh_pointer_focus();
    assert!(
        f.state()
            .seat
            .get_pointer()
            .unwrap()
            .current_focus()
            .is_none(),
        "a pull over the stand-in sends no enter to the client beneath"
    );
    f.state()
        .execute_action(&asciiwm::config::Action::FocusCenter);
    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid),
        "FocusCenter acted on the stand-in, not the client"
    );
    assert!(
        keyboard_focus_none(&mut f),
        "the client beneath did not take focus"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_body_focus_and_raise() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    origin_view(&mut f);

    let sid = f
        .state()
        .insert_suspended_for_test(1, (600, 400), Size::from((400, 300)), "s", "S");
    let id2 = f.add_client();
    map_window(&mut f, id2, "b", (300, 300));

    f.state().focus_and_raise_suspended(sid);

    assert!(matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid));
    assert_eq!(f.state().gated_suspended_focus(), Some(sid));
    assert!(
        keyboard_focus_none(&mut f),
        "a suspended window holds no seat focus"
    );
    assert!(
        f.state()
            .stage
            .windows()
            .next_back()
            .unwrap()
            .suspended()
            .is_some_and(|s| s.id == sid),
        "focus + raise puts the suspended window on top"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_label_region_is_distinct() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 500), Size::from((400, 300)), "s", "S");

    let s = f.state().find_suspended(sid).unwrap();
    s.chrome.borrow_mut().label_rect = Some(Rectangle::new(
        Point::from((150, 130)),
        Size::from((100, 40)),
    ));

    assert!(matches!(
        f.state().decoration_under(pt(500.0 + 200.0, 500.0 + 150.0)),
        Some((DecoTarget::Suspended(_), DecorationHit::Label))
    ));
    assert!(matches!(
        f.state().decoration_under(pt(500.0 + 20.0, 500.0 + 20.0)),
        Some((DecoTarget::Suspended(_), DecorationHit::Body))
    ));

    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_focus_gate_closes_when_seat_focus_taken() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    let surface = map_window(&mut f, id, "launcher", (300, 300));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (600, 400), Size::from((400, 300)), "s", "S");

    f.state().focus_and_raise_suspended(sid);
    assert_eq!(
        f.state().gated_suspended_focus(),
        Some(sid),
        "gate open while seat focus is empty"
    );

    let server_surface = super::server_surface(&window_by_app_id(&mut f, "launcher").unwrap());
    let _ = surface;
    let serial = SERIAL_COUNTER.next_serial();
    let kb = f.state().seat.get_keyboard().unwrap();
    kb.set_focus(f.state(), Some(FocusTarget(server_surface)), serial);
    f.state().window_focus = Some(FocusIntent::Suspended(sid));

    assert_eq!(
        f.state().gated_suspended_focus(),
        None,
        "gate closed: another owner holds seat keyboard focus"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn alt_tab_skips_suspended_and_anchors_to_head() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (300, 300));
    map_window(&mut f, id, "b", (300, 300));
    origin_view(&mut f);
    let a = window_by_app_id(&mut f, "a").unwrap();
    let b = window_by_app_id(&mut f, "b").unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&b, serial);

    let sid = f
        .state()
        .insert_suspended_for_test(1, (900, 400), Size::from((300, 300)), "s", "S");
    f.state().focus_and_raise_suspended(sid);

    let anchor = f.state().cycle_anchor();
    assert!(
        anchor
            .as_ref()
            .and_then(|w| w.suspended())
            .is_some_and(|s| s.id == sid),
        "cycle anchor is the focused suspended window"
    );
    let target = f.state().stage.cycle_step(false, anchor.as_ref());
    assert_eq!(
        target.and_then(|w| w.client().cloned()),
        Some(b),
        "Alt-Tab returns to the history head, skipping the suspended window"
    );
    f.state().end_cycle();

    f.state().dismiss_suspended(sid);
}

#[test]
fn hover_sets_suspended_intent() {
    let mut f = Fixture::with_config(config(
        r#"
            focus_follows_mouse = true
        "#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");

    let center = pt(600.0, 450.0);
    f.state().warp_pointer(center);
    f.state().maybe_hover_focus(center);

    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid),
        "hovering a suspended window sets the Suspended intent"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn hover_onto_suspended_deactivates_the_previous_window() {
    let mut f = Fixture::with_config(config(
        r#"
            focus_follows_mouse = true
        "#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();

    let sid = f
        .state()
        .insert_suspended_for_test(1, (5000, 300), Size::from((400, 300)), "s", "S");
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);
    assert!(is_activated(&a));

    let center = pt(5200.0, 450.0);
    f.state().warp_pointer(center);
    f.state().maybe_hover_focus(center);

    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid),
        "hovering the stand-in sets the Suspended intent"
    );
    assert!(
        !is_activated(&a),
        "hovering onto a stand-in must clear the previously-activated window's Activated hint"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn hover_on_a_widgets_title_bar_over_a_stand_in_focuses_neither() {
    let mut f = Fixture::with_config(config(
        r#"
            focus_follows_mouse = true
            [[window_rules]]
            app_id = "widget"
            widget = true
        "#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    f.state().warp_pointer(pt(1000.0, 500.0));

    let sid = f
        .state()
        .insert_suspended_for_test(1, (0, 0), Size::from((400, 300)), "s", "S");

    let id = f.add_client();
    map_window(&mut f, id, "widget", (400, 300));
    let widget = window_by_app_id(&mut f, "widget").unwrap();
    f.state()
        .map_window(StageWindow::Client(widget.clone()), (0, 25), false);
    f.state().stage.raise(&widget);
    give_ssd(&mut f, &widget);
    assert!(f.state().window_focus.is_none());

    let bar = pt(100.0, 10.0);
    f.state().warp_pointer(bar);
    f.state().maybe_hover_focus(bar);

    assert!(
        f.state().window_focus.is_none(),
        "the widget's title bar must not fall through to the stand-in beneath it"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn hover_on_a_clients_resize_margin_overhanging_a_stand_in_focuses_the_stand_in() {
    let mut f = Fixture::with_config(config(
        r#"
            focus_follows_mouse = true
        "#,
    ));
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    let sid = f
        .state()
        .insert_suspended_for_test(1, (0, 0), Size::from((400, 300)), "s", "S");

    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state()
        .map_window(StageWindow::Client(a.clone()), (400, 0), false);

    let overhang = pt(396.0, 150.0);
    f.state().warp_pointer(overhang);
    f.state().maybe_hover_focus(overhang);

    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid),
        "the margin over a neighbour's frame is the neighbour's"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn dismiss_runs_focus_follow() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    origin_view(&mut f);
    let a = window_by_app_id(&mut f, "a").unwrap();
    let serial = SERIAL_COUNTER.next_serial();
    f.state().raise_and_focus(&a, serial);

    let sid = f
        .state()
        .insert_suspended_for_test(1, (800, 400), Size::from((300, 300)), "s", "S");
    f.state().focus_and_raise_suspended(sid);
    assert_eq!(f.state().gated_suspended_focus(), Some(sid));

    f.state().dismiss_suspended(sid);

    assert!(
        f.state().find_suspended(sid).is_none(),
        "dismiss removes the suspended window from the stage"
    );
    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Surface(_))),
        "focus follows to a surface after dismiss"
    );
    assert_eq!(
        f.state().focused_window().as_ref(),
        Some(&a),
        "focus follows back to the most-recent client"
    );
}

#[test]
fn csd_stand_in_has_uniform_bar_hits() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid =
        f.state()
            .insert_suspended_csd_for_test(1, (500, 500), Size::from((400, 300)), "s", "S");

    let elem = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let bar = f.state().config.decorations.title_bar_height;
    assert_eq!(f.state().window_ssd_bar(&elem), bar);
    let frame = f.state().visual_frame_rect(&elem).unwrap();
    let bw = f.state().default_border_width() as f64;
    assert_eq!(
        frame.y_low,
        500.0 - bar as f64 - bw,
        "frame top includes the bar strip"
    );

    assert!(matches!(
        f.state()
            .decoration_under(pt(500.0 + 400.0 - 20.0, 500.0 - 12.0)),
        Some((DecoTarget::Suspended(_), DecorationHit::CloseButton))
    ));
    assert!(matches!(
        f.state().decoration_under(pt(500.0 + 50.0, 500.0 - 12.0)),
        Some((DecoTarget::Suspended(_), DecorationHit::TitleBar))
    ));
    assert!(matches!(
        f.state().decoration_under(pt(500.0 + 200.0, 500.0 + 150.0)),
        Some((DecoTarget::Suspended(_), DecorationHit::Body))
    ));

    f.state().dismiss_suspended(sid);
}

#[test]
fn stand_in_body_is_focus_only() {
    let body = pt(500.0 + 200.0, 500.0 + 150.0);

    for csd in [false, true] {
        let mut f = Fixture::with_config(default_config());
        f.add_output(1, (1920, 1080));
        origin_view(&mut f);
        let sid = if csd {
            f.state()
                .insert_suspended_csd_for_test(1, (500, 500), Size::from((400, 300)), "s", "S")
        } else {
            f.state()
                .insert_suspended_for_test(1, (500, 500), Size::from((400, 300)), "s", "S")
        };
        let pointer = f.state().seat.get_pointer().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        let consumed = f.state().try_suspended_button(
            &pointer,
            body,
            BTN_LEFT,
            serial,
            ModifiersState::default(),
        );
        assert!(consumed);
        assert!(
            !f.state().seat.get_pointer().unwrap().is_grabbed(),
            "a body press does not start a move (csd={csd})"
        );
        assert!(
            matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid),
            "the body press focused the stand-in (csd={csd})"
        );
        f.state().dismiss_suspended(sid);
    }

    {
        let tmp = super::real::TempDir::new();
        std::fs::write(
            tmp.path().join("s.desktop"),
            "[Desktop Entry]\nType=Application\nName=S\nExec=s\n",
        )
        .unwrap();
        let mut f = Fixture::with_config(default_config());
        f.add_output(1, (1920, 1080));
        origin_view(&mut f);
        f.state().desktop_entry_cache = Some(asciiwm::desktop_entry::DesktopEntryCache::new(vec![
            tmp.path().to_path_buf(),
        ]));
        let sid =
            f.state()
                .insert_suspended_for_test(1, (500, 500), Size::from((400, 300)), "s", "S");
        f.state()
            .find_suspended(sid)
            .unwrap()
            .chrome
            .borrow_mut()
            .label_rect = Some(Rectangle::new(
            Point::from((150, 130)),
            Size::from((100, 40)),
        ));

        let pointer = f.state().seat.get_pointer().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        let consumed = f.state().try_suspended_button(
            &pointer,
            body,
            BTN_LEFT,
            serial,
            ModifiersState::default(),
        );
        assert!(consumed);
        assert!(
            !f.state().seat.get_pointer().unwrap().is_grabbed(),
            "a Label press relaunches — it does not start the body move"
        );
        assert!(
            f.state().is_suspended_launching(sid),
            "the Label press fired the relaunch"
        );
        f.state().dismiss_suspended(sid);
    }
}

#[test]
fn csd_stand_in_bar_drags_and_close_button_dismisses() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let pointer = f.state().seat.get_pointer().unwrap();

    let sid =
        f.state()
            .insert_suspended_csd_for_test(1, (500, 500), Size::from((400, 300)), "s", "S");
    let serial = SERIAL_COUNTER.next_serial();
    let bar_point = pt(500.0 + 50.0, 500.0 - 12.0);
    let consumed = f.state().try_suspended_button(
        &pointer,
        bar_point,
        BTN_LEFT,
        serial,
        ModifiersState::default(),
    );
    assert!(consumed);
    assert!(
        f.state().seat.get_pointer().unwrap().is_grabbed(),
        "a bare press on the bar starts a move grab for a CSD-origin stand-in"
    );
    f.state().dismiss_suspended(sid);

    let sid2 =
        f.state()
            .insert_suspended_csd_for_test(1, (500, 500), Size::from((400, 300)), "s", "S");
    let close = pt(500.0 + 400.0 - 20.0, 500.0 - 12.0);
    let serial = SERIAL_COUNTER.next_serial();
    let consumed = f.state().try_suspended_button(
        &pointer,
        close,
        BTN_LEFT,
        serial,
        ModifiersState::default(),
    );
    assert!(consumed);
    assert!(
        f.state().find_suspended(sid2).is_none(),
        "the close button dismisses a CSD-origin stand-in same as an SSD-origin one"
    );
}

#[test]
fn auto_placement_obstacle_includes_bar_strip() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "anchor", (200, 200));
    let placing_surface = map_window(&mut f, id, "placing", (200, 200));
    origin_view(&mut f);
    let anchor = window_by_app_id(&mut f, "anchor").unwrap();
    let placing = window_by_app_id(&mut f, "placing").unwrap();
    f.state()
        .map_window(StageWindow::Client(anchor.clone()), (500, 500), true);
    let _ = placing_surface;

    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 760), Size::from((200, 200)), "s", "S");

    let elem = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    assert_eq!(f.state().window_ssd_bar(&elem), 25);
    let frame = f.state().visual_frame_rect(&elem).unwrap();
    assert!(
        frame.y_low <= 760.0 - 25.0,
        "the obstacle rect includes the title-bar strip"
    );

    if let Some(pos) = f.state().place_adjacent_to(
        &StageWindow::Client(anchor.clone()),
        &placing,
        Size::from((200, 200)),
        Chrome { bar: 25, border: 0 },
    ) {
        let (x, y) = (pos.x(), pos.y());
        let new_top = y - 25.0;
        let overlaps = x < frame.x_high
            && frame.x_low < x + 200.0
            && new_top < frame.y_high
            && frame.y_low < y + 200.0;
        assert!(!overlaps, "auto-placement avoided the suspended obstacle");
    }

    f.state().dismiss_suspended(sid);
}

#[test]
fn auto_placement_treats_a_stand_in_like_a_window() {
    let toml = "[[window_rules]]\napp_id = \"nb\"\ndecoration = \"server\"\n";

    let place = |stand_in: bool| -> Option<CanvasLoc> {
        let mut f = Fixture::with_config(config(toml));
        f.add_output(1, (1920, 1080));
        let id = f.add_client();
        map_window(&mut f, id, "anchor", (200, 200));
        let placing_surface = map_window(&mut f, id, "placing", (200, 200));
        origin_view(&mut f);
        let anchor = window_by_app_id(&mut f, "anchor").unwrap();
        let placing = window_by_app_id(&mut f, "placing").unwrap();
        let _ = placing_surface;
        f.state()
            .map_window(StageWindow::Client(anchor.clone()), (500, 500), true);
        let nb_pos = (760, 500);
        if stand_in {
            f.state()
                .insert_suspended_for_test(1, nb_pos, Size::from((200, 200)), "nb", "NB");
        } else {
            let nb = f.add_client();
            map_window(&mut f, nb, "nb", (200, 200));
            let nb_win = window_by_app_id(&mut f, "nb").unwrap();
            f.state()
                .map_window(StageWindow::Client(nb_win), nb_pos, true);
        }
        let pos = f.state().place_adjacent_to(
            &StageWindow::Client(anchor.clone()),
            &placing,
            Size::from((200, 200)),
            Chrome { bar: 25, border: 0 },
        );
        f.skip_baseline_check();
        pos
    };

    let with_live = place(false);
    let with_standin = place(true);
    assert!(with_live.is_some(), "the live-neighbor scene finds a slot");
    assert_eq!(
        with_standin, with_live,
        "a stand-in places a new window identically to a live window of the same frame"
    );
}

#[test]
fn focused_anchor_element_captures_a_focused_stand_in() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 500), Size::from((200, 200)), "s", "S");
    f.state().focus_and_raise_suspended(sid);

    let anchor = f.state().focused_anchor_element();
    let expected = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    assert_eq!(
        anchor,
        Some(expected),
        "a focused stand-in is captured as the anchor"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn auto_placement_anchors_a_new_window_against_a_focused_stand_in() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 500), Size::from((200, 200)), "s", "S");
    f.state().focus_and_raise_suspended(sid);
    let anchor = f.state().focused_anchor_element();

    let id = f.add_client();
    map_window(&mut f, id, "placing", (200, 200));
    let placing = window_by_app_id(&mut f, "placing").unwrap();

    let chrome = f
        .state()
        .element_chrome(&StageWindow::Client(placing.clone()));
    let pos = f
        .state()
        .auto_placement_pos(&placing, anchor.as_ref(), Size::from((200, 200)), chrome)
        .expect("auto placement anchored on the stand-in");

    f.state()
        .map_window(StageWindow::Client(placing.clone()), pos, true);
    let new_frame = f
        .state()
        .visual_frame_rect(&StageWindow::Client(placing.clone()))
        .unwrap();
    let standin = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let standin_frame = f.state().visual_frame_rect(&standin).unwrap();
    let gap = f.state().config.snap_gap;
    assert!(
        asciiwm::layout::cluster::adjacent_side(&new_frame, &standin_frame, gap).is_some(),
        "the new window docked gap-adjacent to the stand-in"
    );
    let overlaps = new_frame.x_low < standin_frame.x_high
        && standin_frame.x_low < new_frame.x_high
        && new_frame.y_low < standin_frame.y_high
        && standin_frame.y_low < new_frame.y_high;
    assert!(!overlaps, "and does not overlap the stand-in");

    f.state().dismiss_suspended(sid);
}

#[test]
fn auto_placement_falls_back_when_the_anchored_stand_in_is_dismissed() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let sid = f
        .state()
        .insert_suspended_for_test(1, (500, 500), Size::from((200, 200)), "s", "S");
    f.state().focus_and_raise_suspended(sid);
    let anchor = f.state().focused_anchor_element();

    let id = f.add_client();
    map_window(&mut f, id, "placing", (200, 200));
    let placing = window_by_app_id(&mut f, "placing").unwrap();

    f.state().dismiss_suspended(sid);

    let chrome = f
        .state()
        .element_chrome(&StageWindow::Client(placing.clone()));
    assert!(
        f.state()
            .auto_placement_pos(&placing, anchor.as_ref(), Size::from((200, 200)), chrome)
            .is_none(),
        "a dismissed stand-in anchor falls back to center placement"
    );
}

#[test]
fn center_window_fallback_lands_on_stand_in() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "far", (200, 200));
    origin_view(&mut f);
    let far = window_by_app_id(&mut f, "far").unwrap();
    f.state()
        .map_window(StageWindow::Client(far), (5000, 5000), true);

    let vc = f.state().viewport_center_canvas();
    let sid = f.state().insert_suspended_for_test(
        1,
        (vc.x as i32 - 100, vc.y as i32 - 100),
        Size::from((200, 200)),
        "s",
        "S",
    );

    let serial = SERIAL_COUNTER.next_serial();
    f.state().set_window_focus(None, serial);

    f.state()
        .execute_action(&asciiwm::config::Action::CenterWindow);
    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid),
        "center-window landed on the stand-in and set the suspended intent"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn center_nearest_reaches_a_stand_in() {
    use asciiwm::config::{Action, Direction};
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "left", (200, 200));
    origin_view(&mut f);
    let left = window_by_app_id(&mut f, "left").unwrap();
    let vc = f.state().viewport_center_canvas();
    f.state().map_window(
        StageWindow::Client(left),
        (vc.x as i32 - 2000, vc.y as i32),
        true,
    );
    let sid = f.state().insert_suspended_for_test(
        1,
        (vc.x as i32 + 400, vc.y as i32 - 100),
        Size::from((200, 200)),
        "s",
        "S",
    );

    let serial = SERIAL_COUNTER.next_serial();
    f.state().set_window_focus(None, serial);

    f.state()
        .execute_action(&Action::CenterNearest(Direction::Right));
    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid),
        "center-nearest to the right reached the stand-in"
    );

    f.state().dismiss_suspended(sid);
}

fn settled_center_screen(f: &mut Fixture, sid: SuspendedId) -> Point<f64, Logical> {
    let camera = f.state().camera_target().expect("a camera target was set");
    let zoom = f.state().zoom_target().expect("a zoom target was set");
    let s = f
        .state()
        .find_suspended(sid)
        .expect("the stand-in is alive");
    let rect = f
        .state()
        .visual_frame_rect(&StageWindow::Suspended(s))
        .expect("the stand-in has a visual frame");
    Point::from((
        ((rect.x_low + rect.x_high) / 2.0 - camera.x) * zoom,
        ((rect.y_low + rect.y_high) / 2.0 - camera.y) * zoom,
    ))
}

fn assert_centers_on(f: &mut Fixture, sid: SuspendedId) {
    let settled = settled_center_screen(f, sid);
    let vc = f.state().usable_center_screen();
    assert!(
        (settled.x - vc.x).abs() < 1e-6 && (settled.y - vc.y).abs() < 1e-6,
        "the stand-in settles at the viewport center: {settled:?} vs {vc:?}"
    );
}

#[test]
fn focus_center_centers_a_fully_visible_stand_in() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    f.state().set_zoom(0.8);

    let sid = f
        .state()
        .insert_suspended_for_test(1, (100, 100), Size::from((400, 300)), "s", "S");
    let s = f.state().find_suspended(sid).unwrap();
    assert!(
        f.state()
            .window_fully_in_viewport(&StageWindow::Suspended(s)),
        "the stand-in starts fully visible"
    );

    f.state().warp_pointer(pt(450.0, 380.0));
    f.state()
        .execute_action(&asciiwm::config::Action::FocusCenter);

    assert_centers_on(&mut f, sid);
    assert_eq!(
        f.state().zoom_target(),
        Some(1.0),
        "focus-center resets zoom on a stand-in as it does on a window"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn center_window_centers_the_focused_stand_in() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "near", (400, 300));
    origin_view(&mut f);

    let vc = f.state().viewport_center_canvas();
    let near = window_by_app_id(&mut f, "near").unwrap();
    f.state().map_window(
        StageWindow::Client(near),
        (vc.x as i32 - 200, vc.y as i32 - 150),
        true,
    );
    let sid = f.state().insert_suspended_for_test(
        1,
        (vc.x as i32 + 1500, vc.y as i32 + 900),
        Size::from((400, 300)),
        "s",
        "S",
    );
    f.state().focus_and_raise_suspended(sid);

    f.state()
        .execute_action(&asciiwm::config::Action::CenterWindow);

    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == sid),
        "center-window kept the stand-in focused instead of grabbing the client"
    );
    assert_centers_on(&mut f, sid);

    f.state().dismiss_suspended(sid);
}

#[test]
fn center_nearest_centers_a_fully_visible_stand_in() {
    use asciiwm::config::{Action, Direction};
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    f.state().set_zoom(0.8);

    let vc = f.state().viewport_center_canvas();
    let sid = f.state().insert_suspended_for_test(
        1,
        (vc.x as i32 + 300, vc.y as i32 - 100),
        Size::from((400, 300)),
        "s",
        "S",
    );
    let s = f.state().find_suspended(sid).unwrap();
    assert!(
        f.state()
            .window_fully_in_viewport(&StageWindow::Suspended(s)),
        "the stand-in starts fully visible"
    );

    let serial = SERIAL_COUNTER.next_serial();
    f.state().set_window_focus(None, serial);
    f.state()
        .execute_action(&Action::CenterNearest(Direction::Right));

    assert_centers_on(&mut f, sid);
    assert_eq!(
        f.state().zoom_target(),
        Some(0.8),
        "center-nearest preserves zoom on a stand-in as it does on a window"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn center_nearest_steps_past_the_focused_stand_in() {
    use asciiwm::config::{Action, Direction};
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    let near =
        f.state()
            .insert_suspended_for_test(1, (1100, 440), Size::from((300, 200)), "near", "Near");
    let far =
        f.state()
            .insert_suspended_for_test(2, (1600, 440), Size::from((200, 200)), "far", "Far");

    let serial = SERIAL_COUNTER.next_serial();
    f.state().set_window_focus(None, serial);
    f.state()
        .execute_action(&Action::CenterNearest(Direction::Right));
    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == near),
        "the first press lands on the nearer stand-in"
    );

    f.state()
        .execute_action(&Action::CenterNearest(Direction::Right));
    assert!(
        matches!(f.state().window_focus, Some(FocusIntent::Suspended(s)) if s == far),
        "the second press stepped past it to the farther stand-in"
    );

    f.state().dismiss_suspended(near);
    f.state().dismiss_suspended(far);
}

#[test]
fn suspended_is_a_snap_target() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    origin_view(&mut f);

    let before = f.state().all_windows_with_snap_rects().len();
    let sid = f
        .state()
        .insert_suspended_for_test(1, (600, 400), Size::from((400, 300)), "s", "S");

    assert_eq!(
        f.state().all_windows_with_snap_rects().len(),
        before + 1,
        "a suspended stand-in is a snap target"
    );
    let elem = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let rect = f
        .state()
        .snap_rect_for(&elem)
        .expect("stand-in has a snap rect");
    let bar = f.state().window_ssd_bar(&elem) as f64;
    let bw = f.state().default_border_width() as f64;
    assert_eq!(rect.x_low, 600.0 - bw);
    assert_eq!(rect.x_high, 600.0 + 400.0 + bw);
    assert_eq!(rect.y_low, 400.0 - bar - bw);
    assert_eq!(rect.y_high, 400.0 + 300.0 + bw);
    assert_eq!(
        f.state().visual_frame_rect(&elem).map(|r| r.x_low),
        Some(rect.x_low)
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn stand_in_snap_rect_includes_bar_strip() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);

    let ssd = f
        .state()
        .insert_suspended_for_test(1, (600, 400), Size::from((400, 300)), "b", "B");
    let csd =
        f.state()
            .insert_suspended_csd_for_test(2, (600, 900), Size::from((400, 300)), "c", "C");
    let ssd_elem = StageWindow::Suspended(f.state().find_suspended(ssd).unwrap());
    let csd_elem = StageWindow::Suspended(f.state().find_suspended(csd).unwrap());

    let bw = f.state().default_border_width() as f64;
    let bar = f.state().config.decorations.title_bar_height as f64;
    assert!(
        bar > 0.0,
        "config must actually give a bar for this to bite"
    );
    let sr = f.state().snap_rect_for(&ssd_elem).unwrap();
    let cr = f.state().snap_rect_for(&csd_elem).unwrap();

    assert_eq!(sr.y_low, 400.0 - bar - bw, "SSD-origin keeps its bar");
    assert_eq!(cr.y_low, 900.0 - bar - bw, "CSD-origin is barred too");

    f.state().dismiss_suspended(ssd);
    f.state().dismiss_suspended(csd);
}

#[test]
#[allow(clippy::mutable_key_type)]
fn client_snaps_to_a_stand_in() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    origin_view(&mut f);
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state()
        .map_window(StageWindow::Client(a.clone()), (400, 300), true);

    let sid = f
        .state()
        .insert_suspended_for_test(1, (1000, 300), Size::from((400, 300)), "s", "S");
    let standin = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    let target = f.state().snap_rect_for(&standin).unwrap();
    let gap = f.state().config.snap_gap;
    let a_w = a.geometry().size.w as f64;

    let natural = Point::from((target.x_low - gap - a_w + 3.0, 300.0));
    let mut snap = SnapState::default();
    let excludes = std::collections::HashSet::new();
    let snapped =
        f.state()
            .snap_move_location(&StageWindow::Client(a), 1.0, natural, &mut snap, &excludes);

    assert!(
        (snapped.x - (target.x_low - gap - a_w)).abs() < 1.0,
        "client's right edge snapped one gap short of the stand-in ({snapped:?})"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
#[allow(clippy::mutable_key_type)]
fn stand_in_snaps_to_a_client() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "a", (400, 300));
    origin_view(&mut f);
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state()
        .map_window(StageWindow::Client(a.clone()), (400, 300), true);
    let a_rect = f.state().snap_rect_for(&StageWindow::Client(a)).unwrap();
    let gap = f.state().config.snap_gap;

    let sid = f
        .state()
        .insert_suspended_for_test(1, (1400, 300), Size::from((400, 300)), "s", "S");
    let standin = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());

    let natural = Point::from((a_rect.x_high + gap - 3.0, 300.0));
    let mut snap = SnapState::default();
    let excludes = std::collections::HashSet::new();
    let snapped = f
        .state()
        .snap_move_location(&standin, 1.0, natural, &mut snap, &excludes);

    assert!(
        (snapped.x - (a_rect.x_high + gap)).abs() < 1.0,
        "stand-in's left edge snapped one gap past the client ({snapped:?})"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
#[allow(clippy::mutable_key_type)]
fn stand_in_bridges_a_cluster() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let gap = f.state().config.snap_gap as i32;

    let ida = f.add_client();
    map_window(&mut f, ida, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state()
        .map_window(StageWindow::Client(a.clone()), (400, 300), true);

    let sid =
        f.state()
            .insert_suspended_for_test(1, (800 + gap, 300), Size::from((200, 300)), "s", "S");

    let idc = f.add_client();
    map_window(&mut f, idc, "c", (300, 300));
    let c = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(c.clone()), (1000 + 2 * gap, 300), true);

    let rects = f.state().all_windows_with_snap_rects();
    let cluster = asciiwm::layout::cluster::cluster_of(
        &StageWindow::Client(a.clone()),
        &rects,
        f.state().config.snap_gap,
    );

    let standin = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    assert_eq!(cluster.len(), 3, "all three form one cluster");
    assert!(cluster.contains(&standin), "the stand-in is a member");
    assert!(cluster.contains(&StageWindow::Client(c)));

    f.state().dismiss_suspended(sid);
}

#[test]
#[allow(clippy::mutable_key_type)]
fn group_move_carries_stand_in_without_membership_leak() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let gap = f.state().config.snap_gap as i32;

    let ida = f.add_client();
    map_window(&mut f, ida, "a", (400, 300));
    let a = window_by_app_id(&mut f, "a").unwrap();
    f.state()
        .map_window(StageWindow::Client(a.clone()), (400, 300), true);
    let sid =
        f.state()
            .insert_suspended_for_test(1, (800 + gap, 300), Size::from((400, 300)), "s", "S");

    let members = f
        .state()
        .cluster_snapshot_for_drag(&StageWindow::Client(a.clone()), CanvasLoc::from((400, 300)));
    let standin = StageWindow::Suspended(f.state().find_suspended(sid).unwrap());
    assert_eq!(members.len(), 1, "the stand-in is captured as a member");
    let (member, offset) = &members[0];
    assert_eq!(*member, standin);
    assert_eq!(*offset, Point::from((f64::from(400 + gap), 0.0)));

    let new_a = CanvasLoc::from((900, 500));
    for (m, off) in &members {
        f.state().map_window(m.clone(), new_a.moved_by(*off), false);
    }
    f.state().map_window(StageWindow::Client(a), new_a, true);

    assert_eq!(
        f.state().stage.position_of(&standin),
        Some(new_a + Point::from((400 + gap, 0))),
        "the stand-in rode along with the group"
    );
    assert!(!f.state().stage.is_fit(&standin), "no fit-set leak");
    assert!(
        !f.state().is_window_fullscreen(&standin),
        "no fullscreen leak"
    );
    assert!(!f.state().is_pinned(&standin), "no pin leak");

    f.state().dismiss_suspended(sid);
}

#[test]
fn group_move_on_stand_in_carries_cluster_partner() {
    use smithay::input::pointer::MotionEvent;

    let config = config(
        r#"
        [mouse.anywhere]
        "super+left" = "move-snapped-windows"
    "#,
    );
    let mut f = Fixture::with_config(config);
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let gap = f.state().config.snap_gap as i32;

    let sid = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
    let idc = f.add_client();
    map_window(&mut f, idc, "c", (400, 300));
    let client = window_by_app_id(&mut f, "c").unwrap();
    f.state()
        .map_window(StageWindow::Client(client.clone()), (800 + gap, 300), true);

    let pointer = f.state().seat.get_pointer().unwrap();
    let held = ModifiersState {
        logo: true,
        ..Default::default()
    };
    let serial = SERIAL_COUNTER.next_serial();
    let consumed =
        f.state()
            .try_suspended_button(&pointer, pt(500.0, 450.0), BTN_LEFT, serial, held);
    assert!(consumed);
    assert!(
        f.state().seat.get_pointer().unwrap().is_grabbed(),
        "a group-move binding on the stand-in started a grab"
    );

    let before = f
        .state()
        .stage
        .position_of_i32(&StageWindow::Client(client.clone()))
        .unwrap();

    let event = MotionEvent {
        location: pt(600.0, 500.0),
        serial: SERIAL_COUNTER.next_serial(),
        time: InputTime::from_millis(0),
    };
    pointer.motion(f.state(), None, &event);

    let after = f
        .state()
        .stage
        .position_of_i32(&StageWindow::Client(client.clone()))
        .unwrap();
    assert_eq!(
        after - before,
        Point::from((100, 50)),
        "the client partner moved with the group, not left behind"
    );

    f.state().dismiss_suspended(sid);
}

#[test]
fn suspended_resize_cluster_follows_binding_variant() {
    use smithay::input::pointer::MotionEvent;

    {
        let config = config(
            r#"
            [mouse]
            decoration_resize_snapped = false
            [mouse.anywhere]
            "super+left" = "resize-window-snapped"
        "#,
        );
        let mut f = Fixture::with_config(config);
        f.add_output(1, (1920, 1080));
        origin_view(&mut f);
        let gap = f.state().config.snap_gap as i32;

        let sid =
            f.state()
                .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
        let idc = f.add_client();
        map_window(&mut f, idc, "c", (400, 300));
        let client = window_by_app_id(&mut f, "c").unwrap();
        f.state()
            .map_window(StageWindow::Client(client.clone()), (800 + gap, 300), true);

        let pointer = f.state().seat.get_pointer().unwrap();
        let held = ModifiersState {
            logo: true,
            ..Default::default()
        };
        let serial = SERIAL_COUNTER.next_serial();
        f.state()
            .try_suspended_button(&pointer, pt(700.0, 450.0), BTN_LEFT, serial, held);
        let before = f
            .state()
            .stage
            .position_of_i32(&StageWindow::Client(client.clone()))
            .unwrap();
        let event = MotionEvent {
            location: pt(800.0, 450.0),
            serial: SERIAL_COUNTER.next_serial(),
            time: InputTime::from_millis(0),
        };
        pointer.motion(f.state(), None, &event);
        let after = f
            .state()
            .stage
            .position_of_i32(&StageWindow::Client(client.clone()))
            .unwrap();
        assert_eq!(
            after.x - before.x,
            100,
            "the snapped variant cascaded the neighbor despite the flag being off"
        );
        f.state().dismiss_suspended(sid);
    }

    {
        let config = config(
            r#"
            [mouse]
            decoration_resize_snapped = true
            [mouse.anywhere]
            "super+left" = "resize-window"
        "#,
        );
        let mut f = Fixture::with_config(config);
        f.add_output(1, (1920, 1080));
        origin_view(&mut f);
        let gap = f.state().config.snap_gap as i32;

        let sid =
            f.state()
                .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "s", "S");
        let idc = f.add_client();
        map_window(&mut f, idc, "c", (400, 300));
        let client = window_by_app_id(&mut f, "c").unwrap();
        f.state()
            .map_window(StageWindow::Client(client.clone()), (800 + gap, 300), true);

        let pointer = f.state().seat.get_pointer().unwrap();
        let held = ModifiersState {
            logo: true,
            ..Default::default()
        };
        let serial = SERIAL_COUNTER.next_serial();
        f.state()
            .try_suspended_button(&pointer, pt(700.0, 450.0), BTN_LEFT, serial, held);
        let before = f
            .state()
            .stage
            .position_of_i32(&StageWindow::Client(client.clone()))
            .unwrap();
        let event = MotionEvent {
            location: pt(800.0, 450.0),
            serial: SERIAL_COUNTER.next_serial(),
            time: InputTime::from_millis(0),
        };
        pointer.motion(f.state(), None, &event);
        let after = f
            .state()
            .stage
            .position_of_i32(&StageWindow::Client(client.clone()))
            .unwrap();
        assert_eq!(
            after, before,
            "plain resize left the neighbor put despite the flag being on"
        );
        f.state().dismiss_suspended(sid);
    }
}

#[test]
#[allow(clippy::mutable_key_type)]
fn restored_adjacent_stand_ins_form_a_cluster() {
    let mut f = Fixture::with_config(default_config());
    f.add_output(1, (1920, 1080));
    origin_view(&mut f);
    let gap = f.state().config.snap_gap as i32;

    let a = f
        .state()
        .insert_suspended_for_test(1, (400, 300), Size::from((400, 300)), "a", "A");
    let b =
        f.state()
            .insert_suspended_for_test(2, (800 + gap, 300), Size::from((400, 300)), "b", "B");
    let a_elem = StageWindow::Suspended(f.state().find_suspended(a).unwrap());
    let b_elem = StageWindow::Suspended(f.state().find_suspended(b).unwrap());

    let rects = f.state().all_windows_with_snap_rects();
    let cluster = asciiwm::layout::cluster::cluster_of(&a_elem, &rects, f.state().config.snap_gap);

    assert_eq!(cluster.len(), 2);
    assert!(cluster.contains(&b_elem), "adjacent stand-ins cluster");

    f.state().dismiss_suspended(a);
    f.state().dismiss_suspended(b);
}
