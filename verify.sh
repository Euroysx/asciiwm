#!/bin/bash
# verify.sh - prove the install is exactly what this repo says, and healthy.
set -uo pipefail
# Running from a tty, ssh or cron has no compositor environment: discover the
# live Hyprland instance instead of reporting it missing.
if [[ -z ${HYPRLAND_INSTANCE_SIGNATURE:-} ]]; then
  inst=$(find "${XDG_RUNTIME_DIR:-/run/user/$UID}/hypr" -maxdepth 1 -name '*_*_*' -printf '%T@ %f\n' 2>/dev/null | sort -rn | head -1 | cut -d' ' -f2)
  [[ -n $inst ]] && export HYPRLAND_INSTANCE_SIGNATURE=$inst
fi
if [[ -z ${WAYLAND_DISPLAY:-} ]]; then
  # the host compositor is the oldest socket still alive (wayland-1 in practice);
  # the canvas and other nested sessions come later
  wl=$(find "${XDG_RUNTIME_DIR:-/run/user/$UID}" -maxdepth 1 -name 'wayland-[0-9]*' -type s -printf '%T@ %f\n' 2>/dev/null | sort -n | head -1 | cut -d' ' -f2)
  [[ -n $wl ]] && export WAYLAND_DISPLAY=$wl
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=${AWM_ROOT:-${XDG_DATA_HOME:-$HOME/.local/share}/asciiwm}
export PATH="$root:$HOME/.local/bin:$PATH"
fail=0
GREEN=$'\033[32m ok \033[0m'; RED=$'\033[31mfail\033[0m'
ok(){ printf '[%s] %-24s %s\n' "$GREEN" "$1" "$2"; }
no(){ printf '[%s] %-24s %s\n' "$RED" "$1" "$2"; fail=$((fail + 1)); }
pass(){ if [[ $2 == 0 ]]; then ok "$1" "$3"; else no "$1" "$3"; fi; }

# 1 - every deployed file matches this repo (templates substituted)
subst(){ local t; t=$(mktemp)
  python3 "$here/lib/render_config.py" "$1" "$root" >"$t" || { rm -f "$t"; return 1; }
  printf '%s' "$t"; }
for pair in config/asciiwm.toml:config.toml config/atlas.glsl:atlas.glsl \
            config/fuzzel.ini:fuzzel.ini hypr/99-asciiwm.lua:binding.lua \
            lib/eye/eye-start:eye-start lib/launch:launch lib/toggle:toggle lib/rollback:rollback \
            lib/keysheet.py:keysheet.py lib/panel.py:panel.py \
            lib/awmlib.py:awmlib.py lib/widget_tools.py:widget_tools.py \
            lib/session_bus.py:session_bus.py lib/upgrade.py:upgrade.py lib/snip.py:snip.py lib/picker.py:picker.py lib/tour.py:tour.py lib/record.py:record.py lib/pointers.py:pointers.py bin/awm:awm bin/awmw:awmw bin/awmfetch:awmfetch \
            widgets/hud.py:widgets/hud.py widgets/dock.py:widgets/dock.py widgets/bar.py:widgets/bar.py; do
  src=${pair%%:*}; dst=${pair##*:}; tmp=$(subst "$here/$src") || { no "$dst" "template failed"; continue; }
  cmp -s "$tmp" "$root/$dst"; pass "$dst" $? "matches repo"
  rm -f "$tmp"
done

for f in "$here"/config/backgrounds/*.{glsl,jpg}; do
  [[ -e $f ]] || continue
  name=${f##*/}
  cmp -s "$f" "$root/backgrounds/$name"; pass "backgrounds/$name" $? "matches repo"
done

# 1b - every canvas widget script, and the two entry points in ~/.local/bin
for f in "$here"/lib/widgets/*.py; do
  name=$(basename "$f")
  cmp -s "$f" "$root/widgets/$name"; pass "widgets/$name" $? "matches repo"
done
prefix=0
if [[ $root != "${XDG_DATA_HOME:-$HOME/.local/share}/asciiwm-hypr" ]]; then prefix=1; fi
if ((!prefix)); then
for exe in awm awmw; do
  cmp -s "$here/bin/$exe" "$HOME/.local/bin/$exe"; pass "bin/$exe" $? "installed"
done
fi

[[ -f $root/icons/asciiwm-arrow/cursors/default ]]; pass "mouse pointers" $? "written"

# 2 - binaries
if [[ -x $root/asciiwm ]]; then ok asciiwm "$("$root/asciiwm" --version 2>&1)"; else no asciiwm "missing"; fi
if [[ -x $root/xwayland-satellite ]]; then ok xwayland-satellite "present (X11 apps)"
else ok xwayland-satellite "not installed: Wayland only"; fi

# 2b - the deployed config must not contain a path glued to its directory
if grep -qE 'asciiwm-hypr[a-zA-Z]' "$root/config.toml"; then
  no "config paths" "a __AWM_ROOT__ substitution lost its slash"
else
  ok "config paths" "every templated path has its slash"
fi

# 3 - config and Hyprland
"$root/asciiwm" --config "$root/config.toml" --check-config >/dev/null 2>&1
pass "asciiwm config" $? "--check-config"
if ((prefix)); then
  cmp -s "$here/lib/start" "$root/start" && [[ -x $root/start ]] && [[ -f $root/.standalone ]]
  pass "standalone launcher" $? "installed"
  cmp -s "$here/lib/session" "$root/session" && [[ -x $root/session ]]
  pass "session launcher" $? "installed"
  if entry=$("$here/lib/login.sh" status "$root"); then ok "login screen" "$entry"
  else ok "login screen" "no entry: AsciiWm runs in a window"; fi
fi
if ((prefix)) || [[ ${1:-} == --no-hypr ]]; then
  if ((fail)); then echo "$fail check(s) failed"; exit 1; fi
  echo "all file checks passed (no host wiring checked)"; exit 0
fi
grep -q 'BEGIN asciiwm'  "$HOME/.config/hypr/custom/keybinds.lua" 2>/dev/null
pass "hyprland block" $? "installed in custom/keybinds.lua"
# A busy compositor can drop one call; retry before declaring Hyprland absent.
hypr_ok=0
for _ in 1 2 3 4; do
  if hyprctl version >/dev/null 2>&1; then hypr_ok=1; break; fi
  sleep 0.3
done
if command -v hyprctl >/dev/null && [[ $hypr_ok == 1 ]]; then
  [[ -z $(hyprctl configerrors) ]]; pass "hyprland config" $? "no errors"
  hyprctl -j binds 2>/dev/null | grep 'AsciiWm: Toggle infinite canvas' >/dev/null
  pass "host bind" $? "Ctrl + Super + D"
  hyprctl -j layers 2>/dev/null | grep 'quickshell:bar' >/dev/null
  pass "hyprland bar" $? "still mapped"
else
  no hyprland "hyprctl not answering"
fi

# 4 - runtime, only when the canvas is up
if systemctl --user is-active --quiet asciiwm.service 2>/dev/null; then
  ok "canvas unit" "running"
  sock=$(PYTHONPATH="$root" python3 -c 'import awmlib; print(awmlib.ipc_socket() or "")')
  [[ -n $sock && -S $sock ]]; pass "ipc socket" $? "${sock:-none}"
  n=$(journalctl --user -b -u asciiwm.service -o cat --no-pager 2>/dev/null | grep -c ' ERROR ')
  [[ $n == 0 ]]; pass journal $? "$n ERROR lines"
else
  ok "canvas unit" "stopped (Ctrl + Super + D starts it)"
fi

# 5 - the way out
"$root/rollback" --check >/dev/null 2>&1
pass "revert path" $? "rollback --check passes"

echo
if ((fail)); then echo "$fail check(s) failed"; exit 1; fi
echo "all checks passed"