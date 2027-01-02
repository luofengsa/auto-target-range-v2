<!-- SPDX-FileCopyrightText: 2026 luofengsa and contributors -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

<div align="center">

<br />

<img src="docs/images/logo.png" alt="SpiritScout Logo" width="112" height="112" />

<h1>灵枢 · SpiritScout</h1>

<p><strong>纯 Rust 一体化多智能体安全测试工作台</strong></p>

<p>
  GPUI Kit 原生桌面端 · 零回环 <code>InProcessTransport</code> 内嵌后端 · 单一 FTS5 知识库<br />
  <sub>零 Python · 零 Go · 零 Web 前端 · 零本地端口占用 · 单体便携开箱即用</sub>
</p>

<p>
  <strong>简体中文</strong> · <a href="README_EN.md">English</a>
</p>

<p>
  <a href="https://github.com/luofengsa/auto-target-range-v2/releases/latest">
    <img src="https://img.shields.io/github/v/release/luofengsa/auto-target-range-v2?style=flat-square&color=2563eb&label=Release" alt="Release" />
  </a>
  <a href="Cargo.toml">
    <img src="https://img.shields.io/badge/Rust-Edition%202024-ea580c?style=flat-square&logo=rust&logoColor=white" alt="Rust Edition 2024" />
  </a>
  <a href="crates/spiritscout-desktop/Cargo.toml">
    <img src="https://img.shields.io/badge/UI-GPUI%20Kit%20Native-4f46e5?style=flat-square" alt="GPUI Kit Native" />
  </a>
  <a href="https://github.com/luofengsa/auto-target-range-v2/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/luofengsa/auto-target-range-v2/ci.yml?branch=main&style=flat-square&label=Windows%20CI" alt="CI" />
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-Apache--2.0-16a34a?style=flat-square" alt="Apache-2.0" />
  </a>
  <a href="DCO">
    <img src="https://img.shields.io/badge/DCO-1.1-0f766e?style=flat-square" alt="DCO 1.1" />
  </a>
</p>

<p>
  <a href="#快速开始">快速开始</a> ·
  <a href="#架构亮点">架构亮点</a> ·
  <a href="#运行模式">运行模式</a> ·
  <a href="#核心能力">核心能力</a> ·
  <a href="#源码构建与评测">源码构建与评测</a> ·
  <a href="docs/README.md">完整文档</a>
</p>

</div>

---

<div align="center">

| ⚡ 内存直调延迟 | 🚀 零端口冷启动 | 📚 权威知识库 | 📦 便携发布包 | ✅ 自动化门禁 |
| :---: | :---: | :---: | :---: | :---: |
| **`2 µs`** | **`0.35 s`** | **`586` 经验 + `298` 技能** | **`14.66 MiB`** | **`88 / 88` 全绿** |
| `InProcessTransport` p50 / p95 | 零 TCP 回环 · 零防火墙弹窗 | 单一 `knowledge.db` + FTS5 | 单体 `SpiritScout.exe` ZIP | `fmt` + `clippy -D` + 基准 |

</div>

> [!IMPORTANT]
> **授权与合规边界**：本项目仅限用于已获明确授权的安全测试目标、自建靶场与合规竞赛。如发现项目自身安全漏洞，请按 [安全策略](.github/SECURITY.md) 私密报告。  
> **维护声明**：本仓库独立持续演进，不再跟踪或同步原始项目 [FLIAZ/SpiritScout](https://github.com/FLIAZ/SpiritScout)；原始版权与第三方归属见 [NOTICE](NOTICE)。

---

## 快速开始

前往 [**GitHub Releases**](https://github.com/luofengsa/auto-target-range-v2/releases/latest) 下载 `SpiritScout-<version>-windows-x64-rust.zip`（内置单体 `SpiritScout.exe` 与 `resources/knowledge.db`），解压后双击即可运行，无需安装 Python、Node.js 或数据库服务。

<details>
<summary><strong>Windows 安全中心（SmartScreen）提示解除锁定方法</strong></summary>

发布包未附带付费代码签名证书，浏览器下载后会带有 Mark-of-the-Web 标记。若双击时提示「打开这些文件可能会对你的计算机有害」，在 PowerShell 中执行一次解除锁定即可：

```powershell
# 对 ZIP 包解除锁定后再解压
Unblock-File .\SpiritScout-2.2.0-windows-x64-rust.zip

# 或对已解压目录批量解除锁定
Get-ChildItem .\SpiritScout -Recurse | Unblock-File
```

</details>

---

## 架构亮点

自 `v2.0.0` 完成纯 Rust 一体化迁移并在 `v2.2.0` 完成零回环通信与桌面端实体收口后，全系统收敛为单一 Rust 工作区、单进程零端口运行：

```mermaid
flowchart LR
  subgraph DESKTOP["spiritscout-desktop · GPUI Kit 原生桌面端"]
    UI["Mica 云母窗口 / 16 页导航 / uniform_list 虚拟滚动<br/>10 个独立页面 GPUI Entity"]
  end

  subgraph API["spiritscout-api · 协议传输层"]
    TR["ApiTransport trait<br/>内存直调 / 可选 ureq 远程"]
  end

  subgraph SERVER["spiritscout-server · 内嵌 Axum 后端"]
    IPC["InProcessTransport<br/>热路径直调 + Router::oneshot"]
    ORCH["DAG 编排 · SRC 审批门禁 · MCP / 模型网关"]
    PX["traffic_proxy · rcgen 自签 CA"]
  end

  subgraph STORE["resources/ · 持久化与知识库"]
    KB[("knowledge.db<br/>586 经验 + FTS5 + 298 技能")]
    DB[("catalog.db / admin.db / workspace<br/>SqliteHandle + Fernet 加密")]
  end

  UI --> TR --> IPC --> ORCH
  IPC --> PX
  ORCH --> KB
  ORCH --> DB
  PX --> DB
```

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>⚡ 零回环进程内直连</h3>
      本机桌面端默认通过 <code>InProcessTransport</code> 直接在内存分发请求与 SSE 事件流，<strong>零 TCP 端口占用、零回环序列化损耗、零本地防火墙弹窗</strong>；高频只读接口（<code>/api/health</code>、<code>/api/system/resources</code>、<code>/api/sessions</code>）跳过路由中间件直调内存状态，远程模式无缝切回可选 <code>HttpTransport</code>。
    </td>
    <td width="50%" valign="top">
      <h3>🎨 原生 GPUI 云母体验</h3>
      Windows 11 原生 DWM 云母背景与无边框自绘 <code>TitleBar</code>、全套 Lucide 图标、<code>uniform_list</code> 虚拟滚动与 <code>Rc&lt;Vec&lt;Row&gt;&gt;</code> 零拷贝；<code>AppView</code> 77 个业务字段已按域收口为 <strong>10 个独立 GPUI Entity</strong>，内置 Skill/MCP 全高编辑器与经验详情大弹窗。
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>🗄️ 持久化存储与全面异步化</h3>
      <code>catalog.db</code>、<code>admin.db</code>、<code>knowledge.db</code> 均通过持久化 <code>SqliteHandle</code> 复用连接（<code>WAL</code> + <code>busy_timeout=5000</code> + <code>foreign_keys=ON</code>）；<code>mcp</code> / <code>skill</code> / <code>assets</code> / <code>queries</code> / <code>auth</code> 阻塞路径全量下沉 <code>spawn_blocking</code>；敏感配置采用纯 Rust <code>fernet</code>（<code>rustcrypto</code>，零 OpenSSL）加密。
    </td>
    <td width="50%" valign="top">
      <h3>🛡️ 安全边界与离线可量化</h3>
      SRC 模式下确定性拦截未审批高风险工具并原子落盘审批队列；全出站统一共享禁用重定向的 <code>reqwest::Client</code> 连接池；内置 <code>benchmarks/</code> 纯离线评测基线，零外部网络即可回归直调延迟与 586 条经验 FTS5 检索命中率。
    </td>
  </tr>
</table>

---

## 运行模式

| 模式 | 典型场景 | 高风险操作策略 | 无人值守 |
| :--- | :--- | :--- | :---: |
| **SRC** | 授权资产分析、漏洞复测、渗透报告 | 确定性审批门禁（逐次请示放行） | 否 |
| **CTF** | Web、Pwn、逆向、密码、Misc 解题 | 预授权执行 + 全程 `audit.jsonl` 审计 | 可选 |
| **智能体竞赛** | 平台托管、多题并发调度、完成回收 | 预授权执行 + 全程 `audit.jsonl` 审计 | 是 |

---

## 核心能力

| 能力域 | 关键特性 |
| :--- | :--- |
| **模型网关与 DAG 编排** | OpenAI 兼容多轮 `tool_calls` 与 Anthropic 原生协议；无固定回合顶限制；DAG 调度支持失败级联跳过（`propagate_blocked`）与孤儿节点恢复，自动检索 Top-5 经验（FTS5 `bm25` + 中文回退）与 Top-5 Skill 注入上下文。 |
| **供应商与凭据体系** | 供应商 CRUD、实时余额查询与摘要解析（DeepSeek / OpenRouter / Kimi）、OAuth 设备流、会话命名链、共享禁重定向出站池与域名匹配的凭据自动解析。 |
| **MCP · Skill · 经验库** | MCP HTTP & stdio 1.x 客户端（4 MiB 响应上限）；Skill「全文浏览 / 全高编辑」切换、路径校验与安全 ZIP 导出；经验库 FTS5 实时检索、相似候选归档合并/回滚与批量导入。 |
| **流量录制与浏览器** | 原生 Rust 流量代理（`rcgen` 自签会话 CA、32 MiB 有界流式录制 + SHA-256、CSPRNG `Basic` 常量时间鉴权、`traffic.db` 落库）；Chromium/CDP 浏览器账号隔离与生命周期管理。 |
| **资产收集与系统运维** | 资产收集任务管理、防公式注入 CSV 导出、实时 SSE 状态流、仪表盘资源监控、只读 GitHub Release 更新检查（SemVer 预发布兼容）与本机工具探测。 |

---

## 源码构建与评测

环境要求：Windows 10/11、Rust `stable`（edition 2024，`rust-version = "1.88"`，MSVC 工具链）与 Visual Studio C++ 生成工具（仓库已通过 `.cargo/config.toml` 默认启用 `rust-lld.exe` 加速链接）。

```powershell
# 1. 代码格式、静态检查与全量测试（与 CI 一致）
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked -- --test-threads=1

# 2. 运行纯离线性能与 FTS5 评测基线（输出 benchmarks/results/latest.json）
.\benchmarks\run-baseline.ps1

# 3. 构建 Windows 单体便携包（加 -Fast 走 opt-level=1 增量快编，-NoZip 跳过压缩）
.\packaging\build-windows.ps1
.\packaging\build-windows.ps1 -Fast

# 4. 真窗冒烟验证（校验核心原生端点与零 Python 子进程）
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

<details>
<summary><strong>查看项目目录结构与 v2.2.0 实测离线基线数据</strong></summary>

#### 仓库结构

```text
spiritscout/
├── Cargo.toml / Cargo.lock      工作区根目录（唯一版本来源，当前 2.2.0）
├── .cargo/config.toml           Windows MSVC 默认 rust-lld.exe 链接器配置
├── crates/
│   ├── spiritscout-api/         ApiTransport 抽象、可选 ureq 客户端与 SSE 解析器
│   ├── spiritscout-desktop/     GPUI Kit 原生桌面端（16 页 + 10 个独立页面 Entity）
│   └── spiritscout-server/      内嵌 Axum 后端（InProcessTransport / SqliteHandle / DAG / MCP / 代理）
├── benchmarks/                  纯离线性能与 FTS5 评测基线（run-baseline.ps1）
├── resources/
│   ├── knowledge.db             唯一权威知识库（586 经验 + FTS5 + 298 技能，入库跟踪）
│   ├── configs/                 本机私有 models.yaml / system.yaml（git 忽略）
│   ├── logs/ & workspace/       运行时日志与会话工作区（git 忽略）
├── packaging/                   Windows 打包（build-windows.ps1）与冒烟（smoke.ps1）
├── docs/                        设计文档（design/）、指南（guides/）、图标与截图（images/）
└── .github/                     CI / Release 工作流、DCO 与社区治理文件
```

#### v2.2.0 纯离线基线实测参考

| 指标 | 实测值 | 说明 |
| :--- | :--- | :--- |
| `in_process_health_p50_us` / `p95_us` | `2 µs` / `2 µs` | `InProcessTransport` `GET /api/health` 100 次直调 |
| `in_process_resources_avg_ms` | `1.98 ms` | `GET /api/system/resources` 20 次直调平均耗时 |
| `knowledge_experience_count` | `586` 条 | 捆绑 `resources/knowledge.db` 副本实测 |
| `fts5_hits` / `fts5_hit_rate` | `6 / 6`（`1.0`） | FTS5 + 中文子串回退检索命中率 |
| `probe` 零端口启动耗时 | `0.35 s` | `in-process://spiritscout` 就绪至完成探测 |

</details>

---

## CI 与发布

| 工作流 | 触发条件 | 职责 |
| :--- | :--- | :--- |
| [`ci.yml`](.github/workflows/ci.yml) | PR、`main` 推送、手动触发 | 缓存前快速 `fmt` 校验 → `rust-cache@v2` → `clippy -D warnings` → `cargo test --no-fail-fast`（稳定在 **~1.5–3 分钟**） |
| [`windows-release.yml`](.github/workflows/windows-release.yml) | `v*` 标签推送、在 `main` 上手动触发 | `gate` 门禁与 `build` 并行执行 → 仅构建主桌面端二进制 + 零拷贝直写 ZIP + 完整性与 SHA256 校验 → 自动提取 `CHANGELOG.md` 发布 GitHub Release |

---

## 文档导航与社区

| 文档 | 说明 |
| :--- | :--- |
| [docs/README.md](docs/README.md) | 完整文档总索引（架构设计、安全边界、核心算法、专题指南） |
| [CHANGELOG.md](CHANGELOG.md) | 版本演进与每次交付的详细更新日志 |
| [benchmarks/README.md](benchmarks/README.md) | 纯离线性能与 FTS5 检索基线口径 |
| [packaging/README.md](packaging/README.md) | Windows 打包、`-Fast`/`-NoZip` 参数与 SmartScreen 排障 |
| [AGENTS.md](AGENTS.md) | 仓库编码规范、架构约束与安全红线 |
| [.github/CONTRIBUTING.md](.github/CONTRIBUTING.md) | 贡献指南与 DCO 1.1 签章要求（`git commit -s`） |

## 许可

本项目基于 [Apache License 2.0](LICENSE) 发布，原始版权与第三方归属声明见 [NOTICE](NOTICE)。
