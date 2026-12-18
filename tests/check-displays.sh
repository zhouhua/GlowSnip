#!/bin/sh
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
xcrun --sdk macosx clang -fobjc-arc -Werror -mmacosx-version-min=14.0 \
  -framework AppKit -framework CoreGraphics -framework ScreenCaptureKit \
  DisplayChecks.m -o "$tmp/geometry"
"$tmp/geometry"
echo 'Display intersections, negative origins and mixed scales: passed'
