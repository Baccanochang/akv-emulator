## ADDED Requirements

### Requirement: 服务生命周期
桌面和 CLI SHALL 复用回环 HTTPS 与独立数据库。

#### Scenario: 端口被占用
- **WHEN** 端口被占用
- **THEN** 服务启动失败且桌面仍能管理数据

### Requirement: 本地持久化
服务 MUST 保存新库和证书且不主动安装信任。

#### Scenario: 同目录重启
- **WHEN** 同目录重启
- **THEN** 历史版本与证书保持不变
