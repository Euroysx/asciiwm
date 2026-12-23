#!/usr/bin/python3
"""Tour, signs, recorder and first run, on a private desktop. Usage: fly.py INFINITECASTLEVM"""
import json
import os
from pathlib import Path
import resource
import signal
import subprocess as sp
import sys
import tempfile
import time

from check import until
from rig import Stage, quiet_config


def sample(stage, seconds):
    out, end = [], time.monotonic() + seconds
    with sp.Popen([stage.root/'infinitecastlevm', 'msg', '--json', 'subscribe'], env=stage.env, stdout=sp.PIPE, text=True) as feed:
        killer = sp.Popen(['sleep', str(seconds)])
        while time.monotonic() < end:
            line = feed.stdout.readline()
            if not line or killer.poll() is not None:
                break
            st = json.loads(line).get('State')
            if st:
                out.append((time.monotonic(), *st['camera'], st['zoom']))
        feed.terminate()
        killer.kill()
    return out


def first_run(tmp, binary, log):
    """What a stranger sees: shipped config, nothing changed but Xwayland."""
    stage = Stage(tmp, binary, log)
    stage.install(lambda t: t.replace('[xwayland]\nenabled = true', '[xwayland]\nenabled = false'))
    with stage.up():
        until(lambda: 'castlevm-bar' in stage.state()['layers'], 'bar on first run', 15)
        until(lambda: any(n in ('castle-torii',) for n in stage.state()['layers']), 'moving background on first run', 15)
        until(lambda: 'castlevm-dock' in stage.state()['layers'], 'dock on first run', 15)
        until(lambda: any(w['app_id'] == 'castle-guide' for w in stage.state()['windows']), 'guide on first run', 15)
        time.sleep(1)  # let them finish drawing before the canvas closes
    print('First run: bar, dock, guide and moving background OK')


def features(tmp, binary, log):
    stage = Stage(tmp, binary, log)
    stage.install(quiet_config)
    with stage.up() as castle:
        spots = [(0, 0), (3000, 400), (-2600, -1800), (1200, -2600)]
        for i, (x, y) in enumerate(spots):
            wid = stage.open(f'foot -a demo -T Demo-{i} -w 640x400 sleep 600', 'demo')
            stage.msg('move', '--id', str(wid), str(x), str(y))
        stage.msg('camera', '0', '0')
        stage.msg('zoom', '1')
        home = stage.settle()

        # the canvas runs ahead of its apps, and they do not inherit that
        if resource.getrlimit(resource.RLIMIT_NICE)[0] >= 28:
            app = next(w['pid'] for w in home['windows'] if w['app_id'] == 'demo')
            until(lambda: os.getpriority(os.PRIO_PROCESS, castle.pid) == -8, 'the canvas gets its head start')
            assert os.getpriority(os.PRIO_PROCESS, app) > -8, 'an app inherited the head start'
            print('Priority: canvas ahead, apps normal OK')

        # a tour visits every window and comes home without touching them
        before = {w['id']: (w['position'], w['size'], w['is_focused']) for w in home['windows']}
        tour = sp.Popen([stage.root/'castle', 'tour', '--hold', '.3', '--speed', '1.6'], env=stage.env,
                        stdout=log, stderr=log)
        seen, zooms = set(), []
        while tour.poll() is None:
            st = stage.state()
            zooms.append(st['zoom'])
            for w in st['windows']:
                if all(abs(a-b) < 3 for a, b in zip(st['camera'], w['position'])) and st['zoom'] > .9:
                    seen.add(w['id'])
            time.sleep(.02)
        st = stage.settle()
        assert tour.returncode == 0 and len(seen) == 4, ('tour skipped a window', seen)
        assert min(zooms) < .4, 'flights never pulled back'
        assert max(map(abs, st['camera'])) < 1 and abs(st['zoom']-1) < .005, ('tour did not come home', st['camera'])
        after = {w['id']: (w['position'], w['size'], w['is_focused']) for w in st['windows']}
        assert before == after, ('the tour changed a window', before, after)
        print('Tour: every window visited, home again, windows untouched OK')

        # moving the view yourself ends it, and running it twice stops it
        for end in ('hand', 'again', 'stop'):
            tour = sp.Popen([stage.root/'castle', 'tour', '--loop'], env=stage.env, stdout=log, stderr=log)
            until(lambda: abs(stage.state()['zoom']-1) > .1, 'tour takes off')
            if end == 'hand':
                stage.msg('camera', '500', '9000')
            else:
                stage.castle(*(['tour'] if end == 'again' else ['tour', 'stop']))
            tour.wait(5)
            here = stage.settle()['camera']
            time.sleep(.5)
            assert stage.state()['camera'] == here, 'the view kept moving after ' + end
            stage.msg('camera', '0', '0')
            stage.msg('zoom', '1')
            stage.settle()
        print('Tour: your hand, a second press and stop all end it OK')

        # signs
        def signs():
            return {w['title'].removeprefix('Castle sign · '): w for w in stage.state()['windows'] if w['app_id'] == 'castle-sign'}
        stage.castle('sign', 'HOME BASE')
        until(lambda: 'HOME BASE' in signs(), 'sign maps', 12)
        until(lambda: signs()['HOME BASE']['position'][1] > 200, 'sign sits above the window')
        assert signs()['HOME BASE']['is_widget']
        stage.msg('camera', '3000', '400')
        stage.settle()
        stage.castle('sign', 'EAST', '--size', '120')
        until(lambda: len(signs()) == 2, 'second sign')
        until(lambda: abs(signs()['EAST']['position'][0]-3000) < 2, 'second sign placed')
        store = stage.home/'.local/state/castle/signs.json'
        time.sleep(1.8)
        stage.msg('move', '--id', str(signs()['EAST']['id']), '3100', '900')
        until(lambda: any(s['x'] == 3100 and s['y'] == 900 for s in json.loads(store.read_text())), 'dragged sign remembered')
        pids = [w['pid'] for w in signs().values()]
        assert len(set(pids)) == 1, 'one process should show all signs'
        sp.run(['kill', str(pids[0])], check=True)
        until(lambda: not signs(), 'signs close')
        stage.castle('sign', '--restore')
        until(lambda: len(signs()) == 2 and [round(v) for v in signs()['EAST']['position']] == [3100, 900], 'signs return', 12)
        route = stage.castle('tour', 'signs', '--dry').stdout.splitlines()
        assert len(route) == 2 and 'HOME BASE' in ' '.join(route), route
        stage.castle('sign', 'go', 'EAST')
        st = stage.settle()
        assert abs(st['camera'][0]-3050) < 200 and st['zoom'] < 1, ('sign go', st['camera'], st['zoom'])
        stage.castle('sign', 'rm', 'EAST')
        until(lambda: list(signs()) == ['HOME BASE'], 'one sign removed')
        stage.castle('sign', 'rm', 'all')
        until(lambda: not signs(), 'all signs removed')
        print('Signs: place, drag, restore, fly to, tour stops and remove OK')

        # recorder
        for name in ('film.mp4', 'film.gif'):
            film = tmp/name
            job = sp.Popen([stage.root/'castle', 'record', film, '--fps', '12', '--width', '480'], env=stage.env,
                           stdout=log, stderr=log)
            time.sleep(1.2)
            stage.msg('zoom', '0.3')
            time.sleep(1.5)
            stage.castle('record')
            assert job.wait(30) == 0
            probe = json.loads(sp.check_output(['ffprobe', '-v', 'error', '-show_streams', '-show_format', '-of', 'json', film]))
            assert probe['streams'][0]['width'] == 480 and float(probe['format']['duration']) > 1.5, probe
            assert not list(tmp.glob('.castle-*')), 'temporary film left behind'
            stage.msg('zoom', '1')
        print('Recorder: mp4 and gif, stop by second run OK')


def main():
    binary = Path(sys.argv[1]).resolve()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    for part in (first_run, features):
        with tempfile.TemporaryDirectory(prefix='castle-fly.', ignore_cleanup_errors=True) as tmp:
            log = (Path(tmp)/'log').open('w+')
            try:
                part(Path(tmp), binary, log)
            except BaseException:
                log.seek(0)
                print(log.read()[-6000:], file=sys.stderr)
                raise


if __name__ == '__main__':
    main()
