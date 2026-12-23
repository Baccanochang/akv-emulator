## Why

现有模拟器需要独立配置 HTTPS 和 SDK，缺少本地可视化管理入口。让开发者从桌面直接创建测试数据，并让现有应用通过相同协议读取。

## What Changes

- 在当前分支新增 Rust 工作区、Tauri 2 和 React 界面，分阶段迁移服务。
- 首期交付桌面与无头进程共享的本地 HTTPS 和版本化 Secret 存储。保留现有 .NET 实现、数据库和发布流程。
- 后续按资源能力扩展并执行跨语言兼容测试。

## Capabilities

### New Capabilities
- `local-runtime` 准备独立数据目录、HTTPS 和生命周期控制。
- `desktop-vault` 管理本地 Secret 版本与软删除。
- `azure-parity` 跟踪 Azure 兼容接口与迁移验收。

### Modified Capabilities

无既有 OpenSpec 基线。

## Impact

引入 Rust、Node、桌面运行时及独立 SQLite 文件。默认占用 localhost:4997，同一端口不能与原服务同时运行。
