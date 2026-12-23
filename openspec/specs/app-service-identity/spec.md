# app-service-identity Specification

## Purpose

模拟 App Service 托管身份令牌端点，让 Java SDK 在保留 TLS 和域名校验的情况下访问本机服务。

## Requirements

### Requirement: App Service 身份头
GET /msi/token MUST 仅以 X-IDENTITY-HEADER 校验调用方，AKV_IDENTITY_HEADER 缺省为 local-akv-identity-header。

#### Scenario: 身份头无效
- **WHEN** 头缺失、重复或不匹配，即使携带正确 Bearer
- **THEN** 返回 401，无令牌且不附 Vault challenge

#### Scenario: 自定义头
- **WHEN** 服务配置自定义值，调用方提供该值及支持的 API 版本且没有 Authorization
- **THEN** 返回 200，旧默认头值不能再使用

### Requirement: 令牌响应
接口 SHALL 支持 api-version=2019-08-01 并复用既有固定令牌。

#### Scenario: 缺省参数
- **WHEN** 身份头及版本正确且无额外参数
- **THEN** 返回 200 JSON，token_type 为 Bearer，access_token 为 akv-local，expires_on 为当前 Unix 秒加 3600 的十进制字符串，resource 为 https://vault.azure.net，client_id 为空字符串

#### Scenario: 指定身份参数
- **WHEN** 请求提供 URL 编码的 resource、client_id 及可选 mi_res_id 或 object_id
- **THEN** 回显解码后的 resource 和 client_id，令牌不变

#### Scenario: 不支持的查询
- **WHEN** 头正确但版本缺失、版本不支持或已知字段重复
- **THEN** 返回 400，且不返回令牌

### Requirement: 客户端接入与兼容
服务 MUST 保持原 Bearer 路由、公开 OAuth 路由和管理入口的访问规则，并提供本机 Java 接入文档。

#### Scenario: 使用 MSI 令牌重试
- **WHEN** 客户端收到 /secrets 的 401，取得 MSI 令牌并以 Bearer 重试
- **THEN** 列表返回 200，仅提供身份头访问 /secrets 仍为 401，/token 与两个 OAuth token 路由保留原响应格式

#### Scenario: Java 严格校验
- **WHEN** 按文档配置 hosts、443、两端环境变量与 JVM 信任库后运行 ManagedIdentityCredential 和 SecretClient
- **THEN** 无需修改业务代码或关闭 TLS 与 challenge 验证即可读取测试 Secret，文档列明仅限本机开发及清理步骤
