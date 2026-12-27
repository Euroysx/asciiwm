use smithay::desktop::Window;
use smithay::output::Output;
use smithay::utils::{Logical, Point, Rectangle, Size};

use asciiwm::canvas::{CanvasLoc, rel_i32};

use super::window_animation::{AnimSpace, ContentPolicy, GeometryRole};
use super::{AsciiWm, StageWindow, output_logical_size, output_state};

impl AsciiWm {
    pub(crate) fn pin_window(&mut self, window: &Window) -> Result<(), String> {
        if self.stage.pin_of(window).is_some() {
            return Ok(());
        }
        let output = self.output_for_window(window);
        let pre_pin = output
            .as_ref()
            .and_then(|output| self.window_screen_rect_on(window, output));
        self.cancel_window_animation(window);
        self.drop_owed_recenter(window);
        let Some(output) = output else {
            return Err("no output to pin to".to_string());
        };
        let Some(loc) = self.stage.position_of(window) else {
            return Err("window has no position".to_string());
        };
        let (camera, zoom) = {
            let os = output_state(&output);
            (os.camera, os.zoom)
        };
        let screen = asciiwm::canvas::canvas_to_screen(
            asciiwm::canvas::CanvasPos(loc.to_f64()),
            camera,
            zoom,
        )
        .0;
        let screen_pos = Point::from((rel_i32(screen.x.round()), rel_i32(screen.y.round())));
        self.stage.drop_from_focus_history(window);
        self.stage.set_pin(
            window,
            asciiwm::stage::PinnedSite {
                output: output.name(),
                screen_pos,
            },
        );
        if let Some(seed) = pre_pin {
            self.begin_geometry_animation_seeded(
                window,
                seed,
                AnimSpace::Screen(output.name()),
                None,
                GeometryRole::Normal,
                ContentPolicy::Cap,
                None,
            );
        }
        Ok(())
    }

    pub(crate) fn unpin_window(&mut self, window: &Window, activate: bool) {
        let Some(site) = self.stage.pin_of(window).cloned() else {
            return;
        };
        let output = self.output_by_name(&site.output);
        let pre_unpin = output
            .as_ref()
            .and_then(|output| self.window_screen_rect_on(window, output));
        self.cancel_window_animation(window);
        self.drop_owed_recenter(window);
        self.stage.take_pin(window);
        if let Some(output) = output {
            let (camera, zoom) = {
                let os = output_state(&output);
                (os.camera, os.zoom)
            };
            let canvas = CanvasLoc::rounded(
                asciiwm::canvas::screen_to_canvas(
                    asciiwm::canvas::ScreenPos(site.screen_pos.to_f64()),
                    camera,
                    zoom,
                )
                .0,
            );
            self.map_window(window.clone(), canvas, activate);
            let landed = self.window_screen_rect_on(window, &output);
            if let Some(screen) = pre_unpin
                && landed.is_none_or(|landed| {
                    let edges = |r: Rectangle<f64, Logical>| {
                        [r.loc.x, r.loc.y, r.loc.x + r.size.w, r.loc.y + r.size.h]
                    };
                    edges(screen)
                        .into_iter()
                        .zip(edges(landed))
                        .any(|(a, b)| (a - b).abs() >= 1.0)
                })
            {
                let seed = Rectangle::new(
                    Point::from((
                        camera.x + screen.loc.x / zoom,
                        camera.y + screen.loc.y / zoom,
                    )),
                    Size::from((screen.size.w / zoom, screen.size.h / zoom)),
                );
                self.begin_geometry_animation_seeded(
                    window,
                    seed,
                    AnimSpace::Canvas,
                    None,
                    GeometryRole::Normal,
                    ContentPolicy::Cap,
                    None,
                );
            }
        }
    }

    pub(super) fn sync_pinned_locs(&mut self) {
        if !self.stage.has_pinned() {
            return;
        }
        let pinned: Vec<(StageWindow, asciiwm::stage::PinnedSite)> = self
            .stage
            .pinned_windows()
            .map(|(w, site)| (w.clone(), site.clone()))
            .collect();
        for (window, site) in pinned {
            let Some(output) = self.output_by_name(&site.output) else {
                continue;
            };
            let (camera, zoom) = {
                let os = output_state(&output);
                (os.camera, os.zoom)
            };
            let canvas = CanvasLoc::rounded(
                asciiwm::canvas::screen_to_canvas(
                    asciiwm::canvas::ScreenPos(site.screen_pos.to_f64()),
                    camera,
                    zoom,
                )
                .0,
            );
            self.stage.set_position(&window, canvas);
        }
    }

    pub(crate) fn send_pinned_to_output(&mut self, window: &Window, target: &Output) {
        let Some(mut site) = self.stage.pin_of(window).cloned() else {
            return;
        };
        if site.output == target.name() {
            return;
        }
        let target_size = output_logical_size(target);
        let chrome = self.element_chrome(window);
        site.output = target.name();
        site.screen_pos =
            clamp_pin_frame(site.screen_pos, window.geometry().size, target_size, chrome);
        self.stage.set_pin(window, site);
        self.stage.retarget(window, Point::default());
        self.sync_pinned_locs();
    }

    pub fn reassign_orphaned_pinned(&mut self, to: &Output) {
        let live: Vec<String> = self.space.outputs().map(|o| o.name()).collect();
        let to_size = output_logical_size(to);
        let orphans: Vec<(StageWindow, asciiwm::stage::PinnedSite)> = self
            .stage
            .pinned_windows()
            .filter(|(_, site)| !live.contains(&site.output))
            .map(|(w, site)| (w.clone(), site.clone()))
            .collect();
        let moved = !orphans.is_empty();
        for (window, mut site) in orphans {
            let chrome = self.element_chrome(&window);
            site.output = to.name();
            site.screen_pos =
                clamp_pin_frame(site.screen_pos, window.geometry().size, to_size, chrome);
            self.stage.set_pin(&window, site);
        }
        if moved {
            self.sync_pinned_locs();
        }
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            let Some((saved_size, window)) = self
                .stage
                .fullscreen_on(&output.name())
                .map(|fs| (fs.saved_size, fs.window.clone()))
            else {
                continue;
            };
            let chrome = self.element_chrome(&window);
            let mut os = output_state(&output);
            if let Some(ret) = os.fullscreen_return.as_mut()
                && let Some(site) = ret.pinned.as_mut()
                && !live.contains(&site.output)
            {
                site.output = to.name();
                site.screen_pos = clamp_pin_frame(site.screen_pos, saved_size, to_size, chrome);
            }
        }
    }

    pub fn is_pinned<Q>(&self, window: &Q) -> bool
    where
        StageWindow: PartialEq<Q>,
    {
        self.stage.is_pinned(window)
    }
}

pub(crate) fn clamp_pin_frame(
    screen_pos: Point<i32, Logical>,
    content_size: Size<i32, Logical>,
    output_size: Size<i32, Logical>,
    chrome: asciiwm::canvas::Chrome,
) -> Point<i32, Logical> {
    let frame_size = chrome.frame_size(content_size);
    let frame = chrome.frame_loc(screen_pos);
    chrome.content_loc(Point::from((
        frame.x.clamp(0, (output_size.w - frame_size.w).max(0)),
        frame.y.clamp(0, (output_size.h - frame_size.h).max(0)),
    )))
}
