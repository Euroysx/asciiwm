#!/usr/bin/python3
"""Unit tests for Alt+X's composed camera+zoom flight.

No compositor: `msg` and `canvas_state` are replaced with recorders. That is
exactly the seam the old focus/wait/refit sequence failed at - it needed three
separate animations, one of them a zoom back to 100%, to land one fit.
"""
import importlib.util
import os
import pathlib
import sys
import tempfile
import unittest
from importlib.machinery import SourceFileLoader

ROOT = pathlib.Path(__file__).resolve().parent.parent
CASTLE = ROOT / 'bin' / 'castle'

# Keep any state write inside a throwaway XDG_STATE_HOME, as the other suites do.
os.environ['XDG_STATE_HOME'] = tempfile.mkdtemp(prefix='castle-fit-')


def load_castle():
    """Import bin/castle as a module (it only calls main() under __main__)."""
    loader = SourceFileLoader('castle_cli_fit', str(CASTLE))
    spec = importlib.util.spec_from_loader('castle_cli_fit', loader)
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


def win(wid, x, y, w=100, h=100, focused=False):
    return {'id': wid, 'app_id': 'app%d' % wid, 'title': 't%d' % wid,
            'position': [x, y], 'size': [w, h], 'is_focused': focused,
            'is_widget': False}


class FitFlight(unittest.TestCase):
    """Alt+X is one composed camera+zoom flight, not focus -> 100% -> fit."""

    WORLD = {'zoom': 0.5, 'camera': [0.0, 0.0],
             'windows': [win(7, 0.0, 0.0)],
             'outputs': [{'active': True, 'size': [1920, 1036], 'camera': [0.0, 0.0]}]}

    def setUp(self):
        self.castle = load_castle()
        self.sent = []
        self.castle.msg = lambda *a: self.sent.append(a) or ''

    def test_the_flight_is_focus_then_camera_then_zoom(self):
        self.castle.fit_flight('21', (756.0, 174.0), 0.8842)
        self.assertEqual(self.sent, [('focus', '--id', '21'),
                                     ('camera', '756.00', '174.00'),
                                     ('zoom', '0.8842')])

    def test_a_landed_view_is_left_alone(self):
        self.castle.canvas_state = lambda: dict(self.WORLD)
        self.castle.fit_settle('7', 0.5, wait=0)
        self.assertEqual(self.sent, [])

    def test_settle_reaims_without_focusing_again(self):
        # A correction must never re-focus: that re-applies the activation
        # policy (zoom back to 100%) and reintroduces the bounce.
        world = {'zoom': 1.0, 'camera': [0.0, 0.0],
                 'windows': [win(7, 500.0, 500.0)],
                 'outputs': [{'active': True, 'size': [1920, 1036], 'camera': [0.0, 0.0]}]}

        def fake_msg(*a):
            self.sent.append(a)
            if a[0] == 'camera':                  # the re-aim lands
                world['camera'] = [float(a[1]), float(a[2])]
                world['outputs'][0]['camera'] = list(world['camera'])
            elif a[0] == 'zoom':
                world['zoom'] = float(a[1])
            return ''

        self.castle.msg = fake_msg
        self.castle.canvas_state = lambda: world
        self.castle.fit_settle('7', 0.5, wait=0)
        self.assertNotIn('focus', [c[0] for c in self.sent])
        self.assertEqual(self.sent, [('camera', '500.00', '500.00'), ('zoom', '0.5000')])

    def test_cmd_fit_sends_one_flight(self):
        self.castle.canvas_state = lambda: {
            'zoom': 1.0, 'camera': [300.0, 200.0],
            'windows': [win(7, 300.0, 200.0, 600, 400, focused=True)],
            'outputs': [{'active': True, 'size': [1920, 1036], 'camera': [300.0, 200.0]}]}
        self.castle.fit_settle = lambda *a, **k: None
        self.assertEqual(self.castle.cmd_fit(['castle', 'fit', '--id', '7']), 0)
        self.assertEqual(self.sent, [('focus', '--id', '7'),
                                     ('camera', '300.00', '200.00'),
                                     ('zoom', '1.0000')])


class FitTarget(unittest.TestCase):
    """Alt+X must never fit an arbitrary window just because no client holds
    the keyboard focus (canvas shown, or a click on empty canvas)."""

    def setUp(self):
        self.castle = load_castle()

    def test_focused_window_wins(self):
        wins = [win(1, 0, 0), win(2, 900, 900, focused=True)]
        self.assertEqual(self.castle.fit_target(wins, {'camera': [0, 0]})['id'], 2)

    def test_unfocused_prefers_the_window_under_the_pointer(self):
        wins = [win(1, 0, 0), win(2, 900, 900)]
        self.castle._pointer_world = lambda st=None: (950.0, 950.0)
        self.assertEqual(self.castle.fit_target(wins, {'camera': [0, 0]})['id'], 2)

    def test_unfocused_without_pointer_takes_the_nearest_to_the_camera(self):
        wins = [win(1, 0, 0), win(2, 5000, 5000)]
        self.castle._pointer_world = lambda st=None: None
        self.assertEqual(self.castle.fit_target(wins, {'camera': [4800, 4800]})['id'], 2)

    def test_nothing_to_fit(self):
        self.assertIsNone(self.castle.fit_target([], {'camera': [0, 0]}))


if __name__ == '__main__':
    sys.exit(unittest.main(verbosity=2))
