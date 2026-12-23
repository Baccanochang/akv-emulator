# local-runtime Specification

## Purpose

定义桌面端和命令行服务的本机监听、启动失败处理及数据与证书持久化行为。端口被占用时仍可在桌面管理数据，重启后保留历史版本和证书。

## Requirements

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
