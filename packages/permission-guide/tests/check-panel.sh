#!/bin/sh
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
bundle="$tmp/Fixture App.app/Contents"
mkdir -p "$bundle/MacOS"
cat > "$bundle/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleDisplayName</key><string>Atlas Viewer</string>
<key>CFBundleExecutable</key><string>fixture</string>
<key>CFBundleIdentifier</key><string>local.permission-guide.fixture</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
xcrun --sdk macosx clang -fobjc-arc -Werror -DMPG_ACCESSIBILITY=1 -framework AppKit \
  -framework CoreGraphics -framework Foundation -framework QuartzCore -framework ApplicationServices \
  PanelChecks.m -o "$bundle/MacOS/fixture"
"$bundle/MacOS/fixture"
echo 'Offscreen panel checks passed'
