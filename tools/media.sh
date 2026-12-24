#!/bin/bash
# Rebuild docs/media from a private demo desktop: tools/media.sh /path/to/asciiwm
# Needs sway, foot, mpv, grim, ffmpeg, ImageMagick, cc and wayland-scanner.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
raw=$(mktemp -d); trap 'rm -rf "$raw"' EXIT
out=$here/docs/media; mkdir -p "$out"
if [[ ${2:-} ]]; then cp "$2"/* "$raw"/; else
  /usr/bin/python3 "$here/tools/demo.py" "$1" "$raw"
  /usr/bin/python3 "$here/tools/showcase.py" "$1" "$raw"
fi
for name in overview build plan menu settings mission; do
  magick "$raw/$name.png" -strip -quality 84 "$out/$name.webp"
done
ffmpeg -v error -y -i "$raw/tour.mp4" -vf 'fps=20,scale=960:-2:flags=lanczos' -c:v libwebp_anim \
  -quality 55 -compression_level 6 -loop 0 -an "$out/tour.webp"
# The scenes with a moving mouse, then the scene changing behind open apps. The gain puts back
# the light that shrinking loses in the gaps between the characters.
gain() { printf "lutrgb=r='min(val*%s,255)':g='min(val*%s,255)':b='min(val*%s,255)'" "$1" "$1" "$1"; }
six=(kaiju dragon clash koi jelly owl); inputs=(); graph=''
for i in "${!six[@]}"; do
  inputs+=(-i "$raw/${six[i]}.mp4")
  graph+="[$i:v]fps=12,scale=476:-2:flags=area,$(gain 1.45),pad=480:272:2:2:0x0d1117[v$i];"
done
ffmpeg -v error -y "${inputs[@]}" -filter_complex \
  "${graph}[v0][v1][v2][v3][v4][v5]xstack=inputs=6:layout=0_0|w0_0|0_h0|w0_h0|0_h0+h0|w0_h0+h0[o]" -map '[o]' \
  -c:v libwebp_anim -quality 30 -compression_level 6 -loop 0 "$out/mouse.webp"
ffmpeg -v error -y -i "$raw/change.mp4" -vf "fps=12,scale=960:-2:flags=area,$(gain 1.2)" \
  -c:v libwebp_anim -quality 26 -compression_level 6 -loop 0 -an "$out/change.webp"
ffmpeg -v error -y -ss 2.6 -i "$raw/change.mp4" -vf "scale=960:-2:flags=area,$(gain 1.2)" -frames:v 1 -quality 80 "$out/change-still.webp"
ffmpeg -v error -y -i "$raw/bar.mp4" -vf "fps=15,crop=1280:432:0:0,scale=960:-2:flags=lanczos,$(gain 1.1)" \
  -c:v libwebp_anim -quality 50 -compression_level 6 -loop 0 -an "$out/bar.webp"
# The installer: start and end as they were, the long build in between in twelve seconds.
read -r begin end < "$raw/install.txt"
IFS=' ' read -r a b fast < <(awk -v s="$begin" -v e="$end" 'BEGIN { a = s + 1.5; b = e - 2; print a, b, (b - a) / 12 }')
ffmpeg -v error -y -i "$raw/install.mp4" -filter_complex \
  "[0:v]split=3[x][y][z];[x]trim=0.8:${a},setpts=PTS-STARTPTS[x1];[y]trim=${a}:${b},setpts=(PTS-STARTPTS)/${fast}[y1];[z]trim=${b},setpts=PTS-STARTPTS,tpad=stop_mode=clone:stop_duration=2[z1];[x1][y1][z1]concat=n=3,fps=12,crop=960:680,scale=960:-2:flags=lanczos[o]" \
  -map '[o]' -c:v libwebp_anim -quality 60 -compression_level 6 -loop 0 -an "$out/install.webp"
# The newest scenes in the order `awm bg cycle` shows them, as many as fill whole rows.
mapfile -t scenes < <(PYTHONPATH="$here/lib" /usr/bin/python3 -c 'import awmlib; print(*awmlib.BACKDROPS, sep="\n")')
keep=$(( ${#scenes[@]} / 6 * 6 ))
files=(); for name in "${scenes[@]: -keep}"; do files+=("$here/config/backgrounds/$name.jpg"); done
# Shrinking averages in the gaps between the characters; the gain puts that light back.
magick "${files[@]}" -resize 320x -evaluate multiply 1.9 miff:- |
  magick montage - -tile 6x -geometry +4+4 -background '#0d1117' "$raw/scenes.png"
magick "$raw/scenes.png" -strip -quality 80 "$out/scenes.webp"
# 1280x640, the size GitHub asks for in Settings > Social preview (it takes no webp)
magick "$raw/overview.png" -resize 1280x -gravity center -crop 1280x640+0+0 +repage -strip -quality 88 "$out/social.jpg"
ls -la "$out"
