import argparse
from io import BytesIO
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess as sp
import tempfile
import time

from PIL import Image, ImageChops
from rig import Stage, until


def picture(stage):
    image = Image.open(BytesIO(stage.run('grim', '-'))).convert('RGB')
    image.thumbnail((400, 250))
    return image


def playback(stage, fullscreen):
    time.sleep(2)
    first = picture(stage)
    time.sleep(2)
    second = picture(stage)
    state = stage.state()
    if bool(state['fullscreen']) != fullscreen or not (fullscreen or any(w['app_id'] == 'vlc' for w in state['windows'])):
        raise RuntimeError('VLC disappeared or left fullscreen unexpectedly')
    red, green, blue = second.split()
    for channel in (red, blue):
        if sum(ImageChops.subtract(channel, green).histogram()[140:]) < 500:
            raise RuntimeError('Missing video test bars')
    changed = sum(ImageChops.difference(first, second).convert('L').histogram()[25:])
    if changed < 800:
        raise RuntimeError('The video stopped moving')
    print('Fullscreen' if fullscreen else 'Window', changed, 'pixels changed')


def run(tmp, binary, bridge, vlc):
    clip = tmp/'video.mp4'
    sp.run(['ffmpeg', '-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=size=640x360:rate=24',
            '-t', '40', '-c:v', 'libx264', '-preset', 'ultrafast', clip], check=True)
    with (tmp/'log').open('w') as log:
        stage = Stage(tmp, binary, log, size=(1280, 800))
        if 'VLC_PLUGIN_PATH' in os.environ:
            stage.env['VLC_PLUGIN_PATH'] = os.environ['VLC_PLUGIN_PATH']
        (stage.root/'xwayland-satellite').symlink_to(bridge)
        stage.install(lambda t: re.sub(r'(?ms)^autostart = \[.*?\]$', 'autostart = []', t))
        with stage.up():
            command = shlex.join([str(stage.root/'launch'), vlc, '--no-qt-privacy-ask', '--no-one-instance', str(clip)])
            stage.open(command, 'vlc')
            playback(stage, False)
            for active in (True, False):
                stage.msg('action', 'toggle-fullscreen')
                until(lambda: bool(stage.state()['fullscreen']) == active, 'VLC fullscreen change')
                playback(stage, active)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description='Check real VLC playback with ffmpeg, Pillow, grim and headless Sway')
    parser.add_argument('binary', type=Path)
    parser.add_argument('--bridge', type=Path)
    args = parser.parse_args()
    bridge = args.bridge or args.binary.parent/'xwayland-satellite'
    vlc = shutil.which('vlc')
    if not vlc or not bridge.is_file():
        parser.error('Install VLC and supply xwayland-satellite beside the binary or via --bridge')
    with tempfile.TemporaryDirectory() as folder:
        run(Path(folder), args.binary.resolve(), bridge.resolve(), vlc)
