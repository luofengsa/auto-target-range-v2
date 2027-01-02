<!-- SPDX-FileCopyrightText: 2026 luofengsa and contributors -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

<a id="readme-top"></a>

<div align="center">

<br />

<img src="docs/images/logo.png" alt="SpiritScout Logo" width="116" height="116" />

<h1>灵枢 · SpiritScout</h1>

<p><strong>纯 Rust 一体化多智能体安全测试工作台</strong></p>

<p>
  GPUI Kit 原生桌面端 · 零回环 <code>InProcessTransport</code> 内嵌后端 · 单一 FTS5 知识库<br />
  <sub>Windows 11 云母原生体验 · 零本地端口占用 · 零外部运行时 · 单体便携开箱即用</sub>
</p>

<p>
  <strong>简体中文</strong> · <a href="README_EN.md">English</a>
</p>

<p>
  <a href="https://github.com/luofengsa/auto-target-range-v2/releases/latest">
    <img src="https://img.shields.io/github/v/release/luofengsa/auto-target-range-v2?style=flat-square&color=2563eb&label=Release" alt="Release" />
  </a>
  <a href="Cargo.toml">
    <img src="https://img.shields.io/badge/Rust-1.88%2B%20%7C%20Edition%202024-ea580c?style=flat-square&logo=rust&logoColor=white" alt="Rust Edition 2024" />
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
  <a href="#快速上手">快速上手</a> ·
  <a href="#工作原理与运行模式">工作原理</a> ·
  <a href="#架构设计">架构设计</a> ·
  <a href="#桌面工作台全景">工作台全景</a> ·
  <a href="#安全边界与工程保障">安全保障</a> ·
  <a href="#源码构建与评测">构建与评测</a> ·
  <a href="docs/README.md">完整文档</a>
</p>

</div>

---

<div align="center">

| ⚡ 内存直调延迟 | 🚀 零端口冷启动 | 📚 权威知识库 | 📦 便携发布包 | ✅ 自动化门禁 |
| :---: | :---: | :---: | :---: | :---: |
| **`2 µs`** | **`0.35 s`** | **`586` 经验 + `298` 技能** | **`14.66 MiB`** | **`93 / 93` 全绿** |
| `InProcessTransport` p50 / p95 | 零 TCP 回环 · 零防火墙弹窗 | 单一 `knowledge.db` + FTS5 | 单体 `SpiritScout.exe` ZIP | `fmt` + `clippy -D` + 基线 |

</div>

> [!IMPORTANT]
> **授权与合规边界**：本项目仅限用于已获明确授权的安全测试目标、自建靶场与合规竞赛。请勿对未授权资产开展测试；如发现项目自身安全漏洞，请按 [安全策略](.github/SECURITY.md) 私密报告。

---

## 核心亮点

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>⚡ 零回环进程内直连</h3>
      本机桌面端默认通过 <code>InProcessTransport</code> 直接在内存分发请求与 SSE 事件流，<strong>零 TCP 端口占用、零回环序列化损耗、零 Windows 防火墙弹窗</strong>；高频只读接口（<code>/api/health</code>、<code>/api/system/resources</code>、<code>/api/sessions</code>）跳过路由中间件直调内存状态并保留 Fail-Closed 鉴权，远程模式可无缝切回可选 <code>HttpTransport</code>。
    </td>
    <td width="50%" valign="top">
      <h3>🎨 原生 GPUI Kit 云母界面</h3>
      Windows 11 原生 DWM Mica 云母表面、主题融合无边框 <code>TitleBar</code>、全套 Lucide 图标、<code>uniform_list</code> 虚拟滚动与 <code>Rc&lt;Vec&lt;Row&gt;&gt;</code> 零拷贝；<code>AppView</code> 按域收口为 <strong>10 个状态 Entity + 6 个独立 <code>impl Render</code> 局部重绘子视图</strong>，内置 <code>Ctrl+K</code> 快切、任务筛选、一键复制与报告导出。
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>🗄️ 持久化 SQLite 与全面异步化</h3>
      <code>catalog.db</code>、<code>admin.db</code>、<code>knowledge.db</code> 统一经持久化 <code>SqliteHandle</code> 复用连接（<code>WAL</code> + <code>busy_timeout=5000</code> + <code>foreign_keys=ON</code>）；<code>mcp</code> / <code>skill</code> / <code>assets</code> / <code>queries</code> / <code>auth</code> 阻塞路径全量下沉 <code>spawn_blocking</code>；敏感配置采用纯 Rust <code>fernet</code>（<code>rustcrypto</code>，零 OpenSSL）加密落盘。
    </td>
    <td width="50%" valign="top">
      <h3>🛡️ 确定性护栏与离线可量化</h3>
      SRC 模式下确定性拦截未审批高风险工具并原子写入审批队列；全出站统一共享禁用重定向的 <code>reqwest::Client</code> 连接池；内嵌纯 Rust <code>rcgen</code> 自签 CA 流量录制代理；自带 <code>benchmarks/</code> 纯离线评测基线，零外部网络即可回归延迟与 586 条经验 FTS5 召回率。
    </td>
  </tr>
</table>

---

## 快速上手

### 1. 下载便携包并启动

前往 [**GitHub Releases**](https://github.com/luofengsa/auto-target-range-v2/releases/latest) 下载 `SpiritScout-<version>-windows-x64-rust.zip`（仅含单体 `SpiritScout.exe` 与 `resources/knowledge.db`），解压后直接双击运行，无需安装 Python、Go、Node.js 或任何数据库服务。

### 2. 配置模型供应商

启动后进入左侧 **「模型」** 页面，添加 OpenAI 兼容端点、DeepSeek、OpenRouter、Kimi、Anthropic 原生接口或通过 OAuth 设备流接入。所有密钥均由纯 Rust `fernet` 加密保存在本机 `resources/` 目录，绝不上传至第三方。

### 3. 选择模式并派发任务

在 **「任务」** 页面填写目标与授权范围，按场景选择 **SRC**、**CTF** 或 **智能体竞赛** 模式后创建任务，即可进入任务工作区实时跟踪 DAG 规划、事件流、高风险审批与交付报告。

<details>
<summary><strong>Windows SmartScreen 解除锁定与本机运行目录说明</strong></summary>

#### 解除 SmartScreen 拦截

发布包未附带付费代码签名证书，浏览器下载后会带有 Mark-of-the-Web 标记。若双击时出现安全提示，在 PowerShell 中执行一次解除锁定即可：

```powershell
# 对 ZIP 包解除锁定后再解压
Unblock-File .\SpiritScout-2.3.0-windows-x64-rust.zip

# 或对已解压目录批量解除锁定
Get-ChildItem .\SpiritScout -Recurse | Unblock-File
```

#### 运行时目录说明（均位于本机，已被 `.gitignore` 忽略）

| 路径 | 用途 |
| :--- | :--- |
| `resources/knowledge.db` | 内置权威知识库（586 条经验 + FTS5 索引 + 298 条技能，随包附带） |
| `resources/configs/` | 本机模型清单与系统配置（`models.yaml` / `system.yaml`） |
| `resources/workspace/` | 会话目录、DAG 任务树、审计日志 `audit.jsonl` 与会话流量 `traffic.db` |
| `resources/logs/` | 按 UTC 日期滚动的运行日志 |

</details>

---

## 工作原理与运行模式

主 Agent「灵枢」采用**无固定回合顶限制**的动态 DAG 规划循环，依据任务目标自动召回知识库经验与技能，协调子任务并行执行并在模型侧完成上下文收敛：

```mermaid
flowchart LR
  A["1. 任务入口<br/>目标 · 授权范围 · 运行模式"] --> B["2. 知识召回<br/>FTS5 bm25 Top-5 经验<br/>+ Top-5 技能注入"]
  B --> C["3. 动态 DAG 规划<br/>拓扑调度 · 失败级联跳过<br/>孤儿节点恢复"]
  C --> D{"4. 模式护栏"}
  D -->|SRC 模式| E["确定性审批门禁<br/>高风险工具人工放行"]
  D -->|CTF / 竞赛| F["预授权执行<br/>全程 audit.jsonl 审计"]
  E --> G["5. 报告收敛与沉淀<br/>交付报告 · 流量存证<br/>经验归档复盘"]
  F --> G
```

| 模式 | 典型场景 | 高风险动作策略 | 审计记录 | 无人值守 |
| :--- | :--- | :--- | :---: | :---: |
| **SRC** | 授权资产分析、漏洞复测、渗透报告 | 确定性审批门禁（高风险工具逐次请示人工放行） | `audit.jsonl` | 否 |
| **CTF** | Web、Pwn、逆向、密码、Misc 赛题求解 | 预授权执行，Flag 判定完全由模型完成 | `audit.jsonl` | 可选 |
| **智能体竞赛** | 平台托管、多题并发调度、自动回收 | 预授权执行，按任务生命周期独立隔离 | `audit.jsonl` | 是 |

---

## 架构设计

全系统收敛为单一 Rust Cargo 工作区（Rust Edition 2024 + MSVC 工具链），单进程零端口运行，彻底告别多语言运行时的进程管理与回环通信开销：

```mermaid
flowchart LR
  subgraph DESKTOP["spiritscout-desktop · GPUI Kit 原生桌面端"]
    UI["Win11 Mica / 无边框 TitleBar / 16 页导航<br/>uniform_list 虚拟滚动 · 10 个页面 GPUI Entity"]
  end

  subgraph API["spiritscout-api · 协议传输抽象"]
    TR["ApiTransport trait + SSE 解析器<br/>默认内存直调 / 可选 ureq 远程连接"]
  end

  subgraph SERVER["spiritscout-server · 内嵌 Axum 0.8 后端"]
    IPC["InProcessTransport<br/>热路径直调 + Router::oneshot"]
    ORCH["DAG 编排 · SRC 审批门禁<br/>模型网关 · MCP 1.x 客户端"]
    PX["traffic_proxy<br/>rcgen 自签会话 CA + 有界录制"]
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

### 工作区 Crate 与核心技术栈

| Crate | 核心职责 | 关键依赖与机制 |
| :--- | :--- | :--- |
| **`spiritscout-desktop`** | 唯一原生桌面界面（16 导航页 + 任务工作区）、10 个独立页面 GPUI Entity、后台 SSE 拉流、无界面 `probe` 探针 | `gpui-kit =1.1.0` · Win11 DWM Mica · `uniform_list` · 零 `tokio` 依赖 |
| **`spiritscout-api`** | 统一 `ApiTransport` trait、类型化模型与 CRLF 兼容 `SseParser` | 可选默认 feature `http`（`ureq 3.6` + `native-tls`），支持 `--no-default-features` 零 HTTP 依赖编译 |
| **`spiritscout-server`** | 内嵌 Axum 后端、零回环通道、DAG 调度、模型网关、MCP 客户端、资产收集、流量代理与离线基准测试 | `axum 0.8` · `tokio 1` · `rusqlite 0.32 (bundled+FTS5)` · `reqwest 0.12` · `fernet (rustcrypto)` · `rcgen 0.14` · `sysinfo 0.33` |

---

## 桌面工作台全景

桌面端内置 **4 大分组、16 个常驻页面 + 独立任务工作区**，全套嵌入 Lucide 图标，支持 `Esc` / `F5` / `Ctrl+R` 快捷键与高频事件流 60fps 虚拟滚动：

| 侧栏分组 | 包含页面 | 核心能力 |
| :--- | :--- | :--- |
| **工作空间（5 + 工作区）** | `任务` · `项目` · `资产收集` · `仪表盘` · `自动任务` · `任务工作区` | 任务创建与多模式调度、按项目归集资产与会话、资产任务编排与防公式注入 CSV 导出、实时费用与态势监控、周期定时任务、工作区实时对话/DAG/审批 |
| **智能体与能力（6）** | `编队` · `模型` · `MCP 管理` · `Skill 管理` · `本地工具` · `经验提炼` | 专项子智能体编队视图；OpenAI/Anthropic 供应商 CRUD、DeepSeek/OpenRouter/Kimi 余额查询与 OAuth 设备流；MCP HTTP/stdio 1.x；Skill 预览/全高编辑与安全 ZIP 导出；本机工具探测；586 条经验 FTS5 实时检索、相似归档合并与回滚 |
| **连接与数据（4）** | `资产情报` · `代理池` · `浏览器账号` · `流量` | 空间测绘与企业归属 Provider 管理；代理节点与出口线路编排；Chromium/CDP 浏览器账号隔离与生命周期管理；原生 Rust 流量代理录制、检索与会话 CA 控制 |
| **系统（1）** | `设置` | 中文易读的系统资源实时监控（CPU / 内存 / 进程数 / UTC 采样时间）、后端连接状态、本地路径总览与只读 GitHub Release 更新检查（SemVer 预发布兼容） |

---

## 安全边界与工程保障

| 防护维度 | 实现机制 |
| :--- | :--- |
| **零端口本地通信** | 桌面端默认经 `InProcessTransport` 在进程内完成请求与 SSE 推送，无本地端口监听、无跨进程窃听面、无防火墙弹窗 |
| **确定性审批门禁** | SRC 模式下 `run_command` / `mcp_stdio` / `mcp_http` 等高风险工具触发硬拦截，原子写入待审批队列，入队失败显式告警并记入审计 |
| **纯 Rust 加密与鉴权** | 凭据与配置由 `fernet`（`rustcrypto`，零 OpenSSL）加密；可选管理员模式采用 `scrypt` + HMAC-SHA256 + CSPRNG nonce + 登录失败限流 + 同源 `Origin` 校验 |
| **出站与执行护栏** | 全出站共享禁用自动重定向的 `reqwest::Client` 连接池（防跨源泄漏 API Key），4 MiB 响应体上限；外部命令具备有界管道读取、UTF-8 安全截断与排空超时 |
| **文件与路径安全** | 工作区会话路径经 `api_error::ensure_within_root` 做 `canonicalize` 防软链逃逸；全服务端 HTTP 500 统一脱敏；Skill 相对路径校验与 Zip-Slip 清洗；CSV 防公式注入；原子临时文件写入 |
| **有界流量录制代理** | 原生 Rust `rcgen` 按会话生成临时 CA、32 MiB 请求/响应体流式上限与 SHA-256 校验、CSPRNG 常量时间 `Basic` 鉴权 |

---

## 源码构建与评测

**环境要求**：Windows 10/11、Rust `stable`（`>= 1.88`，Edition 2024，MSVC 工具链）与 Visual Studio C++ 生成工具（仓库已通过 [.cargo/config.toml](.cargo/config.toml) 默认启用 `rust-lld.exe` 加速链接）。

```powershell
# 1. 代码格式、零告警静态检查与全量单元测试（与 CI 门禁完全一致）
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked -- --test-threads=1

# 2. 运行纯离线性能与 FTS5 评测基线（输出 benchmarks/results/latest.json）
.\benchmarks\run-baseline.ps1

# 3. 构建 Windows 单体便携包（-Fast 走 opt-level=1 增量快编，-NoZip 跳过 ZIP 压缩）
.\packaging\build-windows.ps1
.\packaging\build-windows.ps1 -Fast

# 4. 真窗冒烟验证（校验核心原生端点与零 Python 子进程）
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

<details>
<summary><strong>查看仓库目录结构、构建 Profile 与 v2.3.0 实测基线</strong></summary>

#### 仓库结构

```text
spiritscout/
├── Cargo.toml / Cargo.lock      工作区清单（唯一版本来源，当前 2.3.0）与依赖锁定
├── .cargo/config.toml           Windows MSVC 默认 rust-lld.exe 链接器配置
├── crates/
│   ├── spiritscout-api/         ApiTransport 抽象、可选 ureq 客户端与 SSE 解析器
│   ├── spiritscout-desktop/     GPUI Kit 原生桌面端（16 导航页 + 10 个页面 Entity）
│   └── spiritscout-server/      内嵌 Axum 后端（InProcessTransport / SqliteHandle / DAG / MCP / 代理）
├── benchmarks/                  纯离线性能与 FTS5 评测基线（run-baseline.ps1）
├── resources/
│   ├── knowledge.db             权威知识库（586 经验 + FTS5 + 298 技能，入库跟踪）
│   ├── configs/                 本机私有配置（git 忽略）
│   └── logs/ & workspace/       运行时日志与会话工作区（git 忽略）
├── packaging/                   Windows 便携包构建（build-windows.ps1）与冒烟（smoke.ps1）
├── docs/                        纯 Rust 架构与安全设计文档（design/）及应用图标（images/logo.png）
└── .github/                     CI / Release 工作流、DCO 脚本与社区治理文件
```

#### 构建 Profile 策略

| Profile | 适用场景 | 关键参数 |
| :--- | :--- | :--- |
| `release` | 正式发版便携包 | `opt-level = 2` · `lto = "off"` · `codegen-units = 16` · `debug = false` · `strip = "symbols"` · `build-override` `opt-level = 0` |
| `release-fast` | 本地 `-Fast` 快速测试打包 | `opt-level = 1` · `incremental = true` · `codegen-units = 32` |
| `test` / `dev` | 日常开发与单测回归 | `test` `debug = 0`；`dev` `debug = "line-tables-only"`，显著缩短 Windows PDB 写入耗时 |

#### v2.3.0 纯离线基线实测参考

| 指标 | 实测值 | 口径说明 |
| :--- | :--- | :--- |
| `in_process_health_p50_us` / `p95_us` | `2 µs` / `2 µs` | `InProcessTransport` `GET /api/health` 100 次直调 |
| `in_process_resources_avg_ms` | `1.50 ms` | `GET /api/system/resources` 20 次直调平均耗时 |
| `knowledge_experience_count` | `586` 条 | 捆绑 `resources/knowledge.db` 隔离副本实测 |
| `fts5_hits` / `fts5_hit_rate` | `6 / 6`（`1.0`） | FTS5 `bm25` + 中文子串回退检索命中率 |
| `mock_multi_turn_dag_ok` / `tokens` | `true` / `95` | 纯离线 Mock LLM 多轮工具 DAG 与 Token 精确累加 |
| `src_approval_gate_hit_rate` | `1.0` | SRC 高风险工具确定性审批拦截命中率 |
| `cancel_latency_ms` | `69 ms` | 阻塞中 LLM 收到取消信号后的实际中断耗时 |
| `report_export_ok` | `true` | 会话 Markdown 交付报告动态合成与导出校验 |

</details>

---

## CI 与自动化发布

| 工作流 | 触发条件 | 流水线职责 |
| :--- | :--- | :--- |
| [`ci.yml`](.github/workflows/ci.yml) | PR、`main` 推送、手动触发 | 复用预装 Rust 工具链 + 前置 Defender 排除 → 缓存前快速 `fmt` → `rust-cache@v2` → `clippy -D warnings` → `cargo test --no-fail-fast`（PR **~1.5 分钟**）；`main` 推送时额外并行预热 `v3-rust-release` 第三方依赖缓存（精确命中直接跳过） |
| [`windows-release.yml`](.github/workflows/windows-release.yml) | `v*` 标签推送、在 `main` 上手动触发 | `gate`（`fmt` / `clippy` / 单测 / 无头 `probe` 冒烟）与 `build` 并行执行，与 `ci.yml` 保持字节级一致的 `CARGO_*` 环境变量直读 `main` 预热缓存，tag 触发跳过无效缓存回写 → 零拷贝直写 ZIP 与 `SHA256SUMS.txt` 校验 → 自动提取 `CHANGELOG.md` 发布 GitHub Release（预热命中后全程 **~2 分钟**） |

---

## 文档导航与参与贡献

| 文档 | 说明 |
| :--- | :--- |
| [docs/README.md](docs/README.md) | 完整文档总索引（架构总览、安全设计、核心算法、能力边界与演进路线） |
| [CHANGELOG.md](CHANGELOG.md) | 版本演进历史与每次交付的详细变更记录 |
| [benchmarks/README.md](benchmarks/README.md) | 纯离线性能与 FTS5 检索基线口径与对比方法 |
| [packaging/README.md](packaging/README.md) | Windows 打包参数、冒烟验证与 SmartScreen 排障 |
| [AGENTS.md](AGENTS.md) | 仓库架构约束、代码风格与安全红线 |
| [.github/CONTRIBUTING.md](.github/CONTRIBUTING.md) | 贡献指南与 DCO 1.1 签章规范（提交需附带 `git commit -s`） |

## 许可

本项目基于 [Apache License 2.0](LICENSE) 开源发布，版权与第三方声明见 [NOTICE](NOTICE)。

<div align="right">
  <a href="#readme-top">↑ 回到顶部</a>
</div>
