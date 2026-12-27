use std::collections::HashMap;

use smithay::backend::input::TouchSlot;
use smithay::utils::{Logical, Point};

use asciiwm::config::{
    Action, AdaptivePanAction, BindingContext, Config, ContinuousAction, GestureConfigEntry,
    GestureTrigger, ThresholdAction, TouchThresholds,
};

use crate::input::gestures::{adaptive_step, direction_from_vector};

const ZOOM_DEADZONE: f64 = 0.02;
const ZOOM_SLOP_RATIO: f64 = 0.08;
const ZOOM_SLOP_RATIO_3F: f64 = 0.20;
const MIN_SPREAD_MM: f64 = 3.0;
const PINCH_MIN_DELTA_MM: f64 = 3.0;
const PINCH_CONFIRM_FRAMES: u32 = 2;
const SWIPE_BLOCK_PINCH: f64 = 0.4;

#[derive(Clone, Default)]
pub struct Plan {
    swipe: Option<GestureConfigEntry>,
    swipe_dirs: [Option<ThresholdAction>; 4],
    doubletap_swipe: Option<ContinuousAction>,
    hold_swipe: Option<ContinuousAction>,
    doubletap_hold_swipe: Option<ContinuousAction>,
    pinch: Option<ContinuousAction>,
    pinch_in: Option<ThresholdAction>,
    pinch_out: Option<ThresholdAction>,
    tap: Option<ThresholdAction>,
    doubletap: Option<ThresholdAction>,
}

impl Plan {
    fn translation_continuous(&self) -> bool {
        matches!(self.swipe, Some(GestureConfigEntry::Continuous(_)))
    }

    fn translation_threshold(&self) -> bool {
        matches!(self.swipe, Some(GestureConfigEntry::Threshold(_)))
            || self.swipe_dirs.iter().any(Option::is_some)
    }

    fn scale_continuous(&self) -> bool {
        self.pinch.is_some()
    }

    fn scale_threshold(&self) -> bool {
        self.pinch_in.is_some() || self.pinch_out.is_some()
    }

    fn has_preemptor(&self) -> bool {
        self.doubletap_swipe.is_some()
            || self.hold_swipe.is_some()
            || self.doubletap_hold_swipe.is_some()
    }

    fn swipe_grab(&self) -> Option<ContinuousAction> {
        match &self.swipe {
            Some(GestureConfigEntry::Continuous(
                action @ (ContinuousAction::MoveWindow
                | ContinuousAction::MoveSnappedWindows
                | ContinuousAction::ResizeWindow
                | ContinuousAction::ResizeWindowSnapped),
            )) => Some(action.clone()),
            _ => None,
        }
    }

    fn simultaneous(&self) -> bool {
        self.translation_continuous()
            || self.adaptive_pan_continuous()
            || (self.scale_continuous() && !self.translation_threshold())
            || self.has_preemptor()
    }

    fn adaptive_pan_continuous(&self) -> bool {
        matches!(
            self.swipe,
            Some(GestureConfigEntry::Continuous(
                ContinuousAction::AdaptivePan(_)
            ))
        )
    }

    fn is_empty(&self) -> bool {
        self.swipe.is_none()
            && self.swipe_dirs.iter().all(Option::is_none)
            && self.doubletap_swipe.is_none()
            && self.hold_swipe.is_none()
            && self.doubletap_hold_swipe.is_none()
            && self.pinch.is_none()
            && self.pinch_in.is_none()
            && self.pinch_out.is_none()
            && self.tap.is_none()
            && self.doubletap.is_none()
    }

    fn ends_fullscreen(&self) -> bool {
        self.translation_continuous()
            || self.has_preemptor()
            || self.pinch.is_some()
            || matches!(&self.swipe, Some(GestureConfigEntry::Threshold(a)) if a.ends_fullscreen())
            || self
                .swipe_dirs
                .iter()
                .flatten()
                .any(|a| a.ends_fullscreen())
            || [&self.pinch_in, &self.pinch_out, &self.tap, &self.doubletap]
                .into_iter()
                .flatten()
                .any(|a| a.ends_fullscreen())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TouchInput {
    pub time_ms: u32,
    pub slot: TouchSlot,
    pub kind: TouchKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TouchKind {
    Down {
        location: Point<f64, Logical>,
        app_owns_hit: bool,
    },
    Motion {
        location: Point<f64, Logical>,
    },
    Up,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    Forward,
    Consume,
    Hold,
    Flush,
    Discard,
    CancelAppSequence,
    PreExitFullscreen,
    Pan(Point<f64, Logical>),
    Zoom {
        scale: f64,
        anchor: Point<f64, Logical>,
    },
    FireThreshold(Action),
    StartWindowGrab { action: ContinuousAction },
    Momentum,
    AdaptiveQuickLift(Option<Action>),
    Tap {
        focus_at: Point<f64, Logical>,
        set_last_tap: Option<u32>,
        outcome: TapOutcome,
    },
    UnsetGrab,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TapOutcome {
    Fire(Action),
    DeferCenter { delay_ms: u32 },
    None,
}

pub struct TouchRecognizer {
    points: HashMap<TouchSlot, Point<f64, Logical>>,
    app_owns: bool,
    context: BindingContext,
    plan: Plan,
    max_fingers: usize,
    system_cancelled: bool,
    claims_blocked: bool,
    higher_tier_bound: bool,
    first_down_time: u32,
    active: bool,
    ever_active: bool,
    armed_for_move: bool,
    tap_start_time: u32,
    start_centroid: Point<f64, Logical>,
    last_centroid: Point<f64, Logical>,
    last_spread: f64,
    start_spread: f64,
    nav_cumulative: Point<f64, Logical>,
    nav_fired_swipe: bool,
    nav_fired_pinch: bool,
    pinch_streak: u32,
    zoom_engaged: bool,
    px_per_mm: f64,
    adaptive_action: Option<AdaptivePanAction>,
    adaptive_start_time: Option<u32>,
    adaptive_cumulative: Point<f64, Logical>,
}

impl TouchRecognizer {
    pub fn new(px_per_mm: f64) -> Self {
        Self {
            points: HashMap::new(),
            app_owns: false,
            context: BindingContext::OnCanvas,
            plan: Plan::default(),
            max_fingers: 0,
            system_cancelled: false,
            claims_blocked: false,
            higher_tier_bound: false,
            first_down_time: 0,
            active: false,
            ever_active: false,
            armed_for_move: false,
            tap_start_time: 0,
            start_centroid: Point::from((0.0, 0.0)),
            last_centroid: Point::from((0.0, 0.0)),
            last_spread: 0.0,
            start_spread: 0.0,
            nav_cumulative: Point::from((0.0, 0.0)),
            nav_fired_swipe: false,
            nav_fired_pinch: false,
            pinch_streak: 0,
            zoom_engaged: false,
            px_per_mm,
            adaptive_action: None,
            adaptive_start_time: None,
            adaptive_cumulative: Point::from((0.0, 0.0)),
        }
    }

    pub fn finger_count(&self) -> usize {
        self.points.len()
    }

    pub fn screen_pos(&self, slot: TouchSlot) -> Option<Point<f64, Logical>> {
        self.points.get(&slot).copied()
    }

    fn sorted_positions(&self) -> Vec<Point<f64, Logical>> {
        let mut entries: Vec<(i32, Point<f64, Logical>)> = self
            .points
            .iter()
            .map(|(slot, pos)| (i32::from(*slot), *pos))
            .collect();
        entries.sort_by_key(|(id, _)| *id);
        entries.into_iter().map(|(_, pos)| pos).collect()
    }

    pub fn centroid(&self) -> Point<f64, Logical> {
        let n = self.points.len();
        if n == 0 {
            return Point::from((0.0, 0.0));
        }
        let sum = self
            .sorted_positions()
            .into_iter()
            .fold(Point::from((0.0, 0.0)), |acc, p| acc + p);
        Point::from((sum.x / n as f64, sum.y / n as f64))
    }

    fn spread(&self, centroid: Point<f64, Logical>) -> f64 {
        let n = self.points.len();
        if n < 2 {
            return 0.0;
        }
        let sum: f64 = self
            .sorted_positions()
            .into_iter()
            .map(|p| {
                let dx = p.x - centroid.x;
                let dy = p.y - centroid.y;
                (dx * dx + dy * dy).sqrt()
            })
            .sum();
        sum / n as f64
    }

    fn zoom_slop_ratio(&self) -> f64 {
        if self.max_fingers >= 3 {
            ZOOM_SLOP_RATIO_3F
        } else {
            ZOOM_SLOP_RATIO
        }
    }

    fn all_fingers_down(&self) -> bool {
        self.points.len() >= self.max_fingers
    }

    fn rebaseline(&mut self) {
        let c = self.centroid();
        self.last_centroid = c;
        self.last_spread = self.spread(c);
    }

    fn resolve_plan(&self, cfg: &Config) -> Plan {
        self.resolve_plan_at(cfg, (self.max_fingers as u32).min(5))
    }

    fn any_higher_tier_bound(&self, cfg: &Config) -> bool {
        let cur = (self.max_fingers as u32).min(5);
        ((cur + 1)..=5).any(|n| !self.resolve_plan_at(cfg, n).is_empty())
    }

    fn resolve_plan_at(&self, cfg: &Config, n: u32) -> Plan {
        let cx = self.context;
        let continuous = |t: GestureTrigger| match cfg.touch_lookup(&t, cx) {
            Some(GestureConfigEntry::Continuous(a)) => Some(a.clone()),
            _ => None,
        };
        let threshold = |t: GestureTrigger| match cfg.touch_lookup(&t, cx) {
            Some(GestureConfigEntry::Threshold(a)) => Some(a.clone()),
            _ => None,
        };
        Plan {
            swipe: cfg
                .touch_lookup(&GestureTrigger::Swipe { fingers: n }, cx)
                .cloned(),
            swipe_dirs: [
                threshold(GestureTrigger::SwipeUp { fingers: n }),
                threshold(GestureTrigger::SwipeDown { fingers: n }),
                threshold(GestureTrigger::SwipeLeft { fingers: n }),
                threshold(GestureTrigger::SwipeRight { fingers: n }),
            ],
            doubletap_swipe: continuous(GestureTrigger::DoubletapSwipe { fingers: n }),
            hold_swipe: continuous(GestureTrigger::HoldSwipe { fingers: n }),
            doubletap_hold_swipe: continuous(GestureTrigger::DoubletapHoldSwipe { fingers: n }),
            pinch: continuous(GestureTrigger::Pinch { fingers: n }),
            pinch_in: threshold(GestureTrigger::PinchIn { fingers: n }),
            pinch_out: threshold(GestureTrigger::PinchOut { fingers: n }),
            tap: threshold(GestureTrigger::Tap { fingers: n }),
            doubletap: threshold(GestureTrigger::Doubletap { fingers: n }),
        }
    }

    fn resolve_threshold(&self, action: ThresholdAction) -> Action {
        let pan_dir = || {
            direction_from_vector(Point::from((
                -self.nav_cumulative.x,
                -self.nav_cumulative.y,
            )))
        };
        match action {
            ThresholdAction::CenterNearest => Action::CenterNearest(pan_dir()),
            ThresholdAction::FocusNearest => Action::FocusNearest(pan_dir()),
            ThresholdAction::Fixed(a) => a,
        }
    }

    fn swipe_threshold_for(&self, dir: asciiwm::config::Direction) -> Option<ThresholdAction> {
        use asciiwm::config::Direction;
        let cardinal = match dir {
            Direction::Up => Some(0),
            Direction::Down => Some(1),
            Direction::Left => Some(2),
            Direction::Right => Some(3),
            _ => None,
        };
        if let Some(i) = cardinal
            && let Some(a) = &self.plan.swipe_dirs[i]
        {
            return Some(a.clone());
        }
        match &self.plan.swipe {
            Some(GestureConfigEntry::Threshold(a)) => Some(a.clone()),
            _ => None,
        }
    }

    pub fn process(
        &mut self,
        cfg: &Config,
        thresholds: &TouchThresholds,
        input: &TouchInput,
        last_three_finger_tap: Option<u32>,
        holdback_active: bool,
    ) -> Vec<Decision> {
        match input.kind {
            TouchKind::Down {
                location,
                app_owns_hit,
            } => self.down(
                cfg,
                thresholds,
                input.slot,
                location,
                app_owns_hit,
                input.time_ms,
                last_three_finger_tap,
            ),
            TouchKind::Motion { location } => self.motion(
                thresholds,
                input.slot,
                location,
                input.time_ms,
                holdback_active,
            ),
            TouchKind::Up => self.up(
                thresholds,
                input.slot,
                input.time_ms,
                holdback_active,
                last_three_finger_tap,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn down(
        &mut self,
        cfg: &Config,
        thresholds: &TouchThresholds,
        slot: TouchSlot,
        screen: Point<f64, Logical>,
        app_owns_hit: bool,
        time: u32,
        last_three_finger_tap: Option<u32>,
    ) -> Vec<Decision> {
        let mut out = Vec::new();
        let prev_max = self.max_fingers;
        self.points.insert(slot, screen);
        self.max_fingers = self.max_fingers.max(self.points.len());

        if self.points.len() == 1 {
            self.first_down_time = time;
            self.app_owns = app_owns_hit;
            self.context = if app_owns_hit {
                BindingContext::OnWindow
            } else {
                BindingContext::OnCanvas
            };
            self.armed_for_move = last_three_finger_tap
                .is_some_and(|t| time.saturating_sub(t) < thresholds.double_tap_ms);
        } else {
            tracing::debug!(
                "touch stagger: finger {} at +{}ms",
                self.points.len(),
                time.saturating_sub(self.first_down_time)
            );
        }

        if self.max_fingers != prev_max {
            self.plan = self.resolve_plan(cfg);
            self.higher_tier_bound = self.any_higher_tier_bound(cfg);

            self.adaptive_action = match &self.plan.swipe {
                Some(GestureConfigEntry::Continuous(ContinuousAction::AdaptivePan(action))) => {
                    Some(action.clone())
                }
                _ => None,
            };

            self.adaptive_start_time = self.adaptive_action.as_ref().map(|_| time);
            self.adaptive_cumulative = Point::from((0.0, 0.0));
        }

        if self.claims_blocked {
            out.push(Decision::Forward);
            return out;
        }

        if self.plan.is_empty() {
            if self.higher_tier_bound {
                out.push(Decision::Hold);
            } else {
                out.push(Decision::Forward);
            }
        } else {
            out.push(Decision::Discard);
            if self.app_owns && !self.system_cancelled {
                out.push(Decision::CancelAppSequence);
                self.system_cancelled = true;
            }
            out.push(Decision::Consume);

            let crossed_system = prev_max < 3 && self.max_fingers >= 3;
            let crossed_nav = prev_max < 4 && self.max_fingers >= 4;
            if (crossed_system || crossed_nav) && self.plan.ends_fullscreen() {
                out.push(Decision::PreExitFullscreen);
            }
            if self.points.len() == 1 || crossed_system || crossed_nav {
                self.active = false;
                self.zoom_engaged = false;
                self.tap_start_time = time;
                let c = self.centroid();
                self.start_centroid = c;
                self.start_spread = self.spread(c);
                self.nav_cumulative = Point::from((0.0, 0.0));
                self.nav_fired_swipe = false;
                self.nav_fired_pinch = false;
                self.pinch_streak = 0;
            }
            self.rebaseline();
        }
        out
    }

    fn up(
        &mut self,
        thresholds: &TouchThresholds,
        slot: TouchSlot,
        time: u32,
        holdback_active: bool,
        last_three_finger_tap: Option<u32>,
    ) -> Vec<Decision> {
        let mut out = Vec::new();
        let was_present = self.points.contains_key(&slot);

        if was_present && self.plan.is_empty() {
            self.claims_blocked = true;
        }

        if was_present && holdback_active {
            out.push(Decision::Hold);
            out.push(Decision::Flush);
            self.points.remove(&slot);
            if self.points.is_empty() {
                out.push(Decision::UnsetGrab);
            } else {
                self.rebaseline();
            }
            return out;
        }

        out.push(Decision::Forward);
        self.points.remove(&slot);

        if self.points.is_empty() {
            if let (Some(start_time), Some(action)) =
                (self.adaptive_start_time, &self.adaptive_action)
            {
                let duration = time.saturating_sub(start_time);
                if duration < action.threshold_ms {
                    if self.ever_active {
                        let step = if self.zoom_engaged {
                            None
                        } else {
                            adaptive_step(action, self.adaptive_cumulative)
                        };
                        out.push(Decision::AdaptiveQuickLift(step));
                    }
                } else {
                    if self.ever_active && !self.zoom_engaged {
                        out.push(Decision::Momentum);
                    }
                }
            } else {
                let panned = matches!(
                    self.plan.swipe,
                    Some(GestureConfigEntry::Continuous(
                        ContinuousAction::PanViewport
                    ))
                );
                if was_present && panned && self.ever_active && !self.zoom_engaged {
                    out.push(Decision::Momentum);
                }
            }

            self.adaptive_action = None;
            self.adaptive_start_time = None;
            self.adaptive_cumulative = Point::from((0.0, 0.0));

            if was_present && !self.claims_blocked {
                self.detect_tap(thresholds, time, last_three_finger_tap, &mut out);
            }
            out.push(Decision::UnsetGrab);
        } else {
            self.rebaseline();
        }
        out
    }

    fn motion(
        &mut self,
        thresholds: &TouchThresholds,
        slot: TouchSlot,
        screen: Point<f64, Logical>,
        time: u32,
        holdback_active: bool,
    ) -> Vec<Decision> {
        match self.points.get_mut(&slot) {
            Some(pos) => *pos = screen,
            None => return vec![Decision::Consume],
        }

        if holdback_active {
            return vec![Decision::Hold];
        }

        if self.claims_blocked || self.plan.is_empty() {
            return vec![Decision::Forward];
        }
        let mut out = vec![Decision::Consume];

        let centroid = self.centroid();

        if !self.plan.simultaneous() {
            if self.plan.translation_threshold() || self.plan.scale_threshold() {
                self.ever_active = true;
                self.apply_navigate(thresholds, centroid, &mut out);
            }
            return out;
        }

        if !self.active {
            let dx = centroid.x - self.start_centroid.x;
            let dy = centroid.y - self.start_centroid.y;
            let centroid_disp = (dx * dx + dy * dy).sqrt();
            let has_two = self.plan.scale_continuous() && self.points.len() >= 2;
            let cur_spread = if has_two { self.spread(centroid) } else { 0.0 };
            let span_ratio = if has_two && self.last_spread > MIN_SPREAD_MM * self.px_per_mm {
                (cur_spread / self.last_spread - 1.0).abs()
            } else {
                0.0
            };
            let slop = self.zoom_slop_ratio();
            let spread_pinch = has_two
                && span_ratio >= slop
                && (cur_spread - self.last_spread).abs() >= PINCH_MIN_DELTA_MM * self.px_per_mm;
            let dead_zone = thresholds.dead_zone_mm * self.px_per_mm;
            if centroid_disp < dead_zone && !spread_pinch {
                return out;
            }
            self.ever_active = true;
            self.active = true;
            self.zoom_engaged = spread_pinch && self.all_fingers_down();
            self.last_centroid = centroid;
            self.last_spread = self.spread(centroid);

            if !self.zoom_engaged {
                let held = time.saturating_sub(self.tap_start_time) >= thresholds.hold_ms;
                let action =
                    if self.armed_for_move && held && self.plan.doubletap_hold_swipe.is_some() {
                        self.plan.doubletap_hold_swipe.clone()
                    } else if self.armed_for_move && self.plan.doubletap_swipe.is_some() {
                        self.plan.doubletap_swipe.clone()
                    } else if held && self.plan.hold_swipe.is_some() {
                        self.plan.hold_swipe.clone()
                    } else {
                        self.plan.swipe_grab()
                    };
                if let Some(action) = action {
                    out.push(Decision::StartWindowGrab { action });
                }
            }
            return out;
        }

        if matches!(
            self.plan.swipe,
            Some(GestureConfigEntry::Continuous(
                ContinuousAction::PanViewport
            ))
        ) {
            self.apply_pan(centroid, &mut out);
        }

        if self.adaptive_action.is_some() {
            if self.adaptive_start_time.is_none() {
                self.adaptive_start_time = Some(time);
            }
            self.apply_adaptive_pan(centroid, &mut out);
        }
        if self.plan.scale_continuous() && self.points.len() >= 2 {
            let cur_spread = self.spread(centroid);
            let qualified = self.all_fingers_down()
                && self.last_spread > MIN_SPREAD_MM * self.px_per_mm
                && (cur_spread / self.last_spread - 1.0).abs() >= self.zoom_slop_ratio()
                && (cur_spread - self.last_spread).abs() >= PINCH_MIN_DELTA_MM * self.px_per_mm;
            self.pinch_streak = if qualified { self.pinch_streak + 1 } else { 0 };
            if !self.zoom_engaged && self.pinch_streak >= PINCH_CONFIRM_FRAMES {
                self.zoom_engaged = true;
                self.last_spread = cur_spread;
            }
            if self.zoom_engaged {
                self.apply_zoom(centroid, &mut out);
            }
        }
        out
    }

    fn apply_pan(&mut self, centroid: Point<f64, Logical>, out: &mut Vec<Decision>) {
        let centroid_delta = centroid - self.last_centroid;
        out.push(Decision::Pan(centroid_delta));
        self.last_centroid = centroid;
    }

    fn apply_adaptive_pan(&mut self, centroid: Point<f64, Logical>, out: &mut Vec<Decision>) {
        let centroid_delta = centroid - self.last_centroid;
        out.push(Decision::Pan(centroid_delta));
        self.last_centroid = centroid;

        self.adaptive_cumulative -= centroid_delta;
    }

    fn apply_zoom(&mut self, centroid: Point<f64, Logical>, out: &mut Vec<Decision>) {
        if self.points.len() < 2 || self.last_spread <= 1.0 {
            return;
        }
        let spread = self.spread(centroid);
        let scale = spread / self.last_spread;
        if (scale - 1.0).abs() > ZOOM_DEADZONE {
            out.push(Decision::Zoom {
                scale,
                anchor: centroid,
            });
            self.last_spread = spread;
        }
    }

    fn apply_navigate(
        &mut self,
        thresholds: &TouchThresholds,
        centroid: Point<f64, Logical>,
        out: &mut Vec<Decision>,
    ) {
        let centroid_delta = centroid - self.last_centroid;
        self.nav_cumulative += centroid_delta;
        self.last_centroid = centroid;

        if self.nav_fired_swipe || self.nav_fired_pinch {
            return;
        }

        let th = thresholds;
        let swipe_dist = (self.nav_cumulative.x.powi(2) + self.nav_cumulative.y.powi(2)).sqrt();
        let swipe_threshold = th.swipe_distance_mm * self.px_per_mm;
        let swipe_progress = swipe_dist / swipe_threshold;

        let cur_spread = self.spread(centroid);
        let scale = if self.start_spread > 1.0 {
            cur_spread / self.start_spread
        } else {
            1.0
        };
        let pinch_progress = if scale < 1.0 {
            let margin = 1.0 - th.pinch_in_scale;
            if margin > 0.0 {
                (1.0 - scale) / margin
            } else {
                0.0
            }
        } else {
            let margin = th.pinch_out_scale - 1.0;
            if margin > 0.0 {
                (scale - 1.0) / margin
            } else {
                0.0
            }
        };

        let qualified = self.all_fingers_down()
            && (cur_spread - self.start_spread).abs() >= PINCH_MIN_DELTA_MM * self.px_per_mm;
        self.pinch_streak = if qualified { self.pinch_streak + 1 } else { 0 };
        let effective_pinch = if self.pinch_streak >= PINCH_CONFIRM_FRAMES {
            pinch_progress
        } else {
            0.0
        };

        if effective_pinch >= 1.0 && effective_pinch >= swipe_progress {
            let action = if scale < 1.0 {
                self.plan.pinch_in.clone()
            } else {
                self.plan.pinch_out.clone()
            };
            if let Some(a) = action {
                self.nav_fired_pinch = true;
                out.push(Decision::FireThreshold(self.resolve_threshold(a)));
            }
        } else if swipe_progress >= 1.0 && effective_pinch < SWIPE_BLOCK_PINCH {
            let dir = direction_from_vector(self.nav_cumulative);
            if let Some(a) = self.swipe_threshold_for(dir) {
                self.nav_fired_swipe = true;
                out.push(Decision::FireThreshold(self.resolve_threshold(a)));
            }
        }
    }

    fn detect_tap(
        &mut self,
        thresholds: &TouchThresholds,
        time: u32,
        last_three_finger_tap: Option<u32>,
        out: &mut Vec<Decision>,
    ) {
        if self.ever_active || (self.plan.tap.is_none() && self.plan.doubletap.is_none()) {
            return;
        }
        if time.saturating_sub(self.tap_start_time) > thresholds.tap_max_ms {
            return;
        }
        let double = last_three_finger_tap
            .is_some_and(|t| time.saturating_sub(t) < thresholds.double_tap_ms);
        let focus_at = self.start_centroid;
        if double {
            let outcome = match self.plan.doubletap.clone() {
                Some(action) => TapOutcome::Fire(self.resolve_threshold(action)),
                None => TapOutcome::None,
            };
            out.push(Decision::Tap {
                focus_at,
                set_last_tap: None,
                outcome,
            });
        } else {
            let outcome = match self.plan.tap.clone() {
                Some(ThresholdAction::Fixed(Action::CenterWindow)) => TapOutcome::DeferCenter {
                    delay_ms: thresholds.double_tap_ms,
                },
                Some(action) => TapOutcome::Fire(self.resolve_threshold(action)),
                None => TapOutcome::None,
            };
            out.push(Decision::Tap {
                focus_at,
                set_last_tap: Some(time),
                outcome,
            });
        }
    }

    #[cfg(test)]
    pub fn deadline_elapsed(&self) -> Vec<Decision> {
        vec![Decision::Flush]
    }
}

#[cfg(test)]
mod tests;
