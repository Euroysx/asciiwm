use smithay::input::pointer::PointerHandle;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::compositor::RegionAttributes;
use smithay::wayland::pointer_constraints::{PointerConstraint, with_pointer_constraint};

use crate::state::AsciiWm;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConstraintKind {
    Locked,
    Confined,
}

#[derive(Debug, Clone)]
pub(crate) struct ConstraintSnapshot {
    pub kind: ConstraintKind,
    pub active: bool,
    pub region: Option<RegionAttributes>,
}

pub(crate) fn constraint_snapshot(
    surface: &WlSurface,
    pointer: &PointerHandle<AsciiWm>,
) -> Option<ConstraintSnapshot> {
    #[allow(clippy::disallowed_methods)]
    let snapshot = with_pointer_constraint(surface, pointer, |constraint| {
        let constraint = constraint?;
        Some(ConstraintSnapshot {
            kind: match &*constraint {
                PointerConstraint::Locked(_) => ConstraintKind::Locked,
                PointerConstraint::Confined(_) => ConstraintKind::Confined,
            },
            active: constraint.is_active(),
            region: constraint.region().cloned(),
        })
    });
    snapshot
}

pub(crate) fn find_constraint(
    surface: &WlSurface,
    pointer: &PointerHandle<AsciiWm>,
) -> Option<(WlSurface, ConstraintSnapshot)> {
    let mut current = surface.clone();
    loop {
        if let Some(snapshot) = constraint_snapshot(&current, pointer) {
            return Some((current, snapshot));
        }
        let parent = smithay::wayland::compositor::get_parent(&current)?;
        current = parent;
    }
}

pub(crate) fn activate_constraint(surface: &WlSurface, pointer: &PointerHandle<AsciiWm>) {
    #[allow(clippy::disallowed_methods)]
    with_pointer_constraint(surface, pointer, |constraint| {
        if let Some(constraint) = constraint {
            constraint.activate();
        }
    });
}

pub(crate) fn deactivate_constraint(surface: &WlSurface, pointer: &PointerHandle<AsciiWm>) {
    #[allow(clippy::disallowed_methods)]
    with_pointer_constraint(surface, pointer, |constraint| {
        if let Some(constraint) = constraint
            && constraint.is_active()
        {
            constraint.deactivate();
        }
    });
}
