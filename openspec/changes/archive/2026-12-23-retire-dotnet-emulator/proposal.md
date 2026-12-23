## Why

迁移完成后需要唯一的构建、运行和维护入口，消除过时的 .NET 依赖和错误指引。

## What Changes

- 在 rust-desktop-emulator 全部验收后清理 .NET 源码、工程、调试样例及发布配置。
- 迁移构建与发布工作流，更新开发、使用、升级和 API 文档。保留许可证、用户数据库与历史版本回退说明。

## Capabilities

### New Capabilities
- `rust-only-distribution` 纯 Rust 服务与桌面应用的交付及文档。

### Modified Capabilities

无。

## Impact

旧 NuGet、Aspire 与 .NET 测试项目将退出当前代码树。保留历史提交供回退，记录原 SDK 黑盒验证结果。
