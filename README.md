<!-- SPDX-License-Identifier: Apache-2.0 -->

<div align="center">

<img src="docs/images/logo.png" alt="SpiritScout Logo" width="112" height="112" />

# 灵枢 · SpiritScout

**纯 Rust 一体化多智能体安全测试工作台**

GPUI Kit 原生桌面端 + 进程内 Axum 后端 + 单一 `resources/knowledge.db`（586 条经验与 FTS5 索引 + 298 条技能）。  
零 Python、零 Go、零 Web 前端，单体便携、开箱即用。

**简体中文 · [English](README_EN.md)**

[![Release](https://img.shields.io/github/v/release/luofengsa/auto-target-range-v2?style=flat-square&color=2563eb&label=release)](https://github.com/luofengsa/auto-target-range-v2/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-edition%202024-orange?style=flat-square)](Cargo.toml)
[![CI](https://github.com/luofengsa/auto-target-range-v2/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/luofengsa/auto-target-range-v2/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-16a34a?style=flat-square)](LICENSE)
[![DCO](https://img.shields.io/badge/DCO-1.1-16a34a?style=flat-square)](DCO)

[下载使用](#下载使用) · [架构概览](#架构概览) · [三种模式](#三种模式) · [核心能力](#核心能力) · [源码构建](#源码构建) · [CI 与发布](#ci-与发布) · [文档导航](docs/README.md)

</div>

> **维护状态**：本仓库独立持续演进，不再跟踪或同步原始项目 [FLIAZ/SpiritScout](https://github.com/FLIAZ/SpiritScout)；许可与版权说明见 [NOTICE](NOTICE)。  
> **授权声明**：仅用于已获授权的测试目标与赛事。项目自身漏洞请按 [安全策略](.github/SECURITY.md) 私密报告。

---

## 下载使用

前往 [Releases](https://github.com/luofengsa/auto-target-range-v2/releases/latest) 下载 `SpiritScout-<version>-windows-x64-rust.zip`（Windows x64 免安装便携包，内置 `SpiritScout.exe` 与 `resources/knowledge.db`），解压即可双击运行。

> **提示（Windows 安全中心拦截）**：发布包未附带付费代码签名证书，浏览器下载后会带有 Mark-of-the-Web 标记。若打开时提示「打开这些文件可能会对你的计算机有害」，在 PowerShell 执行一次解除锁定即可：
>
> ```powershell
> Unblock-File .\SpiritScout-*-windows-x64-rust.zip
> # 或对已解压目录批量解除锁定
> Get-ChildItem .\SpiritScout -Recurse | Unblock-File
> ```

---

## 架构概览

自 `v2.0.0` 起已彻底移除 Python 后端、Go 流量代理、Kotlin Compose 桌面端与 Web 前端，全链路收敛为单一 Rust 工作区：

```mermaid
flowchart LR
  UI["spiritscout-desktop<br/>GPUI Kit 原生桌面端（10 个页面 Entity）"] --> API["spiritscout-api<br/>ApiTransport（内嵌直调 / 可选 ureq 远程）"]
  UI -. 零端口进程内 Tokio 线程 .-> SRV["spiritscout-server<br/>Axum 后端（InProcessTransport）"]
  API --> SRV
  SRV --> DB["resources/knowledge.db<br/>586 经验 + FTS5 + 298 技能（SqliteHandle）"]
  SRV --> PX["traffic_proxy<br/>rcgen 自签 CA + traffic.db"]
  SRV --> WS["resources/workspace/<br/>持久化 WAL SQLite + 原子落盘"]
```

- **零回环进程内架构（v2.2.0）**：本机桌面端默认通过 `InProcessTransport` 直接在内存分发请求与 SSE 流，**零 TCP 监听端口、零回环、零本地防火墙弹窗**（高频只读端点 `GET /api/health` p50/p95 仅 ~`2 µs`）；远程模式无缝切换至 `HttpTransport`（`ureq` 为可选默认 feature）。
- **原生桌面体验**：融合自定义 `TitleBar`（原生最小化/最大化/还原/关闭与主题一体化）、全套 Lucide 图标、固定侧栏与页头、按业务域收口的 10 个独立 GPUI 页面实体、全高响应式的 Skill/MCP 编辑器（支持「全文浏览 / 编辑」切换）、经验详情大弹窗与仪表盘资源指标实时动态刷新。
- **单一知识库**：全部 **586 条经验规则**（含预建 SQLite **FTS5** 全文索引与自动同步触发器）与 **298 条去重技能**统一保存在 `resources/knowledge.db`（2.22 MB），支持 `POST /api/experience/import` 批量导入更新。
- **可靠与安全存储**：`catalog.db`、`admin.db`、`knowledge.db` 均通过持久化 `SqliteHandle` 复用连接（统一启用 `WAL`、`synchronous=NORMAL`、`busy_timeout=5000`、`foreign_keys=ON`）；高频 SQLite 与 Fernet 加解密均下沉 `spawn_blocking`；状态文件采用临时文件原子写入；API Key 与配置使用纯 Rust `fernet`（`rustcrypto`，零 OpenSSL）加密。
- **品牌图标原生嵌入**：通过 `spiritscout.rc`（整数资源 ID `1`）将多分辨率 [icon.ico](crates/spiritscout-desktop/assets/icon.ico) 嵌入可执行文件，任务栏、窗口、Alt-Tab 与资源管理器统一显示。

---

## 三种模式

| 模式 | 典型场景 | 高风险操作 | 无人值守 |
| --- | --- | --- | --- |
| **SRC** | 授权资产分析、漏洞复测、渗透报告 | 逐次审批 | 否 |
| **CTF** | Web、Pwn、逆向、密码、Misc 解题 | 预授权，全程审计 | 可 |
| **智能体竞赛** | 平台托管、多题调度、完成回收 | 预授权，全程审计 | 是 |

---

## 核心能力

| 领域 | 关键特性 |
| --- | --- |
| **模型网关与编排** | OpenAI 兼容多轮 `tool_calls` 与 Anthropic 原生协议；DAG 编排自动检索 Top-5 经验（FTS5 `bm25` + 中文兜底）与 Top-5 相关 Skill 注入提示词；无固定回合顶限制。 |
| **供应商与凭据** | 供应商 CRUD、余额实时查询与摘要解析（DeepSeek / OpenRouter / Kimi）、OAuth 设备流、命名链、模型连通性测试自动解析凭据。 |
| **MCP / Skill / 经验** | MCP HTTP & stdio 1.x 客户端；Skill 全文浏览、全高在线编辑、相对路径校验与安全 ZIP 导出；经验库 FTS5 实时检索、相似合并/归档回滚与批量导入。 |
| **流量与浏览器** | 原生 Rust 流量录制代理（32 MiB 截断 / SHA-256、常量时间 `Basic` 鉴权、`rcgen` 会话 CA、`traffic.db` 实时落库）；Chromium/CDP 浏览器账号隔离与生命周期管理。 |
| **资产与运维** | 资产收集任务管理、防公式注入 CSV 导出、实时 SSE 事件流、仪表盘资源监控动态刷新、只读 GitHub Release 更新检查与本机工具探测。 |

---

## 项目结构

```text
spiritscout/
├── Cargo.toml / Cargo.lock      工作区根目录（唯一版本来源，当前 2.2.0）
├── crates/
│   ├── spiritscout-api/         ApiTransport 抽象、可选 ureq 客户端与 SSE 解析器
│   ├── spiritscout-desktop/     GPUI Kit 原生桌面端（16 页 + 10 个独立页面 Entity）
│   │   ├── assets/              多分辨率 icon.ico 与 icon.png
│   │   └── src/                 app / views / metrics / shell / theme / nav / stream
│   └── spiritscout-server/      内嵌 Axum 后端（InProcessTransport / SqliteHandle / DAG / MCP / 代理 / FTS5）
├── benchmarks/                  纯离线性能与 FTS5 评测基线（run-baseline.ps1）
├── resources/
│   ├── knowledge.db             唯一权威知识库（586 经验 + FTS5 + 298 技能，入库跟踪）
│   ├── configs/                 本机私有 models.yaml / system.yaml（git 忽略）
│   ├── logs/                    运行时日志（git 忽略）
│   └── workspace/               运行时工作区（git 忽略）
├── packaging/                   Windows 打包（build-windows.ps1，支持 -Fast）与冒烟（smoke.ps1）
├── docs/                        设计文档（design/）、指南（guides/）、图标与截图（images/）
└── .github/                     CI / Release 工作流、DCO 脚本与社区治理文件
```

---

## 源码构建

环境要求：Windows 10/11、Rust `stable`（MSVC 工具链）与 Visual Studio C++ 生成工具。

```powershell
# 1. 代码检查与单元测试（与 CI 一致）
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# 2. 构建 Windows 单体便携包
.\packaging\build-windows.ps1

# 3. 真窗冒烟验证（校验 16 个核心原生端点与零 Python 子进程）
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

---

## CI 与发布

| 工作流 | 触发条件 | 职责 |
| --- | --- | --- |
| [`ci.yml`](.github/workflows/ci.yml) | PR、`main` 推送、手动触发 | 缓存前快速 `fmt` 校验 + `clippy -D warnings` + `cargo test --no-fail-fast`（不重复打包，关闭 CI 调试符号加速） |
| [`windows-release.yml`](.github/workflows/windows-release.yml) | `v*` 标签推送、在 `main` 上手动触发 | 门禁校验 + 构建单体便携 ZIP + 完整性与 SHA256 校验 + 自动提取 `CHANGELOG.md` 发布 GitHub Release |

所有工作流均使用 `actions/checkout@v7`（Node.js 24 原生支持），无弃用警告。

---

## 文档与贡献

- 完整文档导航：[docs/README.md](docs/README.md)
- 更新日志：[CHANGELOG.md](CHANGELOG.md)
- 离线评测基线：[benchmarks/README.md](benchmarks/README.md)
- 打包与常见问题：[packaging/README.md](packaging/README.md)
- AI 编码约定：[AGENTS.md](AGENTS.md)
- 贡献指南（含 DCO 签章）：[.github/CONTRIBUTING.md](.github/CONTRIBUTING.md)
- 安全策略：[.github/SECURITY.md](.github/SECURITY.md)

## 许可

本项目基于 [Apache License 2.0](LICENSE) 发布，原始版权与第三方归属声明见 [NOTICE](NOTICE)。
