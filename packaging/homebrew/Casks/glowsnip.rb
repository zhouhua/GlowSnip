cask "glowsnip" do
  version "0.26.0"
  sha256 "96ebb0749cde692708ec9b21bc80f0848877989266429c3ea2e825d0ffad405e"
  url "https://github.com/zhouhua/GlowSnip/releases/download/v#{version}/GlowSnip-#{version}-macOS-arm64.zip"
  name "GlowSnip"
  desc "Desktop screenshot tool with a glow selection border"
  homepage "https://github.com/zhouhua/GlowSnip"

  depends_on macos: ">= :sonoma"
  depends_on arch: :arm64

  app "GlowSnip.app"
end
