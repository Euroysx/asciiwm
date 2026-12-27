use super::{Fixture, map_window, settle, window_by_app_id};
use crate::ipc::protocol::WindowMode;

fn mode_of(f: &mut Fixture, app_id: &str) -> WindowMode {
    f.state()
        .window_inventory()
        .into_iter()
        .find(|w| w.app_id == app_id)
        .expect("window in inventory")
        .mode
}

#[test]
fn a_freshly_mapped_window_reports_normal() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "w", (400, 300));

    assert_eq!(mode_of(&mut f, "w"), WindowMode::Normal);
}

#[test]
fn fit_window_reports_fit() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();

    f.state().fit_window(&window);
    settle(&mut f);

    assert_eq!(mode_of(&mut f, "w"), WindowMode::Fit);
}

#[test]
fn fit_window_snapped_also_reports_fit() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();

    f.state().fit_window_snapped(&window);
    settle(&mut f);

    assert_eq!(mode_of(&mut f, "w"), WindowMode::Fit);
}

#[test]
fn fill_window_reports_fill() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();

    f.state().fill_window(&window);

    assert_eq!(mode_of(&mut f, "w"), WindowMode::Fill);
}

#[test]
fn unfit_window_returns_a_fit_window_to_normal() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    f.state().fit_window(&window);
    settle(&mut f);
    assert_eq!(
        mode_of(&mut f, "w"),
        WindowMode::Fit,
        "precondition: the fit took"
    );

    f.state().unfit_window(&window);
    settle(&mut f);

    assert_eq!(mode_of(&mut f, "w"), WindowMode::Normal);
}

#[test]
fn unfill_window_returns_a_filled_window_to_normal() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    f.state().fill_window(&window);
    assert_eq!(
        mode_of(&mut f, "w"),
        WindowMode::Fill,
        "precondition: the fill took"
    );

    f.state().unfill_window(&window);

    assert_eq!(mode_of(&mut f, "w"), WindowMode::Normal);
}

#[test]
fn fitting_then_filling_reports_fill_not_fit() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    f.state().map_window(window.clone(), (0, 0), false);

    map_window(&mut f, id, "blocker", (300, 300));
    let blocker = window_by_app_id(&mut f, "blocker").unwrap();
    f.state().map_window(blocker, (900, 0), false);

    f.state().fit_window(&window);
    settle(&mut f);
    f.state().fill_window(&window);

    assert_eq!(mode_of(&mut f, "w"), WindowMode::Fill);
}

#[test]
fn filling_then_fitting_reports_fit_not_fill() {
    let mut f = Fixture::new();
    f.skip_baseline_check();
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "w", (400, 300));
    let window = window_by_app_id(&mut f, "w").unwrap();
    f.state().fill_window(&window);

    f.state().fit_window(&window);
    settle(&mut f);

    assert_eq!(mode_of(&mut f, "w"), WindowMode::Fit);
}

#[test]
fn the_old_action_names_still_fit_over_ipc() {
    use crate::ipc::dispatch;
    use crate::ipc::protocol::{Request, Response};

    for name in ["fit-window", "fit-window-snapped"] {
        let mut f = Fixture::new();
        f.skip_baseline_check();
        f.add_output(1, (1920, 1080));
        let id = f.add_client();
        map_window(&mut f, id, "w", (400, 300));

        assert_eq!(
            dispatch(Request::Action(name.into()), f.state()),
            Ok(Response::Ok)
        );
        settle(&mut f);

        assert_eq!(mode_of(&mut f, "w"), WindowMode::Fit, "{name}");
    }
}
