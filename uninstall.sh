#!/bin/bash
# Unwire only the chosen install. Keep profiles and configuration recoverable.
set -euo pipefail
die(){ printf '%s\n' "$*" >&2; exit 1; }
base=${XDG_DATA_HOME:-$HOME/.local/share}
root=$base/infinitecastlevm
hypr=0; prefix=0; check=0
while (($#)); do
  case $1 in
    --check) check=1; shift ;;
    --hypr) hypr=1; shift ;;
    --prefix) root=${2:?missing prefix}; prefix=1; shift 2 ;;
    *) die 'Usage: ./uninstall.sh [--check] [--prefix DIR | --hypr]' ;;
  esac
done
[[ $EUID != 0 ]] || die 'Do not run as root'
if ((hypr)); then
  (( !prefix )) && [[ $base == "$HOME/.local/share" ]] || die 'Use --hypr alone with the default data location'
  root=$base/infinitecastlevm-hypr
else
  [[ $root != "$base/infinitecastlevm-hypr" && -f $root/.standalone ]] || die 'Not a standalone installation'
fi
[[ $root == "$(realpath -m "$root")" && $root != / && $root != "$HOME" && -O $root ]] || die 'Unsafe target'
[[ -f $root/.infinitecastlevm-install && -f $root/.castle-setup-owner && ! -L $root/.castle-setup-owner && $(<"$root/.castle-setup-owner") == "$root" ]] || die 'Not a managed InfiniteCastleVM installation'
[[ -f $root/.running && ! -L $root/.running ]] || die 'Missing lock file'
exec 9<"$root/.running"
flock -n 9 || die 'Canvas or setup still running. Close it first.'
if ((hypr)); then
  status=$(systemctl --user is-active infinitecastlevm.service 2>/dev/null || :)
  [[ $status == inactive || $status == failed ]] || die 'Check the user bus and close Castle first'
  for name in castle castlew; do
    file=$HOME/.local/bin/$name
    [[ ! -L $file ]] && cmp -s "$root/$name" "$file" || die "Changed CLI: $file. Stopped."
  done
  "$root/rollback" --check
fi
if ((check)); then printf 'Safe to archive: %s\n' "$root"; exit 0; fi
if ((hypr)); then
  "$root/rollback"
  rm -- "$HOME/.local/bin/castle" "$HOME/.local/bin/castlew"
fi
backup=$(mktemp -d "$root.removed.XXXXXXXX")
mv -T -- "$root" "$backup/install"
printf 'Uninstalled. Files preserved at %s/install; build cache unchanged.\n' "$backup"
