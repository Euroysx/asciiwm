#!/bin/bash
# The commands of a distribution package: asciiwm, awm, awmw and awmfetch all start here.
# The package is read-only in /usr. AsciiWm wants a folder of its own for each user, with
# the config, profiles and notes, so this fills it and refreshes it after an update.
set -euo pipefail
share=$(cd -- "$(dirname -- "$(readlink -f "$0")")/.." && pwd)
name=${0##*/}
# Where a distribution keeps things elsewhere (NixOS), its package says so here.
if [[ -f $share/env.sh ]]; then . "$share/env.sh"; fi
die(){ printf 'AsciiWm: %s\n' "$*" >&2; exit 1; }
[[ $EUID != 0 ]] || die 'run this as a normal desktop user, not root'
root=${XDG_DATA_HOME:-$HOME/.local/share}/asciiwm
new=$share/prebuilt/asciiwm
[[ -x $new ]] || die "the package is incomplete: no $new"

refresh(){
  local stamp log
  stamp="$share $(stat -c '%s %Y' "$new")"  # on NixOS every file is from 1970, but each version has its own folder
  if [[ -f $root/.package && $(<"$root/.package") == "$stamp" ]]; then return; fi
  [[ $root =~ ^/[a-zA-Z0-9_./+-]+$ && $root == "$(realpath -m "$root")" ]] || die "cannot use this folder: $root"
  if [[ -f $root/.awm-setup-owner ]]; then
    [[ $(<"$root/.awm-setup-owner") == "$root" ]] || die "$root belongs to another installation"
  elif [[ -d $root && -n $(ls -A "$root") ]]; then
    die "$root is not empty and does not belong to AsciiWm. Move it away first."
  fi
  mkdir -p "$root"
  chmod 700 "$root"
  exec 9>>"$root/.running"
  if ! flock -n 9; then  # in use: everything stays as it is until the next start
    exec 9>&-
    return
  fi
  echo 'AsciiWm: preparing your files' >&2
  printf '%s\n' "$root" > "$root/.awm-setup-owner"
  install -m755 "$new" "$root/asciiwm.new"
  mv -f "$root/asciiwm.new" "$root/asciiwm"
  rm -f "$root/asciiwm.next" "$root/asciiwm.next.sha256"
  if command -v xwayland-satellite >/dev/null; then ln -sfn "$(command -v xwayland-satellite)" "$root/xwayland-satellite"; fi
  log=$root/.package.log
  if ! AWM_ROOT="$root" "$share/install.sh" --no-hypr >"$log" 2>&1; then
    tail -n 20 "$log" >&2
    die "could not prepare $root. All of it: $log"
  fi
  printf '%s\n' "$stamp" > "$root/.package"
  exec 9>&-
}

refresh
case $name in
  awm|awmw|awmfetch) exec "$root/$name" "$@" ;;
esac
case ${1:-} in
  '') exec "$root/start" ;;
  --session) exec "$root/session" ;;
  *) exec "$root/asciiwm" "$@" ;;
esac
