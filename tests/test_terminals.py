#!/usr/bin/python3
"""Light terminals: readable colours, only in our own terminals, and the old colours afterwards."""
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

REPO = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(REPO / 'lib'), str(REPO / 'lib/widgets')]
import awmlib as dl  # noqa: E402
import terminals  # noqa: E402


def contrast(a, b):
    high, low = sorted((dl.brightness(a), dl.brightness(b)), reverse=True)
    return (high + .05) / (low + .05)


class TerminalTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.proc = Path(folder.name)

    def process(self, pid, name, parent, tty=0, display=None):
        path = self.proc / str(pid)
        path.mkdir()
        (path / 'comm').write_text(name + '\n')
        (path / 'stat').write_text(f'{pid} ({name}) S {parent} {pid} {pid} {tty} {pid} 0 0')
        (path / 'environ').write_bytes(f'A=b\0WAYLAND_DISPLAY={display}\0'.encode() if display else b'')

    def test_every_colour_can_be_read(self):
        for colour in (terminals.TEXT, *terminals.COLOURS):
            self.assertGreaterEqual(contrast(colour, terminals.GROUND), 4.5, colour)
        for colour in terminals.COLOURS[1:7]:
            self.assertGreaterEqual(contrast(terminals.COLOURS[0], colour), 3, colour)

    def test_only_terminals_of_this_canvas(self):
        self.process(1, 'systemd', 0)
        for pid, name in ((10, 'foot'), (20, 'code'), (30, 'tmux: server'), (40, 'a) (b')):
            self.process(pid, name, 1)
        self.process(11, 'fish', 10, 136 << 8 | 3, 'wayland-1')
        self.process(12, 'fish', 10, 136 << 8 | 4, 'wayland-9')
        self.process(21, 'bash', 20, 136 << 8 | 5, 'wayland-1')
        self.process(31, 'fi)sh (x', 30, 137 << 8 | 2, 'wayland-1')
        self.process(41, 'sh', 40, 136 << 8 | 6, 'wayland-1')
        self.process(50, 'dolphin', 1)
        self.process(51, 'fish', 50, 136 << 8 | 7, 'wayland-1')
        with mock.patch.object(dl, 'is_session', lambda: False):
            self.assertEqual(sorted(terminals.ours('wayland-1', self.proc)), [3, 258])
        with mock.patch.object(dl, 'is_session', lambda: True):
            self.assertEqual(sorted(terminals.ours('wayland-1', self.proc)), [3, 7, 258])

    def test_the_dark_colours_of_a_shell_theme_come_back(self):
        with mock.patch.object(Path, 'home', lambda: self.proc):
            self.assertTrue(terminals.dark().endswith(b'\x1b]119\x1b\\'))
            file = self.proc / terminals.OWN[0]
            file.parent.mkdir(parents=True)
            file.write_bytes(b'theme')
            self.assertTrue(terminals.dark().endswith(b'theme'))


if __name__ == '__main__':
    unittest.main()
