use std::collections::HashSet;

use smithay::desktop::Window;
use smithay::utils::{Logical, Point, Rectangle, Size};
use smithay::wayland::seat::WaylandFocus;

use asciiwm::canvas::{CanvasLoc, Chrome};

use super::fence::frame_of;
use super::{AUTO_PLACE_CLUSTER_THRESHOLD, AsciiWm, StageWindow};

impl AsciiWm {
    pub fn cursor_placement_pos(
        &self,
        window_size: Size<i32, Logical>,
        chrome: Chrome,
    ) -> Option<CanvasLoc> {
        if self.session_lock.is_locked() {
            return None;
        }
        self.active_output()?;

        let pointer = self.seat.get_pointer()?;
        let cursor = pointer.current_location();

        let usable = self.get_usable_area();
        let zoom = self.zoom();
        let camera = self.camera();
        let cx_min = camera.x + usable.loc.x as f64 / zoom;
        let cy_min = camera.y + usable.loc.y as f64 / zoom;
        let cx_max = camera.x + (usable.loc.x + usable.size.w) as f64 / zoom;
        let cy_max = camera.y + (usable.loc.y + usable.size.h) as f64 / zoom;

        let bar_f = chrome.bar as f64;
        let bw = chrome.border as f64;
        let raw_x = cursor.x - window_size.w as f64 / 2.0;
        let raw_y = cursor.y - window_size.h as f64 / 2.0 + bar_f / 2.0;

        let max_x = (cx_max - window_size.w as f64 - bw).max(cx_min + bw);
        let max_y = (cy_max - window_size.h as f64 - bw).max(cy_min + bar_f + bw);
        let x = raw_x.clamp(cx_min + bw, max_x);
        let y = raw_y.clamp(cy_min + bar_f + bw, max_y);

        Some(CanvasLoc::rounded(Point::from((x, y))))
    }

    pub(super) fn center_placement_pos(
        &self,
        size: Size<i32, Logical>,
        chrome: Chrome,
    ) -> CanvasLoc {
        let output = self
            .active_output()
            .filter(|o| self.space.output_geometry(o).is_some());
        if let Some(output) = output {
            let target_zoom =
                self.navigation_target_zoom(&output, self.config.zoom_reset_on_new_window);
            let align = self.align_point_on(&output, chrome, size, target_zoom);
            let bar_f = chrome.bar as f64;
            let cam = self.camera();
            let z = self.zoom();
            CanvasLoc::rounded(Point::from((
                cam.x + align.x / z,
                cam.y + bar_f / 2.0 + align.y / z,
            ))) - Point::from((size.w / 2, size.h / 2))
        } else {
            CanvasLoc::rounded(self.config.home)
        }
    }

    pub fn auto_placement_pos(
        &self,
        new_window: &Window,
        anchor: Option<&StageWindow>,
        new_size: Size<i32, Logical>,
        chrome: Chrome,
    ) -> Option<CanvasLoc> {
        if let Some(focused) = anchor.filter(|a| self.usable_auto_anchor(a)) {
            return self.place_adjacent_to(focused, new_window, new_size, chrome);
        }

        if self.suppress_auto_anchor {
            return None;
        }

        let anchor = self.nearest_auto_anchor(new_window)?;
        self.place_adjacent_to(&anchor, new_window, new_size, chrome)
    }

    pub(super) fn usable_auto_anchor(&self, anchor: &StageWindow) -> bool {
        self.is_canvas_window(anchor)
            && self.window_visible_at_least(anchor, AUTO_PLACE_CLUSTER_THRESHOLD)
    }

    fn nearest_auto_anchor(&self, placing: &Window) -> Option<StageWindow> {
        let origin = self.viewport_center_canvas();
        self.stage
            .windows()
            .rev()
            .filter(|w| {
                *w != placing
                    && self.is_canvas_window(*w)
                    && !self.awaiting_placement(w)
                    && self.window_visible_at_least(*w, AUTO_PLACE_CLUSTER_THRESHOLD)
            })
            .map(|w| {
                let closest = self.element_closest_point(origin, w);
                let dist_sq = (closest.x - origin.x).powi(2) + (closest.y - origin.y).powi(2);
                (w, dist_sq)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(w, _)| self.placement_anchor(w.clone()))
    }

    pub(crate) fn awaiting_placement(&self, w: &StageWindow) -> bool {
        w.wl_surface()
            .is_some_and(|s| self.map_pending.contains_key(&*s))
    }

    pub fn place_adjacent_to(
        &self,
        anchor: &StageWindow,
        placing: &Window,
        new_size: Size<i32, Logical>,
        chrome: Chrome,
    ) -> Option<CanvasLoc> {
        self.place_adjacent(anchor, placing, new_size, chrome, &[], |pos| {
            self.slot_fits(pos, new_size, chrome)
        })
    }

    pub(super) fn place_adjacent_past(
        &self,
        anchor: &StageWindow,
        placing: &Window,
        new_size: Size<i32, Logical>,
        chrome: Chrome,
        young: &[Window],
    ) -> Option<CanvasLoc> {
        self.place_adjacent(anchor, placing, new_size, chrome, young, |pos| {
            self.slot_fits(pos, new_size, chrome)
        })
    }

    pub(crate) fn reflow_adjacent_to(
        &self,
        anchor: &StageWindow,
        window: &Window,
        new_size: Size<i32, Logical>,
        chrome: Chrome,
    ) -> Option<CanvasLoc> {
        let inside = self.stage.position_of(window).is_some_and(|loc| {
            self.frame_fits(loc, frame_of(chrome, super::configured_window_size(window)))
        });
        self.place_adjacent(anchor, window, new_size, chrome, &[], |pos| {
            !inside || self.slot_fits(pos, new_size, chrome)
        })
    }

    fn place_adjacent(
        &self,
        anchor: &StageWindow,
        placing: &Window,
        new_size: Size<i32, Logical>,
        chrome: Chrome,
        not_anchors: &[Window],
        fits: impl Fn((f64, f64)) -> bool,
    ) -> Option<CanvasLoc> {
        placing.wl_surface()?;

        let mut rects: Vec<asciiwm::layout::auto_placement::Rect> = Vec::new();
        let mut eligible: HashSet<usize> = HashSet::new();
        let mut anchor_idx: Option<usize> = None;
        for w in self.stage.windows() {
            if w == placing {
                continue;
            }
            let widget = w
                .wl_surface()
                .and_then(|s| asciiwm::config::applied_rule(&s))
                .is_some_and(|r| r.is_widget());
            let is_fs = self.is_window_fullscreen(w);
            if widget || is_fs || self.is_pinned(w) || self.hidden_by_deferred_adopt(w) {
                continue;
            }
            let Some(loc) = self.stage.position_of(w) else {
                continue;
            };
            let size = w.geometry().size;
            let b = self.window_ssd_bar(w);
            let bw = self.element_border_width(w) as f64;
            let idx = rects.len();
            rects.push(asciiwm::layout::auto_placement::Rect {
                x: loc.x() - bw,
                y: loc.y() - b as f64 - bw,
                w: size.w as f64 + 2.0 * bw,
                h: (size.h + b) as f64 + 2.0 * bw,
            });
            if w == anchor {
                anchor_idx = Some(idx);
                eligible.insert(idx);
            } else if !not_anchors.iter().any(|n| w == n) {
                eligible.insert(idx);
            }
        }
        let anchor_idx = anchor_idx?;

        let frame = chrome.frame_size(new_size);
        let (new_w_f, new_h_f) = (frame.w as f64, frame.h as f64);

        let camera = self.camera();
        let zoom = self.zoom();
        let vc_screen = self.usable_center_screen();
        let vc = (camera.x + vc_screen.x / zoom, camera.y + vc_screen.y / zoom);

        let pos = asciiwm::layout::auto_placement::place_auto_within(
            &rects,
            anchor_idx,
            &eligible,
            new_w_f,
            new_h_f,
            vc,
            self.config.snap_gap,
            fits,
        )?;

        Some(chrome.content_loc(CanvasLoc::rounded(Point::from(pos))))
    }

    fn slot_fits(&self, pos: (f64, f64), size: Size<i32, Logical>, chrome: Chrome) -> bool {
        let loc = chrome.content_loc(CanvasLoc::rounded(Point::from(pos)));
        self.frame_fits(loc, frame_of(chrome, size))
    }

    pub fn fullscreen_background_pos(
        &self,
        new_window: &Window,
        new_size: Size<i32, Logical>,
        chrome: Chrome,
    ) -> Option<CanvasLoc> {
        let output = self.active_output()?;
        let fs = self.stage.fullscreen_on(&output.name())?;

        let fs_bw = fs
            .window
            .wl_surface()
            .map_or(0, |s| self.window_border_width(&s)) as f64;
        let fs_bar = self.window_ssd_bar(&fs.window);
        let anchor_rect = asciiwm::layout::auto_placement::Rect {
            x: fs.saved_location.x() - fs_bw,
            y: fs.saved_location.y() - fs_bar as f64 - fs_bw,
            w: fs.saved_size.w as f64 + 2.0 * fs_bw,
            h: (fs.saved_size.h + fs_bar) as f64 + 2.0 * fs_bw,
        };

        let mut rects = vec![anchor_rect];
        let mut eligible: HashSet<usize> = HashSet::new();
        eligible.insert(0);

        for w in self.stage.windows() {
            if w == new_window || w == &fs.window {
                continue;
            }
            let widget = w
                .wl_surface()
                .and_then(|s| asciiwm::config::applied_rule(&s))
                .is_some_and(|r| r.is_widget());
            if widget || self.is_window_fullscreen(w) || self.is_pinned(w) {
                continue;
            }
            let Some(loc) = self.stage.position_of(w) else {
                continue;
            };
            let size = w.geometry().size;
            let b = self.window_ssd_bar(w);
            let bw = self.element_border_width(w) as f64;
            let idx = rects.len();
            rects.push(asciiwm::layout::auto_placement::Rect {
                x: loc.x() - bw,
                y: loc.y() - b as f64 - bw,
                w: size.w as f64 + 2.0 * bw,
                h: (size.h + b) as f64 + 2.0 * bw,
            });
            eligible.insert(idx);
        }

        let frame = chrome.frame_size(new_size);
        let (new_w_f, new_h_f) = (frame.w as f64, frame.h as f64);

        let vc = (
            anchor_rect.x + anchor_rect.w / 2.0,
            anchor_rect.y + anchor_rect.h / 2.0,
        );

        if let Some(pos) = asciiwm::layout::auto_placement::place_auto_within(
            &rects,
            0,
            &eligible,
            new_w_f,
            new_h_f,
            vc,
            self.config.snap_gap,
            |pos| self.slot_fits(pos, new_size, chrome),
        ) {
            return Some(chrome.content_loc(CanvasLoc::rounded(Point::from(pos))));
        }

        let gap = self.config.snap_gap.round() as i32;
        Some(fs.saved_location + Point::from((0, fs.saved_size.h + gap)))
    }

    pub fn cascade_position(
        &self,
        mut pos: CanvasLoc,
        skip: &Window,
        frame: Rectangle<f64, Logical>,
    ) -> CanvasLoc {
        let step = self.config.decorations.title_bar_height;
        let mut heading = Point::<i32, Logical>::from((step, step));
        let mut walked = Vec::new();
        loop {
            let dominated = self.stage.windows().any(|w| {
                w != skip
                    && self.stage.position_of(w).is_some_and(|loc| {
                        (loc.x() - pos.x()).abs() <= 2.0 && (loc.y() - pos.y()).abs() <= 2.0
                    })
            });
            if !dominated {
                break pos;
            }
            if self.fence_bounds().is_some() {
                heading = self.turn_at_fence(pos, heading, frame);
                if walked.contains(&(pos, heading)) {
                    break pos;
                }
                walked.push((pos, heading));
            }
            let next = pos + heading;
            if next == pos {
                break pos;
            }
            pos = next;
        }
    }

    fn turn_at_fence(
        &self,
        pos: CanvasLoc,
        heading: Point<i32, Logical>,
        frame: Rectangle<f64, Logical>,
    ) -> Point<i32, Logical> {
        let fits = |step: (i32, i32)| self.frame_fits(pos + Point::from(step), frame);
        let x = [heading.x, -heading.x].into_iter().find(|&x| fits((x, 0)));
        let y = [heading.y, -heading.y].into_iter().find(|&y| fits((0, y)));
        Point::from((x.unwrap_or(0), y.unwrap_or(0)))
    }
}
