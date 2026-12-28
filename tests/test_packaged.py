"""The commands of a distribution package: each user gets a folder, and updates reach it."""
import os
from pathlib import Path
import shutil
import subprocess as sp
import tempfile
import unittest

REPO = Path(__file__).resolve().parent.parent
FAKE = '#!/bin/sh\necho "compositor $*"\n'


@unittest.skipIf(os.getuid() == 0, 'the commands refuse root')
@unittest.skipIf(sp.run(['/usr/bin/python3', '-c', 'import cairo'], capture_output=True).returncode,
                 'the pointers need Cairo for the Python of the system')
class Packaged(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()
        self.share, self.home = self.tmp/'lib/asciiwm', self.tmp/'home'
        self.home.mkdir()
        for name in ('bin', 'config', 'hypr', 'lib', 'widgets'):
            shutil.copytree(REPO/name, self.share/name)
        shutil.copy2(REPO/'install.sh', self.share)
        (self.share/'prebuilt').mkdir()
        for name in ('asciiwm', 'eye-render', 'bar-strip.so', 'awm-lock', 'awm-login'):
            (self.share/'prebuilt'/name).write_text(FAKE)
            (self.share/'prebuilt'/name).chmod(0o755)
        (self.tmp/'bin').mkdir()
        for name in ('asciiwm', 'awm', 'awmfetch'):
            (self.tmp/'bin'/name).symlink_to(self.share/'lib/packaged.sh')
        self.root = self.home/'.local/share/asciiwm'

    def call(self, name, *args):
        return sp.run([self.tmp/'bin'/name, *args], capture_output=True, text=True, timeout=120,
                      env={'HOME': str(self.home), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'})

    def test_first_start_fills_the_folder_and_the_second_leaves_it(self):
        got = self.call('asciiwm', 'msg', 'zoom')
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertIn('compositor msg zoom', got.stdout)
        self.assertIn('preparing', got.stderr)
        self.assertTrue((self.root/'.standalone').is_file())
        self.assertNotIn('__AWM_ROOT__', (self.root/'config.toml').read_text())
        self.assertFalse((self.home/'.local/bin').exists())
        pending = self.root/'.file-icons-pending'
        self.assertTrue(pending.is_file())
        pending.unlink()
        self.assertNotIn('preparing', self.call('asciiwm', 'msg', 'zoom').stderr)
        self.assertFalse(pending.exists())

    def test_an_update_arrives_and_keeps_the_choices(self):
        self.call('asciiwm', '--version')
        pending = self.root/'.file-icons-pending'
        pending.unlink()
        config = self.root/'config.toml'
        text = config.read_text()
        self.assertIn('\nfocus_follows_mouse = true\n', text)
        config.write_text(text.replace('\nfocus_follows_mouse = true\n', '\nfocus_follows_mouse = false\n'))
        (self.share/'prebuilt/asciiwm').write_text(FAKE + '# newer\n')
        self.assertIn('preparing', self.call('asciiwm', '--version').stderr)
        self.assertTrue(pending.is_file())
        self.assertIn('# newer', (self.root/'asciiwm').read_text())
        self.assertIn('\nfocus_follows_mouse = false\n', config.read_text())

    def test_a_package_can_bring_its_own_places(self):
        (self.share/'env.sh').write_text('export PLACE=here\n')
        (self.share/'prebuilt/asciiwm').write_text('#!/bin/sh\necho "place $PLACE"\n')
        self.assertIn('place here', self.call('asciiwm', 'x').stdout)
        self.assertEqual((self.root/'env.sh').read_text(), 'export PLACE=here\n')

    def test_the_same_file_in_another_folder_is_another_version(self):
        self.call('asciiwm', '--version')
        self.share.rename(self.tmp/'lib/newer')
        for link in (self.tmp/'bin').iterdir():
            link.unlink()
            link.symlink_to(self.tmp/'lib/newer/lib/packaged.sh')
        self.assertIn('preparing', self.call('asciiwm', '--version').stderr)

    def test_a_canvas_in_use_is_left_alone(self):
        self.call('asciiwm', '--version')
        (self.share/'prebuilt/asciiwm').write_text(FAKE + '# newer\n')
        with sp.Popen(['flock', self.root/'.running', 'sleep', '30']) as holder:
            try:
                while sp.run(['flock', '-n', self.root/'.running', 'true']).returncode == 0:
                    pass
                got = self.call('asciiwm', 'msg', 'zoom')
            finally:
                sp.run(['pkill', '-P', str(holder.pid)])
                holder.kill()
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertNotIn('# newer', (self.root/'asciiwm').read_text())

    def test_a_folder_of_someone_else_is_refused(self):
        self.root.mkdir(parents=True)
        (self.root/'mine').write_text('keep')
        got = self.call('asciiwm')
        self.assertNotEqual(got.returncode, 0)
        self.assertEqual([p.name for p in self.root.iterdir()], ['mine'])


if __name__ == '__main__':
    unittest.main()
