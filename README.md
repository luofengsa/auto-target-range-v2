<!-- SPDX-License-Identifier: Apache-2.0 -->

<div align="center">

<img src="docs/images/logo.png" alt="SpiritScout Logo" width="112" height="112" />

# 灵枢 · SpiritScout

**纯 Rust 一体化多智能体安全测试工作台**

GPUI Kit 原生桌面端 + 内嵌 Axum 后端 + 单一 `resources/knowledge.db`（586 条经验与 FTS5 索引 + 298 条技能）。
零 Python、零 Go、零 Web 前端，开箱即用。

**简体中文 · [English](README_EN.md)**

[![Version](https://img.shields.io/badge/version-v2.0.1-2563eb?style=flat-square)](CHANGELOG.md) [![Rust](https://img.shields.io/badge/Rust-edition%202024-orange?style=flat-square)](Cargo.toml) [![CI](https://github.com/luofengsa/auto-target-range-v2/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/luofengsa/auto-target-range-v2/actions/workflows/ci.yml) [![License](https://img.shields.io/badge/license-Apache--2.0-16a34a?style=flat-square)](LICENSE) [![DCO](https://img.shields.io/badge/DCO-1.1-16a34a?style=flat-square)](DCO)

[快速开始](#快速开始) · [项目结构](#项目结构) · [三种模式](#三种模式) · [核心能力](#核心能力) · [文档导航](docs/README.md) · [更新日志](CHANGELOG.md)

</div>

> **维护状态**：本仓库独立持续开发，不再跟踪或同步原始项目 [FLIAZ/SpiritScout](https://github.com/FLIAZ/SpiritScout)；许可与版权说明见 [NOTICE](NOTICE)。
>
> **授权声明**：仅用于已获授权的测试目标与赛事。项目自身漏洞请按 [安全策略](.github/SECURITY.md) 私密报告。

## 2.0.0 纯 Rust 一体化架构

`v2.0.0` 已彻底移除 Python 后端、Go 流量代理、Kotlin Compose 桌面端与 Web 前端：

- **单体桌面端**：`spiritscout-desktop` 直接在进程内后台 tokio 线程启动 `spiritscout-server`（绑定 `127.0.0.1:0`），零外部子进程。
- **单一知识库**：全部 **586 条经验规则**（含预建 SQLite **FTS5** 索引与自动同步触发器）与 **298 条去重技能**统一收敛在 `resources/knowledge.db`（2.22 MB），支持 `POST /api/experience/import` 批量上传更新并自动同步 FTS5。
- **持久化优化**：全后端 SQLite 统一启用 `WAL` / `synchronous=NORMAL` / `busy_timeout=5000` / `foreign_keys=ON`，会话状态文件采用临时文件原子写入。
- **安全内嵌**：Windows 原生构建自动嵌入应用图标（`crates/spiritscout-desktop/assets/icon.ico`）；API Key 与配置加密存储于 Fernet（纯 Rust `rustcrypto`，零 OpenSSL）。

## 项目结构

```text
D:\Projects\spiritscout\
├── Cargo.toml / Cargo.lock      工作区根目录（唯一版本来源 2.0.1）
├── crates\
│   ├── spiritscout-api\         类型化同步客户端与 SSE 解析器
│   ├── spiritscout-desktop\     GPUI Kit 原生桌面端（16 页 + Workspace，含图标）
│   └── spiritscout-server\      内嵌 Axum 后端（DAG / 网关 / MCP / 流量录制 / FTS5）
├── resources\
│   ├── knowledge.db             唯一权威知识库（586 经验 + FTS5 + 298 技能，入库跟踪）
│   ├── configs\                 本机私有 models.yaml / system.yaml（git 忽略）
│   ├── logs\                    运行时日志（git 忽略）
│   └── workspace\               运行时工作区（git 忽略）
├── packaging\                   Windows 打包（build-windows.ps1）与冒烟（smoke.ps1）
├── docs\                        设计文档（design/）、专题指南（guides/）与截图（images/）
└── .github\                     CI / Release 工作流、DCO 脚本与社区治理文件
```

## 快速开始

需要 Rust（stable，MSVC 工具链）与 Visual Studio C++ 生成工具。

```powershell
# 运行测试与静态检查
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# 构建 Windows 单体便携包（输出 dist\windows\desktop-rust\SpiritScout-2.0.1-windows-x64-rust.zip）
.\packaging\build-windows.ps1

# 真窗冒烟测试（验证 16 个核心原生端点与零 Python 子进程）
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

## 三种模式

| 模式 | 典型场景 | 危险操作 | 无人值守 |
| --- | --- | --- | --- |
| **SRC** | 授权资产分析、漏洞复测、渗透报告 | 逐次审批 | 否 |
| **CTF** | Web、Pwn、逆向、密码、Misc 解题 | 预授权，全程审计 | 可 |
| **智能体竞赛** | 平台托管、多题调度、完成回收 | 预授权，全程审计 | 是 |

## 核心能力

- **模型网关与编排**：支持 OpenAI 兼容多轮 `tool_calls` 与 Anthropic 原生协议；DAG 编排自动按任务检索 Top-5 经验（FTS5 `bm25` + 中文兜底）与 Top-5 相关 Skill 描述注入提示词。
- **供应商与凭据**：供应商 CRUD、实时余额查询与摘要解析（DeepSeek / OpenRouter / Kimi）、OAuth 设备流、命名链、模型测试自动解析凭据。
- **MCP / Skill / 经验**：MCP HTTP & stdio 1.x 客户端；Skill 在线编辑、相对路径校验与安全 ZIP 导出；经验库 FTS5 实时检索、相似合并与归档回滚、批量导入更新（`POST /api/experience/import`）。
- **流量与浏览器**：原生 Rust 流量录制代理（32 MiB 截断/SHA-256、`Basic` 常量时间鉴权、`rcgen` 自签会话 CA、`traffic.db` 实时落库）；Chromium/CDP 浏览器账号隔离与生命周期管理。
- **资产与运维**：资产收集任务管理、CSV 导出（防公式注入）、实时 SSE、只读 GitHub Release 更新检查与本机安全工具探测。

## 文档与贡献

- 完整文档导航：[docs/README.md](docs/README.md)
- 更新日志：[CHANGELOG.md](CHANGELOG.md)
- AI 编码约定：[AGENTS.md](AGENTS.md)
- 贡献指南：[.github/CONTRIBUTING.md](.github/CONTRIBUTING.md)
- 安全策略：[.github/SECURITY.md](.github/SECURITY.md)

## 许可

本项目基于 [Apache License 2.0](LICENSE) 发布，原始版权与归属声明见 [NOTICE](NOTICE)。
