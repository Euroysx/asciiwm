use asciiwm::canvas::CanvasLoc;
use asciiwm::window_ext::WindowExt;
use smithay::{
    desktop::Window,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{Resource, backend::ObjectId, protocol::wl_surface::WlSurface},
    },
    utils::{Logical, Point, Size},
    wayland::seat::WaylandFocus,
};
use std::collections::{HashMap, HashSet};

use crate::decorations::{DecorationKey, WindowDecoration};

use super::{AsciiWm, PendingRecenter, StageWindow, SuspendedId};

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ClusterMember {
    Client(Window),
    Suspended(SuspendedId),
}

impl ClusterMember {
    pub fn from_element(w: &StageWindow) -> Self {
        match w {
            StageWindow::Client(c) => Self::Client(c.clone()),
            StageWindow::Suspended(s) => Self::Suspended(s.id),
        }
    }

    pub fn resolve(&self, stage: &asciiwm::stage::Stage<StageWindow>) -> Option<StageWindow> {
        match self {
            Self::Client(w) => {
                smithay::utils::IsAlive::alive(w).then(|| StageWindow::Client(w.clone()))
            }
            Self::Suspended(id) => stage
                .windows()
                .filter_map(|w| w.suspended())
                .find(|s| s.id == *id)
                .map(|s| StageWindow::Suspended(s.clone())),
        }
    }
}

impl From<Window> for ClusterMember {
    fn from(w: Window) -> Self {
        Self::Client(w)
    }
}

impl From<SuspendedId> for ClusterMember {
    fn from(id: SuspendedId) -> Self {
        Self::Suspended(id)
    }
}

pub struct ClusterResizeMember {
    pub window: ClusterMember,
    pub initial_pos: CanvasLoc,
    pub initial_rect: asciiwm::layout::snap::SnapRect,
    pub axis_x: Option<asciiwm::layout::cluster::Side>,
    pub axis_y: Option<asciiwm::layout::cluster::Side>,
}

impl ClusterResizeMember {
    pub fn is_shifted(&self) -> bool {
        self.axis_x.is_some() || self.axis_y.is_some()
    }
}

pub struct ClusterResizeSnapshot {
    pub members: Vec<ClusterResizeMember>,
    pub bonds: Vec<(usize, usize)>,
    bonds_set: HashSet<(usize, usize)>,
    pub primary_rect: asciiwm::layout::snap::SnapRect,
    pub resize_edges: u32,
}

impl ClusterResizeSnapshot {
    pub fn empty() -> Self {
        Self {
            members: Vec::new(),
            bonds: Vec::new(),
            bonds_set: HashSet::new(),
            primary_rect: asciiwm::layout::snap::SnapRect {
                x_low: 0.0,
                x_high: 0.0,
                y_low: 0.0,
                y_high: 0.0,
            },
            resize_edges: 0,
        }
    }

    #[allow(clippy::mutable_key_type)]
    pub fn exclude_set(&self, stage: &asciiwm::stage::Stage<StageWindow>) -> HashSet<StageWindow> {
        self.members
            .iter()
            .filter(|m| m.is_shifted())
            .filter_map(|m| m.window.resolve(stage))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_member_shifts(
        &mut self,
        stage: &mut asciiwm::stage::Stage<crate::state::StageWindow>,
        pending_recenter: &mut HashMap<ObjectId, PendingRecenter>,
        primary: &StageWindow,
        initial_size: Size<i32, Logical>,
        new_w: i32,
        new_h: i32,
        gap: f64,
    ) -> Vec<StageWindow> {
        if self.members.is_empty() {
            return Vec::new();
        }
        let width_delta = new_w - initial_size.w;
        let height_delta = new_h - initial_size.h;
        let shifts = self.compute_shifts(stage, width_delta, height_delta, gap);

        let mut moved = Vec::new();
        for (i, (dx, dy)) in &shifts {
            let m = &self.members[*i];
            let Some(element) = m.window.resolve(stage) else {
                continue;
            };
            let new_pos = m.initial_pos + Point::from((*dx, *dy));
            let old_pos = stage.position_of(&element);
            if old_pos != Some(new_pos) {
                moved.push(element.clone());
            }
            if let Some(old) = old_pos
                && old != new_pos
            {
                let by = new_pos - old;
                stage.translate_fit_and_fill(&element, by);
                if let Some(center) = element
                    .wl_surface()
                    .and_then(|s| pending_recenter.get_mut(&s.id()))
                    .and_then(|owed| owed.target_center.as_mut())
                {
                    *center += by;
                }
            }
            stage.map(element, new_pos);
        }

        if !shifts.is_empty()
            && let Some(cur) = stage.position_of(primary)
        {
            stage.map(primary.clone(), cur);
        }
        moved
    }

    pub fn compute_shifts(
        &mut self,
        stage: &asciiwm::stage::Stage<StageWindow>,
        width_delta: i32,
        height_delta: i32,
        gap: f64,
    ) -> HashMap<usize, (i32, i32)> {
        let (shifts, new_bonds) = self.resolve_shifts(stage, width_delta, height_delta, gap);
        for bond in new_bonds {
            if self.bonds_set.insert(bond) {
                self.bonds.push(bond);
            }
        }
        shifts
    }

    pub fn resolve_shifts(
        &self,
        stage: &asciiwm::stage::Stage<StageWindow>,
        width_delta: i32,
        height_delta: i32,
        gap: f64,
    ) -> asciiwm::layout::cluster::ShiftsAndBonds {
        use asciiwm::layout::cluster::{ResizeClassification, resolve_cluster_shifts};

        const DEAD_RECT: asciiwm::layout::snap::SnapRect = asciiwm::layout::snap::SnapRect {
            x_low: f64::MAX / 2.0,
            x_high: f64::MAX / 2.0,
            y_low: f64::MAX / 2.0,
            y_high: f64::MAX / 2.0,
        };

        let classifications: Vec<ResizeClassification> = self
            .members
            .iter()
            .map(|m| {
                let alive = m.window.resolve(stage).is_some();
                ResizeClassification {
                    axis_x: if alive { m.axis_x } else { None },
                    axis_y: if alive { m.axis_y } else { None },
                    initial_rect: if alive { m.initial_rect } else { DEAD_RECT },
                }
            })
            .collect();

        let mut p_cur = self.primary_rect;
        if self.resize_edges & 8 != 0 {
            p_cur.x_high += width_delta as f64;
        }
        if self.resize_edges & 4 != 0 {
            p_cur.x_low -= width_delta as f64;
        }
        if self.resize_edges & 2 != 0 {
            p_cur.y_high += height_delta as f64;
        }
        if self.resize_edges & 1 != 0 {
            p_cur.y_low -= height_delta as f64;
        }
        let primary = Some((self.primary_rect, p_cur));

        resolve_cluster_shifts(
            &classifications,
            width_delta,
            height_delta,
            gap,
            &self.bonds,
            primary,
        )
    }
}

pub type ClusterDragSnapshot = Vec<(StageWindow, Point<f64, Logical>)>;

impl AsciiWm {
    #[allow(clippy::mutable_key_type)]
    pub fn snap_targets(
        &self,
        primary: &StageWindow,
        cluster_excludes: &HashSet<StageWindow>,
    ) -> (Vec<asciiwm::layout::snap::SnapRect>, i32, i32) {
        let self_bar = self.window_ssd_bar(primary);
        let self_bw = self.element_border_width(primary);

        let others = self
            .snap_rects_for_layer(primary, false)
            .into_iter()
            .filter(|(w, _)| w != primary && !cluster_excludes.contains(w))
            .map(|(_, rect)| rect)
            .collect();
        (others, self_bar, self_bw)
    }

    pub fn snap_rects_for_layer(
        &self,
        primary: &StageWindow,
        movable_only: bool,
    ) -> Vec<(StageWindow, asciiwm::layout::snap::SnapRect)> {
        let widgets = primary.is_widget();
        self.stage
            .windows()
            .filter(|w| w.is_widget() == widgets)
            .filter(|w| !movable_only || !w.widget_is_immovable())
            .filter_map(|w| {
                self.snap_rect_for_with(w, widgets)
                    .map(|rect| (w.clone(), rect))
            })
            .collect()
    }

    #[allow(clippy::mutable_key_type)]
    pub(crate) fn snap_move_location(
        &self,
        primary: &StageWindow,
        zoom: f64,
        natural: Point<f64, Logical>,
        snap: &mut asciiwm::layout::snap::SnapState,
        excludes: &HashSet<StageWindow>,
    ) -> Point<f64, Logical> {
        use asciiwm::layout::snap::{SnapParams, update_axis};

        let effective_distance = self.config.snap_distance / zoom;
        let effective_break = self.config.snap_break_force / zoom;
        let gap = self.config.snap_gap;
        let (others, self_bar, self_bw) = self.snap_targets(primary, excludes);
        let size = primary.geometry().size;

        let extent_x = size.w as f64 + 2.0 * self_bw as f64;
        let extent_y = size.h as f64 + self_bar as f64 + 2.0 * self_bw as f64;
        let visual_x = natural.x - self_bw as f64;
        let visual_y = natural.y - self_bar as f64 - self_bw as f64;

        let visual_y_for_perp = snap.y.as_ref().map_or(visual_y, |s| s.snapped_pos);
        let params_x = SnapParams {
            extent: extent_x,
            perp_low: visual_y_for_perp,
            perp_high: visual_y_for_perp + extent_y,
            horizontal: true,
            others: &others,
            gap,
            threshold: effective_distance,
            break_force: effective_break,
            same_edge: self.config.snap_corners,
            edge_center: self.config.snap_centers,
        };
        let final_visual_x = update_axis(&mut snap.x, &mut snap.cooldown_x, visual_x, &params_x);

        let visual_x_for_perp = snap.x.as_ref().map_or(visual_x, |s| s.snapped_pos);
        let params_y = SnapParams {
            extent: extent_y,
            perp_low: visual_x_for_perp,
            perp_high: visual_x_for_perp + extent_x,
            horizontal: false,
            others: &others,
            gap,
            threshold: effective_distance,
            break_force: effective_break,
            same_edge: self.config.snap_corners,
            edge_center: self.config.snap_centers,
        };
        let final_visual_y = update_axis(&mut snap.y, &mut snap.cooldown_y, visual_y, &params_y);

        Point::from((
            final_visual_x + self_bw as f64,
            final_visual_y + self_bar as f64 + self_bw as f64,
        ))
    }

    #[allow(clippy::mutable_key_type)]
    pub fn all_windows_with_snap_rects(
        &self,
    ) -> Vec<(StageWindow, asciiwm::layout::snap::SnapRect)> {
        self.stage
            .windows()
            .filter_map(|w| self.snap_rect_for(w).map(|rect| (w.clone(), rect)))
            .collect()
    }

    pub fn snap_rect_for(&self, w: &StageWindow) -> Option<asciiwm::layout::snap::SnapRect> {
        self.snap_rect_for_with(w, false)
    }

    fn snap_rect_for_with(
        &self,
        w: &StageWindow,
        widgets: bool,
    ) -> Option<asciiwm::layout::snap::SnapRect> {
        if self.is_pinned(w) || self.is_window_fullscreen(w) {
            return None;
        }
        if self.hidden_by_deferred_adopt(w) {
            return None;
        }
        match w {
            StageWindow::Client(c) => window_snap_rect(
                &self.stage,
                &self.decorations,
                &self.config.decorations,
                c,
                widgets,
            )
            .map(|(_, r)| r),
            StageWindow::Suspended(s) => {
                let chrome = self.suspended_chrome();
                Some(super::fit::snap_rect_at(
                    self.stage.position_of(w)?,
                    s.size.get(),
                    chrome.bar,
                    chrome.border,
                ))
            }
        }
    }

    pub fn visual_frame_rect(&self, w: &StageWindow) -> Option<asciiwm::layout::snap::SnapRect> {
        self.snap_rect_for(w)
    }

    pub fn refresh_stable_snap_rect(&mut self, w: &StageWindow) {
        let Some(rect) = self.snap_rect_for(w) else {
            return;
        };
        let Some(surface) = w.wl_surface() else {
            return;
        };
        self.stable_snap_rects.insert(surface.id(), rect);
    }

    pub fn cache_stable_snap_rect(
        &mut self,
        window: &Window,
        loc: CanvasLoc,
        size: Size<i32, Logical>,
    ) {
        let Some(surface) = window.wl_surface() else {
            return;
        };
        let bar = self.window_ssd_bar(window);
        let bw = self.window_border_width(&surface);
        self.stable_snap_rects
            .insert(surface.id(), super::fit::snap_rect_at(loc, size, bar, bw));
    }

    pub(crate) fn cache_moved_snap_rect(&mut self, w: &StageWindow) {
        let Some(window) = w.client().filter(|_| self.snap_rect_for(w).is_some()) else {
            return;
        };
        let owed = window
            .wl_surface()
            .is_some_and(|s| self.pending_recenter.contains_key(&s.id()));
        let committed = window.geometry().size;
        let configured = super::configured_window_size(window);
        let size = if owed {
            configured
        } else if super::answered_configured_size(window) {
            committed
        } else {
            Size::from((configured.w.max(committed.w), configured.h.max(committed.h)))
        };
        if let Some(loc) = self.stage.position_of(window) {
            self.cache_stable_snap_rect(window, loc, size);
        }
    }

    #[allow(clippy::mutable_key_type)]
    pub fn cluster_snapshot_for_drag(
        &self,
        window: &StageWindow,
        primary_pos: CanvasLoc,
    ) -> ClusterDragSnapshot {
        let rects = self.snap_rects_for_layer(window, true);
        let component = asciiwm::layout::cluster::cluster_of(window, &rects, self.config.snap_gap);

        let mut members = Vec::new();
        for m in component {
            if &m == window {
                continue;
            }
            let Some(pos) = self.stage.position_of(&m) else {
                continue;
            };
            let offset = pos - primary_pos;
            members.push((m, offset));
        }
        members
    }

    pub fn cluster_snapshot_for_resize(
        &self,
        window: &StageWindow,
        edges: xdg_toplevel::ResizeEdge,
    ) -> ClusterResizeSnapshot {
        self.cluster_snapshot_for_resize_with_rects(
            window,
            edges,
            &self.snap_rects_for_layer(window, true),
        )
    }

    #[allow(clippy::mutable_key_type)]
    pub fn cluster_snapshot_for_resize_with_rects(
        &self,
        window: &StageWindow,
        edges: xdg_toplevel::ResizeEdge,
        rects: &[(StageWindow, asciiwm::layout::snap::SnapRect)],
    ) -> ClusterResizeSnapshot {
        use crate::grabs::{has_bottom, has_left, has_right, has_top};
        use asciiwm::layout::cluster::{Side, adjacent_side, cluster_of};
        use asciiwm::layout::snap::SnapRect;

        let gap = self.config.snap_gap;
        let full = cluster_of(window, rects, gap);

        let Some(primary_rect) = rects.iter().find(|(w, _)| w == window).map(|(_, r)| *r) else {
            return ClusterResizeSnapshot::empty();
        };

        let rect_of: HashMap<StageWindow, SnapRect> =
            rects.iter().map(|(w, r)| (w.clone(), *r)).collect();

        let compute_shift_set = |side: Side| -> HashSet<StageWindow> {
            let mut set: HashSet<StageWindow> = HashSet::new();
            let mut queue: std::collections::VecDeque<StageWindow> =
                std::collections::VecDeque::new();
            for (w, r) in rects {
                if w == window {
                    continue;
                }
                if adjacent_side(&primary_rect, r, gap) == Some(side) {
                    set.insert(w.clone());
                    queue.push_back(w.clone());
                }
            }

            let is_downstream = |r: &SnapRect| -> bool {
                match side {
                    Side::Right => r.x_low >= primary_rect.x_high,
                    Side::Left => r.x_high <= primary_rect.x_low,
                    Side::Bottom => r.y_low >= primary_rect.y_high,
                    Side::Top => r.y_high <= primary_rect.y_low,
                }
            };

            while let Some(current) = queue.pop_front() {
                let Some(cur_rect) = rect_of.get(&current).copied() else {
                    continue;
                };
                for (w, r) in rects {
                    if w == window || set.contains(w) || !full.contains(w) {
                        continue;
                    }
                    if adjacent_side(&cur_rect, r, gap).is_none() {
                        continue;
                    }
                    if !is_downstream(r) {
                        continue;
                    }
                    set.insert(w.clone());
                    queue.push_back(w.clone());
                }
            }

            set
        };

        let right_set = if has_right(edges) {
            compute_shift_set(Side::Right)
        } else {
            HashSet::new()
        };
        let left_set = if has_left(edges) {
            compute_shift_set(Side::Left)
        } else {
            HashSet::new()
        };
        let bottom_set = if has_bottom(edges) {
            compute_shift_set(Side::Bottom)
        } else {
            HashSet::new()
        };
        let top_set = if has_top(edges) {
            compute_shift_set(Side::Top)
        } else {
            HashSet::new()
        };

        let mut members = Vec::new();
        for m in full {
            if &m == window {
                continue;
            }
            let Some(initial_pos) = self.stage.position_of(&m) else {
                continue;
            };
            let Some(initial_rect) = rect_of.get(&m).copied() else {
                continue;
            };
            let axis_x = if right_set.contains(&m) {
                Some(Side::Right)
            } else if left_set.contains(&m) {
                Some(Side::Left)
            } else {
                None
            };
            let axis_y = if bottom_set.contains(&m) {
                Some(Side::Bottom)
            } else if top_set.contains(&m) {
                Some(Side::Top)
            } else {
                None
            };
            members.push(ClusterResizeMember {
                window: ClusterMember::from_element(&m),
                initial_pos,
                initial_rect,
                axis_x,
                axis_y,
            });
        }

        ClusterResizeSnapshot {
            members,
            bonds: Vec::new(),
            bonds_set: HashSet::new(),
            primary_rect,
            resize_edges: edges as u32,
        }
    }
}

fn window_snap_rect(
    stage: &asciiwm::stage::Stage<crate::state::StageWindow>,
    decorations: &HashMap<DecorationKey, WindowDecoration>,
    decoration_config: &asciiwm::config::DecorationConfig,
    w: &Window,
    widgets: bool,
) -> Option<(WlSurface, asciiwm::layout::snap::SnapRect)> {
    let surface = w.wl_surface()?.into_owned();
    let applied = asciiwm::config::applied_rule(&surface);
    if !widgets && applied.as_ref().is_some_and(|r| r.is_widget()) {
        return None;
    }
    let loc = stage.position_of(w)?;
    let size = w.geometry().size;
    let bar = if decorations.contains_key(&DecorationKey::Surface(surface.id())) {
        decoration_config.title_bar_height
    } else {
        0
    };
    let mode = asciiwm::config::effective_decoration_mode(
        applied.as_ref().and_then(|r| r.decoration.as_ref()),
        &decoration_config.default_mode,
    );
    let bw = asciiwm::config::effective_border_width(applied.as_ref(), mode, decoration_config);
    Some((surface, super::fit::snap_rect_at(loc, size, bar, bw)))
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use asciiwm::canvas::CanvasLoc;
    use asciiwm::desktop_entry::AppIdentity;
    use asciiwm::layout::cluster::Side;
    use asciiwm::layout::snap::SnapRect;
    use asciiwm::session::Origin;
    use asciiwm::stage::Stage;
    use smithay::utils::Size;

    use super::{ClusterMember, ClusterResizeMember, ClusterResizeSnapshot};
    use crate::state::{StageWindow, SuspendedId, SuspendedWindow};

    fn stand_in(id: u64) -> StageWindow {
        StageWindow::Suspended(Rc::new(SuspendedWindow::new(
            SuspendedId(id),
            Size::from((100, 100)),
            AppIdentity {
                app_id: "app".into(),
                desktop_id: "app.desktop".into(),
                display_name: "App".into(),
            },
            Origin::Explicit,
            false,
        )))
    }

    fn snapshot_with_shifted_member(id: u64) -> ClusterResizeSnapshot {
        let mut snap = ClusterResizeSnapshot::empty();
        snap.members.push(ClusterResizeMember {
            window: ClusterMember::Suspended(SuspendedId(id)),
            initial_pos: CanvasLoc::from((0, 0)),
            initial_rect: SnapRect {
                x_low: 0.0,
                x_high: 100.0,
                y_low: 0.0,
                y_high: 100.0,
            },
            axis_x: Some(Side::Right),
            axis_y: None,
        });
        snap.primary_rect = SnapRect {
            x_low: 5000.0,
            x_high: 5100.0,
            y_low: 5000.0,
            y_high: 5100.0,
        };
        snap.resize_edges = 0;
        snap
    }

    #[test]
    fn dismissed_standin_member_degrades_to_dead_rect() {
        let mut stage: Stage<StageWindow> = Stage::new();
        stage.map(stand_in(1), (0, 0));
        let shifts = snapshot_with_shifted_member(1).compute_shifts(&stage, 100, 0, 8.0);
        assert_eq!(
            shifts.get(&0),
            Some(&(100, 0)),
            "a live member takes its edge-delta shift"
        );

        let empty: Stage<StageWindow> = Stage::new();
        let shifts = snapshot_with_shifted_member(1).compute_shifts(&empty, 100, 0, 8.0);
        assert!(
            !shifts.contains_key(&0),
            "a dismissed stand-in no longer pushes as a ghost"
        );
    }
}
