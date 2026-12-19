cask "glowsnip" do
  version "0.24.0"
  sha256 "638f68bb69e2227e1b8aa19f30df5ef903532df62a35329b6fe60fd8c51ac28f"
  url "https://github.com/zhouhua/GlowSnip/releases/download/v#{version}/GlowSnip-#{version}-macOS-arm64.zip"
  name "GlowSnip"
  desc "Desktop screenshot tool with a glow selection border"
  homepage "https://github.com/zhouhua/GlowSnip"

  depends_on macos: ">= :sonoma"
  depends_on arch: :arm64

  app "GlowSnip.app"
end
