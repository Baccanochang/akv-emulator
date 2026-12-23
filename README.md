# AKV Studio

在 Windows 上运行 Azure Key Vault 本地模拟器。打开 Tauri 桌面应用即可管理测试数据，并让开发中的程序通过 `https://localhost:4997` 访问同一份数据。服务和桌面端均使用 Rust，无需安装 .NET、Node.js 或 Docker 即可运行发行版。

**只放测试数据。** 本地令牌可以直接取得，SQLite 中的值和私钥没有静态加密。请在可信的单用户环境中运行，保持回环监听。

## 接入 Azure SDK / Java 客户端

使用 `ManagedIdentityCredential` 和 `SecretClient` 的服务可在本机通过 `https://localhost.vault.azure.net` 接入，保留 TLS 和 challenge 域名校验。请按[本机配置指南](docs/CONFIG.md#java-sdk)设置 hosts、443、托管身份环境变量和 JVM 信任库。普通用法仍为 `https://localhost:4997`。

## 项目来源与致谢

AKV Studio 从 [James Gould 的 azure-keyvault-emulator](https://github.com/james-gould/azure-keyvault-emulator) fork 而来，基于 [上游提交 2fb4918](https://github.com/james-gould/azure-keyvault-emulator/commit/2fb49188adaafe75149acfc8425fd54054318e8a) 独立维护。我们用 Rust 重写了原有的 .NET 服务，新增 Tauri 桌面应用和浏览器管理界面，并为此重写了本 README。

感谢 [James Gould](https://github.com/james-gould) 对模拟器的持续改进，感谢 [Basis Theory](https://github.com/Basis-Theory/azure-keyvault-emulator) 开源最初的实现，也感谢所有上游贡献者。原项目的 API 设计与 SDK 兼容性测试为这次重构提供了重要参考。

本项目沿用 [Apache License 2.0](LICENSE)，保留上游版权和[原始署名声明](NOTICE.md)。

## 第一次使用

1. Windows x64 需要 WebView2 Runtime。运行 `AKV-Studio-Setup.exe`，或解压 `AKV-Studio-Windows-x64.zip` 后打开 `akv-desktop.exe`。当前构建未签名，使用前核对发行来源和 `SHA256SUMS`。
2. 等待窗口显示服务运行中。在 Secrets 创建 `demo`，再用同名保存一次，在版本列表中切换查看两次写入的值。
3. 从 [配置与接入](docs/CONFIG.md) 复制 HTTPS 示例，验证客户端读到最新版本。桌面端通过 IPC 管理数据，本机 HTTPS 客户端需单独信任实例证书。
4. 需要后台运行时使用窗口内的托盘操作。退出桌面程序会停止内置服务，数据保留到下次启动。

| 功能 | 可执行的操作 |
| --- | --- |
| Secrets | 搜索、新建版本、限时显示、复制、软删除、恢复与清除 |
| Keys | 生成 RSA、导入 JWK、签名与验签，通过 API 加解密、包装和轮换 |
| Certificates | 自签、导入 PEM 或 PFX、导出、查看关联的 Key 和 Secret |
| 服务 | 桌面启停、证书指纹与 Windows 用户信任管理，也可单独运行命令行服务或浏览器管理页 |

## 从源码启动

准备 Rust stable MSVC、Visual Studio C++ 构建工具、Windows SDK、Node.js 24 和 WebView2。在仓库根目录运行以下 PowerShell 命令。

```powershell
npm.cmd ci --prefix rust/web
npm.cmd run build --prefix rust/web
cargo run --locked -p akv-desktop
```

只开发 API 时运行 `cargo run --locked -p akv-server -- --headless` 即可。两个进程默认使用同一端口，请一次启动一个。

## 文档

- [安装与桌面操作](rust/README.md) · [配置、HTTPS、旧库导入与回退](docs/CONFIG.md)
- [架构与代码导读](docs/PROJECT.zh-CN.md) · [81 条 API 路由与兼容边界](docs/API.zh-CN.md)
- [开发、打包和 CI](docs/WORKFLOWS.md) · [迁移验收记录](rust/VALIDATION.md) · [文档索引](docs/README.md)

当前版本不再发布原 NuGet 和 Aspire 集成。
