from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'lib'))
from widgets import gadgets as g
import awmlib as dl


class Gadgets(unittest.TestCase):
    def test_clipboard(self):
        with patch.object(g, 'history_file', return_value=Path(__file__)), patch.object(g, 'cmd', return_value='5\tSome text\n7\t[[ binary data 112 B png 60x60 ]]\nnoise'):
            self.assertEqual(list(g.clipboard_entries()), ['5', '7'])
        with patch.object(g.sp, 'check_output', return_value=b'Hello\n') as decode:
            self.assertIsNone(g.decode('-1'))
            decode.assert_not_called()
            self.assertEqual(g.decode('5'), ('text/plain;charset=utf-8', b'Hello\n'))
            decode.return_value = b'\x89PNG\r\n\x1a\n'
            self.assertEqual(g.decode('7')[0], 'image/png')

    def test_clipboard_history_file(self):
        import os
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            with patch.dict(os.environ, XDG_CONFIG_HOME=tmp, XDG_CACHE_HOME=tmp + '/cache'):
                os.environ.pop('CLIPHIST_DB_PATH', None)
                self.assertEqual(g.history_file(), Path(tmp, 'cache/cliphist/db'))
                with patch.object(g.shutil, 'which', return_value='/usr/bin/cliphist'):
                    self.assertEqual(g.clipboard_entries(), {})
                Path(tmp, 'cliphist').mkdir()
                Path(tmp, 'cliphist/config').write_text('max-items 5\ndb-path /somewhere/my db\n')
                self.assertEqual(g.history_file(), Path('/somewhere/my db'))
                os.environ['CLIPHIST_DB_PATH'] = '/else'
                self.assertEqual(g.history_file(), Path('/else'))

    def test_copies_are_recorded_once(self):
        import os
        for running, wanted in ((set(), ['image', 'text']), ({'text'}, ['image']), ({'text', 'image'}, [])):
            with patch.dict(os.environ, WAYLAND_DISPLAY='wayland-9'), patch.object(g.shutil, 'which', return_value='/x'), \
                    patch.object(g, 'recorders', return_value=running), patch.object(g.sp, 'Popen') as start:
                self.assertTrue(g.record_copies())
                self.assertEqual([c.args[0][2] for c in start.call_args_list], wanted)

    def test_clipboard_pictures(self):
        self.assertEqual(g.picture_info('[[ binary data 14 KiB png 1799x36 ]]'), ('14 KiB', 'png', 1799, 36))
        for text in ('Some text', 'see [[ binary data 14 KiB png 1799x36 ]]', '[[ binary data 1 B png 0x0 ]]', ''):
            self.assertIsNone(g.picture_info(text))
        for w, h in ((1799, 36), (1907, 29), (238, 47), (399, 773), (1589, 1027), (30, 4000), (1, 1), (16, 16)):
            wide, high, k = g.picture_box(w, h)
            self.assertTrue(1 <= wide <= 268 and 1 <= high <= 126 and k <= 1, (w, h))
            self.assertTrue(high >= min(h, 29) and wide >= min(w, 40), (w, h))

    def test_clipboard_thumbnail(self):
        try:
            import cairo
            import gi
            gi.require_version('Gdk', '4.0')
            from gi.repository import Gdk  # noqa: F401
        except (ImportError, ValueError):
            self.skipTest('no cairo or GTK 4 here')
        import io
        src = cairo.ImageSurface(cairo.FORMAT_RGB24, 400, 200)
        cr = cairo.Context(src)
        cr.set_source_rgb(1, 0, 0)
        cr.paint()
        png = io.BytesIO()
        src.write_to_png(png)
        small = g.thumbnail(('image/png', png.getvalue()), g.picture_box(400, 200), 2)
        self.assertEqual((small.get_width(), small.get_height()), (380, 190))
        small.flush()
        middle = 95*small.get_stride() + 190*4
        self.assertEqual(bytes(small.get_data()[middle:middle+3]), b'\0\0\xff')
        self.assertIsNone(g.thumbnail(('image/png', b'\x89PNG\r\n\x1a\nbroken'), (10, 10, 1)))
        self.assertIsNone(g.thumbnail(('text/plain;charset=utf-8', b'hi'), (10, 10, 1)))
        self.assertIsNone(g.thumbnail(None, (10, 10, 1)))

    def test_services_prioritize_failures(self):
        raw = '[{"unit":"demo.service","load":"loaded","active":"active","sub":"running"},' \
              '{"unit":"abc.service","load":"loaded","active":"failed","sub":"failed"}]'
        with patch.object(g, 'cmd', return_value=raw) as cmd:
            self.assertEqual(g.services('System')[0], ('abc', 'failed', True))
            self.assertIn('list-units', cmd.call_args.args)

    def test_network(self):
        self.assertEqual(g.loss([None, 30.0, 50.0, 40.0]), 25)
        self.assertEqual(g.ping('not an address'), 'unavailable')
        with patch.object(g, 'cmd', return_value='[{"gateway":"192.0.2.1"}]'):
            self.assertEqual(g.gateway(), '192.0.2.1')

    def test_mixer_targets(self):
        key = (42, 17, '203', 'Player')
        with patch.object(g, 'streams', return_value={key:(98, False)}), patch.object(g, 'cmd') as cmd:
            self.assertFalse(g.adjust((42, 88, '332', 'Other'), -5))
            cmd.assert_not_called()
            self.assertTrue(g.adjust(key, 5))
            cmd.assert_called_once_with('pactl', 'set-sink-input-volume', '42', '100%')

    def test_pinned_reference_visible_to_picker(self):
        ref = {'app_id':'awm-pin', 'id':8}
        state = {'windows':[], 'pinned':[ref]}
        self.assertEqual(dl.widget_running('pin', state), ref)
        self.assertIsNone(dl.widget_running('ocr', state))
