"""The flight path, the stops, film timing and sign storage. No compositor needed."""
import json
import math
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'lib'))
import awmlib as dl
import record
import tour

VIEW = {'outputs': [{'active': True, 'size': [1920, 1080]}], 'camera': [0, 0], 'zoom': 1.0}


def win(i, x, y, app='foot', size=(800, 600), **more):
    return {'id': i, 'app_id': app, 'title': f'{app} {i}', 'position': [x, y], 'size': list(size), **more}


class Flight(unittest.TestCase):
    pairs = [((0, 0, 1), (5000, -3000, 1)), ((0, 0, .1), (9000, 40, 1.0)), ((10, 10, 1), (10, 10, .05)),
             ((0, 0, .05), (0, 0, 1)), ((-900, 0, .8), (0, 700, .3))]

    def test_starts_and_lands_exactly(self):
        for a, b in self.pairs:
            length, at = tour.flight(a, b, 1920)
            for got, want in ((at(0), a), (at(length), b)):
                for g, w in zip(got, want):
                    self.assertAlmostEqual(g, w, delta=max(1e-6, abs(w) * 1e-6), msg=(a, b))

    def test_far_flight_pulls_back_and_a_near_one_does_not_overshoot(self):
        length, at = tour.flight((0, 0, 1), (20000, 0, 1), 1920)
        self.assertLess(min(at(length * i / 50)[2] for i in range(51)), .25)
        length, at = tour.flight((0, 0, 1), (30, 0, 1), 1920)
        self.assertGreater(min(at(length * i / 50)[2] for i in range(51)), .99)

    def test_picture_moves_at_a_constant_pace(self):
        length, at = tour.flight((0, 0, 1), (20000, 5000, .6), 1920)
        steps = []
        for i in range(200):
            a, b = at(length * i / 200), at(length * (i + 1) / 200)
            z = math.sqrt(a[2] * b[2])
            pan = math.hypot(b[0] - a[0], b[1] - a[1]) * z / 1920
            steps.append(math.hypot(tour.RHO * pan, math.log(b[2] / a[2]) / tour.RHO))
        self.assertLess(max(steps) / min(steps), 1.05)

    def test_time_is_bounded_and_the_last_view_is_exact(self):
        for a, b in self.pairs:
            took, view = tour.frames(a, b, 1920)
            self.assertTrue(.4 < took <= 6)
            self.assertEqual(view(took), b)
            self.assertTrue(all(z > 0 for *_, z in (view(took * i / 40) for i in range(41))))

    def test_nothing_to_do_is_not_a_division_by_zero(self):
        took, view = tour.frames((5, 5, 1), (5, 5, 1), 1920)
        self.assertEqual(view(took / 2), (5, 5, 1))


class Stops(unittest.TestCase):
    def state(self, *ws):
        return {**VIEW, 'windows': list(ws)}

    def test_windows_in_reading_order_without_widgets_and_stand_ins(self):
        st = self.state(win(1, 900, 0), win(2, 0, 40), win(3, 0, -2000), win(4, 0, 900, 'awm-notes'),
                        win(5, 0, 900, suspended=True))
        self.assertEqual([n for n, _ in tour.stops(st, places={})], ['foot 2', 'foot 1', 'foot 3'])

    def test_places_come_first_then_signs(self):
        sign = dict(size=(900, 260), is_widget=True)
        st = self.state(win(1, 0, 0), win(2, 9000, 0), win(8, 0, 500, 'awm-sign', **sign),
                        win(9, 9000, 500, 'awm-sign', **sign))
        for w, name in ((st['windows'][2], 'WORK'), (st['windows'][3], 'PLAY')):
            w['title'] = 'AsciiWm sign · ' + name
        self.assertEqual([n for n, _ in tour.stops(st, places={})], ['WORK', 'PLAY'])
        two = {n: {'camera': [1, 2], 'zoom': .5} for n in ('a', 'b')}
        self.assertEqual(tour.stops(st, places=two), [('a', (1.0, 2.0, .5)), ('b', (1.0, 2.0, .5))])

    def test_a_place_made_of_cards_is_framed_whole(self):
        st = self.state(win(8, 0, 500, 'awm-sign', size=(900, 260)), win(1, 0, -200, 'awm-todo', size=(1500, 700)))
        _, (x, y, z) = tour.stops(st, 'signs')[0]
        self.assertLessEqual(y - 540 / z, -550)
        self.assertLessEqual(1500 * z, 1920)

    def test_a_sign_gathers_only_the_windows_near_it(self):
        signs = [win(8, 0, 500), win(9, 9000, 500)]
        near, far = win(1, 100, 0), win(2, 30000, 0)
        self.assertEqual([[w['id'] for w in ws] for _, ws in tour.zones(signs, [near, far])], [[1], []])


class TakeOver(unittest.TestCase):
    """A stand-in compositor that only knows where the view is heading."""
    def setUp(self):
        self.to = [0.0, 0.0, 1.0]
        self.p = tour.Pilot.__new__(tour.Pilot)
        self.p.sent = None
        self.p.ask = self.ask

    def ask(self, *requests):
        out = []
        for r in requests:
            if r == 'Landing':
                out.append({'Landing': dict(zip(('x', 'y', 'zoom'), self.to))})
            elif 'Camera' in r:
                self.to[:2] = r['Camera']
                out.append({})
            else:
                self.to[2] = max(.03, r['Zoom'])
                out.append({})
        return out

    def test_a_tour_left_alone_goes_on(self):
        for i in range(50):
            self.p.steer((i * 40, i, .5))
            self.p.check()

    def test_a_zoom_held_to_its_limit_is_still_ours(self):
        self.p.steer((0, 0, .001))
        self.p.steer((10, 0, .001))

    def test_one_jump_between_two_frames_ends_it_and_is_kept(self):
        self.p.steer((100, 0, .5))
        self.to = [500, 9000, 1]
        with self.assertRaises(tour.TakenOver):
            self.p.steer((110, 0, .5))
        self.assertEqual(self.to, [500, 9000, 1])

    def test_it_is_noticed_while_waiting_at_a_stop(self):
        self.p.steer((100, 0, .5))
        self.to[2] = .6
        with self.assertRaises(tour.TakenOver):
            self.p.check()


class Film(unittest.TestCase):
    def test_a_slow_grab_repeats_frames_instead_of_slowing_time(self):
        self.assertEqual([record.due(0, t, 10) for t in (0, .05, .1, 1, 2.5)], [1, 1, 2, 11, 26])

    def test_ppm(self):
        w, h, px = record.read_ppm(b'P6\n2 1\n255\n\x0a\x20\x30456')
        self.assertEqual((w, h, bytes(px)), (2, 1, b'\x0a\x20\x30456'))
        for bad in (b'P5\n2 1\n255\nabc', b'P6\n2 1\n255\nabc'):
            with self.assertRaises(ValueError):
                record.read_ppm(bad)


class Mission(unittest.TestCase):
    def test_few_windows_get_large_pictures(self):
        sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'lib/widgets'))
        import jump
        cols = [jump.mission_cols(n, 4, 1850, 940) for n in range(13)]
        self.assertEqual(cols[:7], [1, 1, 2, 3, 2, 3, 3])
        self.assertEqual(cols[12], 4)
        self.assertTrue(all(c <= 4 for c in cols))


class Signs(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        env = patch.dict(os.environ, {'XDG_STATE_HOME': tmp.name, 'HOME': tmp.name})
        env.start()
        self.addCleanup(env.stop)

    def test_round_trip_and_damage(self):
        good = {'id': 1, 'text': 'WORK', 'x': 5, 'y': -9, 'size': 200, 'color': '#86e0d1'}
        dl.save_signs([good])
        self.assertEqual(dl.signs(), [good])
        nasty = {**good, 'color': 'red; } * { opacity: 0', 'size': 99999}
        dl.signs_path().write_text(json.dumps([nasty, {'id': 2}, 'x', None]))
        self.assertEqual(dl.signs(), [{**good, 'size': 600}])
        dl.signs_path().write_text('{"no": "list"}')
        self.assertEqual(dl.signs(), [])

    def test_heading_goes_above_what_you_see(self):
        st = {**VIEW, 'windows': [win(1, -200, 0), win(2, 300, 100), win(3, 9000, 9000)]}
        x, y = dl.sign_spot(st, 200)
        self.assertEqual(x, 50)
        self.assertGreater(y - 100, 400)
        self.assertEqual(dl.sign_spot({**VIEW, 'windows': []}, 200), (0, 0))


if __name__ == '__main__':
    unittest.main()
