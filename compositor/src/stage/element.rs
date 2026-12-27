use smithay::desktop::Window;
use smithay::utils::{IsAlive, Logical, Size};
use smithay::wayland::seat::WaylandFocus;

use crate::window_ext::WindowExt;

pub trait StageElement: WindowExt + Clone + PartialEq {
    fn size(&self) -> Size<i32, Logical>;
    fn is_alive(&self) -> bool;
    fn is_child_of(&self, parent: &Self) -> bool;
}

impl StageElement for Window {
    fn size(&self) -> Size<i32, Logical> {
        self.geometry().size
    }

    fn is_alive(&self) -> bool {
        IsAlive::alive(self)
    }

    fn is_child_of(&self, parent: &Self) -> bool {
        parent
            .wl_surface()
            .is_some_and(|s| self.parent_surface().as_ref() == Some(&*s))
    }
}
