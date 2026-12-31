"""Removable drives: what is plugged in, open it, let it go."""
from gi.repository import Gio, GLib


class Drives:
    def __init__(self, changed, gone, monitor=None):
        self.changed, self.gone = changed, gone
        self.monitor = monitor or Gio.VolumeMonitor.get()
        for name in ('volume-added', 'volume-removed', 'volume-changed', 'mount-added', 'mount-removed', 'drive-disconnected'):
            self.monitor.connect(name, lambda *_: self.look())
        self.names = None

    def volumes(self):
        found = []
        for volume in self.monitor.get_volumes():
            drive = volume.get_drive()
            if drive and (drive.is_removable() or drive.can_eject() or drive.can_stop()):
                found.append(volume)
        return found

    def look(self):
        names = [v.get_name() or 'USB' for v in self.volumes()]
        fresh = [n for n in names if self.names is not None and n not in self.names]
        self.names = names
        self.changed(names, fresh)
        return False

    def open(self):
        """Mount the first drive when needed, and show its files."""
        for volume in self.volumes()[:1]:
            mount = volume.get_mount()
            if mount:
                self.show(mount)
            else:
                def ready(v, result):
                    try:
                        v.mount_finish(result)
                    except GLib.Error:
                        return
                    if v.get_mount():
                        self.show(v.get_mount())
                volume.mount(Gio.MountMountFlags.NONE, Gio.MountOperation(), None, ready)

    @staticmethod
    def show(mount):
        try:
            Gio.AppInfo.launch_default_for_uri(mount.get_root().get_uri(), None)
        except GLib.Error:
            pass

    def eject(self):
        """Every drive in turn. Nothing is forced: a drive that is still written to stays."""
        done = set()
        for volume in self.volumes():
            drive, name = volume.get_drive(), volume.get_name() or 'USB'
            if drive in done:
                continue
            done.add(drive)

            def ended(source, result, finish, name=name):
                try:
                    getattr(source, finish)(result)
                    self.gone(name, True)
                except GLib.Error:
                    self.gone(name, False)
            if drive.can_stop():
                drive.stop(Gio.MountUnmountFlags.NONE, Gio.MountOperation(), None, lambda s, r, e=ended: e(s, r, 'stop_finish'))
            elif drive.can_eject():
                drive.eject_with_operation(Gio.MountUnmountFlags.NONE, Gio.MountOperation(), None,
                                           lambda s, r, e=ended: e(s, r, 'eject_with_operation_finish'))
            elif volume.get_mount():
                volume.get_mount().unmount_with_operation(Gio.MountUnmountFlags.NONE, Gio.MountOperation(), None,
                                                          lambda s, r, e=ended: e(s, r, 'unmount_with_operation_finish'))
