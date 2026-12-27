use std::collections::{HashSet, VecDeque};

use crate::layout::cluster::adjacent_side;
use crate::layout::snap::SnapRect;

const VIEWPORT_DEADZONE: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn x_high(&self) -> f64 {
        self.x + self.w
    }
    pub fn y_high(&self) -> f64 {
        self.y + self.h
    }
    pub fn cx(&self) -> f64 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f64 {
        self.y + self.h / 2.0
    }
    fn to_snap(self) -> SnapRect {
        SnapRect {
            x_low: self.x,
            x_high: self.x_high(),
            y_low: self.y,
            y_high: self.y_high(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    Right,
    Bottom,
    Left,
    Top,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum FitMode {
    Full,
    Partial,
}

pub fn place_auto(
    windows: &[Rect],
    focused_idx: usize,
    cluster_eligible: &HashSet<usize>,
    new_w: f64,
    new_h: f64,
    viewport_center: (f64, f64),
    gap: f64,
) -> Option<(f64, f64)> {
    place_auto_within(
        windows,
        focused_idx,
        cluster_eligible,
        new_w,
        new_h,
        viewport_center,
        gap,
        |_| true,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn place_auto_within(
    windows: &[Rect],
    focused_idx: usize,
    cluster_eligible: &HashSet<usize>,
    new_w: f64,
    new_h: f64,
    viewport_center: (f64, f64),
    gap: f64,
    fits: impl Fn((f64, f64)) -> bool,
) -> Option<(f64, f64)> {
    let place = |m: &Rect, m_idx, edge, mode| {
        try_place(m, windows, m_idx, new_w, new_h, edge, mode, gap).filter(|&pos| fits(pos))
    };
    if focused_idx >= windows.len() || !cluster_eligible.contains(&focused_idx) {
        return None;
    }
    let order = bfs_cluster(windows, focused_idx, cluster_eligible, gap);
    let cluster_set: HashSet<usize> = order.iter().copied().collect();
    let focused_cluster_bbox = cluster_bbox(windows, &cluster_set);

    for m_idx in order {
        let m = windows[m_idx];
        let edges = edge_order_for(
            &m,
            viewport_center,
            windows,
            m_idx,
            cluster_eligible,
            gap,
            focused_cluster_bbox,
        );
        let in_deadzone = (viewport_center.0 - m.cx()).abs() < VIEWPORT_DEADZONE
            && (viewport_center.1 - m.cy()).abs() < VIEWPORT_DEADZONE;

        if in_deadzone {
            for mode in [FitMode::Full, FitMode::Partial] {
                let mut best: Option<(usize, (f64, f64))> = None;
                for &edge in &edges {
                    if let Some(pos) = place(&m, m_idx, edge, mode) {
                        let cand = Rect {
                            x: pos.0,
                            y: pos.1,
                            w: new_w,
                            h: new_h,
                        };
                        let attach =
                            count_attachments(&cand, windows, m_idx, cluster_eligible, gap);
                        if best.is_none_or(|(c, _)| attach > c) {
                            best = Some((attach, pos));
                        }
                    }
                }
                if let Some((_, pos)) = best {
                    return Some(pos);
                }
            }
        } else {
            for edge in edges {
                for mode in [FitMode::Full, FitMode::Partial] {
                    if let Some(pos) = place(&m, m_idx, edge, mode) {
                        return Some(pos);
                    }
                }
            }
        }
    }
    None
}

fn count_attachments(
    candidate: &Rect,
    windows: &[Rect],
    m_idx: usize,
    eligible: &HashSet<usize>,
    gap: f64,
) -> usize {
    let cand = candidate.to_snap();
    windows
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != m_idx && eligible.contains(&i))
        .filter(|(_, w)| adjacent_side(&cand, &w.to_snap(), gap).is_some())
        .count()
}

fn edge_order_for(
    m: &Rect,
    vc: (f64, f64),
    windows: &[Rect],
    m_idx: usize,
    eligible: &HashSet<usize>,
    gap: f64,
    focused_cluster_bbox: Option<(f64, f64)>,
) -> [Edge; 4] {
    let base = edge_order(m, vc);
    let in_deadzone =
        (vc.0 - m.cx()).abs() < VIEWPORT_DEADZONE && (vc.1 - m.cy()).abs() < VIEWPORT_DEADZONE;
    if !in_deadzone {
        return base;
    }

    let m_snap = m.to_snap();
    let mut x_occupied = false;
    let mut y_occupied = false;
    for (i, w) in windows.iter().enumerate() {
        if i == m_idx || !eligible.contains(&i) {
            continue;
        }
        match adjacent_side(&m_snap, &w.to_snap(), gap) {
            Some(crate::layout::cluster::Side::Left | crate::layout::cluster::Side::Right) => {
                x_occupied = true
            }
            Some(crate::layout::cluster::Side::Top | crate::layout::cluster::Side::Bottom) => {
                y_occupied = true
            }
            None => (),
        }
    }

    if x_occupied != y_occupied {
        return reshuffle(&base,  x_occupied);
    }

    const BBOX_EPS: f64 = 1.0;
    if let Some((bw, bh)) = focused_cluster_bbox {
        if bw > bh + BBOX_EPS {
            return reshuffle(&base, true);
        }
        if bh > bw + BBOX_EPS {
            return reshuffle(&base, false);
        }
    }

    base
}

fn reshuffle(base: &[Edge; 4], prefer_y: bool) -> [Edge; 4] {
    let is_preferred = |e: Edge| {
        if prefer_y {
            matches!(e, Edge::Top | Edge::Bottom)
        } else {
            matches!(e, Edge::Left | Edge::Right)
        }
    };
    let mut out = [Edge::Right; 4];
    let mut i = 0;
    for &e in base {
        if is_preferred(e) {
            out[i] = e;
            i += 1;
        }
    }
    for &e in base {
        if !is_preferred(e) {
            out[i] = e;
            i += 1;
        }
    }
    out
}

fn cluster_bbox(windows: &[Rect], eligible: &HashSet<usize>) -> Option<(f64, f64)> {
    let mut x_low = f64::INFINITY;
    let mut x_high = f64::NEG_INFINITY;
    let mut y_low = f64::INFINITY;
    let mut y_high = f64::NEG_INFINITY;
    let mut any = false;
    for (i, w) in windows.iter().enumerate() {
        if !eligible.contains(&i) {
            continue;
        }
        x_low = x_low.min(w.x);
        x_high = x_high.max(w.x_high());
        y_low = y_low.min(w.y);
        y_high = y_high.max(w.y_high());
        any = true;
    }
    if any {
        Some((x_high - x_low, y_high - y_low))
    } else {
        None
    }
}

fn bfs_cluster(windows: &[Rect], start: usize, eligible: &HashSet<usize>, gap: f64) -> Vec<usize> {
    let mut visited: HashSet<usize> = HashSet::new();
    let mut order: Vec<usize> = Vec::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    let start_rect = windows[start].to_snap();
    queue.push_back(start);
    visited.insert(start);

    while let Some(idx) = queue.pop_front() {
        order.push(idx);
        let r = windows[idx].to_snap();
        let mut next: Vec<(usize, f64)> = (0..windows.len())
            .filter(|i| !visited.contains(i) && eligible.contains(i))
            .filter(|&i| adjacent_side(&r, &windows[i].to_snap(), gap).is_some())
            .map(|i| {
                let w = windows[i];
                let dx = w.cx() - (start_rect.x_low + start_rect.x_high) / 2.0;
                let dy = w.cy() - (start_rect.y_low + start_rect.y_high) / 2.0;
                (i, dx * dx + dy * dy)
            })
            .collect();
        next.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        for (i, _) in next {
            visited.insert(i);
            queue.push_back(i);
        }
    }
    order
}

fn edge_order(m: &Rect, vc: (f64, f64)) -> [Edge; 4] {
    let dx = vc.0 - m.cx();
    let dy = vc.1 - m.cy();
    if dx.abs() < VIEWPORT_DEADZONE && dy.abs() < VIEWPORT_DEADZONE {
        return [Edge::Right, Edge::Bottom, Edge::Left, Edge::Top];
    }
    let primary = if dx.abs() >= dy.abs() {
        if dx >= 0.0 { Edge::Right } else { Edge::Left }
    } else if dy >= 0.0 {
        Edge::Bottom
    } else {
        Edge::Top
    };
    rotate_cw(primary)
}

fn rotate_cw(e: Edge) -> [Edge; 4] {
    match e {
        Edge::Right => [Edge::Right, Edge::Bottom, Edge::Left, Edge::Top],
        Edge::Bottom => [Edge::Bottom, Edge::Left, Edge::Top, Edge::Right],
        Edge::Left => [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom],
        Edge::Top => [Edge::Top, Edge::Right, Edge::Bottom, Edge::Left],
    }
}

#[allow(clippy::too_many_arguments)]
fn try_place(
    m: &Rect,
    windows: &[Rect],
    m_idx: usize,
    new_w: f64,
    new_h: f64,
    edge: Edge,
    mode: FitMode,
    gap: f64,
) -> Option<(f64, f64)> {
    let (m_par_lo, m_par_hi, new_perp_lo, new_perp_hi, new_par_len) = match edge {
        Edge::Right => {
            let perp_lo = m.x_high() + gap;
            (m.y, m.y_high(), perp_lo, perp_lo + new_w, new_h)
        }
        Edge::Left => {
            let perp_hi = m.x - gap;
            (m.y, m.y_high(), perp_hi - new_w, perp_hi, new_h)
        }
        Edge::Bottom => {
            let perp_lo = m.y_high() + gap;
            (m.x, m.x_high(), perp_lo, perp_lo + new_h, new_w)
        }
        Edge::Top => {
            let perp_hi = m.y - gap;
            (m.x, m.x_high(), perp_hi - new_h, perp_hi, new_w)
        }
    };
    let m_par_center = (m_par_lo + m_par_hi) / 2.0;

    let mut forbidden: Vec<(f64, f64)> = Vec::new();
    for (i, w) in windows.iter().enumerate() {
        if i == m_idx {
            continue;
        }
        let (w_par_lo, w_par_hi, w_perp_lo, w_perp_hi) = match edge {
            Edge::Right | Edge::Left => (w.y, w.y_high(), w.x, w.x_high()),
            Edge::Bottom | Edge::Top => (w.x, w.x_high(), w.y, w.y_high()),
        };
        if w_perp_hi + gap <= new_perp_lo || w_perp_lo >= new_perp_hi + gap {
            continue;
        }
        forbidden.push((w_par_lo - new_par_len - gap, w_par_hi + gap));
    }
    let free = compute_free_intervals(&forbidden);

    let mut best: Option<(f64, f64)> = None;
    for (a, b) in free {
        let full_lo = a.max(m_par_lo);
        let full_hi = b.min(m_par_hi - new_par_len);
        let full_feasible = full_hi >= full_lo;

        let (lo_anchor, hi_anchor) = match mode {
            FitMode::Full => {
                if !full_feasible {
                    continue;
                }
                (full_lo, full_hi)
            }
            FitMode::Partial => {
                if full_feasible {
                    continue;
                }
                let lo = a.max(just_above(m_par_lo - new_par_len));
                let hi = b.min(just_below(m_par_hi));
                if hi < lo {
                    continue;
                }
                (lo, hi)
            }
        };
        let new_par_lo = (m_par_center - new_par_len / 2.0).clamp(lo_anchor, hi_anchor);
        let new_par_center = new_par_lo + new_par_len / 2.0;
        let dist = (new_par_center - m_par_center).abs();
        if best.is_none_or(|(_, d)| dist < d) {
            best = Some((new_par_lo, dist));
        }
    }

    let new_par_lo = best?.0;
    let pos = match edge {
        Edge::Right | Edge::Left => (new_perp_lo, new_par_lo),
        Edge::Bottom | Edge::Top => (new_par_lo, new_perp_lo),
    };
    Some(pos)
}

fn just_above(v: f64) -> f64 {
    (v + 1e-9).max(v.next_up())
}

fn just_below(v: f64) -> f64 {
    (v - 1e-9).min(v.next_down())
}

fn compute_free_intervals(forbidden: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut sorted: Vec<(f64, f64)> = forbidden.iter().copied().filter(|&(a, b)| b > a).collect();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b) in sorted {
        if let Some(last) = merged.last_mut()
            && a <= last.1
        {
            last.1 = last.1.max(b);
            continue;
        }
        merged.push((a, b));
    }

    let mut free = Vec::new();
    let mut prev = f64::NEG_INFINITY;
    for (a, b) in merged {
        if a > prev {
            free.push((prev, a));
        }
        prev = b;
    }
    if prev < f64::INFINITY {
        free.push((prev, f64::INFINITY));
    }
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn place(
        windows: &[Rect],
        focused_idx: usize,
        new_w: f64,
        new_h: f64,
        vc: (f64, f64),
    ) -> Option<(f64, f64)> {
        let mut eligible = HashSet::new();
        for i in 0..windows.len() {
            eligible.insert(i);
        }
        place_auto(windows, focused_idx, &eligible, new_w, new_h, vc, 4.0)
    }

    #[test]
    fn no_obstacles_centers_on_focused_right_edge() {
        let ws = vec![r(0.0, 0.0, 200.0, 200.0)];
        let pos = place(&ws, 0, 100.0, 100.0, (1000.0, 100.0)).unwrap();
        assert_eq!(pos, (204.0, 50.0));
    }

    #[test]
    fn primary_edge_follows_viewport() {
        let ws = vec![r(0.0, 0.0, 200.0, 200.0)];
        let pos = place(&ws, 0, 100.0, 100.0, (100.0, 1000.0)).unwrap();
        assert_eq!(pos, (50.0, 204.0));
    }

    #[test]
    fn full_fit_squeezes_below_blocker() {
        let ws = vec![
            r(0.0, 0.0, 400.0, 400.0),
            r(204.0, 0.0, 100.0, 50.0),
        ];
        let pos = place(&ws, 0, 50.0, 100.0, (1000.0, 200.0)).unwrap();
        assert_eq!(pos, (404.0, 150.0));
    }

    #[test]
    fn partial_fit_when_full_doesnt_fit() {
        let ws = vec![
            r(0.0, 0.0, 200.0, 200.0),
            r(204.0, -1000.0, 100.0, 1104.0),
            r(0.0, 204.0, 200.0, 100.0),
            r(-104.0, 0.0, 100.0, 200.0),
            r(0.0, -104.0, 200.0, 100.0),
        ];
        let pos = place(&ws, 0, 50.0, 100.0, (1000.0, 100.0)).unwrap();
        assert_eq!(pos, (204.0, 108.0));
    }

    #[test]
    fn partial_fit_snaps_to_both_anchor_and_blocker() {
        let ws = vec![
            r(0.0, 0.0, 200.0, 200.0),
            r(50.0, -204.0, 200.0, 200.0),
        ];
        let pos = place(&ws, 0, 200.0, 200.0, (100.0, -200.0)).unwrap();
        assert_eq!(pos, (-154.0, -204.0));
    }

    #[test]
    fn viewport_partial_fit_beats_full_fit_on_wrong_edge() {
        let ws = vec![
            r(0.0, 0.0, 200.0, 200.0),
            r(204.0, -1000.0, 100.0, 1104.0),
        ];
        let pos = place(&ws, 0, 50.0, 100.0, (1000.0, 100.0)).unwrap();
        assert_eq!(pos, (204.0, 108.0));
    }

    #[test]
    fn falls_back_to_next_edge_when_blocked() {
        let ws = vec![
            r(0.0, 0.0, 200.0, 200.0),
            r(204.0, -1000.0, 100.0, 3000.0),
        ];
        let pos = place(&ws, 0, 50.0, 50.0, (1000.0, 100.0)).unwrap();
        assert_eq!(pos, (75.0, 204.0));
    }

    #[test]
    fn expands_to_neighbor_when_focused_is_surrounded() {
        let ws = vec![
            r(0.0, 0.0, 200.0, 200.0),
            r(204.0, 0.0, 100.0, 200.0),
            r(0.0, 204.0, 200.0, 100.0),
        ];
        let pos = place(&ws, 0, 50.0, 100.0, (1000.0, 100.0)).unwrap();
        assert_eq!(pos, (-54.0, 50.0));
    }

    #[test]
    fn returns_none_when_focused_not_eligible() {
        let ws = vec![r(0.0, 0.0, 100.0, 100.0)];
        let eligible = HashSet::new();
        assert!(place_auto(&ws, 0, &eligible, 50.0, 50.0, (0.0, 0.0), 4.0).is_none());
    }

    #[test]
    fn obstacles_block_but_arent_anchors() {
        let ws = vec![
            r(0.0, 0.0, 200.0, 200.0),
            r(204.0, 0.0, 100.0, 200.0),
        ];
        let mut eligible = HashSet::new();
        eligible.insert(0);
        let pos = place_auto(&ws, 0, &eligible, 50.0, 50.0, (1000.0, 100.0), 4.0).unwrap();
        assert_eq!(pos, (75.0, 204.0));
    }

    #[test]
    fn neighbor_anchor_when_focused_completely_walled_off() {
        let ws = vec![
            r(0.0, 0.0, 200.0, 200.0),
            r(204.0, 0.0, 100.0, 200.0),
            r(-104.0, 0.0, 100.0, 200.0),
            r(0.0, 204.0, 200.0, 100.0),
            r(0.0, -104.0, 200.0, 100.0),
        ];
        let pos = place(&ws, 0, 50.0, 100.0, (1000.0, 100.0)).unwrap();
        assert_eq!(pos, (308.0, 50.0));
    }

    #[test]
    fn left_edge_with_diagonal_neighbor_blocking_strip() {
        let ws = vec![
            r(0.0, 100.0, 100.0, 100.0),
            r(104.0, 100.0, 100.0, 100.0),
            r(104.0, -4.0, 100.0, 100.0),
        ];
        let pos = place(&ws, 2, 100.0, 100.0, (-1000.0, -4.0)).unwrap();
        assert_eq!(pos, (0.0, -4.0));
    }

    #[test]
    fn growth_prefers_perpendicular_axis_when_one_axis_already_occupied() {
        let ws = vec![
            r(0.0, 0.0, 200.0, 200.0),
            r(-204.0, 0.0, 200.0, 200.0),
        ];
        let pos = place(&ws, 0, 100.0, 100.0, (100.0, 100.0)).unwrap();
        assert_eq!(pos, (50.0, 204.0));
    }

    #[test]
    fn compact_cluster_forms_2x2_from_l_shape() {
        let ws = vec![
            r(0.0, 0.0, 100.0, 100.0),
            r(104.0, 0.0, 100.0, 100.0),
            r(104.0, 104.0, 100.0, 100.0),
        ];
        let pos = place(&ws, 2, 100.0, 100.0, (154.0, 154.0)).unwrap();
        assert_eq!(pos, (0.0, 104.0));
    }

    #[test]
    fn wider_cluster_prefers_vertical_growth() {
        let ws = vec![
            r(0.0, 0.0, 100.0, 100.0),
            r(104.0, 0.0, 100.0, 100.0),
            r(208.0, 0.0, 100.0, 100.0),
            r(312.0, 0.0, 100.0, 100.0),
            r(0.0, 104.0, 100.0, 100.0),
            r(104.0, 104.0, 100.0, 100.0),
            r(208.0, 104.0, 100.0, 100.0),
            r(312.0, 104.0, 100.0, 100.0),
            r(0.0, 208.0, 100.0, 100.0),
            r(104.0, 208.0, 100.0, 100.0),
            r(208.0, 208.0, 100.0, 100.0),
            r(312.0, 208.0, 100.0, 100.0),
        ];
        let pos = place(&ws, 11, 100.0, 100.0, (362.0, 258.0)).unwrap();
        assert_eq!(pos, (312.0, 312.0));
    }

    #[test]
    fn growth_falls_back_to_viewport_when_both_axes_occupied() {
        let ws = vec![
            r(0.0, 0.0, 200.0, 200.0),
            r(-204.0, 0.0, 200.0, 200.0),
            r(0.0, -204.0, 200.0, 200.0),
        ];
        let pos = place(&ws, 0, 100.0, 100.0, (1000.0, 100.0)).unwrap();
        assert_eq!(pos, (204.0, 50.0));
    }

    #[test]
    fn a_strip_that_only_reaches_the_corner_is_refused_far_out_too() {
        let place_at = |base: f64| {
            let ws = vec![
                r(base, base, 200.0, 200.0),
                r(base + 204.0, base + 4.0, 100.0, 2000.0),
            ];
            let vc = (base + 1000.0, base + 100.0);
            let (x, y) = place(&ws, 0, 50.0, 100.0, vc).unwrap();
            (x - base, y - base)
        };
        assert_eq!(place_at(0.0), (75.0, 204.0));
        assert_eq!(place_at(1e12), (75.0, 204.0));
    }

    #[test]
    fn a_strip_that_only_reaches_the_corner_is_refused_from_two_to_the_24_up() {
        let place_at = |corner: f64| {
            let (fx, fy) = (corner, corner + 100.0);
            let ws = vec![
                r(fx, fy, 200.0, 200.0),
                r(fx + 204.0, fy + 4.0, 100.0, 2000.0),
            ];
            let (x, y) = place(&ws, 0, 50.0, 100.0, (fx + 1000.0, fy + 100.0)).unwrap();
            (corner, (x - fx, y - fy))
        };
        let corners = [2f64.powi(24) - 1.0, 2f64.powi(24) + 1.0, 1e8, 1e9];
        assert_eq!(
            corners.map(place_at),
            corners.map(|corner| (corner, (75.0, 204.0)))
        );
    }

    #[test]
    fn free_interval_complement_basic() {
        let free = compute_free_intervals(&[(0.0, 10.0), (20.0, 30.0)]);
        assert_eq!(free.len(), 3);
        assert_eq!(free[0].0, f64::NEG_INFINITY);
        assert_eq!(free[0].1, 0.0);
        assert_eq!(free[1], (10.0, 20.0));
        assert_eq!(free[2].0, 30.0);
        assert!(free[2].1.is_infinite());
    }

    #[test]
    fn free_interval_merges_overlapping() {
        let free = compute_free_intervals(&[(0.0, 10.0), (5.0, 15.0)]);
        assert_eq!(free.len(), 2);
        assert_eq!(free[0].1, 0.0);
        assert_eq!(free[1].0, 15.0);
    }
}
