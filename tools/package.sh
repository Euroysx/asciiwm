#!/bin/bash
set -euo pipefail
src=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
out=${1:?folder for the package}
[[ $EUID == 0 && ( -n ${CI:-} || -n ${AWM_THROWAWAY:-} ) ]] || { echo 'For a throwaway container only' >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$src/compositor/Cargo.toml" | head -n1)
url=https://github.com/Euroysx/asciiwm
about='Infinite canvas Wayland compositor drawn in characters'
longer='AsciiWm runs in a window of the desktop you have, or as the window manager itself. Its scenes, bar, cards and title bars are drawn with characters.'

manager=$("$src/lib/deps.sh" command); manager=${manager%% *}
case $manager in
  apt-get)
    tools=(dpkg-dev)
    needs=(bash coreutils playerctl pulseaudio-utils util-linux python3 python3-gi python3-gi-cairo python3-cairo gir1.2-gtk-4.0 gir1.2-gtk4layershell-1.0
      libgtk4-layer-shell0 libegl1 libgles2 libgl1-mesa-dri libwayland-egl1 libwayland-cursor0 libxkbcommon0 dbus-daemon dbus-bin wl-clipboard fuzzel foot
      libnotify-bin fonts-dejavu-core grim tzdata xwayland)
    extra=(swayidle ffmpeg wireplumber brightnessctl)
    ours=''
    if [[ $(. /etc/os-release; echo "${UBUNTU_CODENAME:-}") == noble ]]; then
      ours='libgtk4-layer-shell0, gir1.2-gtk4layershell-1.0'
      for k in "${!needs[@]}"; do case ${needs[k]} in gir1.2-gtk4layershell-1.0) needs[k]=libgtk-4-1 ;; libgtk4-layer-shell0) needs[k]=libwayland-client0 ;; esac; done
    fi ;;
  dnf)
    tools=(rpm-build)
    needs=(bash coreutils playerctl pulseaudio-utils util-linux python3 python3-gobject python3-cairo gobject-introspection gtk4 gtk4-layer-shell mesa-libEGL mesa-libGLES mesa-dri-drivers
      libwayland-egl libwayland-cursor dbus-daemon dbus-tools wl-clipboard fuzzel foot libnotify dejavu-sans-mono-fonts grim tzdata
      xorg-x11-server-Xwayland xwayland-satellite)
    extra=(swayidle ffmpeg-free wireplumber brightnessctl) ;;
  zypper)
    tools=(rpm-build)
    needs=(bash coreutils playerctl pulseaudio-utils util-linux python3 python3-gobject python3-gobject-Gdk python3-gobject-cairo python3-pycairo typelib-1_0-Gtk-4_0
      typelib-1_0-Gtk4LayerShell-1_0 Mesa-libEGL1 Mesa-libGLESv2-2 Mesa-dri libwayland-egl1 libwayland-cursor0 dbus-1-daemon dbus-1-tools
      wl-clipboard fuzzel foot libnotify-tools dejavu-fonts grim timezone xwayland xwayland-satellite)
    extra=(swayidle ffmpeg wireplumber brightnessctl) ;;
  apk)
    tools=(abuild)
    needs=(bash coreutils playerctl pulseaudio-utils flock util-linux-misc setpriv python3 py3-gobject3 py3-cairo gtk4.0 gtk4-layer-shell mesa-egl mesa-gles mesa-dri-gallium
      wayland-libs-egl wayland-libs-cursor dbus wl-clipboard fuzzel foot libnotify font-dejavu grim tzdata xwayland xwayland-satellite)
    extra=() ;;
  xbps-install)
    tools=(binutils)
    needs=(bash coreutils playerctl pulseaudio-utils util-linux python3 python3-gobject python3-cairo gtk4 gtk4-layer-shell libdisplay-info libgbm libseat eudev-libudev libinput
      libxkbcommon pam-libs cairo json-c wayland mesa-dri libglvnd dbus wl-clipboard fuzzel foot libnotify dejavu-fonts-ttf grim tzdata
      xorg-server-xwayland xwayland-satellite)
    extra=() ;;
  *) echo "No package format for $manager here. Arch has the AUR." >&2; exit 1 ;;
esac

for try in 1 2 3 4; do
  if "$src/lib/deps.sh" install </dev/null; then break; fi
  [[ $try != 4 ]] || exit 1
  sleep $((try * 30))
done
case $manager in
  apt-get) apt-get install -y --no-install-recommends "${tools[@]}" ;;
  dnf) dnf install -y "${tools[@]}" ;;
  zypper) zypper --non-interactive install --no-recommends --force-resolution "${tools[@]}" ;;
  apk) apk add "${tools[@]}" ;;
  xbps-install) xbps-install -y "${tools[@]}" ;;
esac

if command -v useradd >/dev/null; then useradd -m you; else adduser -D you; fi
work=/home/you
cp -R "$src" $work/src
chown -R you $work/src
cat > $work/job.sh <<'JOB'
set -euo pipefail
cd ~/src
./setup.sh --build-only --prefix ~/root --cache ~/cache
if [[ $(lib/deps.sh command) == apt-get* ]]; then
  if [[ ! -x ~/root/xwayland-satellite || ! -s ~/root/xwayland-satellite.LICENSE ]]; then
    [[ ! -f ~/cache/satellite.log ]] || tail -n 50 ~/cache/satellite.log >&2
    echo 'The Debian package needs xwayland-satellite and its license' >&2
    exit 1
  fi
  strip ~/root/xwayland-satellite
  lib/stage.sh ~/dest ~/cache/out/asciiwm ~/root/xwayland-satellite
else
  lib/stage.sh ~/dest ~/cache/out/asciiwm
fi
strip ~/dest/usr/lib/asciiwm/prebuilt/{asciiwm,eye-render,awm-lock,awm-login,awm-night,bar-strip.so}
JOB
chmod 644 $work/job.sh
su -s /bin/bash you -c "env -i HOME=$work USER=you PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 ${AWM_BUILD_JOBS:+AWM_BUILD_JOBS=$AWM_BUILD_JOBS} bash $work/job.sh"
dest=$work/dest
chown -R root:root $dest
chmod -R u=rwX,go=rX $dest
programs=("$dest"/usr/lib/asciiwm/prebuilt/{asciiwm,eye-render,awm-lock,awm-login,awm-night,bar-strip.so})
docs(){
  install -Dm644 -t "$dest$1" "$src/README.md" "$src/CHANGELOG.md" "$src/docs/GUIDE.md" "$src/NOTICE" "$src/LICENSE"
}
. /etc/os-release
mkdir -p "$out"
list(){ local IFS=,; printf '%s' "$*" | sed 's/,/, /g'; }

case $manager in
  apt-get)
    programs+=("$dest/usr/lib/asciiwm/prebuilt/xwayland-satellite")
    docs /usr/share/doc/asciiwm
    { echo 'Upstream: '$url; echo 'License: GPL-3.0-or-later, the whole text is in /usr/share/common-licenses/GPL-3'; echo; cat "$src/NOTICE"; } > $dest/usr/share/doc/asciiwm/copyright
    rm $dest/usr/share/doc/asciiwm/LICENSE
    mkdir -p $work/deb/debian; cd $work/deb
    printf 'Source: asciiwm\n\nPackage: asciiwm\nArchitecture: any\n' > debian/control
    libs=$(dpkg-shlibdeps -O "${programs[@]}" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
    [[ -n $libs ]] || { echo 'dpkg-shlibdeps found nothing' >&2; exit 1; }
    arch=$(dpkg --print-architecture)
    if [[ -n $ours ]]; then "$src/lib/layer-shell.sh" build $dest; fi
    mkdir $dest/DEBIAN
    cat > $dest/DEBIAN/control <<CONTROL
Package: asciiwm
Version: $version-1~$ID$VERSION_ID
Architecture: $arch
Maintainer: Euroysx <86921629+Euroysx@users.noreply.github.com>
Installed-Size: $(du -sk --exclude=DEBIAN $dest | cut -f1)
Depends: $libs, $(list "${needs[@]}")
Recommends: $(list "${extra[@]}")
Suggests: greetd, fonts-noto-cjk${ours:+
Provides: $ours
Conflicts: $ours, asciiwm-layer-shell
Replaces: $ours, asciiwm-layer-shell}
Section: x11
Priority: optional
Homepage: $url
Description: $about
 $longer
CONTROL
    dpkg-deb --root-owner-group -Zxz --build $dest "$out/asciiwm_${version}_$ID${VERSION_ID}_$arch.deb" ;;
  dnf|zypper)
    docs /usr/share/doc/asciiwm
    { cat <<SPEC
Name: asciiwm
Version: $version
Release: 1%{?dist}
Summary: $about
License: GPL-3.0-or-later
URL: $url
Requires: $(list "${needs[@]}")
Recommends: $(list "${extra[@]}")
Suggests: greetd
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
%description
$longer
%install
cp -a $dest/. %{buildroot}/
%files
SPEC
      echo '/usr/lib/asciiwm'
      find $dest/usr/bin $dest/usr/share -type f -o -type l | sed "s|^$dest||"
      echo '%dir /usr/share/doc/asciiwm'
    } > $work/asciiwm.spec
    rpmbuild -bb --define "_topdir $work/rpm" $work/asciiwm.spec
    arch=$(uname -m)
    case $ID in fedora) name=fedora$VERSION_ID ;; *) name=${ID##*-} ;; esac
    cp $work/rpm/RPMS/"$arch"/asciiwm-*.rpm "$out/asciiwm-$version.$name.$arch.rpm" ;;
  apk)
    install -Dm644 "$src/NOTICE" $dest/usr/share/licenses/asciiwm/NOTICE
    mkdir -p $work/apk/asciiwm; cd $work/apk/asciiwm
    cat > APKBUILD <<APKBUILD
# Maintainer: Euroysx <86921629+Euroysx@users.noreply.github.com>
pkgname=asciiwm
pkgver=$version
pkgrel=0
pkgdesc="$about"
url="$url"
arch="x86_64 aarch64"
license="GPL-3.0-or-later"
depends="${needs[*]}"
options="!check !strip"
builddir="\$srcdir"
build() { :; }
package() {
	mkdir -p "\$pkgdir"
	cp -a $dest/. "\$pkgdir"/
}
APKBUILD
    abuild-keygen -a -n
    find ~ -path '*abuild/*.pub' -exec cp {} /etc/apk/keys/ \;
    REPODEST=$work/repo abuild -F -r
    cp "$(find $work/repo -name "asciiwm-$version-r0.apk" | head -n1)" "$out/asciiwm-$version.alpine.$(uname -m).apk" ;;
  xbps-install)
    docs /usr/share/doc/asciiwm
    cd $work
    arch=$(xbps-uhelper arch)
    libs=$(objdump -p "${programs[@]}" | awk '$1 == "NEEDED" {print $2}' | sort -u | tr '\n' ' ')
    xbps-create -A "$arch" -n "asciiwm-${version}_1" -s "$about" -S "$longer" -H "$url" -l GPL-3.0-or-later \
      -m 'Euroysx <86921629+Euroysx@users.noreply.github.com>' --shlib-requires "$libs" \
      -D "$(printf '%s>=0 ' "${needs[@]}")" $dest
    cp "asciiwm-${version}_1.$arch.xbps" "$out/" ;;
esac
ls -l "$out"
