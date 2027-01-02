import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / 'lib'))
from widgets import desktop_data as dd


class CpuPower(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        base = Path(temp.name)
        self.enterContext(mock.patch.dict(os.environ, XDG_RUNTIME_DIR=str(base)))
        for zone in ('CPU_PACKAGE', 'CPU_FIRMWARE'):
            folder = base / zone
            self.enterContext(mock.patch.object(dd, zone, folder))
            folder.mkdir()
            for key, value in [('name', 'package-0'), ('enabled', '1'), ('constraint_0_name', 'long_term'),
                               (dd.CPU_LIMIT, '55000000'), ('constraint_1_power_limit_uw', '115000000')]:
                (folder / key).write_text(value)
        self.cap = dd.CPU_PACKAGE / dd.CPU_LIMIT

    def test_lower_change_and_restore(self):
        before = dd.cpu_power()
        self.assertTrue(dd.set_cpu_power(80, before))
        self.assertEqual(dd.cpu_power(), (44_000_000, 55_000_000, 55_000_000))
        self.assertTrue(dd.set_cpu_power(50, dd.cpu_power()))
        self.assertEqual(int(self.cap.read_text()), 27_500_000)
        self.assertTrue(dd.set_cpu_power(100, dd.cpu_power()))
        self.assertEqual(before, dd.cpu_power())
        self.assertFalse(dd._cap_record().exists())
        self.assertEqual((dd.CPU_PACKAGE / 'constraint_1_power_limit_uw').read_text(), '115000000')
        self.assertEqual((dd.CPU_FIRMWARE / dd.CPU_LIMIT).read_text(), '55000000')

    def test_external_limit_wins(self):
        self.assertTrue(dd.set_cpu_power(80, dd.cpu_power()))
        old = dd.cpu_power()
        self.cap.write_text('32000000')
        self.assertFalse(dd.set_cpu_power(100, old))
        self.assertEqual(dd.cpu_power()[1], 32_000_000)
        self.assertTrue(dd.set_cpu_power(50, dd.cpu_power()))
        (dd.CPU_FIRMWARE / dd.CPU_LIMIT).write_text('25000000')
        self.assertTrue(dd.set_cpu_power(100, dd.cpu_power()))
        self.assertEqual(int(self.cap.read_text()), 25_000_000)

    def test_unsupported_hardware_and_permissions(self):
        with mock.patch.object(dd, '_write_cap', return_value=False):
            self.assertFalse(dd.set_cpu_power(75, dd.cpu_power()))
        self.assertFalse(dd._cap_record().exists())
        for percent in (19, 101, 0, -10, True, 75.5):
            self.assertFalse(dd.set_cpu_power(percent, dd.cpu_power()))
        self.assertEqual(self.cap.read_text(), '55000000')
        (dd.CPU_PACKAGE / 'constraint_0_name').write_text('short_term')
        self.assertIsNone(dd.cpu_power())
        self.cap.unlink()
        self.assertIsNone(dd.cpu_power())
