#!/usr/bin/python3
"""Mouse pointers: the files, what they contain, and finding installed ones."""
import importlib.util
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / 'lib'))
import pointers  # noqa: E402
import render_config  # noqa: E402

CAIRO = importlib.util.find_spec('cairo')
CSS = """default context-menu help pointer progress wait cell crosshair text vertical-text alias copy move no-drop
not-allowed grab grabbing e-resize n-resize ne-resize nw-resize s-resize se-resize sw-resize w-resize ew-resize
ns-resize nesw-resize nwse-resize col-resize row-resize all-scroll zoom-in zoom-out""".split()


class Files(unittest.TestCase):
    def test_what_is_packed_is_read_back(self):
        small, big = (1, 2, 0, 1, b'abcdefgh'), (2, 1, 1, 0, b'ABCDEFGH')
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'x'
            path.write_bytes(pointers.pack([(24, 0, small), (48, 50, big), (48, 60, big)]))
            self.assertEqual(pointers.read(path, 20), [(1, 2, 0, 1, 0, b'abcdefgh')])
            self.assertEqual([f[4] for f in pointers.read(path, 64)], [50, 60])

    def test_broken_files_are_no_pictures(self):
        whole = pointers.pack([(24, 0, (2, 2, 0, 0, b'x' * 16))])
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'x'
            for bad in (b'', b'Xcur', b'nope' + whole[4:], whole[:-1], whole[:30], pointers.pack([])):
                path.write_bytes(bad)
                self.assertEqual(pointers.read(path, 24), [])
            self.assertEqual(pointers.read(Path(tmp) / 'missing', 24), [])


@unittest.skipUnless(CAIRO, 'needs pycairo')
class Themes(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.tmp.name)
        pointers.write(cls.root / 'icons')

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_every_theme_has_every_shape(self):
        for style in pointers.STYLES:
            for shape in CSS + ['left_ptr', 'hand2', 'xterm', 'watch', 'fleur']:
                path = self.root / 'icons' / (pointers.PREFIX + style) / 'cursors' / shape
                self.assertTrue(path.is_file(), (style, shape))

    def test_every_picture_shows_something_and_points_inside_itself(self):
        for path in (self.root / 'icons').glob('*/cursors/*'):
            for size in pointers.SIZES:
                got = pointers.read(path, size)
                self.assertTrue(got, path)
                for w, h, x, y, _delay, pixels in got:
                    self.assertTrue(0 <= x < w and 0 <= y < h, path)
                    self.assertTrue(any(pixels), path)
                    self.assertLessEqual(max(w, h), size * 2.2, path)

    def test_every_style_is_described_and_looks_different(self):
        self.assertEqual(set(pointers.ARROWS), set(pointers.STYLES))
        for style, tints in pointers.TINTS.items():
            ink = {ch for rows, _, _ in pointers.frames(style, 'default') for row in rows for ch in row}
            self.assertLessEqual(set(tints), ink, style)
        looks = {pointers.read(self.root / 'icons' / (pointers.PREFIX + s) / 'cursors/default', 32)[0][5]
                 for s in pointers.STYLES}
        self.assertEqual(len(looks), len(pointers.STYLES))

    def test_only_busy_and_live_defaults_move(self):
        for path in (self.root / 'icons').glob('*/cursors/*'):
            shape = path.resolve().name
            style = path.parents[1].name.removeprefix(pointers.PREFIX)
            moving = len(pointers.read(path, 32)) > 1
            expected = shape in ('wait', 'progress') or (shape == 'default' and style in pointers.LIVE)
            self.assertEqual(moving, expected, path)

    def test_live_loops_hold_the_click_point(self):
        self.assertLessEqual(set(pointers.LIVE), set(pointers.STYLES))
        for style, (delay, pictures) in pointers.LIVE.items():
            path = self.root / 'icons' / (pointers.PREFIX + style) / 'cursors/default'
            self.assertGreater(delay, 0)
            for size in pointers.SIZES:
                frames = pointers.read(path, size)
                self.assertEqual(len(frames), len(pictures), (style, size))
                self.assertEqual(len({f[:4] for f in frames}), 1, (style, size))
                self.assertGreater(len({f[-1] for f in frames}), 1, (style, size))
                for w, h, x, y, ms, pixels in frames:
                    self.assertEqual(ms, delay)
                    self.assertGreater(pixels[(y*w+x)*4+3], 0, (style, size))

    def test_writing_again_replaces_ours_and_nothing_else(self):
        with tempfile.TemporaryDirectory() as tmp:
            theirs = Path(tmp) / (pointers.PREFIX + 'arrow')
            theirs.mkdir()
            (theirs / 'mine').write_text('keep')
            with self.assertRaises(SystemExit):
                pointers.write(tmp)
            self.assertEqual((theirs / 'mine').read_text(), 'keep')
        pointers.write(self.root / 'icons')
        self.assertEqual(sorted(p.name for p in (self.root / 'icons').iterdir()),
                         sorted(pointers.PREFIX + s for s in pointers.STYLES))

    def test_ours_come_first_and_inherited_shapes_are_found(self):
        with tempfile.TemporaryDirectory() as tmp:
            for name, theme, shapes in (('zed', 'Name=Alpha\nInherits=base', ['left_ptr']), ('base', 'Name=Base', ['xterm']),
                                        ('icons-only', 'Name=No pointers', [])):
                (Path(tmp) / name / 'cursors').mkdir(parents=True)
                (Path(tmp) / name / 'index.theme').write_text('[Icon Theme]\n' + theme + '\n')
                for shape in shapes:
                    (Path(tmp) / name / 'cursors' / shape).write_bytes(b'')
            with mock.patch.dict(os.environ, XCURSOR_PATH=tmp):
                found = pointers.themes(self.root)
                self.assertEqual(list(found), [pointers.PREFIX + s for s in pointers.STYLES] + ['zed'])
                self.assertEqual(found['zed'], 'Alpha')
                self.assertEqual(pointers.find('zed', 'text'), Path(tmp) / 'base/cursors/xterm')
                self.assertIsNone(pointers.find('zed', 'grab'))


class Kept(unittest.TestCase):
    def test_an_update_keeps_the_chosen_pointer(self):
        new = '[cursor]\ntheme = "asciiwm-arrow"\nsize = 32\n'
        old = '[cursor]\ntheme = "Adwaita"\nsize = 48\n'
        self.assertEqual(render_config.keep_values(new, old), old)
        self.assertEqual(render_config.keep_values(new, '[xwayland]\nenabled = true\n'), new)


if __name__ == '__main__':
    unittest.main()
