#!/bin/bash
set -euo pipefail
cache=${1:?cache folder}
dst=${2:?output binary}
jobs=${3:?build jobs}
version=0.8.3
url=https://codeload.github.com/Supreeeme/xwayland-satellite/tar.gz/refs/tags/v$version
sha=8b32873d7d740143ce9efa3cfb43c17d0176b89d2e8ffaa497db709f154fc478
archive=$cache/xwayland-satellite-$version.tar.gz
src=$(mktemp -d "$cache/satellite.XXXXXXXX")
trap 'rm -rf -- "$src"' EXIT
if [[ ! -s $archive ]]; then
  curl --proto '=https' --proto-redir '=https' -fsSL --retry 3 "$url" -o "$src/source.tar.gz"
  printf '%s  %s\n' "$sha" "$src/source.tar.gz" | sha256sum -c -
  mv "$src/source.tar.gz" "$archive"
else
  printf '%s  %s\n' "$sha" "$archive" | sha256sum -c -
fi
bsdtar -xf "$archive" -C "$src" --strip-components 1
export CARGO_TARGET_DIR=$cache/satellite-target
(cd "$src" && nice -n 10 cargo build --locked --release --features fontconfig -j "$jobs")
bin=$CARGO_TARGET_DIR/release/xwayland-satellite
"$bin" :0 --test-listenfd-support
printf 'xwayland-satellite %s by Shawn Wallace\nSource: %s\n\n' "$version" "$url" > "$src/notice"
cat "$src/LICENSE" >> "$src/notice"
install -Dm644 "$src/notice" "$dst.LICENSE"
install -Dm755 "$bin" "$dst"
