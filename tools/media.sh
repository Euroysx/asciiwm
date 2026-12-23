#!/bin/bash
# Rebuild docs/media from a private demo desktop: tools/media.sh /path/to/driftwm
# Needs sway, foot, mpv, grim, ffmpeg and ImageMagick.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
raw=$(mktemp -d); trap 'rm -rf "$raw"' EXIT
out=$here/docs/media; mkdir -p "$out"
if [[ ${2:-} ]]; then cp "$2"/* "$raw"/; else /usr/bin/python3 "$here/tools/demo.py" "$1" "$raw"; fi
for name in overview build plan settings mission; do
  magick "$raw/$name.png" -strip -quality 84 "$out/$name.webp"
done
ffmpeg -v error -y -i "$raw/tour.mp4" -vf 'fps=20,scale=960:-2:flags=lanczos' -c:v libwebp_anim \
  -quality 55 -compression_level 6 -loop 0 -an "$out/tour.webp"
# Every scene that ships, in the order `drift bg cycle` shows them, in full rows.
mapfile -t scenes < <(PYTHONPATH="$here/lib" /usr/bin/python3 -c 'import driftlib; print(*driftlib.BACKDROPS, sep="\n")')
keep=$(( ${#scenes[@]} / 6 * 6 ))
files=(); for name in "${scenes[@]:0:keep}"; do files+=("$here/config/backgrounds/$name.jpg"); done
# Shrinking averages in the gaps between the characters; the gain puts that light back.
magick "${files[@]}" -resize 320x -evaluate multiply 1.9 miff:- |
  magick montage - -tile 6x -geometry +4+4 -background '#0d1117' "$raw/scenes.png"
magick "$raw/scenes.png" -strip -quality 80 "$out/scenes.webp"
# 1280x640, the size GitHub asks for in Settings > Social preview (it takes no webp)
magick "$raw/overview.png" -resize 1280x -gravity center -crop 1280x640+0+0 +repage -strip -quality 88 "$out/social.jpg"
ls -la "$out"
