"""The notifications of AsciiWm: what is shown, for how long, and what the words become."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent/'lib/widgets'))
import notices  # noqa: E402


def add(stack, title='hi', replaces=0, wait=-1, actions=(), app='app', **hints):
    return stack.add(replaces, app, '', title, '', list(actions), hints, wait)


class Words(unittest.TestCase):
    def test_markup_becomes_words(self):
        self.assertEqual(notices.plain('<b>Tom</b> &amp; <a href="x">Ann</a><br/>hey'), 'Tom & Ann\nhey')

    def test_what_only_looks_like_markup_stays(self):
        self.assertEqual(notices.plain('1 < 2 and <3'), '1 < 2 and <3')

    def test_control_characters_and_endless_texts(self):
        self.assertEqual(notices.plain('a\x1b[31mb'), 'a[31mb')
        self.assertEqual(len(notices.plain('x' * 5000)), 600)


class Stack(unittest.TestCase):
    def test_newest_first_and_the_rest_waits_without_getting_older(self):
        stack = notices.Stack()
        for i in range(6):
            add(stack, str(i))
        self.assertEqual([n.title for n in stack.shown()], ['5', '4', '3', '2'])
        for n in stack.pass_time(100):
            stack.take(n.id)
        self.assertEqual([(n.title, n.left) for n in stack.shown()], [('1', 7.0), ('0', 7.0)])

    def test_urgent_stays_and_is_not_pushed_out(self):
        stack = notices.Stack()
        add(stack, 'fire', urgency=2)
        for i in range(8):
            add(stack, str(i))
        self.assertIn('fire', [n.title for n in stack.shown()])
        self.assertNotIn('fire', [n.title for n in stack.pass_time(1e6)])

    def test_times_an_app_asks_for(self):
        stack = notices.Stack()
        self.assertEqual(add(stack, wait=1500).left, 1.5)
        self.assertTrue(add(stack, wait=0).forever)

    def test_replacing(self):
        stack = notices.Stack()
        first = add(stack, 'a')
        add(stack, 'b')
        self.assertEqual(add(stack, 'c', replaces=first.id).id, first.id)
        self.assertEqual([n.title for n in stack.items], ['b', 'c'])
        tag = {'x-canonical-private-synchronous': 'volume'}
        self.assertEqual(add(stack, '10%', value=10, **tag).id, add(stack, '20%', value=20, **tag).id)
        self.assertNotEqual(add(stack, '30%', app='other', **tag).id, stack.items[1].id)

    def test_odd_hints(self):
        stack = notices.Stack()
        self.assertEqual(add(stack, urgency=9).level, 1)
        self.assertEqual(add(stack, value=400).value, 100)
        self.assertIsNone(add(stack, value='x').value)
        self.assertEqual(add(stack, actions=['default', 'Open', 'odd']).actions, [('default', 'Open')])


class Owner(unittest.TestCase):
    def test_by_process_then_by_name(self):
        n = add(notices.Stack(), **{'desktop-entry': 'Firefox.desktop'})
        windows = [{'id': 1, 'pid': 7, 'app_id': 'foot'}, {'id': 2, 'pid': 8, 'app_id': 'firefox'}]
        self.assertEqual(notices.owner(windows, n, 7)['id'], 1)
        self.assertEqual(notices.owner(windows, n, 0)['id'], 2)
        self.assertIsNone(notices.owner(windows[:1], n, 0))


if __name__ == '__main__':
    unittest.main()
