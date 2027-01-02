# 灵枢（SpiritScout）项目文档

> 当前版本：**`2.2.0`**（纯 Rust 一体化架构：GPUI Kit 原生桌面端 + 零回环 `InProcessTransport` 内嵌 Axum 后端 + 单一 `resources/knowledge.db`）。
> 版本唯一来源为根目录 [Cargo.toml](../Cargo.toml)；完整变更历史见 [CHANGELOG.md](../CHANGELOG.md)。

## 快速入口

- **项目说明**：[简体中文 README](../README.md) · [English README](../README_EN.md)
- **编码规范与约束**：[AGENTS.md](../AGENTS.md)
- **离线评测基线**：[benchmarks/README.md](../benchmarks/README.md)
- **Windows 打包与冒烟**：[packaging/README.md](../packaging/README.md)
- **贡献与安全策略**：[CONTRIBUTING.md](../.github/CONTRIBUTING.md) · [SECURITY.md](../.github/SECURITY.md)

## 设计与架构文档（`docs/design/`）

| 文档 | 内容 |
| :--- | :--- |
| [02-架构总览与项目结构](design/02-架构总览与项目结构.md) | 四层架构、三 Crate 模块职责与仓库目录结构 |
| [04-安全设计与防绕过防攻击](design/04-安全设计与防绕过防攻击.md) | 零端口通信、认证限流、SRC 审批门禁、出站防护与加密存储 |
| [05-核心算法与技术实现](design/05-核心算法与技术实现.md) | `InProcessTransport`、DAG 编排、`SqliteHandle`/FTS5、GPUI 实体收口与流量代理 |
| [08-当前阶段、边界与不足](design/08-当前阶段、边界与不足.md) | `v2.2.0` 事实基准、成熟度矩阵、能力边界与风险登记 |
| [09-演进路线与贡献指南](design/09-演进路线与贡献指南.md) | 版本演进节点、下一阶段方向与贡献者验证命令 |
