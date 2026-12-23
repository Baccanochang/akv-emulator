## ADDED Requirements

### Requirement: 桌面管理
界面 SHALL 支持查看运行状态、创建、搜索、查看版本、隐藏值、删除与恢复。

#### Scenario: 用户保存同名数据两次
- **WHEN** 用户保存同名数据两次
- **THEN** 可选择两个版本且列表不显示明文

### Requirement: 回收区
服务 MUST 将同名全部版本一同删除和恢复。

#### Scenario: 用户尝试写入已删除名称
- **WHEN** 用户尝试写入已删除名称
- **THEN** 返回冲突，恢复后允许再次写入
