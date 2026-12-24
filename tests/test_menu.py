"""The app menu's search, command lines and memory. No window is opened."""
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT/'lib'), str(ROOT/'lib/widgets')]
import menu  # noqa: E402

NOW = 1_800_000_000


def app(name, more='', **kw):
    return {'id': name + '.desktop', 'name': name, 'plain': menu.plain(name), 'more': menu.plain(more), **kw}


APPS = [app('File Associations'), app('Files', 'Access files org.gnome.Nautilus'), app('Firefox', 'Web Browser'),
        app('Café Tuner', 'music'), app('Kate', 'Text Editor'), app('About Xfce', foreign=True),
        app('Visual Studio Code', 'Editor')]


class MenuTest(unittest.TestCase):
    def names(self, text, used=None):
        return [a['name'] for a in menu.search(APPS, text, used or {}, NOW)]

    def test_the_likeliest_app_comes_first(self):
        self.assertEqual(self.names('fi')[:3], ['Files', 'Firefox', 'File Associations'])
        self.assertEqual(self.names('firefox'), ['Firefox'])
        self.assertEqual(self.names('code'), ['Visual Studio Code'])
        self.assertEqual(self.names('brow'), ['Firefox'])

    def test_accents_and_case_do_not_matter(self):
        self.assertEqual(self.names('CAFE'), ['Café Tuner'])

    def test_every_word_has_to_fit(self):
        self.assertEqual(self.names('kate editor'), ['Kate'])
        self.assertEqual(self.names('kate browser'), [])

    def test_skipped_letters_still_find_it(self):
        self.assertIn('Visual Studio Code', self.names('vsc'))
        self.assertEqual(self.names('zzqq'), [])

    def test_scattered_letters_do_not_clutter_a_real_match(self):
        apps = APPS + [app('Koi'), app('Kernel Options Installer')]
        self.assertEqual([a['name'] for a in menu.search(apps, 'koi', {}, NOW)], ['Koi'])

    def test_other_things_wait_for_text_and_give_way_to_apps(self):
        more = [menu.entry('scene', 'owl', 'Owl', 'show scene', '~', less=6),
                menu.entry('key', 'fit', 'Files on screen', 'Alt + W', '>', less=8)]
        found = lambda text: [a['name'] for a in menu.search(APPS + more, text, {}, NOW)]  # noqa: E731
        self.assertEqual(len(found('')), len(APPS))
        self.assertEqual(found('owl'), ['Owl'])
        self.assertEqual(found('alt w'), ['Files on screen'])
        self.assertEqual(found('files'), ['Files', 'Files on screen'])
        self.assertNotIn('Files on screen', found('fos'))  # scattered letters never count for them

    def test_sums(self):
        for text, want in (('(12.5+7)*4', '78'), ('2+2=', '4'), ('200*15%', '30'), ('10/4', '2.5')):
            self.assertEqual([a['copy'] for a in menu.total(text)], [want], text)
        for text in ('', '42', 'x-plane 11', '7-zip', '1/0', '3d (beta)', '2+'):
            self.assertEqual(menu.total(text), [], text)

    def test_a_given_list_keeps_its_order(self):
        rows = menu.listed([{'name': 'Zebra', 'mark': '[x]'}, {'name': 'Ant', 'about': 'small'}])
        self.assertEqual([a['number'] for a in menu.search(rows, '', {}, NOW)], [0, 1])
        self.assertEqual([a['number'] for a in menu.search(rows, 'small', {}, NOW)], [1])

    def test_only_a_number_from_the_list_is_a_choice(self):
        rows = [{'name': 'a'}, {'name': 'b'}]
        for text, want in (('1\n', 1), ('2', None), ('-1', None), ('rm -rf', None), ('', None)):
            self.assertEqual(menu.dl._chosen(text, rows), want)
        self.assertEqual(menu.dl._chosen(' HOME \n', None), 'HOME')
        self.assertIsNone(menu.dl._chosen('\n', None))

    def test_the_menu_can_write_every_title(self):
        source = (ROOT/'lib/eye/strip.c').read_text()
        have = source.split('letters[] = "')[1].split('"')[0]
        for title in ('APPS', 'CARDS', 'WINDOWS', 'CANVAS', 'NAME', 'SETTINGS', 'MISSION', 'JUMP', 'KEYS', 'GUIDE', 'SNIPS', 'MAP'):
            self.assertLessEqual(set(title), set(have))
            self.assertLessEqual(len(title), 8)

    def test_nothing_typed_shows_all_with_other_desktops_last(self):
        names = self.names('')
        self.assertEqual(len(names), len(APPS))
        self.assertEqual(names[-1], 'About Xfce')

    def test_what_you_open_often_moves_up_and_fades(self):
        used = {'Kate.desktop': [3, NOW], 'Firefox.desktop': [4, NOW - 90*86400]}
        self.assertEqual(self.names('', used)[:2], ['Kate', 'Firefox'])
        self.assertAlmostEqual(menu.habit([4, NOW - 30*86400], NOW), 2)
        for broken in (None, 'x', [1], [None, None], {}):
            self.assertEqual(menu.habit(broken, NOW), 0)

    def test_command_lines(self):
        for line, want in (
                ('firefox %u', ['firefox']),
                ('app --open=%F --go', ['app', '--open=', '--go']),
                ('app %i -c %c', ['app', '--icon', 'pic', '-c', 'My App']),
                ('sh -c "echo 100%% done"', ['sh', '-c', 'echo 100% done']),
                ('app %k', ['app', '/x/a.desktop']),
                ("broken 'quote", ['broken', "'quote"]),
                ('', []), (None, [])):
            self.assertEqual(menu.command(line, 'My App', 'pic', '/x/a.desktop'), want, line)
        self.assertEqual(menu.command('app %i'), ['app'])


if __name__ == '__main__':
    unittest.main()
