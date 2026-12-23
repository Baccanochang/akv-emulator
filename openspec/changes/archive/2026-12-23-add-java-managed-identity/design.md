## Context

可行。Server::listen 已按实际绑定端口创建 HTTPS 服务，rcgen、pem、x509-parser 均已存在。http::router 先保护数据路由，再合并公开 OAuth 路由。缺口在于服务仅持有端口、响应多处拼接 localhost、旧证书直接加载，以及缺少 App Service 取令牌入口。Vault::set 已执行 1–127 个 ASCII 字母、数字、连字符校验。

[Java SecretClientBuilder](https://learn.microsoft.com/en-us/java/api/com.azure.security.keyvault.secrets.secretclientbuilder?view=azure-java-stable) 默认校验 challenge 资源与域名。按 [App Service 托管身份协议](https://learn.microsoft.com/en-us/azure/app-service/overview-managed-identity) 模拟取令牌。目标应用依赖版本尚未提供，协议测试不能单独证明该版本端到端可用。

## Goals / Non-Goals

- 保留客户端生产校验，支持在同一台开发机完成真实 TLS、challenge、取令牌、授权重试与翻页。
- 保留 4997、CLI、桌面、Web、旧库与 OAuth 行为。无需数据库迁移、自动修改 hosts、自动安装证书或新增 Java 运行时依赖。
- 不模拟 Entra 签名、权限、身份选择或令牌撤销。固定令牌没有服务端过期校验。

## Decisions

### 1. 将监听地址与公布地址分开

在 lib.rs 保留 Server::start/listen 签名。环境读取一次，委托给可注入配置的内部启动函数。未设置与空值分开处理，非 Unicode 配置报错。绑定后用 local_addr().port() 解决测试端口 0。默认生成 https://localhost:{实际端口}，包括显式 443。仅显式 origin 省略默认 443，不为其补监听端口。配置不修改绑定策略，普通模式绑定 127.0.0.1，既有 --container 分支独立保留。

PublicOrigin 保存规范化 base、authority 和无端口 host。要求字面 https:// 前缀，最多去掉一个末尾 /。先拒绝空值、空白、控制字符、非 ASCII、反斜线、引号、@、%、剩余斜线、?、#，再用 axum::http::uri::Authority 解析。端口存在时必须为纯数字且在 1–65535。接受合法 ASCII DNS 标签（含 localhost，标签 1–63 字节，首尾不能为连字符，总长不超过 253）、标准 IPv4 和方括号 IPv6。拒绝无效纯数字点分地址、空标签和通配符。DNS 小写，IP 用 IpAddr 规范化，IPv6 仅在 authority 中保留括号。启动时验证可构造 HeaderValue。避免 URL 解析器先折叠路径，也不信任 Host、Forwarded 或 discovery 输入中的主机。

AKV_IDENTITY_HEADER 缺省 local-akv-identity-header，显式空值、首尾空白或非法 HTTP 文本值启动失败。错误只给变量名和原因，禁止输出值。配置按实例共享，测试不并发修改全局环境。

### 2. TLS 文件生命周期

| 数据目录状态 | 启动行为 |
|---|---|
| 两文件均不存在 | rcgen 生成去重的 localhost DNS、127.0.0.1 IP 和配置 host 的 DNS 或 IP SAN。沿用 create_new 和私钥权限。 |
| 两者均存在 | pem 取首张叶证书，x509-parser 读取 SAN，DNS 忽略大小写精确匹配，IP 比较地址字节。检查全部必需项，CN 和通配符不替代显式 SAN。再由 RustlsConfig 加载证书链与密钥。 |
| 仅存在一个、无法读取、无效、缺 SAN 或不配对 | 返回错误，释放 listener，不启动服务、不修补或覆盖。提示文件路径、缺失项及恢复方式。 |

示例错误为“localhost.pem 缺少 DNS SAN localhost.vault.azure.net。请备份 localhost.pem 和 localhost.key 后成对移走并重启，或替换为匹配的证书和私钥。重新生成后请更新 JVM 信任库。”续用已有证书时不改变文件字节。无需连接时动态签发。

### 3. HTTP 数据流与模块边界

API 的 App 使用 `(Vault, Arc<str>)` 保存已验证的 base，auth 的 from_fn_with_state 共享同一 origin。仅 MSI 路由通过 Extension 注入预期头值。Web 管理使用独立的 `(Vault, u16)` 状态，web::routes 仍独立合并，保持管理 Host 和 Origin 检查。避免全局变量和对整个 JSON 做字符串替换，后者可能篡改用户 Secret 内容。

| 位置 | 输出规则 |
|---|---|
| http.rs | document 和 Page::render 接收 base，覆盖版本、删除、恢复、还原、recoveryId 和所有 nextLink，保留查询参数和分页顺序。 |
| oauth.rs | authorization 为 base/{tenant}，原 scope 和 resource 不变。instance discovery 仅从输入提取已验证 tenant，两个 OpenID 路由的 issuer、authorize、token、JWKS 和 tenant_discovery_endpoint 均用 base。preferred_network、preferred_cache、aliases、cloud_instance_name 只用 authority。 |
| assets.rs、keys.rs、certificates.rs | 对共享分页和资源渲染传入 base，覆盖 id、kid、sid、删除、pending 与轮换策略引用。需要端口的公开 Vault 方法保留签名，委托内部接收 base 的函数，IPC 继续传本地端口。仅改变服务生成的 URL。 |

### 4. 请求时序与错误语义

1. JVM 解析 localhost.vault.azure.net 到 127.0.0.1，以原域名完成 TLS。首次无令牌访问 /secrets/{name} 得到 401。resource 保留 https://vault.azure.net，scope 保留 https://vault.azure.net/.default。
2. ManagedIdentityCredential 使用 IDENTITY_ENDPOINT 请求 GET /msi/token。在 oauth::routes 中注册静态路径，处于 Bearer 层之外，与 /{tenant}/oauth2/token 段数不同。
3. 先检查唯一 X-IDENTITY-HEADER，按字节匹配，缺失、重复或错误均返回 401，不发送 Vault challenge。用 RawQuery 延后解析，避免查询错误抢先返回 400。Authorization 不参与判断。
4. 用 Query::try_from_uri 或等价方式解码参数。要求 api-version=2019-08-01，缺失、其他版本或重复已知字段返回 400。resource、client_id 缺省分别为 https://vault.azure.net 和空串，传入时回显解码值。接受 mi_res_id、object_id 和未知扩展，不据此更改令牌。
5. 返回 200 JSON，token_type 为 Bearer，access_token 复用 TOKEN，expires_on 使用 SystemTime 相对 UNIX_EPOCH 的秒数加 3600 转字符串，时钟异常返回 500。附 resource、client_id 和 Cache-Control: no-store。原 OAuth 仍返回 expires_in。
6. SecretClient 携带 Bearer akv-local 重试，沿用原 auth。客户端可能缓存 challenge 或令牌，联调使用新进程观察首轮交互。

## Risks / Trade-offs

- hosts 映射会影响同机所有进程。仅映射专用测试名，启动前确认解析和代理绕行，禁止使用生产库名、生产数据和生产凭据。/token 仍公开，头值不提供数据隔离。禁止将该方案用于生产或暴露到外网。
- 443 可能被占用或需要绑定权限。报错后排查占用或授权，不自动切换端口。公布地址与实际端口允许不同，由部署方负责可达性。
- 专用 truststore 会替换 JVM 默认信任来源。若服务还需访问其他 HTTPS 服务，在默认库副本上导入。证书更换后重新核对指纹。保留旧证书可回退。
- SDK 版本可能影响身份来源选择、请求参数或令牌解析。记录 JDK、azure-identity、MSAL4J、azure-security-keyvault-secrets 版本和脱敏状态码，按下述真实客户端测试确认兼容性。

## Migration Plan

1. 使用独立 AKV_DATA_DIR 或先备份证书对。hosts 添加 `127.0.0.1 localhost.vault.azure.net`。在仓库根目录 PowerShell 启动普通模式。

~~~powershell
$env:AKV_PORT='443'
$env:AKV_PUBLIC_ORIGIN='https://localhost.vault.azure.net'
$env:AKV_IDENTITY_HEADER='local-akv-identity-header'
cargo run --locked -p akv-server -- --headless
~~~

2. 在客户端终端用实际数据目录替换示例路径，核对证书后交互设置本地库密码。不要导入私钥。

~~~powershell
keytool -importcert -alias akv-local -file "<数据目录>/localhost.pem" -keystore akv-local.p12 -storetype PKCS12
$env:AZURE_KEY_VAULT_URI='https://localhost.vault.azure.net'
$env:IDENTITY_ENDPOINT='https://localhost.vault.azure.net/msi/token'
$env:IDENTITY_HEADER='local-akv-identity-header'
java "-Djavax.net.ssl.trustStore=akv-local.p12" "-Djavax.net.ssl.trustStoreType=PKCS12" "-Djavax.net.ssl.trustStorePassword=$env:LOCAL_STORE_PASSWORD" -jar app.jar
~~~

3. LOCAL_STORE_PASSWORD 由本机安全注入。用测试数据验证读值和跨页枚举。清空客户端令牌缓存或重启后故意改错头值，确认取令牌失败。不得禁用域名、challenge 或 TLS 校验。
4. 回退时先停客户端与服务，清除相关环境变量和 JVM 参数，移除 hosts 条目，按需恢复原证书对及数据目录，再以默认 4997 启动。

## Open Questions

目标应用实际锁定的 SDK 和 JDK 版本未提供。已在隔离的 Maven 项目中使用 JDK 17.0.17、azure-identity 1.17.0、MSAL4J 1.22.0 和 azure-security-keyvault-secrets 4.10.0 验证，结果仅覆盖该组合。

## Verification

按迁移步骤以 443 启动，使用临时数据目录、进程级 `jdk.net.hosts.file` 与独立 PKCS12 信任库。默认 ManagedIdentityCredential 和 SecretClient 在保留校验的情况下成功写入 26 个 Secret、读取值和跨页枚举全部 26 条。停止后使用同一数据目录成功回退至 4997。

新进程使用错误的 IDENTITY_HEADER 时，直接 HTTP 请求得到 401，ManagedIdentityCredential 取令牌抛出 ClientAuthenticationException。SecretClient 4.10.0 的 getSecret 在 mapGetSecretException 处理该失败时另抛 NullPointerException。遇到此症状先核对两端身份头。未修改系统 hosts 和系统信任库。
