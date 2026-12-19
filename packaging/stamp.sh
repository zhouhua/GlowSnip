#!/bin/sh
# Fill Homebrew and Scoop manifests from a published GitHub Release.
set -eu
version="${1:?version like 0.24.0}"
root="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
sums="${2:-}"
if [ -z "$sums" ]; then
  sums="$(mktemp)"
  curl -fsSL "https://github.com/zhouhua/GlowSnip/releases/download/v${version}/SHA256SUMS" > "$sums"
fi
mac="$(awk -v name="GlowSnip-${version}-macOS-arm64.zip" '$2 == name { print $1 }' "$sums")"
zip="$(awk -v name="GlowSnip-${version}-windows-x64.zip" '$2 == name { print $1 }' "$sums")"
test -n "$mac"
test -n "$zip"
cat > "$root/packaging/homebrew/Casks/glowsnip.rb" <<EOF
cask "glowsnip" do
  version "${version}"
  sha256 "${mac}"
  url "https://github.com/zhouhua/GlowSnip/releases/download/v#{version}/GlowSnip-#{version}-macOS-arm64.zip"
  name "GlowSnip"
  desc "Desktop screenshot tool with a glow selection border"
  homepage "https://github.com/zhouhua/GlowSnip"

  depends_on macos: ">= :sonoma"
  depends_on arch: :arm64

  app "GlowSnip.app"
end
EOF
cat > "$root/packaging/scoop/glowsnip.json" <<EOF
{
  "version": "${version}",
  "description": "Desktop screenshot tool with a glow selection border",
  "homepage": "https://github.com/zhouhua/GlowSnip",
  "license": "Proprietary",
  "architecture": {
    "64bit": {
      "url": "https://github.com/zhouhua/GlowSnip/releases/download/v${version}/GlowSnip-${version}-windows-x64.zip",
      "hash": "${zip}"
    }
  },
  "bin": "GlowSnip.exe"
}
EOF
echo "stamped ${version}"
echo "mac ${mac}"
echo "windows zip ${zip}"
