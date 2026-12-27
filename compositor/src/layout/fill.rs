use super::snap::SnapRect;

pub fn fill_rect(
    current: SnapRect,
    obstacles: &[SnapRect],
    bounds: SnapRect,
    bounds_inset: f64,
    gap: f64,
    min_size: (f64, f64),
    max_size: (f64, f64),
) -> Option<SnapRect> {
    let b = bounds.inset(bounds_inset);
    if !current.overlaps(&b) {
        return None;
    }

    let clamped = SnapRect {
        x_low: current.x_low.max(b.x_low),
        x_high: current.x_high.min(b.x_high),
        y_low: current.y_low.max(b.y_low),
        y_high: current.y_high.min(b.y_high),
    };

    let resolved = resolve_overlaps(clamped, obstacles, gap, min_size);

    let active: Vec<SnapRect> = obstacles
        .iter()
        .copied()
        .filter(|o| !o.overlaps(&resolved))
        .collect();

    let hv = grow(resolved, &active, b, gap, true);
    let vh = grow(resolved, &active, b, gap, false);
    let target = if area(vh) > area(hv) { vh } else { hv };

    Some(apply_constraints(target, resolved, min_size, max_size))
}

fn resolve_overlaps(
    mut c: SnapRect,
    obstacles: &[SnapRect],
    gap: f64,
    min_size: (f64, f64),
) -> SnapRect {
    let min_w = if min_size.0 > 0.0 { min_size.0 } else { 1.0 };
    let min_h = if min_size.1 > 0.0 { min_size.1 } else { 1.0 };

    let mut order: Vec<&SnapRect> = obstacles.iter().collect();
    order.sort_by(|a, b| {
        a.x_low
            .total_cmp(&b.x_low)
            .then_with(|| a.y_low.total_cmp(&b.y_low))
            .then_with(|| a.x_high.total_cmp(&b.x_high))
            .then_with(|| a.y_high.total_cmp(&b.y_high))
    });

    for o in order {
        if !c.overlaps(o) {
            continue;
        }
        let pulls = [
            (
                SnapRect {
                    x_high: o.x_low - gap,
                    ..c
                },
                (o.x_low - gap) - c.x_low,
                c.x_high - (o.x_low - gap),
                min_w,
            ),
            (
                SnapRect {
                    x_low: o.x_high + gap,
                    ..c
                },
                c.x_high - (o.x_high + gap),
                (o.x_high + gap) - c.x_low,
                min_w,
            ),
            (
                SnapRect {
                    y_high: o.y_low - gap,
                    ..c
                },
                (o.y_low - gap) - c.y_low,
                c.y_high - (o.y_low - gap),
                min_h,
            ),
            (
                SnapRect {
                    y_low: o.y_high + gap,
                    ..c
                },
                c.y_high - (o.y_high + gap),
                (o.y_high + gap) - c.y_low,
                min_h,
            ),
        ];
        let best = pulls
            .into_iter()
            .filter(|&(_, extent, travel, min)| travel > 0.0 && extent >= min)
            .min_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((resolved, ..)) = best {
            c = resolved;
        }
    }
    c
}

fn area(r: SnapRect) -> f64 {
    (r.x_high - r.x_low) * (r.y_high - r.y_low)
}

fn grow(
    clamped: SnapRect,
    obstacles: &[SnapRect],
    bounds: SnapRect,
    gap: f64,
    horizontal_first: bool,
) -> SnapRect {
    let mut r = clamped;
    if horizontal_first {
        grow_horizontal(&mut r, obstacles, bounds, gap);
        grow_vertical(&mut r, obstacles, bounds, gap);
    } else {
        grow_vertical(&mut r, obstacles, bounds, gap);
        grow_horizontal(&mut r, obstacles, bounds, gap);
    }
    r
}

fn grow_horizontal(r: &mut SnapRect, obstacles: &[SnapRect], bounds: SnapRect, gap: f64) {
    let mut max_left = f64::NEG_INFINITY;
    let mut min_right = f64::INFINITY;
    for o in obstacles {
        if o.y_high + gap <= r.y_low || o.y_low - gap >= r.y_high {
            continue;
        }
        if o.x_high <= r.x_low {
            max_left = max_left.max(o.x_high + gap);
        } else if o.x_low >= r.x_high {
            min_right = min_right.min(o.x_low - gap);
        } else {
            if o.x_high > r.x_high {
                min_right = min_right.min(r.x_high);
            }
            if o.x_low < r.x_low {
                max_left = max_left.max(r.x_low);
            }
        }
    }
    r.x_low = r.x_low.min(max_left.max(bounds.x_low));
    r.x_high = r.x_high.max(min_right.min(bounds.x_high));
}

fn grow_vertical(r: &mut SnapRect, obstacles: &[SnapRect], bounds: SnapRect, gap: f64) {
    let mut max_top = f64::NEG_INFINITY;
    let mut min_bottom = f64::INFINITY;
    for o in obstacles {
        if o.x_high + gap <= r.x_low || o.x_low - gap >= r.x_high {
            continue;
        }
        if o.y_high <= r.y_low {
            max_top = max_top.max(o.y_high + gap);
        } else if o.y_low >= r.y_high {
            min_bottom = min_bottom.min(o.y_low - gap);
        } else {
            if o.y_high > r.y_high {
                min_bottom = min_bottom.min(r.y_high);
            }
            if o.y_low < r.y_low {
                max_top = max_top.max(r.y_low);
            }
        }
    }
    r.y_low = r.y_low.min(max_top.max(bounds.y_low));
    r.y_high = r.y_high.max(min_bottom.min(bounds.y_high));
}

fn apply_constraints(
    target: SnapRect,
    resolved: SnapRect,
    min_size: (f64, f64),
    max_size: (f64, f64),
) -> SnapRect {
    let target_w = target.x_high - target.x_low;
    let target_h = target.y_high - target.y_low;
    let w = clamp_axis(target_w, min_size.0, max_size.0);
    let h = clamp_axis(target_h, min_size.1, max_size.1);
    let x_low = anchor_low(target.x_low, target.x_high, resolved.x_low, w, target_w);
    let y_low = anchor_low(target.y_low, target.y_high, resolved.y_low, h, target_h);
    SnapRect {
        x_low,
        x_high: x_low + w,
        y_low,
        y_high: y_low + h,
    }
}

fn clamp_axis(len: f64, min: f64, max: f64) -> f64 {
    let lo = if min > 0.0 { min } else { 1.0 };
    let hi = if max > 0.0 { max } else { f64::INFINITY };
    len.max(lo).min(hi)
}

fn anchor_low(
    target_low: f64,
    target_high: f64,
    resolved_low: f64,
    len: f64,
    target_len: f64,
) -> f64 {
    if len < target_len {
        resolved_low.min(target_high - len).max(target_low)
    } else {
        target_low
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn rect(x_low: f64, y_low: f64, w: f64, h: f64) -> SnapRect {
        SnapRect {
            x_low,
            x_high: x_low + w,
            y_low,
            y_high: y_low + h,
        }
    }

    const UNCONSTRAINED: (f64, f64) = (0.0, 0.0);

    fn room() -> SnapRect {
        rect(0.0, 0.0, 1000.0, 1000.0)
    }

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn rect_approx(a: SnapRect, b: SnapRect) -> bool {
        approx(a.x_low, b.x_low)
            && approx(a.x_high, b.x_high)
            && approx(a.y_low, b.y_low)
            && approx(a.y_high, b.y_high)
    }

    #[test]
    fn no_obstacles_grows_to_inset_bounds() {
        let cur = rect(400.0, 400.0, 100.0, 100.0);
        let out = fill_rect(cur, &[], room(), 10.0, 10.0, UNCONSTRAINED, UNCONSTRAINED).unwrap();
        assert!(rect_approx(out, rect(10.0, 10.0, 980.0, 980.0)));
    }

    #[test]
    fn right_obstacle_stops_at_gap() {
        let cur = rect(100.0, 400.0, 100.0, 100.0);
        let neighbor = rect(600.0, 300.0, 200.0, 300.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 590.0), "x_high = {}", out.x_high);
        assert!(approx(out.x_low, 10.0));
        assert!(approx(out.y_low, 10.0));
        assert!(approx(out.y_high, 990.0));
    }

    #[test]
    fn neighbor_closer_than_gap_edge_never_pulls_inward() {
        let cur = rect(100.0, 400.0, 400.0, 100.0);
        let neighbor = rect(505.0, 300.0, 200.0, 300.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 500.0), "x_high = {}", out.x_high);
    }

    #[test]
    fn fully_containing_obstacle_is_ignored() {
        let cur = rect(400.0, 400.0, 200.0, 200.0);
        let enclosing = rect(300.0, 300.0, 400.0, 400.0);
        let out = fill_rect(
            cur,
            &[enclosing],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(rect_approx(out, rect(10.0, 10.0, 980.0, 980.0)));
    }

    #[test]
    fn partial_overlap_resolves_to_gap_then_grows() {
        let cur = rect(400.0, 400.0, 200.0, 100.0);
        let neighbor = rect(550.0, 300.0, 200.0, 300.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 540.0), "x_high = {}", out.x_high);
        assert!(approx(out.x_low, 10.0), "x_low = {}", out.x_low);
        assert!(approx(out.y_low, 10.0));
        assert!(approx(out.y_high, 990.0));
    }

    #[test]
    fn left_partial_overlap_resolves_to_gap() {
        let cur = rect(400.0, 400.0, 200.0, 200.0);
        let neighbor = rect(250.0, 300.0, 200.0, 400.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_low, 460.0), "x_low = {}", out.x_low);
        assert!(approx(out.x_high, 990.0));
        assert!(approx(out.y_low, 10.0));
        assert!(approx(out.y_high, 990.0));
    }

    #[test]
    fn minimal_travel_edge_is_chosen() {
        let cur = rect(400.0, 400.0, 200.0, 200.0);
        let neighbor = rect(580.0, 550.0, 200.0, 200.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 570.0), "x_high = {}", out.x_high);
        assert!(approx(out.y_high, 990.0), "y_high = {}", out.y_high);
    }

    #[test]
    fn tie_break_prefers_x_high() {
        let cur = rect(400.0, 400.0, 200.0, 200.0);
        let neighbor = rect(590.0, 590.0, 200.0, 200.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 580.0), "x_high = {}", out.x_high);
        assert!(approx(out.y_high, 990.0), "y_high = {}", out.y_high);
    }

    #[test]
    fn min_size_can_block_every_resolving_pull() {
        let cur = rect(400.0, 400.0, 200.0, 200.0);
        let neighbor = rect(550.0, 300.0, 200.0, 400.0);

        let free = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(free.x_high, 540.0), "x_high = {}", free.x_high);

        let blocked = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            (200.0, 0.0),
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(rect_approx(blocked, rect(10.0, 10.0, 980.0, 980.0)));
    }

    #[test]
    fn two_overlaps_resolved_in_one_pass() {
        let cur = rect(400.0, 400.0, 200.0, 200.0);
        let right = rect(550.0, 300.0, 200.0, 600.0);
        let below = rect(300.0, 550.0, 600.0, 200.0);
        let out = fill_rect(
            cur,
            &[right, below],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 540.0), "x_high = {}", out.x_high);
        assert!(approx(out.y_high, 540.0), "y_high = {}", out.y_high);
        assert!(approx(out.x_low, 10.0));
        assert!(approx(out.y_low, 10.0));
    }

    #[test]
    fn shrink_rechecks_incidentally_resolved_obstacle() {
        let cur = rect(400.0, 400.0, 200.0, 200.0);
        let first = rect(500.0, 300.0, 300.0, 400.0);
        let second = rect(520.0, 550.0, 300.0, 300.0);
        let out = fill_rect(
            cur,
            &[first, second],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 490.0), "x_high = {}", out.x_high);
        assert!(approx(out.y_high, 990.0), "y_high = {}", out.y_high);
    }

    #[test]
    fn neighbor_below_within_gap_does_not_block_horizontal_growth() {
        let cur = rect(100.0, 100.0, 100.0, 100.0);
        let neighbor = rect(100.0, 205.0, 100.0, 200.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_low, 10.0), "x_low = {}", out.x_low);
        assert!(approx(out.x_high, 990.0), "x_high = {}", out.x_high);
        assert!(approx(out.y_low, 10.0), "y_low = {}", out.y_low);
        assert!(approx(out.y_high, 200.0), "y_high = {}", out.y_high);
    }

    #[test]
    fn straddler_protruding_right_freezes_only_right_growth() {
        let cur = rect(100.0, 100.0, 100.0, 100.0);
        let neighbor = rect(150.0, 205.0, 250.0, 200.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 200.0), "x_high = {}", out.x_high);
        assert!(approx(out.x_low, 10.0), "x_low = {}", out.x_low);
    }

    #[test]
    fn straddler_protruding_left_freezes_only_left_growth() {
        let cur = rect(100.0, 100.0, 100.0, 100.0);
        let neighbor = rect(50.0, 205.0, 100.0, 200.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_low, 100.0), "x_low = {}", out.x_low);
        assert!(approx(out.x_high, 990.0), "x_high = {}", out.x_high);
    }

    #[test]
    fn straddler_exactly_gap_away_does_not_freeze() {
        let cur = rect(100.0, 100.0, 100.0, 100.0);
        let neighbor = rect(150.0, 210.0, 250.0, 200.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 990.0), "x_high = {}", out.x_high);
        assert!(approx(out.x_low, 10.0), "x_low = {}", out.x_low);
    }

    #[test]
    fn diagonal_within_gap_margin_blocks() {
        let cur = rect(100.0, 100.0, 100.0, 100.0);
        let neighbor = rect(600.0, 205.0, 200.0, 200.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_high, 590.0), "x_high = {}", out.x_high);
    }

    #[test]
    fn l_shaped_free_space_picks_larger_area_axis_order() {
        let cur = rect(100.0, 100.0, 100.0, 100.0);
        let obstacle = rect(400.0, 300.0, 590.0, 690.0);
        let out = fill_rect(
            cur,
            &[obstacle],
            room(),
            10.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(!out.overlaps(&obstacle));
        assert!(
            approx(out.y_low, 10.0) && approx(out.y_high, 990.0),
            "{out:?}"
        );
        assert!(approx(out.x_high, 390.0), "x_high = {}", out.x_high);
    }

    #[test]
    fn partially_out_window_shrinks_back_to_bounds() {
        let cur = rect(-200.0, -200.0, 400.0, 400.0);
        let out = fill_rect(cur, &[], room(), 10.0, 10.0, UNCONSTRAINED, UNCONSTRAINED).unwrap();
        assert!(rect_approx(out, rect(10.0, 10.0, 980.0, 980.0)));
    }

    #[test]
    fn fully_outside_returns_none() {
        let cur = rect(1200.0, 1200.0, 100.0, 100.0);
        assert!(fill_rect(cur, &[], room(), 10.0, 10.0, UNCONSTRAINED, UNCONSTRAINED).is_none());
    }

    #[test]
    fn min_size_floor_anchors_low_edge() {
        let cur = rect(400.0, 400.0, 100.0, 100.0);
        let out = fill_rect(cur, &[], room(), 10.0, 10.0, (2000.0, 0.0), UNCONSTRAINED).unwrap();
        assert!(approx(out.x_low, 10.0), "x_low = {}", out.x_low);
        assert!(approx(out.x_high - out.x_low, 2000.0));
    }

    #[test]
    fn max_size_cap_keeps_left_edge() {
        let cur = rect(10.0, 400.0, 100.0, 100.0);
        let out = fill_rect(cur, &[], room(), 10.0, 10.0, UNCONSTRAINED, (300.0, 0.0)).unwrap();
        assert!(approx(out.x_low, 10.0), "x_low = {}", out.x_low);
        assert!(approx(out.x_high, 310.0), "x_high = {}", out.x_high);
    }

    #[test]
    fn respects_gap_against_bounds() {
        let cur = rect(400.0, 400.0, 100.0, 100.0);
        let out = fill_rect(cur, &[], room(), 25.0, 25.0, UNCONSTRAINED, UNCONSTRAINED).unwrap();
        assert!(approx(out.x_low, 25.0) && approx(out.x_high, 975.0));
        assert!(approx(out.y_low, 25.0) && approx(out.y_high, 975.0));
    }

    #[test]
    fn zero_bounds_inset_reaches_the_room_edge_but_keeps_the_gap_from_a_neighbor() {
        let cur = rect(400.0, 400.0, 100.0, 100.0);
        let neighbor = rect(600.0, 300.0, 200.0, 300.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            0.0,
            10.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_low, 0.0), "x_low = {}", out.x_low);
        assert!(approx(out.x_high, 590.0), "x_high = {}", out.x_high);
        assert!(approx(out.y_low, 0.0), "y_low = {}", out.y_low);
        assert!(approx(out.y_high, 1000.0), "y_high = {}", out.y_high);
    }

    #[test]
    fn negative_bounds_inset_grows_the_frame_past_the_room() {
        let cur = rect(400.0, 400.0, 100.0, 100.0);
        let out = fill_rect(cur, &[], room(), -5.0, 0.0, UNCONSTRAINED, UNCONSTRAINED).unwrap();
        assert!(rect_approx(out, rect(-5.0, -5.0, 1010.0, 1010.0)));
    }

    #[test]
    fn bounds_inset_larger_than_the_gap_still_yields_to_a_closer_neighbor() {
        let cur = rect(400.0, 400.0, 100.0, 100.0);
        let neighbor = rect(600.0, 300.0, 200.0, 300.0);
        let out = fill_rect(
            cur,
            &[neighbor],
            room(),
            25.0,
            5.0,
            UNCONSTRAINED,
            UNCONSTRAINED,
        )
        .unwrap();
        assert!(approx(out.x_low, 25.0), "x_low = {}", out.x_low);
        assert!(approx(out.x_high, 595.0), "x_high = {}", out.x_high);
        assert!(approx(out.y_low, 25.0), "y_low = {}", out.y_low);
        assert!(approx(out.y_high, 975.0), "y_high = {}", out.y_high);
    }

    fn any_rect() -> impl Strategy<Value = SnapRect> {
        (
            -500.0..500.0f64,
            -500.0..500.0f64,
            20.0..600.0f64,
            20.0..600.0f64,
        )
            .prop_map(|(x, y, w, h)| rect(x, y, w, h))
    }

    fn inset_bounds(bounds: SnapRect, inset: f64) -> SnapRect {
        SnapRect {
            x_low: bounds.x_low + inset,
            x_high: bounds.x_high - inset,
            y_low: bounds.y_low + inset,
            y_high: bounds.y_high - inset,
        }
    }

    fn within(inner: SnapRect, outer: SnapRect) -> bool {
        const EPS: f64 = 1e-6;
        inner.x_low >= outer.x_low - EPS
            && inner.x_high <= outer.x_high + EPS
            && inner.y_low >= outer.y_low - EPS
            && inner.y_high <= outer.y_high + EPS
    }

    fn contains(inner: SnapRect, outer: SnapRect) -> bool {
        const EPS: f64 = 1e-6;
        inner.x_low <= outer.x_low + EPS
            && inner.x_high >= outer.x_high - EPS
            && inner.y_low <= outer.y_low + EPS
            && inner.y_high >= outer.y_high - EPS
    }

    proptest! {
        #[test]
        fn result_within_bounds_only_keeps_unresolvable_overlaps(
            current in any_rect(),
            obstacles in prop::collection::vec(any_rect(), 0..6),
            gap in 0.0..30.0f64,
        ) {
            let bounds = rect(-800.0, -800.0, 1600.0, 1600.0);
            if let Some(out) = fill_rect(current, &obstacles, bounds, gap, gap, UNCONSTRAINED, UNCONSTRAINED) {
                let b = inset_bounds(bounds, gap);
                prop_assert!(within(out, b), "result {out:?} escaped inset bounds {b:?}");

                let clamped = SnapRect {
                    x_low: current.x_low.max(b.x_low),
                    x_high: current.x_high.min(b.x_high),
                    y_low: current.y_low.max(b.y_low),
                    y_high: current.y_high.min(b.y_high),
                };
                let resolved = resolve_overlaps(clamped, &obstacles, gap, UNCONSTRAINED);
                prop_assert!(contains(out, resolved), "result {out:?} lost resolved rect {resolved:?}");

                for o in &obstacles {
                    if !resolved.overlaps(o) {
                        prop_assert!(!out.overlaps(o), "result {out:?} overlaps resolvable obstacle {o:?}");
                    }
                }
            }
        }

        #[test]
        fn result_within_bounds_inset_independently_of_the_obstacle_gap(
            current in any_rect(),
            obstacles in prop::collection::vec(any_rect(), 0..6),
            bounds_inset in 0.0..30.0f64,
            gap in 0.0..30.0f64,
        ) {
            let bounds = rect(-800.0, -800.0, 1600.0, 1600.0);
            if let Some(out) = fill_rect(current, &obstacles, bounds, bounds_inset, gap, UNCONSTRAINED, UNCONSTRAINED) {
                let b = inset_bounds(bounds, bounds_inset);
                prop_assert!(within(out, b), "result {out:?} escaped inset bounds {b:?}");
            }
        }

        #[test]
        fn idempotent_from_steady_state(
            current in any_rect(),
            obstacles in prop::collection::vec(any_rect(), 0..6),
            gap in 0.0..30.0f64,
        ) {
            let bounds = rect(-800.0, -800.0, 1600.0, 1600.0);
            if let Some(first) = fill_rect(current, &obstacles, bounds, gap, gap, UNCONSTRAINED, UNCONSTRAINED) {
                if obstacles.iter().all(|o| !first.overlaps(o)) {
                    let second = fill_rect(first, &obstacles, bounds, gap, gap, UNCONSTRAINED, UNCONSTRAINED)
                        .expect("filled rect still intersects bounds");
                    prop_assert!(rect_approx(first, second), "not idempotent: {first:?} -> {second:?}");
                }
            }
        }
    }
}
