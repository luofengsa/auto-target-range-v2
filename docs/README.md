# 灵枢（SpiritScout）项目文档

> 当前版本：**`2.2.0`**（纯 Rust 一体化架构：GPUI Kit 原生桌面端 + 零回环 `InProcessTransport` 内嵌 Axum 后端 + 单一 `resources/knowledge.db`）。
> 版本唯一来源为根目录 [Cargo.toml](../Cargo.toml)；更新记录见 [CHANGELOG.md](../CHANGELOG.md)。

## 快速入口

- **项目说明**：[中文 README](../README.md) / [English README](../README_EN.md)
- **AI 编码约定**：[AGENTS.md](../AGENTS.md)
- **离线评测基线**：[benchmarks/README.md](../benchmarks/README.md)
- **打包与冒烟**：[packaging/README.md](../packaging/README.md)
- **贡献与安全**：[CONTRIBUTING.md](../.github/CONTRIBUTING.md) / [SECURITY.md](../.github/SECURITY.md)

## 设计与架构（`docs/design/`）

| 文档 | 内容 |
| --- | --- |
| [01-项目定位与背景](design/01-项目定位与背景.md) | 项目目标、适用场景与设计边界 |
| [02-架构总览与项目结构](design/02-架构总览与项目结构.md) | 模块分层与整体架构思路 |
| [03-执行流程与任务生命周期](design/03-执行流程与任务生命周期.md) | 任务创建、规划执行、报告收敛与状态机 |
| [04-安全设计与防绕过防攻击](design/04-安全设计与防绕过防攻击.md) | 授权、审批、密钥加密、回环防护与安全边界 |
| [05-核心算法与技术实现](design/05-核心算法与技术实现.md) | DAG 调度、上下文压缩、鉴真与经验沉淀机制 |
| [06-创新点与技术思想](design/06-创新点与技术思想.md) | 相对传统扫描器与通用 Agent 框架的差异 |
| [07-价值与商业化](design/07-价值与商业化.md) | 应用价值与演进判断 |
| [08-当前阶段、边界与不足](design/08-当前阶段、边界与不足.md) | 已知能力边界与残余风险 |
| [09-演进路线与贡献指南](design/09-演进路线与贡献指南.md) | 演进方向与协作规范 |

## 专题指南（`docs/guides/`）

| 文档 | 内容 |
| --- | --- |
| [SRC 发现与代理](guides/SRC发现与代理.md) | 资产策略、情报来源、代理池与验证边界 |
| [流量记录](guides/流量记录.md) | 会话流量录制、查询与协议分析 |
| [定时任务与后台 Shell](guides/定时任务与后台Shell.md) | 定时计划与后台任务管理 |
| [技能检索、浏览器账号与覆盖证据](guides/技能检索、浏览器账号与覆盖证据.md) | 技能检索、浏览器账号隔离与覆盖检查 |
| [AWDP 源码审计与补丁](guides/AWDP源码审计与补丁.md) | 离线审计与补丁验证思路 |
| [部署与配置](guides/部署与配置.md) | 运行配置与依赖说明 |
| [编码与排障经验](guides/编码与排障经验.md) | 工程实践与常见排障记录 |
| [轻量稳定性与回读](guides/轻量稳定性与回读.md) | 轻量端点稳定性与状态回读设计 |
| [在线更新](guides/在线更新.md) | GitHub Release 只读更新检查 |
| [工作区说明](guides/workspace-overview.md) | 仓库与工作区历史概览 |
| [界面截图索引](images/README.md) | 桌面端界面截图 |
