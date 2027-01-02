#!/usr/bin/python3
"""The living island, the bell and the timer on a private desktop with a made-up mixer.

    tests/headless/island.py ASCIIWM [PICTURES] [PREFS]
"""
import json
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

from check import HERE, child, until
from rig import Stage, quiet_config

WPCTL = """#!/bin/bash
f=$SPY/speaker; [[ "$*" == *SOURCE* ]] && f=$SPY/mic
case $1 in
  get-volume) cat "$f";;
  set-volume) echo "Volume: 0.70" > "$f"; echo x >> "$SPY/events";;
  set-mute) echo "Volume: 0.70 [MUTED]" > "$f"; echo x >> "$SPY/events";;
esac
"""
PACTL = """#!/bin/bash
case "$*" in
  "-f json list source-outputs") cat "$SPY/listeners";;
  "-f json list sources") echo '[{"index": 1, "name": "mic"}]';;
  subscribe) exec tail -n0 -f "$SPY/events" | while read -r w; do if [[ $w == mic ]]; then echo "Event 'new' on source-output #9"; else echo "Event 'change' on sink #7"; fi; done;;
  *) exit 1;;
esac
"""
PROBE = """
def _tell(s):
    flag = Path(os.environ['SPY'], 'stick')
    if flag.exists():
        names = flag.read_text().split()
        flag.unlink()
        s.plugged(names, [object()])
    out, i = os.environ['SPOTS'], s.island
    song = Path(os.environ['SPY'], 'song')
    if song.exists():
        song.unlink()
        s.want(media=True)
        s.fit()
        s.sung(dict(status='Playing', title='First'))
        s.sung(dict(status='Playing', title='Second', artist='A player'))
    limit = Path(os.environ['SPY'], 'limit')
    if limit.exists():
        limit.unlink()
        rows = dict(limits=[['Session', 92, time.time() + 9000]])
        if hasattr(s, 'plan_show'):
            s.plan_steps['Claude'] = 0
            s.plan_show('Claude', rows)
        else:
            s.claude_step = 0
            s.claude_show(rows)
    press = Path(os.environ['SPY'], 'press')
    if press.exists():
        press.unlink()
        s.claude.emit('clicked')

    def middle(w):
        b = w.compute_bounds(s.win)[1]
        return b.get_x() + b.get_width() / 2
    drops = {}
    for part, d in s.drops.items():
        if d.bubble.get_mapped() and d.now:
            (x, y), w = d.place(), d.get_width()
            anchor = s.pulse if d.now['kind'] == 'song' and s.pulse.get_mapped() else part
            drops[d.now['kind']] = [x + w / 2 - middle(anchor), y, w, d.now['title']]
    told = next((p for p in (*s.drops.values(), i) if p and p.now and p.now['kind'] == 'meter'), None) or \
        next((p for p in (*s.drops.values(), i) if p and p.now), None)
    Path(out + '.new').write_text(json.dumps(dict(
        drops=drops, meter=(s.screen()[0] - s.win.get_width()) / 2 + middle(s.claude) if s.claude.get_mapped() else 0,
        lit=s.claude.has_css_class('lit'),
        open=told is not None, middle=bool(i and i.get_visible()), what=told and {k: v for k, v in told.now.items() if k != 'action'}, unread=s.bell_ring.text.get_text() if s.bell_ring.text.get_visible() else '',
        ringing=any(p.ticking for p in (*s.drops.values(), i) if p), quiet=s.hush, bell=s.bell.get_mapped(), timer=s.timer_text.get_text() if s.timer.get_mapped() else '', size=[s.win.get_width(), s.win.get_height()],
        level=told and told.level, shown=sorted(n for n, w in s.parts.items() if w.get_mapped()))))
    os.replace(out + '.new', out)
    return True


_run = Bar.run
Bar.run = lambda s: GLib.timeout_add(40, _tell, s) and _run(s)
"""


def main():
    pictures = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    more = json.loads(sys.argv[3]) if len(sys.argv) > 3 else {}
    with tempfile.TemporaryDirectory(prefix='awm-check.', ignore_cleanup_errors=True) as tmp, open(tmp + '/log', 'w+') as log:
        s = Stage(Path(tmp), Path(sys.argv[1]).resolve(), log, size=(1920, 1080))
        s.install(quiet_config)
        path, mark = s.root/'widgets/bar.py', "if __name__ == '__main__':"
        text = path.read_text()
        assert text.count(mark) == 1
        path.write_text(text.replace(mark, PROBE + '\n\n' + mark))
        spy = s.tmp/'spy'
        spy.mkdir()
        for name, body in (('wpctl', WPCTL), ('pactl', PACTL)):
            (spy/name).write_text(body)
            (spy/name).chmod(0o755)
        (spy/'speaker').write_text('Volume: 0.40')
        (spy/'mic').write_text('Volume: 0.60')
        (spy/'events').touch()
        (spy/'listeners').write_text('[]')
        s.env |= dict(PATH=f'{spy}:/usr/bin:/bin', SPY=str(spy))
        state = s.home/'.local/state/awm'
        state.mkdir(parents=True, exist_ok=True)
        (state/'panel.json').write_text(json.dumps({'claude_meter': True} | more))
        (state/'claude.json').write_text(json.dumps(dict(time=time.time(), wait=time.time() + 9000, limits=[
            ['Session', 20, time.time() + 9000], ['Week', 47, time.time() + 400000]])))
        spots = s.tmp/'spots.json'
        shown = lambda: json.loads(spots.read_text())

        def shot(name, tall=0):
            if pictures:
                s.run('grim', '-g', f'0,0 1920x{tall or 60}', pictures/f'{name}.png')
        try:
            with s.up():
                s.msg('action', 'exec', f'env AWM_ROOT={s.root} SPOTS={spots} SPY={spy} PATH={spy}:/usr/bin:/bin {s.root}/launch --bar')
                until(spots.exists, 'the bar', 30)
                sock = next(s.rt.glob('asciiwm-canvas-*.bus'))
                bus = dict(DBUS_SESSION_BUS_ADDRESS=f'unix:path={sock}')
                with child(['/usr/bin/python3', s.root/'widgets/notices.py'], s.inner(**bus), log):
                    until(lambda: shown()['bell'], 'the bell finds the notification service')
                    time.sleep(2.5)
                    assert not shown()['open'], 'nothing happened yet'
                    shot('rest')
                    size = shown()['size']

                    def volume(level, muted=''):
                        (spy/'speaker').write_text(f'Volume: {level:.2f}{muted}')
                        with (spy/'events').open('a') as f:
                            f.write('x\n')

                    (spy/'song').touch()
                    until(lambda: 'song' in shown()['drops'], 'the song opens below the music')
                    time.sleep(.65)
                    shot('song', 140)
                    off, top, *_ = shown()['drops']['song']
                    assert abs(off) < 3 and top >= size[1], ('not below the music', shown()['drops'], size)
                    assert not shown()['middle'], 'the middle of the bar stays free'
                    until(lambda: 'song' not in shown()['drops'], 'the song closes', 6)
                    size = shown()['size']
                    begun = time.monotonic()
                    volume(.65)
                    until(lambda: (shown()['what'] or {}).get('kind') == 'meter', 'the island opens', 3)
                    print(f'island after {(time.monotonic() - begun)*1000:.0f} ms')
                    for n in range(8):
                        shot(f'volume-{n}')
                    time.sleep(.35)
                    shot('volume')
                    assert shown()['what']['value'] == '65', shown()
                    volume(.70)
                    until(lambda: abs(shown()['level'] - .70) < .01, 'the needle moves', 3)
                    assert shown()['size'] == size, ('the bar moved', size, shown()['size'])
                    volume(.70, ' [MUTED]')
                    until(lambda: (shown()['what'] or {}).get('glyph') == 'volume_off', 'muted', 3)
                    time.sleep(.5)
                    shot('muted')
                    until(lambda: not shown()['open'], 'the island closes', 4)
                    assert not shown()['ringing'], 'it still asks for frames'

                    note = lambda *a: sp.run(['notify-send', *a], env=dict(s.env, **bus), check=True, timeout=5)
                    note('-a', 'Discord', 'Mia', 'are you coming tonight?')
                    until(lambda: (shown()['what'] or {}).get('kind') == 'notice', 'a short one is told in the island', 4)
                    for n in range(6):
                        shot(f'notice-{n}')
                        time.sleep(.05)
                    time.sleep(.5)
                    shot('notice')
                    assert 'awm-notices' not in s.state()['layers'], 'one of the two is enough'
                    volume(.30)
                    until(lambda: shown()['what']['kind'] == 'meter', 'the volume goes first', 3)
                    until(lambda: (shown()['what'] or {}).get('kind') == 'notice', 'and the message comes back', 4)
                    until(lambda: not shown()['open'], 'the message closes', 9)
                    until(lambda: shown()['unread'] == '1', 'the bell counts it', 3)
                    note('-a', 'Backup', 'Backup finished', 'All of your files were copied to the second disk, and nothing had to be skipped on the way this time.')
                    until(lambda: 'awm-notices' in s.state()['layers'], 'a long one gets its card', 5)
                    assert not shown()['open']
                    shot('card', 260)
                    until(lambda: shown()['unread'] == '2', 'two', 3)
                    until(lambda: 'awm-notices' not in s.state()['layers'], 'the card goes', 14)

                    s.msg('action', 'exec', f'env AWM_ROOT={s.root} DBUS_SESSION_BUS_ADDRESS=unix:path={sock} {s.root}/awmw open inbox')
                    until(lambda: any(w['app_id'] == 'awm-inbox' for w in s.state()['windows']), 'the inbox', 12)
                    time.sleep(1)
                    shot('inbox', 1080)
                    until(lambda: shown()['unread'] == '', 'seen', 5)

                    call = lambda method, *a: s.run('gdbus', 'call', '-a', bus['DBUS_SESSION_BUS_ADDRESS'], '-d', 'io.github.euroysx.AsciiWm.Notices', '-o',
                                                    '/org/freedesktop/Notifications', '-m', 'io.github.euroysx.AsciiWm.Notices.' + method, *a)
                    call('Quiet', 'true')
                    until(lambda: shown()['quiet'], 'do not disturb', 3)
                    note('-a', 'Discord', 'Mia', 'hello?')
                    time.sleep(1)
                    assert not shown()['open'] and 'awm-notices' not in s.state()['layers'], 'quiet means quiet'
                    assert b'hello?' in call('List')
                    urgent = sp.run(['notify-send', '-p', '-u', 'critical', '-a', 'System', 'Battery nearly empty', 'Plug in the charger'],
                                    env=dict(s.env, **bus), check=True, timeout=5, capture_output=True, text=True).stdout.strip()
                    until(lambda: 'awm-notices' in s.state()['layers'], 'an urgent one still shows', 5)
                    shot('quiet', 260)
                    note('-r', urgent, '-a', 'System', 'Charging')
                    until(lambda: 'awm-notices' not in s.state()['layers'], 'the urgent one goes when it is no longer true', 5)
                    call('Quiet', 'false')
                    until(lambda: not shown()['quiet'], 'quiet ends', 3)
                    seen = sp.run(['gdbus', 'call', '-a', bus['DBUS_SESSION_BUS_ADDRESS'], '-d', 'org.freedesktop.Notifications', '-o',
                                   '/org/freedesktop/Notifications', '-m', 'io.github.euroysx.AsciiWm.Notices.List'], env=s.env, capture_output=True)
                    assert seen.returncode, 'an app that may only notify can read everything'

                    note('-a', 'Discord', 'Mia', 'first')
                    until(lambda: (shown()['what'] or {}).get('detail') == 'first', 'the first of two', 4)
                    note('-a', 'Discord', 'Mia', 'second')
                    until(lambda: 'awm-notices' in s.state()['layers'], 'the second gets a card, so both can be read', 5)
                    assert shown()['what']['detail'] == 'first', shown()['what']
                    until(lambda: 'awm-notices' not in s.state()['layers'] and not shown()['open'], 'both gone', 14)
                    s.msg('action', 'exec', 'foot --fullscreen sleep 7')
                    until(lambda: s.state()['fullscreen'], 'an app fills the screen', 8)
                    time.sleep(.5)
                    note('-a', 'Discord', 'Mia', 'over a film')
                    until(lambda: 'awm-notices' in s.state()['layers'], 'a card over the app that fills the screen', 5)
                    assert not shown()['open']
                    until(lambda: not s.state()['fullscreen'] and 'awm-notices' not in s.state()['layers'], 'back to the desktop', 16)

                    until(lambda: 'claude' in shown()['shown'], 'the Claude limits', 5)
                    until(lambda: not shown()['open'], 'closed', 9)
                    (spy/'listeners').write_text('[{"source": 1, "properties": {"application.name": "Discord"}}]')
                    with (spy/'events').open('a') as f:
                        f.write('mic\n')
                    until(lambda: 'privacy' in shown()['shown'], 'someone listens', 4)
                    time.sleep(.8)
                    shot('privacy')
                    (spy/'listeners').write_text('[]')
                    with (spy/'events').open('a') as f:
                        f.write('mic\n')
                    until(lambda: 'privacy' not in shown()['shown'], 'nobody listens', 4)
                    (spy/'stick').write_text('KINGSTON')
                    until(lambda: 'usb' in shown()['shown'], 'a stick', 4)
                    time.sleep(.8)
                    shot('usb')
                    until(lambda: not shown()['open'], 'closed again', 9)
                    (spy/'limit').touch()
                    until(lambda: 'timer' in shown()['drops'], 'the limit is told below its meter', 4)
                    time.sleep(.65)
                    shot('limit', 140)
                    off, top, *_ = shown()['drops']['timer']
                    assert top >= size[1] and abs(off) < 260, shown()['drops']
                    until(lambda: not shown()['drops'], 'and closes', 7)
                    card = lambda: next((w for w in s.state()['pinned'] if w['app_id'] == 'awm-claude'), None)
                    for zoom in ('1', '0.5'):
                        s.msg('zoom', zoom)
                        s.settle()
                        (spy/'press').touch()
                        until(card, 'the card, pinned', 12)
                        time.sleep(1.2)
                        shot('claude-' + zoom, 1080)
                        (x, y), (w, h) = card()['position'], card()['size']
                        want = min(shown()['meter'], 1920 - w/2 - 8) - 960
                        assert abs(x - want) < 4 and 50 < 540 - y - h/2 < 72, (zoom, card(), shown()['meter'])
                        until(lambda: shown()['lit'], 'the meter shows its card is open', 3)
                        s.msg('camera', '4000', '900')
                        s.settle()
                        assert card()['position'] == [x, y], 'it moved with the view'
                        (spy/'press').touch()
                        until(lambda: not card(), 'a second click closes it', 8)
                    s.msg('zoom', '1')

                    now = time.clock_gettime(time.CLOCK_BOOTTIME)
                    (s.rt/'awm').mkdir(exist_ok=True)
                    (s.rt/'awm/focus.json').write_text(json.dumps(dict(pid=1, mode='work', ends=now + 9)))
                    until(lambda: shown()['timer'].startswith('00:0'), 'the timer runs on the bar', 5)
                    shot('timer')
                    until(lambda: (shown()['what'] or {}).get('kind') == 'timer', 'time for a break', 14)
                    time.sleep(.9)
                    shot('break')
                    until(lambda: shown()['timer'] == '', 'the timer leaves', 3)
        except Exception:
            log.seek(0)
            text = log.read()
            print(*[t for t in text.split("\n") if "portal" not in t and "INFO" not in t and "pipewire" not in t][-70:], sep="\n")
            print(spots.read_text() if spots.exists() else 'no bar')
            raise
    print('Island: volume, mute, messages, the bell, do not disturb, the timer, Claude, the microphone and a USB drive OK')


if __name__ == '__main__':
    main()
