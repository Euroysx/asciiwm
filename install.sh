#!/bin/bash
# Deploy this dotfile into the live Castle directory and wire Hyprland up.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=${CASTLE_ROOT:?Use ./setup.sh to install}
[[ -f $root/.castle-setup-owner && $(<"$root/.castle-setup-owner") == "$root" ]] || { echo "Use ./setup.sh to prepare this prefix" >&2; exit 1; }
force=${1:-}
no_hypr=0
for a in "$@"; do [[ $a == --no-hypr ]] && no_hypr=1; done
say(){ printf '%s\n' "$*"; }
[[ -f $here/config/infinitecastlevm.toml ]] || { say "run from the dotfiles checkout"; exit 1; }

# The two non-source binaries must already be in place.
for f in infinitecastlevm; do
  [[ -x $root/$f ]] || { say "missing $root/$f - run ./setup.sh"; exit 1; }
done

mkdir -p "$root"/{bin,desktop/applications,profiles}
# Notes, places and settings from before the new name. Copied once; the old ones stay.
for base in "${XDG_STATE_HOME:-$HOME/.local/state}" "${XDG_CONFIG_HOME:-$HOME/.config}"; do
  if [[ -d $base/drift && ! -e $base/castle ]]; then cp -a -- "$base/drift" "$base/castle"; say "copy  ${base#"$HOME"/}/drift to castle"; fi
done
: > "$root/.infinitecastlevm-install"     # marks a self-contained prefix install
chmod 700 "$root" "$root/profiles"

put(){ # put <src> <dst> <mode> - only when the content differs
  if [[ -f $2 ]] && cmp -s "$1" "$2" && [[ $force != --force ]]; then say "same  ${2#$HOME/}"; return; fi
  install -m "$3" "$1" "$2"; say "write ${2#$HOME/}"
}
put_tpl(){ # put_tpl <src> <dst> <mode> - placeholders become real paths
  local tmp; tmp=$(mktemp "$root/.template.XXXXXX")
  local args=()
  [[ $force == --force ]] && args+=(--reset)
  python3 "$here/lib/render_config.py" "$1" "$root" "${args[@]}" > "$tmp" || { rm -f "$tmp"; exit 1; }
  if [[ -f $2 ]] && cmp -s "$tmp" "$2" && [[ $force != --force ]]; then rm -f "$tmp"; say "same  ${2#$HOME/}"; return; fi
  if [[ $2 == "$root/config.toml" ]]; then
    "$root/infinitecastlevm" --config "$tmp" --check-config || { rm -f "$tmp"; exit 1; }
    if [[ -f $2 ]]; then cp -p -- "$2" "$2.previous"; fi
  fi
  chmod "$3" "$tmp"; mv -f "$tmp" "$2"; say "write ${2#$HOME/}"
}
put_tpl "$here/config/infinitecastlevm.toml" "$root/config.toml" 644
put "$here/config/atlas.glsl"       "$root/atlas.glsl"  644
put_tpl "$here/config/fuzzel.ini"   "$root/fuzzel.ini"  644

# Background shaders and wallpapers: compared one by one so a re-install only writes changes.
mkdir -p "$root/backgrounds"
for f in "$here"/config/backgrounds/*.{glsl,jpg}; do
  [[ -e $f ]] || continue
  put "$f" "$root/backgrounds/$(basename "$f")" 644
done
for f in launch toggle rollback; do put "$here/lib/$f" "$root/$f" 700; done
for f in upgrade.py session_bus.py snip.py keysheet.py panel.py castlelib.py widget_tools.py picker.py tour.py record.py; do
  put "$here/lib/$f" "$root/$f" 755
done
mkdir -p "$root/widgets"
for f in hud.py dock.py bar.py; do put "$here/widgets/$f" "$root/widgets/$f" 755; done
# The CLI is also reachable inside the canvas (widgets re-exec it over IPC).
put "$here/lib/eye/eye-start" "$root/eye-start" 755
bash "$here/lib/eye/build.sh" "$root"
put "$here/bin/castle"  "$root/castle"  755
put "$here/bin/castlew" "$root/castlew" 755
# Canvas widgets (clock, sessions, sysmon, focus, notes, todo, map) + the kit.
for f in "$here"/lib/widgets/*.py; do
  [[ -f $f ]] && put "$f" "$root/widgets/$(basename "$f")" 755
done

# Keep the launcher names that desktop files inside Castle resolve to.
for name in firefox code zapzap spotify visual-studio-code-electron; do
  ln -sfn ../launch "$root/bin/$name"
done

# A prefix install (CASTLE_ROOT=/somewhere) is self-contained: it must never
# repoint ~/.local/bin or the Hyprland block at itself.
default_root=${XDG_DATA_HOME:-$HOME/.local/share}/infinitecastlevm-hypr
globals=1
if [[ $root != "$default_root" ]]; then
  globals=0
  : > "$root/.standalone"
  put "$here/lib/start" "$root/start" 755
  say "skip  host wiring (prefix install into $root)"
fi

# Never replace the rollback baseline if a local edit landed inside the block.
k=$HOME/.config/hypr/custom/keybinds.lua
if ((globals)) && [[ -f $k ]] && grep -q 'BEGIN infinitecastlevm' "$k"; then
  if ((!no_hypr)); then
    cat "$root/keybinds.lua.before" "$root/binding.lua" | cmp -s - "$k" || {
      say 'custom keybinds changed; refusing to overwrite them'; exit 1;
    }
  fi
else
  put "$here/hypr/99-infinitecastlevm.lua" "$root/binding.lua" 644
fi
if ((globals && !no_hypr)) && [[ ! -f $root/keybinds.lua.before ]]; then
  install -m 644 "$k" "$root/keybinds.lua.before"; say "snapshot keybinds.lua.before"
fi

# Append the Hyprland block (idempotent) and link the toggle command.
if ((!globals)); then
  :
elif ((no_hypr)); then
  say "skip  hyprland block (--no-hypr)"
elif grep -q 'BEGIN infinitecastlevm' "$k"; then
  (
    old=$(mktemp)
    trap 'rm -f "$old"' EXIT
    cp "$root/binding.lua" "$old"
    put "$here/hypr/99-infinitecastlevm.lua" "$root/binding.lua" 644
    if ! "$root/rollback" --sync; then
      install -m 644 "$old" "$root/binding.lua"
      exit 1
    fi
  )
else
  mkdir -p "$HOME/.local/bin"
  "$root/rollback" --install
fi
if ((globals)); then
mkdir -p "$HOME/.local/bin"
ln -sfn "$root/toggle" "$HOME/.local/bin/castle-toggle"
install -m 755 "$here/bin/castle" "$HOME/.local/bin/castle"
install -m 755 "$here/bin/castlew" "$HOME/.local/bin/castlew"
fi

"$root/infinitecastlevm" --config "$root/config.toml" --check-config
if ((globals)); then "$HOME/.local/bin/castle" doctor || true; fi
say ""
say "installed into $root"
if ((globals)); then say "Ctrl + Super + D toggles the canvas; Alt + / opens the keyboard sheet"; fi
