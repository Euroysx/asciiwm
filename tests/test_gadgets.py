from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'lib'))
from widgets import gadgets as g
import castlelib as dl


class Gadgets(unittest.TestCase):
    def test_clipboard(self):
        with patch.object(g, 'cmd', return_value='5\tSome text\n7\t[[ binary data 112 B png 60x60 ]]\nnoise'):
            self.assertEqual(list(g.clipboard_entries()), ['5', '7'])
        with patch.object(g.sp, 'check_output', return_value=b'Hello\n') as decode:
            self.assertIsNone(g.decode('-1'))
            decode.assert_not_called()
            self.assertEqual(g.decode('5'), ('text/plain;charset=utf-8', b'Hello\n'))
            decode.return_value = b'\x89PNG\r\n\x1a\n'
            self.assertEqual(g.decode('7')[0], 'image/png')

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
        ref = {'app_id':'castle-pin', 'id':8}
        state = {'windows':[], 'pinned':[ref]}
        self.assertEqual(dl.widget_running('pin', state), ref)
        self.assertIsNone(dl.widget_running('ocr', state))
