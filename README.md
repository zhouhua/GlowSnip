# GlowSnip · 流光截图

面向 macOS 与 Windows 的独立桌面截图软件。目标体验为流光选区、就地标注和快捷复制。技术选型为 Tauri 2、Rust、React、TypeScript 与 Skia。

[仓库约束](AGENTS.md) · [Figma 截图主流程](https://www.figma.com/design/EYCq7FxeU8dRb4sD6en6zP/GlowSnip-Product-Design?node-id=1-6)

## 工程状态

当前为工程骨架。前端只有 npm 清单和锁文件，Rust 入口与构建脚本为占位函数。尚无可运行的桌面应用，尚未接入 Skia。设计稿和网页原型在仓库外独立维护。

## 当前可用检查

前端使用 npm。建议 Node.js 24，使用 nvm 时在仓库根目录执行 `nvm use`。其他版本的兼容范围见 [package.json](package.json)。Node 23 下安装可以结束，但锁定的 Vitest 会报 `EBADENGINE`，不能据此判断环境可用。

以下命令从仓库根目录执行。

| 命令 | 验证范围 |
|---|---|
| `npm ci` | 按锁文件安装前端依赖。会重建当前工作区的 node_modules |
| `cargo metadata --manifest-path src-tauri/Cargo.toml --no-deps --offline --format-version 1` | 离线读取 Rust 工程清单，不解析完整依赖图 |
| `git diff --check` 和 `git diff --cached --check` | 检查工作区与暂存区的空白错误 |

首次 Rust 依赖下载在 arboard 索引处超时，尚未生成 Cargo.lock。前端入口、Tauri 配置和测试未就绪，清单里的启动、构建和测试脚本还不能用于产品验收。
