# AKV Studio · Windows x64 使用指南

AKV Studio 是 [James Gould 的 azure-keyvault-emulator](https://github.com/james-gould/azure-keyvault-emulator) 的独立 Rust 重构版。感谢 James Gould、Basis Theory 和所有上游贡献者。发行包附有 Apache 2.0 许可证（LICENSE）和上游署名声明（NOTICE.md）。

这是用于本机开发的 Azure Key Vault 模拟器。只使用虚构数据，任何能访问服务的程序都可以取得模拟令牌。数据库会保存明文 Secret 和私钥。

## 安装与启动

- 安装版默认写入 `%LOCALAPPDATA%\Programs\AKV Studio`，从开始菜单打开 AKV Studio。
- 便携版请解压到独立目录，再双击 `akv-desktop.exe`。需要 Microsoft Edge WebView2 Runtime。便携版默认也会把数据保存在用户目录。
- 两种方式都自动启动 `https://localhost:4997`。不要同时运行独立的 `akv-server.exe`。桌面管理操作不需要先安装证书。
- 窗口内的托盘按钮可隐藏窗口，从托盘菜单重新打开或启停服务。退出应用会停止服务。

## 试用流程

1. 在 Secrets 中新建 `demo`，值为 `one`。再次保存同名条目，值为 `two`。切换版本后点击显示，明文约 30 秒后隐藏。复制到剪贴板的内容需自行清理。
2. 在 Keys 中创建 RSA 2048 测试密钥，输入消息，签名后验签。导入时使用测试 JWK。
3. 在 Certificates 中创建自签证书，查看关联的 Key 与 Secret。选择导出公钥证书即可供其他应用检查。导出含私钥的 PEM 或 PFX 前请确认文件保存位置安全。
4. 删除后可在回收区恢复，永久清除会影响全部版本。证书关联数据随证书一起处理。

## 独立服务

先退出桌面程序，在程序目录打开 PowerShell。以下命令任选其一，按 Ctrl+C 停止。

```powershell
.\akv-server.exe --headless
.\akv-server.exe --web-ui
```

第二种模式在 `https://localhost:4997/admin/` 提供浏览器界面。默认数据目录是 `%LOCALAPPDATA%\AKV-Studio`。需要隔离测试时可在同一个 PowerShell 窗口中设置参数后启动。

```powershell
$env:AKV_PORT = '5997'
$env:AKV_DATA_DIR = Join-Path $env:LOCALAPPDATA 'AKV-Studio-demo'
.\akv-desktop.exe
```

## 故障排查与卸载

- 启动失败时检查是否有另一个实例占用端口。客户端证书报错时检查所用目录的 `localhost.pem` 和桌面显示的指纹，避免全局关闭 TLS 校验。
- 退出后备份整个数据目录，包含 `studio.sqlite3` 和 TLS 文件。不要共享 `localhost.key`。换目录会同时切换数据与服务器身份。
- 如曾添加证书信任，请先在桌面端移除，再退出并卸载或删除便携程序。卸载不会删除用户数据，确认无需保留后再自行清理。
