"""Back to where you were, once a window the bar took you to has closed."""
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib'), str(ROOT / 'lib/widgets')]
import way_back

HOME = (3000, 1500), .25


def state(view, *windows, used=None, **more):
    (x, y), zoom = view
    return dict(camera=[x, y], zoom=zoom, outputs=[dict(name='A', active=True, size=[1920, 1080], camera=[x, y], zoom=zoom)],
                windows=[dict(id=i, position=at, size=[400, 300], is_focused=i == used) for i, at in windows], **more)


class WayBack(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.now = 1000.
        for p in (mock.patch.object(way_back.time, 'time', lambda: self.now),
                  mock.patch.object(way_back, 'note', lambda: pathlib.Path(tmp.name) / 'awm/flown.json')):
            p.start()
            self.addCleanup(p.stop)
        self.way = way_back.Way()

    def look(self, *a, **kw):
        self.now += .5
        return self.way.look(state(*a, **kw))

    def visit(self, wid, at, view, *others):
        self.look(view, *others, used=others[0][0] if others else None)
        self.now += .1
        self.way.leave()
        self.now += .3
        way_back.flown(str(wid))
        self.look(view, *others, (wid, at))
        self.look((at, 1.), *others, (wid, at), used=wid)

    def test_back_with_the_window_that_was_in_use(self):
        self.visit(7, (0, 0), HOME, (1, (3100, 1500)))
        back = self.look(((0, 0), 1.), (1, (3100, 1500)))
        self.assertEqual(back, dict(camera=[3000, 1500], zoom=.25, window=1))
        self.assertIsNone(self.look(((0, 0), 1.), (1, (3100, 1500))))

    def test_a_small_move_or_another_window_in_use_changes_nothing(self):
        self.visit(7, (0, 0), HOME, (1, (300, 0)))
        self.look(((300, 100), 1.2), (1, (300, 0)), (7, (0, 0)), used=1)
        self.assertEqual(self.look(((300, 100), 1.2), (1, (300, 0)))['zoom'], .25)

    def test_the_view_stays_after_you_moved_on(self):
        for elsewhere in (((9000, 0), 1.), ((0, 0), .2)):
            self.visit(7, (0, 0), HOME)
            self.look(elsewhere, (7, (0, 0)))
            self.assertIsNone(self.look(elsewhere))

    def test_one_tool_opened_from_another(self):
        for first, second in ((8, 7), (7, 8)):
            self.visit(7, (0, 0), HOME)
            self.visit(8, (5000, 0), ((0, 0), 1.), (7, (0, 0)))
            spots = {7: (0, 0), 8: (5000, 0)}
            back = self.look(((5000, 0), 1.), (second, spots[second]))
            if first == 8:
                self.assertEqual(back['camera'], [0, 0])
                self.look(((0, 0), 1.), (7, (0, 0)))
            else:
                self.assertIsNone(back)
            self.assertEqual(self.look((spots[second], 1.))['camera'], [3000, 1500])

    def test_fullscreen_and_pinned_are_not_closed(self):
        for where in ('fullscreen', 'pinned'):
            self.visit(7, (0, 0), HOME)
            self.assertIsNone(self.look(((0, 0), 1.), **{where: [dict(id=7, position=(0, 0))]}))
            self.look(((0, 0), 1.), (7, (0, 0)))
            self.assertEqual(self.look(((0, 0), 1.))['zoom'], .25)

    def test_closed_during_the_flight(self):
        self.look(HOME)
        self.way.leave()
        self.now += .1
        way_back.flown('7')
        self.look(((1500, 700), .5), (7, (0, 0)))
        self.assertEqual(self.look(((700, 300), .8))['camera'], [3000, 1500])

    def test_its_icon_clicked_again_keeps_the_first_place(self):
        self.visit(7, (0, 0), HOME)
        self.visit(7, (0, 0), ((0, 0), 1.))
        self.assertEqual(self.look(((0, 0), 1.))['camera'], [3000, 1500])

    def test_nothing_without_a_click_on_the_bar(self):
        way_back.flown('7')
        self.look(((0, 0), 1.), (7, (0, 0)))
        self.assertIsNone(self.look(((0, 0), 1.)))

    def test_odd_notes_are_ignored(self):
        self.look(HOME)
        self.way.leave()
        for odd in ({}, [1, 'x'], [[7]], None):
            way_back.dl.write_json(way_back.note(), odd)
            self.assertIsNone(self.look(HOME))


if __name__ == '__main__':
    unittest.main()
