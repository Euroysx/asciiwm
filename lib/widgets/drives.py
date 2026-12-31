"""Removable drives: what is plugged in, open it, let it go."""
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import Gio, GLib, Gtk  # noqa: E402


class Drives:
    def __init__(self, changed, gone, monitor=None, env=None):
        self.changed, self.gone, self.env = changed, gone, env or {}
        self.monitor = monitor or Gio.VolumeMonitor.get()
        for name in ('volume-added', 'volume-removed', 'volume-changed', 'mount-added', 'mount-removed', 'drive-disconnected'):
            self.monitor.connect(name, lambda *_: self.look())
        self.known = None

    def volumes(self):
        found = []
        for volume in self.monitor.get_volumes():
            drive = volume.get_drive()
            if drive and (drive.is_removable() or drive.can_eject() or drive.can_stop()):
                found.append(volume)
        return found

    def look(self):
        """The newest drive comes first: that is the one a click means."""
        there = self.volumes()
        fresh = [v for v in there if self.known is not None and v not in self.known]
        self.known = fresh + [v for v in (there if self.known is None else self.known) if v in there]
        self.changed([v.get_name() or 'USB' for v in self.known], fresh)
        return False

    def newest(self):
        return next(iter(self.known or []), None)

    def open(self, volume=None):
        """Mount the drive when needed, and show its files."""
        volume = volume or self.newest()
        if not volume:
            return
        mount = volume.get_mount()
        if mount:
            self.show(mount)
            return

        def ready(v, result):
            try:
                v.mount_finish(result)
            except GLib.Error:
                return
            if v.get_mount():
                self.show(v.get_mount())
        volume.mount(Gio.MountMountFlags.NONE, Gtk.MountOperation(), None, ready)

    def show(self, mount):
        context = Gio.AppLaunchContext()
        for name in ('GSK_RENDERER', 'GTK_A11Y'):
            if name in self.env:
                context.setenv(name, self.env[name])
            else:
                context.unsetenv(name)
        try:
            Gio.AppInfo.launch_default_for_uri(mount.get_root().get_uri(), context)
        except GLib.Error:
            pass

    def eject(self, volume=None):
        """Nothing is forced: a drive that is still written to stays."""
        volume = volume or self.newest()
        if not volume:
            return
        drive, name, mount = volume.get_drive(), volume.get_name() or 'USB', volume.get_mount()

        def ended(finish):
            def done(source, result):
                try:
                    getattr(source, finish)(result)
                except GLib.Error:
                    self.gone(name, False)
                else:
                    self.gone(name, True)
            return done
        how = Gio.MountUnmountFlags.NONE, Gtk.MountOperation(), None
        if drive and drive.can_stop():
            drive.stop(*how, ended('stop_finish'))
        elif drive and drive.can_eject():
            drive.eject_with_operation(*how, ended('eject_with_operation_finish'))
        elif mount:
            mount.unmount_with_operation(*how, ended('unmount_with_operation_finish'))
