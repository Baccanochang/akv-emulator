# 迁移验收记录

原始基线为 Git 提交 `2fb4918`，路由以 [原始索引](../docs/API.zh-CN.md) 为准。以下记录来自 Windows x64 本地实际进程，未调用云服务。

## Secrets

- Rust 官方 azure_security_keyvault_secrets 1.0.1 通过 [SDK 测试](vault/tests/sdk.rs)。使用自定义本地 TokenCredential，验证 challenge scope、两次写入、最新值、指定版本和列表。
- .NET 10.0.405 临时外部测试项目引用 Azure.Security.KeyVault.Secrets 4.11.0、Azure.Identity 1.21.0。使用本地 AuthorityHost、ClientSecretCredential、DisableInstanceDiscovery、DisableChallengeResourceVerification 和绑定测试证书指纹的 HttpClientTransport。验证两版写入、属性和标签更新、按版本读取、备份、删除、恢复、再次删除、清除、还原、读取还原值和两条历史记录。测试输出为 PASS。
- [进程测试](smoke.py) 验证临时目录、独立证书、端口冲突、分页链、篡改备份被拒绝、恢复后属性保持不变、同目录重启。
- 模拟 OAuth 返回本地固定 opaque token，JWKS 为空。备份使用本库密钥，只能在同一库中还原。回收期字段为模拟值，不自动定期清除。

## Keys 与 Certificates

- Rust azure_security_keyvault_keys 1.0.1 创建 RSA，使用 OAEP-256 加密，按指定和空版本解密。azure_security_keyvault_certificates 1.0.1 完成创建与轮询。对应代码在 [sdk.rs](vault/tests/sdk.rs)。
- 外部 .NET 测试沿用 Secrets 的传输配置，引用 Azure.Security.KeyVault.Keys 4.10.0 和 Azure.Security.KeyVault.Certificates 4.9.0。KeyClient 创建 2048 位 RSA。CertificateClient 使用默认自签策略等待签发，通过 SecretClient 下载 PKCS#12 并由 X509CertificateLoader 验证私钥存在且叶证书一致，Key 与 Secret 的 Managed 属性均为 true。
- [HTTP 回归](smoke.py) 从原路由索引读取 80 个方法和路径模板，根据收到的成功响应逐项匹配。另检查 RSA 加解密、包装、六种签名验签、无效签名、禁用状态、公开字段、密钥轮换策略、证书合并、联系人、颁发者、跨资源删除与还原。覆盖入口并不保证所有输入和云端语义相同。
- [桌面回归](web/smoke.mjs) 在 WebView2 中验证 TLS 指纹显示、Secret 版本与回收区、启停服务、密钥创建与验签、证书关联恢复和 PEM 再导入。未写入系统信任库。
- [浏览器回归](web/browser-smoke.mjs) 使用仅绑定本次证书公钥的无头 Edge 实例验证 HTTP/2、读写、缺少管理请求头时拒绝访问，以及密钥和证书导航。

## 迁移与回退

使用提交 `2fb4918` 的原服务和新建临时库，通过 HTTPS 写入一个两版本 Secret、一个 RSA 密钥和一张带关联资源的自签证书。关闭服务后，运行 [迁移演练](migration_smoke.py)。导入结果共 3 条 Secret、2 条 Key、1 条 Certificate 版本记录。比对原始值、公钥模数、证书字节、三种独立版本号与引用，重复导入被拒绝，原数据库哈希未变，SQLite 完整性检查通过。随后用原 EF Core VaultContext 以只读方式打开原库，验证三个集合的计数和最新 Secret 值。

以上演练针对该版本的示例库。真实迁移前请保留离线副本。此过程不包含真实云端测试和 Docker 运行测试。

## 清理后的 Windows 发行版

在新的临时源码目录中仅复制 Rust 工作区、前端、文档与许可证，确认 PATH 中没有 dotnet。复用 Cargo 依赖缓存，重新运行 npm ci、TypeScript 与 Vite 构建、rustfmt 检查、带 web-ui 的工作区 release 构建和服务测试。两项单元测试与官方 Rust SDK 集成测试通过。随后对 release 程序重新执行 WebView2、Edge、80 条 HTTP 路由与旧库导入测试，均通过。

按 [打包流程](../docs/WORKFLOWS.md) 生成 Windows x64 安装版、便携 ZIP 和 SHA-256 清单。检查 NSIS 包结构和两个发行文件的校验值，解压 ZIP 后比对两个程序的 SHA-256，使用解压出的桌面程序重新跑通 GUI 回归，并使用独立服务验证 [HTTPS 示例](../docs/CONFIG.md)。未执行安装、卸载或当前用户根证书库写入。未验证其他平台的桌面发行版。
