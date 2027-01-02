# 灵枢（SpiritScout）项目文档

> 当前版本：**`2.3.0`**（纯 Rust 一体化架构：GPUI Kit 原生桌面端 + 零回环 `InProcessTransport` 内嵌 Axum 后端 + 单一 `resources/knowledge.db`）。
> 版本唯一来源为根目录 [Cargo.toml](../Cargo.toml)；更新记录见 [CHANGELOG.md](../CHANGELOG.md)。

## 快速入口

| 文档 | 说明 |
| :--- | :--- |
| [README.md](../README.md) · [README_EN.md](../README_EN.md) | 项目总览、三步快速上手、工作原理、16 页工作台与安全保障 |
| [AGENTS.md](../AGENTS.md) | 编码规范、架构约束、安全红线与验证标准 |
| [benchmarks/README.md](../benchmarks/README.md) | 纯离线性能与 FTS5 评测基线 |
| [packaging/README.md](../packaging/README.md) | Windows 单体便携包打包、`-Fast`/`-NoZip` 参数与真窗冒烟 |
| [.github/CONTRIBUTING.md](../.github/CONTRIBUTING.md) | 贡献流程、SPDX 与 DCO 1.1 签章要求 |
| [.github/SECURITY.md](../.github/SECURITY.md) | 安全漏洞私密披露策略与响应范围 |

## 架构与设计文档（`docs/design/`）

| 编号 | 文档 | 核心内容 |
| :---: | :--- | :--- |
| 01 | [架构总览与项目结构](design/01-架构总览与项目结构.md) | 四层架构、三 Crate 模块职责与仓库目录结构 |
| 02 | [安全设计与边界防护](design/02-安全设计与边界防护.md) | 零端口通信、认证限流、SRC 审批门禁、出站与加密防护 |
| 03 | [核心算法与技术实现](design/03-核心算法与技术实现.md) | `InProcessTransport`、动态 DAG、`SqliteHandle`/FTS5、GPUI 实体收口与流量代理 |
| 04 | [能力边界与成熟度评估](design/04-能力边界与成熟度评估.md) | `v2.3.0` 事实基准、成熟度矩阵、能力边界与待优化登记 |
| 05 | [演进路线与贡献指南](design/05-演进路线与贡献指南.md) | 版本里程碑、下一阶段方向与本地开发验证命令 |
