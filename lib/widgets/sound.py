#!/usr/bin/python3
"""The speaker's own settings, or with --mic the microphone's: level, device, and the apps that use it."""
import array
import json
import math
from pathlib import Path
import shutil
import subprocess as sp
import sys
import threading
import time

sys.path[:0] = [str(Path(__file__).resolve().parent), str(Path(__file__).resolve().parent.parent)]
from desktop_data import cmd

MIC = '--mic' in sys.argv
KIND, STREAM = ('source', 'source-output') if MIC else ('sink', 'sink-input')
SOUNDS = Path('/usr/share/sounds/freedesktop/stereo')
LISTEN = 20


def percent(volume):
    return round(max((v['value'] for v in volume.values()), default=0) * 100 / 65536)


def name_of(device):
    """What the user calls it: the port of a sound card inside the PC, otherwise the device's own name."""
    about = device.get('properties') or {}
    port = next((p for p in device.get('ports') or [] if p.get('name') == device.get('active_port')), None)
    if port and about.get('device.api') == 'alsa' and about.get('device.bus') == 'pci':
        return port.get('description') or device.get('description') or device['name']
    return device.get('description') or device['name']


def usable(device, chosen):
    """Not a monitor of an output, nor a socket with nothing in it, nor the inside of an effects app."""
    if device['name'] == chosen:
        return True
    ports = {p.get('name'): p for p in device.get('ports') or []}
    port = ports.get(device.get('active_port'), {})
    return (not device['name'].endswith('.monitor') and not device['name'].startswith('easyeffects_') and
            port.get('availability') != 'not available')


def read(kind=KIND, stream=STREAM, ask=None):
    """{level, muted, balance, device, devices, apps} or None without a sound server."""
    def pactl(what):
        return json.loads(cmd('pactl', '-f', 'json', 'list', what) or '[]')
    ask = ask or pactl
    try:
        chosen = (cmd('pactl', f'get-default-{kind}') or '').strip() if ask is pactl else ask('default')
        devices, now = ask(kind + 's'), None
        now = next((d for d in devices if d['name'] == chosen), None)
        if not now:
            return None
        inner = {d['index'] for d in devices if d['name'].endswith('.monitor')}
        apps = []
        for s in ask(stream + 's'):
            about = s.get('properties') or {}
            if kind == 'source' and (s.get('source') in inner or about.get('media.name') == 'Peak detect' or
                                     'true' in (about.get('stream.monitor'), about.get('stream.capture.sink'))):
                continue
            title = about.get('application.name') or about.get('application.process.binary') or about.get('node.name') or 'Audio'
            if title == 'speech-dispatcher-dummy' or str(about.get('node.name', '')).startswith('ee_') or not s.get('volume'):
                continue
            apps.append((s['index'], title, percent(s['volume']), bool(s['mute'])))
        return {'level': percent(now['volume']), 'muted': bool(now['mute']), 'balance': float(now.get('balance') or 0),
                'stereo': len(now['volume']) == 2, 'device': chosen,
                'devices': [(d['name'], name_of(d)) for d in devices if usable(d, chosen)], 'apps': apps}
    except (ValueError, KeyError, TypeError, AttributeError):
        return None


def channels(level, balance):
    """The volume of left and right for a balance from -1 to 1. The louder side keeps the level."""
    return [f'{round(level * min(1, 1 + side * balance))}%' for side in (-1, 1)]


def peak(data):
    """How loud 16 bit sound is, from 0 at -60 dB to 1."""
    samples = array.array('h', data[:len(data) // 2 * 2])
    top = max((abs(v) for v in samples), default=0)
    return min(1, max(0, 1 + 20 * math.log10(top / 32768) / 60)) if top else 0


def main():
    from kit import ASCII, Card, GLib, Gtk, Poll, clipped, dl, empty, label, row
    import lang
    import tint

    name = 'mic' if MIC else 'volume'
    card = Card(name, 'AWM   /   AUDIO', 'Microphone' if MIC else 'Sound', dl.WIDGET_SIZES[name], close_escape=True)
    if ASCII:
        style = Gtk.CssProvider()
        tint.css(style, 'scale slider, scale trough, scale highlight { background: transparent; border-color: transparent; box-shadow: none; outline: none; }')
        Gtk.StyleContext.add_provider_for_display(card.win.get_display(), style, Gtk.STYLE_PROVIDER_PRIORITY_USER + 21)
    wanted, quiet, state = {}, {}, {'data': None, 'proc': None, 'loud': 0, 'devices': None, 'apps': None, 'syncing': False}
    wake = threading.Event()

    def set_now(key, value):
        """Sliders send many values: only the newest of each is carried out, off the main loop."""
        if state['syncing']:
            return
        wanted[key], quiet[key] = value, time.monotonic() + .9
        wake.set()

    def worker():
        while True:
            wake.wait()
            wake.clear()
            while wanted:
                key, value = wanted.popitem()
                data = state['data']
                if key == 'level' and not MIC and data and data['stereo'] and abs(data['balance']) > .01:
                    cmd('pactl', f'set-{KIND}-volume', f'@DEFAULT_{KIND.upper()}@', *channels(value, data['balance']))
                elif key == 'level':
                    cmd('pactl', f'set-{KIND}-volume', f'@DEFAULT_{KIND.upper()}@', f'{value}%')
                elif key == 'balance' and data:
                    data['balance'] = value
                    cmd('pactl', f'set-{KIND}-volume', f'@DEFAULT_{KIND.upper()}@', *channels(data['level'], value))
                elif isinstance(key, int):
                    cmd('pactl', f'set-{STREAM}-volume', str(key), f'{value}%')
                time.sleep(.04)

    def slider(key, top=100, low=0, step=5):
        scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, low, top, step)
        scale.set_draw_value(False)
        scale.set_hexpand(True)
        scale.connect('value-changed', lambda s: set_now(key, s.get_value() / 100 if key == 'balance' else round(s.get_value())))
        return scale

    def press(text, call, *classes):
        b = Gtk.Button(label=text, css_classes=list(classes))
        b.connect('clicked', lambda *_: call())
        return b

    def act(*args):
        poll.tick(lambda: cmd('pactl', *args) is not None)

    def section(text):
        card.body.append(label(text, 'tiny'))

    head = row()
    figure = label('—', 'mid')
    figure.set_hexpand(True)
    mute = press('Mute', lambda: act(f'set-{KIND}-mute', f'@DEFAULT_{KIND.upper()}@', 'toggle'))
    head.append(figure)
    head.append(mute)
    card.body.append(head)
    level = slider('level')
    card.body.append(level)

    balance = None
    if MIC:
        line = row()
        meter = Gtk.ProgressBar(hexpand=True, valign=Gtk.Align.CENTER)
        test = press('Test', lambda: listen())
        line.append(meter)
        line.append(test)
        card.body.append(line)
    else:
        line = row()
        line.append(label('Left', 'small'))
        balance = slider('balance', 100, -100, 10)
        line.append(balance)
        line.append(label('Right', 'small'))
        line.append(press('Center', lambda: balance.set_value(0)))
        if shutil.which('pw-play') and (SOUNDS / 'audio-channel-front-left.oga').is_file():
            line.append(press('Test', lambda: threading.Thread(target=play, daemon=True).start()))
        card.body.append(line)
        balance_line = line

    section('INPUT' if MIC else 'OUTPUT')
    devices = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5)
    card.body.append(devices)
    section('APPS THAT LISTEN' if MIC else 'APPS')
    apps = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5)
    card.body.append(Gtk.ScrolledWindow(child=apps, vexpand=True, hscrollbar_policy=Gtk.PolicyType.NEVER))
    status = clipped('', 'small')
    card.body.append(status)
    lines = {}

    def play():
        for side in ('left', 'right'):
            sp.run(['pw-play', str(SOUNDS / f'audio-channel-front-{side}.oga')], stdin=sp.DEVNULL, stdout=sp.DEVNULL,
                   stderr=sp.DEVNULL, timeout=8, check=False)

    def listen():
        if state['proc']:
            state['proc'].kill()
            return
        args = ['parec', '--raw', '--client-name=AsciiWm', '--device=@DEFAULT_SOURCE@', '--format=s16le', '--channels=1',
                '--rate=8000', '--latency-msec=40']
        if shutil.which('setpriv'):
            args = ['setpriv', '--pdeathsig', 'KILL', *args]
        try:
            state['proc'] = proc = sp.Popen(args, stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.DEVNULL)
        except OSError:
            status.set_text('Change failed · check device permissions')
            return
        test.set_label('Stop')
        status.set_text('Say something. Nothing is recorded or kept.')

        def hear():
            end = time.monotonic() + LISTEN
            while time.monotonic() < end and (data := proc.stdout.read(640)):
                state['loud'] = max(peak(data), state['loud'] - .04)
                GLib.idle_add(lambda v=state['loud']: meter.set_fraction(v) and False)
            proc.kill()
            proc.wait()
            GLib.idle_add(silent)
        threading.Thread(target=hear, daemon=True).start()

    def silent():
        state.update(proc=None, loud=0)
        meter.set_fraction(0)
        test.set_label('Test')
        status.set_text('')
        return False

    def show(scale, key, value):
        if time.monotonic() > quiet.get(key, 0):
            scale.set_value(value)

    def draw(data, ok):
        state['data'], state['syncing'] = data, True
        for part in (level, mute):
            part.set_sensitive(bool(data))
        if data:
            figure.set_text(f'{data["level"]}%' + (' · muted' if data['muted'] else ''))
            mute.set_label('Unmute' if data['muted'] else 'Mute')
            show(level, 'level', data['level'])
            if balance:
                balance_line.set_visible(data['stereo'])
                show(balance, 'balance', data['balance'] * 100)
            if state['devices'] != (data['devices'], data['device']):
                state['devices'] = data['devices'], data['device']
                empty(devices)
                for device, title in data['devices']:
                    b = Gtk.Button(child=clipped(lang.own(('(o) ' if device == data['device'] else '( ) ') + title)),
                                   css_classes=['primary'] if device == data['device'] else [])
                    b.connect('clicked', lambda _b, d=device: act(f'set-default-{KIND}', d))
                    devices.append(b)
            shown = [(i, title) for i, title, _, _ in data['apps']]
            if state['apps'] != shown:
                state['apps'] = shown
                empty(apps)
                lines.clear()
                for i, title in shown:
                    line, scale = row(6), slider(i)
                    text = clipped(lang.own(title), 'small')
                    text.set_hexpand(False)
                    text.set_size_request(104, -1)
                    button = press('Mute', lambda n=i: act(f'set-{STREAM}-mute', str(n), 'toggle'))
                    for part in (text, scale, button):
                        line.append(part)
                    apps.append(line)
                    lines[i] = scale, button
                if not shown:
                    apps.append(label('No app is using the microphone' if MIC else 'Start playback in an app to see it here', 'small', wrap=True))
            for i, _, loud, silent_ in data['apps']:
                show(lines[i][0], i, loud)
                lines[i][1].set_label('Unmute' if silent_ else 'Mute')
        state['syncing'] = False
        if ok is False:
            status.set_text('Change failed · check device permissions')
        elif not data:
            status.set_text('Requires pactl and a running Pulse server')
        elif not state['proc']:
            status.set_text('')

    threading.Thread(target=worker, daemon=True).start()
    poll = Poll(1, read, draw)
    card.present(GLib.MainLoop())
    if state['proc']:
        state['proc'].kill()


if __name__ == '__main__':
    main()
