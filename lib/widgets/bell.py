"""The line to the notification service, for the bar and the inbox."""
import json

from gi.repository import Gio, GLib

from notices import NAME, OURS, PATH


class Line:
    def __init__(self, changed, came=None):
        self.changed, self.came, self.bus, self.there = changed, came, None, False
        Gio.bus_get(Gio.BusType.SESSION, None, self.ready)

    def ready(self, _source, result):
        try:
            self.bus = Gio.bus_get_finish(result)
        except GLib.Error:
            return
        self.bus.signal_subscribe(NAME, OURS, None, PATH, None, Gio.DBusSignalFlags.NONE, self.heard)
        self.watch = Gio.bus_watch_name_on_connection(self.bus, NAME, Gio.BusNameWatcherFlags.NONE, self.up, self.down)

    def up(self, *_):
        def ours(there):
            self.there = there is not None
            if self.there and self.came:
                self.ask('Follow')
            elif self.there:
                self.changed(0, False)
            else:
                self.changed(None, False)
        self.ask('List', done=ours)

    def down(self, *_):
        self.there = False
        self.changed(None, False)

    def heard(self, _bus, _sender, _path, _iface, name, args):
        if name == 'Changed':
            self.there = True
            self.changed(*args.unpack())
        elif name == 'Came' and self.came:
            self.came(*args.unpack())

    def ask(self, method, *args, done=None):
        if not self.bus:
            return

        def answer(bus, result):
            try:
                got = bus.call_finish(result).unpack()
            except GLib.Error:
                got = None
            if done:
                done(got)
        kinds = '(' + ''.join('b' if isinstance(a, bool) else 'u' for a in args) + ')'
        self.bus.call(NAME, PATH, OURS, method, GLib.Variant(kinds, args) if args else None, None,
                      Gio.DBusCallFlags.NO_AUTO_START, 1500, None, answer)

    def list(self, done):
        self.ask('List', done=lambda got: done(json.loads(got[0]) if got else None))
