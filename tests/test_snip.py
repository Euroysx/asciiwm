"""No real compositor, clipboard, screenshots, input devices or user files."""
import io
import os
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from contextlib import redirect_stdout, redirect_stderr
from unittest.mock import patch

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'lib'))
import snip


class Geometry(unittest.TestCase):
    def test_reverse_and_scaled(self):
        self.assertEqual(snip.bounds((610, 496), (250, 200), (1440, 900), (1440, 900)),
                         (250, 200, 360, 296))
        self.assertEqual(snip.bounds((1, 2), (35, 31), (100, 75), (200, 150)),
                         (2, 4, 68, 58))

    def test_clipping(self):
        self.assertEqual(snip.bounds((-9, 200), (100, -30), (99, 80), (99, 80)), (0, 0, 99, 80))
        self.assertEqual(snip.bounds((9, 9), (9, 9), (100, 100), (100, 100)), (9, 9, 0, 0))

    def test_region(self):
        self.assertEqual(snip.region('20,10 80x90', (100, 100)), (20, 10, 80, 90))
        for bad in ['10,10 91x4', '10,10 30x0', '-1,10 10x10', '0,0 2x2 -o x', 'x', '']:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                snip.region(bad, (100, 100))

    def test_output_origin_and_scaling(self):
        delta = runpy.run_path(str(REPO / 'bin/awm'))['pointer_delta']
        self.assertEqual(delta((310, 244), (0, 44), (1440, 900), (1440, 900), (310, 200)), (0, 0))
        self.assertEqual(delta((-500, 120), (-600, 20), (600, 450), (1200, 900), (201, 198)), (1, -2))
        self.assertIsNone(delta((80, 10), (0, 44), (800, 600), (800, 600), (80, 10)))

    def test_crop_pixels(self):
        try:
            import cairo
        except ImportError:
            self.skipTest('python-cairo not installed')
        frame = cairo.ImageSurface(cairo.FORMAT_RGB24, 90, 60)
        ctx = cairo.Context(frame)
        ctx.set_source_rgb(1, .5, .25)
        ctx.rectangle(22, 11, 18, 33)
        ctx.fill()
        buf = io.BytesIO()
        frame.write_to_png(buf)
        result = cairo.ImageSurface.create_from_png(io.BytesIO(snip.crop(buf.getvalue(), '22,11 18x33')))
        self.assertEqual((result.get_width(), result.get_height()), (18, 33))
        first = bytes(frame.get_data()[(11*90+22)*4:][:4])
        self.assertEqual(bytes(result.get_data()), first * 18 * 33)


class Capture(unittest.TestCase):
    def test_env(self):
        with patch.dict(os.environ, {'WAYLAND_SOCKET': '42', 'DISPLAY': ':5', 'LD_PRELOAD': 'fixture'}):
            env = snip.display_env('wayland-7')
            self.assertEqual(env['WAYLAND_DISPLAY'], 'wayland-7')
            self.assertFalse({'WAYLAND_SOCKET', 'DISPLAY', 'LD_PRELOAD'} & env.keys())

    def test_private_replace(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'file.png'
            other = Path(tmp)/'other'
            other.write_bytes(b'do not overwrite')
            path.symlink_to(other)
            snip.save(b'new', path)
            self.assertEqual(other.read_bytes(), b'do not overwrite')
            self.assertEqual(path.read_bytes(), b'new')
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)

    def test_missing_socket_never_reads_host(self):
        with patch.object(snip.dl, 'ipc_socket', return_value=None), patch.object(snip.sp, 'run') as run:
            with self.assertRaises(RuntimeError):
                snip.main(['shot'])
            run.assert_not_called()

    def test_cancel_and_partial_copy(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(snip.dl, 'runtime', return_value=Path(tmp)), \
                patch.object(snip.dl, 'ipc_socket', return_value='ipc-wayland-8.sock'), \
                patch.object(snip.dl, '_peer_pid', return_value=123), \
                patch.object(Path, 'resolve', return_value=snip.ROOT/'asciiwm'), \
                patch.object(snip, 'capture', return_value=b'frame'), \
                patch.object(snip, 'choose', return_value=''), \
                patch.object(snip, 'parent_display', return_value='wayland-7'), \
                patch.object(snip, 'copy', side_effect=[True, False]) as copy, \
                redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            path = Path(tmp)/'selected.png'
            self.assertEqual(snip.main(['snip', '--quiet', str(path)]), 0)
            copy.assert_not_called()
            self.assertFalse(path.exists())
            self.assertEqual(snip.main(['shot', '--quiet', '--copy', str(path)]), 1)
            self.assertEqual(path.read_bytes(), b'frame')
            self.assertEqual([c.args[1] for c in copy.call_args_list], ['wayland-8', 'wayland-7'])

    def test_screenshot_scale_is_zoom(self):
        with patch.object(snip.sp, 'run') as run:
            run.return_value.returncode = 0
            run.return_value.stdout = b'0.03'
            with self.assertRaises(RuntimeError):
                snip.capture('test.sock', False)  # invalid PNG must be rejected
            self.assertEqual(run.call_args.args[0][2:], ['screenshot', '--scale', '0.03', '-o', '-'])

    def test_the_view_is_taken_as_seen_and_a_window_on_its_own(self):
        png = b'\x89PNG\r\n\x1a\n..IEND\xaeB`\x82'
        with patch.object(snip.sp, 'run') as run:
            run.return_value.returncode, run.return_value.stdout = 0, png
            self.assertEqual(snip.capture('test.sock', False, 'wayland-8'), png)
            self.assertEqual(run.call_args.args[0], ['grim', '-'])
            self.assertEqual(run.call_args.kwargs['env']['WAYLAND_DISPLAY'], 'wayland-8')
            snip.capture('test.sock', True, 'wayland-8')
            self.assertEqual(run.call_args.args[0][2:], ['screenshot', 'window', '-o', '-'])
        with patch.object(snip.sp, 'run', side_effect=FileNotFoundError):
            self.assertIsNone(snip.screen('wayland-8'))  # no grim: the compositor's own picture
