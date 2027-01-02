#!/usr/bin/python3
"""Replay pointer entry + native snips in a disposable desktop, never the host."""
from contextlib import contextmanager, nullcontext
import argparse
import io
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import struct
import subprocess as sp
import sys
import tempfile
import time
import tomllib

import cairo

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]


def until(test, description, seconds=15):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if test():
            return
        time.sleep(.06)
    raise RuntimeError('Timed out: ' + description)


@contextmanager
def child(args, env, log):
    with sp.Popen(args, env=env, stdout=log, stderr=log) as proc:
        try:
            yield proc
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except sp.TimeoutExpired:
                    proc.kill()


def sweep(tmp):
    """End whatever a test started and left behind: programs the canvas launched
    outlive it, and one forgotten game would keep the graphics card busy for hours."""
    mark = f'={tmp}/'.encode()
    for proc in Path('/proc').glob('[0-9]*'):
        try:
            if int(proc.name) != os.getpid() and mark in (proc/'environ').read_bytes():
                os.kill(int(proc.name), signal.SIGKILL)
        except (OSError, ValueError):
            continue


def verify_peer(sock, pid):
    creds = sock.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12)
    if struct.unpack('iii', creds)[:2] != (pid, os.getuid()):
        raise RuntimeError('Wrong display owner; refusing test')


@contextmanager
def demo_player(rt, env, log):
    # Discovery uses MPRIS, not playerctl -l. Keep the transport spy below
    # and publish a paused player on a private bus visible to the bar.
    sock = rt/'asciiwm-canvas-demo.bus'
    address = f'unix:path={sock}'
    with child(['dbus-daemon', '--session', '--nofork', '--address=' + address], env, log):
        until(sock.is_socket, 'demo bus')
        with child([sys.executable, HERE/'demo_player.py'], dict(env, DBUS_SESSION_BUS_ADDRESS=address), log):
            until((rt/'player-ready').exists, 'MPRIS player')
            yield


def exercise(tmp, binary, log, startup=False, hover=False, jump=False):
    rt, root, home = tmp/'run', tmp/'prefix', tmp/'home'
    for path in (rt, root, home):
        path.mkdir(mode=0o700)
    env = dict(PATH='/usr/bin:/bin', HOME=str(home), TMPDIR=str(tmp),
               XDG_RUNTIME_DIR=str(rt), AWM_ROOT=str(root), WLR_BACKENDS='headless',
               WLR_LIBINPUT_NO_DEVICES='1', WLR_RENDERER='pixman', WLR_HEADLESS_OUTPUTS='1',
               XDG_SESSION_ID='77', XDG_SESSION_TYPE='wayland', LIBGL_ALWAYS_SOFTWARE='1', LP_NUM_THREADS='2',
               GTK_A11Y='none', LANG='C.UTF-8')

    if jump:
        fake = tmp/'fake'
        fake.mkdir()
        (tmp/'volume').write_text('0.50')
        (tmp/'light').write_text('70')
        for name, text in (('power', 'performance'), ('radio', 'enabled'), ('net', 'Home'), ('known', 'Home\n'),
                           ('bt', 'yes')):
            (tmp/name).write_text(text)
        for name, body in {
            'wpctl': """case $1 in
get-volume) case $2 in *SOURCE*) echo "Volume: 0.80$(test -e %HUSH% && echo ' [MUTED]')";;
*) echo "Volume: $(cat %VOL%)$(test -e %MUTE% && echo ' [MUTED]')";; esac;;
set-mute) case $2 in *SOURCE*) echo "$*" >>%LOG%; if [ "$3" = 1 ]; then : >%HUSH%; else rm -f %HUSH%; fi; exit;; esac
if [ "$3" = 1 ]; then : >%MUTE%; else rm -f %MUTE%; fi; echo "$*" >>%LOG%;;
set-volume) echo "$*" >>%LOG%; case $5 in 0.*|1.00) echo "$5" >%VOL%;; esac;;
esac""",
            'powerprofilesctl': """case $1 in
list) for p in performance balanced power-saver; do [ $p = "$(cat %POWER%)" ] && m='*' || m=' '; echo "$m $p:"; done;;
set) echo $2 >%POWER%;;
esac""",
            'nmcli': """case "$*" in
*WIFI-HW*) echo "enabled:$(cat %RADIO%)";;
'radio wifi on') echo enabled >%RADIO%;;
'radio wifi off') echo disabled >%RADIO%;;
*SSID*) now=$(cat %NET%)
for n in 'Home:WPA2:82' 'Cafe\\: free::60' 'Office:WPA2 802.1X:55' 'Neighbour:WPA2:31'; do
name=${n%:*:*}; m=' '; [ "$name" = "$now" ] && m='*'; rest=${n#"$name":}; echo "$m:${rest#*:}:${rest%:*}:$name"; done;;
*TYPE,NAME*) while read -r n; do echo "802-11-wireless:$n"; done <%KNOWN%;;
*DEVICE,TYPE,STATE*) [ ! -s %NET% ] || echo wlan9:wifi:connected;;
'device disconnect wlan9') : >%NET%;;
*'device wifi connect '*) read -r secret; for name; do :; done; echo "join $*" >>%LOG%
if [ "$name" = Neighbour ] && [ "$secret" != 'right horse' ]; then echo 'Error: Secrets were required, but not provided.'; echo "$name" >>%KNOWN%; exit 4; fi
printf %s "$name" >%NET%; grep -qxF "$name" %KNOWN% || echo "$name" >>%KNOWN%;;
'connection delete id '*) grep -vxF "$4" %KNOWN% >%KNOWN%.n; mv %KNOWN%.n %KNOWN%; echo "forget $4" >>%LOG%;;
esac""",
            'bluetoothctl': """case "$*" in
show) echo "  Powered: $(cat %BT%)";;
'power on') echo yes >%BT%;;
'power off') echo no >%BT%; rm -f %BUDS%;;
'devices Paired') echo 'Device AA:BB:CC:DD:EE:01 Test Buds'; test ! -e %PAIRED% || echo 'Device AA:BB:CC:DD:EE:02 New Mouse';;
'devices Connected') test ! -e %BUDS% || echo 'Device AA:BB:CC:DD:EE:01 Test Buds';;
devices) echo 'Device AA:BB:CC:DD:EE:01 Test Buds'; echo 'Device AA:BB:CC:DD:EE:02 New Mouse'; echo 'Device AA:BB:CC:DD:EE:03 AA-BB-CC-DD-EE-03';;
'info AA:BB:CC:DD:EE:01') echo '  Battery Percentage: 0x46 (70)';;
'connect AA:BB:CC:DD:EE:01') : >%BUDS%;;
'disconnect AA:BB:CC:DD:EE:01') rm -f %BUDS%;;
*'pair AA:BB:CC:DD:EE:02') : >%PAIRED%;;
esac""",
            'rfkill': ':',
            'loginctl': 'echo "session $*" >>%LOG%',
            'systemctl': 'case "$1" in suspend|reboot|poweroff) echo "session $*" >>%LOG%;; *) exec /usr/bin/systemctl "$@";; esac',
            'curl': """case "$*" in
*geocoding*) echo '{"results": [{"name": "Testville", "admin1": "Nowhere", "latitude": 1, "longitude": 2}]}';;
*forecast*) echo '{"current": {"temperature_2m": 20, "apparent_temperature": 18, "weather_code": 61, "wind_speed_10m": 10, "relative_humidity_2m": 60, "is_day": 1}, "daily": {"time": ["2026-01-01", "2026-01-02"], "weather_code": [61, 0], "temperature_2m_max": [21, 25], "temperature_2m_min": [10, 12], "precipitation_probability_max": [80, 0]}}';;
esac""",
            'systemd-inhibit': 'while [ "${1#--}" != "$1" ]; do shift; done; exec sh -c \'"$@"; :\' --who=AsciiWm "$@"',
            'checkupdates': "echo 'linux-lts 6.18.1-1 -> 6.18.2-1'; echo 'nano 8.6-1 -> 8.7-1'",
            'yay': "echo stub",
            'brightnessctl': """case "$*" in
*' set '*) echo "light $*" >>%LOG%; echo "$4" | tr -d % >%LIGHT%;;
*) echo "fake,backlight,50,$(cat %LIGHT%)%,100";;
esac""",
            'playerctl': """case "$*" in
-l) echo demo;;
*metadata*) printf 'Playing\\t30000000\\t120000000\\tArtist\\tDemo song\\n';;
*) echo "$*" >>%LOG%;;
esac"""}.items():
            for key, path in (('VOL', 'volume'), ('LIGHT', 'light'), ('POWER', 'power'), ('MUTE', 'muted'), ('LOG', 'media.log'),
                              ('RADIO', 'radio'), ('NET', 'net'), ('KNOWN', 'known'), ('BT', 'bt'), ('BUDS', 'buds'),
                              ('PAIRED', 'paired'), ('HUSH', 'hush')):
                body = body.replace(f'%{key}%', str(tmp/path))
            (fake/name).write_text('#!/bin/sh\n' + body + '\n')
            (fake/name).chmod(0o755)
        env['PATH'] = f'{fake}:' + env['PATH']

    def run(*args, env_extra=None, **kw):
        return sp.check_output(args, env={**env, **(env_extra or {})}, cwd=tmp, timeout=kw.pop('timeout', 12), **kw)

    for mode, output in [('client-header', 'seat.h'), ('private-code', 'seat.c')]:
        run('wayland-scanner', mode, HERE/'seat.xml', output)
    run('cc', '-I.', HERE/'drag.c', 'seat.c', '-I/usr/include/wayland', '-lwayland-client', '-o', 'drag')
    shutil.copy2(binary, root/'asciiwm')
    if (binary.parent/'xwayland-satellite').is_file():
        shutil.copy2(binary.parent/'xwayland-satellite', root/'xwayland-satellite')
    (root/'.awm-setup-owner').write_text(str(root)+'\n')
    run(REPO/'install.sh', '--no-hypr', timeout=300)
    config = root/'config.toml'
    text = re.sub(r'(?ms)^autostart = \[.*?\]$', 'autostart = []', config.read_text())
    text = text.replace('[xwayland]\nenabled = true', '[xwayland]\nenabled = false')
    if 'autostart = []' not in text or '[xwayland]\nenabled = false' not in text:
        raise RuntimeError('Unsupported config template')
    if jump:
        text, plain = re.subn(r'type = "wallpaper"\npath = "[^"]*torii.jpg"', 'type = "default"', text)
        if not plain:
            raise RuntimeError('Unsupported background in the config template')
    if startup:
        text = config.read_text().replace('[xwayland]\nenabled = true', '[xwayland]\nenabled = false')
    if hover:
        enabled = text
        text = text.replace('focus_follows_mouse = true', 'focus_follows_mouse = false')
        if enabled == text:
            raise RuntimeError('Hover focus is missing from the installed defaults')
    config.write_text(text)
    swayconf = tmp/'sway.conf'
    swayconf.write_text('output HEADLESS-1 mode 1440x944\nseat seat0 fallback true\n'
                        'xwayland disable\ndefault_border none\nfocus_follows_mouse no\n'
                        'for_window [app_id="[.]AsciiWm$"] floating enable, '
                        'resize set width 1440 px height 900 px, move position 0 px 44 px\n')
    player = demo_player(rt, env, log) if jump else nullcontext()
    with player, child(['sway', '-c', swayconf], env, log) as sway:
        outer = rt/'wayland-1'
        until(outer.is_socket, 'headless Sway')
        env['WAYLAND_DISPLAY'] = outer.name

        def drag(action):
            with socket.socket(socket.AF_UNIX) as sock:
                sock.connect(str(outer))
                verify_peer(sock, sway.pid)
                run(tmp/'drag', str(sock.fileno()), action, pass_fds=(sock.fileno(),))

        with child([root/'start'], env, log) as awm:
            ipc = rt/'asciiwm/ipc-wayland-2.sock'
            until(ipc.is_socket, 'private AsciiWm')
            with socket.socket(socket.AF_UNIX) as sock:
                sock.connect(str(ipc))
                verify_peer(sock, awm.pid)
            env['ASCIIWM_SOCKET'] = str(ipc)

            def msg(*args):
                return run(root/'asciiwm', 'msg', *args)

            if jump:
                def state():
                    return json.loads(msg('--json', 'state'))['Ok']['State']

                def opened():
                    return 'awm-jump' in state()['layers']

                def toggle():
                    msg('action', 'exec', str(root/'awmw'), 'toggle', 'jump')

                time.sleep(.8)
                drag('enter')
                for i in range(3):
                    msg('action', 'exec', f'foot -a demo -T Demo-{i} -w 620x380 sleep 600')
                    until(lambda: len(state()['windows']) == i+1, 'duplicate test apps')
                ids = sorted(w['id'] for w in state()['windows'])
                for i, wid in enumerate(ids):
                    msg('move', '--id', str(wid), str(6000+i*2400), '800')
                msg('zoom', '0.25')
                until(lambda: abs(state()['zoom']-.25) < .001, 'zoom out')
                msg('camera', '0', '0')
                until(lambda: max(map(abs, state()['camera'])) < .01, 'camera at origin')
                toggle()
                until(opened, 'jump open')
                assert any(row.startswith(b'jump ') and b'OPEN' in row
                           for row in run(root/'awmw', 'list').splitlines())
                toggle()
                until(lambda: not opened(), 'jump close')
                assert abs(state()['zoom']-.25) < .001 and max(map(abs, state()['camera'])) < .01
                toggle()
                until(opened, 'jump reopen')
                time.sleep(.8)
                drag('jump-middle')
                until(lambda: not opened(), 'tile click')

                def landed():
                    st = state()
                    w = next(w for w in st['windows'] if w['id'] == ids[1])
                    return (w['is_focused'] and abs(st['zoom']-1) < .001 and
                            all(abs(a-b) < 1 for a, b in zip(st['camera'], w['position'])))

                until(landed, 'exact off-screen duplicate, zoom and centering')
                print('Jump: OPEN, toggle, no camera change on cancel, click offscreen duplicate OK')
                msg('action', 'exec', str(root/'awmw'), 'toggle', 'mission')
                until(lambda: 'awm-mission' in state()['layers'], 'mission open')
                time.sleep(1.0)
                assert 'awm-mission' in state()['layers']
                msg('action', 'exec', str(root/'awmw'), 'toggle', 'mission')
                until(lambda: 'awm-mission' not in state()['layers'], 'mission close')
                assert abs(state()['zoom']-1) < .001
                msg('action', 'exec', str(root/'awmw'), 'toggle', 'mission')
                until(lambda: 'awm-mission' in state()['layers'], 'mission again')
                time.sleep(.8)
                run('wtype', 'd', env_extra={'WAYLAND_DISPLAY': 'wayland-2'})
                until(lambda: next(w for w in state()['windows'] if w['id'] == ids[2])['is_focused'], 'a letter goes to its window')
                until(lambda: 'awm-mission' not in state()['layers'], 'mission gone')
                print('Mission Control: open, thumbnails, close, letter, view unchanged OK')
                before = {w['id'] for w in state()['windows']}
                msg('action', 'exec', str(root/'awm'), 'scratchpad', 'terminal')
                def foot_win():
                    for w in state()['windows']:
                        if (w.get('app_id') or '').lower() == 'foot' and w['id'] not in before:
                            return w
                    return None
                until(foot_win, 'scratchpad launch')
                sys.path.insert(0, str(root))
                import awmlib as dl
                pad = foot_win()

                def pad_is(status):
                    return dl.in_view(foot_win()['position'], foot_win()['size'], state()) is status

                def toggle_pad():
                    msg('action', 'exec', str(root/'awm'), 'scratchpad', 'terminal')

                until(lambda: pad_is(True), 'scratchpad in view')
                time.sleep(.5)
                toggle_pad()
                until(lambda: pad_is(False), 'scratchpad hide')
                time.sleep(.5)
                toggle_pad()
                until(lambda: pad_is(True) and foot_win()['is_focused'], 'scratchpad summon')
                assert foot_win()['pid'] == pad['pid'] and not foot_win().get('suspended')
                time.sleep(.8)
                print('Scratchpad: launch, hide, summon, same process OK')

                def grab():
                    out = tmp/'bar.png'
                    sp.run(['grim', str(out)], env=dict(env, WAYLAND_DISPLAY='wayland-2'), check=True, timeout=6)
                    image = cairo.ImageSurface.create_from_png(str(out))
                    at = 29*image.get_stride()
                    return bytes(image.get_data()[at:at+image.get_stride()])

                msg('zoom', '1')
                msg('camera', '0', '-20000')
                until(lambda: abs(state()['camera'][1]+20000) < .01, 'empty canvas')
                frames = [grab()]

                def still():
                    time.sleep(.4)
                    frames.append(grab())
                    return frames[-1] == frames[-2]

                until(still, 'background at rest', 15)
                empty = frames[-1]
                print(f'Background at rest after {len(frames)-1} looks')
                started = time.monotonic()
                msg('action', 'exec', str(root/'launch'), '--bar')
                until(lambda: any(n.endswith('-bar') for n in state()['layers']), 'bar maps')
                took = time.monotonic() - started
                time.sleep(2.5)
                drawn = grab()
                changed = [i//4 for i in range(0, len(empty), 4) if empty[i:i+4] != drawn[i:i+4]]
                left, right = changed[0], changed[-1]
                assert left >= 4 and abs(left - (1439-right)) <= 2, ('bar is not centred', left, right)
                top = 44
                zoom_x, gear_x = left+27, right-57
                drag(f'wheel:{zoom_x},{top+29},1')
                until(lambda: state()['zoom'] < .99, 'scroll down zooms out')
                drag(f'wheel:{zoom_x},{top+29},-1')
                until(lambda: state()['zoom'] > .99, 'scroll up zooms in')
                drag(f'click:{zoom_x},{top+29}')
                until(lambda: state()['zoom'] < .9, 'zoom ring shows everything')
                time.sleep(.8)

                st = state()
                box, wins = dl.view_box(st), st['windows']
                b = dl.bbox(wins)
                world = min(b[0], box[0]), min(b[1], box[1]), max(b[2], box[2]), max(b[3], box[3])
                target = next(w for w in wins if w['id'] == ids[0])
                rx, ry = dl.world_to_map(*target['position'], dl.map_transform((0, 0, 150, 32), world, pad=4))
                drag(f'click:{round(left+51+rx)},{round(top+13+ry)}')
                until(lambda: next(w for w in state()['windows'] if w['id'] == ids[0])['is_focused'] and
                      abs(state()['zoom']-1) < .001, 'radar click flies to the window')
                drag(f'menu:{left+126},{top+29}')
                until(lambda: 'awm-map' in state()['layers'], 'radar right-click opens the map')
                msg('action', 'exec', str(root/'awmw'), 'toggle', 'map')
                until(lambda: 'awm-map' not in state()['layers'], 'map closes')
                drag(f'click:{gear_x},{top+29}')
                until(lambda: 'awm-settings' in state()['layers'], 'settings maps')
                drag(f'click:{gear_x},{top+29}')
                until(lambda: 'awm-settings' not in state()['layers'], 'settings closes')
                print(f'Bar: up in {took:.1f}s, centred, scroll zoom, radar flight, map and settings clicks OK')

                def sections():
                    row = grab()
                    on = [row[i:i+4] != empty[i:i+4] for i in range(0, len(row), 4)]
                    edges = [i for i in range(1, len(on)) if on[i] != on[i-1]]
                    runs = []
                    for a, z in zip(edges[::2], edges[1::2]):
                        if runs and a - runs[-1][1] < 6:
                            runs[-1][1] = z
                        else:
                            runs.append([a, z])
                    return runs

                def islands(count=5):
                    seen = [sections()]
                    until(lambda: len(seen[-1]) == count or time.sleep(.3) or seen.append(sections()), f'{count} islands, not {seen[-1]}', 12)
                    return seen[-1]

                def clear_view():
                    msg('zoom', '1')
                    msg('camera', '0', '-20000')
                    until(lambda: abs(state()['camera'][1]+20000) < .01, 'empty canvas again')
                    time.sleep(.6)

                def heard(text):
                    path = tmp/'media.log'
                    return path.exists() and text in path.read_text()

                order = sorted(w['id'] for w in state()['windows'])
                for place in (0, len(order)-1):
                    clear_view()
                    x = islands()[2][1] - 22 - 34*(len(order)-1-place)
                    drag(f'click:{x},{top+29}')
                    until(lambda: next(w for w in state()['windows'] if w['id'] == order[place])['is_focused'] and
                          state()['camera'][1] > -19000, f'app icon {place} flies to its window')
                    time.sleep(.5)
                bar_prefs = home/'.local/state/awm/panel.json'
                all_parts = bar_prefs.read_text() if bar_prefs.exists() else '{}'

                def bar_without(*names):
                    bar_prefs.with_suffix('.new').write_text(json.dumps({**json.loads(all_parts), 'bar_hide': [*names]}) if names else all_parts)
                    bar_prefs.with_suffix('.new').replace(bar_prefs)
                    time.sleep(1.2)
                bar_without('weather', 'updates', 'gpu', 'notes', 'calc', 'colors', 'ocr')
                clear_view()
                media_x = islands()[4][0] + 26
                drag(f'click:{media_x},{top+29}')
                until(lambda: heard('-p demo play-pause'), 'media click plays or pauses')
                drag(f'menu:{media_x},{top+29}')
                until(lambda: heard('-p demo next'), 'media right-click skips')
                assert (tmp/'media.log').read_text().count('play-pause') == 1, 'right-click also paused'
                bar_without()
                a, z = islands()[4]
                for vol_x in range(z-60, a+60, -18):
                    drag(f'wheel:{vol_x},{top+29},-1')
                    time.sleep(.15)
                    if heard('@DEFAULT_AUDIO_SINK@ 5%+'):
                        break
                assert heard('set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+'), 'volume scroll'
                drag(f'wheel:{vol_x},{top+29},1')
                until(lambda: heard('@DEFAULT_AUDIO_SINK@ 5%-'), 'volume down')
                drag(f'click:{vol_x},{top+29}')
                until(lambda: heard('set-mute @DEFAULT_AUDIO_SINK@ 1'), 'volume click mutes')
                time.sleep(.5)
                drag(f'click:{vol_x},{top+29}')
                until(lambda: heard('set-mute @DEFAULT_AUDIO_SINK@ 0'), 'second click unmutes')
                drag('move:720,500')
                for i in range(11-len(order)):
                    count = len(state()['windows'])
                    msg('action', 'exec', f'foot -a demo -T More-{i} -w 620x380 sleep 600')
                    until(lambda: len(state()['windows']) == count+1, 'more windows')
                clear_view()
                assert islands()[0][0] > 0 and islands()[4][1] < 1439, 'bar outgrew the screen'
                drag(f'click:{islands()[2][1]-20},{top+29}')
                until(lambda: 'awm-mission' in state()['layers'], '+N opens Mission Control with 11 windows')
                msg('action', 'exec', str(root/'awmw'), 'toggle', 'mission')
                until(lambda: 'awm-mission' not in state()['layers'], 'mission closes again')
                print('Bar: app icons, +N, media and volume clicks OK')

                config = root/'config.toml'

                def tuned(table, key):
                    data = tomllib.loads(config.read_text())
                    for part in filter(None, table.split('.')):
                        data = data.get(part, {})
                    return data.get(key)

                spots = tmp/'spots.json'
                probe = tmp/'probe.py'
                probe.write_text(f"""import json, os, sys
from importlib.machinery import SourceFileLoader
from pathlib import Path
m = SourceFileLoader('panel', {str(root/'widgets/settings.py')!r}).load_module()
s = m.Settings()
def dump():
    out = {{}}
    for name, w in (*s.controls.items(), *(('chip-' + n, c) for n, c in s.board.chips.items())):
        ok, r = w.compute_bounds(s.win)
        out[name] = [r.get_x(), r.get_y(), r.get_width(), r.get_height(), w.get_mapped()]
    out['size'] = [s.win.get_width(), s.win.get_height()]
    out['corner'] = s.corner()
    out['health'] = s.health.get_text()
    Path({str(spots)!r} + '.new').write_text(json.dumps(out))
    os.replace({str(spots)!r} + '.new', {str(spots)!r})
    return True
m.GLib.timeout_add(200, dump)
s.run()
""")
                lib = '/usr/lib/libgtk4-layer-shell.so'
                panel_env = dict(env, WAYLAND_DISPLAY='wayland-2', XDG_CURRENT_DESKTOP='asciiwm',
                                 DBUS_SYSTEM_BUS_ADDRESS=f'unix:path={tmp}/no-system-bus',
                                 LD_PRELOAD=lib if Path(lib).is_file() else 'libgtk4-layer-shell.so.0')
                store = home/'.local/state/awm'

                def kept(name):
                    path = store/f'{name}.json'
                    return json.loads(path.read_text()) if path.exists() else {}

                def layer(name):
                    return any(n.endswith(name) for n in state()['layers'])

                def open_card(name):
                    return any(w['app_id'] == 'awm-'+name for w in state()['windows'])

                with child(['/usr/bin/python3', '-B', probe], panel_env, log) as panel:
                    until(spots.exists, 'settings layout')

                    def where():
                        return json.loads(spots.read_text())

                    def press(name, across=.5):
                        time.sleep(.45)
                        at = where()
                        x, y, w, h, shown = at[name]
                        wide, high = at['size']
                        assert shown, name + ' is not visible'
                        assert 889 <= wide <= 893 and high <= 900-24, ('panel does not fit', wide, high)
                        assert 0 <= y and y+h <= high, (name + ' is cut off', y, h, high)
                        left, above = at['corner']
                        drag(f'click:{round(left+x+w*across)},{round(top+above+y+h/2)}')

                    def page(name, sample):
                        press('tab-' + name)
                        until(lambda: where()[sample][4], name + ' page')

                    page('look', 'bg-torii')
                    press('group-animals')
                    until(lambda: where()['bg-tiger'][4] and not where()['bg-torii'][4], 'only animals')
                    press('group-all')
                    until(lambda: where()['bg-torii'][4], 'every background')
                    press('title-bar', .9)
                    until(lambda: tuned('decorations', 'title_bar_height') > 38, 'title bar slider')
                    press('corners', .1)
                    until(lambda: tuned('decorations', 'corner_radius') < 6, 'corner slider')
                    assert type(tuned('decorations', 'corner_radius')) is int
                    press('apps-ascii')
                    until(lambda: tuned('decorations', 'app_background') == 'plain', 'characters in apps off')
                    press('apps-ascii')
                    until(lambda: tuned('decorations', 'app_background') == 'ascii', 'characters in apps on')
                    press('titles')
                    until(lambda: tuned('decorations', 'title_bar_glow') == 'none', 'title bars keep still')
                    press('titles')
                    until(lambda: tuned('decorations', 'title_bar_glow') != 'none', 'title bars follow the mouse')
                    press('apps-strength', .9)
                    until(lambda: tuned('decorations', 'app_background_strength') > .7, 'strength slider')
                    press('reset-frame')
                    until(lambda: (tuned('decorations', 'title_bar_height'), tuned('decorations', 'corner_radius')) ==
                          (30, 16), 'frame reset')

                    page('control', 'flight')
                    until(lambda: kept('panel').get('page') == 'control', 'page remembered')
                    press('flight', .2)
                    until(lambda: .15 < tuned('navigation', 'camera_speed') < .4, 'flight slider')
                    press('effects', .3)
                    until(lambda: .2 < tuned('effects', 'animation_speed') < .55, 'window slider')
                    press('zoom', .8)
                    until(lambda: tuned('zoom', 'step') > 1.6, 'zoom step slider')
                    step = tuned('zoom', 'step')
                    time.sleep(.6)
                    msg('zoom', '1')
                    until(lambda: abs(state()['zoom']-1) < .001, 'zoom reset')
                    msg('action', 'zoom-out')
                    until(lambda: abs(state()['zoom']-1/step) < .01, 'compositor uses the new zoom step')
                    press('reset-motion')
                    until(lambda: (tuned('navigation', 'camera_speed'), tuned('effects', 'animation_speed'),
                                   tuned('zoom', 'step')) == (.42, .6, 1.3), 'reset')
                    press('volume', .25)
                    until(lambda: re.search(r'set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 0[.][12]', (tmp/'media.log').read_text()),
                          'volume slider')
                    mutes = (tmp/'media.log').read_text().count('set-mute')
                    press('mute')
                    until(lambda: (tmp/'media.log').read_text().count('set-mute') == mutes+1, 'mute')
                    press('brightness', .5)
                    until(lambda: heard('light -c backlight set'), 'brightness slider')
                    for name in ('power-saver', 'balanced'):
                        press('power-' + name)
                        until(lambda: (tmp/'power').read_text().strip() == name, 'power ' + name)

                    if '\nB: SW=1\n' in Path('/proc/bus/input/devices').read_text():
                        for want in (True, False):
                            press('awake-lid')
                            until(lambda: kept('panel').get('awake_lid') is want, 'lid switch')
                            time.sleep(1.8)
                            assert kept('panel').get('awake_lid') is want, 'lid switch did not stay put'

                    page('mouse', 'ptr-asciiwm-arrow')

                    def pointer_look():
                        drag(f'move:120,{top+500}')
                        time.sleep(1)
                        out = tmp/'pointer.png'
                        sp.run(['grim', '-g', f'110,{top+490} 90x110', str(out)], env=env, check=True, timeout=6)
                        return bytes(cairo.ImageSurface.create_from_png(str(out)).get_data())
                    looks = [pointer_look()]
                    for name in ('ptr-asciiwm-matrix', 'ptr-asciiwm-cross', 'ptr-size-64'):
                        press(name)
                        until(lambda: str(tuned('cursor', 'size' if 'size' in name else 'theme')) in name, name)
                        looks.append(pointer_look())
                    assert len(set(looks)) == 4, 'the pointer on screen did not change with the choice'
                    press('ptr-asciiwm-arrow')
                    press('ptr-size-32')
                    until(lambda: (tuned('cursor', 'theme'), tuned('cursor', 'size')) == ('asciiwm-arrow', 32), 'arrow again')
                    assert pointer_look() == looks[0], 'the first pointer did not come back'
                    for name, table, key in (('hover', '', 'focus_follows_mouse'),
                                             ('edge', 'navigation.edge_pan', 'cursor_pan')):
                        was = tuned(table, key)
                        for want in (not was, was):
                            press(name)
                            until(lambda: tuned(table, key) is want, f'{name} switch')
                            time.sleep(1.8)
                            assert tuned(table, key) is want, name + ' did not stay put'

                    def flipped(name):
                        was = layer('-' + name)
                        for want in (not was, was):
                            press(name)
                            until(lambda: layer('-' + name) is want, f'{name} switch')
                            time.sleep(1.8)

                    page('widgets', 'dock')
                    flipped('dock')
                    for want in (True, False):
                        press('card-notes')
                        until(lambda: open_card('notes') is want, 'widget button')
                        time.sleep(1)
                    clear_view()
                    shown = pad_is(True)
                    press('pad-terminal')
                    until(lambda: pad_is(True) is not shown, 'scratchpad button')

                    page('bar', 'bar-date')
                    flipped('bar')
                    clear_view()

                    def hidden():
                        return set(kept('panel').get('bar_hide', []))

                    def width():
                        a, z = islands()[-1]
                        return z-a
                    press('bar-arrange')
                    until(lambda: where()['bar-few'][4], 'the arrange page')
                    press('bar-few')
                    until(lambda: {'radar', 'weather', 'stats'} <= hidden() and 'wifi' not in hidden(), 'essentials')
                    time.sleep(1)
                    before = width()
                    press('bar-parts')
                    until(lambda: where()['bar-date'][4], 'the status bar page')
                    press('bar-date')
                    until(lambda: width() < before-30, 'date leaves the bar')
                    press('bar-date')
                    until(lambda: abs(width()-before) < 4, 'date returns')
                    press('bar-arrange')
                    until(lambda: where()['chip-weather'][4], 'the arrange page again')
                    press('chip-weather')
                    press('board-switch')
                    until(lambda: 'weather' not in hidden() and 'radar' in hidden(), 'one more tool')
                    press('bar-all')
                    until(lambda: not hidden(), 'everything')
                    press('bar-parts')
                    until(lambda: where()['bar-date'][4], 'back on the status bar page')

                    def edges():
                        found = {}
                        for side, area in (('top', f'400,{top+12} 500x16'), ('bottom', f'400,{top+872} 500x16'),
                                           ('left', f'12,{top+300} 24x300'), ('right', f'1429,{top+300} 3x300')):
                            sp.run(['grim', '-g', area, str(tmp/'edge.png')], env=env, check=True, timeout=6)
                            found[side] = bytes(cairo.ImageSurface.create_from_png(str(tmp/'edge.png')).get_data())
                        return found
                    clear_view()
                    was, bare = 'top', edges()
                    for side in ('bottom', 'left', 'right', 'top'):
                        press('side-' + side)
                        until(lambda: kept('panel').get('bar_side') == side, 'bar side ' + side)
                        time.sleep(3)
                        now = edges()
                        assert now[was] != bare[was] if was == 'top' else now[was] == bare[was], f'the bar is still at the {was}'
                        assert now[side] != bare[side] or side == 'top', f'no bar at the {side}'
                        was = side
                    assert len(islands()) == 5, 'the bar did not come back whole'

                    a, z = islands()[1]

                    def tools():
                        return grab()[a*4:z*4]

                    def look(x, y):
                        drag(f'move:{x},{y}')
                        time.sleep(2)
                        return tools()
                    far = look(300, 700)
                    assert far == tools(), 'the bar moves while the mouse is still'
                    assert far == look(1200, 700), 'the bar follows a mouse that is elsewhere'
                    assert far != look((a+z)//2, top+29), 'the bar ignores the mouse'
                    press('bar-ascii')
                    until(lambda: kept('panel').get('bar_ascii') is False, 'plain bar')
                    time.sleep(1)
                    assert look(300, 700) == look(1200, 700), 'the plain bar follows the mouse'
                    press('bar-ascii')
                    until(lambda: kept('panel').get('bar_ascii') is True, 'characters again')
                    page('look', 'cards-ascii')

                    def panel_look(x, y):
                        def photo():
                            time.sleep(1)
                            out = tmp/'panel.png'
                            sp.run(['grim', '-g', f'1040,{top+70} 370x300', str(out)], env=dict(env, WAYLAND_DISPLAY='wayland-2'),
                                   check=True, timeout=6)
                            return bytes(cairo.ImageSurface.create_from_png(str(out)).get_data())
                        drag(f'move:{x},{y}')
                        time.sleep(1)
                        seen = [photo(), photo(), photo()]
                        until(lambda: seen[-1] == seen[-2] == seen[-3] or seen.append(photo()), 'the panel comes to rest', 20)
                        return seen[-1]
                    far = panel_look(300, 700)
                    assert far == panel_look(300, 700), 'the panel moves while the mouse is still'
                    assert far != panel_look(700, 300), 'the panel ignores the mouse'
                    press('cards-ascii')
                    until(lambda: kept('panel').get('cards_ascii') is False, 'plain cards')
                    time.sleep(1)
                    assert panel_look(300, 700) == panel_look(700, 300), 'the plain panel follows the mouse'
                    press('cards-ascii')
                    until(lambda: kept('panel').get('cards_ascii') is True, 'cards of characters')
                    time.sleep(1)
                    assert panel_look(300, 700) == far, 'the characters did not come back'

                    page('system', 'backup')
                    until(lambda: re.search('checks passed|settings are valid', where()['health']), 'health result', 12)
                    press('backup')
                    until(lambda: list((store/'backups').glob('*.toml')), 'backup')
                    good = config.read_text()
                    time.sleep(1.1)
                    config.write_text(good.replace('step = 1.3', 'step = 1.7'))
                    press('restore')
                    until(lambda: config.read_text() == good, 'restore')
                    assert len(list((store/'backups').glob('*.toml'))) == 2, 'replaced settings were not kept'
                    press('reopen')
                    until(lambda: kept('panel').get('reopen') is False, 'reopen switch')
                    press('reopen')
                    until(lambda: kept('panel').get('reopen') is True, 'reopen back on')
                    bad = "import awmlib as d; raise SystemExit(d.tune({('zoom', 'step'): 'fast'}))"
                    assert sp.run(['/usr/bin/python3', '-c', bad], env=dict(panel_env, PYTHONPATH=str(root)),
                                  stderr=log).returncode == 0 and config.read_text() == good, 'invalid value was written'
                    page('look', 'bg-torii')
                    press('bg-torii')
                    until(lambda: str(tuned('background', 'path')).endswith('/torii.jpg'), 'thumbnail sets background')
                    until(lambda: layer('awm-torii'), 'chosen background is moving')
                    left, above = where()['corner']
                    x, y = left + 90, top + above + 30
                    drag(f'drag:{x},{y},{x+180},{y+20}')
                    until(lambda: abs(where()['corner'][0] - left - 180) <= 2, 'move settings by the title')
                    press('close')
                    until(lambda: not layer('awm-settings'), 'close button')
                    assert panel.wait(5) == 0
                print('Settings: six pages, mouse pointers, sliders, switches, power, widgets, bar parts, backup and restore OK')

                mapper = tmp/'mapper.py'
                mapper.write_text("""import json, os, runpy, sys
script, out = sys.argv[1:3]
sys.path.insert(0, os.path.dirname(script))
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, GLib
def walk(w):
    yield w
    c = w.get_first_child()
    while c:
        yield from walk(c)
        c = c.get_next_sibling()
def dump():
    found = []
    for win in Gtk.Window.get_toplevels():
        for w in walk(win):
            if isinstance(w, Gtk.Button) and w.get_mapped():
                ok, r = w.compute_bounds(win)
                first = w.get_parent().get_first_child()
                found.append([w.get_label() or w.get_tooltip_text() or '',
                              first.get_text() if isinstance(first, Gtk.Label) else '',
                              r.get_x()+r.get_width()/2, r.get_y()+r.get_height()/2])
    open(out + '.new', 'w').write(json.dumps(found))
    os.replace(out + '.new', out)
    return True
GLib.timeout_add(150, dump)
sys.argv = [script]
runpy.run_path(script, run_name='__main__')
""")

                @contextmanager
                def card(name):
                    out = tmp/f'{name}.buttons'
                    with child(['/usr/bin/python3', '-B', mapper, root/'widgets'/f'{name}.py', out], panel_env, log):
                        until(lambda: open_card(name) and out.exists(), name + ' card')

                        def push(text, line=None):
                            def spot():
                                return next((b for b in json.loads(out.read_text()) if b[0].startswith(text) and
                                             line in (None, b[1])), None)
                            def target():
                                until(spot, f'{name}: {text} button')
                                time.sleep(.3)
                                st, b = state(), spot()
                                w = next(w for w in st['windows'] if w['app_id'] == 'awm-'+name)
                                x = 720 + (w['position'][0]-st['camera'][0])*st['zoom'] - w['size'][0]/2 + b[2]
                                y = 450 - (w['position'][1]-st['camera'][1])*st['zoom'] - w['size'][1]/2 + b[3]
                                return round(x), round(top+y)
                            if line:
                                drag('move:%d,%d' % target())
                                time.sleep(.3)
                            drag('click:%d,%d' % target())

                        def here():
                            w = next(w for w in state()['windows'] if w['app_id'] == 'awm-'+name)
                            msg('move', '--id', str(w['id']), '0', '-20000')
                            clear_view()
                        here()
                        yield push, here

                victim = tmp/'victimloop'
                shutil.copy2('/bin/sh', victim)
                with sp.Popen([victim, '-c', 'while :; do :; done']) as loop:
                    try:
                        with card('procs') as (push, _):
                            push('End', 'victimloop')
                            time.sleep(.5)
                            assert loop.poll() is None, 'one click ended a process'
                            push('Sure?', 'victimloop')
                            until(lambda: loop.poll() is not None, 'process ends on the second click')
                    finally:
                        loop.kill()

                with card('layouts') as (push, here):
                    push('Save this view')
                    until(lambda: 'View 1' in kept('places'), 'view saved')
                    msg('camera', '700', '-20100')
                    until(lambda: abs(state()['camera'][0]-700) < 1, 'camera moved')
                    time.sleep(.5)
                    push('Go')
                    until(lambda: abs(state()['camera'][0]) < 1 and abs(state()['camera'][1]+20000) < 1, 'place reached')
                    have = {w['id'] for w in state()['windows']}
                    msg('action', 'exec', 'foot -a terminal64.exe -T Trading -w 500x300 sleep 600')
                    until(lambda: any(w['app_id'] == 'terminal64.exe' for w in state()['windows']), 'stand-in terminal')
                    trade = next(w['id'] for w in state()['windows'] if w['id'] not in have)

                    def spot_of(wid):
                        return [round(v) for v in next(w for w in state()['windows'] if w['id'] == wid)['position']]
                    here()
                    twins = [w['id'] for w in state()['windows'] if w['app_id'] == 'demo'][:2]
                    homes = [spot_of(w) for w in twins]
                    push('Save my windows')
                    until(lambda: (root/'layouts/Layout-1.json').exists(), 'layout saved')
                    for i, wid in enumerate([*twins, trade]):
                        msg('move', '--id', str(wid), str(-9000-900*i), '9000')
                    time.sleep(.5)
                    moved, count = spot_of(trade), len(state()['windows'])
                    here()
                    push('Restore')
                    until(lambda: sorted(spot_of(w) for w in twins) == sorted(homes), 'same-app windows both return')
                    time.sleep(1.5)
                    assert spot_of(trade) == moved, 'a layout moved the trading terminal'
                    assert len(state()['windows']) == count, 'a layout started another copy'

                conf = home/'.config/awm'
                conf.mkdir(parents=True, exist_ok=True)
                (conf/'watch.json').write_text(json.dumps([
                    {'name': 'One', 'command': ['touch', str(tmp/'one')]},
                    {'name': 'Two', 'command': ['touch', str(tmp/'two')]}]))
                with card('watch') as (push, _):
                    until((tmp/'one').exists, 'first command runs')
                    assert not (tmp/'two').exists()
                    push('Two')
                    until((tmp/'two').exists, 'second tab runs its command')

                def pasted():
                    return sp.run(['wl-paste', '-n'], env=dict(env, WAYLAND_DISPLAY='wayland-2'), timeout=4,
                                  capture_output=True, text=True).stdout

                (store/'colors.json').write_text(json.dumps({'style': 'HEX', 'recent': ['#86E0D1']}))
                with card('colors') as (push, _):
                    push('#86E0D1')
                    until(lambda: pasted() == '#86E0D1', 'hex copied')
                    push('MQL5')
                    push("C'134,224,209'")
                    until(lambda: pasted() == "C'134,224,209'", 'MQL5 colour copied')
                    push('Pick from the screen')
                    until(lambda: layer('awm-snip'), 'area picker')
                    time.sleep(.3)
                    drag('forward')
                    until(lambda: not layer('awm-snip') and sum(b[0].startswith("C'") for b in
                          json.loads((tmp/'colors.buttons').read_text())) >= 2, 'colours found in the area')

                with card('updates') as (push, _):
                    push('Check now')
                    until(lambda: len(kept('updates').get('rows', [])) == 2, 'updates listed')
                    push('Install in terminal')
                    until(lambda: any(w['title'] == 'Updates' and w['app_id'] == 'foot' for w in state()['windows']),
                          'install terminal')
                    for w in state()['windows']:
                        if w['title'] == 'Updates' and w['app_id'] == 'foot':
                            msg('close', '--id', str(w['id']))
                    until(lambda: not any(w['title'] == 'Updates' and w['app_id'] == 'foot' for w in state()['windows']),
                          'terminal closed')
                print('Cards: processes, places, layouts, watch, colours and updates OK')

                def file(name):
                    return (tmp/name).read_text().strip()

                def heard_net(text):
                    return text in (tmp/'media.log').read_text()

                with card('wifi') as (push, _):
                    push('Cafe: free')
                    until(lambda: file('net') == 'Cafe: free', 'open network joined')
                    push('Office')
                    time.sleep(1)
                    assert not heard_net('wifi connect Office'), 'tried a network that needs a company login'
                    for secret, joined in (('wrong horse', False), ('right horse', True)):
                        push('Neighbour')
                        time.sleep(.5)
                        run('wtype', secret, '-k', 'Return', env_extra={'WAYLAND_DISPLAY': 'wayland-2'})
                        if joined:
                            until(lambda: file('net') == 'Neighbour', 'network joined with its password')
                        else:
                            until(lambda: heard_net('forget Neighbour'), 'wrong password is not kept')
                            assert file('net') == 'Cafe: free' and 'Neighbour' not in file('known')
                    assert not heard_net('horse'), 'the password reached a command line'
                    push('Disconnect')
                    time.sleep(.5)
                    assert file('net') == 'Neighbour', 'one click went offline'
                    push('Disconnect')
                    until(lambda: not file('net'), 'second click disconnects')

                if any(Path('/sys/class/bluetooth').glob('hci*')):
                    with card('bluetooth') as (push, _):
                        push('Connect', 'Test Buds')
                        until((tmp/'buds').exists, 'device connected')
                        push('Disconnect', 'Test Buds')
                        until(lambda: not (tmp/'buds').exists(), 'device disconnected')
                        push('Find new devices')
                        push('Pair', 'New Mouse')
                        until((tmp/'paired').exists, 'device paired')

                (store/'weather.json').write_text(json.dumps({'unit': 'C', 'place': {'name': 'Old', 'at': [0, 0]}}))
                with card('weather') as (push, _):
                    until(lambda: kept('weather').get('data'), 'forecast arrives')
                    push('°C')
                    until(lambda: kept('weather').get('unit') == 'F', 'Fahrenheit')

                (store/'risk.json').write_text(json.dumps({'balance': '2000', 'risk': '1', 'stop': '150', 'value': '1'}))
                with card('risk') as (push, _):
                    push('Copy lots')
                    until(lambda: pasted() == '0.13', 'lot size copied, rounded down')
                print('Cards: Wi-Fi, Bluetooth, weather and risk calculator OK')

                config.write_text(good)
                msg('action', 'reload-config')
                until(lambda: not layer('awm-torii'), 'moving background stops')
                time.sleep(1)
                clear_view()
                awake = rt/'awm/awake.pid'
                every = islands()
                assert every[0][0] >= 4 and every[4][1] <= 1436, ('bar outgrew the screen', every)

                def only(*names):
                    path = store/'panel.json'
                    path.with_suffix('.new').write_text(json.dumps({**kept('panel'), 'bar_hide': sorted(set(dl.BAR_PARTS) - set(names))}))
                    path.with_suffix('.new').replace(path)
                    time.sleep(1.2)
                    clear_view()

                def middle(run):
                    return round(sum(run)/2)
                only('weather', 'wifi', 'bluetooth', 'awake', 'updates')
                a, z = islands(3)[1]
                spots = range(a+20, z-8, 12)

                def press_until(test, what):
                    for x in spots:
                        drag(f'click:{x},{top+29}')
                        time.sleep(.7)
                        if test():
                            return x
                    raise RuntimeError('No bar button for ' + what)
                x = press_until(awake.exists, 'keep awake')
                holder = int(awake.read_text())
                assert Path(f'/proc/{holder}').exists()
                drag(f'click:{x},{top+29}')
                until(lambda: not awake.exists() and not Path(f'/proc/{holder}/cmdline').exists(), 'sleep allowed again')
                for name in ('wifi', 'bluetooth', 'weather', 'updates'):
                    for w in [w for w in state()['windows'] if w['app_id'].startswith('awm-')]:
                        msg('close', '--id', str(w['id']))
                    if name != 'bluetooth' or any(Path('/sys/class/bluetooth').glob('hci*')):
                        clear_view()
                        press_until(lambda: open_card(name), name)
                print('Bar connections: keep awake, Wi-Fi, Bluetooth, weather and updates OK')

                sys.path.insert(1, str(root/'widgets'))
                import desktop_data as dd
                clean = [w['id'] for w in state()['windows'] if w['app_id'].startswith('awm-')]
                for wid in clean:
                    msg('close', '--id', str(wid))
                for name in ('clipboard', 'ocr', 'colors', 'notes', 'calc'):
                    only(name)
                    x = middle(islands(3)[1])
                    drag(f'click:{x},{top+29}')
                    until(lambda: open_card(name), name + ' opens from the bar')
                    time.sleep(1)
                    drag(f'click:{x},{top+29}')
                    until(lambda: not open_card(name), name + ' closes from the bar')
                for name, namespace in (('launcher', 'launcher'), ('picker', 'launcher'), ('snip', 'awm-snip')):
                    only(name)
                    x = middle(islands(3)[1])
                    drag(f'click:{x},{top+29}')
                    until(lambda: namespace in state()['layers'], name + ' opens from the bar')
                    if name == 'snip':
                        run('wtype', '-k', 'Escape', env_extra={'WAYLAND_DISPLAY': 'wayland-2'})
                    else:
                        time.sleep(.6)
                        drag(f'click:{x},{top+29}')
                    until(lambda: namespace not in state()['layers'], name + ' closes again')

                proof, tool = tmp/'opened.txt', tmp/'zzprobe.sh'
                tool.write_text(f'#!/bin/sh\nenv > {proof}.new && mv {proof}.new {proof}\n')
                tool.chmod(0o755)
                entry = home/'.local/share/applications/zzprobe.desktop'
                entry.parent.mkdir(parents=True, exist_ok=True)
                entry.write_text(f'[Desktop Entry]\nType=Application\nName=Zzprobe\nExec={tool} %U\n')

                def menu_key():
                    msg('action', 'exec', str(root/'launch') + ' alt+d')

                def keys(*args):
                    run('wtype', *args, env_extra={'WAYLAND_DISPLAY': 'wayland-2'})
                shown = lambda: 'launcher' in state()['layers']  # noqa: E731
                menu_key()
                until(shown, 'app menu')
                assert any((rt/'awm').rglob('menu.pid')), 'the menu is not the one of characters'
                time.sleep(.5)
                menu_key()
                until(lambda: not shown(), 'the same key closes the menu')
                time.sleep(.5)
                menu_key()
                until(shown, 'app menu again')
                time.sleep(.5)
                keys('zzprobe', '-k', 'Return')
                until(proof.exists, 'the chosen app starts')
                until(lambda: not shown(), 'the menu closes behind it')
                given = dict(line.split('=', 1) for line in proof.read_text().splitlines() if '=' in line)
                assert not {'AWM_NO_CASCADE', 'GSK_RENDERER'} & set(given), 'the app got the settings of the menu'
                assert 'layer-shell' not in given.get('LD_PRELOAD', ''), 'the app got the library of the menu'
                assert kept('menu')['zzprobe.desktop'][0] == 1, 'the choice was not remembered'
                before = kept('panel')
                (store/'panel.json').write_text(json.dumps({**before, 'menu_ascii': False}))
                menu_key()
                until(shown, 'plain app menu')
                assert not any((rt/'awm').rglob('menu.pid')), 'fuzzel was not used'
                time.sleep(.5)
                keys('-k', 'Escape')
                until(lambda: not shown(), 'plain app menu closes')
                (store/'panel.json').write_text(json.dumps(before))
                print('App menu: search, open, remember, close with its key and plain look OK')

                def ask(text, command=str(root/'launch') + ' alt+d'):
                    msg('action', 'exec', command)
                    until(shown, 'menu for ' + text)
                    time.sleep(.9)
                    keys(text, '-k', 'Return')
                    until(lambda: not shown(), 'menu closes after ' + text)
                ask('stopwatch')
                until(lambda: open_card('stopwatch'), 'a card from the app menu')
                ask('stopwatch', f'{root}/awmw pick')
                until(lambda: not open_card('stopwatch'), 'the card list closes it')
                msg('zoom', '1')
                until(lambda: abs(state()['zoom'] - 1) < .01, 'zoom at 100%')
                ask('zoom out')
                until(lambda: state()['zoom'] < .9, 'a shortcut from the app menu')
                msg('zoom', '1')
                ask('(12.5+7)*4')
                until(lambda: run('wl-paste', '-n', env_extra={'WAYLAND_DISPLAY': 'wayland-2'}) == b'78', 'the sum is copied')
                menu_key()
                until(shown, 'app menu')
                time.sleep(.5)
                mode = next((rt/'awm').rglob('menu.mode'))
                msg('action', 'exec', f'{root}/awmw pick')
                until(lambda: mode.read_text() == 'CARDS' and shown(), 'one list takes the place of another')
                time.sleep(.5)
                keys('-k', 'Escape')
                until(lambda: not shown(), 'the list closes')
                print('One box: cards, shortcuts, sums and swapping lists OK')
                only('record')
                x = middle(islands(3)[1])
                drag(f'click:{x},{top+29}')
                lock = rt/'awm/record.lock'
                until(lambda: lock.exists() and lock.read_text().strip(), 'recording starts')
                time.sleep(3)
                drag(f'click:{x},{top+29}')
                until(lambda: [p for p in (home/'Videos/AsciiWm').glob('awm-*.mp4') if p.stat().st_size > 1000], 'film saved', 30)
                only('zen')
                x = middle(islands(3)[1])
                for want in (True, False):
                    drag(f'click:{x},{top+29}')
                    until(lambda: (rt/'awm-zen.json').exists() is want, 'focus mode')
                    time.sleep(1)
                print('Bar tools: apps, widgets, screenshot, record, clipboard, text, colours, notes, calculator, focus OK')

                only('mic')
                a, z = islands(2)[1]
                for x in range(a+18, z, 14):
                    drag(f'click:{x},{top+29}')
                    time.sleep(.4)
                    if heard('set-mute @DEFAULT_AUDIO_SOURCE@ 1'):
                        break
                until(lambda: heard('set-mute @DEFAULT_AUDIO_SOURCE@ 1'), 'microphone muted')
                for direction, step in ((-1, '5%+'), (1, '5%-')):
                    count = (tmp/'media.log').read_text().count('@DEFAULT_AUDIO_SOURCE@ ' + step)
                    drag(f'wheel:{x},{top+29},{direction}')
                    until(lambda: (tmp/'media.log').read_text().count('@DEFAULT_AUDIO_SOURCE@ ' + step) > count,
                          'microphone gain ' + step)
                    assert (tmp/'hush').exists(), 'scrolling unmuted the microphone'
                time.sleep(.5)
                drag(f'click:{x},{top+29}')
                until(lambda: heard('set-mute @DEFAULT_AUDIO_SOURCE@ 0'), 'microphone back on')
                only('theme')
                x = middle(islands(3)[1])
                level = int((tmp/'light').read_text())
                mode = kept('panel').get('light_mode', False)
                for direction, target in ((-1, level + 5), (1, level)):
                    drag(f'wheel:{x},{top+29},{direction}')
                    until(lambda: (tmp/'light').read_text().strip() == str(target), 'theme brightness scroll')
                    assert kept('panel').get('light_mode', False) == mode
                only('brightness')
                lights = (tmp/'media.log').read_text().count('light -c')
                drag(f'wheel:{islands(2)[1][0]+20},{top+29},1')
                until(lambda: (tmp/'media.log').read_text().count('light -c') == lights+1, 'brightness scroll')

                prefix = home/'.wine-demo'
                assert not dd.terminal_running(prefix)
                with sp.Popen(['terminal64.exe', '60'], executable='/usr/bin/sleep', env=dict(env, WINEPREFIX=str(prefix))) as sleeper:
                    until(lambda: dd.terminal_running(prefix), 'terminal seen')
                    assert not dd.terminal_running(home/'.wine-other'), 'another prefix counted'
                    sleeper.terminate()
                only('power')
                drag(f'click:{islands(2)[1][1]-20},{top+29}')
                until(lambda: open_card('power'), 'power card opens from the bar')
                msg('close', '--id', str(next(w['id'] for w in state()['windows'] if w['app_id'] == 'awm-power')))
                until(lambda: not open_card('power'), 'power card closed')
                assert shutil.which('systemctl', path=env['PATH']) == str(fake/'systemctl')
                assert shutil.which('loginctl', path=env['PATH']) == str(fake/'loginctl')
                with card('power') as (push, _):
                    push('Lock the screen')
                    until(lambda: heard('session lock-session'), 'lock')
                    push('Log out')
                    time.sleep(.8)
                    assert not heard('session terminate-session'), 'one click logged out'
                    push('Click again: Log out')
                    until(lambda: heard('session terminate-session 77'), 'log out on the second click')
                    push('Sleep')
                    time.sleep(.8)
                    assert not heard('session suspend'), 'one click put the PC to sleep'
                    push('Click again: Sleep')
                    until(lambda: heard('session suspend'), 'sleep on the second click')
                    assert not heard('session reboot') and not heard('session poweroff')
                only(*dl.BAR_PARTS)
                print('Bar status: mic, brightness and power OK')

                msg('bookmark', '2', '1234', '567')
                msg('action', 'exec', str(root/'awmw'), 'open', 'todo')
                until(lambda: open_card('todo'), 'todo')
                time.sleep(.8)
                todo = next(w['id'] for w in state()['windows'] if w['app_id'] == 'awm-todo')
                msg('move', '--id', str(todo), '3210', '-1500')
                session = store/'session.json'
                until(lambda: session.exists() and json.loads(session.read_text())['widgets'].get('todo') == [3210, -1500]
                      and json.loads(session.read_text())['places'].get('2') == [1234, 567], 'session recorded', 20)
                pidfile = next(rt.glob('awm-bar-*.pid'))
                os.kill(int(pidfile.read_text()), 15)
                until(lambda: not layer('-bar'), 'bar gone')
                msg('close', '--id', str(todo))
                msg('bookmark', '2', '--delete')
                until(lambda: not open_card('todo'), 'todo gone')
                for marker in (rt/'awm').glob('session-*'):
                    marker.unlink()
                msg('action', 'exec', str(root/'launch'), '--bar')
                until(lambda: open_card('todo') and
                      spot_of(next(w['id'] for w in state()['windows'] if w['app_id'] == 'awm-todo')) == [3210, -1500],
                      'widget returns to its place', 15)
                assert json.loads(msg('--json', 'bookmark'))['Ok']['Bookmarks'].get('2') == [1234, 567], 'place lost'
                print('Session: widgets and places return after a restart OK')
                return

            def picking():
                return 'awm-snip' in json.loads(msg('--json', 'state'))['Ok']['State']['layers']

            def paste():
                return [sp.check_output(['wl-paste', '-n', '-t', 'image/png'], timeout=3,
                                        env=dict(env, WAYLAND_DISPLAY=w))
                        for w in ('wayland-1', 'wayland-2')]

            if startup:
                def desktop():
                    state = json.loads(msg('--json', 'state'))['Ok']['State']
                    return ('asciiwm-dock' in state['layers'] and
                            not any(w['app_id'] == 'asciiwm.hud' for w in state['pinned']) and
                            any(w['app_id'] == 'awm-guide' for w in state['windows']))
                until(desktop, 'guide and dock without HUD')
                run(root/'awmw', 'toggle', 'hud')
                until(lambda: b'asciiwm.hud' in msg('--json', 'state'), 'HUD on')
                run(root/'awmw', 'toggle', 'dock')
                assert b'asciiwm.hud' in msg('--json', 'state') and b'asciiwm-dock' not in msg('--json', 'state')
                run(root/'awmw', 'toggle', 'dock')
                run(root/'awmw', 'toggle', 'hud')
                until(desktop, 'dock still visible after hiding HUD')
                print('Independent HUD and dock toggles OK')
                print(run(root/'awm', 'doctor').decode().strip())
                run(root/'awm', 'sheet')
                until(lambda: b'awm-keysheet' in msg('--json', 'state'), 'keyboard sheet')
                time.sleep(1)
                now = json.loads(msg('--json', 'state'))['Ok']['State']
                for w in (w for w in now['windows'] if w['app_id'] in ('awm-guide', 'awm-keysheet')):
                    assert all(size < room for size, room in zip(w['size'], now['outputs'][0]['size'])), ('too big', w)
                if sp.run([root/'start'], env=env, timeout=3, stderr=log).returncode == 0:
                    raise RuntimeError('duplicate startup accepted')
                for name in ('clipboard', 'ocr', 'pin', 'shelf', 'network', 'mixer', 'services', 'quick', 'media', 'lyrics', 'radar', 'thermal', 'calendar', 'calc', 'stopwatch', 'world', 'procs',
                             'layouts', 'watch', 'colors', 'updates'):
                    app = ('awm-' + name).encode()
                    run(root/'awmw', 'open', name)
                    until(lambda: app in msg('--json', 'state'), name)
                    run(root/'awmw', 'toggle', name)
                    until(lambda: app not in msg('--json', 'state'), name + ' closed')
                print('Desktop widgets and tools open and close OK')
                run(root/'awmw', 'open', 'map')
                until(lambda: b'awm-map' in msg('--json', 'state'), 'map')
                run(root/'awmw', 'map', 'off')
                until(lambda: b'awm-map' not in msg('--json', 'state'), 'map closed')
                print('Guide, dock, keyboard sheet, minimap and duplicate launch guard OK')
                return
            time.sleep(.9)
            if hover:
                def state():
                    return json.loads(msg('--json', 'state'))['Ok']['State']

                def focused():
                    return [w['app_id'] for w in state()['windows'] if w['is_focused']]

                left, right = 'hover-left', 'hover-right'
                for name in (left, right):
                    msg('action', 'exec', f'foot -a {name} -w 430x320 sleep 45')
                    until(lambda: focused() == [name], name)
                ids = {w['app_id']: str(w['id']) for w in state()['windows']}
                for zoom in (1, .35):
                    msg('zoom', str(zoom))
                    until(lambda: abs(float(msg('zoom')) - zoom) < 1e-6, 'zoom')
                    msg('camera', '2000', '1000')
                    for name, dx in ((left, -350), (right, 350)):
                        msg('move', '--id', ids[name], str(2000 + round(dx / zoom)), '1000')
                    time.sleep(.5)
                    if zoom == 1:
                        drag(left)
                        if focused() != [right]:
                            raise RuntimeError('Hover changed focus while disabled')
                        drag(right)
                        config.write_text(enabled)
                        msg('action', 'reload-config')
                        time.sleep(.35)
                    before = state()
                    for name in (left, right, left):
                        drag(name)
                        until(lambda: focused() == [name], f'{name} at {zoom}')
                        after = state()
                        if (before['camera'] != after['camera'] or
                                {w['id']: w['position'] for w in before['windows']} !=
                                {w['id']: w['position'] for w in after['windows']}):
                            raise RuntimeError('Hover moved a window or the camera')
                    print(f'{zoom:g}: pointer-only focus left/right/left, no pan OK')
                msg('zoom', '1')
                until(lambda: float(msg('zoom')) == 1, 'zoom reset')
                msg('camera', '2000', '1000')
                for name, x in ((left, '1825'), (right, '2175')):
                    msg('move', '--id', ids[name], x, '1000')
                time.sleep(.5)
                drag('hover-center')
                front, = focused()
                back = left if front == right else right
                drag(back)
                until(lambda: focused() == [back], 'exposed edge')
                drag('hover-center')
                until(lambda: focused() == [front], 'unchanged stacking at overlap')
                print('Overlapping windows: focus without raising OK')
                return
            for i, zoom in enumerate((1, .9141716566866268, .5, .25, .10, .03)):
                msg('zoom', str(zoom))
                until(lambda: abs(float(msg('zoom')) - zoom) < 1e-6, 'zoom')
                drag('enter')
                x, y = map(float, msg('cursor').split()[:2])
                if max(abs(x-521), abs(y-366)) > 1:
                    raise RuntimeError(f'first entry at {zoom}: got {x,y} expected (521,366)')
                action = 'reverse' if i % 2 else 'forward'
                for gesture in [action, 'cancel']:
                    out = tmp/f'{i}-{gesture}.png'
                    previous = paste() if gesture == 'cancel' else None
                    with child([root/'awm', 'snip', '--quiet', out], env, log) as proc:
                        until(picking, 'picker mapped')
                        time.sleep(.2)
                        drag(gesture)
                        if proc.wait(timeout=6) or picking():
                            raise RuntimeError('picker failed to close')
                    if gesture == 'cancel':
                        if out.exists() or previous != paste():
                            raise RuntimeError('cancel modified disk or clipboard')
                    else:
                        data = out.read_bytes()
                        image = cairo.ImageSurface.create_from_png(io.BytesIO(data))
                        if (image.get_width(), image.get_height()) != (453, 280):
                            raise RuntimeError('wrong crop dimensions')
                        if out.stat().st_mode & 0o777 != 0o600 or paste() != [data, data]:
                            raise RuntimeError('file permissions or clipboard mismatch')
                print(f'{zoom:g}: entry, {action}, both clipboards and cancel OK', flush=True)


def release_mounts(scratch):
    """Portals started inside the test leave FUSE mounts that block cleanup."""
    for line in Path('/proc/mounts').read_text().splitlines():
        where = line.split()[1]
        if where.startswith(str(scratch) + '/'):
            sp.run(['fusermount3', '-uz', where], stdout=sp.DEVNULL, stderr=sp.DEVNULL)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path, help='asciiwm or asciiwm.next, beside xwayland-satellite')
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument('--hover', action='store_true', help='test keyboard focus with pointer motion only (needs foot)')
    modes.add_argument('--startup', action='store_true', help='test desktop autostart instead of snips')
    modes.add_argument('--jump', action='store_true', help='test Window Jump with duplicate foot windows')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='awm-check.') as scratch:
        with tempfile.TemporaryFile() as log:
            try:
                exercise(Path(scratch), args.binary.resolve(), log, args.startup, args.hover, args.jump)
            except Exception:
                log.seek(0)
                print(log.read()[-1200:].decode(errors='replace'))
                raise
            finally:
                sweep(scratch)
                release_mounts(scratch)
