import json
from pathlib import Path
import socket
import threading
import time

from gi.repository import GLib


class Frames:
    def __init__(self, path, refused):
        self.path, self.refused = str(path), refused
        self.fresh, self.waiting, self.worker, self.deaf = threading.Condition(), None, None, False

    def play(self, frame, hit, color, share=1.):
        if self.deaf:
            return
        levels = [round(max(frame[i:i+4]) * share, 3) for i in range(0, 64, 4)] if len(frame) == 64 else []
        with self.fresh:
            if self.waiting:
                hit = max(hit, self.waiting['hit'] / share)
            self.waiting = {'levels': levels, 'hit': round(min(1., hit * share), 3), 'color': color}
            if not self.worker:
                self.worker = threading.Thread(target=self.run, name='frame-beat', daemon=True)
                self.worker.start()
            self.fresh.notify()

    def take(self):
        with self.fresh:
            while not self.waiting:
                self.fresh.wait()
            beat, self.waiting = self.waiting, None
            return beat

    def run(self):
        while Path(self.path).is_socket():
            try:
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.settimeout(3)
                    sock.connect(self.path)
                    with sock.makefile('rb') as lines:
                        while True:
                            sock.sendall(json.dumps({'Beat': self.take()}).encode() + b'\n')
                            line = lines.readline()
                            if not line:
                                break
                            if b'"Err"' in line:
                                self.deaf = True
                                GLib.idle_add(self.refused)
                                return
            except OSError:
                pass
            time.sleep(1)
        with self.fresh:
            self.worker = None
