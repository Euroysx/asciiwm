"""Tie a private activation bus to the lifetime of the nested compositor."""
import select
import subprocess
import sys


def supervise(pidfd, address):
    poll = select.poll()
    poll.register(pidfd, select.POLLIN)
    with subprocess.Popen(['/usr/bin/dbus-daemon', '--session', '--nofork',
                           '--address=' + address]) as daemon:
        try:
            while daemon.poll() is None and not poll.poll(30000):
                pass
        finally:
            if daemon.poll() is None:
                daemon.terminate()
                try:
                    daemon.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    daemon.kill()


if __name__ == '__main__':
    supervise(int(sys.argv[1]), sys.argv[2])
