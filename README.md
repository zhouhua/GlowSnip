# GlowSnip · 流光截图

macOS 和 Windows 桌面截图工具，使用 Tauri 2、Rust、React、TypeScript 和 Skia。[仓库约束](AGENTS.md) · [截图设计](https://www.figma.com/design/EYCq7FxeU8dRb4sD6en6zP/GlowSnip-Product-Design?node-id=1-6)

## 0.1.5 本地试用

关闭主窗口后，macOS 点击程序坞图标，Windows 点击任务栏图标即可重新打开。也可从菜单栏或系统托盘选择「打开 GlowSnip」。使用「退出」完全结束进程。

- macOS 用户可直接在主窗口点击「去授权」。尚未授权时，使用截图快捷键、菜单栏「截图」或「开始截图」也会打开相同的系统设置和悬浮条。将浮条中的 GlowSnip 图标拖入系统设置的屏幕录制列表，打开开关。已在列表中时直接检查开关即可。若系统要求重启，请退出并重新启动。浮条指向当前运行的应用包，开发模式下的裸程序没有可拖放的 .app。
- 默认快捷键为 macOS ⌘⇧A / Windows Ctrl+Shift+A。点击主界面快捷键区域后，可以按下自定义组合或使用建议。保存成功后才替换原绑定。清除并保存可关闭全局快捷键。系统保留按键不一定能被录入或注册。
- 选择「开始截图」或使用快捷键，冻结捕获时鼠标所在的单个显示器。
- 指向窗口预览可见范围，滚轮切换候选，单击选中或直接拖动框选。窗口选取裁切当前屏幕可见内容，不会恢复被其他窗口遮住的像素。
- 拖动选区移动，八个控制柄缩放，方向键移动一实际像素，按住 Shift 移动十像素。G 临时切换流光，主窗口的流光开关会保存偏好。
- 支持矩形、椭圆、箭头、画笔、文字、马赛克、模糊、实色遮挡。按住鼠标越界再返回时，形状保持原起点，画笔在边界断开，整笔仍可一次撤销。选择工具后可连续绘制。按住 Option / Alt 可以在旧标注上强制画新标注。
- 点击 T 后在选区内单击输入文字。回车换行，⌘/Ctrl+Enter、属性栏的回车按钮或单击画布空白处确认文字。输入中 Esc 或右键放弃当前文字修改，选词时由输入法处理按键。点「保存」或「完成」会先提交正在编辑的文字。
- 双击已有文字重新编辑，清空后确认可删除。拖动或用方向键移动，调整字号改变大小。属性栏可加粗、切换文字色和背景色，背景可设为透明。单条上限为 2048 个 UTF-16 代码单元。文字超出选区或图层大小限制时，提示缩小字号或精简内容。
- 点击工具栏的四格图标，选择马赛克、模糊或实色遮挡后拖出矩形。前两种可选弱、中、强，实色可选颜色。单击已画的遮挡区域可切换方式。大范围拖动时使用低分辨率预览，松手后按原始像素重算。调整选区时，放大镜接近遮挡边界会暂时隐藏。
- 敏感信息建议用实色遮挡。马赛克和模糊可能仍能辨认内容。导出前先移除实色覆盖范围内的原像素，再依次计算马赛克和模糊，最后重绘实色区域并叠加普通标注。复制和 PNG 都只包含最终像素。
- 单击标注的线条或遮挡区域选中对象，重叠时优先选中上层。拖动移动，拖控制点缩放或改变箭头端点。方向键微调当前对象，Shift 加速。下方可改色、调整线宽或删除。Delete / Backspace 也可删除。每次拖动只记一步撤销。
- 右键一次只退出当前层，依次为对象编辑、绘制工具、整次截图。没有激活工具时，退出对象编辑后直接回到选区。未编辑文字时 Esc 直接丢弃整次截图。
- ⌘/Ctrl+A 全选，⌘/Ctrl+Z 撤销，⌘/Ctrl+Shift+Z 重做。Enter、⌘/Ctrl+C、双击空白选区或完成按钮复制，⌘/Ctrl+S 另存 PNG。取消保存对话框后可继续编辑。

## 构建与检查

建议 Node.js 24，使用 nvm 时先执行 `nvm use`。Node 23 不满足锁定的 Vitest 版本要求。需要 Rust stable、相应平台工具链、macOS 14+ 与支持 ScreenCaptureKit 的 SDK，或 Windows MSVC 构建环境与 WebView2。首次构建需要访问 npm、crates.io 和 rust-skia 的预编译依赖。

从仓库根目录执行。普通桌面启动会注册快捷键和显示窗口。自动化使用独立的隐藏测试构建。

| 命令 | 用途 |
|---|---|
| `npm ci` | 按锁文件安装前端依赖 |
| `npm run tauri dev` | 运行桌面应用。单独运行 `npm run dev` 只提供前端预览 |
| `npm run build` | TypeScript 检查和 Vite 打包 |
| `npm test` | 坐标、倍率、移动、缩放、面板避让、越界手势、标注变换及快捷键 |
| `cargo test --manifest-path src-tauri/Cargo.toml --locked` | PNG、遮挡合成、裁切边界、撤销与会话隔离 |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings` | Rust 静态检查 |
| `sh tests/check-permission.sh` | macOS 离线检查未授权时的捕获拦截、设置目标和拖放浮条生命周期 |
| `npm run test:desktop` | 隐藏 WebView 验证前端输入、IPC、原生合成与退出 |
| `npm run tauri build -- --bundles app` | 在 Mac 上构建应用包，位于 src-tauri/target/release/bundle/macos/ |

测试专用的 `smoke-test` 特性会屏蔽真实热键、捕获、保存面板和剪贴板，不用于分发。macOS 下先在隐藏主窗口模拟截图快捷键和缺少权限的响应，验证授权引导被调用一次，不打开真实系统设置。测试图由 `src-tauri/src/session.rs` 生成。按 2× 映射到 800 × 600 视口，从逻辑 (100,80) 到 (300,180)，分别正向开光和反向关光，检查两份 400 × 200 PNG 的每一个像素，输出至 `artifacts/checks/`。第三次绘制三种遮挡，检查预览采样和导出 PNG 的全部像素。第四次模拟输入法选词和双击重编，核对中英文双行文字的属性、字形、背景和导出像素。第五次验证越界绘制、丢失松手消息、失焦中断、标注命中、移动、缩放、改色、微调、右键逐层退出、强制叠画、删除及撤销重做，再模拟关闭保存面板并按 Esc，验证会话释放。验收日志应同时出现四次 exact match 和一次 cancel released。

## 实现范围

- Rust 持有原帧、会话版本和已提交的编辑。预览启动时通过二进制 IPC 传一次像素副本，拖动和动画不逐帧传图。React 与 WebView 负责手势、SVG 预览和 CSS 流光。无标注直接裁切。文字使用系统字体，在 WebView 内按实际倍率单独栅格化，Rust 校验图层尺寸和内容格式，再由 Skia CPU 与其他标注合成。PNG 不附带文字原文或撤销记录。编辑预览与成图可能存在抗锯齿差异。GPU / SkSL 渲染尚未接入。
- macOS 使用 ScreenCaptureKit，Windows 暂用 GDI。当前捕获一次只覆盖一个显示器，尚未实现唤起后换屏、内容级识别、历史记录、贴图、长截图、OCR、翻译、AI 和录屏等后续功能。
- 工程内的山景练习图来自 [GlowSnip 自有 Figma 插画](https://www.figma.com/design/EYCq7FxeU8dRb4sD6en6zP/GlowSnip-Product-Design?node-id=1-10)。流光使用已有光谱配色，图标见 `public/mark.svg`。直接依赖声明见 [THIRD_PARTY_NOTICES](src-tauri/THIRD_PARTY_NOTICES.txt)。构建不依赖外部设计文件或博客。

## 可复用的权限引导

[permission-guide](packages/permission-guide/README.md) 提供独立的 macOS 浮条、Rust 接口和可选 React 权限行。应用仅接入屏幕录制。调用窗口校验在 `src-tauri/src/main.rs`，主线程调度在 `src-tauri/src/platform.rs`，前端命令在 `src/native.ts`。开发测试不应更改真实授权。
