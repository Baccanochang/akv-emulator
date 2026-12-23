# azure-parity Specification

## Purpose

明确本地模拟器支持的 Azure Key Vault 接口，以及迁移和 SDK 兼容性验收范围。验收时核对原服务路由、证书关联资源及迁移副本。

## Requirements

### Requirement: 首期 HTTP
服务 SHALL 提供根路径、模拟令牌和 Secret 写入、读取、版本列表与软删除恢复接口。

#### Scenario: 客户端使用令牌读取指定版本
- **WHEN** 客户端使用令牌读取指定版本
- **THEN** 返回对应值与版本 URI

### Requirement: 兼容性验收
完整迁移 SHALL 覆盖 OAuth、Secrets、RSA Keys 和 Certificates，记录所有原路由差异。

#### Scenario: 发布替代版本前
- **WHEN** 发布替代版本前
- **THEN** 通过 Rust 与 .NET SDK 回归并验证证书关联资源及迁移副本
