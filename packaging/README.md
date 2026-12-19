# 发布通道

GitHub Release 是源头。应用内更新只读取：

`https://github.com/zhouhua/GlowSnip/releases/latest/download/latest.json`

这个地址会跳转到 GitHub 的文件下载。更新检查只跟随 https 跳转，不会自行安装。

推送 `main` 或打开 Pull Request 时，[CI](../.github/workflows/ci.yml) 会跑前端测试、macOS 的 `cargo test` 与 clippy，以及 Windows 的 `cargo check --locked`。

打 `v*` 标签后，[Release 工作流](../.github/workflows/release.yml) 会构建：

- `GlowSnip-<version>-macOS-arm64.zip`
- `GlowSnip-<version>-windows-x64.exe`
- `GlowSnip-<version>-windows-x64.zip`
- `latest.json`
- `SHA256SUMS`

当前 Mac 包是临时签名，没有公证。

## Homebrew

官方库需要公证。当前先用独立 tap：

```
brew tap zhouhua/glowsnip
brew install --cask glowsnip
```

发版后执行 `sh packaging/stamp.sh <version>`，把 `packaging/homebrew/Casks/glowsnip.rb` 同步到 `zhouhua/homebrew-glowsnip`。

## Scoop

```
scoop bucket add glowsnip https://github.com/zhouhua/scoop-glowsnip
scoop install glowsnip
```

同一条 stamp 命令会更新 `packaging/scoop/glowsnip.json`，再同步到 `zhouhua/scoop-glowsnip`。Scoop 使用便携 zip，不走安装器。

## 尚未接入

- Homebrew 官方 cask、Scoop 主库：需要稳定公证或签名，以及公开下载记录。
- Mac App Store、Microsoft Store：需要商店账号和对应打包。
- winget：需要单独的清单仓库和安装器静默参数。
- 独立 CDN：等发布通道从 GitHub Releases 迁走时，再改程序里的更新常量。
