# 版本记录

[English](CHANGELOG.md)

## 0.5.3 Codex 模型选择与用量趋势

Boost 桌面版并入远端模型后会同步 Codex 的 `models_cache.json`。密钥编辑器按模型显示推理等级，支持 `max` 和 `ultra`。在「密钥」页的热力图中点选日期区间，即可在日期浮卡内对比多个模型的用量趋势。[发行说明](docs/releases/v0.5.3.zh-CN.md)

## 0.5.2 对话与刷新可靠性

Bot 网页自动恢复中断的回复，消息队列和任务更新按会话隔离，渠道账号按 Bot 绑定。Boost 在本机服务繁忙时保留用量数据并自动重试。详见[发行说明](docs/releases/v0.5.2.zh-CN.md)。

## 0.5.1 可靠性刷新

核验 WAL、显式主库/Bot 加密、资源域 RPC 调度、有界网关准入、来源熔断、幂等结算和签名更新校验。网关配置移入 Boost 高级设置，解释信息收进 SVG 提示。参阅[发行说明](docs/releases/v0.5.1.zh-CN.md)、[负载测量](docs/PERFORMANCE.zh-CN.md)与[技术边界](ARCHITECTURE.zh-CN.md)。

已发布版本、日期、校验和和下载产物以 [GitHub Releases](https://github.com/amine123max/Boost-bot/releases)为准。README 徽章及下载入口自动指向最新 Release，不固定绑定某个版本。

- [中文变更记录](docs/zh-CN/CHANGELOG.md)
- [English history](docs/en/CHANGELOG.md)
- [俄文历史](docs/ru/Журнал-изменений.md)
- [韩文历史](docs/ko/변경-이력.md)

本地工程计划不是已发布功能清单，发布时同步对应双语说明。
