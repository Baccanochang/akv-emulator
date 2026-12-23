## Why

Java 服务保留 HTTPS、域名、challenge 与 JVM 信任校验时，现有 localhost 证书和固定地址无法满足接入条件。ManagedIdentityCredential 还需要 App Service 风格的取令牌入口。

## What Changes

- 用 AKV_PUBLIC_ORIGIN 统一响应地址和 TLS SAN，默认保持原端口行为。**BREAKING** 缺少必需 SAN 的自备证书将阻止启动，文件原样保留。
- 增加由 AKV_IDENTITY_HEADER 控制的 GET /msi/token，复用本地 Bearer 令牌。
- 补齐名称边界、TLS、协议与 Java 联调验收，记录本机配置和回退步骤。

## Capabilities

### New Capabilities
- `vault-public-origin` 提供可验证的外部地址、证书与响应链接一致性。
- `app-service-identity` 提供本地托管身份令牌协议和 Java 客户端接入约定。

### Modified Capabilities

无已归档规格需要修改。

## Impact

涉及 rust/vault 服务启动、HTTP/OAuth、资源链接生成、测试、docs/CONFIG.md 和 README。复用现有依赖，不改变数据库、IPC、导入格式、默认监听或客户端业务代码。
