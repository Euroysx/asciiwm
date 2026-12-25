#!/usr/bin/python3
"""Unit tests for failures at the edges: slow answers, odd names, files changed from two sides."""
import importlib.machinery
import importlib.util
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import unittest
from unittest import mock

REPO = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(REPO / 'lib')]
import awmlib as dl  # noqa: E402
import record  # noqa: E402
from widgets import gadgets  # noqa: E402


def load_awm():
    loader = importlib.machinery.SourceFileLoader('awm_audit', str(REPO / 'bin/awm'))
    spec = importlib.util.spec_from_loader('awm_audit', loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


class Commands(unittest.TestCase):
    def test_a_program_that_hangs_reads_as_a_failure(self):
        self.assertEqual(dl._run('sleep', '5', timeout=.1).returncode, 124)
        self.assertEqual(dl._run('/nonexistent/program').returncode, 127)

    def test_a_canvas_that_hangs_reads_as_no_answer(self):
        awm = load_awm()
        with mock.patch.object(awm, 'socket', lambda: '/run/x.sock'), \
                mock.patch.object(awm.sp, 'run', side_effect=sp.TimeoutExpired('asciiwm', 5)):
            self.assertIsNone(awm.msg('zoom'))

    def test_the_pointer_is_where_the_canvas_says(self):
        awm = load_awm()
        with mock.patch.object(awm, 'msg', lambda *a: json.dumps({'Ok': {'Cursor': {'canvas': [2000, -30]}}})):
            self.assertEqual(awm._pointer_world({'zoom': .25}), (2000.0, -30.0))
        with mock.patch.object(awm, 'msg', lambda *a: None):
            self.assertIsNone(awm._pointer_world({}))


class LayoutNames(unittest.TestCase):
    def test_every_alphabet_keeps_its_names_apart(self):
        path = load_awm()._layout_path
        self.assertEqual(len({path(n) for n in ('работа', 'музыка', '仕事', '音楽', 'monday')}), 5)
        self.assertEqual(path('../a b').name, '..-a-b.json')

    def test_an_app_id_never_reaches_the_shell_as_code(self):
        awm = load_awm()
        with tempfile.TemporaryDirectory() as tmp:
            sent = []
            doc = {'windows': [{'app_id': 'x;touch PWNED;', 'title': '', 'position': [0, 0], 'size': [9, 9]}]}
            clock = iter(range(0, 10**6, 5))
            with mock.patch.object(awm, 'LAYOUT_DIR', Path(tmp)), mock.patch.object(awm, 'socket', lambda: None), \
                    mock.patch.object(awm, 'canvas_state', lambda: {'windows': [], 'camera': [0, 0], 'zoom': 1}), \
                    mock.patch.object(awm, 'msg', lambda *a: sent.append(a)), \
                    mock.patch.object(awm.time, 'time', lambda: next(clock)), \
                    mock.patch.object(awm.time, 'sleep', lambda s: None), \
                    mock.patch.dict(os.environ, XDG_RUNTIME_DIR=tmp), mock.patch('builtins.print'):
                (Path(tmp) / 'evil.json').write_text(json.dumps(doc))
                self.assertEqual(awm.cmd_layout(['awm', 'layout', 'load', 'evil']), 0)
            line = ' '.join(next(a for a in sent if a[:2] == ('action', 'exec'))[2:])
            sp.run(['sh', '-c', line], cwd=tmp, stderr=sp.DEVNULL, check=False)
            self.assertFalse((Path(tmp) / 'PWNED').exists())


class Files(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        patch = mock.patch.object(dl, 'awm_state', lambda: self.dir)
        patch.start()
        self.addCleanup(patch.stop)

    def test_a_file_that_cannot_be_read_is_kept(self):
        for name, add in (('notes.json', dl.add_note), ('todo.json', dl.add_todo)):
            (self.dir / name).write_text('{"items": [1,],}')
            add('new')
            kept = list(self.dir.glob(name + '.broken-*'))
            self.assertEqual([p.read_text() for p in kept], ['{"items": [1,],}'])
        self.assertEqual(dl.load_notes()[0]['body'], 'new')


class Rail(unittest.TestCase):
    def test_every_card_is_in_view_and_clear_of_the_bar(self):
        for size in ((1920, 1080), (1366, 768), (1280, 800), (3840, 2160)):
            for side, layers in (*((side, ['asciiwm-bar']) for side in dl.BAR_SIDES), ('top', [])):
                state = {'camera': [0, 0], 'zoom': 1.0, 'outputs': [{'size': size, 'active': True}], 'windows': [], 'layers': layers}
                seen = []
                for name in ('clock', 'sessions', 'sysmon'):
                    with mock.patch.object(dl, 'bar_side', lambda: side):
                        x, y = dl.widget_target(name, state)
                        left, top, _, bottom = dl.bar_room(state)
                    w, h = dl.WIDGET_SIZES[name]
                    self.assertLessEqual(y + h / 2, size[1] / 2 - top, (size, name, side))
                    self.assertGreaterEqual(y - h / 2, bottom - size[1] / 2, (size, name, side))
                    self.assertGreaterEqual(x - w / 2, left - size[0] / 2, (size, name, side))
                    for ox, oy, ow, oh in seen:
                        self.assertTrue(abs(x - ox) >= (w + ow) / 2 or abs(y - oy) >= (h + oh) / 2, (size, name, side))
                    seen.append((x, y, w, h))


class Odd(unittest.TestCase):
    def test_a_process_name_cut_inside_a_letter(self):
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp) / '7'
            d.mkdir()
            (d / 'stat').write_bytes(b'7 (' + 'обновление'.encode()[:15] + b') S ' + b' '.join([b'1'] * 40))
            (d / 'cmdline').write_bytes(b'x\0')
            self.assertEqual(len(gadgets.processes(Path(tmp))), 1)

    def test_several_monitors_film_only_the_one_in_use(self):
        outs = [{'name': 'DP-1', 'active': False}, {'name': 'eDP-1', 'active': True}]
        self.assertEqual(dl.one_screen({'outputs': outs}), ['-o', 'eDP-1'])
        self.assertEqual(dl.one_screen({'outputs': outs[1:]}), [])

    def test_ffmpeg_without_x264_still_films(self):
        def run(cmd, **_):
            return sp.CompletedProcess(cmd, 0 if cmd[cmd.index('-c:v') + 1] == 'mpeg4' else 1)
        with mock.patch.object(record.sp, 'run', run):
            self.assertEqual(record.coder_name(), 'mpeg4')
        self.assertIn('mpeg4', record.video_args((8, 8), 30, 0, 'x.mp4', 'mpeg4'))


class OpenCards(unittest.TestCase):
    """What is added from outside while a card is open survives the card's own save."""
    CODE = '''
import sys
sys.path[:0] = [{lib!r}, {lib!r} + '/widgets']
try:
    import gi
    gi.require_version('Gtk', '4.0')
    from gi.repository import Gtk
    if not Gtk.init_check():
        sys.exit(77)
except (ImportError, ValueError):
    sys.exit(77)
import json, time
import {module} as m, awmlib as dl
card = m.{cls}.__new__(m.{cls})
{steps}
'''

    def outside(self, module, cls, steps):
        with tempfile.TemporaryDirectory() as tmp:
            code = self.CODE.format(lib=str(REPO / 'lib'), module=module, cls=cls, steps=steps)
            got = sp.run(['/usr/bin/python3', '-c', code], env=dict(os.environ, XDG_STATE_HOME=tmp, HOME=tmp),
                         capture_output=True, text=True)
            if got.returncode == 77:
                self.skipTest('no GTK or no display')
            self.assertEqual(got.returncode, 0, got.stderr)
            return json.loads(got.stdout)

    def test_notes(self):
        texts = self.outside('notes', 'Notes', '''
dl.add_note('old'); card.notes = dl.load_notes(); card.seen = {n['id'] for n in card.notes}
gone = card.notes[0]; time.sleep(.01)
dl.add_note('from outside'); card._save()
card.notes = [n for n in card.notes if n is not gone]; card._save()
print(json.dumps([n['body'] for n in dl.load_notes()]))''')
        self.assertEqual(texts, ['from outside'])

    def test_todo(self):
        texts = self.outside('todo', 'Todo', '''
dl.add_todo('old'); card.items = dl.load_todo(); card.seen = {m.key(i) for i in card.items}
dl.add_todo('from outside'); card.items[0]['done'] = True; card._save()
print(json.dumps([[i['text'], i['done']] for i in dl.load_todo()]))''')
        self.assertEqual(texts, [['old', True], ['from outside', False]])


if __name__ == '__main__':
    unittest.main()
