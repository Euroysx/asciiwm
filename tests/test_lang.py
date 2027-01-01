"""The languages: complete, with their parts in place, and never on what belongs to the user."""
import importlib
from pathlib import Path
import re
import sys
import time
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / 'lib'), str(ROOT / 'lib/widgets')]
import awmlib  # noqa: E402
import lang  # noqa: E402

CODES = [code for code in lang.LANGUAGES if code != 'en']
WORDS = {code: importlib.import_module('lang_' + code).WORDS for code in CODES}
DATES = {code: importlib.import_module('lang_' + code).DATES for code in CODES}


class Languages(unittest.TestCase):
    def setUp(self):
        self.key = mock.patch.object(awmlib, 'mod_name', return_value='Alt', create=True).start()
        self.addCleanup(mock.patch.stopall)
        self.addCleanup(lang.load, 'en')

    def test_every_language_has_every_text(self):
        keys = set(WORDS['fr'])
        for code in CODES:
            self.assertEqual(keys ^ set(WORDS[code]), set(), code)
            for key, text in WORDS[code].items():
                self.assertTrue(text.strip(), (code, key))
                self.assertEqual(sorted(re.findall(r'\{[#@]?\d\}', key)), sorted(re.findall(r'\{[#@]?\d\}', text)), (code, key))
                self.assertEqual(sorted(re.findall(r'</?\w+>', key)), sorted(re.findall(r'</?\w+>', text)), (code, key))
                for name in ('Alt', 'Super', 'Ctrl', 'Shift'):
                    pattern = rf'(?<![A-Za-z]){name}(?![A-Za-z])'
                    self.assertEqual(len(re.findall(pattern, key)), len(re.findall(pattern, text)), (code, key))

    def test_dates(self):
        day = time.struct_time((2026, 12, 25, 13, 7, 0, 4, 359, 0))
        want = {'fr': 'ven. 25 déc.', 'ru': 'пт 25 дек.', 'ar': 'جمعة 25 ديسمبر', 'zh': '12月25日 周五', 'ja': '12月25日(金)'}
        for code in CODES:
            self.assertEqual([len(DATES[code][k]) for k in ('days', 'weekdays', 'short', 'months')], [7, 7, 12, 12])
            lang.load(code)
            self.assertEqual(lang.strftime('%a %d %b', day), want[code])
        lang.load('ru')
        self.assertEqual(lang.strftime('%A %d %B %Y', day), 'пятница, 25 декабря 2026')
        self.assertEqual(lang.strftime('%B %Y', day), 'декабрь 2026')

    def test_texts_with_parts_find_their_own_sentence(self):
        for code in CODES:
            lang.load(code)
            for key, text in WORDS[code].items():
                if not lang.HOLE.search(key):
                    self.assertEqual(lang.find(key), text, code)
                    continue

                def fill(m):
                    return {'#': '7', '@': 'Sleep', '': 'Zq9'}[m[1]]

                def told(m):
                    return WORDS[code]['Sleep'] if m[1] == '@' else fill(m)
                got = lang.find(lang.HOLE.sub(fill, key))
                self.assertEqual(got, lang.HOLE.sub(told, text), (code, key))

    def test_what_belongs_to_the_user(self):
        lang.load('fr')
        self.assertIsNone(lang.find(lang.own('Settings')))
        self.assertIsNone(lang.find('A note about nothing'))
        self.assertIsNone(lang.find('45%'))
        self.assertIn('Home', lang.find('Home · signal 82%'))

    def test_other_capitals_and_parts(self):
        lang.load('fr')
        words = WORDS['fr']
        self.assertEqual(lang.find('AWM   /   CONNECTIVITY'), 'AWM   /   ' + words['CONNECTIVITY'])
        self.assertEqual(lang.find('What is using cpu and memory')[1:], words['what is using CPU and memory'][1:])
        self.assertEqual(lang.find(' Settings '), f' {words["Settings"]} ')
        self.assertEqual(lang.t('Settings').source, 'Settings')

    @unittest.skipUnless(hasattr(awmlib, 'keys'), 'shortcuts always use Alt here')
    def test_shortcuts_name_the_key_that_works(self):
        self.key.return_value = 'Super'
        lang.load('ja')
        key = next(k for k in WORDS['ja'] if 'Alt' in k and 'Super' not in k and '{' not in k and '<' not in k)
        self.assertEqual(lang.find(awmlib.keys(key)), awmlib.keys(WORDS['ja'][key]))

    def test_english_and_a_broken_choice(self):
        lang.load('en')
        self.assertIsNone(lang.find('Settings'))
        for wrong in ('xx', 5, None, ['fr']):
            with mock.patch.object(awmlib, 'prefs', return_value={'language': wrong}):
                self.assertEqual(lang.chosen(), 'en')

    def test_words_for_the_lock_screen(self):
        source = (ROOT / 'lib/eye/lock.c').read_text() if (ROOT / 'lib/eye/lock.c').exists() else None
        for code in CODES:
            lang.load(code)
            lines = lang.lock_words().split('\n')
            self.assertEqual(len(lines), 6 + 1 + 7 + 12, code)
            self.assertTrue(all(line and len(line.encode()) <= 150 for line in lines), code)
            self.assertIn('{#0}', lines[5])
            self.assertEqual(sorted(re.findall('%.', lines[6])), ['%A', '%B', '%e'], code)
            for english in lang.LOCK if source else ():
                self.assertIn(f'"{english}"', source)
        with mock.patch.object(awmlib, 'prefs', return_value={'language': 'ja'}), \
             mock.patch.object(lang, 'lock_words', side_effect=RuntimeError):
            self.assertEqual(awmlib.lock_words(), {})
        with mock.patch.object(awmlib, 'prefs', return_value={}):
            self.assertEqual(awmlib.lock_words(), {})

    def test_letters_for_the_bar(self):
        lang.load('fr')
        letters = re.search(r'letters\[\] = "(\w+)"', (ROOT / 'lib/eye/strip.c').read_text())[1]
        for name in DATES['fr']['days'] + DATES['fr']['short']:
            self.assertLessEqual(set(lang.bare(name.upper().replace('.', ''))), set(letters), name)

    def test_alpha_ignores_accents_and_case(self):
        self.assertEqual(lang.alpha('Éclair'), 'eclair')
        self.assertEqual(lang.alpha('über'), 'uber')
        self.assertEqual(sorted(['Zèbre', 'apple', 'Éclair', 'b'], key=lang.alpha), ['apple', 'b', 'Éclair', 'Zèbre'])


if __name__ == '__main__':
    unittest.main()
