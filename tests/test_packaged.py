"""The commands of a distribution package: each user gets a folder, and updates reach it."""
import fcntl
import os
import tomllib
from unittest import mock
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
        for name in ('asciiwm', 'eye-render', 'bar-strip.so', 'awm-lock', 'awm-login', 'awm-night'):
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

    def test_package_supplies_the_x11_bridge_before_rendering_config(self):
        bridge = self.share/'prebuilt/xwayland-satellite'
        shutil.copy2(self.share/'prebuilt/asciiwm', bridge)
        got = self.call('asciiwm', '--version')
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertTrue((self.root/'xwayland-satellite').samefile(bridge))
        section = tomllib.loads((self.root/'config.toml').read_text())['xwayland']
        self.assertTrue(section['enabled'])
        self.assertTrue(Path(section['path']).samefile(bridge))
        (self.root/'xwayland-satellite').unlink()
        got = self.call('asciiwm', '--version')
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertTrue(Path(section['path']).samefile(bridge))
        self.assertNotIn('preparing', self.call('asciiwm', '--version').stderr)

    def test_an_update_from_the_canvas_does_not_link_the_bridge_to_itself(self):
        self.call('asciiwm', '--version').check_returncode()
        bridge = self.root/'xwayland-satellite'
        bridge.unlink(missing_ok=True)
        shutil.copy2(self.share/'prebuilt/asciiwm', bridge)
        (self.root/'.package').unlink()
        sp.run([self.tmp/'bin/asciiwm', '--version'], capture_output=True, check=True, timeout=120,
               env={'HOME': str(self.home), 'PATH': f'{self.root}:/usr/bin:/bin', 'LANG': 'C.UTF-8'})
        self.assertFalse(bridge.is_symlink())
        self.assertTrue(os.access(bridge, os.X_OK))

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

    def test_live_update_switches_to_the_latest_complete_package_after_exit(self):
        self.assertEqual(self.call('asciiwm', '--version').returncode, 0)
        receipt = self.root/'.package'
        pending = self.root/'.package-pending'
        current = receipt.read_bytes()
        binary = self.share/'prebuilt/asciiwm'
        original = binary.stat()
        with (self.root/'.running').open() as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            for version in ('version123', 'version456'):
                binary.write_text(FAKE.replace('compositor', version))
                os.utime(binary, ns=(original.st_atime_ns, original.st_mtime_ns))
                got = self.call('asciiwm', '--version')
                self.assertIn(version, got.stdout)
                self.assertIn('Log out', got.stderr)
                self.assertTrue(pending.is_file())
                self.assertEqual(receipt.read_bytes(), current)
                self.assertIn('compositor msg zoom', self.call('asciiwm', 'msg', 'zoom').stdout)
        got = self.call('asciiwm', '--version')
        self.assertIn('version456', got.stdout)
        self.assertNotIn('Log out', got.stderr)
        self.assertFalse(pending.exists())
        self.assertNotEqual(current, receipt.read_bytes())

    def test_template_and_widget_update_defers_custom_config_until_user_chooses(self):
        self.assertEqual(self.call('asciiwm', '--version').returncode, 0)
        cfg = self.root/'config.toml'
        old = cfg.read_text().replace('[keybindings]', '[keybindings]\n"mod+f12" = "exec foot"')
        old = old.replace('launch alt+d', 'launch local')
        old = '\n'.join(line for line in old.splitlines() if not line.startswith('"mod+e"')) + '\n'
        cfg.write_text(old)
        template = self.share/'config/asciiwm.toml'
        template.write_text(template.read_text().replace('launch alt+b', 'launch shipped'))
        widget = self.share/'widgets/bar.py'
        widget.write_text(widget.read_text() + '\n')
        got = self.call('asciiwm', '--version')
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertIn('preparing', got.stderr)
        self.assertEqual(widget.read_bytes(), (self.root/'widgets/bar.py').read_bytes())
        keys = tomllib.loads(cfg.read_text())['keybindings']
        self.assertEqual(keys['mod+f12'], 'exec foot')
        self.assertTrue(keys['mod+d'].endswith('launch local'))
        self.assertEqual(cfg.read_text(), old)
        self.assertTrue((self.root/'.config-pending').exists())
        self.assertNotIn('mod+e', keys)
        defaults = tomllib.loads((self.root/'.package-defaults').read_text())
        self.assertTrue(defaults['keybindings']['mod+b'].endswith('launch shipped'))

    def test_failed_deploy_is_not_marked_current_and_can_retry(self):
        self.assertEqual(self.call('asciiwm', '--version').returncode, 0)
        installer = self.share/'install.sh'
        saved = installer.read_bytes()
        installer.write_bytes(saved.splitlines(keepends=True)[0] + b'exit 1\n')
        (self.share/'prebuilt/asciiwm').write_text(FAKE.replace('compositor', 'updated'))
        self.assertNotEqual(self.call('asciiwm', '--version').returncode, 0)
        self.assertEqual((self.root/'asciiwm').read_text(), FAKE)
        self.assertFalse((self.root/'.package').exists())
        installer.write_bytes(saved)
        self.assertIn('updated', self.call('asciiwm', '--version').stdout)
        (self.root/'widgets/bar.py').unlink()
        self.assertIn('preparing', self.call('asciiwm', '--version').stderr)
        self.assertTrue((self.root/'widgets/bar.py').is_file())

    def test_notice_waits_for_a_stable_build_and_does_not_repeat(self):
        import runpy
        notice = runpy.run_path(str(REPO/'lib/widgets/package_notice.py'))['PackageNotice']
        self.root.mkdir(parents=True)
        (self.root/'.package').write_text(f'{self.share}\nold\nstat\n')
        lock = self.tmp/'db.lck'
        watcher = notice(self.root, lock)
        with mock.patch.object(sp, 'Popen') as send:
            for build in ('old', 'transient', 'new'):
                (self.share/'package.id').write_text(build)
                watcher.poll()
            lock.touch()
            watcher.poll()
            send.assert_not_called()
            lock.unlink()
            watcher.poll()
            watcher.poll()
            send.assert_called_once()
            self.assertEqual(send.call_args.args[0][-3:], ['update', str(self.share), 'new'])

    def test_a_folder_of_someone_else_is_refused(self):
        self.root.mkdir(parents=True)
        (self.root/'mine').write_text('keep')
        got = self.call('asciiwm')
        self.assertNotEqual(got.returncode, 0)
        self.assertEqual([p.name for p in self.root.iterdir()], ['mine'])


if __name__ == '__main__':
    unittest.main()
