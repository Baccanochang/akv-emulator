# AKV Studio 项目设计与代码导读

## 项目定位

AKV Studio 为本机开发、SDK 集成测试和离线演示提供 Azure Key Vault 风格的 HTTPS 接口。Windows 桌面应用负责管理数据、服务和本地证书。独立进程支持无界面测试，也能选择加载浏览器管理页。每个数据目录对应一个独立实例。

旧版兼容目标来自提交 `2fb4918`。迁移保留了资源版本、回收区、证书关联和常见 SDK 操作，原来的 .NET 托管、NuGet 和 Aspire 分发入口已退役。[兼容矩阵](API.zh-CN.md) 区分路由覆盖与云服务行为。

## 进程与调用关系

```mermaid
flowchart TD
    UI[React 管理界面] --> Bridge[bridge.ts]
    Bridge -->|桌面 IPC| T[Tauri 主进程]
    Bridge -->|浏览器同源 POST| W[可选 web.rs]
    T -->|启动和停止| S[Server]
    CLI[akv-server 命令行] --> S
    SDK[本地 SDK 或 HTTP 客户端] -->|HTTPS| S
    S --> H[Axum 路由与 OAuth 模拟]
    S -. Web 模式 .-> W
    H --> V[Vault 和资源操作]
    W --> V
    T --> V
    V --> DB[(studio.sqlite3)]
```

桌面端在进程内持有 `Vault` 和可停止的 `Server`，无需另起服务进程。启动时 React 请求启动服务，托盘与窗口共用同一状态。停止 HTTPS 后，桌面命令仍可访问已打开的库。浏览器界面依赖服务存活，只在独立服务显式启用后提供。

### 模块索引

| 代码入口 | 责任 |
| --- | --- |
| [Cargo.toml](../Cargo.toml) | Rust 工作区，统一锁定服务和桌面依赖 |
| [lib.rs](../rust/vault/src/lib.rs) · [main.rs](../rust/vault/src/main.rs) | 解析目录和端口、绑定 TCP、生成或加载 TLS 身份、启动和关闭服务、选择导入模式 |
| [http.rs](../rust/vault/src/http.rs) · [oauth.rs](../rust/vault/src/oauth.rs) | Axum 路由、错误映射、分页、Secret 响应、Bearer challenge 与发现端点 |
| [store.rs](../rust/vault/src/store.rs) · [assets.rs](../rust/vault/src/assets.rs) | SQLite 初始化、版本查询、属性、资源状态和生命周期操作 |
| [keys.rs](../rust/vault/src/keys.rs) | RSA 创建、导入、公开 JWK、签名、验签、加解密、包装与轮换 |
| [certificates.rs](../rust/vault/src/certificates.rs) · [cert_format.rs](../rust/vault/src/cert_format.rs) | 策略、自签与合并、关联资源、PEM 和 PKCS#12 转换 |
| [backup.rs](../rust/vault/src/backup.rs) · [migrate.rs](../rust/vault/src/migrate.rs) | 单项备份封装与还原、原 EF SQLite 只读迁移 |
| [桌面入口](../rust/desktop/src/main.rs) | Tauri 命令、服务状态互斥访问、托盘和 Windows 当前用户证书信任 |
| [Web 管理路由](../rust/vault/src/web.rs) · [界面桥接](../rust/web/src/bridge.ts) | 编译嵌入静态文件，按运行环境分派 IPC 或管理请求 |
| [主界面](../rust/web/src/main.tsx) · [Keys](../rust/web/src/Keys.tsx) · [Certificates](../rust/web/src/Certificates.tsx) | 资源筛选、版本详情、回收区、导入导出与交互反馈 |

## 数据模型与生命周期

| 表 | 保存内容 | 排障时关注 |
| --- | --- | --- |
| `secrets` | 名称、版本、值、属性和删除状态 | 列表仅传元数据，显式读取才返回值 |
| `assets` | 按类型区分的密钥和证书版本及文档 | 公开响应需剔除私钥和内部关联字段 |
| `settings` | 轮换策略、联系人和颁发者等配置 | 策略保存不代表定时任务已启动 |
| `local_keys` | 供本库备份使用的密钥材料 | 单项备份不能脱离原库独立还原 |

**Secret 写入。** 客户端向 `PUT /secrets/{name}` 提交测试值。服务校验模拟令牌，创建版本并返回带版本的 ID。按名称读取返回最新版本，指定版本可重现之前的值。桌面端按需请求明文，本地显示计时结束后隐藏。软删除以名称为单位，恢复会重新显示历史版本。

**密钥操作。** 支持 RSA 2048、3072 和 4096 位。客户端按名称或版本选择密钥。常规读取只返回公开参数。建议用 [SDK 用例](../rust/vault/tests/sdk.rs) 检查版本选择及往返操作。

**证书签发与导入。** 一张受管证书对应一个 Key 和一个 Secret。创建时关联写入，操作证书时需保持三类数据一致。旧库中三者的版本号可能不同，导入器保存具体引用并拒绝孤立证书。验证迁移时应比较公钥、证书内容和关联 ID，不能只比较条数。

**持久化。** SQLite 使用应用目录中的单个主库。进程重启复用同一目录下的数据库和 TLS 身份。备份使用本库密钥封装，磁盘中的主库仍含明文数据。需要整体恢复时请按 [配置指南](CONFIG.md) 离线备份整个目录。

## 协议与安全边界

- HTTPS 默认只监听 `127.0.0.1`。本机测试通过模拟 challenge 获取令牌。没有真实 Entra 身份、RBAC、租户隔离、HSM 或远程证明。
- 浏览器管理请求使用 `POST /admin/api/{command}`，检查本机地址、Origin 和 `X-AKV-Studio: 1`。服务启停和证书信任操作仅在桌面开放。这些检查无法阻止本机程序直接发起请求。
- 不应将真实密钥、数据库、导出文件和请求正文提交到版本库。生产系统应使用专门的密钥管理服务。
- 证书签发在本地完成，pending 用于 SDK 轮询。回收期、自动轮换和第三方颁发者均有模拟限制。转入生产前需另行完成真实环境验收。

## 设计与维护记录

从 [迁移设计](../openspec/changes/archive/2026-12-23-rust-desktop-emulator/design.md) 查看分期依据，从 [退役设计](../openspec/changes/archive/2026-12-23-retire-dotnet-emulator/design.md) 查看清理和回退策略。复现测试与打包见 [工作流](WORKFLOWS.md)。
