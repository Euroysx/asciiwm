#!/bin/bash
# A package from tools/package.sh on a system that has nothing else: install, start, use,
# update, remove. Runs as root in a throwaway container.
# Usage: ci-package.sh FOLDER_WITH_THE_PACKAGE
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
[[ $EUID == 0 && ( -n ${CI:-} || -n ${AWM_THROWAWAY:-} ) ]] || { echo 'For a throwaway container only' >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive
shopt -s nullglob
cd "${1:?folder with the package}"
found=(asciiwm*.deb asciiwm*.rpm asciiwm*.apk asciiwm*.xbps)
[[ ${#found[@]} == 1 ]] || { echo "Expected one package, found: ${found[*]}" >&2; exit 1; }
file=$PWD/${found[0]}
manager=$("$here/../lib/deps.sh" command); manager=${manager%% *}
get(){ # get PACKAGE...: a mirror can be half way through an update
  local try
  for try in 1 2 3 4; do
    case $manager in
      apt-get) apt-get update -qq && apt-get install -y --no-install-recommends "$@" && return ;;
      dnf) dnf install -y --setopt=install_weak_deps=False "$@" && return ;;
      zypper) zypper --non-interactive --no-gpg-checks install --no-recommends --allow-unsigned-rpm "$@" && return ;;
      apk) apk add --allow-untrusted "$@" && return ;;
      xbps-install) xbps-install -Sy "$@" && return ;;
    esac
    sleep $((try * 30))
  done
  return 1
}
if [[ $manager == xbps-install ]]; then
  mkdir /repo && cp "$file" /repo/ && xbps-rindex -a /repo/*.xbps
  get --repository=/repo asciiwm
else get "$file"; fi

echo '== everything it needs came with it'
bad=0
for f in /usr/lib/asciiwm/prebuilt/*; do
  if ldd "$f" 2>&1 | grep -iE 'not found|no such'; then echo "above: $f"; bad=1; fi
done
/usr/bin/python3 - <<'PY' || bad=1
import ctypes
for name in ('libEGL.so.1', 'libGLESv2.so.2', 'libwayland-egl.so.1', 'libwayland-cursor.so.0', 'libxkbcommon.so.0', 'libgtk4-layer-shell.so.0'):
    ctypes.CDLL(name)
import cairo, gi
gi.require_foreign('cairo')
for name, version in (('Gtk4LayerShell', '1.0'), ('Gtk', '4.0'), ('GdkPixbuf', '2.0'), ('Graphene', '1.0')):
    gi.require_version(name, version)
from gi.repository import GdkPixbuf, Graphene, Gtk, Gtk4LayerShell
assert Gtk.get_minor_version() >= 12 and Gtk4LayerShell.get_major_version() >= 1
PY
for tool in fuzzel foot grim wl-copy wl-paste notify-send dbus-daemon dbus-send flock; do
  command -v $tool >/dev/null || { echo "missing: $tool"; bad=1; }
done
[[ -n $(fc-list 'DejaVu Sans Mono' 2>/dev/null) ]] || { echo 'missing: the font'; bad=1; }
((bad == 0)) || exit 1

get sway
sway=$(command -v sway)  # a container may not hand out the priority some distributions give it: a copy has none
cp "$sway" "$sway.plain" && mv -f "$sway.plain" "$sway"
if command -v useradd >/dev/null; then useradd -m you; else adduser -D you; fi
install -d -o you -m700 /run/you
install -d -m1777 /tmp/.X11-unix
cp "$here/package_use.py" /home/you/
as_you(){
  su -s /bin/bash you -c "env -i HOME=/home/you USER=you PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 XDG_RUNTIME_DIR=/run/you \
    /usr/bin/python3 /home/you/package_use.py $1"
}
echo '== first start'
as_you first
echo '== after an update'
touch /usr/lib/asciiwm/prebuilt/asciiwm
as_you update

echo '== removal'
case $manager in
  apt-get) apt-get remove -y asciiwm ;;
  dnf) dnf remove -y asciiwm ;;
  zypper) zypper --non-interactive remove asciiwm ;;
  apk) apk del asciiwm ;;
  xbps-install) xbps-remove -y asciiwm ;;
esac >/dev/null
left=(/usr/lib/asciiwm /usr/bin/asciiwm /usr/bin/awm* /usr/share/applications/asciiwm* /usr/share/wayland-sessions/asciiwm*)
for f in "${left[@]}"; do if [[ -e $f || -L $f ]]; then echo "left behind: $f" >&2; exit 1; fi; done
[[ -f /home/you/.local/share/asciiwm/config.toml ]]  # what belongs to the user stays
echo "$(. /etc/os-release; echo "$PRETTY_NAME"): package OK"
