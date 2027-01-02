"""Light mode for whatever is open: style sheets, painters and drawings follow the switch at once."""
import weakref

import awmlib as dl

sheets, skins, callers = {}, weakref.WeakSet(), []
monitor, shown, worn = None, None, []


def css(provider, text):
    """Load a style sheet written in the dark colours, now and again after every switch."""
    sheets[provider] = text
    load(provider, text)
    watch()


def load(provider, text):
    provider.load_from_string(dl.shade(text() if callable(text) else text))


def changed(call):
    """call() after every switch."""
    callers.append(call)
    watch()


def wear():
    """This program shows cards: they take the colours of Settings and follow them."""
    if worn:
        return
    from gi.repository import Gio
    dl.wear()
    for path in (dl.root() / 'config.toml', dl.root() / 'monitors.json', dl.shell_colors()):
        worn.append(Gio.File.new_for_path(str(path)).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None))
        worn[-1].connect('changed', look)
    watch()
    for provider, text in sheets.items():
        load(provider, text)


def watch():
    global monitor, shown
    if monitor:
        return
    from gi.repository import Gio
    shown = dl.light(True)
    monitor = Gio.File.new_for_path(str(dl.prefs_path())).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
    monitor.connect('changed', look)


def redraw(widget):
    from gi.repository import Gtk
    if isinstance(widget, Gtk.DrawingArea):
        widget.queue_draw()
    child = widget.get_first_child()
    while child:
        redraw(child)
        child = child.get_next_sibling()


def look(*_):
    global shown
    now = dl.light(True)
    if not (worn and dl.wear()) and now == shown:
        return
    shown = now
    from gi.repository import Gtk
    for provider, text in sheets.items():
        load(provider, text)
    for skin in list(skins):
        skin.recolour()
    for call in callers:
        call()
    for window in Gtk.Window.list_toplevels():
        redraw(window)
