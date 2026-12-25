#!/bin/bash
# Unwire only the chosen install. Keep profiles and configuration recoverable.
set -euo pipefail
die(){ printf '%s\n' "$*" >&2; exit 1; }
base=${XDG_DATA_HOME:-$HOME/.local/share}
root=$base/asciiwm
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
  root=$base/asciiwm-hypr
else
  [[ $root != "$base/asciiwm-hypr" && -f $root/.standalone ]] || die 'Not a standalone installation'
fi
[[ $root == "$(realpath -m "$root")" && $root != / && $root != "$HOME" && -O $root ]] || die 'Unsafe target'
[[ -f $root/.asciiwm-install && -f $root/.awm-setup-owner && ! -L $root/.awm-setup-owner && $(<"$root/.awm-setup-owner") == "$root" ]] || die 'Not a managed AsciiWm installation'
[[ -f $root/.running && ! -L $root/.running ]] || die 'Missing lock file'
exec 9<"$root/.running"
flock -n 9 || die 'Canvas or setup still running. Close it first; as the window manager, log out and use another desktop or a text console.'
if ((hypr)); then
  status=$(systemctl --user is-active asciiwm.service 2>/dev/null || :)
  [[ $status == inactive || $status == failed ]] || die 'Check the user bus and close AsciiWm first'
  for name in awm awmw; do
    file=$HOME/.local/bin/$name
    [[ ! -L $file ]] && cmp -s "$root/$name" "$file" || die "Changed CLI: $file. Stopped."
  done
  "$root/rollback" --check
fi
if [[ $(readlink /etc/systemd/system/display-manager.service 2>/dev/null) == */awm-login.service && $(stat -c %u /var/lib/awm-login/look 2>/dev/null) == "$EUID" ]]; then
  die "AsciiWm is this computer's login screen. First bring back the one before it: $root/awm login off"
fi
if ((check)); then printf 'Safe to archive: %s\n' "$root"; exit 0; fi
if ((hypr)); then
  "$root/rollback"
  rm -- "$HOME/.local/bin/awm" "$HOME/.local/bin/awmw"
  link=$HOME/.local/bin/awmfetch
  if [[ -L $link && $(readlink "$link") == "$root/awmfetch" ]]; then rm -- "$link"; fi
fi
# First what needs root: when that is refused, everything stays as it is.
if ((!hypr)); then "$(dirname "${BASH_SOURCE[0]}")/lib/login.sh" remove "$root" || die 'The entry on the login screen is still there, so nothing was removed.'; fi
backup=$(mktemp -d "$root.removed.XXXXXXXX")
mv -T -- "$root" "$backup/install"
printf 'Uninstalled. Files preserved at %s/install; build cache unchanged.\n' "$backup"
