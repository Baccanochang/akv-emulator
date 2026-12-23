# rust-only-distribution Specification

## Purpose

确保 Rust 版本可独立构建和交付，并保留旧版数据迁移与回退能力。迁移验收覆盖桌面端、独立服务和容器，构建及测试均无需安装 .NET。

## Requirements

### Requirement: 迁移完成后退役旧服务
项目 MUST 在迁移及回归验收完成后清理 .NET 代码与工程，并更新文档和构建入口。

#### Scenario: 从干净工作区交付
- **WHEN** 用户按新版文档构建桌面端、独立服务与容器
- **THEN** 构建与测试不依赖 .NET 工具链，文档包含迁移、限制和回滚说明，旧数据仍可回退
