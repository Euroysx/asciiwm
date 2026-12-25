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
yes=0
use=''  # window or session; asked when nothing says which
login=''  # yes, no or update: the login screen of the whole PC
while (($#)); do
  case $1 in
    --prefix) root=${2:?missing prefix}; prefix=1; shift 2 ;;
    --cache) cache=${2:?missing cache}; shift 2 ;;
    --rebuild) mode=rebuild; shift ;;
    --build-only) do_deploy=0; shift ;;
    --skip-build) mode=skip; shift ;;
    --check) preflight_only=1; shift ;;
    -y|--yes) yes=1; shift ;;
    --window) use=window; shift ;;
    --session) use=session; shift ;;
    --login) login=yes; shift ;;
    --hypr) do_hypr=1; shift ;;
    --no-hypr) do_hypr=0; shift ;;
    -h|--help) printf '%s\n' 'Usage: ./setup.sh [--window | --session [--login]] [--yes] [--check] [--prefix DIR | --hypr]' '                  [--cache DIR] [--rebuild | --skip-build] [--build-only]' \
      '  --window   AsciiWm in a window of the desktop you have. Shortcuts use Alt.' '  --session  AsciiWm as the window manager, chosen on the login screen. Shortcuts use Super.' \
      '  --login    with --session: also use the login screen of AsciiWm, from the next start of the PC' \
      '  --yes      install missing packages without asking (still through sudo)' '  --check    only say what is missing' \
      'Without either it asks. When it cannot ask, it keeps what is installed, or takes --window.' \
      'The login screen of the PC only changes with --login, or when you say yes to it.'; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
. "$here/lib/look.sh"
have(){ command -v "$1" >/dev/null 2>&1; }
fetch(){ # URL FILE; a log gets no progress bar
  local show=-sS
  if ((fancy)); then show=--progress-bar; fi
  curl -fL --retry 3 "$show" "$1" -o "$2"
}

# One install does both; the choice is only whether the login screen offers it.
ask_use(){ # ask_use <window|session: what Enter keeps>
  local answer number=1
  if [[ $1 == session ]]; then number=2; fi
  card 'How do you want to use AsciiWm?' '' \
    ' 1) Inside the desktop you have now, in a window' \
    '    Nothing else changes. Shortcuts use Alt.' '' \
    ' 2) As the window manager itself, like Hyprland, Sway or niri' \
    '    You choose AsciiWm on the login screen. Shortcuts use Super.' \
    '    Adds one file for the login screen, which asks for your password.' \
    '    Your other desktops stay, and it still runs in a window too.' ''
  while :; do
    read -r -p "  1 or 2 [$number] > " answer || { echo; answer=''; }
    case ${answer:-$number} in
      1) use=window; return ;;
      2) use=session; return ;;
      *) echo '  Type 1 or 2.' ;;
    esac
  done
}

# Before this one comes the login screen of the whole PC, so nothing but a clear yes changes it.
ask_login(){ # ask_login 'ly and lightdm'   (empty: there is none)
  local answer now=" It replaces $1 from the next start of the PC." back=" To go back to $1 at any time:"
  if [[ -z $1 ]]; then now=' There is no login screen here now; this adds one.' back=' To take it away again:'; fi
  card "Use AsciiWm's login screen too?" '' \
    ' The scene follows the mouse before you log in, with a clock,' \
    ' your password, and a choice of all your desktops.' '' \
    "$now" ' If the graphics fail, a text login takes its place.' '' "$back" "   $root/awm login off" ''
  read -r -p '  Use it? [y/N] > ' answer || { echo; answer=''; }
  case $answer in [Yy]*) login=yes ;; *) login=no ;; esac
}
greeter=$here/lib/greeter/greeter.sh
PATH=$PATH:/usr/local/sbin:/usr/sbin:/sbin  # Debian keeps greetd there, and not in the PATH of a user
# Is the copy that root keeps older than what was just installed? Then it wants the password once.
login_is_old(){
  local f lib=/usr/local/lib/awm-login
  for f in asciiwm awm-login; do cmp -s "$root/$f" "$lib/$f" || return 0; done
  for f in greeter run begin greeter.sh; do cmp -s "$here/lib/greeter/$f" "$lib/$f" || return 0; done
  return 1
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
if [[ $login == yes && $use == window ]]; then die '--login goes with --session'; fi
if [[ $login == yes ]]; then use=session; fi
[[ -z $use ]] || ((do_deploy && !do_hypr)) || die '--window, --session and --login do not go with --hypr or --build-only'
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
building=0
if [[ $mode != skip ]] && { [[ $mode == rebuild ]] || ! current; }; then building=1; fi
step_all=$((2 + building + do_deploy))

# Is there a Rust that can build this? Debian's, for one, is too old; then setup brings its own.
system_rust(){
  have cargo && have rustc && rustc --version 2>/dev/null |
    python3 -c 'import sys; sys.exit(tuple(map(int, sys.stdin.read().split()[1].split(".")[:2])) < (1, 88))' 2>/dev/null
}

# need: it does not work without. extra: something small is missing without.
look_around(){
  local tool lib said
  need=() extra=()
  for tool in python3 sha256sum cmp realpath flock; do have "$tool" || need+=("$tool"); done
  if ((building)); then
    for tool in curl bsdtar patch cc pkg-config find; do have "$tool" || need+=("$tool"); done
    if have pkg-config; then
      for lib in libdisplay-info gbm libseat libudev libinput xkbcommon; do pkg-config --exists "$lib" || need+=("$lib (development files)"); done
    fi
  fi
  if ((do_deploy)); then
    for tool in dbus-daemon wl-copy wl-paste fuzzel foot; do have "$tool" || need+=("$tool"); done
    if ! said=$(/usr/bin/python3 - 2>&1 <<'PY'
import os
import sys


def check(what, test):
    try:
        if test() is not False:
            return
    except Exception:
        pass
    print(what)
    sys.exit(1)


def gtk():
    import gi
    gi.require_version('Gtk4LayerShell', '1.0')
    gi.require_version('Gtk', '4.0')
    from gi.repository import Gtk, Gtk4LayerShell
    # Importing does not load the library itself, asking it something does.
    return Gtk.get_minor_version() >= 12 and Gtk4LayerShell.get_major_version() >= 1


check('Python 3.11 or newer as /usr/bin/python3', lambda: sys.version_info >= (3, 11))
check('a Linux kernel with pidfd', lambda: os.close(os.pidfd_open(os.getpid())))
check('Cairo for Python', lambda: __import__('cairo') and None)
check('PyGObject with Cairo', lambda: __import__('gi').require_foreign('cairo'))
check('GTK 4.12 or newer and gtk4-layer-shell, both with introspection', gtk)
PY
    ); then need+=("${said:-python3}"); fi
    have wayland-scanner && have cc && have pkg-config && pkg-config --exists wayland-client cairo json-c wayland-protocols ||
      extra+=('moving backgrounds and the bar of characters (wayland-scanner, wayland-protocols, cairo, json-c)')
    have grim || extra+=('screenshots (grim)')
    if have fc-list && [[ -z $(fc-list 'DejaVu Sans Mono') ]]; then extra+=('the font of the scenes (DejaVu Sans Mono)'); fi
  fi
}

banner "$VERSION"
step 'what this PC has'
look_around
if ((${#need[@]} + ${#extra[@]})); then
  for item in "${need[@]}"; do warn "missing: $item"; done
  for item in "${extra[@]}"; do warn "without it no $item"; done
  if order=$("$here/lib/deps.sh" command 2>/dev/null); then
    if ((!preflight_only)) && { ((yes)) || [[ -t 0 && -t 1 ]]; }; then
      printf '\n  %s\n\n' "sudo $order"
      answer=y
      if ((!yes)); then read -r -p '  Install these packages now? [Y/n] > ' answer || answer=n; fi
      case ${answer:-y} in
        [Yy]*) "$here/lib/deps.sh" install || warn 'the package manager reported a problem'; hash -r; look_around ;;
      esac
    else
      printf '\n  To install them:\n  %s\n\n' "sudo $order"
    fi
  fi
  ((${#need[@]} == 0)) || die "Still missing: $(printf '%s; ' "${need[@]}" | sed 's/; $//'). See 'Other distributions' in README.md."
else say 'everything is here'; fi
if [[ $mode == skip ]] && ! "$root/asciiwm" --version >/dev/null 2>&1; then die 'No working compositor for --skip-build'; fi
if ((building)); then # before the first download, not after ten minutes
  where=$cache; while [[ ! -d $where ]]; do where=$(dirname "$where"); done
  room=$(($(df -Pk "$where" | awk 'NR == 2 {print $4}') / 1024))
  if [[ ! -d $cache/src/target ]] && ((room < 3500)); then die "Building needs about 4 GiB of disk, and $where has $((room / 1024)) GiB left. --cache DIR builds elsewhere."; fi
fi
if ((preflight_only)); then say 'dependency checks passed (no changes made)'; exit 0; fi
if ((do_deploy && !do_hypr)); then
  now=window
  if "$here/lib/login.sh" status "$root" >/dev/null; then now=session; fi
  if [[ -z $use && -t 0 && -t 1 ]]; then ask_use "$now"; fi
  use=${use:-$now}
  before=$("$greeter" before 2>/dev/null) || before=''
  asked=0; if [[ $login == yes ]]; then asked=1; fi  # by --login
  if "$greeter" status >/dev/null 2>&1; then login=update
  elif [[ $use == session && -d /run/systemd/system ]]; then
    if [[ -z $login && -t 0 && -t 1 ]]; then ask_login "$("$greeter" names 2>/dev/null || :)"; fi
  elif [[ $login == yes ]]; then die 'The login screen needs systemd for now. Without --login the rest works.'; fi
  if [[ $login == yes ]] && ! { have greetd && have agreety; }; then
    if order=$("$here/lib/deps.sh" command login 2>/dev/null); then
      printf '\n  %s\n\n' "sudo $order"
      answer=y
      if ((!yes)) && [[ -t 0 && -t 1 ]]; then read -r -p '  The login screen needs this. Install it now? [Y/n] > ' answer || answer=n; fi
      case ${answer:-y} in [Yy]*) "$here/lib/deps.sh" install login || warn 'the package manager reported a problem'; hash -r ;; esac
    fi
    if ! { have greetd && have agreety; }; then
      ((!asked)) || die 'The login screen needs greetd and agreety. Install them, or leave out --login.'
      warn "The login screen stays as it is: it needs greetd and agreety. Once you have them: $root/awm login on"
      login=no
    fi
  fi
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
log=$cache/setup.log
: > "$log"
# ---------------------------------------------------------------- toolchain
setup_toolchain(){
  local tc=$cache/rust target sum name part libc=gnu
  if system_rust; then say "Rust: $(rustc --version)"; return; fi
  # The official one, unpacked into the build cache. Nothing is installed.
  compgen -G '/lib/ld-musl-*' >/dev/null && ! compgen -G '/lib*/ld-linux*' >/dev/null && libc=musl
  target=$(uname -m)-unknown-linux-$libc
  if [[ ! -f $tc/$target.ready ]]; then
    grep -q -- "$target" "$here/build/rust.sums" || die "Install Rust 1.88 or newer first (there is none to download for $target here)"
    rm -rf -- "$tc"; mkdir -p "$tc"
    while read -r sum name; do
      [[ $name == *-"$target".tar.xz ]] || continue
      say "fetching ${name%-"$target".tar.xz}"
      part=$cache/$name.part
      fetch "https://static.rust-lang.org/dist/$name" "$part" || die 'could not download Rust'
      printf '%s  %s\n' "$sum" "$part" | sha256sum -c - >/dev/null || { rm -f -- "$part"; die "checksum mismatch: $name"; }
      bsdtar -xf "$part" -C "$tc" --strip-components 2
      rm -f -- "$part"
    done < "$here/build/rust.sums"
    : > "$tc/$target.ready"
  fi
  export PATH="$tc/bin:$PATH" LD_LIBRARY_PATH="$tc/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  if [[ $libc == musl ]]; then RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=-crt-static"; export RUSTFLAGS; fi
  say "Rust: $(rustc --version)"
}

toolchain_env(){
  export CARGO_HOME=${CARGO_HOME:-$cache/cargo}
  export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_DEBUG=0 \
         CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
  if have ld.lld; then export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-fuse-ld=lld"; fi
}

# As many at once as there are processors, unless memory runs out first.
build_jobs(){
  local cores memory
  if [[ -n ${AWM_BUILD_JOBS:-} ]]; then echo "$AWM_BUILD_JOBS"; return; fi
  cores=$(nproc 2>/dev/null || echo 2)
  memory=$(($(awk '/^MemAvailable/ {print $2}' /proc/meminfo) / 1024 / 900))
  ((memory < cores)) && cores=$memory
  ((cores > 0)) || cores=1
  echo "$cores"
}

# ---------------------------------------------------------------- source
prepare_source(){
  local src=$1 v=$cache/vendor-${VENDOR_SHA:0:12}.tar.xz
  if [[ ! -s $v ]]; then
    say "fetching the Rust libraries (28 MiB)"
    fetch "$VENDOR_URL" "$v.part" || die "could not download the Rust libraries"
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

build_progress(){
  local line n=0
  while IFS= read -r line; do
    if [[ $line == *Compiling* ]]; then
      n=$((n + 1)); ((n < $1)) || n=$(($1 - 1))
      line=${line#*Compiling }; line=${line%% *}
      [[ $line == asciiwm ]] && line='AsciiWm, the big one'
      bar "$n" "$1" "$line"
    fi
  done
  bar_end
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
  ( cd "$shim" && patch --silent --batch --forward -p1 < "$here/build/pointer-enter.patch" ) || die "pointer patch failed"
  cp -a "$src/vendor/winit-wayland/." "$link/"
  ( cd "$link" && patch --silent --batch --forward -p1 < "$here/build/host-link.patch" ) || die "host link patch failed"
  local jobs total
  jobs=$(build_jobs)
  say "building from source, offline, $jobs at a time"
  # The number of parts is a good guess, not a promise: only the bar depends on it.
  total=$( (cd "$src" && cargo tree --offline --locked -e normal,build --prefix none 2>/dev/null) | sed 's/ (.*//' | sort -u | grep -c . ) || total=350
  # Below the desktop in priority, so the PC stays usable meanwhile.
  if ! ( cd "$src" && nice -n 10 cargo --config "paths=['${shim##*/}','${link##*/}']" build --release --offline --locked \
       -j "$jobs" 2>&1 | tee "$cache/build.log" | build_progress "$total" ); then
    bar_end; tail -n 25 "$cache/build.log" >&2
    if ((jobs > 1)) && grep -qE 'signal: 9|SIGKILL|Cannot allocate' "$cache/build.log"; then die "Out of memory. Try: AWM_BUILD_JOBS=1 ./setup.sh"; fi
    die "The build failed. All of it: $cache/build.log"
  fi
  rm -rf -- "$shim" "$link"
  mkdir -p "$(dirname "$out")"
  install -m755 "$src/target/release/asciiwm" "$out"
  "$out" --version
  "$out" --config "$here/config/asciiwm.toml" --check-config
  say "built: $(sha256sum "$out" | cut -c1-16)…"
}

# ---------------------------------------------------------------- satellite
# X11 apps are a bonus: nothing in here may stop the installation.
fetch_satellite(){ # from the distribution's own package, without installing it
  local url sha pkg
  url=$(pacman -Spdd --print-format '%l' xwayland-satellite 2>/dev/null) || return 1
  sha=$(pacman -Spdd --print-format '%h' xwayland-satellite 2>/dev/null) || return 1
  [[ $url == http* && $sha =~ ^[0-9a-f]{64}$ ]] || return 1
  pkg=$cache/xwayland-satellite-${sha:0:12}.pkg.tar.zst
  if [[ ! -s $pkg ]]; then
    curl -fsSL --retry 3 "$url" -o "$pkg.part" || return 1
    mv -f "$pkg.part" "$pkg"
  fi
  printf '%s  %s\n' "$sha" "$pkg" | sha256sum -c - >/dev/null 2>&1 || { rm -f -- "$pkg"; return 1; }
  mkdir -p "$cache/satellite" &&
    bsdtar -xf "$pkg" -C "$cache/satellite" usr/bin/xwayland-satellite &&
    install -m755 "$cache/satellite/usr/bin/xwayland-satellite" "$1"
}
install_satellite(){
  local dst=$root/xwayland-satellite status=0
  if [[ -x $dst ]]; then # it knows no --version, but 126 and up means it no longer starts here
    "$dst" --version >/dev/null 2>&1 || status=$?
    if ((status < 126)); then say 'X11 apps: ready'; return 0; fi
  fi
  if ! have Xwayland; then warn 'No Xwayland; native Wayland apps only'; return 0; fi
  if have xwayland-satellite; then
    install -m755 "$(command -v xwayland-satellite)" "$dst"; say 'X11 apps: ready'; return 0
  fi
  if [[ $(command -v pacman) == /usr/bin/pacman ]] && fetch_satellite "$dst"; then say 'X11 apps: ready'; return 0; fi
  warn 'No xwayland-satellite; native Wayland apps only'
}

# ---------------------------------------------------------------- go
if ((building)); then step 'the compositor, from source'; fi
case $mode in
  skip)
    [[ -x $root/asciiwm ]] || die "no compositor at $root/asciiwm and --skip-build was given" ;;
  *)
    if ((!building)); then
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
  step 'the desktop'
  args=()
  ((do_hypr)) || args+=(--no-hypr)
  AWM_ROOT="$root" quietly 'bar, cards, scenes and tools' "$here/install.sh" "${args[@]}" || die 'The files could not be installed; see above'
  AWM_ROOT="$root" quietly 'checking every file' "$here/verify.sh" "${args[@]}" || die 'verification failed; see above'
  [[ -x $root/eye-render && -f $root/bar-strip.so ]] || warn 'Still backgrounds and a plain bar: cc, wayland-scanner, wayland-protocols, cairo or json-c is missing'
  [[ -x $root/awm-lock ]] || warn 'No lock screen of its own: the PAM or xkbcommon headers are missing'
fi

# After everything else, so a problem here leaves a whole AsciiWm and the login screen you had.
greeted=''
case $login in
  yes)
    step_all=$((step_all + 1))
    step 'the login screen'
    if [[ ! -x $root/awm-login ]]; then warn 'It could not be built: the PAM or xkbcommon headers are missing. Nothing changed.'
    elif AWM_LOGIN_BEFORE=$before "$root/awm" login on; then greeted=yes
    else warn "The login screen stays as it was. To try again: $root/awm login on"; fi ;;
  update)
    if login_is_old; then
      step_all=$((step_all + 1))
      step 'the login screen'
      "$root/awm" login update || warn "It still runs the version from before. Later: $root/awm login update"
    fi ;;
esac

step 'ready'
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
  if ((${#more[@]})); then
    say 'Worth adding for the lock screen, sound, brightness and media keys:'
    say "  ${more[*]}"
  fi
  if [[ $greeted ]]; then first='Restart the PC. The new login screen greets you: choose AsciiWm there.'
  elif ((live)); then first='Log out and in again to finish the update.'
  elif [[ -e /etc/systemd/system/display-manager.service || ! -d /run/systemd/system ]]; then
    first='Log out and choose AsciiWm on the login screen.'
  else first="No login screen here: log in on a text console and run $root/session"; fi
  undo=()
  if [[ $greeted ]]; then undo=(' Back to the login screen you had:' "   $root/awm login off" ''); fi
  card 'AsciiWm is installed' '' " $first" '' \
    '   Super + D       open anything' '   Super + Enter   terminal' '   Super + /       every shortcut' '' \
    ' In a window of another desktop:' "   $root/start" '' "${undo[@]}"
else
  "$here/lib/login.sh" remove "$root" || die 'Installed, but the entry on the login screen is still there. Run ./setup.sh --window again.'
  card 'AsciiWm is installed' '' ' Start it from your Wayland desktop:' "   $root/start" '' \
    '   Alt + D         open anything' '   Alt + Enter     terminal' '   Alt + /         every shortcut' ''
fi
