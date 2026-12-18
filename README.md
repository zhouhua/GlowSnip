# GlowSnip · 流光截图

面向 macOS 与 Windows 的独立桌面截图软件。设计采用流光选区、就地标注和快捷复制。计划使用 Tauri 2、Rust、React、TypeScript 与 Skia。

## 当前状态

初始工程骨架。已迁入 npm 清单与锁文件、Cargo 清单、Rust 占位入口和构建脚本。尚无可运行的桌面应用，尚未接入 Skia。前端入口、Tauri 配置和测试仍待建立。

原始环境中 npm 安装完成，Cargo 下载 arboard 索引时超时，尚未生成 Cargo.lock。下一步先恢复可重复构建，并将生成的应用锁文件纳入 Git。

## 设计与验证

[在 Figma 查看截图主流程](https://www.figma.com/design/EYCq7FxeU8dRb4sD6en6zP/GlowSnip-Product-Design?node-id=1-6)。设计稿和早期网页原型独立维护，本项目不依赖它们运行。

建议首个可验证场景为固定样图裁切。使用相同输入、相同选区，在开启和关闭流光时分别导出，解码后都应与参考裁切逐像素一致。真实系统截屏需另行验证。
