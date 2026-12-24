#!/bin/bash
# A new user on any distribution: packages, build, check, first start, removal.
# Runs as root in a throwaway container: docker run -v "$PWD:/src:ro" IMAGE sh /src/tests/ci-distro.sh
set -euo pipefail
src=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
[[ $EUID == 0 && ( -n ${CI:-} || -n ${AWM_THROWAWAY:-} ) ]] || { echo 'For a throwaway container only' >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive
"$src/lib/deps.sh" install </dev/null
# The private desktop of the tests.
case $("$src/lib/deps.sh" command) in
  pacman*) pacman -S --needed --noconfirm sway ;;
  apt-get*) apt-get install -y --no-install-recommends sway ;;
  dnf*) dnf install -y --setopt=install_weak_deps=False sway ;;
  zypper*) zypper --non-interactive install --no-recommends sway ;;
  xbps*) xbps-install -y sway ;;
  apk*) apk add sway ;;
esac
# A container may not hand out the priority some distributions give sway.
if command -v setcap >/dev/null; then setcap -r "$(command -v sway)" 2>/dev/null || :; fi
if [[ ${1:-} == packages ]]; then
  # The preflight alone, as a user, in a minute instead of twenty.
  job='./setup.sh --check'
else
  job='./setup.sh && root=$HOME/.local/share/asciiwm && "$root/awm" doctor &&
    /usr/bin/python3 tests/headless/check.py --startup "$root/asciiwm" &&
    /usr/bin/python3 tests/headless/smooth.py "$root/asciiwm" &&
    ./setup.sh </dev/null && ./uninstall.sh && [[ ! -e $root ]]'
fi
if command -v useradd >/dev/null; then useradd -m guest; else adduser -D guest; fi
mkdir -p /run/guest && chown guest /run/guest && chmod 700 /run/guest
cp -R "$src" /home/guest/awm && chown -R guest /home/guest/awm
printf '%s\n' 'set -euo pipefail' 'cd ~/awm' "$job" > /home/guest/job.sh
su -s /bin/bash guest -c "env -i HOME=/home/guest USER=guest PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 \
  PYTHONDONTWRITEBYTECODE=1 XDG_RUNTIME_DIR=/run/guest bash /home/guest/job.sh"
echo "$(. /etc/os-release; echo "$PRETTY_NAME"): ${1:-everything} OK"
