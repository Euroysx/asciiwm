#!/bin/sh

BIN=wvkbd-deskintl
command -v "$BIN" >/dev/null 2>&1 || BIN="$HOME/wvkbd/wvkbd-deskintl"
PIDFILE="${XDG_RUNTIME_DIR:-/tmp}/wvkbd.pid"

if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
    kill -s RTMIN "$(cat "$PIDFILE")"
else
    "$BIN" & echo $! > "$PIDFILE"
fi
