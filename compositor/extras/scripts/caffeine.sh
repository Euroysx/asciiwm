#!/bin/sh

tag=drift-caffeine

is_on() { pgrep -f "systemd-inhibit.*--who=$tag" >/dev/null; }

on() {
    is_on && return
    pkill -x swayidle
    systemd-run --user --quiet --collect --unit="$tag" \
        systemd-inhibit --what=handle-lid-switch --mode=block \
        --who="$tag" --why=caffeine \
        swayidle -w before-sleep '"$HOME/.config/asciiwm/scripts/lock.sh"'
}

off() {
    systemctl --user stop "$tag" 2>/dev/null
    pkill -f "systemd-inhibit.*--who=$tag"
    pgrep -x swayidle >/dev/null && return
    systemd-run --user --quiet --collect --unit=drift-swayidle \
        "$HOME/.config/asciiwm/scripts/idle.sh"
}

case "${1:-}" in
    on) on ;;
    off) off ;;
    toggle) if is_on; then off; else on; fi ;;
    status) if is_on; then echo on; else echo off; fi ;;
    *) echo "usage: $0 on|off|toggle|status" >&2; exit 1 ;;
esac
