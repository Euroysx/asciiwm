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
mkdir -p "$out/media"
"${CLANG:-clang}" --target=wasm32-$abi -isystem "$sysroot/include/wasm32-$abi" -L"$sysroot/lib/wasm32-$abi" \
  -O3 -msimd128 -fno-math-errno -I"$here" -I"$t" "$here/scene.c" -nostdlib -lc -lm \
  -Wl,--no-entry -Wl,--strip-all -Wl,-z,stack-size=262144 -o "$out/scenes.wasm"

repo=$here/..
cp "$here"/{index.html,style.css,page.js,worker.js} "$out/"
cp "$repo"/docs/media/{change.webp,change-still.webp,tour.webp,overview.webp,social.jpg} "$out/media/"
PYTHONPATH="$repo/lib" python3 -B - > "$out/scenes.js" <<'PY'
import json
from pathlib import Path
import castlelib
# The page picks a scene by number, so the order has to be the one in lib/eye/scenes.h.
print('export default ' + json.dumps([[n, colour] for n, (_, colour) in castlelib.BACKDROPS.items()]) + ';')
PY
shrink=$(command -v magick || command -v convert)
for f in "$repo"/config/backgrounds/*.jpg; do
  name=$(basename "$f" .jpg)
  # Shrinking averages in the gaps between the characters; the gain puts that light back.
  "$shrink" "$f" -resize 272x -evaluate multiply 1.8 -strip -quality 72 "$out/media/$name.webp"
done
du -sh "$out"
