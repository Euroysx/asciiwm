use std::time::{Duration, Instant};

use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Logical, Point, Rectangle, Size};
use smithay::wayland::seat::WaylandFocus;

use asciiwm::canvas::{CanvasPos, canvas_to_screen, visible_canvas_rect};
use asciiwm::config::TitleBarStyle;

use super::{AsciiWm, output_logical_size, output_state};
use crate::beat::TitleBeat;
use crate::decorations::DecorationKey;
use crate::title_glow::TitleGlow;

const STEP: Duration = Duration::from_millis(15);

#[derive(Default)]
pub struct GlowPointer {
    stepped: Option<Instant>,
    at: Option<Point<f64, Logical>>,
    last: Point<f64, Logical>,
    speed: f64,
    pub alive: bool,
    pub beat: TitleBeat,
}

impl AsciiWm {
    pub(crate) fn hear_beat(&mut self, levels: &[f32], hit: f32, color: Option<[u8; 4]>) {
        let hidden = self.session_lock.is_locked()
            || self.decorations.is_empty()
            || self.config.decorations.title_bar_style != TitleBarStyle::Ascii
            || (self.space.outputs()).all(|output| self.fullscreen_conceals_canvas(output));
        if hidden {
            self.title_glow.beat.rest();
            return;
        }
        let decorations = &mut self.config.decorations;
        if decorations.title_bar_glow.is_none() {
            let Some(color) = color else { return };
            if decorations.beat_glow != Some(color) {
                decorations.beat_glow = Some(color);
                for deco in self.decorations.values_mut() {
                    deco.redraw(&self.config.decorations);
                }
            }
        }
        let resting = !self.title_glow.beat.alive();
        self.title_glow.beat.hear(levels, hit);
        if resting && self.title_glow.beat.alive() {
            self.title_glow.alive = true;
            self.mark_all_dirty();
        }
    }

    pub(crate) fn tick_title_glow(&mut self, now: Instant) {
        let decorations = &self.config.decorations;
        let mouse = decorations.title_bar_glow.is_some();
        if !(mouse || decorations.beat_glow.is_some())
            || decorations.title_bar_style != TitleBarStyle::Ascii
            || self.decorations.is_empty()
            || self.session_lock.is_locked()
        {
            self.title_glow.alive = false;
            self.title_glow.beat.rest();
            return;
        }
        let since = self
            .title_glow
            .stepped
            .map(|t| now.saturating_duration_since(t));
        if since.is_some_and(|s| s < STEP) {
            return;
        }
        let Some((pointer, output)) = self.seat.get_pointer().zip(self.active_output()) else {
            return;
        };
        self.title_glow.stepped = Some(now);
        let outputs: Vec<_> = self.space.outputs().cloned().collect();
        if outputs.iter().all(|o| self.fullscreen_conceals_canvas(o)) {
            self.title_glow.alive = false;
            self.title_glow.beat.rest();
            return;
        }
        let dt = since.map_or(0.015, |s| s.as_secs_f64()).clamp(0.001, 0.05);
        let (camera, zoom) = {
            let os = output_state(&output);
            (os.camera, os.zoom)
        };
        let to = canvas_to_screen(CanvasPos(pointer.current_location()), camera, zoom).0;

        self.title_glow.beat.step(dt as f32);
        let glow = &mut self.title_glow;
        let mut at = glow.at.unwrap_or(to);
        let far = |a: Point<f64, Logical>, b: Point<f64, Logical>| (a.x - b.x).hypot(a.y - b.y);
        let moved = if glow.at.is_some() {
            far(to, glow.last)
        } else {
            0.0
        };
        glow.speed += (moved / dt - glow.speed) * (1.0 - (-dt * 14.0).exp());
        glow.last = to;
        let share = 1.0 - (-dt * 15.0).exp();
        at.x += (to.x - at.x) * share;
        at.y += (to.y - at.y) * share;
        let mut alive = far(to, at) > 0.3 || glow.speed > 6.0;
        if !alive {
            at = to;
            glow.speed = 0.0;
        }
        glow.at = Some(at);
        let stir = (glow.speed / 700.0).min(1.0) as f32;

        let beat = Some(&self.title_glow.beat).filter(|b| b.alive());
        alive |= beat.is_some();
        let on_canvas = Point::from((camera.x + at.x / zoom, camera.y + at.y / zoom));
        let seen = visible_canvas_rect(camera, output_logical_size(&output), zoom);
        let elsewhere: Vec<_> = (outputs.iter().filter(|o| **o != output))
            .map(|o| {
                let os = output_state(o);
                visible_canvas_rect(os.camera, output_logical_size(o), os.zoom)
            })
            .collect();
        let name = output.name();
        let bar = f64::from(self.config.decorations.title_bar_height);
        let mut changed = false;
        let mut cooled = false;
        for element in self.stage.windows() {
            let key = match element.suspended() {
                Some(s) => DecorationKey::Suspended(s.id),
                None => match element.wl_surface() {
                    Some(s) => DecorationKey::Surface(s.id()),
                    None => continue,
                },
            };
            let Some(deco) = self.decorations.get_mut(&key) else {
                continue;
            };
            let (origin, point, zoom) = match self.stage.pin_of(element) {
                Some(site) if site.output == name => (site.screen_pos.to_f64(), at, 1.0),
                Some(_) => {
                    cooled |= match beat {
                        Some(_) => {
                            deco.follow(TitleGlow::AWAY.into(), 1.0, 0.0, dt as f32, beat)
                        }
                        None => deco.cool(dt as f32),
                    };
                    alive |= deco.glows_on();
                    continue;
                }
                None => {
                    let Some(loc) = self.stage.position_of(element) else {
                        continue;
                    };
                    let loc = loc.to_f64();
                    let size = Size::from((f64::from(deco.width.max(1)), bar));
                    let frame = Rectangle::new(Point::from((loc.x, loc.y - bar)), size);
                    if !seen.overlaps(frame) {
                        let beat = beat.filter(|_| elsewhere.iter().any(|r| r.overlaps(frame)));
                        cooled |= match beat {
                            Some(_) => {
                                deco.follow(TitleGlow::AWAY.into(), 1.0, 0.0, dt as f32, beat)
                            }
                            None => deco.cool(dt as f32),
                        };
                        alive |= deco.glows_on();
                        continue;
                    }
                    (Point::from((loc.x, loc.y)), on_canvas, zoom)
                }
            };
            let point = if mouse {
                Point::from((point.x - origin.x, point.y - origin.y + bar))
            } else {
                TitleGlow::AWAY.into()
            };
            changed |= deco.follow(point, zoom, stir, dt as f32, beat);
            alive |= deco.glows_on();
        }
        self.title_glow.alive = alive;
        if cooled || (changed && !elsewhere.is_empty()) {
            self.redraws_needed.extend(outputs);
        } else if changed {
            self.redraws_needed.insert(output);
        }
    }
}
