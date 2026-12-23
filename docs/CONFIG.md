# 运行配置与数据迁移

> 本文档由 AKV Studio 项目基于上游版本重写，适用于 Rust 重构版。

[首页](../README.md) · [安装指南](../rust/README.md) · [API](API.zh-CN.md)

## 选择启动方式

在安装或解压目录下打开 PowerShell。进程启动时读取环境变量，改动后需要重启。默认的桌面端和独立服务访问相同的库和端口。

| 启动命令 | 用途 |
| --- | --- |
| `.\akv-desktop.exe` | 自动启动 HTTPS 服务和 Tauri GUI，支持托盘与 Windows 当前用户证书管理 |
| `.\akv-server.exe --headless` | 仅运行 API，省略参数时行为相同，Ctrl+C 停止 |
| `.\akv-server.exe --web-ui` | API 加浏览器界面，打开 `https://localhost:4997/admin/`，需要编译时启用 `web-ui` |
| `.\akv-server.exe --import-dotnet <文件>` | 离线导入后退出，不启动监听 |

| 环境变量 | 默认值 | 约束 |
| --- | --- | --- |
| `AKV_PORT` | `4997` | 1 至 65535，端口冲突时不会自动切换 |
| `AKV_PUBLIC_ORIGIN` | `https://localhost:{实际端口}` | 对外 HTTPS 地址和证书 SAN。只接受主机与可选端口，可带一个末尾斜线。禁止用户信息、路径、查询及片段。显式 443 会省略。 |
| `AKV_IDENTITY_HEADER` | `local-akv-identity-header` | 仅用于 GET /msi/token 的 X-IDENTITY-HEADER。使用非空可打印 ASCII，首尾不带空格。 |
| `AKV_DATA_DIR` | 系统用户本地数据目录下的 `AKV-Studio` | 使用当前用户可写、其他用户不可读的绝对路径 |

Windows 默认目录为 `%LOCALAPPDATA%\AKV-Studio`。Linux 通常在 `~/.local/share/AKV-Studio`。并行测试应隔离端口和目录。

```powershell
$env:AKV_PORT = '5997'
$env:AKV_DATA_DIR = Join-Path $env:LOCALAPPDATA 'AKV-Studio-demo'
.\akv-desktop.exe
```

## 验证 HTTPS 与模拟身份

第一次监听时在数据目录生成 `localhost.pem` 和 `localhost.key`，覆盖 localhost 和 127.0.0.1。后续启动复用这一对文件。如果只剩一个文件或二者不匹配，先退出程序，从备份恢复完整文件对。需要更换身份时先撤销旧信任，再将两个文件移到安全的备份目录并重启。

在默认实例中创建名为 `demo` 的 Secret 后，从另一个 PowerShell 窗口执行以下命令。自定义实例需相应调整端口和路径。示例只输出版本地址。

```powershell
$base = 'https://localhost:4997'
$cert = Join-Path $env:LOCALAPPDATA 'AKV-Studio\localhost.pem'
$token = curl.exe -fsS --cacert $cert "$base/token"
if ($LASTEXITCODE) { throw 'Cannot obtain local token' }
$result = curl.exe -fsS --cacert $cert -H "Authorization: Bearer $token" "$base/secrets/demo?api-version=7.4"
if ($LASTEXITCODE) { throw 'Cannot read demo' }
($result | ConvertFrom-Json).id
```

优先让测试客户端单独信任该公钥证书。Windows 桌面端也可在核对指纹后将证书加入当前用户的 Root 存储，这会影响该用户的其他程序。结束测试前用同一实例移除信任。不要分发私钥或全局禁用 TLS 校验。

模拟 OAuth 的 `GET /token` 返回固定纯文本令牌。SDK 可参考 [Rust 集成测试](../rust/vault/tests/sdk.rs) 配置测试凭据、证书和本机端点。实例不提供真实 Entra 权限控制。请勿传入生产凭据。

<a id="java-sdk"></a>
## 接入 Azure SDK / Java 客户端

**仅限可信的本机开发环境，禁止生产使用。** 普通模式只监听 127.0.0.1。不要使用 `--container` 或对外转发。身份头仅用于模拟 App Service，公开的 `/token` 仍可直接获取同一个固定令牌。

1. 在客户端的 hosts 文件中添加下列记录（Windows 为 `%SystemRoot%\System32\drivers\etc\hosts`）。仅使用专用测试名，确认解析到回环并排除代理转发。映射会影响本机其他程序。

```text
127.0.0.1 localhost.vault.azure.net
```

2. 在 PowerShell 中启动服务。建议使用单独的数据目录。确认 443 空闲且允许绑定，公布地址不会自动改变监听端口。Web 管理界面仍使用 localhost。

```powershell
$env:AKV_DATA_DIR = Join-Path $env:LOCALAPPDATA 'AKV-Studio-java'
$env:AKV_PORT = '443'
$env:AKV_PUBLIC_ORIGIN = 'https://localhost.vault.azure.net'
$env:AKV_IDENTITY_HEADER = 'local-akv-identity-header'
.\akv-server.exe --headless
```

首次启动生成的证书覆盖 localhost、127.0.0.1 和公布主机。若提示已有证书缺少 SAN，先备份并移走数据目录中的 `localhost.pem` 和 `localhost.key` 后重启，或成对替换为覆盖这些名称的证书和私钥。不要删除数据库。换证后重新核对指纹并更新信任库。

3. 在另一个 PowerShell 窗口中创建客户端专用 PKCS12 信任库。核对公钥证书指纹后确认导入，按提示设置密码。不要导入私钥。若服务还需访问其他 HTTPS 站点，可在含所需根证书的信任库副本中导入。

```powershell
$cert = Join-Path $env:LOCALAPPDATA 'AKV-Studio-java\localhost.pem'
keytool -printcert -file $cert
keytool -importcert -alias akv-local -file $cert -keystore akv-local.p12 -storetype PKCS12
$env:AZURE_KEY_VAULT_URI = 'https://localhost.vault.azure.net'
$env:IDENTITY_ENDPOINT = 'https://localhost.vault.azure.net/msi/token'
$env:IDENTITY_HEADER = 'local-akv-identity-header'
java "-Djavax.net.ssl.trustStore=akv-local.p12" "-Djavax.net.ssl.trustStoreType=PKCS12" "-Djavax.net.ssl.trustStorePassword=$env:LOCAL_STORE_PASSWORD" -jar app.jar
```

请将 `app.jar` 换成应用文件，提前在本地设置 `LOCAL_STORE_PASSWORD`。示例中的 JVM 参数可能被本机进程查看，使用独立的测试密码。`AZURE_KEY_VAULT_URI` 是应用读取的配置名。不要关闭 TLS 或 challenge 校验。

4. 使用已有的 `ManagedIdentityCredential` 和 `SecretClient` 读取预置的测试 Secret。首次请求收到 401 后，SDK 向 `/msi/token?api-version=2019-08-01` 发送身份头，取得令牌后重试。身份头不匹配会返回 401。模拟器接受身份选择参数，但不区分权限，响应的过期时间仅供客户端缓存使用。

结束后先停止客户端与服务，再移除 hosts 记录、测试环境变量和 JVM 参数，恢复原数据目录与证书对。重新启动后默认使用 4997。

## 从原 .NET 版本导入

导入器针对提交 `2fb4918` 的 EF Core SQLite 结构开发。先用副本试迁，保留原应用和原库。旧版服务证书、环境变量和外部集成需分别配置。

1. 停止新旧服务。保留整个旧数据目录的离线备份，确认未遗漏 SQLite 的 WAL 等文件。推荐使用 SQLite 一致性备份生成单文件副本。不要把运行中的主文件单独复制过来。
2. 在发行包目录执行以下示例，将路径换成实际副本。选择新的目标目录，以免与已有数据混用。

```powershell
$source = 'D:\backups\vault-copy.db'
$env:AKV_DATA_DIR = Join-Path $env:LOCALAPPDATA 'AKV-Studio-import'
.\akv-server.exe --import-dotnet $source
if ($LASTEXITCODE) { throw 'Import failed' }
.\akv-desktop.exe
```

3. 导入器只读打开源文件，在目标事务内写入。目标已有资源或配置时拒绝导入。证书引用缺失时导入失败，请检查源库结构和备份一致性。不要通过修改原库强行重试。
4. 核对打印的各类**版本数**、历史 Secret、密钥公钥、证书与关联资源，确认客户端可以读取。验证完成后继续使用同一环境变量启动，快捷方式不会继承另一个 PowerShell 会话的设置。
5. 如需回退，先停止新版并备份新目录，再用保留的旧程序和旧库恢复。可在仓库根目录运行 `git worktree add --detach ../akv-legacy 2fb4918` 取回旧源码。新版新增写入不会自动同步回旧库。详见 [迁移演练](../rust/VALIDATION.md)。

日常备份请在停服后保护整个数据目录。API 的单项备份绑定当前库，不能用于跨库搬迁。回收区不会自动清除，永久清除后需依靠备份恢复。

## 可选容器

本轮未运行 Docker 验收。仓库根目录提供以下构建入口。

```powershell
docker build -t akv-studio .
docker run --rm -p 127.0.0.1:4997:4997 -v akv-data:/data akv-studio
```

容器内通过 `--container` 监听所有 IPv4 接口，默认启用浏览器管理页。宿主机只映射回环地址，避免接入不可信网络。挂载目录需允许 UID 10001 写入。将 `--headless` 追加在镜像名后可仅启用 API。
