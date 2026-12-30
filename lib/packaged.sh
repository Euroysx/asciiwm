#!/bin/bash
set -euo pipefail
share=$(cd -- "$(dirname -- "$(readlink -f "$0")")/.." && pwd)
name=${0##*/}
if [[ -f $share/env.sh ]]; then . "$share/env.sh"; fi
die(){ printf 'AsciiWm: %s\n' "$*" >&2; exit 1; }
[[ $EUID != 0 ]] || die 'run this as a normal desktop user, not root'
root=${XDG_DATA_HOME:-$HOME/.local/share}/asciiwm
new=$share/prebuilt/asciiwm
[[ -x $new ]] || die "the package is incomplete: no $new"

stamp(){
  local id
  if [[ -s $share/package.id ]]; then
    id=$(<"$share/package.id")
  else
    id=$(cd "$share" && sha256sum prebuilt/* install.sh config/asciiwm.toml widgets/*.py lib/widgets/*.py | sha256sum)
  fi
  printf '%s\n%s\n' "$share" "$id"
  stat -c '%s %Y %i %Z' "$new"
}

refresh(){
  local expected log tmp pending=0 bridge=$share/prebuilt/xwayland-satellite
  [[ $root =~ ^/[a-zA-Z0-9_./+-]+$ && $root == "$(realpath -m "$root")" ]] || die "cannot use this folder: $root"
  mkdir -p -m700 "$root"
  [[ -O $root ]] || die "$root belongs to another user"
  exec 8<"$root"
  flock 8
  if [[ -f $root/.awm-setup-owner ]]; then
    [[ $(<"$root/.awm-setup-owner") == "$root" ]] || die "$root belongs to another installation"
  elif [[ -n $(ls -A "$root") ]]; then
    die "$root is not empty and does not belong to AsciiWm. Move it away first."
  fi
  expected=$(stamp)
  if [[ ! -x $bridge ]]; then bridge=$(type -P xwayland-satellite || :); fi
  if [[ -f $root/.package && $(<"$root/.package") == "$expected" && -x $root/asciiwm && -x $root/start &&
        ( -z $bridge || $root/xwayland-satellite -ef $bridge ) &&
        -x $root/session && -x $root/awm && -s $root/config.toml && -s $root/widgets/bar.py && -s $root/widgets/app_icons.py &&
        -s $root/widgets/config_offer.py && -s $root/.package-defaults && ! -e $root/asciiwm.next ]] &&
     { [[ $name != asciiwm || ${1:-} == msg ]] || cmp -s "$root/asciiwm" "$new"; }; then
    [[ ! -e $root/.package-pending ]] || rm -f "$root/.package-pending"
    return
  fi
  chmod 700 "$root"
  exec 9>>"$root/.running"
  if ! flock -n 9; then
    exec 9>&-
    if [[ ! -f $root/.package-pending || $(<"$root/.package-pending") != "$expected" ]]; then
      tmp=$(mktemp "$root/.pending.XXXXXX")
      printf '%s\n' "$expected" > "$tmp"
      mv -f "$tmp" "$root/.package-pending"
      pending=1
    fi
    if [[ $pending == 1 || ${1:-} == --version || ${1:-} == status ]]; then
      echo 'AsciiWm: update ready. Log out and back in, or reopen the AsciiWm window to apply it.' >&2
    fi
    if [[ $name == asciiwm && ${1:-} == --version ]]; then
      exec "$new" --version 8>&-
    fi
    return
  fi
  echo 'AsciiWm: preparing your files' >&2
  printf '%s\n' "$root" > "$root/.awm-setup-owner"
  tmp=$(mktemp "$root/.binary.XXXXXX")
  install -m755 "$new" "$tmp"
  rm -f "$root/.package"
  if [[ -f $root/asciiwm ]]; then ln -f "$root/asciiwm" "$root/.package-previous"; fi
  mv -f "$tmp" "$root/asciiwm"
  if [[ -n $bridge && ! $root/xwayland-satellite -ef $bridge ]]; then
    ln -sfn "$(realpath -e "$bridge")" "$root/xwayland-satellite"
  fi
  log=$root/.package.log
  local build=''
  if [[ -s $share/package.id ]]; then build=$(<"$share/package.id"); fi
  if ! AWM_CONFIG_BUILD="$build" AWM_PACKAGE_DEPLOY=1 AWM_SETUP_DEPLOY=1 AWM_ROOT="$root" "$share/install.sh" --no-hypr >"$log" 2>&1; then
    if [[ -f $root/.package-previous ]]; then mv -f "$root/.package-previous" "$root/asciiwm"; fi
    tail -n 20 "$log" >&2
    die "could not prepare $root. All of it: $log"
  fi
  /usr/bin/python3 "$root/widgets/icon_offer.py" defer
  [[ $(stamp) == "$expected" ]] || die 'package changed during setup, please launch again'
  rm -f "$root/.package-previous" "$root/asciiwm.next" "$root/asciiwm.next.sha256" "$root/.package-pending"
  tmp=$(mktemp "$root/.receipt.XXXXXX")
  printf '%s\n' "$expected" > "$tmp"
  mv -f "$tmp" "$root/.package"
  exec 9>&-
}

refresh "$@"
exec 8>&-
if [[ $name == asciiwm && -z ${1:-} && -t 0 && -t 1 && ( -f $root/.config-pending || -f $root/.file-icons-pending ) ]]; then
  /usr/bin/python3 "$root/widgets/icon_offer.py" terminal || echo 'AsciiWm: could not finish the update choices.' >&2
fi
case $name in
  awm|awmw|awmfetch) exec "$root/$name" "$@" ;;
esac
export AWM_PACKAGE_ENTRY=$$
case ${1:-} in
  '') exec "$root/start" ;;
  --session) exec "$root/session" ;;
  *) exec "$root/asciiwm" "$@" ;;
esac