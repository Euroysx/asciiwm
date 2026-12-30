#!/usr/bin/python3
"""Light mode in terminals: the open ones change at once and new ones follow, whichever program draws them."""
import os
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT)]
import awmlib as dl  # noqa: E402

GROUND, TEXT = '#f7f8fb', '#1c2333'
COLOURS = ('#0c0f16', '#c8202f', '#1a7a3e', '#8f6200', '#2563c9', '#8a3fc0', '#0f7583', '#677084',
           '#687082', '#d01c3f', '#157c46', '#956000', '#3060d8', '#9a35b8', '#08768c', '#4d566b')
PROGRAMS = {'foot', 'kitty', 'alacritty', 'ghostty', 'wezterm-gui', 'konsole', 'yakuake', 'gnome-terminal-', 'ptyxis-agent', 'kgx',
            'kgx-agent', 'xterm', 'urxvt', 'st', 'xfce4-terminal', 'mate-terminal', 'lxterminal', 'qterminal', 'tilix', 'terminator',
            'cosmic-term', 'rio', 'contour', 'tmux: server', 'screen', 'zellij'}
PANELS = {'dolphin', 'kate', 'kdevelop'}
OWN = '.local/state/quickshell/user/generated/terminal/sequences.txt', '.cache/wal/sequences'
AGAIN = 60, 200, 500, 1000, 2000, 4000, 8000


def osc(*parts):
    return '\x1b]' + ';'.join(map(str, parts)) + '\x1b\\'


def bright():
    return (''.join(osc(4, i, c) for i, c in enumerate(COLOURS)) + osc(10, TEXT) + osc(11, GROUND) + osc(12, TEXT) +
            osc(17, '#c9d6f2') + osc(19, TEXT)).encode()


def dark():
    """Back to what the terminal is set up with, then the colours a shell theme gives every terminal, if there is one."""
    out = ''.join(osc(n) for n in (104, 110, 111, 112, 117, 119)).encode()
    for name in OWN:
        try:
            return out + (Path.home() / name).read_bytes()[:8192]
        except OSError:
            continue
    return out


def leaders(proc=Path('/proc')):
    """{terminal number: (its first process, the program that draws it)}"""
    found = {}
    for path in proc.glob('[0-9]*'):
        try:
            rest = (path / 'stat').read_text().rpartition(')')[2].split()
            parent, session, tty = int(rest[1]), int(rest[3]), int(rest[4])
            major, minor = tty >> 8 & 0xfff, tty & 0xff | tty >> 12 & 0xfff00
            if session == int(path.name) and 136 <= major <= 143:
                found[(major - 136) * 256 + minor] = int(path.name), (proc / str(parent) / 'comm').read_text().strip()
        except (OSError, ValueError, IndexError):
            continue
    return found


def ours(display, proc=Path('/proc')):
    """The terminals in this AsciiWm. Those inside other apps belong to the app, and KDE's follow where KDE apps do."""
    wanted, found = f'WAYLAND_DISPLAY={display}'.encode(), []
    programs = PROGRAMS | PANELS if dl.is_session() else PROGRAMS
    for number, (pid, program) in leaders(proc).items():
        try:
            if program in programs and wanted in (proc / str(pid) / 'environ').read_bytes().split(b'\0'):
                found.append(number)
        except OSError:
            continue
    return found


def paint(numbers=None, only_light=False):
    light = dl.light(True)
    display = dl.display_name()
    if not display or only_light and not light:
        return
    words = bright() if light else dark()
    for number in ours(display):
        if numbers is not None and number not in numbers:
            continue
        try:
            fd = os.open(f'/dev/pts/{number}', os.O_WRONLY | os.O_NOCTTY | os.O_NONBLOCK | os.O_CLOEXEC)
        except OSError:
            continue
        try:
            os.write(fd, words)
        except OSError:
            pass
        finally:
            os.close(fd)


def follow():
    """Paint what is open, and each new terminal until its shell has said its own colours."""
    from gi.repository import Gio, GLib

    def opened(_watch, file, _other, event):
        name = file.get_basename()
        if event == Gio.FileMonitorEvent.CREATED and name.isdigit() and dl.light():
            for wait in AGAIN:
                GLib.timeout_add(wait, lambda: paint({int(name)}, True) or False)
    watch = Gio.File.new_for_path('/dev/pts').monitor_directory(Gio.FileMonitorFlags.NONE, None)
    watch.connect('changed', opened)
    paint(only_light=True)
    return watch


if __name__ == '__main__':
    paint()
