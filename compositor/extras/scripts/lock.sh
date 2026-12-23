#!/bin/sh
# -f returns once the screen is locked: swayidle's before-sleep waits for that
# and nothing more.
exec swaylock -f -C "$HOME/.config/infinitycastlewm/swaylock.conf"
