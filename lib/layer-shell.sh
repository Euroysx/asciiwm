#!/bin/bash
# gtk4-layer-shell for Ubuntu 24.04 and what is based on it: the one library they do not have.
# Usage: layer-shell.sh build DESTDIR   the library and its introspection, below DESTDIR/usr
#        layer-shell.sh deb FOLDER      the same as a small package; prints its path
set -euo pipefail
version=1.3.0 sum=1ebb01ab14e98afd1727f68f64981c37bd23305b1f131f5667c02b94cf593192
what=${1:?build or deb} out=$(realpath -m "${2:?folder}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

build(){ # build DESTDIR
  local lib
  lib=lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)
  curl -fsSL --retry 4 --proto '=https' -o "$tmp/source.tar.gz" "https://github.com/wmww/gtk4-layer-shell/archive/refs/tags/v$version.tar.gz"
  echo "$sum  $tmp/source.tar.gz" | sha256sum -c --quiet
  tar -xzf "$tmp/source.tar.gz" -C "$tmp"
  meson setup "$tmp/build" "$tmp/gtk4-layer-shell-$version" --prefix=/usr --libdir="$lib" --buildtype=release -Dvapi=false -Dsmoke-tests=false
  ninja -C "$tmp/build"
  DESTDIR=$tmp/all ninja -C "$tmp/build" install
  mkdir -p "$1/usr/$lib/girepository-1.0" "$1/usr/share/doc/gtk4-layer-shell"
  cp -P "$tmp/all/usr/$lib"/libgtk4-layer-shell.so.* "$1/usr/$lib/"
  cp "$tmp/all/usr/$lib"/girepository-1.0/Gtk4LayerShell-1.0.typelib "$1/usr/$lib/girepository-1.0/"
  cp "$tmp"/gtk4-layer-shell-$version/LICENSE* "$1/usr/share/doc/gtk4-layer-shell/copyright"
  strip --strip-unneeded "$1/usr/$lib"/libgtk4-layer-shell.so.*.*
}

case $what in
  build) build "$out" >&2 ;;
  deb)
    build "$tmp/deb" >&2
    mkdir -p "$tmp/deb/DEBIAN" "$out"
    cat > "$tmp/deb/DEBIAN/control" <<CONTROL
Package: asciiwm-layer-shell
Version: $version-1
Architecture: $(dpkg --print-architecture)
Maintainer: Euroysx <86921629+Euroysx@users.noreply.github.com>
Depends: libgtk-4-1, libwayland-client0
Provides: libgtk4-layer-shell0, gir1.2-gtk4layershell-1.0
Conflicts: libgtk4-layer-shell0, gir1.2-gtk4layershell-1.0
Replaces: libgtk4-layer-shell0, gir1.2-gtk4layershell-1.0
Section: libs
Priority: optional
Homepage: https://github.com/wmww/gtk4-layer-shell
Description: gtk4-layer-shell, which this version of Ubuntu does not have
 Built by the setup of AsciiWm for its bar and cards.
CONTROL
    chmod -R u=rwX,go=rX "$tmp/deb"
    file=$out/asciiwm-layer-shell_$version-1.deb
    dpkg-deb --root-owner-group --build "$tmp/deb" "$file" >&2
    echo "$file" ;;
  *) echo 'Usage: layer-shell.sh build DESTDIR | deb FOLDER' >&2; exit 2 ;;
esac
