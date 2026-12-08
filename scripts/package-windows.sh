#!/usr/bin/env bash
# Cross-builds trees.exe on Linux (mingw) and zips it with libmpv into
# dist/trees-<version>-windows-x64.zip, ready to hand to a tester.
# Needs: rustup target x86_64-pc-windows-gnu, mingw-w64, curl, unzip, zip.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
MPV_VERSION=0.42.0
MPV_SHA=8e5f77430efc53ef175804ba6618527e3af0448a0dcabf04d3cc72659d1a6fce
MPV_ZIP=vendor/libmpv-v$MPV_VERSION-x86_64-w64-mingw32-lgpl.zip

cargo build --release --target x86_64-pc-windows-gnu
mkdir -p vendor
if [ ! -f "$MPV_ZIP" ]; then
  curl -fsSL -o "$MPV_ZIP" "https://github.com/mpv-player/mpv/releases/download/v$MPV_VERSION/$(basename "$MPV_ZIP")"
fi
echo "$MPV_SHA  $MPV_ZIP" | sha256sum -c -

OUT=dist/trees-$VERSION-windows-x64
rm -rf "$OUT" "$OUT.zip"
mkdir -p "$OUT"
cp target/x86_64-pc-windows-gnu/release/trees.exe "$OUT/"
unzip -q -j "$MPV_ZIP" libmpv-2.dll LICENSE.LGPL -d "$OUT"
mv "$OUT/LICENSE.LGPL" "$OUT/libmpv-LICENSE.LGPL.txt"
cp docs/TESTING.md "$OUT/READ ME FIRST.md"
(cd dist && zip -q -r -9 "$(basename "$OUT").zip" "$(basename "$OUT")")
ls -la "$OUT.zip"
