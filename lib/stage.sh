#!/bin/bash
# For people who make packages: put a built AsciiWm into a package folder.
# Usage: stage.sh DESTDIR COMPOSITOR     (nothing outside DESTDIR is written)
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
dest=${1:?package folder} binary=${2:?built compositor}
share=$dest/usr/lib/asciiwm
install -d "$share/prebuilt" "$share/compositor/resources" "$dest/usr/bin"
cp -R --no-preserve=ownership "$here"/{bin,config,hypr,lib,widgets,install.sh,verify.sh} "$share/"
find "$share" -name __pycache__ -prune -exec rm -rf {} +
install -m644 "$here/compositor/resources/asciiwm-portals.conf" "$share/compositor/resources/"
install -m755 "$binary" "$share/prebuilt/asciiwm"
bash "$here/lib/eye/build.sh" "$share/prebuilt"
for f in eye-render bar-strip.so awm-lock awm-login; do
  [[ -f $share/prebuilt/$f ]] || { echo "not built: $f" >&2; exit 1; }
done
chmod 755 "$share/lib/packaged.sh"
for name in asciiwm awm awmw awmfetch; do ln -sfn ../lib/asciiwm/lib/packaged.sh "$dest/usr/bin/$name"; done
install -Dm644 "$here/compositor/resources/asciiwm-portals.conf" "$dest/usr/share/xdg-desktop-portal/asciiwm-portals.conf"
entry(){ # entry FILE EXEC [more lines]
  install -d "$(dirname "$1")"
  printf '%s\n' '[Desktop Entry]' 'Type=Application' 'Name=AsciiWm' \
    'Comment=An infinite canvas, drawn in characters' "Exec=$2" "${@:3}" > "$1"
  chmod 644 "$1"
}
entry "$dest/usr/share/applications/asciiwm.desktop" /usr/bin/asciiwm 'Terminal=false' 'Categories=System;'
entry "$dest/usr/share/wayland-sessions/asciiwm.desktop" '/usr/bin/asciiwm --session' 'DesktopNames=asciiwm'
