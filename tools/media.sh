#!/bin/bash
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
gain() { printf "lutrgb=r='min(val*%s,255)':g='min(val*%s,255)':b='min(val*%s,255)'" "$1" "$1" "$1"; }
ffmpeg -v error -y -i "$raw/hero.mp4" -vf "fps=12,scale=960:-2:flags=area,$(gain 1.25)" \
  -c:v libwebp_anim -quality 28 -compression_level 6 -loop 0 -an "$out/hero.webp"
film() { ffmpeg -v error -y -i "$1" -vf "$2" -c:v libx264 -preset veryslow -tune animation -crf 29 -pix_fmt yuv420p -movflags +faststart -an "$here/web/films/$3.mp4"; }
ffmpeg -v error -y -i "$raw/lock.mp4" -vf "fps=12,scale=960:-2:flags=area,$(gain 1.25)" \
  -c:v libwebp_anim -quality 28 -compression_level 6 -loop 0 -an "$out/lock.webp"
mkdir -p "$out/scenes" "$here/web/films"
film "$raw/hero.mp4" "fps=30,scale=1120:-2:flags=area,$(gain 1.25)" hero
film "$raw/lock.mp4" "fps=30,scale=1100:-2:flags=area,$(gain 1.25)" lock
film "$raw/bar.mp4" "fps=30,crop=1280:432:0:0,scale=1100:-2:flags=lanczos,$(gain 1.1)" bar
for clip in whale dragon spider ufo koi matrix eye kraken titan angler; do
  ffmpeg -v error -y -i "$raw/$clip.mp4" -vf "fps=12,scale=480:-2:flags=area,$(gain 1.5)" \
    -c:v libwebp_anim -quality 34 -compression_level 6 -loop 0 -an "$out/scenes/$clip.webp"
done
ffmpeg -v error -y -i "$raw/change.mp4" -vf "fps=12,scale=960:-2:flags=area,$(gain 1.2)" \
  -c:v libwebp_anim -quality 26 -compression_level 6 -loop 0 -an "$out/change.webp"
ffmpeg -v error -y -i "$raw/bar.mp4" -vf "fps=15,crop=1280:432:0:0,scale=960:-2:flags=lanczos,$(gain 1.1)" \
  -c:v libwebp_anim -quality 50 -compression_level 6 -loop 0 -an "$out/bar.webp"
read -r begin end < "$raw/install.txt"
IFS=' ' read -r a b fast < <(awk -v s="$begin" -v e="$end" 'BEGIN { a = s + 1.5; b = e - 2; print a, b, (b - a) / 12 }')
ffmpeg -v error -y -i "$raw/install.mp4" -filter_complex \
  "[0:v]split=3[x][y][z];[x]trim=0.8:${a},setpts=PTS-STARTPTS[x1];[y]trim=${a}:${b},setpts=(PTS-STARTPTS)/${fast}[y1];[z]trim=${b},setpts=PTS-STARTPTS,tpad=stop_mode=clone:stop_duration=2[z1];[x1][y1][z1]concat=n=3,fps=12,crop=960:680,scale=960:-2:flags=lanczos[o]" \
  -map '[o]' -c:v libwebp_anim -quality 60 -compression_level 6 -loop 0 -an "$out/install.webp"
magick "$out/install.webp" -coalesce "$raw/install-%04d.png"
ffmpeg -v error -y -framerate 12 -i "$raw/install-%04d.png" -vf tpad=stop_mode=clone:stop_duration=4 -c:v libx264 -preset veryslow -crf 26 -pix_fmt yuv420p -movflags +faststart -an "$here/web/films/install.mp4"
rm -f "$raw"/install-*.png
mapfile -t scenes < <(PYTHONPATH="$here/lib" /usr/bin/python3 -c 'import awmlib; print(*awmlib.BACKDROPS, sep="\n")')
keep=$(( ${#scenes[@]} / 6 * 6 ))
files=(); for name in "${scenes[@]: -keep}"; do files+=("$here/config/backgrounds/$name.jpg"); done
magick "${files[@]}" -resize 320x -evaluate multiply 1.9 miff:- |
  magick montage - -tile 6x -geometry +4+4 -background '#0d1117' "$raw/scenes.png"
magick "$raw/scenes.png" -strip -quality 80 "$out/scenes.webp"
ffmpeg -v error -y -ss 5 -i "$raw/hero.mp4" -frames:v 1 "$raw/social.png"
magick "$raw/social.png" -resize 1280x -gravity south -crop 1280x640+0+0 +repage -evaluate multiply 1.2 -strip -quality 88 "$out/social.jpg"
ls -la "$out"
