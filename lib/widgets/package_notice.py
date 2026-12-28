from pathlib import Path
import subprocess
import sys


class PackageNotice:
    def __init__(self, root, lock=Path('/var/lib/pacman/db.lck')):
        self.lock = lock
        self.receipt = root / '.package'
        self.candidate = self.notified = None

    def poll(self):
        try:
            folder, active, _ = self.receipt.read_text().splitlines()
            if self.lock.exists():
                return
            installed = (Path(folder) / 'package.id').read_text().strip()
            if installed == active or not installed:
                self.candidate = self.notified = None
                return
            if installed != self.candidate:
                self.candidate = installed
                return
            if installed != self.notified:
                subprocess.Popen([sys.executable, self.receipt.parent / 'widgets/config_offer.py',
                                  'update', folder, installed], close_fds=True)
                self.notified = installed
        except (OSError, ValueError, subprocess.SubprocessError):
            return