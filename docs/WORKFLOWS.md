# 开发、测试与打包

> 本文档由 AKV Studio 项目基于上游版本重写，适用于 Rust 重构版。

## 开发环境

仓库根目录为 Cargo workspace。Windows x64 推荐 Rust stable MSVC 和 rustfmt、Visual Studio Build Tools 的 C++ 桌面开发组件、Windows SDK、WebView2 Runtime、Node.js 24 和 npm。测试另需 Python 3、Edge 和可用的本地回环端口。NSIS 仅在生成安装包时需要。

```powershell
npm.cmd ci --prefix rust/web
npm.cmd run build --prefix rust/web
cargo run --locked -p akv-desktop
```

前端构建执行 TypeScript 检查和 Vite 打包。Tauri 和可选浏览器管理端都嵌入 `rust/web/dist`。修改前端后先重新运行前端构建，再重新编译宿主。纯 API 可直接运行 `cargo run --locked -p akv-server`。

## 回归

退出手动运行的实例，以下命令在根目录执行。示例使用 Cargo 默认输出目录，设置过 `CARGO_TARGET_DIR` 时请相应修改路径。

```powershell
cargo fmt --all --check
cargo test --locked -p akv-server
cargo build --workspace --release --locked --features web-ui
node rust/web/smoke.mjs target/release/akv-desktop.exe
node rust/web/browser-smoke.mjs target/release/akv-server.exe
python rust/smoke.py target/release/akv-server.exe
```

- Rust 测试包含存储、端口复用和三个官方 Rust SDK 的集成用例，证书轮询需要等待。
- 桌面测试通过 WebView2 调试接口驱动实际窗口，浏览器测试启动 Edge。只使用隔离的测试目录和虚构数据。不要为日常进程打开调试端口。
- HTTP 测试读取 [API 矩阵](API.zh-CN.md) 匹配成功响应。更改接口时应一起更新测试和文档。
- [迁移测试](../rust/migration_smoke.py) 依赖指定基线样本及其预期值。普通用户迁移请参照 [离线导入流程](CONFIG.md)，另见 [测试记录](../rust/VALIDATION.md)。

## Windows 交付

将 NSIS 的 `makensis.exe` 加入 PATH，或使用脚本支持的本机默认安装位置。完成上面的 release 构建后运行以下命令。

```powershell
.\rust\package\windows.ps1
Get-Content target/dist/SHA256SUMS
Get-FileHash target/dist/AKV-Studio-Setup.exe,target/dist/AKV-Studio-Windows-x64.zip
```

[打包脚本](../rust/package/windows.ps1) 可通过 `-BuildDir` 和 `-OutputDir` 指定目录。[NSIS 安装脚本](../rust/package/windows.nsi) 创建当前用户快捷方式和卸载项，保留数据目录。便携 ZIP 内含两个可执行文件、使用指南、许可证与上游署名声明。脚本生成 SHA-256 清单，未配置签名和自动发布。

## CI 与变更管理

[GitHub Actions](../.github/workflows/rust.yml) 在推送、拉取请求和手动触发时运行。Linux 任务检查格式、服务测试和 HTTP 回归。Windows 任务构建两个程序、运行桌面和浏览器测试后上传 `target/dist`。无需安装 .NET SDK。

本次 OpenSpec 变更分为 [五期实现](../openspec/changes/archive/2026-12-23-rust-desktop-emulator/tasks.md) 与 [退役和文档](../openspec/changes/archive/2026-12-23-retire-dotnet-emulator/tasks.md)。后续变更先记录提案、方案、行为规格及验收任务，再按任务实现并记录验证结果。安装 OpenSpec CLI 后在根目录运行 `openspec validate --all --strict` 检查规格。
