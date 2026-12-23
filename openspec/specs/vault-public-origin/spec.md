# vault-public-origin Specification

## Purpose

统一模拟器对外公布的 HTTPS 地址、证书主机名和响应链接，并保留默认本地访问方式。配置变更时保护用户已信任的证书，确保分页与身份发现地址一致。

## Requirements

### Requirement: 启动配置
服务 MUST 独立处理 AKV_PORT 与 AKV_PUBLIC_ORIGIN，普通模式仅监听 127.0.0.1。

#### Scenario: 保留默认行为
- **WHEN** 未配置 origin
- **THEN** 使用 https://localhost:{实际端口}，默认端口 4997，测试端口 0 取绑定结果

#### Scenario: 规范化 HTTPS
- **WHEN** 配置 https://LOCALHOST.vault.azure.net:443/
- **THEN** 输出 https://localhost.vault.azure.net，若显式使用非默认端口则保留该端口

#### Scenario: 非法输入
- **WHEN** 显式配置为空、非 HTTPS、含用户信息、非根路径、查询、片段、控制字符、非法主机或端口
- **THEN** 启动失败并指明 AKV_PUBLIC_ORIGIN，不改写证书文件

### Requirement: TLS 证书保留
服务 MUST 验证 localhost、127.0.0.1 和公布主机对应类型的 SAN 并保护已有文件。

#### Scenario: 首次生成与重启
- **WHEN** 空目录配置 DNS 主机启动后以相同配置重启
- **THEN** 证书含两个所需 DNS 名和回环 IP，第二次启动证书与私钥内容保持一致

#### Scenario: 切换到未覆盖的域名
- **WHEN** 原有证书缺少新主机 SAN
- **THEN** 启动失败，指出缺失主机及备份、移除或替换证书对后重启的操作，两文件均不变

#### Scenario: 证书对异常
- **WHEN** 文件缺一、损坏或证书私钥不匹配
- **THEN** 启动失败且不覆盖剩余文件

### Requirement: 响应地址一致
服务 SHALL 从实例配置生成绝对地址，忽略请求提供的主机信息。

#### Scenario: 资源和分页
- **WHEN** 配置新 origin 并执行写入、读取、版本列表、删除、恢复和分页操作
- **THEN** Secret id、recoveryId、各列表 nextLink 和关联 Key、Certificate 的服务生成链接使用同一 origin，翻页可继续，用户值不被替换

#### Scenario: Challenge 和发现
- **WHEN** 未授权访问数据路由并查询 instance discovery 和两个 OpenID 配置入口
- **THEN** authorization 使用公布地址加租户，resource 和 scope 分别保持 https://vault.azure.net 和 https://vault.azure.net/.default，发现 URL 使用公布地址，主机字段只含 authority

### Requirement: Secret 写入兼容
服务 MUST 保持 Vault::set 的 ASCII 名称规则和旧库导入路径。

#### Scenario: 边界与字符
- **WHEN** 分别写入长度 1、127 的合法名称，以及空名、含下划线、非 ASCII 或长度 128 的名称
- **THEN** 仅前两类成功，拒绝的写入不产生版本
