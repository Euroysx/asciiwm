mod element;
#[cfg(test)]
mod mock;
#[cfg(test)]
mod tests;

pub use element::StageElement;

use crate::canvas::CanvasLoc;
use crate::layout::snap::SnapRect;
use smithay::utils::{Logical, Point, Size};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ElementId(pub u64);

pub struct FullscreenEntry<W> {
    pub window: W,
    pub saved_location: CanvasLoc,
    pub saved_size: Size<i32, Logical>,
    pub centre_offset: Point<i32, Logical>,
    pub awaiting_size: Option<Size<i32, Logical>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PinnedSite {
    pub output: String,
    pub screen_pos: Point<i32, Logical>,
}

#[derive(Clone, Copy, Debug)]
pub struct FitPush {
    pub fitted: SnapRect,
    pub home: SnapRect,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitSaved {
    pub size: Size<i32, Logical>,
    pub shift: Point<f64, Logical>,
}

impl From<Size<i32, Logical>> for FitSaved {
    fn from(size: Size<i32, Logical>) -> Self {
        Self {
            size,
            shift: Point::default(),
        }
    }
}

pub struct FillSaved {
    pub pre_fill_position: CanvasLoc,
    pub filled_size: Size<i32, Logical>,
    pub viewport_bounds: SnapRect,
    pub viewport_output: String,
    pub filled_at: CanvasLoc,
}

#[derive(Default)]
struct Placement {
    own_size: Option<Size<i32, Logical>>,
    drawn_size: Option<Size<i32, Logical>>,
    layer: Layer,
}

#[derive(Default)]
enum Layer {
    #[default]
    None,
    Fit {
        shift: Point<f64, Logical>,
        push: Option<FitPush>,
    },
    Fill(FillSaved),
}

impl Placement {
    fn fit_saved(&self) -> Option<FitSaved> {
        match self.layer {
            Layer::Fit { shift, .. } => self.own_size.map(|size| FitSaved { size, shift }),
            _ => None,
        }
    }
}

struct Entry<W> {
    window: W,
    id: ElementId,
    position: CanvasLoc,
    placement: Placement,
    pinned: Option<PinnedSite>,
}

pub struct StageEntry<'a, W> {
    pub window: &'a W,
    pub position: CanvasLoc,
    pub pinned: bool,
}

pub struct Stage<W: StageElement> {
    entries: Vec<Entry<W>>,
    focus_history: Vec<W>,
    cycle_state: Option<usize>,
    fullscreen: BTreeMap<String, FullscreenEntry<W>>,
    next_id: u64,
}

impl<W: StageElement> Default for Stage<W> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            focus_history: Vec::new(),
            cycle_state: None,
            fullscreen: BTreeMap::new(),
            next_id: 0,
        }
    }
}

impl<W: StageElement> Stage<W> {
    pub fn new() -> Self {
        Self::default()
    }

    fn entry<Q>(&self, window: &Q) -> Option<&Entry<W>>
    where
        W: PartialEq<Q>,
    {
        self.entries.iter().find(|e| &e.window == window)
    }

    fn entry_mut<Q>(&mut self, window: &Q) -> Option<&mut Entry<W>>
    where
        W: PartialEq<Q>,
    {
        self.entries.iter_mut().find(|e| &e.window == window)
    }

    pub fn map(&mut self, window: impl Into<W>, position: impl Into<CanvasLoc>) {
        let window = window.into();
        let position = position.into();
        if let Some(idx) = self.entries.iter().position(|e| e.window == window) {
            let mut entry = self.entries.remove(idx);
            entry.position = position;
            let slot = if entry.window.is_widget() {
                self.entries[idx..]
                    .iter()
                    .position(|e| !e.window.is_widget())
                    .map_or(self.entries.len(), |above| idx + above)
            } else {
                self.entries.len()
            };
            self.entries.insert(slot, entry);
        } else {
            let id = ElementId(self.next_id);
            self.next_id += 1;
            self.entries.push(Entry {
                window,
                id,
                position,
                placement: Placement::default(),
                pinned: None,
            });
        }
    }

    pub fn replace<Q>(&mut self, old: &Q, new: W)
    where
        W: PartialEq<Q>,
    {
        debug_assert!(
            !self.contains(&new),
            "replacement element already on the stage"
        );
        if let Some(e) = self.entries.iter_mut().find(|e| &e.window == old) {
            e.window = new;
        }
    }

    pub fn convert<Q>(&mut self, window: &Q, stand_in: W, position: impl Into<CanvasLoc>)
    where
        W: PartialEq<Q>,
    {
        self.drop_from_focus_history(window);
        if let Some(e) = self.entry_mut(window) {
            e.position = position.into();
            e.placement = Placement::default();
            e.pinned = None;
        }
        self.replace(window, stand_in);
    }

    pub fn raise<Q>(&mut self, window: &Q)
    where
        W: PartialEq<Q>,
    {
        if let Some(idx) = self.entries.iter().position(|e| &e.window == window) {
            let entry = self.entries.remove(idx);
            self.entries.push(entry);
        }
    }

    pub fn remove<Q>(&mut self, window: &Q)
    where
        W: PartialEq<Q>,
    {
        self.entries.retain(|e| &e.window != window);
        self.focus_history.retain(|w| w != window);
        self.clamp_cycle();
        self.fullscreen.retain(|_, fs| &fs.window != window);
    }

    pub fn retain_alive(&mut self) {
        self.entries.retain(|e| e.window.is_alive());
    }

    pub fn windows(&self) -> impl DoubleEndedIterator<Item = &W> + ExactSizeIterator {
        self.entries.iter().map(|e| &e.window)
    }

    pub fn entries(
        &self,
    ) -> impl DoubleEndedIterator<Item = StageEntry<'_, W>> + ExactSizeIterator {
        self.entries.iter().map(|e| StageEntry {
            window: &e.window,
            position: e.position,
            pinned: e.pinned.is_some(),
        })
    }

    pub fn contains<Q>(&self, window: &Q) -> bool
    where
        W: PartialEq<Q>,
    {
        self.entry(window).is_some()
    }

    pub fn position_of<Q>(&self, window: &Q) -> Option<CanvasLoc>
    where
        W: PartialEq<Q>,
    {
        self.entry(window).map(|e| e.position)
    }

    pub fn id_of<Q>(&self, window: &Q) -> Option<ElementId>
    where
        W: PartialEq<Q>,
    {
        self.entry(window).map(|e| e.id)
    }

    pub fn window_by_id(&self, id: ElementId) -> Option<&W> {
        self.entries.iter().find(|e| e.id == id).map(|e| &e.window)
    }

    pub fn raise_with_children(&mut self, window: &W) -> Vec<W> {
        let stack: Vec<W> = self.entries.iter().map(|e| e.window.clone()).collect();
        let order = subtree_raise_order(&stack, window, |child, parent| child.is_child_of(parent));
        for w in &order {
            self.raise(w);
        }
        order
    }

    pub fn enforce_stacking(&mut self) {
        let raised: Vec<W> = self
            .entries
            .iter()
            .filter(|e| !e.window.is_widget())
            .map(|e| e.window.clone())
            .collect();
        for w in &raised {
            self.raise(w);
        }
        let fullscreen: Vec<W> = self
            .fullscreen
            .values()
            .map(|fs| fs.window.clone())
            .collect();
        for w in &fullscreen {
            self.raise(w);
        }
    }

    pub fn push_focus(&mut self, window: &W) {
        self.focus_history.retain(|w| w != window);
        self.focus_history.insert(0, window.clone());
    }

    pub fn focus_history(&self) -> &[W] {
        &self.focus_history
    }

    pub fn restore_focus_history_at(&mut self, window: &W, index: usize) {
        if self.focus_history.iter().any(|w| w == window) {
            return;
        }
        let idx = index.min(self.focus_history.len());
        self.focus_history.insert(idx, window.clone());
    }

    pub fn drop_from_focus_history<Q>(&mut self, window: &Q)
    where
        W: PartialEq<Q>,
    {
        self.focus_history.retain(|w| w != window);
        self.clamp_cycle();
    }

    pub fn remove_from_history_matching(&mut self, pred: impl Fn(&W) -> bool) {
        self.focus_history.retain(|w| !pred(w));
        self.clamp_cycle();
    }

    pub fn cycle_state(&self) -> Option<usize> {
        self.cycle_state
    }

    pub fn cancel_cycle(&mut self) {
        self.cycle_state = None;
    }

    pub fn cycle_step<Q>(&mut self, backward: bool, focused: Option<&Q>) -> Option<W>
    where
        W: PartialEq<Q>,
    {
        if self.focus_history.is_empty() {
            return None;
        }
        let len = self.focus_history.len();
        let step = |i: usize| {
            if backward {
                (i + len - 1) % len
            } else {
                (i + 1) % len
            }
        };
        let mut idx = match self.cycle_state {
            Some(cur) => step(cur),
            None if focused
                .is_some_and(|f| !self.focus_history.first().is_some_and(|h| h == f)) =>
            {
                0
            }
            None => 1 % len,
        };
        let mut steps = 0;
        while steps < len
            && self
                .focus_history
                .get(idx)
                .is_some_and(|w| self.is_fullscreen(w))
        {
            idx = step(idx);
            steps += 1;
        }
        let window = self
            .focus_history
            .get(idx)
            .filter(|w| !self.is_fullscreen(*w))
            .cloned()?;
        self.cycle_state = Some(idx);
        Some(window)
    }

    pub fn end_cycle(&mut self) {
        let idx = self.cycle_state.take();
        if let Some(idx) = idx
            && let Some(window) = self.focus_history.get(idx).cloned()
        {
            self.focus_history.retain(|w| w != &window);
            self.focus_history.insert(0, window);
        }
    }

    fn clamp_cycle(&mut self) {
        if self.cycle_state.is_some() {
            if self.focus_history.is_empty() {
                self.cycle_state = None;
            } else if let Some(idx) = self.cycle_state.as_mut() {
                *idx = (*idx).min(self.focus_history.len() - 1);
            }
        }
    }

    pub fn set_fullscreen(
        &mut self,
        output: &str,
        window: impl Into<W>,
        saved_location: CanvasLoc,
        saved_size: Size<i32, Logical>,
    ) {
        self.fullscreen.insert(
            output.to_owned(),
            FullscreenEntry {
                window: window.into(),
                saved_location,
                saved_size,
                centre_offset: Point::default(),
                awaiting_size: None,
            },
        );
    }

    pub fn set_fullscreen_centre_offset(&mut self, output: &str, offset: Point<i32, Logical>) {
        if let Some(entry) = self.fullscreen.get_mut(output) {
            entry.centre_offset = offset;
        }
    }

    pub fn set_fullscreen_awaiting_size(&mut self, output: &str, size: Option<Size<i32, Logical>>) {
        if let Some(entry) = self.fullscreen.get_mut(output) {
            entry.awaiting_size = size;
        }
    }

    pub fn take_fullscreen(&mut self, output: &str) -> Option<FullscreenEntry<W>> {
        self.fullscreen.remove(output)
    }

    pub fn fullscreen_on(&self, output: &str) -> Option<&FullscreenEntry<W>> {
        self.fullscreen.get(output)
    }

    pub fn fullscreen_entries(&self) -> impl Iterator<Item = (&String, &FullscreenEntry<W>)> {
        self.fullscreen.iter()
    }

    pub fn has_fullscreen(&self) -> bool {
        !self.fullscreen.is_empty()
    }

    pub fn is_fullscreen<Q>(&self, window: &Q) -> bool
    where
        W: PartialEq<Q>,
    {
        self.fullscreen.values().any(|fs| &fs.window == window)
    }

    pub fn fullscreen_output_of<Q>(&self, window: &Q) -> Option<&str>
    where
        W: PartialEq<Q>,
    {
        self.fullscreen
            .iter()
            .find(|(_, fs)| &fs.window == window)
            .map(|(name, _)| name.as_str())
    }

    fn layer<Q>(&self, window: &Q) -> Option<&Layer>
    where
        W: PartialEq<Q>,
    {
        self.entry(window).map(|e| &e.placement.layer)
    }

    pub fn set_fit<Q>(&mut self, window: &Q, saved: impl Into<FitSaved>)
    where
        W: PartialEq<Q>,
    {
        if let Some(e) = self.entry_mut(window) {
            let FitSaved { size, shift } = saved.into();
            e.placement.own_size = Some(size);
            e.placement.layer = Layer::Fit { shift, push: None };
        }
    }

    pub fn set_fit_push<Q>(&mut self, window: &Q, push: FitPush)
    where
        W: PartialEq<Q>,
    {
        if let Some(Layer::Fit { push: slot, .. }) =
            self.entry_mut(window).map(|e| &mut e.placement.layer)
        {
            *slot = Some(push);
        }
    }

    pub fn fit_push<Q>(&self, window: &Q) -> Option<FitPush>
    where
        W: PartialEq<Q>,
    {
        match self.layer(window) {
            Some(Layer::Fit { push, .. }) => *push,
            _ => None,
        }
    }

    pub fn is_fit<Q>(&self, window: &Q) -> bool
    where
        W: PartialEq<Q>,
    {
        matches!(self.layer(window), Some(Layer::Fit { .. }))
    }

    pub fn fit_saved<Q>(&self, window: &Q) -> Option<FitSaved>
    where
        W: PartialEq<Q>,
    {
        self.entry(window)?.placement.fit_saved()
    }

    pub fn retarget<Q>(&mut self, window: &Q, fit_shift: Point<f64, Logical>)
    where
        W: PartialEq<Q>,
    {
        let Some(e) = self.entry_mut(window) else {
            return;
        };
        e.placement.drawn_size = None;
        if let Layer::Fit { shift, .. } = &mut e.placement.layer {
            *shift = fit_shift;
        }
    }

    pub fn take_fit_saved<Q>(&mut self, window: &Q) -> Option<FitSaved>
    where
        W: PartialEq<Q>,
    {
        let placement = &mut self.entry_mut(window)?.placement;
        let saved = placement.fit_saved()?;
        placement.layer = Layer::None;
        Some(saved)
    }

    #[cfg(test)]
    pub fn take_fit_saved_size<Q>(&mut self, window: &Q) -> Option<Size<i32, Logical>>
    where
        W: PartialEq<Q>,
    {
        self.take_fit_saved(window).map(|saved| saved.size)
    }

    pub fn clear_fit<Q>(&mut self, window: &Q)
    where
        W: PartialEq<Q>,
    {
        self.take_fit_saved(window);
    }

    pub fn set_fill<Q>(&mut self, window: &Q, own_size: Size<i32, Logical>, saved: FillSaved)
    where
        W: PartialEq<Q>,
    {
        if let Some(e) = self.entry_mut(window) {
            e.placement.own_size = Some(own_size);
            e.placement.layer = Layer::Fill(saved);
        }
    }

    pub fn is_fill<Q>(&self, window: &Q) -> bool
    where
        W: PartialEq<Q>,
    {
        matches!(self.layer(window), Some(Layer::Fill(_)))
    }

    pub fn fill_saved<Q>(&self, window: &Q) -> Option<&FillSaved>
    where
        W: PartialEq<Q>,
    {
        match self.layer(window) {
            Some(Layer::Fill(saved)) => Some(saved),
            _ => None,
        }
    }

    pub fn take_fill_saved<Q>(&mut self, window: &Q) -> Option<FillSaved>
    where
        W: PartialEq<Q>,
    {
        let layer = &mut self.entry_mut(window)?.placement.layer;
        match std::mem::take(layer) {
            Layer::Fill(saved) => Some(saved),
            other => {
                *layer = other;
                None
            }
        }
    }

    pub fn clear_fill<Q>(&mut self, window: &Q)
    where
        W: PartialEq<Q>,
    {
        if let Some(saved) = self.take_fill_saved(window) {
            self.set_restore_size(window, saved.filled_size);
        }
    }

    pub fn translate_fit_and_fill<Q>(&mut self, window: &Q, by: Point<f64, Logical>)
    where
        W: PartialEq<Q>,
    {
        let Some(e) = self.entry_mut(window) else {
            return;
        };
        let shift = |r: &SnapRect| SnapRect {
            x_low: r.x_low + by.x,
            x_high: r.x_high + by.x,
            y_low: r.y_low + by.y,
            y_high: r.y_high + by.y,
        };
        match &mut e.placement.layer {
            Layer::Fit {
                push: Some(push), ..
            } => {
                push.fitted = shift(&push.fitted);
                push.home = shift(&push.home);
            }
            Layer::Fill(fill) => {
                fill.pre_fill_position = fill.pre_fill_position.moved_by(by);
                fill.filled_at = fill.filled_at.moved_by(by);
                fill.viewport_bounds = shift(&fill.viewport_bounds);
            }
            _ => {}
        }
    }

    pub fn restore_size<Q>(&self, window: &Q) -> Option<Size<i32, Logical>>
    where
        W: PartialEq<Q>,
    {
        let e = self.entry(window)?;
        match &e.placement.layer {
            Layer::Fill(saved) => Some(saved.filled_size),
            _ => e.placement.own_size,
        }
    }

    pub fn own_size<Q>(&self, window: &Q) -> Option<Size<i32, Logical>>
    where
        W: PartialEq<Q>,
    {
        self.entry(window).and_then(|e| e.placement.own_size)
    }

    pub fn set_restore_size<Q>(&mut self, window: &Q, size: Size<i32, Logical>)
    where
        W: PartialEq<Q>,
    {
        if let Some(e) = self.entry_mut(window) {
            e.placement.own_size = Some(size);
        }
    }

    pub fn drawn_size<Q>(&self, window: &Q) -> Option<Size<i32, Logical>>
    where
        W: PartialEq<Q>,
    {
        self.entry(window).and_then(|e| e.placement.drawn_size)
    }

    pub fn set_drawn_size<Q>(&mut self, window: &Q, size: Option<Size<i32, Logical>>)
    where
        W: PartialEq<Q>,
    {
        if let Some(e) = self.entry_mut(window) {
            e.placement.drawn_size = size;
        }
    }

    pub fn set_position<Q>(&mut self, window: &Q, position: impl Into<CanvasLoc>)
    where
        W: PartialEq<Q>,
    {
        if let Some(e) = self.entry_mut(window) {
            e.position = position.into();
        }
    }

    pub fn set_restore_size_if_missing<Q>(&mut self, window: &Q, size: Size<i32, Logical>)
    where
        W: PartialEq<Q>,
    {
        if let Some(e) = self.entry_mut(window)
            && e.placement.own_size.is_none()
        {
            e.placement.own_size = Some(size);
        }
    }

    pub fn set_pin<Q>(&mut self, window: &Q, site: PinnedSite)
    where
        W: PartialEq<Q>,
    {
        if let Some(e) = self.entry_mut(window) {
            e.pinned = Some(site);
        }
    }

    pub fn take_pin<Q>(&mut self, window: &Q) -> Option<PinnedSite>
    where
        W: PartialEq<Q>,
    {
        self.entry_mut(window).and_then(|e| e.pinned.take())
    }

    pub fn pin_of<Q>(&self, window: &Q) -> Option<&PinnedSite>
    where
        W: PartialEq<Q>,
    {
        self.entry(window).and_then(|e| e.pinned.as_ref())
    }

    pub fn is_pinned<Q>(&self, window: &Q) -> bool
    where
        W: PartialEq<Q>,
    {
        self.entry(window).is_some_and(|e| e.pinned.is_some())
    }

    pub fn has_pinned(&self) -> bool {
        self.entries.iter().any(|e| e.pinned.is_some())
    }

    pub fn pinned_windows(&self) -> impl Iterator<Item = (&W, &PinnedSite)> {
        self.entries
            .iter()
            .filter_map(|e| e.pinned.as_ref().map(|site| (&e.window, site)))
    }

    pub fn verify_invariants(&self) {
        let whole = |loc: CanvasLoc| {
            [loc.x(), loc.y()]
                .iter()
                .all(|v| v.is_finite() && v.fract() == 0.0)
        };
        for (i, e) in self.entries.iter().enumerate() {
            assert!(
                !self.entries[i + 1..].iter().any(|o| o.window == e.window),
                "duplicate window in z-order"
            );
            assert!(
                !self.entries[i + 1..].iter().any(|o| o.id == e.id),
                "duplicate element id"
            );
            assert!(
                whole(e.position),
                "window position {:?} is not whole and finite",
                e.position
            );
        }

        for (i, w) in self.focus_history.iter().enumerate() {
            assert!(
                !self.focus_history[i + 1..].contains(w),
                "duplicate window in focus history"
            );
            assert!(
                !w.is_alive() || self.contains(w),
                "live focus-history window missing from window list"
            );
        }

        if let Some(idx) = self.cycle_state {
            assert!(
                idx < self.focus_history.len(),
                "cycle index {idx} out of bounds (history len {})",
                self.focus_history.len()
            );
        }

        let mut seen_fullscreen: Vec<&W> = Vec::new();
        for (output, fs) in &self.fullscreen {
            assert!(
                !fs.window.is_alive() || self.contains(&fs.window),
                "live fullscreen window on {output} missing from window list"
            );
            assert!(
                fs.saved_size.w > 0 && fs.saved_size.h > 0,
                "fullscreen window on {output} has empty saved geometry"
            );
            assert!(
                whole(fs.saved_location),
                "fullscreen window on {output} has a saved location that is not whole and finite"
            );
            assert!(
                !seen_fullscreen.contains(&&fs.window),
                "window fullscreen on more than one output"
            );
            seen_fullscreen.push(&fs.window);
        }

        for e in &self.entries {
            let own_size_set = e.placement.own_size.is_some_and(|s| s.w > 0 && s.h > 0);
            if matches!(e.placement.layer, Layer::Fit { .. }) {
                assert!(own_size_set, "fit window has empty saved size");
            }
            if let Layer::Fill(saved) = &e.placement.layer {
                assert!(own_size_set, "fill window has empty saved size");
                assert!(
                    saved.viewport_bounds.x_high > saved.viewport_bounds.x_low
                        && saved.viewport_bounds.y_high > saved.viewport_bounds.y_low,
                    "fill window has an empty saved viewport rect"
                );
                assert!(
                    whole(saved.pre_fill_position) && whole(saved.filled_at),
                    "fill window has a saved position that is not whole and finite"
                );
            }
            if e.pinned.is_some() {
                assert!(
                    !self.focus_history.contains(&e.window),
                    "pinned window in focus history"
                );
                assert!(
                    !seen_fullscreen.contains(&&e.window),
                    "window both pinned and fullscreen"
                );
            }
        }
    }
}

pub fn subtree_raise_order<T>(stack: &[T], target: &T, is_child: impl Fn(&T, &T) -> bool) -> Vec<T>
where
    T: Clone + PartialEq,
{
    let mut order = vec![target.clone()];
    let mut i = 0;
    while i < order.len() {
        let parent = order[i].clone();
        for w in stack {
            if !order.contains(w) && is_child(w, &parent) {
                order.push(w.clone());
            }
        }
        i += 1;
    }
    order
}
