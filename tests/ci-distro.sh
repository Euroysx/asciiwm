#!/bin/bash
# A new user on any distribution: packages, build, check, first start, removal.
# Runs as root in a throwaway container: docker run -v "$PWD:/src:ro" IMAGE sh /src/tests/ci-distro.sh
set -euo pipefail
src=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
[[ $EUID == 0 && ( -n ${CI:-} || -n ${AWM_THROWAWAY:-} ) ]] || { echo 'For a throwaway container only' >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive
# A mirror can be half way through an update.
for try in 1 2 3 4; do
  if "$src/lib/deps.sh" install </dev/null; then break; fi
  [[ $try != 4 ]] || { echo 'The packages could not be installed' >&2; exit 1; }
  sleep $((try * 60))
done
# The private desktop of the tests.
case $("$src/lib/deps.sh" command) in
  pacman*) pacman -S --needed --noconfirm sway wtype ;;
  apt-get*) apt-get install -y --no-install-recommends sway wtype ;;
  dnf*) dnf install -y --setopt=install_weak_deps=False sway wtype ;;
  zypper*) zypper --non-interactive install --no-recommends sway wtype ;;
  xbps*) xbps-install -y sway wtype ;;
  apk*) apk add sway wtype ;;
esac
# A container may not hand out the priority some distributions give sway: a copy has none.
sway=$(command -v sway)
cp "$sway" "$sway.plain" && mv -f "$sway.plain" "$sway"
if [[ ${1:-} == packages ]]; then
  # The preflight alone, as a user, in a minute instead of twenty.
  job='./setup.sh --check'
else
  job='./setup.sh && root=$HOME/.local/share/asciiwm && "$root/awm" doctor &&
    /usr/bin/python3 tests/headless/check.py --startup "$root/asciiwm" &&
    /usr/bin/python3 tests/headless/smooth.py "$root/asciiwm" &&
    AWM_THROWAWAY=1 AWM_LOCK_REAL=1 /usr/bin/python3 tests/headless/lock.py "$root/asciiwm" &&
    ./setup.sh </dev/null && ./uninstall.sh && [[ ! -e $root ]]'
fi
if command -v useradd >/dev/null; then useradd -m you; else adduser -D you; fi
echo 'you:let me in' | chpasswd  # for the lock screen
mkdir -p /run/you && chown you /run/you && chmod 700 /run/you
cp -R "$src" /home/you/awm && chown -R you /home/you/awm
printf '%s\n' 'set -euo pipefail' 'cd ~/awm' "$job" > /home/you/job.sh
su -s /bin/bash you -c "env -i HOME=/home/you USER=you PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 \
  PYTHONDONTWRITEBYTECODE=1 XDG_RUNTIME_DIR=/run/you bash /home/you/job.sh"
echo "$(. /etc/os-release; echo "$PRETTY_NAME"): ${1:-everything} OK"
