#!/bin/bash
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=${AWM_ROOT:?Use ./setup.sh to install}
[[ -f $root/.awm-setup-owner && $(<"$root/.awm-setup-owner") == "$root" ]] || { echo "Use ./setup.sh to prepare this prefix" >&2; exit 1; }
force=${1:-}
no_hypr=0
for a in "$@"; do [[ $a == --no-hypr ]] && no_hypr=1; done
say(){ printf '%s\n' "$*"; }
[[ -f $here/config/asciiwm.toml ]] || { say "run from the dotfiles checkout"; exit 1; }

for f in asciiwm; do
  [[ -x $root/$f ]] || { say "missing $root/$f - run ./setup.sh"; exit 1; }
done

mkdir -p "$root"/{bin,desktop/applications,profiles}
for base in "${XDG_STATE_HOME:-$HOME/.local/state}" "${XDG_CONFIG_HOME:-$HOME/.config}"; do
  for old in castle drift; do
    if [[ -d $base/$old && ! -e $base/awm ]]; then cp -a -- "$base/$old" "$base/awm"; say "copy  ${base#"$HOME"/}/$old to awm"; fi
  done
done
if [[ ${AWM_PACKAGE_DEPLOY:-} != 1 ]]; then
  rm -f "$root/.package" "$root/.package-pending"
fi
if [[ -f $root/awmlib.py ]]; then : > "$root/.updated"; fi
: > "$root/.asciiwm-install"
chmod 700 "$root" "$root/profiles"

put(){
  if [[ -f $2 ]] && cmp -s "$1" "$2" && [[ $force != --force ]]; then say "same  ${2#$HOME/}"; return; fi
  install -m "$3" "$1" "$2"; say "write ${2#$HOME/}"
}
put_tpl(){
  local tmp; tmp=$(mktemp "$root/.template.XXXXXX")
  python3 "$here/lib/render_config.py" "$1" "$root" --reset > "$tmp" || { rm -f "$tmp"; exit 1; }
  if [[ $2 == "$root/config.toml" ]]; then
    "$root/asciiwm" --config "$tmp" --check-config || { rm -f "$tmp"; exit 1; }
    /usr/bin/python3 "$here/lib/widgets/config_offer.py" deploy "$root" "$tmp" "${AWM_CONFIG_BUILD:-}" "$force" || { rm -f "$tmp"; exit 1; }
    rm -f "$tmp"
    return
  fi
  if [[ -f $2 ]] && cmp -s "$tmp" "$2" && [[ $force != --force ]]; then rm -f "$tmp"; return; fi
  chmod "$3" "$tmp"; mv -f "$tmp" "$2"; say "write ${2#$HOME/}"
}
put_tpl "$here/config/asciiwm.toml" "$root/config.toml" 644
put "$here/config/atlas.glsl"       "$root/atlas.glsl"  644
put_tpl "$here/config/fuzzel.ini"   "$root/fuzzel.ini"  644

mkdir -p "$root/backgrounds"
for f in "$here"/config/backgrounds/*.{glsl,jpg}; do
  [[ -e $f ]] || continue
  put "$f" "$root/backgrounds/$(basename "$f")" 644
done
if [[ -f $here/env.sh ]]; then put "$here/env.sh" "$root/env.sh" 644; else rm -f "$root/env.sh"; fi
for f in launch toggle rollback; do put "$here/lib/$f" "$root/$f" 700; done
for f in upgrade.py session_bus.py snip.py keysheet.py panel.py awmlib.py widget_tools.py picker.py tour.py record.py pointers.py render_config.py; do
  put "$here/lib/$f" "$root/$f" 755
done
mkdir -p "$root/widgets"
for f in hud.py dock.py bar.py; do put "$here/widgets/$f" "$root/widgets/$f" 755; done
put "$here/lib/eye/eye-start" "$root/eye-start" 755
if [[ -d $here/prebuilt ]]; then
  for f in eye-render bar-strip.so awm-lock awm-login awm-night; do put "$here/prebuilt/$f" "$root/$f" 755; done
else bash "$here/lib/eye/build.sh" "$root"; fi
put "$here/bin/awm"  "$root/awm"  755
mkdir -p "$root/greeter"
for f in greeter greeter.sh run begin; do put "$here/lib/greeter/$f" "$root/greeter/$f" 755; done
put "$here/lib/greeter/config.toml" "$root/greeter/config.toml" 644
put "$here/bin/awmw" "$root/awmw" 755
put "$here/bin/awmfetch" "$root/awmfetch" 755
/usr/bin/python3 "$here/lib/pointers.py" "$root/icons"
for f in "$here"/lib/widgets/*.py; do
  [[ -f $f ]] && put "$f" "$root/widgets/$(basename "$f")" 755
done

for name in firefox code zapzap spotify visual-studio-code-electron; do
  ln -sfn ../launch "$root/bin/$name"
done

default_root=${XDG_DATA_HOME:-$HOME/.local/share}/asciiwm-hypr
globals=1
if [[ $root != "$default_root" ]]; then
  globals=0
  : > "$root/.standalone"
  put "$here/lib/start" "$root/start" 755
  put "$here/lib/session" "$root/session" 755
  say "skip  host wiring (prefix install into $root)"
fi

k=$HOME/.config/hypr/custom/keybinds.lua
if ((globals)) && [[ -f $k ]] && grep -q 'BEGIN asciiwm' "$k"; then
  if ((!no_hypr)); then
    cat "$root/keybinds.lua.before" "$root/binding.lua" | cmp -s - "$k" || {
      say 'custom keybinds changed; refusing to overwrite them'; exit 1;
    }
  fi
else
  put "$here/hypr/99-asciiwm.lua" "$root/binding.lua" 644
fi
if ((globals && !no_hypr)) && [[ ! -f $root/keybinds.lua.before ]]; then
  install -m 644 "$k" "$root/keybinds.lua.before"; say "snapshot keybinds.lua.before"
fi

if ((!globals)); then
  :
elif ((no_hypr)); then
  say "skip  hyprland block (--no-hypr)"
elif grep -q 'BEGIN asciiwm' "$k"; then
  (
    old=$(mktemp)
    trap 'rm -f "$old"' EXIT
    cp "$root/binding.lua" "$old"
    put "$here/hypr/99-asciiwm.lua" "$root/binding.lua" 644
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
ln -sfn "$root/toggle" "$HOME/.local/bin/awm-toggle"
install -m 755 "$here/bin/awm" "$HOME/.local/bin/awm"
install -m 755 "$here/bin/awmw" "$HOME/.local/bin/awmw"
link=$HOME/.local/bin/awmfetch
if [[ ! -e $link && ! -L $link || $(readlink "$link") == "$root/awmfetch" ]]; then ln -sfn "$root/awmfetch" "$link"; else say "skip  ~/.local/bin/awmfetch (not ours)"; fi
fi

"$root/asciiwm" --config "$root/config.toml" --check-config
if ((globals)); then "$HOME/.local/bin/awm" doctor || true; fi
say ""
say "installed into $root"
if [[ -z ${AWM_SETUP_DEPLOY:-} && -t 0 && -t 1 ]]; then
  /usr/bin/python3 "$root/widgets/icon_offer.py" setup || say 'For ASCII files later, run awm icons on.'
fi
if ((globals)); then say "Ctrl + Super + D toggles the canvas; Alt + / opens the keyboard sheet"; fi