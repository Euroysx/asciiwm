#!/usr/bin/python3
"""awm record: film the canvas to a video or a GIF.

  awm record               start; run it again to stop and save
  awm record demo.gif      the file name picks the format: .mp4 or .gif
  awm record --seconds 10  stop by itself
  awm record --tour        film one `awm tour`, then stop
  awm record --fps 30 --width 1280

Only the canvas is filmed, never the desktop around it, and there is no sound.
Files go to a private AsciiWm folder in your videos unless you name one.
Needs grim and ffmpeg.
"""
import argparse
import fcntl
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess as sp
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import awmlib as dl  # noqa: E402


def videos_dir():
    try:
        out = sp.run(['xdg-user-dir', 'VIDEOS'], capture_output=True, text=True, timeout=3).stdout.strip()
    except (OSError, sp.TimeoutExpired):
        out = ''
    base = Path(out) if out and Path(out) != Path.home() else Path.home() / 'Videos'
    return base / 'AsciiWm'


def read_ppm(data):
    """(width, height, pixels) of one binary PPM."""
    head = re.match(rb'P6\s+(\d+)\s+(\d+)\s+255\s', data)
    if not head:
        raise ValueError('not a PPM frame')
    w, h = int(head[1]), int(head[2])
    pixels = memoryview(data)[head.end():]
    if len(pixels) != w * h * 3:
        raise ValueError('short frame')
    return w, h, pixels


def due(started, now, fps):
    """How many frames a film of this age has: a slow grab repeats a frame, never slows time."""
    return int((now - started) * fps) + 1


CODERS = {'libx264': ['-preset', 'veryfast', '-crf', '20'], 'libopenh264': ['-b:v', '12M'], 'mpeg4': ['-q:v', '3']}


def coder_name():
    """The best encoder that really works here: some distributions ship ffmpeg without x264."""
    for name in CODERS:
        try:
            if sp.run(['ffmpeg', '-v', 'quiet', '-f', 'lavfi', '-i', 'color=s=128x128:r=30', '-frames:v', '2', '-c:v', name,
                       '-pix_fmt', 'yuv420p', '-f', 'null', '-'], stdin=sp.DEVNULL, timeout=10, check=False).returncode == 0:
                return name
        except (OSError, sp.TimeoutExpired):
            pass
    return 'mpeg4'


def video_args(size, fps, width, target, coder='libx264'):
    even = f'scale={width or "trunc(iw/2)*2"}:-2:flags=lanczos' if width else 'scale=trunc(iw/2)*2:trunc(ih/2)*2'
    return ['ffmpeg', '-v', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', f'{size[0]}x{size[1]}',
            '-r', str(fps), '-i', '-', '-vf', even, '-c:v', coder, *CODERS[coder],
            '-pix_fmt', 'yuv420p', '-movflags', '+faststart', str(target)]


def gif_args(source, fps, width, target):
    size = f'scale={width}:-2:flags=lanczos,' if width else ''
    return ['ffmpeg', '-v', 'error', '-y', '-i', str(source), '-filter_complex',
            f'[0:v]fps={fps},{size}split[a][b];[a]palettegen=stats_mode=diff[p];'
            '[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle', str(target)]


def lock_path():
    path = dl.runtime() / 'awm'
    path.mkdir(mode=0o700, parents=True, exist_ok=True)
    return path / 'record.lock'


def stop_running():
    with lock_path().open('a+') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return False
        except OSError:
            lock.seek(0)
            pid = lock.read().strip()
            if pid.isdecimal():
                os.kill(int(pid), signal.SIGTERM)
            return True


def notify(text):
    if shutil.which('notify-send'):
        sp.run(['notify-send', '-a', 'AsciiWm', 'AsciiWm', dl.say(text)], timeout=3, check=False, stderr=sp.DEVNULL)


def film(target, env, fps, width, over):
    """Write frames until `over(seconds)`. Returns (frames written, frames grabbed)."""
    where = dl.one_screen()

    def grab():
        return read_ppm(sp.run(['grim', *where, '-c', '-t', 'ppm', '-'], env=env, stdout=sp.PIPE,
                               check=True, timeout=10).stdout)
    w, h, pixels = grab()
    coder = sp.Popen(video_args((w, h), fps, width, target, coder_name()), stdin=sp.PIPE, start_new_session=True)
    started, written, grabbed = time.monotonic(), 0, 1
    try:
        while True:
            now = time.monotonic()
            while written < due(started, now, fps):
                coder.stdin.write(pixels)
                written += 1
            if over(now - started):
                break
            time.sleep(max(0, started + written / fps - time.monotonic()))
            nw, nh, fresh = grab()
            if (nw, nh) != (w, h):
                print('the canvas changed size; the film ends here', file=sys.stderr)
                break
            pixels, grabbed = fresh, grabbed + 1
    except sp.SubprocessError:
        print('the canvas closed; the film ends here', file=sys.stderr)
    finally:
        coder.stdin.close()
        code = coder.wait()
    if code:
        raise OSError('ffmpeg could not write the film')
    return written, grabbed


def main(argv):
    ap = argparse.ArgumentParser(prog='awm record', description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('file', nargs='?', type=Path)
    ap.add_argument('--gif', action='store_true')
    ap.add_argument('--fps', type=int, default=30)
    ap.add_argument('--width', type=int, default=0)
    ap.add_argument('--seconds', type=float, default=0)
    ap.add_argument('--tour', action='store_true')
    args = ap.parse_args(argv)
    if not 1 <= args.fps <= 60 or not (args.width == 0 or 160 <= args.width <= 7680) or args.seconds < 0:
        ap.error('--fps takes 1 to 60, --width 160 to 7680')
    if args.file and args.file.suffix.lower() not in ('.mp4', '.gif'):
        ap.error('name the film .mp4 or .gif')
    if stop_running():
        print('recording stopped')
        return 0
    missing = [t for t in ('grim', 'ffmpeg') if not shutil.which(t)]
    if missing:
        print('install ' + ' and '.join(missing) + ' to record', file=sys.stderr)
        return 1
    display = dl.display_name()
    if not dl.state() or not display:
        print('canvas is not running', file=sys.stderr)
        return 1
    gif = args.gif or bool(args.file and args.file.suffix.lower() == '.gif')
    if args.file:
        target = args.file.expanduser().absolute()
    else:
        folder = videos_dir()
        folder.mkdir(mode=0o700, parents=True, exist_ok=True)
        target = folder / time.strftime('awm-%Y%m%d-%H%M%S' + ('.gif' if gif else '.mp4'))
    if not target.parent.is_dir():
        print('no such folder:', target.parent, file=sys.stderr)
        return 1

    ended = []
    signal.signal(signal.SIGTERM, lambda *_: ended.append(1))
    signal.signal(signal.SIGINT, lambda *_: ended.append(1))
    with lock_path().open('a+') as lock, tempfile.TemporaryDirectory(prefix='.awm-', dir=target.parent) as tmp:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            return 0
        lock.truncate(0)
        lock.write(str(os.getpid()))
        lock.flush()
        tour = None
        if args.tour:
            tour = sp.Popen([sys.executable, Path(__file__).with_name('tour.py')], stdout=sp.DEVNULL)
        print(f'recording {target}\nrun `awm record` again to stop', flush=True)
        env = dict(dl.canvas_env(), WAYLAND_DISPLAY=display)

        def over(seconds):
            return bool(ended or (args.seconds and seconds >= args.seconds) or (tour and tour.poll() is not None))
        raw = Path(tmp) / 'film.mp4'
        try:
            written, grabbed = film(raw, env, args.fps, 0 if gif else args.width, over)
            made = raw
            if gif:
                made = Path(tmp) / 'film.gif'
                sp.run(gif_args(raw, min(args.fps, 25), args.width or 960, made), check=True)
            os.replace(made, target)
        except (OSError, ValueError, sp.SubprocessError) as exc:
            print('recording failed:', exc, file=sys.stderr)
            notify('Recording failed. `awm record` in a terminal says why.')
            return 1
        finally:
            if tour and tour.poll() is None:
                tour.terminate()
                tour.wait()
    size = target.stat().st_size / 1e6
    print(f'saved {target} ({written / args.fps:.1f}s, {size:.1f} MB, {grabbed / max(1, written):.0%} of frames fresh)')
    notify(f'Saved {target.name}')
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
