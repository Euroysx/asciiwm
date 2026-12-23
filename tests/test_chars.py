from pathlib import Path
import sys
import unittest

LIB = Path(__file__).resolve().parents[1] / 'lib/widgets'
sys.path.insert(0, str(LIB))
try:
    import chars
except (ImportError, ValueError):
    chars = None


@unittest.skipUnless(chars, 'needs GTK 4 and cairo')
class Signs(unittest.TestCase):
    def test_every_cell_is_inside_and_lit_from_above(self):
        for text, size in (('BUILD', 160), ('i', 24), ('Größe 名', 600)):
            cols, rows, cells = chars.plan(text, size)
            self.assertTrue(cells)
            self.assertTrue(all(0 <= c < cols and 0 <= r < rows for c, r in cells))
            for (c, r), (_ch, part) in cells.items():
                if part == 'roof':
                    self.assertNotIn(cells.get((c, r-1), ('', ''))[1], ('face', 'roof'))

    def test_a_sign_is_as_large_as_its_text(self):
        small, big = (chars.plan('PLAN', s) for s in (100, 400))
        self.assertLess(abs(small[0] - big[0]), 4)  # as many characters, only larger ones
        self.assertGreater(chars.cell(400)[0], 3 * chars.cell(100)[0])

    def test_a_blank_sign_is_empty(self):
        self.assertEqual(chars.plan(' ', 100)[2], {})

    def test_frame(self):
        self.assertEqual(chars.frame_line(5), '+---+')
        self.assertEqual(chars.frame_line(2), '++')


if __name__ == '__main__':
    unittest.main()
