# GlowSnip · 流光截图

macOS 和 Windows 桌面截图工具，使用 Tauri 2、Rust、React、TypeScript 和 Skia。[仓库约束](AGENTS.md) · [截图设计](https://www.figma.com/design/EYCq7FxeU8dRb4sD6en6zP/GlowSnip-Product-Design?node-id=1-6)

## 0.1.0 本地试用

启动后可选「样图练习」或「像素校验」。这两个入口不申请屏幕录制权限，按 Esc 返回。关闭主窗口后应用常驻，使用菜单栏或托盘重新打开或退出。

- 选择「开始截图」或按 macOS ⌘⇧A / Windows Ctrl+Shift+A，冻结捕获时鼠标所在的单个显示器。可在主窗口改用 S、G 或 X 搭配相同修饰键。macOS 需在隐私与安全性设置中允许屏幕录制，系统要求时退出再启动。
- 指向窗口预览可见范围，滚轮切换候选，单击选中或直接拖动框选。窗口选取裁切当前屏幕可见内容，不会恢复被其他窗口遮住的像素。
- 拖动选区移动，八个控制柄缩放，方向键移动一实际像素，按住 Shift 移动十像素。G 临时切换流光，主窗口的流光开关会保存偏好。
- 支持矩形、椭圆、箭头、画笔、实色遮挡。选择工具后连续绘制，右键退出工具，再右键丢弃截图。Esc 直接退出整次截图。
- ⌘/Ctrl+A 全选，⌘/Ctrl+Z 撤销，⌘/Ctrl+Shift+Z 重做。Enter、⌘/Ctrl+C、双击空白选区或完成按钮复制，⌘/Ctrl+S 另存 PNG。取消保存对话框后可继续编辑。

## 构建与检查

建议 Node.js 24，使用 nvm 时先执行 `nvm use`。Node 23 不满足锁定的 Vitest 版本要求。需要 Rust stable、相应平台工具链、macOS 14+ 与支持 ScreenCaptureKit 的 SDK，或 Windows MSVC 构建环境与 WebView2。首次构建需要访问 npm、crates.io 和 rust-skia 的预编译依赖。

从仓库根目录执行。普通桌面启动会注册快捷键和显示窗口。自动化使用独立的隐藏测试构建。

| 命令 | 用途 |
|---|---|
| `npm ci` | 按锁文件安装前端依赖 |
| `npm run tauri dev` | 运行桌面应用。单独运行 `npm run dev` 只提供前端预览 |
| `npm run build` | TypeScript 检查和 Vite 打包 |
| `npm test` | 坐标、倍率、移动、缩放和面板避让 |
| `cargo test --manifest-path src-tauri/Cargo.toml --locked` | PNG、Skia 遮挡、撤销与会话隔离 |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings` | Rust 静态检查 |
| `npm run test:desktop` | 隐藏 WebView 验证前端输入、IPC、原生合成与退出 |
| `npm run tauri build -- --bundles app` | 在 Mac 上构建应用包，位于 src-tauri/target/release/bundle/macos/ |

测试专用的 `smoke-test` 特性会屏蔽真实热键、捕获、保存面板和剪贴板，不用于分发。测试图由 `src-tauri/src/session.rs` 生成。按 2× 映射到 800 × 600 视口，从逻辑 (100,80) 到 (300,180)，分别正向开光和反向关光，检查两份 400 × 200 PNG 的每一个像素，输出至 `artifacts/checks/`。第三次模拟关闭保存面板再按 Esc，验证会话释放。验收日志应同时出现两次 exact match 和一次 cancel released。

## 实现范围

- Rust 持有原帧、会话版本和已提交的编辑。预览启动时通过二进制 IPC 传一次像素副本，拖动和动画不逐帧传图。React 与 WebView 负责手势、SVG 预览和 CSS 流光。无标注直接裁切，标注由原生 Skia CPU 合成。编辑预览与成图可能存在抗锯齿差异。GPU / SkSL 渲染尚未接入。
- macOS 使用 ScreenCaptureKit，Windows 暂用 GDI。当前捕获一次只覆盖一个显示器，尚未实现唤起后换屏、内容级识别、历史记录、贴图、长截图、OCR、翻译、AI 和录屏等后续功能。
- 工程内的山景练习图来自 [GlowSnip 自有 Figma 插画](https://www.figma.com/design/EYCq7FxeU8dRb4sD6en6zP/GlowSnip-Product-Design?node-id=1-10)。流光使用已有光谱配色，图标见 `public/mark.svg`。直接依赖声明见 [THIRD_PARTY_NOTICES](src-tauri/THIRD_PARTY_NOTICES.txt)。构建不依赖外部设计文件或博客。
