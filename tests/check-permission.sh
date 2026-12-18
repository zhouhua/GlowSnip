#!/bin/sh
# Build an isolated .app so the macOS guide can resolve a real, draggable bundle.
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
bundle="$tmp/GlowSnip Fixture.app/Contents"
mkdir -p "$bundle/MacOS"
cat > "$bundle/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.glowsnip.permission.fixture</string>
<key>CFBundleExecutable</key><string>fixture</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
xcrun --sdk macosx clang -fobjc-arc -Werror -mmacosx-version-min=14.0 \
  -framework AppKit -framework CoreGraphics -framework QuartzCore -framework ScreenCaptureKit \
  PermissionChecks.m -o "$bundle/MacOS/fixture"
"$bundle/MacOS/fixture"
echo 'Missing access → no capture, no system prompt, draggable app guide: passed'
