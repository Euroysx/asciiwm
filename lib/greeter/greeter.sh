#!/bin/bash
# The login screen of this computer. Usage: greeter.sh status|before|names|on|off|update [INSTALL_DIR [USER [UNIT...]]]
# INSTALL_DIR is needed for on and update; on, off and update need root. `before` lists what greets
# people now and `names` says it in words. After `on`, UNITs are what `off` brings back, for when
# installing greetd has changed something already. `on` keeps the login screen you have installed and notes which one it
# was; `off` brings it back. Nothing that runs now is stopped: both count from the next start.
set -euo pipefail
what=${1:?status, before, names, on, off or update} root=${2:-} owner=${3:-}
PATH=$PATH:/usr/local/sbin:/usr/sbin:/sbin  # Debian keeps greetd there
lib=/usr/local/lib/awm-login keep=/var/lib/awm-login unit=awm-login.service
units=/etc/systemd/system pam=/etc/pam.d/awm-login
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
die(){ printf '%s\n' "$*" >&2; exit 1; }

current(){ # the login screens that start with the computer
  local link
  command -v systemctl >/dev/null || return 0
  if link=$(readlink "$units/display-manager.service" 2>/dev/null); then basename "$link"; fi
  systemctl list-unit-files --no-legend --state=enabled 'ly@*.service' 'ly.service' 'greetd.service' 'sddm.service' 'gdm.service' 'lightdm.service' \
    'lxdm.service' 'lemurs.service' 'emptty.service' 2>/dev/null | awk '{print $1}'
  find "$units"/*.wants -name 'ly@*.service' -printf '%f\n' 2>/dev/null || true
}
if [[ $what == status ]]; then
  if [[ $(readlink "$units/display-manager.service" 2>/dev/null) == */$unit ]]; then echo on; else echo off; exit 1; fi
  exit 0
fi
others(){ current | sort -u | grep -vx "$unit" || true; }
case $what in
  before) others; exit ;;
  names) others | sed 's/\.service$//; s/@.*//' | sort -u | paste -sd, | sed 's/,/, /g; s/\(.*\), /\1 and /'; exit ;;
esac
((EUID == 0)) || die 'This needs root.'
[[ ! -e /etc/NIXOS ]] || die 'NixOS sets its login screen in the configuration of the system: services.greetd or services.displayManager.'
command -v systemctl >/dev/null || die 'The login screen needs systemd for now.'

bring_back(){ # the login screen from before
  local u link
  if [[ -s $keep/link ]]; then # first: another one that is switched on must not take its place
    link=$(<"$keep/link")
    if [[ -f $link ]]; then ln -sfn "$link" "$units/display-manager.service"; fi
  fi
  if [[ -s $keep/before ]]; then while read -r u; do systemctl enable "$u" || true; done < "$keep/before"; fi
}
copy(){ # a new file beside the old one, then swapped: the old one may be running
  install -D -o root -g root -m "$3" "$1" "$2.new"; mv -f "$2.new" "$2"
}
files(){
  [[ -d $root ]] || die 'Which AsciiWm? Name its folder.'
  local bin
  for bin in asciiwm awm-login; do [[ -x $root/$bin ]] || die "$root/$bin is missing: run ./setup.sh first"; done
  copy "$root/asciiwm" "$lib/asciiwm" 755
  copy "$root/awm-login" "$lib/awm-login" 755
  for bin in greeter run begin greeter.sh; do copy "$here/$bin" "$lib/$bin" 755; done
  # Your keyboard, screens and pointer; none of your programs or shortcuts.
  tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT  # not local: the trap runs after this function
  sed "s|__LIB__|$lib|" "$here/config.toml" > "$tmp/plain"
  awk '/^[[:space:]]*\[/{on = /^[[:space:]]*\[\[?(input|cursor|output)[].]/} on' "$root/config.toml" > "$tmp/yours"
  { cat "$tmp/plain"; echo; cat "$tmp/yours"; } > "$tmp/config"
  "$root/asciiwm" --config "$tmp/config" --check-config >/dev/null 2>&1 || cp "$tmp/plain" "$tmp/config"
  copy "$tmp/config" "$lib/config.toml" 644
  local theme; theme=$(sed -n '/^\[cursor\]/,/^\[[^c]/s/^theme *= *"\([A-Za-z0-9_-]*\)".*/\1/p' "$tmp/config" | head -1)
  if [[ -n $theme && -d $root/icons/$theme ]]; then
    rm -rf "$lib/icons"; mkdir -p "$lib/icons"
    cp -R --no-preserve=ownership "$root/icons/$theme" "$lib/icons/"; chmod -R u=rwX,go=rX "$lib/icons"
  fi
}

case $what in
  update) [[ -d $lib ]] || die 'The login screen is not installed.'; files; echo "updated $lib" ;;
  on)
    [[ -n $owner ]] && id "$owner" >/dev/null || die 'Whose scene should it show? Name a user.'
    command -v greetd >/dev/null && command -v agreety >/dev/null || die 'Install greetd first (with agreety, its text login).'
    base=/etc/pam.d/greetd; [[ -f $base ]] || base=/etc/pam.d/login
    [[ -f $base ]] || die 'No login rules in /etc/pam.d.'
    user=''
    for u in greeter _greetd greetd; do if id "$u" >/dev/null 2>&1; then user=$u; break; fi; done
    [[ -n $user ]] || die 'greetd has no user of its own here (greeter, _greetd or greetd).'
    files
    { # the rules of greetd; your key rings open with the same password
      cat "$base"
      for m in 'pam_gnome_keyring.so' 'pam_kwallet5.so'; do
        if ! grep -q "$m" "$base" && { compgen -G "/usr/lib*/security/$m" || compgen -G "/usr/lib/*/security/$m"; } >/dev/null; then
          printf -- '-auth      optional     %s\n-session   optional     %s auto_start\n' "$m" "$m"
        fi
      done
    } > "$pam.new"; chmod 644 "$pam.new"; mv -f "$pam.new" "$pam"
    install -d -m755 "$keep"; install -d -m700 -o "$user" "$keep/state"; rm -f "$keep/state/failed"
    if [[ ! -e $keep/look ]]; then echo 'eye ff8a7a' > "$keep/look"; fi
    chown "$owner" "$keep/look"; chmod 644 "$keep/look"
    if [[ ! -e $keep/state/last ]]; then echo "$owner asciiwm.desktop" > "$keep/state/last"; chown "$user" "$keep/state/last"; fi
    cat > "$lib/greetd.toml" <<END
[general]
service = "awm-login"

[terminal]
vt = 1

[default_session]
command = "$lib/greeter"
user = "$user"
END
    cat > "$units/$unit" <<END
[Unit]
Description=AsciiWm login screen
After=systemd-user-sessions.service plymouth-quit-wait.service getty@tty1.service
Conflicts=getty@tty1.service
# If even greetd fails, there is a plain login.
OnFailure=getty@tty1.service
StartLimitIntervalSec=60
StartLimitBurst=6

[Service]
Type=simple
ExecStart=$(command -v greetd) --config $lib/greetd.toml
IgnoreSIGPIPE=no
SendSIGHUP=yes
TimeoutStopSec=30s
KeyringMode=shared
Restart=always
RestartSec=1

[Install]
Alias=display-manager.service
END
    now=$(others) old=$now
    if (($# > 3)); then old=$(printf '%s\n' "${@:4}"); fi
    if [[ -n $old ]]; then printf '%s\n' "$old" > "$keep/before"; fi
    # Debian and Ubuntu start GDM through this link alone, which `systemctl enable` cannot make again.
    link=$(readlink "$units/display-manager.service" 2>/dev/null || true)
    if [[ $link != */$unit ]]; then
      rm -f "$keep/link"
      if [[ -n $link ]] && grep -qxF "${link##*/}" <<< "$old"; then printf '%s\n' "$link" > "$keep/link"; fi
    fi
    systemctl daemon-reload
    for u in $now; do systemctl disable "$u"; done
    if [[ -L $units/display-manager.service ]]; then rm -f "$units/display-manager.service"; fi
    if ! systemctl enable "$unit"; then # never leave the computer without one
      bring_back
      die 'It could not be switched on. The login screen from before is back.'
    fi
    echo "on, from the next start. Before it: ${old//$'\n'/, }" ;;
  off)
    systemctl disable "$unit" 2>/dev/null || true
    bring_back
    systemctl daemon-reload
    echo "off, from the next start: $(paste -sd, "$keep/before" 2>/dev/null || echo 'no login screen')" ;;
  *) die 'Usage: greeter.sh status|before|names|on|off|update [INSTALL_DIR [USER [UNIT...]]]' ;;
esac
