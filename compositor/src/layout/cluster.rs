use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;

use crate::layout::snap::SnapRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    #[allow(dead_code)]
    pub fn opposite(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
        }
    }
}

pub fn adjacent_side(a: &SnapRect, b: &SnapRect, gap: f64) -> Option<Side> {
    const EPS: f64 = 1.0;

    let y_overlap = a.y_low < b.y_high && b.y_low < a.y_high;
    let x_overlap = a.x_low < b.x_high && b.x_low < a.x_high;

    if y_overlap {
        if ((a.x_high + gap) - b.x_low).abs() <= EPS {
            return Some(Side::Right);
        }
        if (a.x_low - (b.x_high + gap)).abs() <= EPS {
            return Some(Side::Left);
        }
    }
    if x_overlap {
        if ((a.y_high + gap) - b.y_low).abs() <= EPS {
            return Some(Side::Bottom);
        }
        if (a.y_low - (b.y_high + gap)).abs() <= EPS {
            return Some(Side::Top);
        }
    }

    None
}

#[derive(Clone, Copy, Debug)]
pub struct ResizeClassification {
    pub axis_x: Option<Side>,
    pub axis_y: Option<Side>,
    pub initial_rect: SnapRect,
}

pub type ShiftsAndBonds = (HashMap<usize, (i32, i32)>, Vec<(usize, usize)>);

#[allow(clippy::type_complexity)]
pub fn resolve_cluster_shifts(
    members: &[ResizeClassification],
    width_delta: i32,
    height_delta: i32,
    gap: f64,
    existing_bonds: &[(usize, usize)],
    primary: Option<(SnapRect, SnapRect)>,
) -> ShiftsAndBonds {
    let mut shifts: HashMap<usize, (i32, i32)> = HashMap::new();
    let empty_bonds = Vec::new();
    if members.is_empty() {
        return (shifts, empty_bonds);
    }

    for (i, m) in members.iter().enumerate() {
        let dx = match m.axis_x {
            Some(Side::Right) => width_delta,
            Some(Side::Left) => -width_delta,
            _ => 0,
        };
        let dy = match m.axis_y {
            Some(Side::Bottom) => height_delta,
            Some(Side::Top) => -height_delta,
            _ => 0,
        };
        if dx != 0 || dy != 0 {
            shifts.insert(i, (dx, dy));
        }
    }

    for &(m_idx, n_idx) in existing_bonds {
        if m_idx >= members.len() || n_idx >= members.len() {
            continue;
        }
        let (mdx, mdy) = shifts.get(&m_idx).copied().unwrap_or((0, 0));
        let m_init = &members[m_idx].initial_rect;
        let m_cur = translate_rect(m_init, mdx, mdy);
        let n_init = &members[n_idx].initial_rect;
        let (ndx, ndy) = shifts.get(&n_idx).copied().unwrap_or((0, 0));

        let n_cur = translate_rect(n_init, ndx, ndy);

        let mut new_ndx = ndx;
        let mut new_ndy = ndy;

        if n_init.x_low >= m_init.x_high && y_overlap(&m_cur, &n_cur) {
            new_ndx = (m_cur.x_high + gap - n_init.x_low).ceil() as i32;
        } else if n_init.x_high <= m_init.x_low && y_overlap(&m_cur, &n_cur) {
            new_ndx = (m_cur.x_low - gap - n_init.x_high).floor() as i32;
        }
        if n_init.y_low >= m_init.y_high && x_overlap(&m_cur, &n_cur) {
            new_ndy = (m_cur.y_high + gap - n_init.y_low).ceil() as i32;
        } else if n_init.y_high <= m_init.y_low && x_overlap(&m_cur, &n_cur) {
            new_ndy = (m_cur.y_low - gap - n_init.y_high).floor() as i32;
        }

        if (new_ndx, new_ndy) != (ndx, ndy) {
            shifts.insert(n_idx, (new_ndx, new_ndy));
        }
    }

    if shifts.is_empty() && primary.is_none() {
        return (shifts, empty_bonds);
    }

    let mut new_bonds: Vec<(usize, usize)> = Vec::new();
    let mut new_bonds_set: HashSet<(usize, usize)> = HashSet::new();

    for _ in 0..(members.len() * 2) {
        let mut changed = false;

        if let Some((ref p_init, ref p_cur)) = primary {
            for (j, n_entry) in members.iter().enumerate() {
                let (jdx, jdy) = shifts.get(&j).copied().unwrap_or((0, 0));
                let n_cur = translate_rect(&n_entry.initial_rect, jdx, jdy);
                let push =
                    compute_push_from_primary(p_init, p_cur, &n_entry.initial_rect, &n_cur, gap);
                if push != (0, 0) {
                    let new = (jdx + push.0, jdy + push.1);
                    if new != (jdx, jdy) {
                        shifts.insert(j, new);
                        changed = true;
                    }
                }
            }
        }

        for (i, m_entry) in members.iter().enumerate() {
            let Some(&(idx, idy)) = shifts.get(&i) else {
                continue;
            };
            if idx == 0 && idy == 0 {
                continue;
            }
            let m_init = m_entry.initial_rect;
            let m_cur = translate_rect(&m_init, idx, idy);

            for (j, n_entry) in members.iter().enumerate() {
                if j == i {
                    continue;
                }
                let (jdx, jdy) = shifts.get(&j).copied().unwrap_or((0, 0));
                let n_init = n_entry.initial_rect;
                let n_cur = translate_rect(&n_init, jdx, jdy);

                let push = compute_push(&m_init, &m_cur, &n_init, &n_cur, (idx, idy), gap);
                if push == (0, 0) {
                    continue;
                }
                let new = (jdx + push.0, jdy + push.1);
                if new != (jdx, jdy) {
                    shifts.insert(j, new);
                    if new_bonds_set.insert((i, j)) {
                        new_bonds.push((i, j));
                    }
                    changed = true;
                }
            }
        }

        if !changed {
            break;
        }
    }

    (shifts, new_bonds)
}

pub(crate) fn translate_rect(r: &SnapRect, dx: i32, dy: i32) -> SnapRect {
    SnapRect {
        x_low: r.x_low + dx as f64,
        x_high: r.x_high + dx as f64,
        y_low: r.y_low + dy as f64,
        y_high: r.y_high + dy as f64,
    }
}

fn y_overlap(a: &SnapRect, b: &SnapRect) -> bool {
    a.y_low < b.y_high && b.y_low < a.y_high
}

fn x_overlap(a: &SnapRect, b: &SnapRect) -> bool {
    a.x_low < b.x_high && b.x_low < a.x_high
}

fn compute_push(
    m_init: &SnapRect,
    m_cur: &SnapRect,
    n_init: &SnapRect,
    n_cur: &SnapRect,
    (mdx, mdy): (i32, i32),
    gap: f64,
) -> (i32, i32) {
    let mut push = (0, 0);

    if mdx > 0 && n_init.x_low >= m_init.x_high && y_overlap(m_cur, n_cur) {
        let encroach = m_cur.x_high + gap - n_cur.x_low;
        if encroach > 0.0 {
            push.0 = encroach.ceil() as i32;
        }
    } else if mdx < 0 && n_init.x_high <= m_init.x_low && y_overlap(m_cur, n_cur) {
        let encroach = m_cur.x_low - gap - n_cur.x_high;
        if encroach < 0.0 {
            push.0 = encroach.floor() as i32;
        }
    }

    if mdy > 0 && n_init.y_low >= m_init.y_high && x_overlap(m_cur, n_cur) {
        let encroach = m_cur.y_high + gap - n_cur.y_low;
        if encroach > 0.0 {
            push.1 = encroach.ceil() as i32;
        }
    } else if mdy < 0 && n_init.y_high <= m_init.y_low && x_overlap(m_cur, n_cur) {
        let encroach = m_cur.y_low - gap - n_cur.y_high;
        if encroach < 0.0 {
            push.1 = encroach.floor() as i32;
        }
    }

    push
}

fn compute_push_from_primary(
    p_init: &SnapRect,
    p_cur: &SnapRect,
    n_init: &SnapRect,
    n_cur: &SnapRect,
    gap: f64,
) -> (i32, i32) {
    let mut push = (0i32, 0i32);

    if n_init.x_low >= p_init.x_high && y_overlap(p_cur, n_cur) {
        let encroach = p_cur.x_high + gap - n_cur.x_low;
        if encroach > 0.0 {
            push.0 = encroach.ceil() as i32;
        }
    }
    if n_init.x_high <= p_init.x_low && y_overlap(p_cur, n_cur) {
        let encroach = p_cur.x_low - gap - n_cur.x_high;
        if encroach < 0.0 {
            push.0 = encroach.floor() as i32;
        }
    }
    if n_init.y_low >= p_init.y_high && x_overlap(p_cur, n_cur) {
        let encroach = p_cur.y_high + gap - n_cur.y_low;
        if encroach > 0.0 {
            push.1 = encroach.ceil() as i32;
        }
    }
    if n_init.y_high <= p_init.y_low && x_overlap(p_cur, n_cur) {
        let encroach = p_cur.y_low - gap - n_cur.y_high;
        if encroach < 0.0 {
            push.1 = encroach.floor() as i32;
        }
    }

    push
}

pub fn cluster_of<W>(root: &W, windows: &[(W, SnapRect)], gap: f64) -> HashSet<W>
where
    W: Clone + Eq + Hash,
{
    let rects: HashMap<&W, &SnapRect> = windows.iter().map(|(w, r)| (w, r)).collect();

    let mut visited: HashSet<W> = HashSet::new();
    let mut queue: VecDeque<W> = VecDeque::new();
    visited.insert(root.clone());
    queue.push_back(root.clone());

    while let Some(w) = queue.pop_front() {
        let Some(w_rect) = rects.get(&w) else {
            continue;
        };
        for (other, other_rect) in windows {
            if visited.contains(other) {
                continue;
            }
            if adjacent_side(w_rect, other_rect, gap).is_some() {
                visited.insert(other.clone());
                queue.push_back(other.clone());
            }
        }
    }

    visited
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x_low: f64, y_low: f64, w: f64, h: f64) -> SnapRect {
        SnapRect {
            x_low,
            x_high: x_low + w,
            y_low,
            y_high: y_low + h,
        }
    }

    #[test]
    fn right_edge_with_gap() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(104.0, 20.0, 50.0, 50.0);
        assert_eq!(adjacent_side(&a, &b, 4.0), Some(Side::Right));
    }

    #[test]
    fn left_edge_with_gap() {
        let a = rect(200.0, 10.0, 80.0, 80.0);
        let b = rect(100.0, 20.0, 96.0, 50.0);
        assert_eq!(adjacent_side(&a, &b, 4.0), Some(Side::Left));
    }

    #[test]
    fn bottom_edge_with_gap() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(20.0, 108.0, 60.0, 60.0);
        assert_eq!(adjacent_side(&a, &b, 8.0), Some(Side::Bottom));
    }

    #[test]
    fn top_edge_with_gap() {
        let a = rect(10.0, 200.0, 80.0, 80.0);
        let b = rect(20.0, 100.0, 60.0, 92.0);
        assert_eq!(adjacent_side(&a, &b, 8.0), Some(Side::Top));
    }

    #[test]
    fn corner_touch_not_adjacent() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(100.0, 100.0, 50.0, 50.0);
        assert_eq!(adjacent_side(&a, &b, 0.0), None);
    }

    #[test]
    fn diagonal_gap_not_adjacent() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(108.0, 108.0, 80.0, 80.0);
        assert_eq!(adjacent_side(&a, &b, 8.0), None);
    }

    #[test]
    fn wrong_distance_not_adjacent() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(200.0, 20.0, 50.0, 50.0);
        assert_eq!(adjacent_side(&a, &b, 4.0), None);
    }

    #[test]
    fn sub_pixel_drift_tolerated() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(104.4, 20.0, 50.0, 50.0);
        assert_eq!(adjacent_side(&a, &b, 4.0), Some(Side::Right));
    }

    #[test]
    fn one_pixel_integer_drift_tolerated() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(105.0, 20.0, 50.0, 50.0);
        assert_eq!(adjacent_side(&a, &b, 4.0), Some(Side::Right));
        let c = rect(103.0, 20.0, 50.0, 50.0);
        assert_eq!(adjacent_side(&a, &c, 4.0), Some(Side::Right));
    }

    #[test]
    fn two_pixel_drift_rejected() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(106.0, 20.0, 50.0, 50.0);
        assert_eq!(adjacent_side(&a, &b, 4.0), None);
    }

    #[test]
    fn parallel_flush_but_perp_disjoint_not_adjacent() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(104.0, 300.0, 50.0, 50.0);
        assert_eq!(adjacent_side(&a, &b, 4.0), None);
    }

    #[test]
    fn cluster_chain_abc() {
        let ws = vec![
            ("a", rect(0.0, 0.0, 100.0, 100.0)),
            ("b", rect(104.0, 0.0, 100.0, 100.0)),
            ("c", rect(208.0, 0.0, 100.0, 100.0)),
        ];
        assert_eq!(cluster_of(&"a", &ws, 4.0), HashSet::from(["a", "b", "c"]));
    }

    #[test]
    fn cluster_chain_splits_when_c_moves_away() {
        let mut ws = vec![
            ("a", rect(0.0, 0.0, 100.0, 100.0)),
            ("b", rect(104.0, 0.0, 100.0, 100.0)),
            ("c", rect(208.0, 0.0, 100.0, 100.0)),
        ];
        ws[2].1 = rect(500.0, 0.0, 100.0, 100.0);
        assert_eq!(cluster_of(&"a", &ws, 4.0), HashSet::from(["a", "b"]));
    }

    #[test]
    fn cluster_diamond_no_double_visit() {
        let ws = vec![
            ("a", rect(0.0, 0.0, 100.0, 100.0)),
            ("b", rect(104.0, 0.0, 100.0, 100.0)),
            ("c", rect(0.0, 104.0, 100.0, 100.0)),
            ("d", rect(104.0, 104.0, 100.0, 100.0)),
        ];
        assert_eq!(
            cluster_of(&"a", &ws, 4.0),
            HashSet::from(["a", "b", "c", "d"])
        );
    }

    #[test]
    fn cluster_singleton_isolated_window() {
        let ws = vec![
            ("a", rect(0.0, 0.0, 100.0, 100.0)),
            ("b", rect(500.0, 0.0, 100.0, 100.0)),
        ];
        assert_eq!(cluster_of(&"a", &ws, 4.0), HashSet::from(["a"]));
    }

    #[test]
    fn cluster_middle_of_chain_walks_both_directions() {
        let ws = vec![
            ("a", rect(0.0, 0.0, 100.0, 100.0)),
            ("b", rect(104.0, 0.0, 100.0, 100.0)),
            ("c", rect(208.0, 0.0, 100.0, 100.0)),
        ];
        assert_eq!(cluster_of(&"b", &ws, 4.0), HashSet::from(["a", "b", "c"]));
    }

    fn classify(axis_x: Option<Side>, axis_y: Option<Side>, r: SnapRect) -> ResizeClassification {
        ResizeClassification {
            axis_x,
            axis_y,
            initial_rect: r,
        }
    }

    #[test]
    fn resize_shifts_static_only_right_chain() {
        let members = vec![
            classify(Some(Side::Right), None, rect(104.0, 0.0, 100.0, 100.0)),
            classify(Some(Side::Right), None, rect(208.0, 0.0, 100.0, 100.0)),
        ];
        let (shifts, _) = resolve_cluster_shifts(&members, 30, 0, 4.0, &[], None);
        assert_eq!(shifts.len(), 2);
        assert_eq!(shifts[&0], (30, 0));
        assert_eq!(shifts[&1], (30, 0));
    }

    #[test]
    fn resize_shifts_left_chain_negates_width_delta() {
        let members = vec![classify(
            Some(Side::Left),
            None,
            rect(-104.0, 0.0, 100.0, 100.0),
        )];
        let (shifts, _) = resolve_cluster_shifts(&members, 20, 0, 4.0, &[], None);
        assert_eq!(shifts[&0], (-20, 0));
    }

    #[test]
    fn resize_shifts_zero_delta_produces_no_shifts() {
        let members = vec![
            classify(Some(Side::Right), None, rect(104.0, 0.0, 100.0, 100.0)),
            classify(None, None, rect(0.0, 104.0, 100.0, 100.0)),
        ];
        assert!(
            resolve_cluster_shifts(&members, 0, 0, 4.0, &[], None)
                .0
                .is_empty()
        );
    }

    #[test]
    fn resize_cascade_pulls_in_overlap_on_shrink() {
        let members = vec![
            classify(None, None, rect(0.0, 0.0, 100.0, 100.0)),
            classify(Some(Side::Right), None, rect(104.0, 0.0, 100.0, 100.0)),
        ];
        let (shifts, _) = resolve_cluster_shifts(&members, -30, 0, 4.0, &[], None);
        assert_eq!(shifts[&1], (-30, 0), "E gets the static shift");
        assert_eq!(
            shifts[&0],
            (-30, 0),
            "D pushed by -30 because E.x_low - gap is 30 past D.x_high",
        );
    }

    #[test]
    fn resize_cascade_propagates_transitively() {
        let members = vec![
            classify(None, None, rect(0.0, 0.0, 40.0, 40.0)),
            classify(None, None, rect(44.0, 0.0, 40.0, 40.0)),
            classify(Some(Side::Right), None, rect(88.0, 0.0, 40.0, 40.0)),
        ];
        let (shifts, _) = resolve_cluster_shifts(&members, -50, 0, 4.0, &[], None);
        assert_eq!(shifts.len(), 3);
        assert_eq!(shifts[&0], (-50, 0));
        assert_eq!(shifts[&1], (-50, 0));
        assert_eq!(shifts[&2], (-50, 0));
    }

    #[test]
    fn resize_cascade_leaves_non_overlapping_members_alone() {
        let members = vec![
            classify(Some(Side::Right), None, rect(104.0, 0.0, 100.0, 100.0)),
            classify(None, None, rect(0.0, 500.0, 100.0, 100.0)),
        ];
        let (shifts, _) = resolve_cluster_shifts(&members, 20, 0, 4.0, &[], None);
        assert_eq!(shifts.len(), 1);
        assert_eq!(shifts[&0], (20, 0));
        assert!(!shifts.contains_key(&1));
    }

    #[test]
    fn resize_shifts_corner_drag_member_in_both_axes() {
        let members = vec![classify(
            Some(Side::Right),
            Some(Side::Bottom),
            rect(104.0, 104.0, 100.0, 100.0),
        )];
        let (shifts, _) = resolve_cluster_shifts(&members, 25, 15, 4.0, &[], None);
        assert_eq!(shifts[&0], (25, 15));
    }

    #[test]
    fn push_engages_at_snap_contact_not_overlap() {
        let members = vec![
            classify(Some(Side::Right), None, rect(104.0, 0.0, 100.0, 100.0)),
            classify(None, None, rect(258.0, 0.0, 100.0, 100.0)),
        ];

        let (shifts, _) = resolve_cluster_shifts(&members, 50, 0, 4.0, &[], None);
        assert_eq!(shifts[&0], (50, 0));
        assert!(
            shifts.get(&1).is_none_or(|s| *s == (0, 0)),
            "N not pushed at snap contact: {:?}",
            shifts.get(&1),
        );

        let (shifts, _) = resolve_cluster_shifts(&members, 51, 0, 4.0, &[], None);
        assert_eq!(shifts[&0], (51, 0));
        assert_eq!(
            shifts[&1],
            (1, 0),
            "N pushed by exactly the encroachment (1), not by B's full travel (51)",
        );
    }

    #[test]
    fn push_direction_guard_ignores_backward_neighbors() {
        let members = vec![
            classify(Some(Side::Right), None, rect(104.0, 0.0, 100.0, 100.0)),
            classify(None, None, rect(0.0, 104.0, 100.0, 100.0)),
            classify(Some(Side::Right), None, rect(104.0, 104.0, 100.0, 100.0)),
        ];
        let (shifts, _) = resolve_cluster_shifts(&members, 20, 0, 4.0, &[], None);
        assert_eq!(shifts[&0], (20, 0), "B shifts right");
        assert!(
            shifts.get(&1).is_none_or(|s| *s == (0, 0)),
            "C stays put — direction guard blocks backward pushes",
        );
        assert_eq!(shifts[&2], (20, 0), "D shifts right");
    }

    #[test]
    fn push_resolves_shifted_vs_shifted_collision() {
        let members = vec![
            classify(Some(Side::Left), None, rect(0.0, 0.0, 100.0, 200.0)),
            classify(None, Some(Side::Bottom), rect(104.0, 104.0, 100.0, 96.0)),
        ];
        let (shifts, _) = resolve_cluster_shifts(&members, -20, -20, 4.0, &[], None);
        assert_eq!(shifts[&0], (20, 0), "A gets Left-chain static shift");
        assert_eq!(
            shifts[&1],
            (20, -20),
            "C gets Bottom static + cascaded +20 push from A's rightward motion",
        );
    }

    #[test]
    fn push_no_cross_axis_oscillation() {
        let members = vec![
            classify(Some(Side::Left), None, rect(0.0, 0.0, 100.0, 400.0)),
            classify(None, Some(Side::Bottom), rect(104.0, 200.0, 100.0, 200.0)),
        ];
        let (shifts, _) = resolve_cluster_shifts(&members, -30, -50, 4.0, &[], None);
        assert_eq!(shifts[&0], (30, 0), "A shifts right (Left chain)");
        assert_eq!(
            shifts[&1],
            (30, -50),
            "C shifts up (Bottom chain) + cascaded push from A's right motion",
        );
    }

    #[test]
    fn bond_forms_on_push_and_persists() {
        let members = vec![
            classify(Some(Side::Right), None, rect(0.0, 0.0, 100.0, 100.0)),
            classify(None, None, rect(154.0, 0.0, 100.0, 100.0)),
        ];
        let mut bonds = Vec::new();
        let (shifts, new_bonds) = resolve_cluster_shifts(&members, 60, 0, 4.0, &bonds, None);
        assert_eq!(shifts[&0], (60, 0));
        assert_eq!(shifts[&1], (10, 0));
        assert!(!new_bonds.is_empty(), "bond should form on first push");
        bonds.extend(new_bonds);

        let (shifts2, _) = resolve_cluster_shifts(&members, 60, 0, 4.0, &bonds, None);
        assert_eq!(shifts2[&1], (10, 0));
    }

    #[test]
    fn bonded_member_follows_reversal_past_initial() {
        let members = vec![
            classify(Some(Side::Right), None, rect(0.0, 0.0, 100.0, 100.0)),
            classify(None, None, rect(154.0, 0.0, 100.0, 100.0)),
        ];
        let mut bonds = Vec::new();
        let (_, new_bonds) = resolve_cluster_shifts(&members, 60, 0, 4.0, &bonds, None);
        bonds.extend(new_bonds);

        let (shifts, _) = resolve_cluster_shifts(&members, -20, 0, 4.0, &bonds, None);
        assert_eq!(shifts[&0], (-20, 0));
        assert_eq!(shifts[&1], (-70, 0), "N follows M past its own initial");
    }

    #[test]
    fn bond_chain_propagates_transitively() {
        let members = vec![
            classify(Some(Side::Right), None, rect(0.0, 0.0, 40.0, 40.0)),
            classify(None, None, rect(44.0, 0.0, 40.0, 40.0)),
            classify(None, None, rect(88.0, 0.0, 40.0, 40.0)),
        ];
        let mut bonds = Vec::new();
        let (_, new_bonds) = resolve_cluster_shifts(&members, 50, 0, 4.0, &bonds, None);
        bonds.extend(new_bonds);
        assert!(bonds.len() >= 2, "both bonds should form");

        let (shifts, _) = resolve_cluster_shifts(&members, -10, 0, 4.0, &bonds, None);
        assert_eq!(shifts[&0], (-10, 0));
        assert_eq!(shifts[&1], (34 - 44, 0));
        assert_eq!(shifts[&2], (78 - 88, 0));
    }

    #[test]
    fn push_respects_primary_rect() {
        let members = vec![classify(None, None, rect(104.0, 0.0, 100.0, 100.0))];
        let p_init = rect(0.0, 0.0, 100.0, 100.0);
        let p_cur = rect(0.0, 0.0, 150.0, 100.0);
        let (shifts, _) = resolve_cluster_shifts(&members, 0, 0, 4.0, &[], Some((p_init, p_cur)));
        assert_eq!(
            shifts[&0],
            (50, 0),
            "A pushed by 50 to stay flush with grown primary"
        );
    }

    #[test]
    fn primary_push_cascades_to_downstream() {
        let members = vec![
            classify(None, None, rect(104.0, 0.0, 40.0, 40.0)),
            classify(None, None, rect(148.0, 0.0, 40.0, 40.0)),
        ];
        let p_init = rect(0.0, 0.0, 100.0, 40.0);
        let p_cur = rect(0.0, 0.0, 150.0, 40.0);
        let (shifts, _) = resolve_cluster_shifts(&members, 0, 0, 4.0, &[], Some((p_init, p_cur)));
        assert_eq!(shifts[&0], (50, 0), "A pushed by primary");
        assert_eq!(shifts[&1], (50, 0), "B cascades from A");
    }

    #[test]
    fn primary_static_edge_blocks_cascade() {
        let members = vec![
            classify(None, None, rect(104.0, -104.0, 100.0, 100.0)),
            classify(None, Some(Side::Bottom), rect(104.0, 104.0, 100.0, 100.0)),
        ];
        let p_init = rect(104.0, 0.0, 100.0, 100.0);
        let p_cur = rect(104.0, 0.0, 100.0, 300.0);

        let bonds = vec![(1, 0)];

        let (shifts, _) =
            resolve_cluster_shifts(&members, 0, 200, 4.0, &bonds, Some((p_init, p_cur)));

        assert_eq!(shifts[&1], (0, 200), "D shifts down with C's bottom edge");

        let a_dy = shifts.get(&0).map_or(0, |s| s.1);
        let a_y_high_shifted = -4.0 + a_dy as f64;
        assert!(
            a_y_high_shifted <= p_cur.y_low - 4.0,
            "A must not overlap the primary's top edge (got a_y_high={a_y_high_shifted}, p_cur.y_low={})",
            p_cur.y_low,
        );
    }

    #[test]
    fn bond_expires_when_perpendicular_overlap_lost() {
        let members = vec![
            classify(Some(Side::Left), None, rect(0.0, 0.0, 100.0, 100.0)),
            classify(None, Some(Side::Bottom), rect(0.0, 104.0, 100.0, 100.0)),
        ];
        let mut bonds = Vec::new();

        let (shifts1, new_bonds) = resolve_cluster_shifts(&members, 0, -60, 4.0, &bonds, None);
        assert_eq!(shifts1[&1], (0, -60), "N shifts up");
        assert!(shifts1.get(&0).is_some_and(|s| s.1 < 0), "M pushed up by N");
        assert!(!new_bonds.is_empty(), "bond should form when N pushes M");
        bonds.extend(new_bonds);

        let (shifts2, _) = resolve_cluster_shifts(&members, 200, -60, 4.0, &bonds, None);
        let m_shift = shifts2.get(&0).copied().unwrap_or((0, 0));
        assert_eq!(m_shift.0, -200, "M shifts left by -200");
        assert_eq!(
            m_shift.1, 0,
            "M should have no vertical shift — stale bond must not fire"
        );
    }

    #[test]
    fn unbonded_member_still_stops_at_initial() {
        let members = vec![
            classify(Some(Side::Right), None, rect(0.0, 0.0, 100.0, 100.0)),
            classify(None, None, rect(500.0, 0.0, 100.0, 100.0)),
        ];
        let mut bonds = Vec::new();
        let (shifts, new_bonds) = resolve_cluster_shifts(&members, 30, 0, 4.0, &bonds, None);
        assert!(!shifts.contains_key(&1), "N not pushed (too far)");
        assert!(new_bonds.is_empty());
        bonds.extend(new_bonds);

        let (shifts2, _) = resolve_cluster_shifts(&members, -10, 0, 4.0, &bonds, None);
        assert!(!shifts2.contains_key(&1), "N still at initial, no bond");
    }

    const QUARTER_GAP: f64 = 4.25;

    #[test]
    fn a_bond_rounds_its_follower_outward_at_a_fractional_gap() {
        let m = rect(0.0, 0.0, 100.0, 100.0);
        let follow = |n: SnapRect| {
            let members = [classify(None, None, m), classify(None, None, n)];
            resolve_cluster_shifts(&members, 0, 0, QUARTER_GAP, &[(0, 1)], None)
                .0
                .get(&1)
                .copied()
        };
        assert_eq!(
            [
                follow(rect(102.0, 0.0, 50.0, 50.0)),
                follow(rect(-52.0, 0.0, 50.0, 50.0)),
                follow(rect(0.0, 102.0, 50.0, 50.0)),
                follow(rect(0.0, -52.0, 50.0, 50.0)),
            ],
            [Some((3, 0)), Some((-3, 0)), Some((0, 3)), Some((0, -3))]
        );
    }

    #[test]
    fn a_push_rounds_outward_at_a_fractional_gap() {
        let m = rect(0.0, 0.0, 100.0, 100.0);
        let push = |axis_x: Option<Side>, axis_y: Option<Side>, n: SnapRect| {
            let members = [classify(axis_x, axis_y, m), classify(None, None, n)];
            resolve_cluster_shifts(&members, 10, 10, QUARTER_GAP, &[], None)
                .0
                .get(&1)
                .copied()
        };
        assert_eq!(
            [
                push(Some(Side::Right), None, rect(105.0, 0.0, 50.0, 50.0)),
                push(Some(Side::Left), None, rect(-55.0, 0.0, 50.0, 50.0)),
                push(None, Some(Side::Bottom), rect(0.0, 105.0, 50.0, 50.0)),
                push(None, Some(Side::Top), rect(0.0, -55.0, 50.0, 50.0)),
            ],
            [Some((10, 0)), Some((-10, 0)), Some((0, 10)), Some((0, -10))]
        );
    }

    #[test]
    fn a_primary_push_rounds_outward_at_a_fractional_gap() {
        let p_init = rect(0.0, 0.0, 100.0, 100.0);
        let push = |p_cur: SnapRect, n: SnapRect| {
            let members = [classify(None, None, n)];
            resolve_cluster_shifts(&members, 0, 0, QUARTER_GAP, &[], Some((p_init, p_cur)))
                .0
                .get(&0)
                .copied()
        };
        assert_eq!(
            [
                push(rect(0.0, 0.0, 110.0, 100.0), rect(105.0, 0.0, 50.0, 50.0)),
                push(rect(-10.0, 0.0, 110.0, 100.0), rect(-55.0, 0.0, 50.0, 50.0)),
                push(rect(0.0, 0.0, 100.0, 110.0), rect(0.0, 105.0, 50.0, 50.0)),
                push(rect(0.0, -10.0, 100.0, 110.0), rect(0.0, -55.0, 50.0, 50.0)),
            ],
            [Some((10, 0)), Some((-10, 0)), Some((0, 10)), Some((0, -10))]
        );
    }
}
