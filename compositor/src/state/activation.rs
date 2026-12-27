use asciiwm::window_ext::WindowExt;

use super::{AsciiWm, StageWindow};

impl AsciiWm {
    pub(crate) fn set_activated_exclusive<Q>(&self, target: &Q)
    where
        StageWindow: PartialEq<Q>,
    {
        self.activate_exclusive(target, true);
    }

    pub(crate) fn activate_riding_batch<Q>(&self, target: &Q)
    where
        StageWindow: PartialEq<Q>,
    {
        self.activate_exclusive(target, false);
    }

    fn activate_exclusive<Q>(&self, target: &Q, flush_target: bool)
    where
        StageWindow: PartialEq<Q>,
    {
        if self.stage.windows().any(|w| w == target && w.is_widget()) {
            return;
        }
        for w in self.stage.windows() {
            if !w.set_activated(w == target) {
                continue;
            }
            if w == target && !flush_target {
                continue;
            }
            if let Some(toplevel) = w.toplevel()
                && toplevel.is_initial_configure_sent()
            {
                toplevel.send_pending_configure();
            }
        }
    }
}
