"""Keyboard languages: what is read, offered and written."""
import pathlib
import sys
import tomllib
import unittest
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib'), str(ROOT / 'lib/widgets')]
import awmlib as dl
import keyboards
import render_config

LIST = """! model
  pc105           Generic 105-key PC

! layout
  us              English (US)
  fr              French
  ca              French (Canada)
  ru              Russian
  custom          A user-defined custom Layout

! variant
  azerty          fr: French (AZERTY)
  dvorak          us: English (Dvorak)

! option
  grp:toggle      Right Alt
"""


def written(text, layouts, switch=None, system=None):
    now = keyboards.understand(tomllib.loads(text), system or {})
    for (table, key), value in keyboards.changes(now, layouts, switch).items():
        text = dl.set_config_value(text, table, key, value)
    return tomllib.loads(text)


class Keyboards(unittest.TestCase):
    def setUp(self):
        every = mock.patch.object(keyboards, 'every', return_value=keyboards.parse(LIST))
        every.start()
        self.addCleanup(every.stop)

    def test_the_list_of_layouts(self):
        self.assertEqual(keyboards.every(), {('us', ''): 'English (US)', ('fr', ''): 'French', ('ca', ''): 'French (Canada)',
                                             ('ru', ''): 'Russian', ('fr', 'azerty'): 'French (AZERTY)', ('us', 'dvorak'): 'English (Dvorak)'})

    def test_search(self):
        self.assertEqual(keyboards.search('french'), [('fr', ''), ('ca', ''), ('fr', 'azerty')])
        self.assertEqual(keyboards.search('FRENCH', [('fr', '')])[0], ('ca', ''))
        self.assertEqual(keyboards.search('dvorak'), [('us', 'dvorak')])
        self.assertEqual(keyboards.search('klingon'), [])
        with mock.patch.object(keyboards.locale, 'getlocale', return_value=('en_CA', 'UTF-8')):
            self.assertEqual(keyboards.search('', [('us', '')]), [('ca', ''), ('fr', ''), ('ru', '')])

    def test_the_system_counts_until_something_is_chosen(self):
        system = dict(layout='us,ru', variant=',phonetic', options='grp:alt_shift_toggle,caps:escape', model='pc104')
        now = keyboards.understand({}, system)
        self.assertEqual((now['layouts'], now['switch'], now['own']), ([('us', ''), ('ru', 'phonetic')], 'alt+shift', False))
        got = written('[keybindings]\n"mod+w" = "x"\n', [*now['layouts'], ('fr', '')], system=system)
        self.assertEqual(got['input']['keyboard'], dict(layout='us,ru,fr', variant=',phonetic,', options='caps:escape', model='pc104'))
        self.assertEqual(got['keybindings'], {'mod+w': 'x', 'alt+shift': 'switch-layout next'})

    def test_one_keyboard_needs_no_keys_to_switch(self):
        got = written('[keybindings]\n', [('fr', '')])
        self.assertEqual(got, {'keybindings': {}, 'input': {'keyboard': {'layout': 'fr'}}})

    def test_keys_of_another_shortcut_are_left_alone(self):
        text = '[keybindings]\n"shift+alt" = "exec menu"\n'
        self.assertEqual(keyboards.understand(tomllib.loads(text), {})['taken'], {'alt+shift'})
        got = written(text, [('us', ''), ('fr', '')])
        self.assertEqual(got['keybindings'], {'shift+alt': 'exec menu', 'ctrl+shift': 'switch-layout next'})

    def test_a_switch_of_your_own_stays(self):
        for text in ('[input.keyboard]\nlayout = "us,ru"\noptions = "grp:caps_toggle"\n[keybindings]\n',
                     '[keybindings]\n"mod+f1" = "switch-layout 0"\n'):
            before = tomllib.loads(text)
            self.assertEqual(keyboards.understand(before, {})['switch'], 'other')
            got = written(text, [('us', ''), ('fr', '')])
            self.assertEqual(got['keybindings'], before['keybindings'])
            self.assertEqual(got['input']['keyboard'].get('options'), before.get('input', {}).get('keyboard', {}).get('options'))

    def test_the_shipped_shortcuts_stay_beside_the_chosen_keys(self):
        shipped = '"mod+comma" = "switch-layout prev"\n"mod+period" = "switch-layout next"\n'
        self.assertIn(shipped, (ROOT / 'config/asciiwm.toml').read_text())
        got = written('[keybindings]\n' + shipped, [('us', ''), ('fr', '')])
        self.assertEqual(got['keybindings'], {'mod+comma': 'switch-layout prev', 'mod+period': 'switch-layout next',
                                              'alt+shift': 'switch-layout next'})

    def test_changing_the_keys(self):
        text = '[input.keyboard]\nlayout = "us,fr"\nvariant = ",azerty"\n[keybindings]\n"alt+shift" = "switch-layout next"\n'
        got = written(text, [('us', ''), ('fr', '')], 'super+space')
        self.assertEqual(got['keybindings'], {'alt+shift': 'none', 'super+space': 'switch-layout next'})
        self.assertEqual(got['input']['keyboard'], {'layout': 'us,fr', 'variant': ''})

    def test_the_one_in_use(self):
        layouts = [('us', 'dvorak'), ('us', ''), ('fr', '')]
        self.assertEqual(keyboards.active(layouts, dict(layout='English (US)', layout_short='us')), 1)
        self.assertEqual(keyboards.active(layouts, dict(layout='French', layout_short='fr')), 2)
        self.assertEqual(keyboards.active(layouts, {}), 0)

    def test_shortcuts_keep_a_latin_keyboard(self):
        with mock.patch.object(keyboards, 'read', return_value=keyboards.understand({}, dict(layout='us,ru'))), \
             mock.patch.object(keyboards, 'latin', side_effect=lambda code, kind='': code != 'ru'), \
             mock.patch.object(dl, 'state', return_value={}), mock.patch.object(dl, 'tune') as tune:
            self.assertFalse(keyboards.remove(('us', '')))
            tune.assert_not_called()

    def test_an_update_keeps_the_choice(self):
        old = ('[input.keyboard]\nlayout = "us,fr"\nvariant = ",azerty"\n\n[keybindings]\n"mod+w" = "x"\n"alt+shift" = "switch-layout next"\n')
        new = tomllib.loads(render_config.keep_values('[keybindings]\n"mod+w" = "y"\n', old))
        self.assertEqual(new['input'], tomllib.loads(old)['input'])
        self.assertEqual(new['keybindings'], {'mod+w': 'y', 'alt+shift': 'switch-layout next'})


if __name__ == '__main__':
    unittest.main()
