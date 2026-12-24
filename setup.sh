#!/bin/bash
# AsciiWm. No desktop changes by default. Never run with sudo.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
base=${XDG_DATA_HOME:-$HOME/.local/share}
root=$base/asciiwm
cache=${XDG_CACHE_HOME:-$HOME/.cache}/asciiwm-build
mode=auto
do_deploy=1
do_hypr=0
prefix=0
preflight_only=0
use=''  # window or session; asked when nothing says which
while (($#)); do
  case $1 in
    --prefix) root=${2:?missing prefix}; prefix=1; shift 2 ;;
    --cache) cache=${2:?missing cache}; shift 2 ;;
    --rebuild) mode=rebuild; shift ;;
    --build-only) do_deploy=0; shift ;;
    --skip-build) mode=skip; shift ;;
    --check) preflight_only=1; shift ;;
    --window) use=window; shift ;;
    --session) use=session; shift ;;
    --hypr) do_hypr=1; shift ;;
    --no-hypr) do_hypr=0; shift ;;
    -h|--help) printf '%s\n' 'Usage: ./setup.sh [--window | --session] [--check] [--prefix DIR | --hypr]' '                  [--cache DIR] [--rebuild | --skip-build] [--build-only]' \
      '  --window   AsciiWm in a window of the desktop you have. Shortcuts use Alt.' '  --session  AsciiWm as the window manager, chosen on the login screen. Shortcuts use Super.' \
      'Without either it asks. When it cannot ask, it keeps what is installed, or takes --window.'; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
say(){ printf '\033[36m==>\033[0m %s\n' "$*"; }
warn(){ printf '\033[33m[!]\033[0m %s\n' "$*"; }
die(){ printf '\033[31m[x]\033[0m %s\n' "$*" >&2; exit 1; }
have(){ command -v "$1" >/dev/null 2>&1; }

# One install does both; the choice is only whether the login screen offers it.
ask_use(){ # ask_use <window|session: what Enter keeps>
  local answer number=1
  if [[ $1 == session ]]; then number=2; fi
  cat <<'TEXT'

How do you want to use AsciiWm?

  1) Inside the desktop you have now, in a window
     Nothing else changes. Shortcuts use Alt, because your desktop keeps Super.

  2) As the window manager itself, like Hyprland, Sway or niri
     You choose AsciiWm on the login screen. Shortcuts use Super.
     Adds one file for the login screen, which asks for your password.
     Your other desktops stay, and it still runs in a window too.

TEXT
  while :; do
    read -r -p "1 or 2 [$number]: " answer || { echo; answer=''; }
    case ${answer:-$number} in
      1) use=window; return ;;
      2) use=session; return ;;
      *) echo 'Type 1 or 2.' ;;
    esac
  done
}

# The compositor's own source is in compositor/. Only the Rust libraries it uses are
# downloaded, as one archive that is checked against this sum and built offline.
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/compositor/Cargo.toml" | head -n1)
VENDOR_SHA=0250f82eebb0ab16c76046a3186519fd5dd909a68740d1926067383c01e1eff1
VENDOR_URL=https://github.com/Euroysx/asciiwm/releases/download/libraries-1/asciiwm-vendor.tar.xz
# A system update can leave a compositor that no longer starts (a library got a
# new number), and a new release of this repo wants a new one: both rebuild.
current(){ [[ $("$root/asciiwm" --version 2>/dev/null) == "asciiwm $VERSION" ]]; }
if ((do_hypr)); then
  (( !prefix )) || die '--prefix and --hypr are mutually exclusive'
  root=$base/asciiwm-hypr
  [[ $base == "$HOME/.local/share" ]] || die '--hypr needs the standard XDG data location'
  [[ -f $HOME/.config/hypr/custom/keybinds.lua ]] || die 'Missing Lua keybinds; use standalone setup instead'
  for t in hyprctl luac systemctl systemd-run qs slurp hyprshot; do have "$t" || die "missing $t for --hypr"; done
  hyprctl version >/dev/null || die 'No running Hyprland session'
  [[ -z $(hyprctl configerrors) ]] || die 'Resolve existing Hyprland config errors first'
  systemctl --user show-environment >/dev/null || die 'No systemd user session'
  hyprctl -j layers | grep 'quickshell:bar' >/dev/null || die 'Expected a Quickshell bar'
  [[ -f $root/.awm-setup-owner ]] || ! grep -q 'BEGIN asciiwm' "$HOME/.config/hypr/custom/keybinds.lua" || die 'Existing AsciiWm binding'
else
  [[ $(realpath -m "$root") != "$(realpath -m "$base/asciiwm-hypr")" ]] || die 'Reserved Hyprland location'
fi
if ((do_hypr)); then
  for name in awm awmw; do
    file=$HOME/.local/bin/$name
    if [[ -e $file || -L $file ]]; then
      [[ -f $root/.awm-setup-owner && ! -L $file ]] && cmp -s "$file" "$root/$name" || die "Existing or edited CLI: $file"
    fi
  done
  link=$HOME/.local/bin/awm-toggle
  if [[ -e $link || -L $link ]]; then
    [[ -f $root/.awm-setup-owner && -L $link && $(readlink "$link") == "$root/toggle" ]] || die 'Toggle command already in use'
  fi
fi
[[ $EUID != 0 ]] || die 'Run as a normal desktop user, not root'
[[ -z $use ]] || ((do_deploy && !do_hypr)) || die '--window and --session do not go with --hypr or --build-only'
[[ $root =~ ^/[a-zA-Z0-9_./+-]+$ && $cache =~ ^/[a-zA-Z0-9_./+-]+$ ]] || die 'Use absolute install/cache paths without spaces or shell punctuation'
[[ $root == "$(realpath -m "$root")" && $root != / && $root != "$HOME" ]] || die 'Use a dedicated, canonical install directory'
[[ $cache == "$(realpath -m "$cache")" && $cache != / && $cache != "$HOME" && $cache != "$root" ]] || die 'Choose a separate dedicated build cache'
[[ ! -L $root/.awm-setup-owner && ! -L $root/.running ]] || die 'Unexpected symlink in install directory'
[[ $cache != "$root/"* && $root != "$cache/"* && ! -L $cache/.building && ! -L $cache/.awm-cache ]] || die 'Use separate install and cache paths'
if [[ -d $cache && -n $(ls -A "$cache") ]]; then
  [[ -O $cache && -f $cache/.awm-cache && $(<"$cache/.awm-cache") == "$cache" ]] || die 'Choose an empty --cache directory for this build'
fi
if [[ -e $root/.awm-setup-owner && $(<"$root/.awm-setup-owner") != "$root" ]]; then
  die 'Setup marker belongs to a different prefix'
fi
if [[ -d $root && ! -f $root/.awm-setup-owner && -n $(ls -A "$root") ]]; then
  die 'Install directory is not empty and does not belong to AsciiWm. Choose an empty --prefix.'
fi
say 'checking dependencies'
for tool in python3 sha256sum cmp realpath flock; do have "$tool" || die "missing $tool"; done
if [[ $mode != skip ]] && { [[ $mode == rebuild ]] || ! current; }; then
  for tool in curl bsdtar patch cc pkg-config find; do have "$tool" || die "missing $tool (see README.md)"; done
  pkg-config --print-errors --exists libdisplay-info gbm libseat libudev libinput xkbcommon || die 'Install missing development libraries (README.md)'
  if have cargo; then
    have rustc && rustc --version | python3 -c 'import sys; assert tuple(map(int, sys.stdin.read().split()[1].split(".")[:2])) >= (1,88)' || die 'Install Rust 1.88 or newer'
  fi
  have cargo || have pacman || die 'Install a current stable Rust toolchain (cargo and rustc) first'
fi
if ((do_deploy)); then
  for tool in dbus-daemon wl-copy wl-paste fuzzel foot; do have "$tool" || die "missing $tool (see README.md)"; done
  /usr/bin/python3 -c 'import sys,os,gi,cairo,tomllib; assert sys.version_info >= (3,11); os.close(os.pidfd_open(os.getpid())); gi.require_foreign("cairo"); gi.require_version("Gtk4LayerShell","1.0"); gi.require_version("Gtk","4.0"); from gi.repository import Gtk4LayerShell, Gtk; assert Gtk.get_major_version()==4 and Gtk.get_minor_version()>=12' || die 'Need Linux with pidfd, system Python 3.11+, PyGObject, Cairo, GTK 4.12+ and gtk4-layer-shell with GI bindings'
fi
if [[ $mode == skip ]] && ! "$root/asciiwm" --version >/dev/null 2>&1; then die 'No working compositor for --skip-build'; fi
if ((preflight_only)); then say 'dependency checks passed (no changes made)'; exit 0; fi
if ((do_deploy && !do_hypr)); then
  now=window
  if "$here/lib/login.sh" status "$root" >/dev/null; then now=session; fi
  if [[ -z $use && -t 0 && -t 1 ]]; then ask_use "$now"; fi
  use=${use:-$now}
fi
mkdir -p -m 700 "$cache" "$root"
exec 9>>"$root/.running"
live=0
if ! flock -n 9; then
  # The window manager cannot be closed to update it: its files change now, the compositor at the next login.
  [[ -e $root/.session ]] && ! flock -n "$root/.session" true || die 'Close the standalone canvas or wait for setup to finish'
  live=1
fi
printf '%s\n' "$cache" > "$cache/.awm-cache"
exec 8>>"$cache/.building"
flock -n 8 || die 'Another build is using this cache'
printf '%s\n' "$root" > "$root/.awm-setup-owner"
# ---------------------------------------------------------------- toolchain
toolchain_ready(){
  local c=$cache/toolchain
  [[ -x $c/usr/bin/cargo ]] || [[ -x $c/cargo/bin/cargo ]]
}

setup_toolchain(){
  local tc=$cache/toolchain
  if toolchain_ready; then
    say "toolchain already unpacked"
  elif have cargo; then
    say "using the system cargo ($(cargo -V))"
    return 0
  else
    mkdir -p "$tc"
    if have pacman; then
      say "fetching the Arch rust package (checksum verified)"
      local url sha
      url=$(pacman -Spdd --print-format '%l' rust)
      sha=$(pacman -Spdd --print-format '%h' rust)
      local pkg=$cache/rust.pkg.tar.zst
      [[ -f $pkg ]] || curl -fL --retry 3 --progress-bar "$url" -o "$pkg"
      printf '%s  %s\n' "$sha" "$pkg" | sha256sum -c - >/dev/null || die "rust package checksum mismatch"
      bsdtar -xf "$pkg" -C "$tc" usr/bin usr/lib
    else
      die 'Install stable Rust with cargo first'
    fi
  fi
}

toolchain_env(){
  local tc=$cache/toolchain
  export CARGO_HOME=${CARGO_HOME:-$cache/cargo}
  if [[ -d $tc/usr/bin ]]; then
    export PATH="$tc/usr/bin:$PATH" LD_LIBRARY_PATH="$tc/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  elif [[ -d $tc/cargo/bin ]]; then
    export PATH="$tc/cargo/bin:$PATH" RUSTUP_HOME="$tc/rustup" CARGO_HOME="$tc/cargo"
  fi
  export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_DEBUG=0 \
         CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
  if have ld.lld; then export RUSTFLAGS='-C link-arg=-fuse-ld=lld'; fi
}

# ---------------------------------------------------------------- source
prepare_source(){
  local src=$1 v=$cache/vendor-${VENDOR_SHA:0:12}.tar.xz
  if [[ ! -s $v ]]; then
    say "fetching the Rust libraries (28 MiB)"
    curl -fL --retry 3 --progress-bar "$VENDOR_URL" -o "$v.part" || die "could not download the Rust libraries"
    mv -f "$v.part" "$v"
  fi
  printf '%s  %s\n' "$VENDOR_SHA" "$v" | sha256sum -c - >/dev/null || die "checksum mismatch: $v"
  mkdir -p "$src"
  # Fresh source every time, but keep the libraries and what is already compiled.
  find "$src" -mindepth 1 -maxdepth 1 ! -name vendor ! -name .cargo ! -name target ! -name .vendored -exec rm -rf -- {} +
  cp -a "$here/compositor/." "$src/"
  if [[ ! -s $src/.vendored || $(<"$src/.vendored") != "$VENDOR_SHA" ]]; then
    rm -rf -- "$src/vendor" "$src/.cargo"
    bsdtar -xf "$v" -C "$src"
    printf '%s\n' "$VENDOR_SHA" > "$src/.vendored"
  fi
}

build_asciiwm(){
  local src=$cache/src out=$cache/out/asciiwm
  prepare_source "$src"
  toolchain_env
  # Use Cargo's path override on a private copy. Leave the checksum-verified
  # vendor source, vendor metadata and upstream lockfile intact.
  local shim link
  shim=$(mktemp -d "$src/.awm-smithay.XXXXXX")
  link=$(mktemp -d "$src/.awm-winit.XXXXXX")
  cp -a "$src/vendor/smithay/." "$shim/"
  ( cd "$shim" && patch --batch --forward -p1 < "$here/build/pointer-enter.patch" ) || die "pointer patch failed"
  cp -a "$src/vendor/winit-wayland/." "$link/"
  ( cd "$link" && patch --batch --forward -p1 < "$here/build/host-link.patch" ) || die "host link patch failed"
  say "building the compositor (release, offline)"
  ( cd "$src" && cargo --config "paths=['${shim##*/}','${link##*/}']" build --release --offline --locked \
       -j "${AWM_BUILD_JOBS:-4}" 2>&1 | tee "$cache/build.log" | tail -12 ) || die "see $cache/build.log"
  rm -rf -- "$shim" "$link"
  mkdir -p "$(dirname "$out")"
  install -m755 "$src/target/release/asciiwm" "$out"
  "$out" --version
  "$out" --config "$here/config/asciiwm.toml" --check-config
  say "built: $(sha256sum "$out" | cut -c1-16)…"
}

# ---------------------------------------------------------------- satellite
install_satellite(){
  local dst=$root/xwayland-satellite
  [[ -x $dst ]] && { say "xwayland-satellite already installed"; return 0; }
  if ! have Xwayland; then warn 'No Xwayland; native Wayland apps only'; return 0; fi
  if have xwayland-satellite; then
    say "copying the system xwayland-satellite"
    install -m755 "$(command -v xwayland-satellite)" "$dst"; return 0
  fi
  if have pacman; then
    say "extracting xwayland-satellite from the distro package"
    local url sha pkg=$cache/xwayland-satellite.pkg.tar.zst
    url=$(pacman -Spdd --print-format '%l' xwayland-satellite)
    sha=$(pacman -Spdd --print-format '%h' xwayland-satellite)
    [[ -f $pkg ]] || curl -fL --retry 3 --progress-bar "$url" -o "$pkg"
    printf '%s  %s\n' "$sha" "$pkg" | sha256sum -c - >/dev/null || die "satellite checksum mismatch"
    mkdir -p "$cache/satellite"
    bsdtar -xf "$pkg" -C "$cache/satellite" usr/bin/xwayland-satellite
    install -m755 "$cache/satellite/usr/bin/xwayland-satellite" "$dst"
    return 0
  fi
  warn "No xwayland-satellite; native Wayland apps only"

}

# ---------------------------------------------------------------- go
case $mode in
  skip)
    [[ -x $root/asciiwm ]] || die "no compositor at $root/asciiwm and --skip-build was given" ;;
  *)
    if [[ $mode == auto ]] && current; then
      say "compositor already installed (use --rebuild to rebuild)"
    else
      setup_toolchain
      build_asciiwm
      status=inactive
      if [[ -f $root/asciiwm && $root -ef ${XDG_DATA_HOME:-$HOME/.local/share}/asciiwm-hypr ]]; then
        status=$(systemctl --user is-active asciiwm.service 2>/dev/null || :)
      fi
      if ((live)) || [[ $status != inactive && $status != failed ]]; then
        # An unavailable user bus is not proof that the compositor has stopped.
        python3 "$here/lib/upgrade.py" "$root" "$cache/out/asciiwm"
      else
        install -m755 "$cache/out/asciiwm" "$root/asciiwm.new"
        mv -f "$root/asciiwm.new" "$root/asciiwm"
        rm -f "$root/asciiwm.next" "$root/asciiwm.next.sha256"
      fi
    fi ;;
esac

install_satellite

if ((do_deploy)); then
  say "deploying the dotfile"
  args=()
  ((do_hypr)) || args+=(--no-hypr)
  AWM_ROOT="$root" "$here/install.sh" "${args[@]}"
  say "verifying"
  AWM_ROOT="$root" "$here/verify.sh" "${args[@]}" || die "verification failed; see above"
fi

if ((!do_deploy)); then
  say "Build only: $root/asciiwm"
elif ((do_hypr)); then
  say 'Installed for Hyprland: Ctrl + Super + D'
elif [[ $use == session ]]; then
  "$here/lib/login.sh" add "$root" || die "Installed, but the login screen does not offer it yet. Run ./setup.sh --session again, or start $root/session on a text console."
  more=()
  have swaylock || have gtklock || have waylock || have hyprlock || more+=(swaylock)
  have wpctl || more+=(wireplumber)
  for tool in swayidle brightnessctl playerctl; do have "$tool" || more+=("$tool"); done
  if ((${#more[@]})); then say "Worth adding for the lock screen, sound, brightness and media keys: ${more[*]}"; fi
  if ((live)); then say 'Updated. Log out and in again to finish.'
  elif [[ -e /etc/systemd/system/display-manager.service || ! -d /run/systemd/system ]]; then
    say 'Installed. Log out and choose AsciiWm on the login screen. Super + / shows every shortcut.'
  else say "Installed. No login screen here: log in on a text console and run $root/session"; fi
  say "In a window of another desktop: $root/start"
else
  "$here/lib/login.sh" remove "$root" || die 'Installed, but the entry on the login screen is still there. Run ./setup.sh --window again.'
  say "Installed. In a Wayland desktop run: $root/start"
fi
