use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::desktop::Window;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Logical, Rectangle, Size};
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::shell::xdg::ToplevelSurface;

use asciiwm::desktop_entry::AppIdentity;
use asciiwm::session::Origin;
use asciiwm::stage::StageElement;
use asciiwm::window_ext::WindowExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SuspendedId(pub u64);

#[derive(Debug, Default)]
pub struct SuspendedChrome {
    pub body: Option<crate::render::FillCacheEntry>,
    pub label: Option<MemoryRenderBuffer>,
    pub label_key: Option<(i32, i32, i32, bool, bool)>,
    pub label_rect: Option<Rectangle<i32, Logical>>,
    pub relaunch_line: Option<MemoryRenderBuffer>,
    pub relaunch_line_key: Option<String>,
    pub relaunch_line_rect: Option<Rectangle<i32, Logical>>,
}

pub struct SuspendedWindow {
    pub id: SuspendedId,
    pub size: Cell<Size<i32, Logical>>,
    pub identity: AppIdentity,
    pub origin: Origin,
    pub csd: bool,
    pub relaunch_command: RefCell<Option<RelaunchCommand>>,
    pub chrome: RefCell<SuspendedChrome>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelaunchCommand {
    argv: Vec<String>,
    label: Option<String>,
}

#[derive(Default)]
struct WindowRelaunchCommand(RefCell<Option<RelaunchCommand>>);

impl RelaunchCommand {
    pub fn new(argv: Vec<String>, label: Option<String>) -> Option<Self> {
        let runnable = argv.first().is_some_and(|program| !program.is_empty());
        runnable.then(|| Self {
            argv,
            label: label
                .map(|label| label.trim().to_owned())
                .filter(|label| !label.is_empty()),
        })
    }

    pub fn argv(&self) -> &[String] {
        &self.argv
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn get(window: &Window) -> Option<Self> {
        window
            .user_data()
            .get::<WindowRelaunchCommand>()?
            .0
            .borrow()
            .clone()
    }

    pub fn set(window: &Window, command: Option<Self>) {
        *window
            .user_data()
            .get_or_insert(WindowRelaunchCommand::default)
            .0
            .borrow_mut() = command;
    }
}

impl std::fmt::Debug for SuspendedWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuspendedWindow")
            .field("id", &self.id)
            .field("size", &self.size.get())
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

impl SuspendedWindow {
    pub fn new(
        id: SuspendedId,
        size: Size<i32, Logical>,
        identity: AppIdentity,
        origin: Origin,
        csd: bool,
    ) -> Self {
        Self {
            id,
            size: Cell::new(size),
            identity,
            origin,
            csd,
            relaunch_command: RefCell::new(None),
            chrome: RefCell::new(SuspendedChrome::default()),
        }
    }
}

#[derive(Debug, Clone)]
pub enum StageWindow {
    Client(Window),
    Suspended(Rc<SuspendedWindow>),
}

impl PartialEq for StageWindow {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Client(a), Self::Client(b)) => a == b,
            (Self::Suspended(a), Self::Suspended(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for StageWindow {}

impl Hash for StageWindow {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Client(w) => {
                0u8.hash(state);
                w.hash(state);
            }
            Self::Suspended(s) => {
                1u8.hash(state);
                (Rc::as_ptr(s) as usize).hash(state);
            }
        }
    }
}

impl PartialEq<Window> for StageWindow {
    fn eq(&self, other: &Window) -> bool {
        matches!(self, Self::Client(w) if w == other)
    }
}

impl From<Window> for StageWindow {
    fn from(window: Window) -> Self {
        Self::Client(window)
    }
}

impl StageWindow {
    pub fn client(&self) -> Option<&Window> {
        match self {
            Self::Client(w) => Some(w),
            Self::Suspended(_) => None,
        }
    }

    pub fn suspended(&self) -> Option<&Rc<SuspendedWindow>> {
        match self {
            Self::Suspended(s) => Some(s),
            Self::Client(_) => None,
        }
    }

    pub fn geometry(&self) -> Rectangle<i32, Logical> {
        match self {
            Self::Client(w) => w.geometry(),
            Self::Suspended(s) => Rectangle::from_size(s.size.get()),
        }
    }

    pub fn toplevel(&self) -> Option<&ToplevelSurface> {
        match self {
            Self::Client(w) => w.toplevel(),
            Self::Suspended(_) => None,
        }
    }

    pub fn set_activated(&self, active: bool) -> bool {
        match self {
            Self::Client(w) => w.set_activated(active),
            Self::Suspended(_) => false,
        }
    }
}

impl WaylandFocus for StageWindow {
    fn wl_surface(&self) -> Option<std::borrow::Cow<'_, WlSurface>> {
        match self {
            Self::Client(w) => w.wl_surface(),
            Self::Suspended(_) => None,
        }
    }
}

impl IsAlive for StageWindow {
    fn alive(&self) -> bool {
        match self {
            Self::Client(w) => w.alive(),
            Self::Suspended(_) => true,
        }
    }
}

impl WindowExt for StageWindow {
    fn send_close(&self) {
        if let Self::Client(w) = self {
            w.send_close();
        }
    }

    fn app_id_or_class(&self) -> Option<String> {
        match self {
            Self::Client(w) => w.app_id_or_class(),
            Self::Suspended(s) => Some(s.identity.app_id.clone()),
        }
    }

    fn window_title(&self) -> Option<String> {
        match self {
            Self::Client(w) => w.window_title(),
            Self::Suspended(_) => None,
        }
    }

    fn wants_ssd(&self) -> bool {
        match self {
            Self::Client(w) => w.wants_ssd(),
            Self::Suspended(_) => false,
        }
    }

    fn enter_fullscreen_configure(&self, size: Size<i32, Logical>) {
        if let Self::Client(w) = self {
            w.enter_fullscreen_configure(size);
        }
    }

    fn exit_fullscreen_configure(&self, saved_size: Size<i32, Logical>) {
        if let Self::Client(w) = self {
            w.exit_fullscreen_configure(saved_size);
        }
    }

    fn enter_fit_configure(&self, size: Size<i32, Logical>) {
        if let Self::Client(w) = self {
            w.enter_fit_configure(size);
        }
    }

    fn exit_fit_configure(&self, saved_size: Size<i32, Logical>) {
        if let Self::Client(w) = self {
            w.exit_fit_configure(saved_size);
        }
    }

    fn parent_surface(&self) -> Option<WlSurface> {
        match self {
            Self::Client(w) => w.parent_surface(),
            Self::Suspended(_) => None,
        }
    }

    fn is_modal(&self) -> bool {
        match self {
            Self::Client(w) => w.is_modal(),
            Self::Suspended(_) => false,
        }
    }

    fn is_widget(&self) -> bool {
        match self {
            Self::Client(w) => WindowExt::is_widget(w),
            Self::Suspended(_) => false,
        }
    }

    fn widget_is_immovable(&self) -> bool {
        match self {
            Self::Client(w) => WindowExt::widget_is_immovable(w),
            Self::Suspended(_) => false,
        }
    }

    fn is_suspended(&self) -> bool {
        matches!(self, Self::Suspended(_))
    }
}

impl StageElement for StageWindow {
    fn size(&self) -> Size<i32, Logical> {
        match self {
            Self::Client(w) => StageElement::size(w),
            Self::Suspended(s) => s.size.get(),
        }
    }

    fn is_alive(&self) -> bool {
        IsAlive::alive(self)
    }

    fn is_child_of(&self, parent: &Self) -> bool {
        match (self, parent) {
            (Self::Client(w), Self::Client(p)) => StageElement::is_child_of(w, p),
            _ => false,
        }
    }
}
