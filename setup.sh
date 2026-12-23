#!/bin/bash
# InfiniteCastleVM. No desktop changes by default. Never run with sudo.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
base=${XDG_DATA_HOME:-$HOME/.local/share}
root=$base/infinitecastlevm
cache=${XDG_CACHE_HOME:-$HOME/.cache}/infinitecastlevm-build
mode=auto
do_deploy=1
do_hypr=0
prefix=0
preflight_only=0
while (($#)); do
  case $1 in
    --prefix) root=${2:?missing prefix}; prefix=1; shift 2 ;;
    --cache) cache=${2:?missing cache}; shift 2 ;;
    --rebuild) mode=rebuild; shift ;;
    --build-only) do_deploy=0; shift ;;
    --skip-build) mode=skip; shift ;;
    --check) preflight_only=1; shift ;;
    --hypr) do_hypr=1; shift ;;
    --no-hypr) do_hypr=0; shift ;;
    -h|--help) printf '%s\n' 'Usage: ./setup.sh [--check] [--prefix DIR | --hypr] [--cache DIR]' '                  [--rebuild | --skip-build] [--build-only]' 'Default: standalone Wayland window; no host config changes.'; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
say(){ printf '\033[36m==>\033[0m %s\n' "$*"; }
warn(){ printf '\033[33m[!]\033[0m %s\n' "$*"; }
die(){ printf '\033[31m[x]\033[0m %s\n' "$*" >&2; exit 1; }
have(){ command -v "$1" >/dev/null 2>&1; }

# sha256 of the upstream files this dotfile is built against
VENDOR_SHA=0250f82eebb0ab16c76046a3186519fd5dd909a68740d1926067383c01e1eff1
UPSTREAM=malbiruk/driftwm
TAG=v0.24.0
COMMIT=e4b705c27e03e0cab47a99dfeadfd37bc7b79fa4

SOURCE_SHA=3f1ae829b00b86f66b322572ab11aa6d2912258a27eb76b4b4fe0ebf0ca02dca
PATCHES=(nested.patch flight.patch)
# A system update can leave a compositor that no longer starts (a library got a
# new number), and a new release of this repo wants a new one: both rebuild.
current(){ [[ $("$root/infinitecastlevm" --version 2>/dev/null) == "infinitecastlevm ${TAG#v}" ]]; }
if ((do_hypr)); then
  (( !prefix )) || die '--prefix and --hypr are mutually exclusive'
  root=$base/infinitecastlevm-hypr
  [[ $base == "$HOME/.local/share" ]] || die '--hypr needs the standard XDG data location'
  [[ -f $HOME/.config/hypr/custom/keybinds.lua ]] || die 'Missing Lua keybinds; use standalone setup instead'
  for t in hyprctl luac systemctl systemd-run qs slurp hyprshot; do have "$t" || die "missing $t for --hypr"; done
  hyprctl version >/dev/null || die 'No running Hyprland session'
  [[ -z $(hyprctl configerrors) ]] || die 'Resolve existing Hyprland config errors first'
  systemctl --user show-environment >/dev/null || die 'No systemd user session'
  hyprctl -j layers | grep 'quickshell:bar' >/dev/null || die 'Expected a Quickshell bar'
  [[ -f $root/.castle-setup-owner ]] || ! grep -q 'BEGIN infinitecastlevm' "$HOME/.config/hypr/custom/keybinds.lua" || die 'Existing Castle binding'
else
  [[ $(realpath -m "$root") != "$(realpath -m "$base/infinitecastlevm-hypr")" ]] || die 'Reserved Hyprland location'
fi
if ((do_hypr)); then
  for name in castle castlew; do
    file=$HOME/.local/bin/$name
    if [[ -e $file || -L $file ]]; then
      [[ -f $root/.castle-setup-owner && ! -L $file ]] && cmp -s "$file" "$root/$name" || die "Existing or edited CLI: $file"
    fi
  done
  link=$HOME/.local/bin/castle-toggle
  if [[ -e $link || -L $link ]]; then
    [[ -f $root/.castle-setup-owner && -L $link && $(readlink "$link") == "$root/toggle" ]] || die 'Toggle command already in use'
  fi
fi
[[ $EUID != 0 ]] || die 'Run as a normal desktop user, not root'
[[ $root =~ ^/[a-zA-Z0-9_./+-]+$ && $cache =~ ^/[a-zA-Z0-9_./+-]+$ ]] || die 'Use absolute install/cache paths without spaces or shell punctuation'
[[ $root == "$(realpath -m "$root")" && $root != / && $root != "$HOME" ]] || die 'Use a dedicated, canonical install directory'
[[ $cache == "$(realpath -m "$cache")" && $cache != / && $cache != "$HOME" && $cache != "$root" ]] || die 'Choose a separate dedicated build cache'
[[ ! -L $root/.castle-setup-owner && ! -L $root/.running ]] || die 'Unexpected symlink in install directory'
[[ $cache != "$root/"* && $root != "$cache/"* && ! -L $cache/.building && ! -L $cache/.castle-cache ]] || die 'Use separate install and cache paths'
if [[ -d $cache && -n $(ls -A "$cache") ]]; then
  [[ -O $cache && -f $cache/.castle-cache && $(<"$cache/.castle-cache") == "$cache" ]] || die 'Choose an empty --cache directory for this build'
fi
if [[ -e $root/.castle-setup-owner && $(<"$root/.castle-setup-owner") != "$root" ]]; then
  die 'Setup marker belongs to a different prefix'
fi
if [[ -d $root && ! -f $root/.castle-setup-owner && -n $(ls -A "$root") ]]; then
  die 'Install directory is not empty and does not belong to InfiniteCastleVM. Choose an empty --prefix.'
fi
say 'checking dependencies'
for tool in python3 sha256sum cmp realpath flock; do have "$tool" || die "missing $tool"; done
if [[ $mode != skip ]] && { [[ $mode == rebuild ]] || ! current; }; then
  for tool in curl bsdtar patch cc pkg-config; do have "$tool" || die "missing $tool (see README.md)"; done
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
if [[ $mode == skip ]] && ! "$root/infinitecastlevm" --version >/dev/null 2>&1; then die 'No working compositor for --skip-build'; fi
if ((preflight_only)); then say 'dependency checks passed (no changes made)'; exit 0; fi
mkdir -p -m 700 "$cache" "$root"
exec 9>>"$root/.running"
flock -n 9 || die 'Close the standalone canvas or wait for setup to finish'
printf '%s\n' "$cache" > "$cache/.castle-cache"
exec 8>>"$cache/.building"
flock -n 8 || die 'Another build is using this cache'
printf '%s\n' "$root" > "$root/.castle-setup-owner"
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
  local src=$1
  local ver=${TAG#v}
  local stamp
  stamp="$COMMIT:$VENDOR_SHA:$(cd "$here/build" && cat "${PATCHES[@]}" host-link.patch pointer-enter.patch | sha256sum | cut -d' ' -f1)"
  if [[ -f $src/Cargo.toml && -f $src/vendor/smithay/Cargo.toml && -s $src/.nested-patched && $(<"$src/.nested-patched") == "$stamp" ]]; then
    say "source already prepared"
    return 0
  fi
  if [[ -e $src ]]; then
    local old
    old=$(mktemp -d "$cache/prior-source.XXXXXX")
    mv -T -- "$src" "$old/src"
    warn "Changed or incomplete source moved to $old/src"
  fi
  mkdir -p "$src"
  if [[ ! -f $src/Cargo.toml ]]; then
    local tar=$cache/infinitecastlevm-$COMMIT.tar.gz
    if [[ ! -s $tar ]]; then
      say "fetching $UPSTREAM @ ${COMMIT:0:8}"
      curl -fL --retry 3 --progress-bar \
        "https://codeload.github.com/$UPSTREAM/tar.gz/$COMMIT" -o "$tar" \
        || die "could not download the source archive"
    fi
    printf '%s  %s\n' "$SOURCE_SHA" "$tar" | sha256sum -c - >/dev/null || die 'source archive checksum mismatch'
    say "unpacking source"
    bsdtar -xf "$tar" -C "$src" --strip-components=1
  fi
  # The tree above is always fresh here, so every patch goes on exactly once.
  local name
  for name in "${PATCHES[@]}"; do
    say "applying $name"
    ( cd "$src" && patch --batch --forward -p1 --silent < "$here/build/$name" ) || die "$name failed"
  done
  local v=$cache/infinitecastlevm-$ver-vendor.tar.xz
  if [[ ! -s $v ]]; then
    say "fetching the vendor archive (28 MiB)"
    curl -fL --retry 3 --progress-bar \
      "https://github.com/$UPSTREAM/releases/download/$TAG/infinitecastlevm-$ver-vendor.tar.xz" -o "$v" \
      || die "could not download the vendor archive"
  fi
  printf '%s  %s\n' "$VENDOR_SHA" "$v" | sha256sum -c - >/dev/null || die "vendor checksum mismatch"
  bsdtar -xf "$v" -C "$src"
  printf '%s\n' "$stamp" > "$src/.nested-patched"
}

build_infinitecastlevm(){
  local src=$cache/src out=$cache/out/infinitecastlevm
  prepare_source "$src"
  toolchain_env
  # Use Cargo's path override on a private copy. Leave the checksum-verified
  # vendor source, vendor metadata and upstream lockfile intact.
  local shim link
  shim=$(mktemp -d "$src/.castle-smithay.XXXXXX")
  link=$(mktemp -d "$src/.castle-winit.XXXXXX")
  cp -a "$src/vendor/smithay/." "$shim/"
  ( cd "$shim" && patch --batch --forward -p1 < "$here/build/pointer-enter.patch" ) || die "pointer patch failed"
  cp -a "$src/vendor/winit-wayland/." "$link/"
  ( cd "$link" && patch --batch --forward -p1 < "$here/build/host-link.patch" ) || die "host link patch failed"
  say "building the compositor (release, offline)"
  ( cd "$src" && cargo --config "paths=['${shim##*/}','${link##*/}']" build --release --offline --locked \
       -j "${CASTLE_BUILD_JOBS:-4}" 2>&1 | tee "$cache/build.log" | tail -12 ) || die "see $cache/build.log"
  rm -rf -- "$shim" "$link"
  mkdir -p "$(dirname "$out")"
  install -m755 "$src/target/release/infinitecastlevm" "$out"
  "$out" --version
  "$out" --config "$here/config/infinitecastlevm.toml" --check-config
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
    [[ -x $root/infinitecastlevm ]] || die "no compositor at $root/infinitecastlevm and --skip-build was given" ;;
  *)
    if [[ $mode == auto ]] && current; then
      say "compositor already installed (use --rebuild to rebuild)"
    else
      setup_toolchain
      build_infinitecastlevm
      status=inactive
      if [[ -f $root/infinitecastlevm && $root -ef ${XDG_DATA_HOME:-$HOME/.local/share}/infinitecastlevm-hypr ]]; then
        status=$(systemctl --user is-active infinitecastlevm.service 2>/dev/null || :)
      fi
      if [[ $status != inactive && $status != failed ]]; then
        # An unavailable user bus is not proof that the compositor has stopped.
        python3 "$here/lib/upgrade.py" "$root" "$cache/out/infinitecastlevm"
      else
        install -m755 "$cache/out/infinitecastlevm" "$root/infinitecastlevm.new"
        mv -f "$root/infinitecastlevm.new" "$root/infinitecastlevm"
        rm -f "$root/infinitecastlevm.next" "$root/infinitecastlevm.next.sha256"
      fi
    fi ;;
esac

install_satellite

if ((do_deploy)); then
  say "deploying the dotfile"
  args=()
  ((do_hypr)) || args+=(--no-hypr)
  CASTLE_ROOT="$root" "$here/install.sh" "${args[@]}"
  say "verifying"
  CASTLE_ROOT="$root" "$here/verify.sh" "${args[@]}" || die "verification failed; see above"
fi

if ((!do_deploy)); then
  say "Build only: $root/infinitecastlevm"
elif ((do_hypr)); then
  say 'Installed for Hyprland: Ctrl + Super + D'
else
  say "Installed. In a Wayland desktop run: $root/start"
fi