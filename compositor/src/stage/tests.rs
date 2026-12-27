use smithay::utils::{Point, Size};

use super::mock::TestWindow;
use super::{ElementId, FitPush, PinnedSite, Stage, StageElement, subtree_raise_order};
use crate::canvas::CanvasLoc;
use crate::layout::snap::SnapRect;

fn stage_with(n: u64) -> (Stage<TestWindow>, Vec<TestWindow>) {
    let mut stage = Stage::new();
    let windows: Vec<TestWindow> = (0..n).map(TestWindow::new).collect();
    for (i, w) in windows.iter().enumerate() {
        stage.map(w.clone(), (i as i32 * 10, 0));
    }
    (stage, windows)
}

fn z_labels(stage: &Stage<TestWindow>) -> Vec<u64> {
    stage.windows().map(|w| w.label()).collect()
}

fn cycle_step(stage: &mut Stage<TestWindow>, backward: bool) -> Option<TestWindow> {
    let focused = stage.focus_history().first().cloned();
    stage.cycle_step(backward, focused.as_ref())
}

#[test]
fn map_inserts_on_top_and_remap_raises() {
    let (mut stage, windows) = stage_with(3);
    assert_eq!(z_labels(&stage), vec![0, 1, 2]);

    stage.map(windows[0].clone(), (50, 50));
    assert_eq!(z_labels(&stage), vec![1, 2, 0]);
    assert_eq!(
        stage.position_of(&windows[0]),
        Some(CanvasLoc::from((50, 50)))
    );
    stage.verify_invariants();
}

#[test]
fn remapping_a_widget_raises_it_among_the_widgets_only() {
    let (mut stage, windows) = stage_with(4);
    windows[0].set_widget(true);
    windows[1].set_widget(true);

    stage.map(windows[0].clone(), (50, 50));
    assert_eq!(
        z_labels(&stage),
        vec![1, 0, 2, 3],
        "past the widget above it, and no further than the first window"
    );
    assert_eq!(
        stage.position_of(&windows[0]),
        Some(CanvasLoc::from((50, 50)))
    );

    stage.map(windows[2].clone(), (60, 60));
    assert_eq!(
        z_labels(&stage),
        vec![1, 0, 3, 2],
        "a window still rises to the top"
    );
    stage.verify_invariants();
}

#[test]
fn entries_mirror_windows_with_position_and_pin() {
    let (mut stage, windows) = stage_with(4);
    stage.raise(&windows[1]);
    stage.set_pin(
        &windows[2],
        PinnedSite {
            output: "DP-1".to_string(),
            screen_pos: Point::from((3, 4)),
        },
    );

    assert_eq!(
        stage.entries().map(|e| e.window).collect::<Vec<_>>(),
        stage.windows().collect::<Vec<_>>()
    );
    assert_eq!(stage.entries().len(), stage.windows().len());
    assert_eq!(
        stage.entries().rev().map(|e| e.window).collect::<Vec<_>>(),
        stage.windows().rev().collect::<Vec<_>>()
    );

    for e in stage.entries() {
        assert_eq!(Some(e.position), stage.position_of(e.window));
        assert_eq!(e.pinned, stage.is_pinned(e.window));
    }
    assert!(stage.entries().any(|e| e.pinned));
}

#[test]
fn map_assigns_stable_unique_ids() {
    let (mut stage, windows) = stage_with(2);
    let id0 = stage.id_of(&windows[0]).unwrap();
    let id1 = stage.id_of(&windows[1]).unwrap();
    assert_ne!(id0, id1);

    stage.map(windows[0].clone(), (5, 5));
    assert_eq!(stage.id_of(&windows[0]), Some(id0));
    let w = TestWindow::new(99);
    stage.map(w.clone(), (0, 0));
    assert!(stage.id_of(&w).unwrap() > id1);
}

#[test]
fn window_by_id_looks_up_by_stable_id() {
    let (mut stage, windows) = stage_with(2);
    let id0 = stage.id_of(&windows[0]).unwrap();
    let id1 = stage.id_of(&windows[1]).unwrap();
    assert_ne!(id0, id1);
    assert_eq!(stage.window_by_id(id0), Some(&windows[0]));
    assert_eq!(stage.window_by_id(id1), Some(&windows[1]));
    assert_eq!(stage.window_by_id(ElementId(999)), None);

    stage.raise(&windows[0]);
    stage.map(windows[1].clone(), (7, 7));
    assert_eq!(stage.window_by_id(id0), Some(&windows[0]));
    assert_eq!(stage.window_by_id(id1), Some(&windows[1]));

    stage.remove(&windows[0]);
    stage.map(windows[0].clone(), (0, 0));
    let new_id = stage.id_of(&windows[0]).unwrap();
    assert_ne!(new_id, id0);
    assert_eq!(stage.window_by_id(id0), None);
    assert_eq!(stage.window_by_id(new_id), Some(&windows[0]));
}

#[test]
fn raise_moves_to_top_and_ignores_unknown() {
    let (mut stage, windows) = stage_with(3);
    stage.raise(&windows[1]);
    assert_eq!(z_labels(&stage), vec![0, 2, 1]);

    let unknown = TestWindow::new(42);
    stage.raise(&unknown);
    assert_eq!(z_labels(&stage), vec![0, 2, 1]);
}

#[test]
fn remove_purges_everywhere_and_clamps_cycle() {
    let (mut stage, windows) = stage_with(3);
    for w in &windows {
        stage.push_focus(w);
    }
    cycle_step(&mut stage, false);
    cycle_step(&mut stage, false);
    assert_eq!(stage.cycle_state(), Some(2));

    stage.set_fullscreen(
        "DP-1",
        windows[0].clone(),
        CanvasLoc::from((0, 0)),
        Size::from((100, 100)),
    );
    stage.remove(&windows[0]);

    assert!(!stage.contains(&windows[0]));
    assert!(!stage.focus_history().contains(&windows[0]));
    assert!(stage.fullscreen_on("DP-1").is_none());
    assert_eq!(stage.cycle_state(), Some(1));
    stage.verify_invariants();
}

#[test]
fn remove_last_history_entry_cancels_cycle() {
    let (mut stage, windows) = stage_with(1);
    stage.push_focus(&windows[0]);
    cycle_step(&mut stage, false);
    assert_eq!(stage.cycle_state(), Some(0));

    stage.remove(&windows[0]);
    assert_eq!(stage.cycle_state(), None);
    stage.verify_invariants();
}

#[test]
fn push_focus_moves_to_front_without_duplicates() {
    let (mut stage, windows) = stage_with(3);
    stage.push_focus(&windows[0]);
    stage.push_focus(&windows[1]);
    stage.push_focus(&windows[0]);
    let labels: Vec<u64> = stage.focus_history().iter().map(|w| w.label()).collect();
    assert_eq!(labels, vec![0, 1]);
    stage.verify_invariants();
}

#[test]
fn cycle_first_step_goes_to_previous_window() {
    let (mut stage, windows) = stage_with(3);
    for w in &windows {
        stage.push_focus(w);
    }
    let target = cycle_step(&mut stage, false).unwrap();
    assert_eq!(target.label(), 1);
    assert_eq!(stage.cycle_state(), Some(1));

    let target = cycle_step(&mut stage, false).unwrap();
    assert_eq!(target.label(), 0);

    let target = cycle_step(&mut stage, false).unwrap();
    assert_eq!(target.label(), 2);
}

#[test]
fn cycle_from_a_window_outside_the_history_starts_at_its_head() {
    let (mut stage, windows) = stage_with(3);
    stage.push_focus(&windows[0]);
    stage.push_focus(&windows[1]);
    stage.set_pin(
        &windows[2],
        PinnedSite {
            output: "DP-1".to_string(),
            screen_pos: Point::from((0, 0)),
        },
    );
    let target = stage.cycle_step(false, Some(&windows[2])).unwrap();
    assert_eq!(target.label(), 1);
    assert_eq!(stage.cycle_state(), Some(0));
}

#[test]
fn cycle_from_a_window_at_the_history_head_steps_past_it() {
    let (mut stage, windows) = stage_with(3);
    for w in &windows {
        stage.push_focus(w);
    }
    let target = stage.cycle_step(false, Some(&windows[2])).unwrap();
    assert_eq!(target.label(), 1);
}

#[test]
fn cycle_backward_wraps_to_oldest() {
    let (mut stage, windows) = stage_with(3);
    for w in &windows {
        stage.push_focus(w);
    }
    let target = cycle_step(&mut stage, true).unwrap();
    assert_eq!(target.label(), 1);
    let target = cycle_step(&mut stage, true).unwrap();
    assert_eq!(target.label(), 2);
}

#[test]
fn cycle_skips_fullscreen_windows() {
    let (mut stage, windows) = stage_with(3);
    for w in &windows {
        stage.push_focus(w);
    }
    stage.set_fullscreen(
        "DP-1",
        windows[1].clone(),
        CanvasLoc::from((0, 0)),
        Size::from((100, 100)),
    );
    let target = cycle_step(&mut stage, false).unwrap();
    assert_eq!(target.label(), 0);
}

#[test]
fn cycle_all_fullscreen_yields_none() {
    let (mut stage, windows) = stage_with(2);
    for w in &windows {
        stage.push_focus(w);
    }
    stage.set_fullscreen(
        "DP-1",
        windows[0].clone(),
        CanvasLoc::from((0, 0)),
        Size::from((100, 100)),
    );
    stage.set_fullscreen(
        "DP-2",
        windows[1].clone(),
        CanvasLoc::from((0, 0)),
        Size::from((100, 100)),
    );
    assert!(cycle_step(&mut stage, false).is_none());
    assert_eq!(stage.cycle_state(), None);
}

#[test]
fn end_cycle_commits_selection_to_front() {
    let (mut stage, windows) = stage_with(3);
    for w in &windows {
        stage.push_focus(w);
    }
    cycle_step(&mut stage, false);
    cycle_step(&mut stage, false);
    stage.end_cycle();
    assert_eq!(stage.cycle_state(), None);
    let labels: Vec<u64> = stage.focus_history().iter().map(|w| w.label()).collect();
    assert_eq!(labels, vec![0, 2, 1]);
}

#[test]
fn end_cycle_without_active_cycle_is_noop() {
    let (mut stage, windows) = stage_with(2);
    for w in &windows {
        stage.push_focus(w);
    }
    stage.end_cycle();
    let labels: Vec<u64> = stage.focus_history().iter().map(|w| w.label()).collect();
    assert_eq!(labels, vec![1, 0]);
}

#[test]
fn drop_from_focus_history_clamps_cycle_index() {
    let (mut stage, windows) = stage_with(3);
    for w in &windows {
        stage.push_focus(w);
    }
    cycle_step(&mut stage, false);
    stage.drop_from_focus_history(&windows[2]);
    assert_eq!(stage.cycle_state(), Some(1));
    stage.drop_from_focus_history(&windows[0]);
    assert_eq!(stage.cycle_state(), Some(0));
    stage.verify_invariants();
}

#[test]
fn raise_with_children_stacks_child_directly_above_parent() {
    let (mut stage, windows) = stage_with(4);
    windows[1].set_parent(Some(windows[0].clone()));
    windows[2].set_parent(Some(windows[1].clone()));

    stage.raise(&windows[3]);
    stage.raise_with_children(&windows[0]);
    assert_eq!(z_labels(&stage), vec![3, 0, 1, 2]);
    stage.verify_invariants();
}

#[test]
fn raise_with_children_leaves_unrelated_windows_alone() {
    let (mut stage, windows) = stage_with(3);
    windows[2].set_parent(Some(windows[0].clone()));
    stage.raise_with_children(&windows[0]);
    assert_eq!(z_labels(&stage), vec![1, 0, 2]);
}

#[test]
fn enforce_stacking_pushes_widgets_down_and_fullscreen_up() {
    let (mut stage, windows) = stage_with(4);
    windows[0].set_widget(true);
    stage.raise(&windows[0]);
    stage.set_fullscreen(
        "DP-1",
        windows[1].clone(),
        CanvasLoc::from((0, 0)),
        Size::from((100, 100)),
    );

    stage.enforce_stacking();
    assert_eq!(z_labels(&stage), vec![0, 2, 3, 1]);
    stage.verify_invariants();
}

#[test]
fn fit_round_trip_restores_saved_size() {
    let (mut stage, windows) = stage_with(1);
    let w = &windows[0];
    assert!(!stage.is_fit(w));

    stage.set_fit(w, Size::from((640, 480)));
    assert!(stage.is_fit(w));
    assert_eq!(
        stage.fit_saved(w).map(|saved| saved.size),
        Some(Size::from((640, 480)))
    );

    let saved = stage.take_fit_saved_size(w);
    assert_eq!(saved, Some(Size::from((640, 480))));
    assert!(!stage.is_fit(w));
    assert_eq!(stage.take_fit_saved_size(w), None);
}

#[test]
fn a_fit_push_lives_and_dies_with_fit_membership() {
    let (mut stage, windows) = stage_with(1);
    let w = &windows[0];
    let rect = |x| SnapRect {
        x_low: x,
        x_high: x + 100.0,
        y_low: 0.0,
        y_high: 100.0,
    };
    let push = FitPush {
        fitted: rect(0.0),
        home: rect(50.0),
    };

    stage.set_fit_push(w, push);
    assert!(stage.fit_push(w).is_none(), "no push without a fit");

    for clear in [
        |s: &mut Stage<TestWindow>, w: &TestWindow| s.clear_fit(w),
        |s: &mut Stage<TestWindow>, w: &TestWindow| {
            s.take_fit_saved_size(w);
        },
        |s: &mut Stage<TestWindow>, w: &TestWindow| s.set_fit(w, Size::from((640, 480))),
    ] {
        stage.set_fit(w, Size::from((640, 480)));
        stage.set_fit_push(w, push);
        assert!(stage.fit_push(w).is_some());
        clear(&mut stage, w);
        assert!(stage.fit_push(w).is_none());
    }
}

#[test]
fn restore_size_if_missing_never_overwrites() {
    let (mut stage, windows) = stage_with(1);
    let w = &windows[0];
    stage.set_restore_size_if_missing(w, Size::from((300, 200)));
    stage.set_restore_size_if_missing(w, Size::from((999, 999)));
    assert_eq!(stage.restore_size(w), Some(Size::from((300, 200))));

    stage.set_restore_size(w, Size::from((500, 400)));
    assert_eq!(stage.restore_size(w), Some(Size::from((500, 400))));
}

#[test]
fn fullscreen_round_trip() {
    let (mut stage, windows) = stage_with(2);
    let w = &windows[0];
    stage.set_fullscreen(
        "DP-1",
        w.clone(),
        CanvasLoc::from((10, 20)),
        Size::from((640, 480)),
    );

    assert!(stage.is_fullscreen(w));
    assert!(!stage.is_fullscreen(&windows[1]));
    assert_eq!(stage.fullscreen_output_of(w), Some("DP-1"));
    assert!(stage.has_fullscreen());
    stage.verify_invariants();

    let entry = stage.take_fullscreen("DP-1").unwrap();
    assert_eq!(entry.window, *w);
    assert_eq!(entry.saved_location, CanvasLoc::from((10, 20)));
    assert_eq!(entry.saved_size, Size::from((640, 480)));
    assert!(!stage.has_fullscreen());
}

#[test]
fn retain_alive_drops_dead_windows_but_keeps_history() {
    let (mut stage, windows) = stage_with(2);
    stage.push_focus(&windows[0]);
    windows[0].kill();

    stage.retain_alive();
    assert!(!stage.contains(&windows[0]));
    assert!(stage.contains(&windows[1]));
    assert_eq!(stage.focus_history().len(), 1);
    stage.verify_invariants();
}

#[test]
fn replace_preserves_index_id_and_entry_state() {
    let (mut stage, windows) = stage_with(3);
    let old = &windows[1];
    let id = stage.id_of(old).unwrap();
    stage.set_restore_size(old, Size::from((640, 480)));
    stage.set_fit(old, Size::from((640, 480)));

    let new = TestWindow::new_suspended(99);
    stage.replace(old, new.clone());

    assert_eq!(z_labels(&stage), vec![0, 99, 2]);
    assert_eq!(stage.id_of(&new), Some(id));
    assert!(!stage.contains(old));
    assert_eq!(stage.position_of(&new), Some(CanvasLoc::from((10, 0))));
    assert_eq!(stage.restore_size(&new), Some(Size::from((640, 480))));
    assert!(stage.is_fit(&new));
    stage.verify_invariants();
}

#[test]
fn replace_ignores_unknown_window() {
    let (mut stage, windows) = stage_with(2);
    let unknown = TestWindow::new(42);
    stage.replace(&unknown, TestWindow::new_suspended(99));
    assert_eq!(z_labels(&stage), vec![0, 1]);
    assert!(stage.contains(&windows[0]));
    stage.verify_invariants();
}

#[test]
fn suspended_element_survives_retain_alive() {
    let (mut stage, windows) = stage_with(2);
    let suspended = TestWindow::new_suspended(99);
    stage.replace(&windows[0], suspended.clone());
    windows[0].kill();
    suspended.kill();

    stage.retain_alive();

    assert!(stage.contains(&suspended));
    assert!(stage.contains(&windows[1]));
    stage.verify_invariants();
}

#[test]
fn adoption_compound_keeps_slot_and_discards_fresh_id() {
    let (mut stage, windows) = stage_with(3);
    let suspended = TestWindow::new_suspended(9);
    stage.replace(&windows[1], suspended.clone());
    let id = stage.id_of(&suspended).unwrap();

    let fresh = TestWindow::new(10);
    stage.map(fresh.clone(), (500, 500));
    let fresh_id = stage.id_of(&fresh).unwrap();

    stage.remove(&fresh);
    stage.replace(&suspended, fresh.clone());

    assert_eq!(z_labels(&stage), vec![0, 10, 2]);
    assert_eq!(stage.id_of(&fresh), Some(id));
    assert_eq!(stage.position_of(&fresh), Some(CanvasLoc::from((10, 0))));
    assert_eq!(stage.window_by_id(fresh_id), None);
    stage.verify_invariants();
}

#[test]
fn remove_from_history_matching_clamps_cycle() {
    let (mut stage, windows) = stage_with(3);
    for w in &windows {
        stage.push_focus(w);
    }
    cycle_step(&mut stage, false);
    cycle_step(&mut stage, false);
    assert_eq!(stage.cycle_state(), Some(2));

    let target = windows[0].clone();
    stage.remove_from_history_matching(|w| *w == target);
    assert_eq!(stage.cycle_state(), Some(1));
}

#[test]
fn raise_lifts_only_own_children() {
    let w: Vec<TestWindow> = (0..3).map(TestWindow::new).collect();
    w[1].set_parent(Some(w[0].clone()));
    let order = subtree_raise_order(&w, &w[0], |c, p| c.is_child_of(p));
    assert_eq!(labels(&order), vec![0, 1]);
    let order = subtree_raise_order(&w, &w[2], |c, p| c.is_child_of(p));
    assert_eq!(labels(&order), vec![2]);
}

#[test]
fn raise_follows_nested_modal_chain() {
    let w: Vec<TestWindow> = (0..4).map(TestWindow::new).collect();
    w[1].set_parent(Some(w[0].clone()));
    w[2].set_parent(Some(w[1].clone()));
    let order = subtree_raise_order(&w, &w[0], |c, p| c.is_child_of(p));
    assert_eq!(labels(&order), vec![0, 1, 2]);
}

#[test]
fn raise_terminates_on_cyclic_parents() {
    let w: Vec<TestWindow> = (0..2).map(TestWindow::new).collect();
    w[0].set_parent(Some(w[1].clone()));
    w[1].set_parent(Some(w[0].clone()));
    let order = subtree_raise_order(&w, &w[0], |c, p| c.is_child_of(p));
    assert_eq!(labels(&order), vec![0, 1]);
}

fn labels(order: &[TestWindow]) -> Vec<u64> {
    order.iter().map(|w| w.label()).collect()
}

mod harness {
    use proptest::prelude::*;
    use smithay::utils::{Logical, Point, Size};
    use std::collections::{HashMap, HashSet};

    use crate::canvas::CanvasLoc;
    use crate::layout::auto_placement::{Rect, place_auto};
    use crate::layout::cluster::{self, ResizeClassification, Side};
    use crate::layout::snap::SnapRect;
    use crate::stage::mock::{SentConfigure, TestWindow};
    use crate::stage::{FillSaved, PinnedSite, Stage, StageElement};
    use crate::window_ext::WindowExt;

    const OUTPUTS: [&str; 3] = ["OUT-0", "OUT-1", "OUT-2"];
    const GAP: f64 = 6.0;
    const NEAR_BASE: f64 = 1e6;
    const FAR_OFFSETS: [f64; 2] = [1e12, 4e15];
    const EPS: f64 = 1.0;

    #[derive(Debug, Clone)]
    enum Op {
        MapNew {
            x: i32,
            y: i32,
            w: i32,
            h: i32,
        },
        MapNewAutoPlaced {
            w: i32,
            h: i32,
            vx: i32,
            vy: i32,
        },
        CloseWindow {
            idx: usize,
        },
        CrashWindow {
            idx: usize,
        },
        Replace {
            idx: usize,
        },
        AdoptRelaunch {
            idx: usize,
        },
        DismissSuspended {
            idx: usize,
        },
        SetParent {
            child: usize,
            parent: usize,
        },
        MakeWidget {
            idx: usize,
        },
        MakeModal {
            idx: usize,
        },
        RaiseAndFocus {
            idx: usize,
        },
        HoverFocus {
            idx: usize,
        },
        ClickFocus {
            idx: usize,
        },
        MoveWindow {
            idx: usize,
            dx: i32,
            dy: i32,
        },
        SnapAdjacent {
            idx: usize,
            anchor: usize,
            side_sel: usize,
        },
        Cycle {
            backward: bool,
        },
        EndCycle,
        CancelCycle,
        EnterFullscreen {
            idx: usize,
            output: usize,
        },
        ExitFullscreen {
            output: usize,
        },
        TogglePin {
            idx: usize,
            output: usize,
        },
        RemoveOutput {
            output: usize,
        },
        AddOutput {
            output: usize,
        },
        ToggleFit {
            idx: usize,
        },
        ToggleFillMembership {
            idx: usize,
        },
        ResizeGrabEnd {
            idx: usize,
            w: i32,
            h: i32,
        },
        MoveCluster {
            idx: usize,
            dx: i32,
            dy: i32,
        },
        ResizeCluster {
            idx: usize,
            side_sel: usize,
            delta: i32,
        },
    }

    fn op_strategy() -> impl Strategy<Value = Op> {
        let idx = 0..64usize;
        prop_oneof![
            3 => (-2000..2000i32, -2000..2000i32, 50..500i32, 50..500i32)
                .prop_map(|(x, y, w, h)| Op::MapNew { x, y, w, h }),
            2 => (50..500i32, 50..500i32, -1000..1000i32, -1000..1000i32)
                .prop_map(|(w, h, vx, vy)| Op::MapNewAutoPlaced { w, h, vx, vy }),
            2 => idx.clone().prop_map(|idx| Op::CloseWindow { idx }),
            1 => idx.clone().prop_map(|idx| Op::CrashWindow { idx }),
            1 => idx.clone().prop_map(|idx| Op::Replace { idx }),
            1 => idx.clone().prop_map(|idx| Op::AdoptRelaunch { idx }),
            1 => idx.clone().prop_map(|idx| Op::DismissSuspended { idx }),
            1 => (idx.clone(), idx.clone()).prop_map(|(child, parent)| Op::SetParent { child, parent }),
            1 => idx.clone().prop_map(|idx| Op::MakeWidget { idx }),
            1 => idx.clone().prop_map(|idx| Op::MakeModal { idx }),
            3 => idx.clone().prop_map(|idx| Op::RaiseAndFocus { idx }),
            3 => idx.clone().prop_map(|idx| Op::HoverFocus { idx }),
            2 => idx.clone().prop_map(|idx| Op::ClickFocus { idx }),
            2 => (idx.clone(), -300..300i32, -300..300i32)
                .prop_map(|(idx, dx, dy)| Op::MoveWindow { idx, dx, dy }),
            3 => (idx.clone(), idx.clone(), 0..4usize)
                .prop_map(|(idx, anchor, side_sel)| Op::SnapAdjacent { idx, anchor, side_sel }),
            2 => any::<bool>().prop_map(|backward| Op::Cycle { backward }),
            1 => Just(Op::EndCycle),
            1 => Just(Op::CancelCycle),
            2 => (idx.clone(), 0..3usize)
                .prop_map(|(idx, output)| Op::EnterFullscreen { idx, output }),
            2 => (0..3usize).prop_map(|output| Op::ExitFullscreen { output }),
            2 => (idx.clone(), 0..3usize)
                .prop_map(|(idx, output)| Op::TogglePin { idx, output }),
            1 => (0..3usize).prop_map(|output| Op::RemoveOutput { output }),
            1 => (0..3usize).prop_map(|output| Op::AddOutput { output }),
            2 => idx.clone().prop_map(|idx| Op::ToggleFit { idx }),
            1 => idx.clone().prop_map(|idx| Op::ToggleFillMembership { idx }),
            1 => (idx.clone(), 50..500i32, 50..500i32)
                .prop_map(|(idx, w, h)| Op::ResizeGrabEnd { idx, w, h }),
            2 => (idx.clone(), -300..300i32, -300..300i32)
                .prop_map(|(idx, dx, dy)| Op::MoveCluster { idx, dx, dy }),
            2 => (idx, 0..4usize, -150..150i32)
                .prop_map(|(idx, side_sel, delta)| Op::ResizeCluster { idx, side_sel, delta }),
        ]
    }

    struct Sim {
        stage: Stage<TestWindow>,
        windows: Vec<TestWindow>,
        focused: Option<TestWindow>,
        fit_expect: HashMap<u64, Size<i32, Logical>>,
        pin_return: HashMap<String, PinnedSite>,
        next_label: u64,
        live: Vec<String>,
        placeholder: Option<String>,
        base: CanvasLoc,
    }

    fn rect_of(stage: &Stage<TestWindow>, w: &TestWindow) -> Option<SnapRect> {
        if w.is_widget() || w.is_suspended() || stage.is_fullscreen(w) || stage.is_pinned(w) {
            return None;
        }
        let pos = stage.position_of(w)?;
        let size = StageElement::size(w);
        Some(SnapRect {
            x_low: pos.x(),
            x_high: pos.x() + size.w as f64,
            y_low: pos.y(),
            y_high: pos.y() + size.h as f64,
        })
    }

    fn snap_rects(stage: &Stage<TestWindow>) -> Vec<(TestWindow, SnapRect)> {
        stage
            .windows()
            .filter_map(|w| rect_of(stage, w).map(|r| (w.clone(), r)))
            .collect()
    }

    fn overlaps(a: &SnapRect, b: &SnapRect) -> bool {
        a.x_low < b.x_high - EPS
            && b.x_low < a.x_high - EPS
            && a.y_low < b.y_high - EPS
            && b.y_low < a.y_high - EPS
    }

    fn cycle_anchor(focused: &TestWindow) -> TestWindow {
        let mut window = focused.clone();
        for _ in 0..10 {
            if !window.is_modal() {
                break;
            }
            let Some(parent) = window.parent() else { break };
            window = parent;
        }
        window
    }

    fn in_parent_cycle(w: &TestWindow) -> bool {
        let mut seen = vec![w.clone()];
        let mut cur = w.clone();
        while let Some(p) = cur.parent() {
            if seen.contains(&p) {
                return true;
            }
            seen.push(p.clone());
            cur = p;
        }
        false
    }

    fn topmost_modal_child(stage: &Stage<TestWindow>, w: &TestWindow) -> Option<TestWindow> {
        let mut current = w.clone();
        for _ in 0..10 {
            let child = stage
                .windows()
                .rev()
                .find(|c| c.is_child_of(&current) && c.is_modal())
                .cloned();
            match child {
                Some(c) => current = c,
                None => break,
            }
        }
        (current != *w).then_some(current)
    }

    impl Sim {
        fn new() -> Self {
            Self::at(0.0)
        }

        fn at(base: f64) -> Self {
            Sim {
                stage: Stage::new(),
                windows: Vec::new(),
                focused: None,
                fit_expect: HashMap::new(),
                pin_return: HashMap::new(),
                next_label: 0,
                live: OUTPUTS.iter().map(|o| o.to_string()).collect(),
                placeholder: None,
                base: CanvasLoc::rounded(Point::from((base, base))),
            }
        }

        fn seen_from_base(&self) -> Vec<String> {
            let base = self.base;
            let label = |w: &TestWindow| w.label();
            let mut pin_return: Vec<_> = self.pin_return.iter().collect();
            pin_return.sort_by(|a, b| a.0.cmp(b.0));
            let mut seen = vec![
                format!(
                    "z {:?}",
                    self.stage.windows().map(label).collect::<Vec<_>>()
                ),
                format!(
                    "history {:?}",
                    self.stage
                        .focus_history()
                        .iter()
                        .map(label)
                        .collect::<Vec<_>>()
                ),
                format!("cycle {:?}", self.stage.cycle_state()),
                format!("focused {:?}", self.focused.as_ref().map(label)),
                format!("pin return {pin_return:?}"),
            ];
            for w in self.stage.windows() {
                let fill = self.stage.fill_saved(w).map(|s| {
                    let b = s.viewport_bounds;
                    (
                        s.pre_fill_position - base,
                        self.stage.own_size(w),
                        (b.x_low - base.x(), b.x_high - base.x()),
                        (b.y_low - base.y(), b.y_high - base.y()),
                        s.filled_at - base,
                    )
                });
                seen.push(format!(
                    "{} {:?} at {:?} size {:?} restore {:?} fit {:?} fill {:?} pin {:?} \
                     configures {:?}",
                    w.label(),
                    self.stage.id_of(w),
                    self.stage.position_of(w).map(|at| at - base),
                    StageElement::size(w),
                    self.stage.restore_size(w),
                    self.stage.fit_saved(w).map(|saved| saved.size),
                    fill,
                    self.stage.pin_of(w),
                    w.sent_configures(),
                ));
            }
            for (output, entry) in self.stage.fullscreen_entries() {
                seen.push(format!(
                    "fullscreen on {output}: {} from {:?} at {:?}",
                    entry.window.label(),
                    entry.saved_location - base,
                    entry.saved_size,
                ));
            }
            seen
        }

        fn output_at(&self, sel: usize) -> String {
            let mut outs: Vec<&String> = self.live.iter().collect();
            if let Some(ph) = &self.placeholder {
                outs.push(ph);
            }
            outs[sel % outs.len()].clone()
        }

        fn reassign_orphaned_pinned(&mut self, to: &str) {
            let live = self.live.clone();
            let orphans: Vec<(TestWindow, PinnedSite)> = self
                .stage
                .pinned_windows()
                .filter(|(_, site)| !live.contains(&site.output))
                .map(|(w, site)| (w.clone(), site.clone()))
                .collect();
            let moved = !orphans.is_empty();
            for (w, mut site) in orphans {
                site.output = to.to_string();
                self.stage.set_pin(&w, site);
            }
            if moved {
                self.sync_pinned();
            }
            for site in self.pin_return.values_mut() {
                if !live.contains(&site.output) {
                    site.output = to.to_string();
                }
            }
        }

        fn verify_outputs(&self) {
            let mapped = |name: &str| {
                self.live.iter().any(|o| o == name) || self.placeholder.as_deref() == Some(name)
            };
            for (output, _) in self.stage.fullscreen_entries() {
                assert!(
                    mapped(output),
                    "fullscreen entry on unmapped output {output}"
                );
            }
            for (_, site) in self.stage.pinned_windows() {
                assert!(
                    mapped(&site.output),
                    "pinned window on unmapped output {}",
                    site.output
                );
            }
            for (output, site) in &self.pin_return {
                assert!(
                    mapped(&site.output),
                    "pin suspended by fullscreen on {output} on unmapped output {}",
                    site.output
                );
            }
        }

        fn verify_suspended(&self) {
            for w in self.stage.windows() {
                if w.is_suspended() {
                    assert!(!self.stage.is_pinned(w), "suspended element pinned");
                }
            }
            for (output, fs) in self.stage.fullscreen_entries() {
                assert!(
                    !fs.window.is_suspended(),
                    "suspended element fullscreen on {output}"
                );
            }
            for w in self.stage.focus_history() {
                assert!(!w.is_suspended(), "suspended element in focus history");
            }
        }

        fn pick(&self, idx: usize) -> Option<TestWindow> {
            (!self.windows.is_empty()).then(|| self.windows[idx % self.windows.len()].clone())
        }

        fn raise_and_focus(&mut self, w: &TestWindow) -> Option<TestWindow> {
            let order = self.stage.raise_with_children(w);
            self.stage.enforce_stacking();

            let z: Vec<TestWindow> = self.stage.windows().cloned().collect();
            let idx_of = |x: &TestWindow| z.iter().position(|y| y == x);
            for child in &order {
                for parent in &order {
                    if child.is_child_of(parent)
                        && !in_parent_cycle(child)
                        && !child.is_widget()
                        && !parent.is_widget()
                        && !self.stage.is_fullscreen(child)
                        && !self.stage.is_fullscreen(parent)
                        && let (Some(ci), Some(pi)) = (idx_of(child), idx_of(parent))
                    {
                        assert!(ci > pi, "child stacked below its parent after raise");
                    }
                }
            }

            self.push_focus_as_focus_changed_would(w)
        }

        fn push_focus_as_focus_changed_would(&mut self, w: &TestWindow) -> Option<TestWindow> {
            let focused = topmost_modal_child(&self.stage, w).unwrap_or_else(|| w.clone());
            let eligible = self.stage.cycle_state().is_none()
                && !focused.is_widget()
                && !focused.is_suspended()
                && !focused.is_modal()
                && !self.stage.is_pinned(&focused);
            let pushed = eligible.then(|| {
                self.stage.push_focus(&focused);
                focused.clone()
            });
            self.focused = Some(cycle_anchor(&focused));
            pushed
        }

        fn clear_focus_if(&mut self, dead: &TestWindow) {
            if self.focused.as_ref() == Some(dead) {
                self.focused = None;
            }
        }

        fn exit_fullscreen(&mut self, output: &str) {
            if let Some(entry) = self.stage.take_fullscreen(output) {
                entry.window.exit_fullscreen_configure(entry.saved_size);
                self.stage.map(entry.window.clone(), entry.saved_location);
                if let Some(site) = self.pin_return.remove(output) {
                    self.stage.drop_from_focus_history(&entry.window);
                    self.stage.set_pin(&entry.window, site);
                    self.sync_pinned();
                }
            }
        }

        fn sync_pinned(&mut self) {
            let pinned: Vec<TestWindow> = self
                .stage
                .pinned_windows()
                .map(|(w, _)| w.clone())
                .collect();
            for w in pinned {
                let Some(pos) = self.stage.position_of(&w) else {
                    continue;
                };
                self.stage.set_position(&w, pos);
            }
        }

        #[allow(clippy::mutable_key_type)]
        fn auto_place(&self, new_w: i32, new_h: i32, vx: i32, vy: i32) -> CanvasLoc {
            let view = self.base + Point::from((vx, vy));
            let Some(anchor) = self.stage.focus_history().first().cloned() else {
                return view;
            };
            if !self.stage.contains(&anchor) {
                return view;
            }

            let mut rects: Vec<Rect> = Vec::new();
            let mut eligible: HashSet<usize> = HashSet::new();
            let mut eligible_rects: Vec<(TestWindow, SnapRect)> = Vec::new();
            let mut focused_idx = None;
            for win in self.stage.windows() {
                let Some(pos) = self.stage.position_of(win) else {
                    continue;
                };
                let size = StageElement::size(win);
                let idx = rects.len();
                rects.push(Rect {
                    x: pos.x(),
                    y: pos.y(),
                    w: size.w as f64,
                    h: size.h as f64,
                });
                if *win == anchor {
                    focused_idx = Some(idx);
                }
                if !win.is_widget()
                    && !win.is_suspended()
                    && !self.stage.is_fullscreen(win)
                    && !self.stage.is_pinned(win)
                {
                    eligible.insert(idx);
                    eligible_rects.push((
                        win.clone(),
                        SnapRect {
                            x_low: pos.x(),
                            x_high: pos.x() + size.w as f64,
                            y_low: pos.y(),
                            y_high: pos.y() + size.h as f64,
                        },
                    ));
                }
            }
            let Some(focused_idx) = focused_idx else {
                return view;
            };

            let Some((px, py)) = place_auto(
                &rects,
                focused_idx,
                &eligible,
                new_w as f64,
                new_h as f64,
                (view.x(), view.y()),
                GAP,
            ) else {
                return view;
            };

            let placed = SnapRect {
                x_low: px,
                x_high: px + new_w as f64,
                y_low: py,
                y_high: py + new_h as f64,
            };
            for r in &rects {
                let obstacle = SnapRect {
                    x_low: r.x,
                    x_high: r.x + r.w,
                    y_low: r.y,
                    y_high: r.y + r.h,
                };
                assert!(
                    !overlaps(&placed, &obstacle),
                    "auto-placed window overlaps an existing window"
                );
            }
            let community = cluster::cluster_of(&anchor, &eligible_rects, GAP);
            assert!(
                eligible_rects.iter().any(|(m, r)| community.contains(m)
                    && cluster::adjacent_side(&placed, r, GAP).is_some()),
                "auto-placed window not adjacent to the anchor's cluster"
            );

            CanvasLoc::rounded(Point::from((px, py)))
        }

        #[allow(clippy::mutable_key_type)]
        fn apply(&mut self, op: &Op) {
            match op {
                Op::MapNew { x, y, w, h } => {
                    let win = TestWindow::new(self.next_label);
                    self.next_label += 1;
                    win.set_size(Size::from((*w, *h)));
                    self.stage
                        .map(win.clone(), self.base + Point::from((*x, *y)));
                    self.stage.raise(&win);
                    self.stage.enforce_stacking();
                    self.windows.push(win);
                }
                Op::MapNewAutoPlaced { w, h, vx, vy } => {
                    let win = TestWindow::new(self.next_label);
                    self.next_label += 1;
                    win.set_size(Size::from((*w, *h)));
                    let pos = self.auto_place(*w, *h, *vx, *vy);
                    self.stage.map(win.clone(), pos);
                    self.stage.raise(&win);
                    self.stage.enforce_stacking();
                    self.windows.push(win);
                }
                Op::CloseWindow { idx } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if let Some(out) = self.stage.fullscreen_output_of(&w).map(str::to_owned) {
                        self.stage.take_fullscreen(&out);
                        self.pin_return.remove(&out);
                    }
                    w.kill();
                    self.stage.remove(&w);
                    self.fit_expect.remove(&w.label());
                    self.clear_focus_if(&w);
                }
                Op::CrashWindow { idx } => {
                    let Some(w) = self.pick(*idx) else { return };
                    w.kill();
                    self.stage.remove_from_history_matching(|x| x == &w);
                    if let Some(out) = self.stage.fullscreen_output_of(&w).map(str::to_owned) {
                        self.stage.take_fullscreen(&out);
                        self.pin_return.remove(&out);
                    }
                    let suspended_before: Vec<TestWindow> = self
                        .stage
                        .windows()
                        .filter(|x| x.is_suspended())
                        .cloned()
                        .collect();
                    self.stage.retain_alive();
                    for s in &suspended_before {
                        assert!(
                            self.stage.contains(s),
                            "retain_alive culled a suspended entry"
                        );
                    }
                    self.clear_focus_if(&w);
                }
                Op::Replace { idx } => {
                    let Some(old) = self.pick(*idx) else { return };
                    if !self.stage.contains(&old) || old.is_suspended() {
                        return;
                    }
                    if let Some(out) = self.stage.fullscreen_output_of(&old).map(str::to_owned) {
                        self.stage.take_fullscreen(&out);
                        self.pin_return.remove(&out);
                    }
                    self.stage.take_pin(&old);
                    self.stage.clear_fit(&old);
                    self.fit_expect.remove(&old.label());

                    let id_before = self.stage.id_of(&old).unwrap();
                    let idx_before = self.stage.windows().position(|w| *w == old).unwrap();

                    let suspended = TestWindow::new_suspended(self.next_label);
                    self.next_label += 1;
                    self.stage.replace(&old, suspended.clone());

                    old.kill();
                    self.stage.remove_from_history_matching(|w| *w == old);
                    self.clear_focus_if(&old);
                    self.windows.push(suspended.clone());

                    assert_eq!(
                        self.stage.id_of(&suspended),
                        Some(id_before),
                        "replace changed the ElementId"
                    );
                    assert_eq!(
                        self.stage.windows().position(|w| *w == suspended),
                        Some(idx_before),
                        "replace changed the z-order index"
                    );
                    assert!(!self.stage.contains(&old), "old element survived replace");
                }
                Op::AdoptRelaunch { idx } => {
                    let suspended: Vec<TestWindow> = self
                        .stage
                        .windows()
                        .filter(|w| w.is_suspended())
                        .cloned()
                        .collect();
                    if suspended.is_empty() {
                        return;
                    }
                    let target = suspended[idx % suspended.len()].clone();

                    let fresh = TestWindow::new(self.next_label);
                    self.next_label += 1;
                    fresh.set_size(StageElement::size(&target));
                    self.stage.map(fresh.clone(), self.base);
                    self.stage.raise(&fresh);
                    self.stage.enforce_stacking();
                    let fresh_id = self.stage.id_of(&fresh).unwrap();

                    let id_before = self.stage.id_of(&target).unwrap();
                    let idx_before = self.stage.windows().position(|w| *w == target).unwrap();

                    self.stage.remove(&fresh);
                    self.stage.replace(&target, fresh.clone());
                    self.clear_focus_if(&target);
                    self.windows.push(fresh.clone());

                    assert_eq!(
                        self.stage.id_of(&fresh),
                        Some(id_before),
                        "adoption changed the ElementId"
                    );
                    assert_eq!(
                        self.stage.windows().position(|w| *w == fresh),
                        Some(idx_before),
                        "adoption changed the z-order index"
                    );
                    assert!(
                        self.stage.window_by_id(fresh_id).is_none(),
                        "the fresh entry's discarded id still resolves"
                    );
                }
                Op::DismissSuspended { idx } => {
                    let suspended: Vec<TestWindow> = self
                        .stage
                        .windows()
                        .filter(|w| w.is_suspended())
                        .cloned()
                        .collect();
                    if suspended.is_empty() {
                        return;
                    }
                    let target = suspended[idx % suspended.len()].clone();
                    self.stage.remove(&target);
                    self.clear_focus_if(&target);
                }
                Op::SetParent { child, parent } => {
                    let (Some(c), Some(p)) = (self.pick(*child), self.pick(*parent)) else {
                        return;
                    };
                    if c != p && !c.is_suspended() && !p.is_suspended() {
                        c.set_parent(Some(p));
                    }
                }
                Op::MakeWidget { idx } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if w.is_suspended() {
                        return;
                    }
                    w.set_widget(true);
                    self.stage.drop_from_focus_history(&w);
                    self.stage.enforce_stacking();
                }
                Op::MakeModal { idx } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if w.is_suspended() {
                        return;
                    }
                    w.set_modal(true);
                }
                Op::RaiseAndFocus { idx } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if !self.stage.contains(&w) {
                        return;
                    }
                    self.raise_and_focus(&w.clone());
                }
                Op::HoverFocus { idx } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if !self.stage.contains(&w) || w.is_widget() {
                        return;
                    }
                    let z_before: Vec<TestWindow> = self.stage.windows().cloned().collect();
                    if let Some(target) = self.push_focus_as_focus_changed_would(&w.clone()) {
                        assert_eq!(
                            self.stage.focus_history().first(),
                            Some(&target),
                            "hover-focus left the hovered window off the MRU head"
                        );
                    }
                    assert_eq!(
                        z_before,
                        self.stage.windows().cloned().collect::<Vec<_>>(),
                        "hover-focus reordered the z-stack"
                    );
                }
                Op::ClickFocus { idx } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if !self.stage.contains(&w) {
                        return;
                    }
                    if w.is_widget() {
                        self.focused = Some(cycle_anchor(&w));
                        return;
                    }
                    let history_before: Vec<TestWindow> = self.stage.focus_history().to_vec();
                    match self.raise_and_focus(&w.clone()) {
                        Some(target) => assert_eq!(
                            self.stage.focus_history().first(),
                            Some(&target),
                            "click-focus left the clicked window off the MRU head"
                        ),
                        None => assert_eq!(
                            history_before,
                            self.stage.focus_history().to_vec(),
                            "click-focus of an ineligible target mutated the MRU"
                        ),
                    }
                }
                Op::MoveWindow { idx, dx, dy } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if w.is_widget()
                        || w.is_suspended()
                        || self.stage.is_fullscreen(&w)
                        || self.stage.is_pinned(&w)
                    {
                        return;
                    }
                    let Some(pos) = self.stage.position_of(&w) else {
                        return;
                    };
                    self.stage.map(w, pos + Point::from((*dx, *dy)));
                }
                Op::SnapAdjacent {
                    idx,
                    anchor,
                    side_sel,
                } => {
                    let (Some(w), Some(a)) = (self.pick(*idx), self.pick(*anchor)) else {
                        return;
                    };
                    if w == a
                        || w.is_widget()
                        || w.is_suspended()
                        || self.stage.is_fullscreen(&w)
                        || self.stage.is_pinned(&w)
                    {
                        return;
                    }
                    let Some(anchor_rect) = rect_of(&self.stage, &a) else {
                        return;
                    };
                    if !self.stage.contains(&w) {
                        return;
                    }
                    let size = StageElement::size(&w);
                    let side = [Side::Right, Side::Left, Side::Bottom, Side::Top][side_sel % 4];
                    let (w_f, h_f) = (f64::from(size.w), f64::from(size.h));
                    let pos = match side {
                        Side::Right => (anchor_rect.x_high + GAP, anchor_rect.y_low),
                        Side::Left => (anchor_rect.x_low - GAP - w_f, anchor_rect.y_low),
                        Side::Bottom => (anchor_rect.x_low, anchor_rect.y_high + GAP),
                        Side::Top => (anchor_rect.x_low, anchor_rect.y_low - GAP - h_f),
                    };
                    self.stage.map(w, CanvasLoc::rounded(Point::from(pos)));
                }
                Op::Cycle { backward } => {
                    let focused = self.focused.clone();
                    if let Some(target) = self.stage.cycle_step(*backward, focused.as_ref()) {
                        self.raise_and_focus(&target);
                    }
                }
                Op::EndCycle => self.stage.end_cycle(),
                Op::CancelCycle => self.stage.cancel_cycle(),
                Op::EnterFullscreen { idx, output } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if w.is_widget() || w.is_suspended() || !w.is_alive() {
                        return;
                    }
                    let key = self.output_at(*output);
                    if self
                        .stage
                        .fullscreen_on(&key)
                        .is_some_and(|fs| fs.window == w)
                    {
                        w.enter_fullscreen_configure(Size::from((1920, 1080)));
                        return;
                    }
                    if let Some(other) = self.stage.fullscreen_output_of(&w).map(str::to_owned)
                        && other != key
                    {
                        self.exit_fullscreen(&other);
                    }
                    if self.stage.fullscreen_on(&key).is_some() {
                        self.exit_fullscreen(&key);
                    }
                    let saved_size = if self.stage.is_fit(&w) {
                        StageElement::size(&w)
                    } else {
                        self.stage
                            .restore_size(&w)
                            .unwrap_or_else(|| StageElement::size(&w))
                    };
                    let saved_location = self.stage.position_of(&w).unwrap_or(self.base);
                    if let Some(site) = self.stage.take_pin(&w) {
                        self.pin_return.insert(key.clone(), site);
                    }
                    self.stage
                        .set_fullscreen(&key, w.clone(), saved_location, saved_size);
                    w.enter_fullscreen_configure(Size::from((1920, 1080)));
                    self.stage.map(w.clone(), self.base);
                    self.stage.raise(&w);
                    self.stage.enforce_stacking();
                }
                Op::ExitFullscreen { output } => {
                    let key = self.output_at(*output);
                    self.exit_fullscreen(&key);
                }
                Op::ToggleFit { idx } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if w.is_widget()
                        || w.is_suspended()
                        || self.stage.is_fullscreen(&w)
                        || self.stage.is_pinned(&w)
                        || !self.stage.contains(&w)
                    {
                        return;
                    }
                    let Some(pos) = self.stage.position_of(&w) else {
                        return;
                    };
                    if self.stage.is_fit(&w) {
                        let saved = self.stage.take_fit_saved_size(&w).unwrap();
                        assert_eq!(
                            Some(saved),
                            self.fit_expect.remove(&w.label()),
                            "unfit restored a different size than was saved at fit time"
                        );
                        w.exit_fit_configure(saved);
                        self.stage.map(w, pos);
                    } else {
                        let current = self
                            .stage
                            .restore_size(&w)
                            .unwrap_or_else(|| StageElement::size(&w));
                        self.stage.set_fit(&w, current);
                        self.fit_expect.insert(w.label(), current);
                        w.enter_fit_configure(Size::from((1000, 700)));
                        self.stage.map(w.clone(), pos);
                        self.raise_and_focus(&w);
                    }
                }
                Op::ToggleFillMembership { idx } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if w.is_widget()
                        || self.stage.is_fullscreen(&w)
                        || self.stage.is_pinned(&w)
                        || !self.stage.contains(&w)
                    {
                        return;
                    }
                    if self.stage.is_fill(&w) {
                        self.stage.take_fill_saved(&w);
                    } else {
                        let pos = self.stage.position_of(&w).unwrap_or(self.base);
                        let size = self
                            .stage
                            .fit_saved(&w)
                            .map_or_else(|| StageElement::size(&w), |saved| saved.size);
                        self.stage.set_fill(
                            &w,
                            size,
                            FillSaved {
                                pre_fill_position: pos,
                                filled_size: StageElement::size(&w),
                                viewport_bounds: SnapRect {
                                    x_low: self.base.x(),
                                    x_high: self.base.x() + 1920.0,
                                    y_low: self.base.y(),
                                    y_high: self.base.y() + 1080.0,
                                },
                                viewport_output: "harness".to_string(),
                                filled_at: pos,
                            },
                        );
                        self.stage.clear_fit(&w);
                        self.fit_expect.remove(&w.label());
                    }
                }
                Op::ResizeGrabEnd { idx, w: nw, h: nh } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if !self.stage.contains(&w) {
                        return;
                    }
                    if w.is_suspended() {
                        w.set_size(Size::from((*nw, *nh)));
                        return;
                    }
                    self.stage.clear_fit(&w);
                    self.fit_expect.remove(&w.label());
                    w.set_size(Size::from((*nw, *nh)));
                    self.stage.set_restore_size(&w, Size::from((*nw, *nh)));
                }
                Op::TogglePin { idx, output } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if !self.stage.contains(&w) || w.is_suspended() || self.stage.is_fullscreen(&w)
                    {
                        return;
                    }
                    if self.stage.take_pin(&w).is_some() {
                        let pos = self.stage.position_of(&w).unwrap_or(self.base);
                        self.stage.map(w, pos);
                    } else {
                        let out = self.output_at(*output);
                        self.stage.drop_from_focus_history(&w);
                        self.stage.set_pin(
                            &w,
                            PinnedSite {
                                output: out,
                                screen_pos: Point::from((10, 10)),
                            },
                        );
                    }
                }
                Op::RemoveOutput { output } => {
                    if self.live.is_empty() {
                        return;
                    }
                    let name = self.live[*output % self.live.len()].clone();
                    self.exit_fullscreen(&name);
                    self.live.retain(|o| o != &name);
                    if self.live.is_empty() {
                        self.placeholder = Some(name);
                    } else {
                        let to = self.live[0].clone();
                        self.reassign_orphaned_pinned(&to);
                    }
                }
                Op::AddOutput { output } => {
                    let name = OUTPUTS[*output % OUTPUTS.len()].to_string();
                    if self.live.contains(&name) {
                        return;
                    }
                    if let Some(ph) = self.placeholder.take() {
                        self.exit_fullscreen(&ph);
                        self.live.push(name.clone());
                        self.reassign_orphaned_pinned(&name);
                    } else {
                        self.live.push(name);
                    }
                }
                Op::MoveCluster { idx, dx, dy } => {
                    let Some(w) = self.pick(*idx) else { return };
                    if w.is_widget()
                        || w.is_suspended()
                        || self.stage.is_fullscreen(&w)
                        || self.stage.is_pinned(&w)
                    {
                        return;
                    }
                    let Some(primary_pos) = self.stage.position_of(&w) else {
                        return;
                    };
                    let rects = snap_rects(&self.stage);
                    let component = cluster::cluster_of(&w, &rects, GAP);
                    let mut members: Vec<(TestWindow, Point<f64, Logical>)> = component
                        .iter()
                        .filter(|m| *m != &w)
                        .filter_map(|m| {
                            self.stage
                                .position_of(m)
                                .map(|p| (m.clone(), p - primary_pos))
                        })
                        .collect();
                    members.sort_by_key(|(m, _)| m.label());
                    let new_loc = primary_pos + Point::from((*dx, *dy));
                    for (m, off) in &members {
                        self.stage.map(m.clone(), new_loc.moved_by(*off));
                    }
                    self.stage.map(w.clone(), new_loc);

                    for (m, off) in &members {
                        assert_eq!(
                            self.stage.position_of(m).unwrap()
                                - self.stage.position_of(&w).unwrap(),
                            *off,
                            "cluster drag broke a member offset"
                        );
                    }
                    let top: Vec<&TestWindow> = self.stage.windows().rev().take(1).collect();
                    assert_eq!(top[0], &w, "cluster drag left the primary below a member");
                }
                Op::ResizeCluster {
                    idx,
                    side_sel,
                    delta,
                } => {
                    self.resize_cluster(*idx, *side_sel, *delta);
                }
            }
        }

        #[allow(clippy::mutable_key_type)]
        fn resize_cluster(&mut self, idx: usize, side_sel: usize, delta: i32) {
            let Some(w) = self.pick(idx) else { return };
            if w.is_widget()
                || w.is_suspended()
                || self.stage.is_fullscreen(&w)
                || self.stage.is_pinned(&w)
            {
                return;
            }
            let Some(primary_rect) = rect_of(&self.stage, &w) else {
                return;
            };
            let Some(primary_pos) = self.stage.position_of(&w) else {
                return;
            };
            let size = StageElement::size(&w);
            let side = [Side::Right, Side::Left, Side::Bottom, Side::Top][side_sel % 4];
            let horizontal = matches!(side, Side::Right | Side::Left);
            let delta = if horizontal {
                delta.max(20 - size.w)
            } else {
                delta.max(20 - size.h)
            };
            if delta == 0 {
                return;
            }
            let (width_delta, height_delta) = if horizontal { (delta, 0) } else { (0, delta) };

            let rects = snap_rects(&self.stage);
            let full = cluster::cluster_of(&w, &rects, GAP);
            let rect_lookup: HashMap<TestWindow, SnapRect> = rects.iter().cloned().collect();

            let is_downstream = |r: &SnapRect| match side {
                Side::Right => r.x_low >= primary_rect.x_high,
                Side::Left => r.x_high <= primary_rect.x_low,
                Side::Bottom => r.y_low >= primary_rect.y_high,
                Side::Top => r.y_high <= primary_rect.y_low,
            };
            let mut shift_set: HashSet<TestWindow> = HashSet::new();
            let mut queue: Vec<TestWindow> = Vec::new();
            for (m, r) in &rects {
                if m != &w && cluster::adjacent_side(&primary_rect, r, GAP) == Some(side) {
                    shift_set.insert(m.clone());
                    queue.push(m.clone());
                }
            }
            let direct_neighbors: Vec<TestWindow> = queue.clone();
            while let Some(current) = queue.pop() {
                let Some(cur_rect) = rect_lookup.get(&current) else {
                    continue;
                };
                for (m, r) in &rects {
                    if m == &w || shift_set.contains(m) || !full.contains(m) {
                        continue;
                    }
                    if cluster::adjacent_side(cur_rect, r, GAP).is_some() && is_downstream(r) {
                        shift_set.insert(m.clone());
                        queue.push(m.clone());
                    }
                }
            }

            let mut members: Vec<(TestWindow, CanvasLoc, SnapRect)> = full
                .iter()
                .filter(|m| *m != &w)
                .filter_map(|m| {
                    let pos = self.stage.position_of(m)?;
                    let rect = rect_lookup.get(m)?;
                    Some((m.clone(), pos, *rect))
                })
                .collect();
            members.sort_by_key(|(m, _, _)| m.label());
            let classifications: Vec<ResizeClassification> = members
                .iter()
                .map(|(m, _, rect)| ResizeClassification {
                    axis_x: (horizontal && shift_set.contains(m)).then_some(side),
                    axis_y: (!horizontal && shift_set.contains(m)).then_some(side),
                    initial_rect: *rect,
                })
                .collect();

            let mut primary_cur = primary_rect;
            match side {
                Side::Right => primary_cur.x_high += width_delta as f64,
                Side::Left => primary_cur.x_low -= width_delta as f64,
                Side::Bottom => primary_cur.y_high += height_delta as f64,
                Side::Top => primary_cur.y_low -= height_delta as f64,
            }

            let (shifts, _bonds) = cluster::resolve_cluster_shifts(
                &classifications,
                width_delta,
                height_delta,
                GAP,
                &[],
                Some((primary_rect, primary_cur)),
            );

            let clean_before: HashSet<(u64, u64)> = {
                let mut all: Vec<(TestWindow, SnapRect)> =
                    members.iter().map(|(m, _, r)| (m.clone(), *r)).collect();
                all.push((w.clone(), primary_rect));
                let mut clean = HashSet::new();
                for (i, (a, ra)) in all.iter().enumerate() {
                    for (b, rb) in all.iter().skip(i + 1) {
                        if !overlaps(ra, rb) {
                            clean.insert((a.label().min(b.label()), a.label().max(b.label())));
                        }
                    }
                }
                clean
            };

            let mut shifts: Vec<_> = shifts.into_iter().collect();
            shifts.sort_by_key(|(i, _)| *i);
            for (i, (dx, dy)) in &shifts {
                let (m, initial_pos, _) = &members[*i];
                if !m.is_alive() {
                    continue;
                }
                self.stage
                    .map(m.clone(), *initial_pos + Point::from((*dx, *dy)));
            }
            let (new_pos, new_size) = match side {
                Side::Right => (primary_pos, Size::from((size.w + delta, size.h))),
                Side::Left => (
                    primary_pos - Point::from((delta, 0)),
                    Size::from((size.w + delta, size.h)),
                ),
                Side::Bottom => (primary_pos, Size::from((size.w, size.h + delta))),
                Side::Top => (
                    primary_pos - Point::from((0, delta)),
                    Size::from((size.w, size.h + delta)),
                ),
            };
            w.set_size(new_size);
            self.stage.map(w.clone(), new_pos);

            let new_primary_rect = rect_of(&self.stage, &w).unwrap();
            for m in &direct_neighbors {
                let Some(m_rect) = rect_of(&self.stage, m) else {
                    continue;
                };
                assert_eq!(
                    cluster::adjacent_side(&new_primary_rect, &m_rect, GAP),
                    Some(side),
                    "resize reflow broke a direct neighbor's snap gap"
                );
            }

            let mut all_after: Vec<(TestWindow, SnapRect)> = members
                .iter()
                .filter_map(|(m, _, _)| rect_of(&self.stage, m).map(|r| (m.clone(), r)))
                .collect();
            all_after.push((w.clone(), new_primary_rect));
            for (i, (a, ra)) in all_after.iter().enumerate() {
                for (b, rb) in all_after.iter().skip(i + 1) {
                    let key = (a.label().min(b.label()), a.label().max(b.label()));
                    if clean_before.contains(&key) {
                        assert!(
                            !overlaps(ra, rb),
                            "resize reflow created an overlap between {:?} and {:?}",
                            a,
                            b
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn removing_last_output_keeps_pins_on_placeholder() {
        let mut sim = Sim::new();
        sim.apply(&Op::MapNew {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        });
        sim.apply(&Op::TogglePin { idx: 0, output: 0 });
        assert_eq!(sim.stage.pin_of(&sim.windows[0]).unwrap().output, "OUT-0");

        sim.apply(&Op::RemoveOutput { output: 2 });
        sim.apply(&Op::RemoveOutput { output: 1 });
        assert_eq!(sim.live, ["OUT-0".to_string()]);
        assert_eq!(sim.stage.pin_of(&sim.windows[0]).unwrap().output, "OUT-0");

        sim.apply(&Op::RemoveOutput { output: 0 });
        assert!(sim.live.is_empty());
        assert_eq!(sim.placeholder.as_deref(), Some("OUT-0"));
        assert_eq!(sim.stage.pin_of(&sim.windows[0]).unwrap().output, "OUT-0");
        sim.verify_outputs();
    }

    #[test]
    fn removing_non_last_output_rebinds_pin_and_exits_fullscreen() {
        let mut sim = Sim::new();
        sim.apply(&Op::MapNew {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        });
        sim.apply(&Op::MapNew {
            x: 500,
            y: 0,
            w: 100,
            h: 100,
        });
        sim.apply(&Op::TogglePin { idx: 0, output: 2 });
        assert_eq!(sim.stage.pin_of(&sim.windows[0]).unwrap().output, "OUT-2");
        sim.apply(&Op::EnterFullscreen { idx: 1, output: 2 });
        assert!(sim.stage.fullscreen_on("OUT-2").is_some());

        sim.apply(&Op::RemoveOutput { output: 2 });
        assert!(!sim.live.iter().any(|o| o == "OUT-2"));
        assert!(sim.stage.fullscreen_on("OUT-2").is_none());
        assert!(!sim.stage.is_fullscreen(&sim.windows[1]));
        assert_eq!(sim.stage.pin_of(&sim.windows[0]).unwrap().output, "OUT-0");
        sim.verify_outputs();
    }

    #[test]
    fn reconnect_rebinds_orphaned_pins_and_clears_placeholder_fullscreen() {
        let mut sim = Sim::new();
        sim.apply(&Op::MapNew {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        });
        sim.apply(&Op::MapNew {
            x: 500,
            y: 0,
            w: 100,
            h: 100,
        });
        sim.apply(&Op::TogglePin { idx: 0, output: 0 });
        sim.apply(&Op::RemoveOutput { output: 2 });
        sim.apply(&Op::RemoveOutput { output: 1 });
        sim.apply(&Op::RemoveOutput { output: 0 });
        assert_eq!(sim.placeholder.as_deref(), Some("OUT-0"));
        assert_eq!(sim.stage.pin_of(&sim.windows[0]).unwrap().output, "OUT-0");

        sim.apply(&Op::EnterFullscreen { idx: 1, output: 0 });
        assert!(sim.stage.fullscreen_on("OUT-0").is_some());

        sim.apply(&Op::AddOutput { output: 1 });
        assert_eq!(sim.live, ["OUT-1".to_string()]);
        assert!(sim.placeholder.is_none());
        assert!(sim.stage.fullscreen_on("OUT-0").is_none());
        assert_eq!(sim.stage.pin_of(&sim.windows[0]).unwrap().output, "OUT-1");
        sim.verify_outputs();
    }

    proptest! {
        #[test]
        fn random_op_sequences_preserve_invariants(
            ops in proptest::collection::vec(op_strategy(), 1..80)
        ) {
            let mut sim = Sim::new();
            for op in &ops {
                sim.apply(op);
                sim.stage.verify_invariants();
                sim.verify_outputs();
                sim.verify_suspended();
            }
        }

        #[test]
        fn fit_fullscreen_round_trips_restore_saved_sizes(
            ops in proptest::collection::vec(op_strategy(), 1..80)
        ) {
            let mut sim = Sim::new();
            for op in &ops {
                sim.apply(op);
            }
            for output in OUTPUTS {
                sim.exit_fullscreen(output);
            }
            let windows: Vec<TestWindow> = sim.stage.windows().cloned().collect();
            for w in windows {
                if sim.stage.is_fit(&w) {
                    let saved = sim.stage.take_fit_saved_size(&w).unwrap();
                    prop_assert_eq!(Some(saved), sim.fit_expect.remove(&w.label()));
                    w.exit_fit_configure(saved);
                }
            }
            for w in &sim.windows {
                for c in w.sent_configures() {
                    if let SentConfigure::ExitFullscreen(s) | SentConfigure::ExitFit(s) = c {
                        prop_assert!(s.w > 0 && s.h > 0, "restore configure with empty size");
                    }
                }
            }
            sim.stage.verify_invariants();
            sim.verify_outputs();
            sim.verify_suspended();
        }

        #[test]
        fn op_sequences_far_out_match_them_near_the_origin(
            ops in proptest::collection::vec(op_strategy(), 1..80)
        ) {
            for side in [1.0, -1.0] {
                let mut near = Sim::at(side * NEAR_BASE);
                let mut far: Vec<Sim> = FAR_OFFSETS
                    .iter()
                    .map(|offset| Sim::at(side * (NEAR_BASE + offset)))
                    .collect();
                for op in &ops {
                    near.apply(op);
                    near.stage.verify_invariants();
                    let expected = near.seen_from_base();
                    for sim in &mut far {
                        sim.apply(op);
                        sim.stage.verify_invariants();
                        sim.verify_outputs();
                        sim.verify_suspended();
                        prop_assert_eq!(
                            sim.seen_from_base(),
                            expected.clone(),
                            "after {:?} at {:?}",
                            op,
                            sim.base
                        );
                    }
                }
            }
        }
    }
}

mod placement {
    use proptest::prelude::*;
    use smithay::utils::{Logical, Point, Size};

    use crate::canvas::CanvasLoc;
    use crate::layout::snap::SnapRect;
    use crate::stage::mock::TestWindow;
    use crate::stage::{FillSaved, FitPush, FitSaved, Stage, StageElement};

    const WINDOWS: usize = 3;
    const FIT_SIZE: (i32, i32) = (1000, 800);
    const FILL_AT: (i32, i32) = (-600, -400);
    const FILL_SIZE: (i32, i32) = (1400, 900);
    const FULLSCREEN_SIZE: (i32, i32) = (1920, 1080);
    const VIEW: [f64; 4] = [-700.0, -500.0, 1300.0, 600.0];

    type Delta = (i32, i32);
    type Edges = [f64; 4];

    #[derive(Debug, Clone)]
    enum Op {
        Capture(usize),
        Fit { w: usize, shift: Delta, push: bool },
        Unfit(usize),
        ClearFit(usize),
        Fill { w: usize, in_place: bool },
        Unfill(usize),
        Move { w: usize, by: Delta },
        Resize { w: usize, size: Delta },
        LateCommit { w: usize, size: Delta },
        Push { w: usize, by: Delta },
        Fullscreen(usize),
        Convert(usize),
        Adopt { w: usize, size: Delta },
    }

    fn op_strategy() -> impl Strategy<Value = Op> {
        let w = 0..WINDOWS;
        let delta = (-300..300i32, -300..300i32);
        let size = (25..400i32, 25..400i32).prop_map(|(w, h)| (2 * w, 2 * h));
        prop_oneof![
            w.clone().prop_map(Op::Capture),
            (w.clone(), delta.clone(), any::<bool>()).prop_map(|(w, shift, push)| Op::Fit {
                w,
                shift,
                push
            }),
            w.clone().prop_map(Op::Unfit),
            w.clone().prop_map(Op::ClearFit),
            (w.clone(), any::<bool>()).prop_map(|(w, in_place)| Op::Fill { w, in_place }),
            w.clone().prop_map(Op::Unfill),
            (w.clone(), delta.clone()).prop_map(|(w, by)| Op::Move { w, by }),
            (w.clone(), size.clone()).prop_map(|(w, size)| Op::Resize { w, size }),
            (w.clone(), size.clone()).prop_map(|(w, size)| Op::LateCommit { w, size }),
            (w.clone(), delta).prop_map(|(w, by)| Op::Push { w, by }),
            w.clone().prop_map(Op::Fullscreen),
            w.clone().prop_map(Op::Convert),
            (w, size).prop_map(|(w, size)| Op::Adopt { w, size }),
        ]
    }

    #[derive(Clone, Copy, Debug)]
    enum Layer {
        None,
        Fit {
            home: CanvasLoc,
            shift: Point<f64, Logical>,
            push: Option<[Edges; 2]>,
        },
        Fill {
            home: CanvasLoc,
            filled_at: CanvasLoc,
            filled_size: Size<i32, Logical>,
            view: Edges,
        },
    }

    struct Slot {
        window: TestWindow,
        stand_in: bool,
        configured: Size<i32, Logical>,
        own: Option<Size<i32, Logical>>,
        layer: Layer,
        fullscreen: Option<(CanvasLoc, Size<i32, Logical>)>,
    }

    struct Sim {
        stage: Stage<TestWindow>,
        slots: Vec<Slot>,
        next_label: u64,
    }

    fn size(s: Delta) -> Size<i32, Logical> {
        Size::from(s)
    }

    fn moved(loc: CanvasLoc, x: f64, y: f64) -> CanvasLoc {
        loc.moved_by(Point::from((x, y)))
    }

    fn recentred(loc: CanvasLoc, from: Size<i32, Logical>, to: Size<i32, Logical>) -> CanvasLoc {
        moved(
            loc,
            f64::from((from.w - to.w) / 2),
            f64::from((from.h - to.h) / 2),
        )
    }

    fn edges_of(loc: CanvasLoc, size: Size<i32, Logical>) -> Edges {
        let (x, y) = (loc.x(), loc.y());
        [x, y, x + f64::from(size.w), y + f64::from(size.h)]
    }

    fn rect(e: Edges) -> SnapRect {
        SnapRect {
            x_low: e[0],
            y_low: e[1],
            x_high: e[2],
            y_high: e[3],
        }
    }

    fn edges(r: &SnapRect) -> Edges {
        [r.x_low, r.y_low, r.x_high, r.y_high]
    }

    fn shifted(e: Edges, by: Delta) -> Edges {
        let (x, y) = (f64::from(by.0), f64::from(by.1));
        [e[0] + x, e[1] + y, e[2] + x, e[3] + y]
    }

    impl Sim {
        fn new() -> Self {
            let mut stage = Stage::new();
            let slots = (0..WINDOWS)
                .map(|i| {
                    let window = TestWindow::new(i as u64);
                    stage.map(window.clone(), (i as i32 * 500, 0));
                    Slot {
                        configured: window.size(),
                        window,
                        stand_in: false,
                        own: None,
                        layer: Layer::None,
                        fullscreen: None,
                    }
                })
                .collect();
            Self {
                stage,
                slots,
                next_label: WINDOWS as u64,
            }
        }

        fn label(&mut self) -> u64 {
            self.next_label += 1;
            self.next_label
        }

        fn position(&self, i: usize) -> CanvasLoc {
            self.stage.position_of(&self.slots[i].window).unwrap()
        }

        fn configure(&mut self, i: usize, size: Size<i32, Logical>) {
            self.slots[i].configured = size;
            self.slots[i].window.set_size(size);
        }

        fn apply(&mut self, op: &Op) {
            let i = match *op {
                Op::Capture(i)
                | Op::Fit { w: i, .. }
                | Op::Unfit(i)
                | Op::ClearFit(i)
                | Op::Fill { w: i, .. }
                | Op::Unfill(i)
                | Op::Move { w: i, .. }
                | Op::Resize { w: i, .. }
                | Op::LateCommit { w: i, .. }
                | Op::Push { w: i, .. }
                | Op::Fullscreen(i)
                | Op::Convert(i)
                | Op::Adopt { w: i, .. } => i,
            };
            let slot = &self.slots[i];
            let w = slot.window.clone();
            let committed = w.size();
            let output = format!("OUT-{i}");
            let fullscreen = slot.fullscreen.is_some();
            let placed = !slot.stand_in && !fullscreen;
            match *op {
                Op::Capture(_) if placed && !matches!(slot.layer, Layer::Fit { .. }) => {
                    self.stage.set_restore_size_if_missing(&w, committed);
                    let slot = &mut self.slots[i];
                    slot.own = slot.own.or(Some(committed));
                }
                Op::Fit { shift, push, .. }
                    if placed && !matches!(slot.layer, Layer::Fit { .. }) =>
                {
                    let pos = self.position(i);
                    let configured = slot.configured;
                    let own = self.stage.own_size(&w).unwrap_or(committed);
                    let shift = Point::from((f64::from(shift.0), f64::from(shift.1)));
                    let fitted =
                        moved(recentred(pos, configured, size(FIT_SIZE)), shift.x, shift.y);
                    let pushed = [edges_of(fitted, size(FIT_SIZE)), edges_of(pos, configured)];
                    self.stage.set_drawn_size(&w, Some(committed));
                    self.stage.set_fit(&w, FitSaved { size: own, shift });
                    if push {
                        let [fitted, home] = pushed.map(rect);
                        self.stage.set_fit_push(&w, FitPush { fitted, home });
                    }
                    self.stage.set_position(&w, fitted);
                    self.configure(i, size(FIT_SIZE));

                    let slot = &mut self.slots[i];
                    let own = *slot.own.get_or_insert(committed);
                    slot.layer = Layer::Fit {
                        home: recentred(pos, configured, own),
                        shift,
                        push: push.then_some(pushed),
                    };
                }
                Op::Unfit(_) if placed && matches!(slot.layer, Layer::Fit { .. }) => {
                    let Layer::Fit { home, .. } = slot.layer else {
                        unreachable!()
                    };
                    let own = slot.own;
                    let saved = self.stage.take_fit_saved(&w).unwrap();
                    let back = recentred(self.position(i), slot.configured, saved.size);
                    let back = moved(back, -saved.shift.x, -saved.shift.y);
                    assert_eq!((back, Some(saved.size)), (home, own), "unfit of {w:?}");
                    self.stage.set_position(&w, back);
                    self.configure(i, saved.size);
                    self.slots[i].layer = Layer::None;
                }
                Op::ClearFit(_) if placed && matches!(slot.layer, Layer::Fit { .. }) => {
                    self.stage.clear_fit(&w);
                    self.slots[i].layer = Layer::None;
                }
                Op::Fill { in_place, .. } if placed => {
                    let pos = self.position(i);
                    let configured = slot.configured;
                    let filled = self.stage.is_fill(&w);
                    let (pre_fill_position, own) = if in_place || filled {
                        (pos, configured)
                    } else {
                        let own = self.stage.own_size(&w).unwrap_or(committed);
                        let pre = match self.stage.fit_saved(&w) {
                            Some(fit) => {
                                let at = recentred(pos, configured, own);
                                moved(at, -fit.shift.x, -fit.shift.y)
                            }
                            None => pos,
                        };
                        (pre, own)
                    };
                    let (filled_at, filled_size) = if in_place {
                        (pos, configured)
                    } else {
                        (CanvasLoc::from(FILL_AT), size(FILL_SIZE))
                    };
                    self.stage.set_drawn_size(&w, Some(committed));
                    self.stage.set_fill(
                        &w,
                        own,
                        FillSaved {
                            pre_fill_position,
                            filled_size,
                            viewport_bounds: rect(VIEW),
                            viewport_output: output,
                            filled_at,
                        },
                    );
                    self.stage.set_position(&w, filled_at);
                    self.configure(i, filled_size);

                    let slot = &mut self.slots[i];
                    let home = match slot.layer {
                        _ if in_place || filled => {
                            slot.own = Some(configured);
                            pos
                        }
                        Layer::Fit { home, .. } => home,
                        _ => {
                            slot.own = slot.own.or(Some(committed));
                            pos
                        }
                    };
                    slot.layer = Layer::Fill {
                        home,
                        filled_at,
                        filled_size,
                        view: VIEW,
                    };
                }
                Op::Unfill(_) if placed && matches!(slot.layer, Layer::Fill { .. }) => {
                    let Layer::Fill { home, .. } = slot.layer else {
                        unreachable!()
                    };
                    let own = slot.own;
                    let saved = self.stage.take_fill_saved(&w).unwrap();
                    let back = self.stage.own_size(&w).unwrap_or(committed);
                    assert_eq!(
                        (saved.pre_fill_position, Some(back)),
                        (home, own),
                        "unfill of {w:?}"
                    );
                    self.stage.set_position(&w, saved.pre_fill_position);
                    self.configure(i, back);
                    self.slots[i].layer = Layer::None;
                }
                Op::Move { by, .. } if placed && by != (0, 0) => {
                    let to = moved(self.position(i), f64::from(by.0), f64::from(by.1));
                    self.stage.clear_fill(&w);
                    self.stage.set_position(&w, to);
                    let slot = &mut self.slots[i];
                    match &mut slot.layer {
                        Layer::Fit { home, .. } => {
                            *home = moved(*home, f64::from(by.0), f64::from(by.1));
                        }
                        Layer::Fill { filled_size, .. } => {
                            slot.own = Some(*filled_size);
                            slot.layer = Layer::None;
                        }
                        Layer::None => {}
                    }
                }
                Op::Resize { size: s, .. } if placed => {
                    self.stage.clear_fit(&w);
                    self.stage.clear_fill(&w);
                    self.stage.set_restore_size(&w, size(s));
                    self.configure(i, size(s));
                    let slot = &mut self.slots[i];
                    slot.own = Some(size(s));
                    slot.layer = Layer::None;
                }
                Op::LateCommit { size: s, .. } if !slot.stand_in => {
                    w.set_size(size(s));
                    if !self.stage.is_fit(&w)
                        && !self.stage.is_fill(&w)
                        && !self.stage.is_fullscreen(&w)
                    {
                        self.stage.set_restore_size(&w, size(s));
                    }
                    let slot = &mut self.slots[i];
                    if matches!(slot.layer, Layer::None) && slot.fullscreen.is_none() {
                        slot.own = Some(size(s));
                    }
                }
                Op::Push { by, .. } if placed => {
                    let d = Point::from((f64::from(by.0), f64::from(by.1)));
                    let to = self.position(i).moved_by(d);
                    self.stage.set_position(&w, to);
                    self.stage.translate_fit_and_fill(&w, d);
                    match &mut self.slots[i].layer {
                        Layer::None => {}
                        Layer::Fit { home, push, .. } => {
                            *home = home.moved_by(d);
                            if let Some(rects) = push {
                                *rects = rects.map(|e| shifted(e, by));
                            }
                        }
                        Layer::Fill {
                            home,
                            filled_at,
                            view,
                            ..
                        } => {
                            *home = home.moved_by(d);
                            *filled_at = filled_at.moved_by(d);
                            *view = shifted(*view, by);
                        }
                    }
                }
                Op::Fullscreen(_) if !slot.stand_in && !fullscreen => {
                    let pos = self.position(i);
                    let saved_size = if self.stage.is_fit(&w) || self.stage.is_fill(&w) {
                        slot.configured
                    } else {
                        self.stage.own_size(&w).unwrap_or(committed)
                    };
                    let expected = match slot.layer {
                        Layer::None => slot.own.unwrap_or(committed),
                        _ => slot.configured,
                    };
                    self.stage
                        .set_fullscreen(&output, w.clone(), pos, saved_size);
                    self.stage.set_position(&w, (0, 0));
                    self.configure(i, size(FULLSCREEN_SIZE));
                    self.slots[i].fullscreen = Some((pos, expected));
                }
                Op::Fullscreen(_) if fullscreen => {
                    let entry = self.stage.take_fullscreen(&output).unwrap();
                    assert_eq!(
                        Some((entry.saved_location, entry.saved_size)),
                        slot.fullscreen,
                        "fullscreen exit of {w:?}"
                    );
                    self.stage.set_position(&w, entry.saved_location);
                    self.configure(i, entry.saved_size);
                    self.slots[i].fullscreen = None;
                }
                Op::Convert(_) if placed => {
                    let stand_in = TestWindow::new_suspended(self.label());
                    let pos = self.position(i);
                    self.stage.convert(&w, stand_in.clone(), pos);
                    let slot = &mut self.slots[i];
                    slot.window = stand_in;
                    slot.stand_in = true;
                    slot.own = None;
                    slot.layer = Layer::None;
                }
                Op::Adopt { size: s, .. } if slot.stand_in => {
                    let fresh = TestWindow::new(self.label());
                    fresh.set_size(size(s));
                    self.stage.map(fresh.clone(), (5000, 5000));
                    self.stage.remove(&fresh);
                    self.stage.replace(&w, fresh.clone());
                    self.stage.set_restore_size_if_missing(&fresh, size(s));
                    let slot = &mut self.slots[i];
                    slot.window = fresh;
                    slot.stand_in = false;
                    slot.configured = size(s);
                    slot.own = Some(size(s));
                }
                _ => {}
            }
        }

        fn check(&self) {
            self.stage.verify_invariants();
            for slot in &self.slots {
                let w = &slot.window;
                assert!(!(self.stage.is_fit(w) && self.stage.is_fill(w)));
                assert_eq!(self.stage.own_size(w), slot.own, "own size of {w:?}");
                if slot.stand_in {
                    assert_eq!(self.stage.drawn_size(w), None, "drawn size of {w:?}");
                }
                let fit = self.stage.fit_saved(w);
                let push = self
                    .stage
                    .fit_push(w)
                    .map(|p| [edges(&p.fitted), edges(&p.home)]);
                let fill = self.stage.fill_saved(w).map(|s| {
                    (
                        s.pre_fill_position,
                        s.filled_at,
                        s.filled_size,
                        edges(&s.viewport_bounds),
                    )
                });
                let restore = match slot.layer {
                    Layer::None => {
                        assert!(fit.is_none() && fill.is_none(), "layer of {w:?}");
                        slot.own
                    }
                    Layer::Fit { shift, push: p, .. } => {
                        let expected = slot.own.map(|size| FitSaved { size, shift });
                        assert_eq!((fit, push), (expected, p), "fit of {w:?}");
                        slot.own
                    }
                    Layer::Fill {
                        home,
                        filled_at,
                        filled_size,
                        view,
                    } => {
                        let expected = (home, filled_at, filled_size, view);
                        assert_eq!(fill, Some(expected), "fill of {w:?}");
                        Some(filled_size)
                    }
                };
                assert_eq!(self.stage.restore_size(w), restore, "restore size of {w:?}");
            }
        }
    }

    proptest! {
        #[test]
        fn placement_follows_the_model(
            ops in proptest::collection::vec(op_strategy(), 1..60)
        ) {
            let mut sim = Sim::new();
            for op in &ops {
                sim.apply(op);
                sim.check();
            }
        }
    }
}
