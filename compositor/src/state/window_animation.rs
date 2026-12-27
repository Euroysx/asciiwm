use std::collections::HashMap;
use std::time::{Duration, Instant};

use smithay::utils::{Logical, Point, Rectangle, Size};

use asciiwm::stage::ElementId;

use super::PendingView;

const PROGRESS_DONE_EPSILON: f64 = 0.01;
const TARGET_MOVED_EPSILON: f64 = 0.5;
pub(crate) const MAX_ENDPOINT_HOLD: Duration = Duration::from_millis(500);
pub(crate) const MAX_START_HOLD: Duration = Duration::from_millis(300);
pub(crate) const MIN_ANIMATED_RESIZE: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StartHold {
    Off,
    Armed,
    Until(Instant),
}

impl StartHold {
    pub fn is_held(self) -> bool {
        !matches!(self, StartHold::Off)
    }

    fn holds_at(self, now: Instant) -> bool {
        match self {
            StartHold::Off => false,
            StartHold::Armed => true,
            StartHold::Until(deadline) => now < deadline,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AnimatedVisual {
    pub loc: Point<f64, Logical>,
    pub size: Size<f64, Logical>,
    pub alpha: f32,
    pub cap_content: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ContentPolicy {
    Cap,
    Stretch,
}

pub(crate) fn content_scale(
    visual: Size<f64, Logical>,
    committed: Size<f64, Logical>,
    cap_content: bool,
) -> (f64, f64) {
    let (sx, sy) = (
        visual.w / committed.w.max(1.0),
        visual.h / committed.h.max(1.0),
    );
    if cap_content {
        (sx.min(1.0), sy.min(1.0))
    } else {
        (sx, sy)
    }
}

pub(crate) fn chrome_alpha(from: f32, live: f32, travelled: f32) -> f32 {
    from + (live - from) * travelled
}

fn open_scale(amplitude: f64, p: f64) -> f64 {
    amplitude + (1.0 - amplitude) * p
}

fn open_alpha(p: f64) -> f32 {
    (1.0 - (1.0 - p) * (1.0 - p)) as f32
}

fn scaled_about_centre(rect: Rectangle<f64, Logical>, scale: f64) -> Rectangle<f64, Logical> {
    let size = rect.size.upscale(scale);
    Rectangle::new(
        rect.loc + Point::from(((rect.size.w - size.w) / 2.0, (rect.size.h - size.h) / 2.0)),
        size,
    )
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AnimSpace {
    Canvas,
    Screen(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GeometryRole {
    Normal,
    FullscreenEntry {
        was_pinned: bool,
    },
    FullscreenExit {
        output: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FullscreenCover {
    pub output: String,
    pub view: Option<(Point<f64, Logical>, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FrozenPicture {
    pub fullscreen_on: Option<FullscreenCover>,
    pub bare: bool,
    pub pinned: bool,
    pub undrawn: bool,
}

pub(crate) type ScopingEntry = (ElementId, Option<(AnimSpace, Rectangle<f64, Logical>)>);

#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
enum AnimationKind {
    Open {
        progress: f64,
    },
    Geometry {
        visual: Rectangle<f64, Logical>,
        from: Rectangle<f64, Logical>,
        leg_target: Rectangle<f64, Logical>,
        progress: f64,
        space: AnimSpace,
        requested_size: Option<Size<i32, Logical>>,
        buffer_stale: bool,
        content_policy: ContentPolicy,
        last_committed_size: Size<i32, Logical>,
        hold_deadline: Option<Instant>,
        start_hold: StartHold,
        picture: FrozenPicture,
        chrome_travelled: f64,
        generation: u64,
        role: GeometryRole,
        pending_view: Option<PendingView>,
        waits_for: Option<ElementId>,
        open_fade: Option<f64>,
    },
}

struct WindowAnimation {
    kind: AnimationKind,
}

#[derive(Default)]
pub(crate) struct WindowAnimations {
    animations: HashMap<ElementId, WindowAnimation>,
    generation: u64,
}

impl WindowAnimations {
    pub fn len(&self) -> usize {
        self.animations.len()
    }

    pub fn is_active(&self) -> bool {
        !self.animations.is_empty()
    }

    pub fn remove(&mut self, id: ElementId) {
        self.animations.remove(&id);
    }

    pub fn retain_ids(&mut self, mut resolves: impl FnMut(ElementId) -> bool) {
        self.animations.retain(|id, _| resolves(*id));
    }

    pub fn start_open(&mut self, id: ElementId) {
        self.animations.insert(
            id,
            WindowAnimation {
                kind: AnimationKind::Open { progress: 0.0 },
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_geometry(
        &mut self,
        id: ElementId,
        seed: Rectangle<f64, Logical>,
        space: AnimSpace,
        requested_size: Option<Size<i32, Logical>>,
        committed_size: Size<i32, Logical>,
        role: GeometryRole,
        replace_visual: bool,
        content_policy: ContentPolicy,
        picture: FrozenPicture,
        waits_for: Option<ElementId>,
        open_fade: Option<f64>,
    ) {
        if let Some(WindowAnimation {
            kind:
                AnimationKind::Geometry {
                    visual,
                    from,
                    leg_target,
                    progress,
                    space: entry_space,
                    requested_size: entry_request,
                    role: entry_role,
                    hold_deadline,
                    last_committed_size,
                    buffer_stale,
                    content_policy: entry_policy,
                    start_hold,
                    picture: entry_picture,
                    chrome_travelled,
                    generation: entry_generation,
                    pending_view,
                    waits_for: entry_waits_for,
                    open_fade: _,
                },
        }) = self.animations.get_mut(&id)
        {
            if replace_visual || *entry_space != space {
                *visual = seed;
                entry_picture.fullscreen_on = None;
            }
            *from = *visual;
            *leg_target = *visual;
            *progress = 0.0;
            *entry_space = space;
            *entry_role = role;
            *last_committed_size = committed_size;
            if waits_for.is_some() {
                *entry_waits_for = waits_for;
            }
            if requested_size.is_some() {
                *entry_request = requested_size;
                *buffer_stale = true;
                *entry_policy = content_policy;
                *hold_deadline = None;
                *pending_view = None;
                if !start_hold.is_held() {
                    *entry_picture = picture;
                    *chrome_travelled = 0.0;
                }
                self.generation += 1;
                *entry_generation = self.generation;
                *start_hold = if content_policy == ContentPolicy::Cap {
                    StartHold::Armed
                } else {
                    StartHold::Off
                };
            }
            return;
        }
        if requested_size.is_some() {
            self.generation += 1;
        }
        let generation = self.generation;
        self.animations.insert(
            id,
            WindowAnimation {
                kind: AnimationKind::Geometry {
                    visual: seed,
                    from: seed,
                    leg_target: seed,
                    progress: 0.0,
                    space,
                    requested_size,
                    buffer_stale: requested_size.is_some(),
                    content_policy,
                    last_committed_size: committed_size,
                    hold_deadline: None,
                    start_hold: if requested_size.is_some() && content_policy == ContentPolicy::Cap
                    {
                        StartHold::Armed
                    } else {
                        StartHold::Off
                    },
                    picture,
                    chrome_travelled: 0.0,
                    generation,
                    role,
                    pending_view: None,
                    waits_for,
                    open_fade,
                },
            },
        );
    }

    pub fn open_unshown(&self, id: ElementId) -> bool {
        matches!(
            self.animations.get(&id),
            Some(WindowAnimation {
                kind: AnimationKind::Open { progress }
            }) if *progress == 0.0
        )
    }

    pub fn clear_waits_for(&mut self, id: ElementId) {
        if let Some(WindowAnimation {
            kind: AnimationKind::Geometry { waits_for, .. },
        }) = self.animations.get_mut(&id)
        {
            *waits_for = None;
        }
    }

    pub fn open_progress(&self, id: ElementId) -> Option<f64> {
        match self.animations.get(&id) {
            Some(WindowAnimation {
                kind: AnimationKind::Open { progress },
            }) => Some(*progress),
            Some(WindowAnimation {
                kind: AnimationKind::Geometry { open_fade, .. },
            }) => *open_fade,
            None => None,
        }
    }

    pub fn has_open_fade(&self, id: ElementId) -> bool {
        matches!(
            self.animations.get(&id),
            Some(WindowAnimation {
                kind: AnimationKind::Geometry {
                    open_fade: Some(_),
                    ..
                }
            })
        )
    }

    pub fn stage_pending_view(&mut self, id: ElementId, view: PendingView) {
        if let Some(WindowAnimation {
            kind: AnimationKind::Geometry { pending_view, .. },
        }) = self.animations.get_mut(&id)
        {
            *pending_view = Some(view);
        }
    }

    pub fn drop_pending_views_on(&mut self, output: &str) {
        for animation in self.animations.values_mut() {
            if let AnimationKind::Geometry { pending_view, .. } = &mut animation.kind
                && pending_view.as_ref().is_some_and(|v| v.output == output)
            {
                *pending_view = None;
            }
        }
    }

    pub fn pending_view_on(&self, output: &str) -> Option<&PendingView> {
        self.animations
            .values()
            .find_map(|animation| match &animation.kind {
                AnimationKind::Geometry {
                    pending_view: Some(view),
                    ..
                } if view.output == output => Some(view),
                _ => None,
            })
    }

    pub fn take_pending_view(&mut self, id: ElementId) -> Option<PendingView> {
        match self.animations.get_mut(&id) {
            Some(WindowAnimation {
                kind: AnimationKind::Geometry { pending_view, .. },
            }) => pending_view.take(),
            _ => None,
        }
    }

    pub fn start_held(&self, id: ElementId) -> bool {
        matches!(
            self.animations.get(&id),
            Some(WindowAnimation {
                kind: AnimationKind::Geometry { start_hold, .. }
            }) if start_hold.is_held()
        )
    }

    pub fn frozen_pinned(&self, id: ElementId) -> Option<bool> {
        match self.animations.get(&id) {
            Some(WindowAnimation {
                kind:
                    AnimationKind::Geometry {
                        start_hold,
                        picture,
                        ..
                    },
            }) if start_hold.is_held() => Some(picture.pinned),
            _ => None,
        }
    }

    pub fn chrome_ramp(&self, id: ElementId) -> Option<(f32, f32)> {
        let Some(WindowAnimation {
            kind:
                AnimationKind::Geometry {
                    picture,
                    chrome_travelled,
                    ..
                },
        }) = self.animations.get(&id)
        else {
            return None;
        };
        if picture.undrawn {
            return None;
        }
        let from = if picture.bare { 0.0 } else { 1.0 };
        let travelled = chrome_travelled.clamp(0.0, 1.0) as f32;
        Some((from, travelled))
    }

    pub fn frozen_fullscreen_on(
        &self,
        output: &str,
        camera: Point<f64, Logical>,
        zoom: f64,
    ) -> Option<ElementId> {
        self.animations.iter().find_map(|(id, a)| match &a.kind {
            AnimationKind::Geometry {
                start_hold,
                picture,
                ..
            } if start_hold.is_held()
                && picture.fullscreen_on.as_ref().is_some_and(|cover| {
                    cover.output == output
                        && cover.view.is_none_or(|(c, z)| c == camera && z == zoom)
                }) =>
            {
                Some(*id)
            }
            _ => None,
        })
    }

    fn freeze_state(&self, id: ElementId) -> Option<(StartHold, Option<ElementId>)> {
        match self.animations.get(&id) {
            Some(WindowAnimation {
                kind:
                    AnimationKind::Geometry {
                        start_hold,
                        waits_for,
                        ..
                    },
            }) => Some((*start_hold, *waits_for)),
            _ => None,
        }
    }

    pub fn frozen_at(&self, id: ElementId, now: Instant) -> bool {
        let Some((start_hold, waits_for)) = self.freeze_state(id) else {
            return false;
        };
        if start_hold.holds_at(now) {
            return true;
        }
        waits_for.is_some_and(|other| {
            self.freeze_state(other)
                .is_some_and(|(hold, _)| hold.holds_at(now))
        })
    }

    pub fn any_start_held(&self) -> bool {
        self.animations.values().any(|a| {
            matches!(&a.kind, AnimationKind::Geometry { start_hold, .. } if start_hold.is_held())
        })
    }

    pub fn generation_of(&self, id: ElementId) -> Option<u64> {
        match self.animations.get(&id) {
            Some(WindowAnimation {
                kind: AnimationKind::Geometry { generation, .. },
            }) => Some(*generation),
            _ => None,
        }
    }

    pub fn geometry_space(&self, id: ElementId) -> Option<AnimSpace> {
        match self.animations.get(&id) {
            Some(WindowAnimation {
                kind: AnimationKind::Geometry { space, .. },
            }) => Some(space.clone()),
            _ => None,
        }
    }

    pub fn geometry_visual_rect(&self, id: ElementId) -> Option<Rectangle<f64, Logical>> {
        match self.animations.get(&id) {
            Some(WindowAnimation {
                kind: AnimationKind::Geometry { visual, .. },
            }) => Some(*visual),
            _ => None,
        }
    }

    pub fn canvas_visual_rect(&self, id: ElementId) -> Option<Rectangle<f64, Logical>> {
        match self.animations.get(&id) {
            Some(WindowAnimation {
                kind:
                    AnimationKind::Geometry {
                        visual,
                        space: AnimSpace::Canvas,
                        ..
                    },
            }) => Some(*visual),
            _ => None,
        }
    }

    pub fn fullscreen_entry_active(&self, id: ElementId) -> bool {
        matches!(
            self.animations.get(&id),
            Some(WindowAnimation {
                kind: AnimationKind::Geometry {
                    role: GeometryRole::FullscreenEntry { .. },
                    ..
                }
            })
        )
    }

    pub fn scoping_entries(&self) -> Vec<ScopingEntry> {
        self.animations
            .iter()
            .map(|(id, a)| match &a.kind {
                AnimationKind::Open { .. } => (*id, None),
                AnimationKind::Geometry { visual, space, .. } => {
                    (*id, Some((space.clone(), *visual)))
                }
            })
            .collect()
    }

    pub fn animated_visual(
        &self,
        id: ElementId,
        target_loc: Point<f64, Logical>,
        target_size: Size<f64, Logical>,
        amplitude: f64,
    ) -> AnimatedVisual {
        let Some(animation) = self.animations.get(&id) else {
            return AnimatedVisual {
                loc: target_loc,
                size: target_size,
                alpha: 1.0,
                cap_content: false,
            };
        };
        match &animation.kind {
            AnimationKind::Open { progress } => {
                let p = progress.clamp(0.0, 1.0);
                let rect = scaled_about_centre(
                    Rectangle::new(target_loc, target_size),
                    open_scale(amplitude, p),
                );
                AnimatedVisual {
                    loc: rect.loc,
                    size: rect.size,
                    alpha: open_alpha(p),
                    cap_content: false,
                }
            }
            AnimationKind::Geometry {
                visual,
                buffer_stale,
                content_policy,
                start_hold,
                open_fade,
                ..
            } => {
                let (rect, alpha) = match open_fade {
                    Some(fade) => {
                        let p = fade.clamp(0.0, 1.0);
                        (
                            scaled_about_centre(*visual, open_scale(amplitude, p)),
                            open_alpha(p),
                        )
                    }
                    None => (*visual, 1.0),
                };
                AnimatedVisual {
                    loc: rect.loc,
                    size: rect.size,
                    alpha,
                    cap_content: !start_hold.is_held()
                        && *buffer_stale
                        && *content_policy == ContentPolicy::Cap,
                }
            }
        }
    }

    pub fn on_window_commit(
        &mut self,
        id: ElementId,
        committed_size: Size<i32, Logical>,
    ) -> Option<u64> {
        let Some(WindowAnimation {
            kind:
                AnimationKind::Geometry {
                    requested_size,
                    last_committed_size,
                    buffer_stale,
                    start_hold,
                    generation,
                    ..
                },
        }) = self.animations.get_mut(&id)
        else {
            return None;
        };
        let Some(request) = *requested_size else {
            if committed_size != *last_committed_size {
                *buffer_stale = false;
            }
            *last_committed_size = committed_size;
            return None;
        };
        let mut released = None;
        if committed_size == request || committed_size != *last_committed_size {
            *requested_size = None;
            *buffer_stale = false;
            released = start_hold.is_held().then_some(*generation);
            *start_hold = StartHold::Off;
        }
        *last_committed_size = committed_size;
        released
    }

    pub fn tick_entry(
        &mut self,
        id: ElementId,
        target_loc: Point<f64, Logical>,
        live_size: Size<f64, Logical>,
        frame_factor: f64,
        now: Instant,
        eligible: bool,
    ) -> bool {
        let waiting = match self.animations.get(&id) {
            Some(WindowAnimation {
                kind:
                    AnimationKind::Geometry {
                        waits_for: Some(other),
                        ..
                    },
            }) => self.frozen_at(*other, now),
            _ => false,
        };
        let Some(animation) = self.animations.get_mut(&id) else {
            return false;
        };
        match &mut animation.kind {
            AnimationKind::Open { progress } => {
                if !eligible {
                    return false;
                }
                *progress += (1.0 - *progress) * frame_factor;
                1.0 - *progress > PROGRESS_DONE_EPSILON
            }
            AnimationKind::Geometry {
                visual,
                from,
                leg_target,
                progress,
                requested_size,
                hold_deadline,
                start_hold,
                waits_for,
                open_fade,
                chrome_travelled,
                ..
            } => {
                if !eligible {
                    return false;
                }
                if *start_hold == StartHold::Armed {
                    *start_hold = StartHold::Until(now + MAX_START_HOLD);
                }
                let frozen = start_hold.holds_at(now);
                if !frozen && let Some(fade) = *open_fade {
                    let fade = fade + (1.0 - fade) * frame_factor;
                    *open_fade = (1.0 - fade > PROGRESS_DONE_EPSILON).then_some(fade);
                }
                if waiting {
                    return true;
                }
                *waits_for = None;
                if frozen {
                    return true;
                }
                *start_hold = StartHold::Off;
                *chrome_travelled += (1.0 - *chrome_travelled) * frame_factor;
                let target = Rectangle::new(
                    target_loc,
                    requested_size.map(|s| s.to_f64()).unwrap_or(live_size),
                );
                let moved = (target.loc.x - leg_target.loc.x).abs() > TARGET_MOVED_EPSILON
                    || (target.loc.y - leg_target.loc.y).abs() > TARGET_MOVED_EPSILON
                    || (target.size.w - leg_target.size.w).abs() > TARGET_MOVED_EPSILON
                    || (target.size.h - leg_target.size.h).abs() > TARGET_MOVED_EPSILON;
                if moved {
                    *from = *visual;
                    *leg_target = target;
                    *progress = 0.0;
                }
                *progress += (1.0 - *progress) * frame_factor;
                let p = progress.clamp(0.0, 1.0);
                visual.loc = Point::from((
                    from.loc.x + (target.loc.x - from.loc.x) * p,
                    from.loc.y + (target.loc.y - from.loc.y) * p,
                ));
                visual.size = Size::from((
                    (from.size.w + (target.size.w - from.size.w) * p).max(0.0),
                    (from.size.h + (target.size.h - from.size.h) * p).max(0.0),
                ));

                if 1.0 - *progress > PROGRESS_DONE_EPSILON {
                    return true;
                }
                if requested_size.is_none() {
                    return false;
                }
                *visual = target;
                match hold_deadline {
                    Some(deadline) if now >= *deadline => {
                        *requested_size = None;
                        true
                    }
                    Some(_) => true,
                    None => {
                        *hold_deadline = Some(now + MAX_ENDPOINT_HOLD);
                        true
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod chrome_alpha_tests {
    use super::*;

    const WINDOWED: f32 = 1.0;
    const FULLSCREEN: f32 = 0.0;

    #[test]
    fn a_fullscreen_entry_fades_the_chrome_out_over_the_leg() {
        assert_eq!(chrome_alpha(WINDOWED, FULLSCREEN, 0.0), 1.0);
        assert_eq!(chrome_alpha(WINDOWED, FULLSCREEN, 0.5), 0.5);
        assert_eq!(chrome_alpha(WINDOWED, FULLSCREEN, 1.0), 0.0);
    }

    #[test]
    fn a_fullscreen_exit_fades_the_chrome_in_over_the_leg() {
        assert_eq!(chrome_alpha(FULLSCREEN, WINDOWED, 0.0), 0.0);
        assert_eq!(chrome_alpha(FULLSCREEN, WINDOWED, 0.5), 0.5);
        assert_eq!(chrome_alpha(FULLSCREEN, WINDOWED, 1.0), 1.0);
    }

    #[test]
    fn a_leg_between_like_pictures_never_moves_the_chrome() {
        for travelled in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert_eq!(chrome_alpha(WINDOWED, WINDOWED, travelled), 1.0);
            assert_eq!(chrome_alpha(FULLSCREEN, FULLSCREEN, travelled), 0.0);
        }
    }
}

#[cfg(test)]
mod content_scale_tests {
    use super::*;

    fn size(w: f64, h: f64) -> Size<f64, Logical> {
        Size::from((w, h))
    }

    #[test]
    fn stale_content_is_never_magnified() {
        let (sx, sy) = content_scale(size(1896.0, 1056.0), size(400.0, 300.0), true);
        assert_eq!((sx, sy), (1.0, 1.0));
    }

    #[test]
    fn stale_content_still_minifies() {
        let (sx, _) = content_scale(size(200.0, 150.0), size(400.0, 300.0), true);
        assert_eq!(sx, 0.5);
    }

    #[test]
    fn fresh_content_scales_freely() {
        let (sx, sy) = content_scale(size(800.0, 600.0), size(400.0, 300.0), false);
        assert_eq!((sx, sy), (2.0, 2.0));
    }
}
