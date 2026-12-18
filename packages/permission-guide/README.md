# mac-permission-guide

在 macOS 桌面应用中提供主动授权入口。用户点击按钮后，组件打开对应的系统设置页，并在旁边显示可拖动的当前应用图标。用户亲自将应用拖入列表并打开开关。系统设置关闭或切到其他应用时浮条隐藏。授权生效、点击关闭或约 3 分钟超时后结束引导。

| 使用场景 | 引入内容 |
|---|---|
| Rust / Tauri | 通过 Cargo 路径依赖引入本目录。原生库不依赖 Tauri |
| AppKit | 直接编译 native/PermissionGuide.m，开启 ARC，导入同目录头文件，链接 AppKit、CoreGraphics、Foundation 和 QuartzCore |
| React | 引入 react/index.tsx 或仅使用 usePermissionGuide。由宿主提供两个异步操作，不直接访问系统 API |

## Rust 接入

例如把解压后的 permission-guide 放在仓库的 packages/ 下，在平级的 src-tauri/Cargo.toml 添加以下内容。

```toml
[target.'cfg(target_os = "macos")'.dependencies]
mac-permission-guide = { path = "../packages/permission-guide" }
```

在 AppKit 主线程执行。Tauri 宿主可在异步命令中用 window.run_on_main_thread 调度，再把结果传回调用方。

```rust
use mac_permission_guide::{Error, Permission};

fn screen_recording(open: bool) -> Result<&'static str, Error> {
    let screen = Permission::ScreenRecording;
    let status = if open { screen.open_settings()? } else { screen.status()? };
    Ok(status.as_str())
}
```

- 读取状态用 status()，不弹出设置。仅在用户主动点击后调用 open_settings()。调用 dismiss() 可结束当前权限的引导，不撤销系统授权。
- 默认只有屏幕录制。需要辅助功能的宿主可在依赖上加 `features = ["accessibility"]`，再用 Permission::Accessibility。原生直接编译时等效选项为 MPG_ACCESSIBILITY=1 并链接 ApplicationServices。此功能默认不编译。
- 非 macOS 目标直接使用本库时返回 unsupported。在其他线程访问 AppKit 时返回 WrongThread。未打包成 .app 时没有可拖动的文件，屏幕录制可退回系统授权提示。
- 入口只接受内置的权限类型。宿主负责校验调用窗口和业务授权范围，前端不要传入任意系统设置 URL 或应用路径。

## React 接入

需要支持 TypeScript、JSX、CSS 导入的工程，使用 React 18 或更新版本。在宿主的 IPC 适配层创建稳定的对象，组件通过参数接收它。

```tsx
import { PermissionRow, usePermissionGuide, type PermissionAdapter } from './packages/permission-guide/react'

function RecordingAccess({ adapter }: { adapter: PermissionAdapter | null }) {
  const guide = usePermissionGuide(adapter)
  return <>
    <PermissionRow guide={guide} label="屏幕录制权限" locale="zh" />
    {guide.failed && <p>无法打开系统设置，请重试。</p>}
    {guide.status === 'guiding' && <p>将悬浮条上的应用图标拖入列表，打开开关。</p>}
  </>
}
```

适配器的 status() 和 openSettings() 返回 Promise，成功时返回 required、guiding、granted 或 unsupported。失败时拒绝 Promise。传入 null 会隐藏入口。组件重新获得焦点时刷新状态，引导中每 1.5 秒检查一次，原生引导关闭后停止轮询。卸载时释放监听与计时器。检测失败显示 unknown，可用 guide.refresh() 重试。

组件支持 zh / en 文案，可传 icon、actionIcon、className。使用 --mpg-surface、--mpg-accent、--mpg-text、--mpg-secondary、--mpg-success 覆盖颜色。原生浮条读取系统语言、当前应用包的显示名称和图标。长名称悬停可查看全文。

## 验证范围

从本目录运行 `cargo test --locked --all-features`。在装有 Xcode 的 Mac 上运行 `sh tests/check-panel.sh`，使用隔离的临时应用包检查宿主识别、拖放文件 URL 和关闭后的清理。React 状态测试可在装有 Vitest 的工程里运行 tests/controller.test.ts。

测试不切换系统权限。实际设置页接收拖放、系统要求的身份确认和重新启动，需要在目标 macOS 版本上实测。单个进程只保留一个引导浮条。不要把系统设置已打开当作已授权。其他权限可能需要不同的系统交互，不能仅替换标题。
