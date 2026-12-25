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
read -ra tune <<< "${CPPFLAGS:-} ${CFLAGS:--O2} ${LDFLAGS:-}"  # packagers bring their own
t=$(mktemp -d "$root/.build-eye.XXXXXXXX")
trap 'rm -rf -- "$t"' EXIT
stable=$(pkg-config --variable=pkgdatadir wayland-protocols)/stable
wayland-scanner client-header "$here/layer.xml" "$t/layer.h"
wayland-scanner private-code "$here/layer.xml" "$t/layer.c"
wayland-scanner private-code "$stable/xdg-shell/xdg-shell.xml" "$t/shell.c"
wayland-scanner client-header "$stable/viewporter/viewporter.xml" "$t/viewporter.h"
wayland-scanner private-code "$stable/viewporter/viewporter.xml" "$t/viewporter.c"
read -ra flags <<< "$(pkg-config --cflags --libs wayland-client cairo json-c)"
cc "${tune[@]}" -Wall -fno-math-errno -I"$t" "$here/eye.c" "$t/layer.c" "$t/shell.c" "$t/viewporter.c" "${flags[@]}" -lm -o "$t/eye-render"
# The status bar's characters: a small library its Python side loads.
cc "${tune[@]}" -Wall -fno-math-errno -fvisibility=hidden -shared -fPIC "$here/strip.c" "${flags[@]}" -lm -o "$t/bar-strip.so"
# The lock screen, for any desktop with ext-session-lock. Without PAM another program has to do it.
session=$(pkg-config --variable=pkgdatadir wayland-protocols)/staging/ext-session-lock/ext-session-lock-v1.xml
if [[ -f $session ]] && pkg-config --exists xkbcommon wayland-cursor &&
   printf '%s\n' '#include <security/pam_appl.h>' | cc -E - >/dev/null 2>&1; then
  wayland-scanner client-header "$session" "$t/lock-protocol.h"
  wayland-scanner private-code "$session" "$t/lock-protocol.c"
  read -ra more <<< "$(pkg-config --cflags --libs wayland-client wayland-cursor cairo xkbcommon)"
  words=()  # GTK brings Pango along; without its headers the lock screen speaks English
  if pkg-config --exists pangocairo; then read -ra words <<< "-DWORDS $(pkg-config --cflags --libs pangocairo)"; fi
  cc "${tune[@]}" -Wall -fno-math-errno -I"$t" "$here/lock.c" "$t/lock-protocol.c" "$t/viewporter.c" "${more[@]}" "${words[@]}" -lpam -lm -o "$t/awm-lock"
  chmod 755 "$t/awm-lock"
  mv -f "$t/awm-lock" "$root/awm-lock"
  # The same drawing as a login screen, for greetd. `awm login on` copies it to where root keeps it.
  cc "${tune[@]}" -Wall -fno-math-errno -DLOGIN -DAWM_LOGIN_RUN='"/usr/local/lib/awm-login/run"' -I"$t" "$here/lock.c" "$t/lock-protocol.c" "$t/viewporter.c" \
    "${more[@]}" $(pkg-config --cflags --libs json-c) -lm -o "$t/awm-login"
  chmod 755 "$t/awm-login"
  mv -f "$t/awm-login" "$root/awm-login"
else
  printf '%s\n' 'Lock screen: not built (install the PAM and xkbcommon headers); swaylock, gtklock, waylock or hyprlock is used if present' >&2
fi
if ! cmp -s "$t/bar-strip.so" "$root/bar-strip.so"; then
  mv -f "$t/bar-strip.so" "$root/bar-strip.so"
fi
if ! cmp -s "$t/eye-render" "$root/eye-render"; then
  chmod 755 "$t/eye-render"
  mv -f "$t/eye-render" "$root/eye-render"
fi
