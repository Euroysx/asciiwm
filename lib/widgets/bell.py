"""The line to the notification service, for the bar and the inbox."""
import json

from gi.repository import Gio, GLib

from notices import OURS, PATH


class Line:
    """`output` names the screen whose bar can tell short messages in its middle."""
    def __init__(self, changed, came=None, output=''):
        self.changed, self.came, self.output, self.bus = changed, came, output if came else '', None
        Gio.bus_get(Gio.BusType.SESSION, None, self.ready)

    def ready(self, _source, result):
        try:
            self.bus = Gio.bus_get_finish(result)
        except GLib.Error:
            return
        self.bus.signal_subscribe(OURS, OURS, None, PATH, None, Gio.DBusSignalFlags.NONE, self.heard)
        self.watch = Gio.bus_watch_name_on_connection(self.bus, OURS, Gio.BusNameWatcherFlags.NONE,
                                                      lambda *_: self.ask('Follow', self.output), lambda *_: self.changed(None, False))

    def heard(self, _bus, _sender, _path, _iface, name, args):
        if name == 'Changed':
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
        kinds = '(' + ''.join('b' if isinstance(a, bool) else 's' if isinstance(a, str) else 'u' for a in args) + ')'
        self.bus.call(OURS, PATH, OURS, method, GLib.Variant(kinds, args) if args else None, None,
                      Gio.DBusCallFlags.NO_AUTO_START, 1500, None, answer)

    def list(self, done):
        self.ask('List', done=lambda got: done(json.loads(got[0]) if got else None))
