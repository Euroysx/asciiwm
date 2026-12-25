#!/bin/bash
# Build the live showcase page into a folder: web/build.sh OUTDIR
# Needs clang and lld with wasm32, wasi-libc, cc, pkg-config, cairo, the DejaVu fonts, python and ImageMagick.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
out=${1:?output folder required}
sysroot=${WASI_SYSROOT:-}
if [[ -z $sysroot ]]; then
  for d in /usr/share/wasi-sysroot /usr; do [[ -d $d/include/wasm32-wasi ]] && { sysroot=$d; break; }; done
fi
[[ $sysroot ]] || { echo 'wasi-libc not found; set WASI_SYSROOT' >&2; exit 1; }
abi=wasi; [[ -d $sysroot/include/wasm32-wasip1 ]] && abi=wasip1
for font in 'DejaVu Sans' 'DejaVu Sans Mono'; do
  [[ $(fc-match "$font:bold" family) == "$font"* ]] || { echo "font missing: $font" >&2; exit 1; }
done
t=$(mktemp -d); trap 'rm -rf -- "$t"' EXIT
read -ra flags <<< "$(pkg-config --cflags --libs cairo)"
cc -O1 "$here/bake.c" "${flags[@]}" -lm -o "$t/bake"
"$t/bake" > "$t/font.h"
mkdir -p "$out/media/clips"
"${CLANG:-clang}" --target=wasm32-$abi -isystem "$sysroot/include/wasm32-$abi" -L"$sysroot/lib/wasm32-$abi" \
  -O3 -msimd128 -fno-math-errno -I"$here" -I"$t" "$here/scene.c" -nostdlib -lc -lm \
  -Wl,--no-entry -Wl,--strip-all -Wl,-z,stack-size=262144 -o "$out/scenes.wasm"

repo=$here/..
cp "$here"/{index.html,style.css,page.js,worker.js} "$out/"
cp "$repo"/docs/media/social.jpg "$out/media/"
cp "$here"/films/*.mp4 "$out/media/"
cp "$repo"/docs/media/scenes/*.webp "$out/media/clips/"
# Light first pictures of the films, shown until a film is needed. The installer's shows its end.
for film in hero bar; do magick "$repo/docs/media/$film.webp[0]" -strip -quality 60 "$out/media/poster-$film.webp"; done
magick "$repo/docs/media/lock.webp" -coalesce -delete 0-59 -delete 1--1 -strip -quality 60 "$out/media/poster-lock.webp"
magick "$repo/docs/media/install.webp" -coalesce -delete 0--2 -strip -quality 60 "$out/media/poster-install.webp"
PYTHONPATH="$repo/lib" python3 -B - > "$out/scenes.js" <<'PY'
import json
from pathlib import Path
import awmlib
# The page picks a scene by number, so the order has to be the one in lib/eye/scenes.h.
print('export default ' + json.dumps([[n, colour] for n, (_, colour) in awmlib.BACKDROPS.items()]) + ';')
PY
shrink=$(command -v magick || command -v convert)
for f in "$repo"/config/backgrounds/*.jpg; do
  name=$(basename "$f" .jpg)
  # Shrinking averages in the gaps between the characters; the gain puts that light back.
  "$shrink" "$f" -resize 400x -evaluate multiply 1.7 -strip -quality 68 "$out/media/$name.webp"
done
du -sh "$out"
