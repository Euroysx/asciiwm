#!/bin/bash
# Optional pointer-following layer. Keep JPEGs as working fallbacks.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=${1:?install root required}
if ! command -v cc >/dev/null || ! command -v wayland-scanner >/dev/null || ! command -v pkg-config >/dev/null ||
   ! pkg-config --exists wayland-client cairo json-c wayland-protocols; then
  printf '%s\n' 'Background and bar: plain fallback (install cc, wayland-scanner, wayland-protocols, cairo, json-c, pkg-config for tracking)' >&2
  exit 0
fi
t=$(mktemp -d "$root/.build-eye.XXXXXXXX")
trap 'rm -rf -- "$t"' EXIT
stable=$(pkg-config --variable=pkgdatadir wayland-protocols)/stable
wayland-scanner client-header "$here/layer.xml" "$t/layer.h"
wayland-scanner private-code "$here/layer.xml" "$t/layer.c"
wayland-scanner private-code "$stable/xdg-shell/xdg-shell.xml" "$t/shell.c"
wayland-scanner client-header "$stable/viewporter/viewporter.xml" "$t/viewporter.h"
wayland-scanner private-code "$stable/viewporter/viewporter.xml" "$t/viewporter.c"
read -ra flags <<< "$(pkg-config --cflags --libs wayland-client cairo json-c)"
cc -O2 -Wall -fno-math-errno -I"$t" "$here/eye.c" "$t/layer.c" "$t/shell.c" "$t/viewporter.c" "${flags[@]}" -lm -o "$t/eye-render"
# The status bar's characters: a small library its Python side loads.
cc -O2 -Wall -fno-math-errno -fvisibility=hidden -shared -fPIC "$here/strip.c" "${flags[@]}" -lm -o "$t/bar-strip.so"
if ! cmp -s "$t/bar-strip.so" "$root/bar-strip.so"; then
  mv -f "$t/bar-strip.so" "$root/bar-strip.so"
fi
if ! cmp -s "$t/eye-render" "$root/eye-render"; then
  chmod 755 "$t/eye-render"
  mv -f "$t/eye-render" "$root/eye-render"
fi
