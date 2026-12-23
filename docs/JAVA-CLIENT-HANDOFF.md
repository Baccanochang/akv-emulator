# AKV Studio Windows x64 Release · Java 客户端交接

服务端提交 `93459b1`，2026-12-23。请在本地开发环境使用这个版本的 `akv-server.exe`。建议直接解压 `AKV-Studio-Windows-x64.zip`，不要与桌面端同时启动。安装版和便携版均提供相同的服务端。

## 给 Java 客户端 agent 的任务

保留业务代码中的 `ManagedIdentityCredential` 和 `SecretClient`。用应用当前锁定的依赖做一次本机联调，只调整本地启动配置、域名解析和 JVM 信任库。保留生产用的 HTTPS、默认 443、Vault 域名后缀、challenge resource 和 TLS 主机名校验。不要引入固定 TokenCredential、关闭校验、改写生产配置或使用真实凭据。

## 服务端已提供的能力

- `AKV_PUBLIC_ORIGIN` 统一 Secret ID、分页 nextLink、关联 Key/Certificate 链接、OAuth 发现地址与 401 challenge 的 authorization。未设置时仍为 `https://localhost:{port}`，默认 4997。监听端口由 `AKV_PORT` 单独指定。
- 证书 SAN 包含 localhost、127.0.0.1 和公布主机。缺少必需 SAN 会阻止启动，原证书和私钥保留。
- 401 的 authorization 指向 `https://localhost.vault.azure.net/{tenant}`，resource 保持 `https://vault.azure.net`，scope 保持 `https://vault.azure.net/.default`。
- 新增 `GET /msi/token?api-version=2019-08-01`。由 SDK 自动发送 `X-IDENTITY-HEADER`，无需 Bearer。缺失或错误头返回 401，缺失或错误版本返回 400。支持 resource、client_id、mi_res_id 和 object_id。响应含 Bearer 类型、固定本地令牌 akv-local、Unix 秒字符串 expires_on（当前时间加 3600 秒）、resource 和 client_id。SDK 应自行获取并使用令牌。此接口不模拟真实身份授权。
- Secret 名称继续限制为 1–127 个 ASCII 字母、数字或连字符。检查配置映射中是否有下划线。

## 同机启动

在 hosts 中添加 `127.0.0.1 localhost.vault.azure.net`，确认该域名绕过代理且只解析到回环地址。也可用 JDK 17 的 `-Djdk.net.hosts.file=<临时 hosts 文件绝对路径>` 隔离测试进程，该文件需包含测试所需的其他主机记录。确认 443 空闲。

在解压目录的 PowerShell 启动服务端。仅限可信本机、虚构数据，禁止使用 `--container` 或对外转发。旧的公开 `/token` 仍保留。

```powershell
$env:AKV_DATA_DIR = Join-Path $env:LOCALAPPDATA 'AKV-Studio-java'
$env:AKV_PORT = '443'
$env:AKV_PUBLIC_ORIGIN = 'https://localhost.vault.azure.net'
$env:AKV_IDENTITY_HEADER = 'local-akv-identity-header'
.\akv-server.exe --headless
```

若已有证书缺少 SAN，优先使用新数据目录。需要保留原数据时，先备份并成对移走 localhost.pem 和 localhost.key，再启动并更新客户端信任。无需删除数据库。

在 Java 应用的 PowerShell 窗口核对公钥证书指纹，交互式导入独立的测试信任库。不要导入私钥。若应用还访问其他 HTTPS 服务，请在已有信任库的副本上导入，避免丢失其他受信任根证书。

```powershell
$cert = Join-Path $env:LOCALAPPDATA 'AKV-Studio-java\localhost.pem'
$store = Join-Path $env:LOCALAPPDATA 'AKV-Studio-java\java-trust.p12'
keytool -printcert -file $cert
keytool -importcert -alias akv-local -file $cert -keystore $store -storetype PKCS12
$env:AZURE_KEY_VAULT_URI = 'https://localhost.vault.azure.net'
$env:IDENTITY_ENDPOINT = 'https://localhost.vault.azure.net/msi/token'
$env:IDENTITY_HEADER = 'local-akv-identity-header'
java "-Djavax.net.ssl.trustStore=$store" "-Djavax.net.ssl.trustStoreType=PKCS12" "-Djavax.net.ssl.trustStorePassword=$env:LOCAL_STORE_PASSWORD" -jar app.jar
```

将 app.jar 替换为实际启动入口，提前为 LOCAL_STORE_PASSWORD 设置导入时使用的独立测试密码。JVM 启动参数可能对本机进程可见。IDE 或其他启动器需将这三个客户端变量和 JVM 参数传给实际 Java 进程。AZURE_KEY_VAULT_URI 是应用配置，另外两个变量由 Azure Identity 使用。

## 服务端已验证的范围

从本次 ZIP 解压出的 Release 服务端通过 81 条 HTTP 路由回归。使用 JDK 17.0.17、azure-identity 1.17.0、MSAL4J 1.22.0 和 azure-security-keyvault-secrets 4.10.0，在 443 上保留 TLS 和 challenge 校验，实测成功写入 26 条测试 Secret、读值和跨页列出 26 条。错误头返回 401 且 ManagedIdentityCredential 取令牌失败。清除配置后使用同一数据目录成功回退到 4997。请用业务项目的实际依赖复测，无需先升级 SDK。

## 验收与反馈

1. 在独立测试库预置合法名称的虚构 Secret，使用原应用读取。首次无令牌请求出现 401 属于正常 challenge，预期随后 MSI 取令牌 200，Bearer 重试 200。
2. 验证返回 ID、翻页请求始终使用上述 Vault 域名。可使用 26 个测试项触发默认分页。不要在报告中输出 Secret、令牌或身份头。
3. 另启 JVM，故意改错 IDENTITY_HEADER，应取令牌失败。恢复正确值后重启，避免缓存影响结果。
4. 反馈实际 JDK、azure-identity、MSAL4J、azure-security-keyvault-secrets 版本、各阶段脱敏状态码和结果。若出现 PKIX 错误，检查实际 JVM 读取的信任库及证书指纹。若出现 challenge 校验错误，检查请求域名和 resource。若 getSecret 报 mapGetSecretException 空指针，先单独检查 MSI 身份头和凭据获取。
5. 结束后先停止应用和服务，再清除本地环境变量、JVM 测试参数及 hosts 记录。服务端不设置新变量和端口时恢复 localhost:4997。
