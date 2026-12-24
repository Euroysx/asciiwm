#!/bin/bash
# The entry on the login screen. Usage: login.sh status|add|remove INSTALL_DIR
# It is one small file in a system folder, so adding and removing it asks for root.
# Nothing else here does.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
what=${1:?status, add or remove} root=${2:?install directory}
# Login screens read the first; systems with a read-only /usr use the second.
if [[ -n ${AWM_SESSIONS_DIR:-} ]]; then dirs=("$AWM_SESSIONS_DIR")
else dirs=(/usr/share/wayland-sessions /usr/local/share/wayland-sessions); fi
portals=${XDG_CONFIG_HOME:-$HOME/.config}/xdg-desktop-portal/asciiwm-portals.conf

ours(){ # the entry that starts this install
  local f
  for f in "${dirs[@]/%//asciiwm.desktop}" "${dirs[@]/%//asciiwm-$(id -un).desktop}"; do
    if [[ -f $f ]] && grep -qxF "Exec=$root/session" "$f"; then printf '%s\n' "$f"; return; fi
  done
  return 1
}
as_root(){
  local tool
  if [[ -w ${dirs[0]} ]]; then "$@"; return; fi
  for tool in sudo doas run0; do
    if command -v "$tool" >/dev/null; then "$tool" "$@"; return; fi
  done
  echo 'No sudo, doas or run0 here to become root with.' >&2; return 1
}
entry(){
  printf '%s\n' '[Desktop Entry]' "Name=$1" 'Comment=An infinite canvas, drawn in characters' \
    "Exec=$root/session" 'Type=Application' 'DesktopNames=asciiwm'
}

case $what in
  status) ours ;;
  add)
    if file=$(ours); then echo "same  $file"
    else
      name=asciiwm title=AsciiWm
      for d in "${dirs[@]}"; do  # another user of this PC may have one
        if [[ -e $d/asciiwm.desktop ]]; then name=asciiwm-$(id -un) title="AsciiWm ($(id -un))"; fi
      done
      tmp=$(mktemp); trap 'rm -f "$tmp"' EXIT
      entry "$title" > "$tmp"
      done=''
      for d in "${dirs[@]}"; do
        if as_root install -Dm644 "$tmp" "$d/$name.desktop"; then done=$d/$name.desktop; break; fi
      done
      if [[ -z $done ]]; then
        printf '%s\n' "The login screen has no AsciiWm entry yet. As root, save this as ${dirs[0]}/$name.desktop:" >&2
        cat "$tmp" >&2; exit 1
      fi
      echo "write $done"
    fi
    # Which programs answer when an app wants to share the screen or open a file.
    if [[ ! -e $portals ]]; then install -Dm644 "$here/compositor/resources/asciiwm-portals.conf" "$portals"; echo "write $portals"; fi
    if [[ -e /etc/NIXOS ]]; then echo 'NixOS lists sessions in services.displayManager.sessionPackages, so the entry has to go there.' >&2; fi ;;
  remove)
    if file=$(ours); then as_root rm -- "$file"; echo "gone  $file"; fi
    if cmp -s "$here/compositor/resources/asciiwm-portals.conf" "$portals"; then rm -- "$portals"; echo "gone  $portals"; fi ;;
  *) echo 'Usage: login.sh status|add|remove INSTALL_DIR' >&2; exit 2 ;;
esac
