## Context

[现有路由](../../../docs/API.zh-CN.md) 定义了 80 个 HTTP 入口。现有 .NET SDK 用例可用作行为对照。桌面窗口和无头进程需要相同的 Vault 行为，关闭窗口、端口冲突和证书信任则属于宿主职责。

## Goals / Non-Goals

目标是 Windows 优先、离线运行、可独立启动、分阶段替换。首期不修改系统信任库，不覆盖 EF 数据库，不连接真实云服务。模拟令牌和本地明文测试数据不能承担生产访问控制。

## Decisions

```mermaid
flowchart LR
  React -->|IPC| Tauri
  Tauri --> Vault
  Tauri --> Runtime
  CLI --> Runtime
  SDK -->|HTTPS| Runtime
  Runtime -->|Axum| Vault
  Vault --> SQLite
```

- Cargo workspace 先划分服务与桌面两个包。服务库内部隔离存储、HTTP 和生命周期。独立进程依赖服务库，不链接 WebView。前端独立构建，通过受限 IPC 操作本地对象，不把管理接口公开到网络。
- SQLite 用自增序号排序，版本使用无连字符 UUID。列表按名称选最大序号，只返回元数据。删除与恢复按名称一次更新全部版本。原子写入防止检查后并发复用已删除名称。桌面读取详情时才获取值。数据库文件和 TLS 私钥仅放在本机用户目录。
- Rustls 配合本地自签证书，默认只绑定 IPv4 回环。显式使用证书文件验证。监听成功后才公布运行状态，停止时释放端口，端口被占时仍允许 IPC 管理。后续加入托盘和主动信任管理。避免两个宿主同时控制相同端口。
- Azure HTTP 兼容层独立映射错误、字段与版本 URI。首期用本地模拟令牌。后续加入 OAuth challenge 和分页，Rust SDK 及原 .NET SDK 作为黑盒客户端。按 docs/API.zh-CN.md 逐路由记录已验证、差异、未支持。
- 密钥与证书阶段使用成熟密码库和标准格式。证书、关联 Secret 和 Key 同事务写入，按版本关联。导入旧库前只读检查 schema，导入副本，核验计数和各版本引用。保留原文件供回滚。

## Risks / Trade-offs

- 服务与桌面同进程，退出应用会终止服务。长期后台运行可选择 CLI。不同端口会改变外部 URI。
- 仅本地模拟。不要输入真实数据。禁止将值写入日志和前端持久缓存。发布前验证安装包、信任流程和升级。
- 编译成本集中在 WebView 和 SQLite。默认 cargo test 只跑服务，桌面另行构建。保留 .NET 发布作业直到兼容性验收。

## Migration Plan

| 阶段 | 交付及通过条件 |
|---|---|
| 1 本地闭环 | Tauri 管理与 CLI 共用 SQLite，通过 HTTPS 读写、历史版本、软删除和恢复，验证停启与重启 |
| 2 SDK | 补齐 Secrets、OAuth、分页、备份和回收站，通过 Rust 与 .NET 客户端用例 |
| 3 Keys | RSA 和密钥生命周期、操作与 UI，验证官方 SDK |
| 4 Certificates | 证书、关联资源、策略、联系人和 UI，验证导入导出与恢复 |
| 5 交付 | 迁移演练、系统托盘、浏览器管理、容器和安装包，核对全部路由后决定切换 |

每期独立验证。回滚时停止 Rust 进程，恢复原端口并启动未修改的 .NET 服务。两套库不会自动同步。
