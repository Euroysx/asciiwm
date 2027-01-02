import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / 'lib'))
from widgets import gpu_wake as gpu

PCI_CARDS = {
    'NVIDIA': ('0000:01:00.0', 'nvidia', '0x030000'), 'NVIDIA 3D': ('0000:02:00.0', 'nvidia', '0x030200'),
    'nouveau': ('0000:03:00.0', 'nouveau', '0x030000'), 'nova': ('0000:04:00.0', 'nova', '0x030000'),
    'AMD': ('0000:05:00.0', 'amdgpu', '0x030000'), 'AMD headless': ('0000:06:00.0', 'amdgpu', '0x038000'),
    'AMD Instinct': ('0000:07:00.0', 'amdgpu', '0x120000'), 'Radeon': ('0000:08:00.0', 'radeon', '0x030000'),
    'Intel': ('0000:00:02.0', 'i915', '0x030000'), 'Arc': ('0000:09:00.0', 'xe', '0x030000'),
    'long domain': ('10000:e1:00.0', 'amdgpu', '0x030000'),
}
SOC_CARDS = ('msm_dpu', 'panfrost', 'panthor', 'lima', 'v3d', 'etnaviv-gpu', 'asahi', 'powervr', 'tegra')


class GpuWake(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name).resolve()
        for name in ('pci', 'drm', 'devices', 'drivers', 'bus'):
            (self.base / name).mkdir()
        self.enterContext(patch.object(gpu, 'PCI', self.base / 'pci'))
        self.enterContext(patch.object(gpu, 'DRM', self.base / 'drm'))
        self.enterContext(patch.object(gpu.dl, 'root', return_value=self.base))
        self.enterContext(patch.object(gpu.dl, 'runtime', return_value=self.base))
        self.enterContext(patch.object(gpu.time, 'sleep'))
        ticks = iter(range(10**6))
        self.enterContext(patch.object(gpu.time, 'monotonic', side_effect=lambda: next(ticks)))
        self.nodes = 128
        self.hold = gpu.Hold(self.base)

    def device(self, name, driver='amdgpu', kind='0x030000', bus='pci', node=True, mode='auto', status='active'):
        dev = self.base / 'devices' / name
        power = dev / 'power'
        power.mkdir(parents=True)
        for folder, link, target in (('drivers', 'driver', driver), ('bus', 'subsystem', bus)):
            (self.base / folder / target).mkdir(exist_ok=True)
            (dev / link).symlink_to(self.base / folder / target)
        if bus == 'pci':
            (dev / 'class').write_text(kind)
            (self.base / 'pci' / name).symlink_to(dev)
        if node:
            render = self.base / 'drm' / f'renderD{self.nodes}'
            self.nodes += 1
            render.mkdir()
            (render / 'device').symlink_to(dev)
        (power / 'runtime_status').write_text(status)
        (power / 'control').write_text(mode)
        return power

    @staticmethod
    def modes(*cards):
        return [gpu.text(p / 'control') for p in cards]

    def again(self):
        self.hold = gpu.Hold(self.base)

    def test_every_pci_maker_and_driver(self):
        for name, (slot, driver, kind) in PCI_CARDS.items():
            with self.subTest(name):
                power = self.device(slot, driver, kind)
                self.assertIn(slot, gpu.devices())
                self.assertTrue(self.hold.wake())
                self.assertEqual(self.modes(power), ['on'])
                self.again()
                self.assertTrue(self.hold.release())
                self.assertEqual(self.modes(power), ['auto'])
        self.assertEqual(len(gpu.devices()), len(PCI_CARDS))

    def test_graphics_in_a_system_on_a_chip(self):
        cards = [self.device(f'{i}000000.gpu', driver, bus='amba' if i % 2 else 'platform')
                 for i, driver in enumerate(SOC_CARDS, 1)]
        self.assertEqual(len(gpu.devices()), len(SOC_CARDS))
        self.assertTrue(self.hold.wake())
        self.assertEqual(set(self.modes(*cards)), {'on'})
        self.again()
        self.assertTrue(self.hold.release())
        self.assertEqual(set(self.modes(*cards)), {'auto'})

    def test_card_without_a_render_node(self):
        self.device('0000:01:00.0', 'nvidia', node=False)
        self.assertEqual(list(gpu.devices()), ['0000:01:00.0'])

    def test_a_card_that_was_always_on_stays_on(self):
        mine = self.device('0000:01:00.0')
        theirs = self.device('0000:02:00.0', mode='on')
        self.assertTrue(self.hold.wake())
        self.assertTrue(self.hold.release())
        self.assertEqual(self.modes(mine, theirs), ['auto', 'on'])
        self.assertFalse(self.hold.path.exists())

    def test_what_is_left_alone(self):
        sound = self.device('0000:01:00.1', 'snd_hda_intel', '0x040300', node=False)
        others = [self.device('0000:02:00.0', 'vfio-pci'), self.device('0000:03:00.0', 'nvgrace_gpu_vfio_pci'),
                  self.device('0000:04:00.0', 'pci-stub'), self.device('0000:05:00.0', 'virtio-pci'),
                  self.device('0000:06:00.0', status='unsupported'), self.device('vgem', 'vgem', bus='platform'),
                  self.device('1-1:1.0', 'udl', bus='usb')]
        self.device('0000:07:00.0').parent.joinpath('driver').unlink()
        self.assertEqual(gpu.devices(), {})
        self.assertFalse(self.hold.wake())
        self.assertEqual(set(self.modes(sound, *others)), {'auto'})

    def test_one_bad_card_does_not_stop_the_others(self):
        good, bad = self.device('0000:01:00.0'), self.device('0000:02:00.0', status='suspended')
        self.assertFalse(self.hold.wake())
        self.assertEqual(self.hold.active, 1)
        self.assertEqual(self.modes(good, bad), ['on', 'auto'])
        self.assertEqual(self.hold.held, {'0000:01:00.0'})
        (bad / 'runtime_status').write_text('active')
        self.assertTrue(self.hold.wake())
        self.assertEqual(self.modes(good, bad), ['on', 'on'])

    def test_no_permission(self):
        power = self.device('0000:01:00.0')
        with patch.object(gpu.os, 'access', return_value=False):
            self.assertFalse(self.hold.wake())
        self.assertEqual(self.hold.active, 0)
        self.assertEqual(self.modes(power), ['auto'])

    def test_failed_restore_is_kept_for_later(self):
        power = self.device('0000:01:00.0')
        self.assertTrue(self.hold.wake())
        with patch.object(gpu, 'write', return_value=False):
            self.assertFalse(self.hold.release())
        self.again()
        self.assertTrue(self.hold.release())
        self.assertEqual(self.modes(power), ['auto'])

    def test_external_card_comes_and_goes(self):
        self.device('0000:01:00.0')
        self.assertTrue(self.hold.wake())
        late = self.device('0000:3f:00.0')
        self.assertTrue(self.hold.wake())
        self.assertEqual(self.modes(late), ['on'])
        (self.base / 'pci/0000:3f:00.0').unlink()
        (self.base / 'drm/renderD129/device').unlink()
        self.assertTrue(self.hold.wake())
        self.assertTrue(self.hold.release())

    def test_another_card_in_the_same_slot_is_not_changed(self):
        power = self.device('0000:01:00.0', mode='on')
        self.hold.path.write_text('0000:01:00.0@1')
        self.again()
        self.assertTrue(self.hold.release())
        self.assertEqual(self.modes(power), ['on'])

    def test_record_of_the_first_version(self):
        power = self.device('0000:01:00.0', mode='on')
        self.hold.path.write_text('0000:01:00.0')
        self.again()
        self.assertTrue(self.hold.release())
        self.assertEqual(self.modes(power), ['auto'])

    def test_opt_in_and_wrong_session(self):
        self.assertFalse(gpu.enabled())
        self.assertEqual(gpu.IDLE, 300)
        with patch.object(gpu.sp, 'Popen') as start:
            gpu.toggle(True)
            start.assert_called_once()
        self.assertTrue(gpu.enabled())
        with patch.object(gpu.dl, 'ipc_socket', return_value=None):
            gpu.run()
        self.assertFalse(gpu.enabled())
        self.assertEqual(gpu.message(), gpu.ERROR)


if __name__ == '__main__':
    unittest.main()
