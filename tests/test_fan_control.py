import os
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / 'lib'))
from widgets import desktop_data as dd
from widgets import fan_control as fc


class Fans(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name).resolve()
        (self.base / 'hwmon').mkdir()
        self.enterContext(mock.patch.object(fc, 'HWMON', self.base / 'hwmon'))
        self.enterContext(mock.patch.object(fc.dl, 'runtime', return_value=self.base))
        self.start = self.enterContext(mock.patch.object(fc, 'start'))

    def chip(self, driver, count=1, mode='2', rpm='2000', labels=(), temps=()):
        chip = self.base / 'hwmon' / f'hwmon{len(list((self.base / "hwmon").iterdir()))}'
        chip.mkdir()
        (chip / 'name').write_text(driver)
        for n in range(1, count + 1):
            (chip / f'fan{n}_input').write_text(rpm)
            (chip / f'pwm{n}').write_text('90')
            (chip / f'pwm{n}_enable').write_text(mode)
        for n, text in enumerate(labels, 1):
            (chip / f'fan{n}_label').write_text(text)
        for n, heat in enumerate(temps, 1):
            (chip / f'temp{n}_input').write_text(str(heat * 1000))
        return chip

    def read(self, chip, n=1):
        return fc.text(chip / f'pwm{n}_enable'), fc.text(chip / f'pwm{n}')

    def names(self):
        return [f.name for f in fc.fans()]

    def test_names(self):
        self.chip('acer', 2)
        self.assertEqual(self.names(), ['CPU fan', 'GPU fan'])
        self.chip('dell_smm', 2, labels=('Processor Fan', 'Video Fan'))
        self.assertEqual(self.names(), ['CPU fan 1', 'CPU fan 2', 'GPU fan 1', 'GPU fan 2'])
        self.chip('thinkpad')
        self.assertEqual(self.names()[-1], 'Fan')

    def test_what_is_left_alone(self):
        self.chip('nct6798', 2, mode='5', rpm='0')
        self.chip('nct6687', 1, labels=('Pump Fan',))
        locked = self.chip('asus')
        (locked / 'pwm1').chmod(0o444)
        (self.chip('hp') / 'fan1_input').unlink()
        self.assertEqual(fc.fans(), [])

    def test_hold_and_give_back(self):
        laptop, board = self.chip('acer', 2), self.chip('nct6798', 1, mode='5')
        cpu, gpu, case = fc.fans()
        hold = fc.Hold()
        self.assertEqual(hold.follow({cpu.key: 60, case.key: 30}), [])
        self.assertEqual(self.read(laptop), ('1', '153'))
        self.assertEqual(self.read(laptop, 2), ('2', '90'))
        self.assertEqual(self.read(board), ('1', '128'))
        self.assertEqual(hold.follow({cpu.key: 100}), [])
        self.assertEqual(self.read(laptop), ('1', '255'))
        self.assertEqual(self.read(board)[0], '5')
        self.assertTrue(fc.Hold().release_all())
        self.assertEqual(self.read(laptop)[0], '2')
        self.assertEqual(fc.load('held'), {})

    def test_refused(self):
        chip = self.chip('thinkpad')
        fan = fc.fans()[0]
        with mock.patch.object(fc, 'write', side_effect=lambda p, v: p.name != 'pwm1' and bool(p.write_text(str(v)))):
            hold = fc.Hold()
            self.assertEqual(hold.follow({fan.key: 50}), [fan.key])
        self.assertEqual(self.read(chip)[0], '2')
        self.assertEqual(fc.load('held'), {})

    def test_failed_return_is_kept_for_the_next_start(self):
        chip = self.chip('acer')
        fan = fc.fans()[0]
        hold = fc.Hold()
        hold.follow({fan.key: 50})
        with mock.patch.object(fc, 'write', return_value=False):
            self.assertFalse(hold.release_all())
        self.assertEqual(fc.load('held'), {fan.key: 2})
        self.assertTrue(fc.Hold().release_all())
        self.assertEqual(self.read(chip)[0], '2')

    def test_a_fan_that_vanished_is_given_back_when_it_returns(self):
        chip = self.chip('acer')
        fan = fc.fans()[0]
        hold = fc.Hold()
        hold.follow({fan.key: 50})
        with mock.patch.object(fc, 'fans', return_value=[]):
            self.assertTrue(hold.release_all())
        self.assertEqual(fc.load('held'), {fan.key: 2})
        self.assertTrue(fc.Hold().release_all())
        self.assertEqual((self.read(chip)[0], fc.load('held')), ('2', {}))

    def test_choice_has_limits(self):
        self.chip('acer')
        key = fc.fans()[0].key
        for given, kept in ((5, 30), (64.6, 65), (400, 100)):
            fc.choose(key, given)
            self.assertEqual(fc.wanted(), {key: kept})
        self.start.reset_mock()
        fc.choose(key)
        self.assertEqual(fc.wanted(), {})
        self.start.assert_not_called()
        (fc.state() / 'want').write_text('[broken')
        self.assertEqual(fc.wanted(), {})

    def test_sudo_is_only_for_fan_files(self):
        with mock.patch.object(fc.os, 'access', return_value=False), mock.patch.object(fc.sp, 'run') as run:
            self.assertFalse(fc.write(self.base / 'pwm1', 100))
            with mock.patch.object(fc, 'DEVICES', self.base):
                self.assertFalse(fc.write(self.base / 'power', 100))
                self.assertTrue(fc.write(self.base / 'pwm1', 100))
            run.assert_called_once()

    def watched(self, during, percent=50, heat=50):
        laptop = self.chip('acer')
        sensor = self.chip('coretemp', 0, temps=(heat,)) / 'temp1_input'
        fc.choose(fc.fans()[0].key, percent)
        hold = fc.Hold()
        owner, close = os.pipe()
        pipe, poke = os.pipe()
        with mock.patch.object(fc, 'TICK', .02), mock.patch.object(fc.signal, 'signal'):
            work = threading.Thread(target=fc.watch, args=(hold, owner, pipe))
            work.start()
            until = time.monotonic() + 3
            while self.read(laptop)[0] != '1' and percent and time.monotonic() < until:
                time.sleep(.01)
            self.assertEqual(self.read(laptop)[0], '1')
            during(laptop, sensor, poke)
            time.sleep(.5)
            ended = not work.is_alive()
            os.close(close)
            work.join(3)
        self.assertFalse(work.is_alive())
        for fd in (owner, pipe, poke):
            os.close(fd)
        return laptop, hold, ended

    def test_too_hot_goes_back_to_auto(self):
        laptop, _, ended = self.watched(lambda c, sensor, p: sensor.write_text('96000'))
        self.assertTrue(ended)
        self.assertEqual(self.read(laptop)[0], '2')
        self.assertEqual((fc.wanted(), fc.note()), ({}, fc.NOTES['hot']))

    def test_full_speed_stays_when_hot(self):
        laptop, _, ended = self.watched(lambda c, sensor, p: sensor.write_text('97000'), percent=100)
        self.assertFalse(ended)
        self.assertEqual(self.read(laptop), ('1', '255'))

    def test_a_lost_sensor_goes_back_to_auto(self):
        laptop, _, ended = self.watched(lambda c, sensor, p: sensor.unlink())
        self.assertTrue(ended)
        self.assertEqual(self.read(laptop)[0], '2')
        self.assertEqual(fc.note(), fc.NOTES['error'])

    def test_new_choice_and_logout(self):
        def during(laptop, sensor, poke):
            fc.choose(fc.fans()[0].key, 80)
            os.write(poke, b'.')
        laptop, hold, ended = self.watched(during)
        self.assertFalse(ended)
        self.assertEqual(self.read(laptop), ('1', '204'))
        self.assertTrue(hold.release_all())
        self.assertEqual(self.read(laptop)[0], '2')

    def test_another_program_takes_over(self):
        laptop, hold, ended = self.watched(lambda c, s, p: (c / 'pwm1_enable').write_text('2'))
        self.assertTrue(ended)
        self.assertEqual((fc.wanted(), hold.held, fc.note()), ({}, {}, fc.TIP))

    def test_no_manual_speed_without_a_temperature(self):
        laptop = self.chip('thinkpad')
        fc.choose(fc.fans()[0].key, 50)
        pipe, poke = os.pipe()
        with mock.patch.object(fc.signal, 'signal'):
            fc.watch(fc.Hold(), pipe, pipe)
        os.close(pipe)
        os.close(poke)
        self.assertEqual(self.read(laptop)[0], '2')
        self.assertEqual(fc.note(), fc.NOTES['error'])

    def test_wrong_session(self):
        fc.choose('x', 50)
        with mock.patch.object(fc.dl, 'ipc_socket', return_value=None):
            fc.run()
        self.assertEqual((fc.wanted(), fc.status()), ({}, 'error'))
        self.assertFalse(fc.running())


class KeyboardLight(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name)

    def light(self, name, now, top):
        (self.base / name).mkdir()
        (self.base / name / 'brightness').write_text(str(now))
        (self.base / name / 'max_brightness').write_text(str(top))

    def test_levels(self):
        self.light('input3::capslock', 1, 1)
        self.assertIsNone(dd.keyboard_light(self.base))
        self.assertFalse(dd.set_keyboard_light(50, self.base))
        self.light('asus::kbd_backlight', 1, 3)
        self.light('rgb:kbd_backlight-1', 0, 255)
        self.assertEqual(dd.keyboard_light(self.base), (33, 3))
        with mock.patch.object(dd, 'cmd', return_value='') as cmd:
            self.assertTrue(dd.set_keyboard_light(66, self.base))
        self.assertEqual([c.args[-3::2] for c in cmd.call_args_list],
                         [('asus::kbd_backlight', '2'), ('rgb:kbd_backlight-1', '168')])


if __name__ == '__main__':
    unittest.main()
