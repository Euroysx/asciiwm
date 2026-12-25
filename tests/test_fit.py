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
AWM = ROOT / 'bin' / 'awm'

# Keep any state write inside a throwaway XDG_STATE_HOME, as the other suites do.
os.environ['XDG_STATE_HOME'] = tempfile.mkdtemp(prefix='awm-fit-')


def load_awm():
    """Import bin/awm as a module (it only calls main() under __main__)."""
    loader = SourceFileLoader('awm_cli_fit', str(AWM))
    spec = importlib.util.spec_from_loader('awm_cli_fit', loader)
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
        self.awm = load_awm()
        self.sent = []
        self.awm.msg = lambda *a: self.sent.append(a) or ''

    def test_the_flight_is_focus_then_camera_then_zoom(self):
        self.awm.fit_flight('21', (756.0, 174.0), 0.8842)
        self.assertEqual(self.sent, [('focus', '--id', '21'),
                                     ('camera', '756.00', '174.00'),
                                     ('zoom', '0.8842')])

    def test_a_landed_view_is_left_alone(self):
        self.awm.canvas_state = lambda: dict(self.WORLD)
        self.awm.fit_settle('7', 0.5, wait=0)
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

        self.awm.msg = fake_msg
        self.awm.canvas_state = lambda: world
        self.awm.fit_settle('7', 0.5, wait=0)
        self.assertNotIn('focus', [c[0] for c in self.sent])
        self.assertEqual(self.sent, [('camera', '500.00', '500.00'), ('zoom', '0.5000')])

    def test_cmd_fit_sends_one_flight(self):
        self.awm.canvas_state = lambda: {
            'zoom': 1.0, 'camera': [300.0, 200.0],
            'windows': [win(7, 300.0, 200.0, 600, 400, focused=True)],
            'outputs': [{'active': True, 'size': [1920, 1036], 'camera': [300.0, 200.0]}]}
        self.awm.fit_settle = lambda *a, **k: None
        self.assertEqual(self.awm.cmd_fit(['awm', 'fit', '--id', '7']), 0)
        self.assertEqual(self.sent, [('focus', '--id', '7'),
                                     ('camera', '300.00', '200.00'),
                                     ('zoom', '1.0000')])


class FitTarget(unittest.TestCase):
    """Alt+X must never fit an arbitrary window just because no client holds
    the keyboard focus (canvas shown, or a click on empty canvas)."""

    def setUp(self):
        self.awm = load_awm()

    def test_focused_window_wins(self):
        wins = [win(1, 0, 0), win(2, 900, 900, focused=True)]
        self.assertEqual(self.awm.fit_target(wins, {'camera': [0, 0]})['id'], 2)

    def test_unfocused_prefers_the_window_under_the_pointer(self):
        wins = [win(1, 0, 0), win(2, 900, 900)]
        self.awm._pointer_world = lambda st=None: (950.0, 950.0)
        self.assertEqual(self.awm.fit_target(wins, {'camera': [0, 0]})['id'], 2)

    def test_unfocused_without_pointer_takes_the_nearest_to_the_camera(self):
        wins = [win(1, 0, 0), win(2, 5000, 5000)]
        self.awm._pointer_world = lambda st=None: None
        self.assertEqual(self.awm.fit_target(wins, {'camera': [4800, 4800]})['id'], 2)

    def test_nothing_to_fit(self):
        self.assertIsNone(self.awm.fit_target([], {'camera': [0, 0]}))


SIDES = (0, 58, 0, 0), (0, 0, 0, 58), (70, 0, 0, 0), (0, 0, 70, 0)     # left, top, right, bottom


class CenterBesideTheBar(unittest.TestCase):
    """Alt+C leaves nothing of the window behind the status bar."""

    def test_the_whole_window_ends_up_beside_the_bar(self):
        awm = load_awm()
        for size in ((700, 530), (1920, 1080), (1920, 1040), (2600, 900), (3000, 3000)):
            for bar in SIDES:
                new, zoom, (across, up) = awm.center_plan({'size': size}, (1920, 1080), bar)
                w, h = new or size
                left, top = 960 - (across + w / 2) * zoom, 540 + (up - h / 2) * zoom
                gaps = left - bar[0], top - bar[1], 1920 - bar[2] - left - w * zoom, 1080 - bar[3] - top - h * zoom
                self.assertGreaterEqual(round(min(gaps), 3), 0, (size, bar))
                self.assertAlmostEqual(gaps[0], gaps[2])    # the same room on both sides
                self.assertAlmostEqual(gaps[1], gaps[3])

    def test_only_a_window_that_filled_the_screen_is_trimmed(self):
        plan = load_awm().center_plan
        for bar in SIDES:
            room = 1920 - bar[0] - bar[2], 1080 - bar[1] - bar[3]
            self.assertEqual(plan({'size': (1920, 1080)}, (1920, 1080), bar)[:2], (room, 1.0))
            self.assertIsNone(plan({'size': (700, 530)}, (1920, 1080), bar)[0])
            self.assertIsNone(plan({'size': (3000, 3000)}, (1920, 1080), bar)[0])

    def test_a_full_window_fills_the_room_again_after_the_bar_moved(self):
        plan, view = load_awm().center_plan, (1920, 1080)
        for was in SIDES + ((0, 0, 0, 0),):
            for bar in SIDES + ((0, 0, 0, 0),):
                full = [(view[0] - b[0] - b[2], view[1] - b[1] - b[3]) for b in (was, bar)]
                self.assertEqual(plan({'size': full[0]}, view, bar)[0] or full[0], full[1], (was, bar))
        # What the trim alone used to leave: too narrow for the top and too low for the side.
        for bar in SIDES:
            self.assertEqual(plan({'size': (1850, 1022)}, view, bar)[0],
                             (1920 - bar[0] - bar[2], 1080 - bar[1] - bar[3]))


class DoubleTap(unittest.TestCase):
    """Alt+C twice in a row maximizes a window beside the bar, and twice again puts it back."""

    def setUp(self):
        self.awm = load_awm()

    def test_only_two_quick_presses_on_one_window_count(self):
        kept = {}
        tap = lambda wid, now, run='a': self.awm.center_tap(kept, run, wid, now)  # noqa: E731
        self.assertFalse(tap('1', 10.0))
        self.assertTrue(tap('1', 10.2))
        self.assertFalse(tap('1', 10.4))    # the third press starts again
        self.assertTrue(tap('1', 10.6))
        self.assertFalse(tap('1', 20.0))
        self.assertFalse(tap('1', 20.0 + self.awm.DOUBLE_TAP + .01))
        self.assertFalse(tap('2', 20.45))   # another window
        self.assertFalse(tap('2', 20.5, 'b'))   # the canvas was started again
        self.assertFalse(tap('2', 1.0, 'b'))    # so was the computer

    def test_a_new_run_of_the_canvas_forgets_the_old_sizes(self):
        kept = {'session': 'a', 'own': {'1': {'size': [700, 500]}}}
        self.awm.center_tap(kept, 'b', '1', 5.0)
        self.assertNotIn('own', kept)

    def test_what_counts_as_big(self):
        big = lambda size, own=None: self.awm.is_big(size, (1920, 1022), own)  # noqa: E731
        self.assertTrue(big((1920, 1022)))
        self.assertTrue(big((1912, 1004)))  # a terminal, in whole letters
        self.assertFalse(big((1200, 1022)))
        self.assertFalse(big((800, 600)))
        self.assertTrue(big((800, 600), [800, 600]))    # as big as this app gets


if __name__ == '__main__':
    sys.exit(unittest.main(verbosity=2))
