#!/bin/bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=${1:?install root required}
if ! command -v cc >/dev/null || ! command -v wayland-scanner >/dev/null || ! command -v pkg-config >/dev/null ||
   ! pkg-config --exists wayland-client cairo json-c wayland-protocols; then
  printf '%s\n' 'Background and bar: plain fallback (install cc, wayland-scanner, wayland-protocols, cairo, json-c, pkg-config for tracking)' >&2
  exit 0
fi
read -ra tune <<< "${CPPFLAGS:-} ${CFLAGS:--O2} ${LDFLAGS:-}"
t=$(mktemp -d "$root/.build-eye.XXXXXXXX")
trap 'rm -rf -- "$t"' EXIT
stable=$(pkg-config --variable=pkgdatadir wayland-protocols)/stable
wayland-scanner client-header "$here/layer.xml" "$t/layer.h"
wayland-scanner private-code "$here/layer.xml" "$t/layer.c"
wayland-scanner private-code "$stable/xdg-shell/xdg-shell.xml" "$t/shell.c"
wayland-scanner client-header "$stable/viewporter/viewporter.xml" "$t/viewporter.h"
wayland-scanner private-code "$stable/viewporter/viewporter.xml" "$t/viewporter.c"
read -ra flags <<< "$(pkg-config --cflags --libs wayland-client cairo json-c)"
cc "${tune[@]}" -Wall -fno-math-errno -I"$t" "$here/eye.c" "$t/layer.c" "$t/shell.c" "$t/viewporter.c" "${flags[@]}" -O3 -ffast-math -lm -o "$t/eye-render" &
jobs=($!)
cc "${tune[@]}" -Wall -fno-math-errno -fvisibility=hidden -shared -fPIC "$here/strip.c" "${flags[@]}" -lm -o "$t/bar-strip.so"
wayland-scanner client-header "$here/gamma.xml" "$t/gamma.h"
wayland-scanner private-code "$here/gamma.xml" "$t/gamma.c"
read -ra wire <<< "$(pkg-config --cflags --libs wayland-client)"
cc "${tune[@]}" -Wall -fno-math-errno -I"$t" "$here/night.c" "$t/gamma.c" "${wire[@]}" -lm -o "$t/awm-night" &
jobs+=($!)
session=$(pkg-config --variable=pkgdatadir wayland-protocols)/staging/ext-session-lock/ext-session-lock-v1.xml
if [[ -f $session ]] && pkg-config --exists xkbcommon wayland-cursor &&
   printf '%s\n' '#include <security/pam_appl.h>' | cc -E - >/dev/null 2>&1; then
  wayland-scanner client-header "$session" "$t/lock-protocol.h"
  wayland-scanner private-code "$session" "$t/lock-protocol.c"
  read -ra more <<< "$(pkg-config --cflags --libs wayland-client wayland-cursor cairo xkbcommon)"
  words=()
  if pkg-config --exists pangocairo; then read -ra words <<< "-DWORDS $(pkg-config --cflags --libs pangocairo)"; fi
  cc "${tune[@]}" -Wall -fno-math-errno -I"$t" "$here/lock.c" "$t/lock-protocol.c" "$t/viewporter.c" "${more[@]}" "${words[@]}" -lpam -lm -o "$t/awm-lock" &
  jobs+=($!)
  "$here/colours.sh" > "$t/colours.h"
  cc "${tune[@]}" -Wall -fno-math-errno -DLOGIN -DAWM_LOGIN_RUN='"/usr/local/lib/awm-login/run"' -I"$t" "$here/lock.c" "$t/lock-protocol.c" "$t/viewporter.c" \
    "${more[@]}" $(pkg-config --cflags --libs json-c) -lm -o "$t/awm-login" &
  jobs+=($!)
else
  printf '%s\n' 'Lock screen: not built (install the PAM and xkbcommon headers); swaylock, gtklock, waylock or hyprlock is used if present' >&2
fi
built=0
for job in "${jobs[@]}"; do wait "$job" || built=1; done
((built == 0)) || exit 1
for name in awm-lock awm-login awm-night; do
  if [[ -f $t/$name ]]; then
    chmod 755 "$t/$name"
    mv -f "$t/$name" "$root/$name"
  fi
done
if ! cmp -s "$t/bar-strip.so" "$root/bar-strip.so"; then
  mv -f "$t/bar-strip.so" "$root/bar-strip.so"
fi
if ! cmp -s "$t/eye-render" "$root/eye-render"; then
  chmod 755 "$t/eye-render"
  mv -f "$t/eye-render" "$root/eye-render"
fi
