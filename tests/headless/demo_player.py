"""MPRIS discovery fixture for check.py's private jump session."""
import json
import os
from pathlib import Path
import sys
import time

from gi.repository import Gio, GLib

rt = Path(os.environ['XDG_RUNTIME_DIR'])
assert os.environ['DBUS_SESSION_BUS_ADDRESS'] == f'unix:path={rt}/asciiwm-canvas-demo.bus'
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
info = Gio.DBusNodeInfo.new_for_xml("""<node><interface name="org.mpris.MediaPlayer2.Player">
    <property name="PlaybackStatus" type="s" access="read"/>
    <property name="Position" type="x" access="read"/>
    <property name="Metadata" type="a{sv}" access="read"/>
</interface></node>""")
v = GLib.Variant
props = {'PlaybackStatus': v('s', 'Paused'), 'Position': v('x', 30_000_000),
         'Metadata': v('a{sv}', {'xesam:title': v('s', 'Demo song'), 'xesam:artist': v('as', ['Artist']),
                                 'mpris:length': v('x', 120_000_000)})}
if len(sys.argv) > 1:
    song, begun = json.loads(sys.argv[1]), time.monotonic()
    props = {'PlaybackStatus': v('s', 'Playing'),
             'Metadata': v('a{sv}', {'xesam:title': v('s', song['title']), 'xesam:artist': v('as', [song['artist']]),
                                     'xesam:url': v('s', song['url']), 'mpris:length': v('x', 60_000_000)})}


def answer(*args):
    if len(sys.argv) > 1 and args[-1] == 'Position':
        return v('x', int((song['at'] + time.monotonic() - begun) * 1e6))
    return props[args[-1]]


bus.register_object('/org/mpris/MediaPlayer2', info.interfaces[0], None, answer, None)
Gio.bus_own_name_on_connection(bus, 'org.mpris.MediaPlayer2.demo', Gio.BusNameOwnerFlags.NONE,
                               lambda *_: (rt/'player-ready').touch(), None)
GLib.MainLoop().run()
