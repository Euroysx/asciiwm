"""Light mode for whatever is open: style sheets, painters and drawings follow the switch at once."""
import weakref

import awmlib as dl

sheets, skins, callers = {}, weakref.WeakSet(), []
monitor, shown = None, None


def css(provider, text):
    """Load a style sheet written in the dark colours, now and again after every switch."""
    sheets[provider] = text
    provider.load_from_string(dl.shade(text))
    watch()


def changed(call):
    """call() after every switch."""
    callers.append(call)
    watch()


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
    if now == shown:
        return
    shown = now
    from gi.repository import Gtk
    for provider, text in sheets.items():
        provider.load_from_string(dl.shade(text))
    for skin in list(skins):
        skin.recolour()
    for call in callers:
        call()
    for window in Gtk.Window.list_toplevels():
        redraw(window)
