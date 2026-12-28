import fcntl
import os
from pathlib import Path
import subprocess
import sys

import file_icons

ROOT = Path(__file__).resolve().parents[1]
PENDING = ROOT / '.file-icons-pending'
QUESTION = 'Use ASCII file and folder icons in all supported file managers?'
DETAIL = 'This changes the GTK and Qt icon theme for your account. Reopen file managers to see it. Undo with awm icons off.'


def dialog(question, detail, choices, title='AsciiWm Files'):
    import gi

    gi.require_version('Gtk', '4.0')
    from gi.repository import Gdk, GLib, Gtk

    Gtk.init()
    if not Gdk.Display.get_default():
        return None
    loop = GLib.MainLoop()
    selected = False
    box = Gtk.MessageDialog(text=question, secondary_text=detail, modal=True)
    box.set_title(title)
    box.add_button(choices[0], Gtk.ResponseType.CANCEL)
    if len(choices) > 1:
        box.add_button(choices[1], Gtk.ResponseType.YES)
    box.set_default_response(Gtk.ResponseType.CANCEL)

    def finish(window, response):
        nonlocal selected
        selected = response == Gtk.ResponseType.YES
        window.destroy()
        loop.quit()

    box.connect('response', finish)
    box.present()
    loop.run()
    return selected


def ask(mode):
    if os.geteuid() == 0:
        return
    if mode in ('setup', 'defer'):
        file_icons.write(PENDING, os.urandom(8).hex())
    if mode == 'defer' or not PENDING.is_file():
        return
    if mode != 'gui' and not (sys.stdin.isatty() and sys.stdout.isatty()):
        return
    with (ROOT / '.file-icons-ask.lock').open('a') as guard:
        try:
            fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return
        if not PENDING.is_file():
            return
        generation = PENDING.read_text()
        if mode == 'gui':
            sys.path.insert(0, str(ROOT))
            import lang

            lang.load(lang.chosen())
            answer = dialog(
                lang.t(QUESTION), lang.t(DETAIL), [lang.t('Keep current theme'), lang.t('Use ASCII icons')]
            )
            if answer is None:
                return
        else:
            print(DETAIL)
            try:
                answer = input(QUESTION + ' [y/N] ').strip().lower() in ('y', 'yes')
            except EOFError:
                return
        if not PENDING.is_file() or generation != PENDING.read_text():
            return
        if answer:
            try:
                file_icons.switch('on')
            except (OSError, RuntimeError, ImportError, ValueError, subprocess.SubprocessError) as error:
                if mode == 'gui':
                    dialog('AsciiWm Files', str(error), ['OK'])
                else:
                    print('Could not apply ASCII icons:', error, file=sys.stderr)
                return
            print('ASCII icons enabled. Reopen file managers. Undo with awm icons off.')
        PENDING.unlink(missing_ok=True)


if __name__ == '__main__':
    import config_offer
    mode = sys.argv[1]
    changed = config_offer.run(mode)
    ask(mode)
    if changed and mode == 'gui':
        config_offer.restart()
