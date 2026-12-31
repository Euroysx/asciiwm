#!/bin/bash
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
dest=${1:?package folder} binary=${2:?built compositor}
share=$dest/usr/lib/asciiwm
install -d "$share/prebuilt" "$share/compositor/resources" "$dest/usr/bin"
cp -R --no-preserve=ownership "$here"/{bin,config,hypr,lib,widgets,install.sh,verify.sh} "$share/"
find "$share" -name __pycache__ -prune -exec rm -rf {} +
install -m644 "$here/compositor/resources/asciiwm-portals.conf" "$share/compositor/resources/"
install -m755 "$binary" "$share/prebuilt/asciiwm"
if [[ -n ${3:-} ]]; then
  "$3" :0 --test-listenfd-support
  install -m755 "$3" "$share/prebuilt/xwayland-satellite"
  install -Dm644 "$3.LICENSE" "$dest/usr/share/doc/asciiwm/xwayland-satellite.LICENSE"
fi
bash "$here/lib/eye/build.sh" "$share/prebuilt"
for f in eye-render bar-strip.so awm-lock awm-login awm-night; do
  [[ -f $share/prebuilt/$f ]] || { echo "not built: $f" >&2; exit 1; }
done
chmod 755 "$share/lib/packaged.sh"
(
  cd "$share"
  export LC_ALL=C
  find . -type f ! -name package.id -print0 | sort -z | xargs -0 sha256sum | sha256sum | cut -d' ' -f1 > package.id
)
for name in asciiwm awm awmw awmfetch; do ln -sfn ../lib/asciiwm/lib/packaged.sh "$dest/usr/bin/$name"; done
install -Dm644 "$here/compositor/resources/asciiwm-portals.conf" "$dest/usr/share/xdg-desktop-portal/asciiwm-portals.conf"
entry(){
  install -d "$(dirname "$1")"
  printf '%s\n' '[Desktop Entry]' 'Type=Application' 'Name=AsciiWm' \
    'Comment=An infinite canvas, drawn in characters' "Exec=$2" "${@:3}" > "$1"
  chmod 644 "$1"
}
entry "$dest/usr/share/applications/asciiwm.desktop" /usr/bin/asciiwm 'Terminal=false' 'Categories=System;'
entry "$dest/usr/share/wayland-sessions/asciiwm.desktop" '/usr/bin/asciiwm --session' 'DesktopNames=asciiwm'
