#!/bin/bash
# The packages AsciiWm needs, by distribution. setup.sh asks before it installs any.
# Usage: deps.sh list | command | install [login]     (install needs root, or sudo, doas or run0)
# With `login` it is about the login screen only: greetd, and agreety for the text login.
set -euo pipefail

manager(){ # by name first: Debian has a game called pacman
  local id='' like='' m
  if [[ -r /etc/os-release ]]; then
    id=$(. /etc/os-release; printf '%s' "${ID:-}"); like=$(. /etc/os-release; printf '%s' "${ID_LIKE:-}")
  fi
  case " $id $like " in
    *' arch '*|*' cachyos '*|*' manjaro '*|*' endeavouros '*) m=pacman ;;
    *' debian '*|*' ubuntu '*) m=apt-get ;;
    *' fedora '*|*' rhel '*) m=dnf ;;
    *suse*) m=zypper ;;
    *' void '*) m=xbps-install ;;
    *' alpine '*|*' postmarketos '*) m=apk ;;
    *) m='' ;;
  esac
  if [[ -n $m ]] && command -v "$m" >/dev/null; then printf '%s' "$m"; return; fi
  return 1
}

# Ubuntu 24.04, Linux Mint 22 and the like have no gtk4-layer-shell: lib/layer-shell.sh builds it.
no_layer_shell(){ [[ -r /etc/os-release && $(. /etc/os-release; printf '%s' "${UBUNTU_CODENAME:-}") == noble ]]; }

packages(){
  case $1 in
    pacman) echo base-devel git curl libarchive rust pkgconf util-linux \
      libdisplay-info mesa seatd systemd-libs libinput libxkbcommon libdrm wayland pam swayidle \
      python python-gobject python-cairo gtk4 gtk4-layer-shell dbus wl-clipboard \
      fuzzel foot libnotify ttf-dejavu wayland-protocols json-c grim ffmpeg xorg-xwayland xwayland-satellite ;;
    apt-get) echo build-essential git curl ca-certificates libarchive-tools pkg-config patch util-linux xz-utils \
      libdisplay-info-dev libgbm-dev libegl1 libgles2 libgl1-mesa-dri libseat-dev libudev-dev libinput-dev \
      libxkbcommon-dev libpam0g-dev swayidle libdrm-dev libwayland-dev libwayland-bin wayland-protocols libcairo2-dev libpango1.0-dev libjson-c-dev \
      python3 tzdata python3-gi python3-gi-cairo python3-cairo gir1.2-gtk-4.0 gir1.2-gtk4layershell-1.0 libgtk4-layer-shell0 \
      dbus dbus-bin wl-clipboard fuzzel foot libnotify-bin fonts-dejavu-core grim ffmpeg ;;
    dnf) echo gcc make git curl bsdtar patch pkgconf-pkg-config util-linux diffutils findutils xz rust cargo \
      libdisplay-info-devel mesa-libgbm-devel mesa-libEGL mesa-libGLES mesa-dri-drivers libseat-devel systemd-devel \
      libinput-devel libxkbcommon-devel pam-devel swayidle libdrm-devel wayland-devel wayland-protocols-devel cairo-devel pango-devel json-c-devel \
      python3 tzdata python3-gobject python3-cairo gtk4 gtk4-layer-shell dbus-daemon wl-clipboard fuzzel foot \
      libnotify dejavu-sans-mono-fonts grim ffmpeg-free xorg-x11-server-Xwayland xwayland-satellite ;;
    zypper) echo gcc make git curl bsdtar patch pkgconf-pkg-config util-linux diffutils findutils xz rust cargo \
      libdisplay-info-devel libgbm-devel Mesa-libEGL1 Mesa-libGLESv2-2 Mesa-dri seatd-devel systemd-devel \
      libinput-devel libxkbcommon-devel pam-devel swayidle libdrm-devel wayland-devel wayland-protocols-devel cairo-devel pango-devel libjson-c-devel \
      python3 timezone python3-gobject python3-gobject-Gdk python3-gobject-cairo python3-pycairo typelib-1_0-Gtk-4_0 \
      typelib-1_0-Gtk4LayerShell-1_0 dbus-1-daemon wl-clipboard fuzzel foot libnotify-tools dejavu-fonts grim \
      ffmpeg xwayland xwayland-satellite ;;
    xbps-install) echo base-devel git curl bsdtar pkg-config util-linux xz rust cargo \
      libdisplay-info-devel libgbm-devel libseat-devel eudev-libudev-devel libinput-devel libxkbcommon-devel pam-devel swayidle libdrm-devel \
      wayland-devel wayland-protocols cairo-devel pango-devel json-c-devel mesa-dri libglvnd python3 tzdata python3-gobject python3-cairo \
      gtk4 gtk4-layer-shell dbus wl-clipboard fuzzel foot libnotify dejavu-fonts-ttf grim ffmpeg \
      xorg-server-xwayland xwayland-satellite ;;
    apk) echo bash build-base git curl libarchive-tools pkgconf patch flock coreutils findutils diffutils util-linux-misc xz rust cargo \
      libdisplay-info-dev mesa-dev mesa-egl mesa-gles mesa-dri-gallium libseat-dev eudev-dev libinput-dev \
      libxkbcommon-dev linux-pam-dev swayidle libdrm-dev wayland-dev wayland-protocols cairo-dev pango-dev json-c-dev python3 tzdata py3-gobject3 py3-cairo \
      gtk4.0 gtk4-layer-shell dbus wl-clipboard fuzzel foot libnotify font-dejavu grim ffmpeg xwayland xwayland-satellite ;;
  esac
}

login_packages(){
  case $1 in
    pacman) echo greetd greetd-agreety ;;
    *) echo greetd ;; # brings agreety along
  esac
}

install_with(){
  case $1 in
    pacman) echo pacman -S --needed ;;
    apt-get) echo apt-get install -y --no-install-recommends ;;
    dnf) echo dnf install -y ;;
    zypper) echo zypper --non-interactive install --no-recommends ;;
    xbps-install) echo xbps-install -Sy ;;
    apk) echo apk add ;;
  esac
}

as_root(){
  local tool
  if [[ $EUID == 0 ]]; then "$@"; return; fi
  for tool in sudo doas run0; do
    if command -v "$tool" >/dev/null; then "$tool" "$@"; return; fi
  done
  echo 'No sudo, doas or run0 here to become root with.' >&2; return 1
}

m=$(manager) || { echo 'No package list for this distribution. The README names what is needed.' >&2; exit 3; }
if [[ ${2:-} == login ]]; then read -ra names <<< "$(login_packages "$m")"
else
  read -ra names <<< "$(packages "$m" | tr '\n' ' ')"
  if [[ $m == apt-get ]] && no_layer_shell; then
    read -ra names <<< "$(printf '%s ' "${names[@]}" | sed 's/gir1.2-gtk4layershell-1.0 libgtk4-layer-shell0/libgtk-4-1 libgtk-4-dev meson ninja-build gobject-introspection libgirepository1.0-dev dpkg-dev/')"
  fi
fi
read -ra how <<< "$(install_with "$m")"
case ${1:-} in
  list) printf '%s\n' "${names[@]}" ;;
  command) printf '%s' "${how[*]}"; printf ' %s' "${names[@]}"; echo ;;
  install)
    if [[ $m == apt-get ]]; then as_root apt-get update; fi
    if [[ $m == pacman && ! -t 0 ]]; then how+=(--noconfirm); fi
    as_root "${how[@]}" "${names[@]}"
    if [[ $m == apt-get && ${2:-} != login ]] && no_layer_shell && ! dpkg -s asciiwm-layer-shell >/dev/null 2>&1; then
      echo 'This version of Ubuntu has no gtk4-layer-shell: building it.'
      made=$(mktemp -d); trap 'rm -rf "$made"' EXIT
      file=$("$(dirname "${BASH_SOURCE[0]}")/layer-shell.sh" deb "$made")
      as_root dpkg -i "$file"
    fi ;;
  *) echo 'Usage: deps.sh list | command | install [login]' >&2; exit 2 ;;
esac
