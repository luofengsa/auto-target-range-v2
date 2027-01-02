<!-- SPDX-FileCopyrightText: 2026 luofengsa and contributors -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

<a id="readme-top"></a>

<div align="center">

<br />

<img src="docs/images/logo.png" alt="SpiritScout Logo" width="116" height="116" />

<h1>SpiritScout · 灵枢</h1>

<p><strong>Pure-Rust, all-in-one multi-agent security testing workbench</strong></p>

<p>
  GPUI Kit native desktop · Zero-loopback <code>InProcessTransport</code> Axum backend · Unified FTS5 knowledge base<br />
  <sub>Windows 11 native Mica UI · Zero local port binding · Zero external runtimes · Single portable executable</sub>
</p>

<p>
  <a href="README.md">简体中文</a> · <strong>English</strong>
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
  <a href="#quick-start">Quick Start</a> ·
  <a href="#how-it-works--modes">How It Works</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#workbench-panorama">Workbench</a> ·
  <a href="#security--engineering-guarantees">Security</a> ·
  <a href="#build--benchmarks">Build &amp; Benchmarks</a> ·
  <a href="docs/README.md">Docs</a>
</p>

</div>

---

<div align="center">

| ⚡ In-Process Latency | 🚀 Zero-Port Startup | 📚 Unified Knowledge DB | 📦 Portable Archive | ✅ Quality Gate |
| :---: | :---: | :---: | :---: | :---: |
| **`2 µs`** | **`0.35 s`** | **`586` Insights + `298` Skills** | **`14.66 MiB`** | **`93 / 93` Passing** |
| `InProcessTransport` p50 / p95 | Zero loopback · No firewall prompt | Single `knowledge.db` + FTS5 | Single `SpiritScout.exe` ZIP | `fmt` + `clippy -D` + bench |

</div>

> [!IMPORTANT]
> **Authorization & Compliance**: Use SpiritScout strictly against explicitly authorized targets, self-owned labs, and legitimate competitions. Never test unauthorized assets. Report vulnerabilities in SpiritScout privately per [SECURITY.md](.github/SECURITY.md).

---

## Highlights

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>⚡ Zero-Loopback In-Process Transport</h3>
      Local desktop sessions dispatch requests and SSE streams directly in memory via <code>InProcessTransport</code> — <strong>zero TCP ports, zero loopback overhead, zero Windows Firewall prompts</strong>. Hot read endpoints (<code>/api/health</code>, <code>/api/system/resources</code>, <code>/api/sessions</code>) bypass router middleware while preserving Fail-Closed auth; remote mode switches seamlessly to optional <code>HttpTransport</code>.
    </td>
    <td width="50%" valign="top">
      <h3>🎨 Native GPUI Kit &amp; Mica UI</h3>
      Windows 11 DWM Mica surfaces, theme-integrated borderless <code>TitleBar</code>, embedded Lucide icon set, <code>uniform_list</code> virtualization with zero-copy <code>Rc&lt;Vec&lt;Row&gt;&gt;</code>; <code>AppView</code> domain state consolidated into <strong>10 GPUI Entities + 6 independent <code>impl Render</code> page sub-views</strong>, with <code>Ctrl+K</code> quick switch, session filtering, clipboard copy &amp; Markdown report export.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>🗄️ Persistent SQLite &amp; Async Offload</h3>
      <code>catalog.db</code>, <code>admin.db</code>, and <code>knowledge.db</code> reuse connections via persistent <code>SqliteHandle</code> (<code>WAL</code> + <code>busy_timeout=5000</code> + <code>foreign_keys=ON</code>); blocking paths across <code>mcp</code> / <code>skill</code> / <code>assets</code> / <code>queries</code> / <code>auth</code> run on <code>spawn_blocking</code>; secrets are encrypted with pure-Rust <code>fernet</code> (<code>rustcrypto</code>, zero OpenSSL).
    </td>
    <td width="50%" valign="top">
      <h3>🛡️ Deterministic Guardrails &amp; Benchmarks</h3>
      SRC mode enforces an approval gate on high-risk tools with atomic persistence; all outbound HTTP shares a redirect-disabled <code>reqwest::Client</code> pool; built-in pure-Rust <code>rcgen</code> ephemeral CA proxy records session traffic; <code>benchmarks/</code> verifies latency and 586-insight FTS5 recall completely offline.
    </td>
  </tr>
</table>

---

## Quick Start

### 1. Download & Launch

Download `SpiritScout-<version>-windows-x64-rust.zip` from [**GitHub Releases**](https://github.com/luofengsa/auto-target-range-v2/releases/latest) (portable bundle containing `SpiritScout.exe` and `resources/knowledge.db`), extract, and double-click — no Python, Go, Node.js, or database server required.

### 2. Configure a Model Provider

Open the **Models** view in the sidebar to configure an OpenAI-compatible endpoint, DeepSeek, OpenRouter, Kimi, native Anthropic provider, or OAuth device flow. Credentials are encrypted locally under `resources/` using pure-Rust `fernet` and never leave your machine.

### 3. Pick a Mode & Launch a Task

Create a session in **Tasks** with your authorized scope, pick **SRC**, **CTF**, or **Competition**, and monitor real-time DAG planning, SSE events, approval gates, and final deliverables in the Task Workspace.

<details>
<summary><strong>Windows SmartScreen Unblocking &amp; Local Runtime Paths</strong></summary>

#### Unblocking SmartScreen

Release archives are not signed with a paid code-signing certificate, so Windows adds a Mark-of-the-Web tag on browser download. Run once in PowerShell if prompted:

```powershell
# Unblock the archive before extracting
Unblock-File .\SpiritScout-2.3.0-windows-x64-rust.zip

# Or unblock an already-extracted folder
Get-ChildItem .\SpiritScout -Recurse | Unblock-File
```

#### Local Runtime Directories (Gitignored)

| Path | Purpose |
| :--- | :--- |
| `resources/knowledge.db` | Bundled canonical knowledge DB (586 insights + FTS5 index + 298 skills) |
| `resources/configs/` | Local model manifest and system settings (`models.yaml` / `system.yaml`) |
| `resources/workspace/` | Session state, DAG task trees, `audit.jsonl`, and per-session `traffic.db` |
| `resources/logs/` | UTC-rotated runtime logs |

</details>

---

## How It Works & Modes

SpiritScout's primary agent orchestrates an **uncapped dynamic DAG loop**, automatically retrieving relevant knowledge-base insights and skills before dispatching specialized sub-tasks:

```mermaid
flowchart LR
  A["1. Task Entry<br/>Target · Scope · Mode"] --> B["2. Knowledge Recall<br/>FTS5 bm25 Top-5 Insights<br/>+ Top-5 Skills"]
  B --> C["3. Dynamic DAG Runner<br/>Topological Dispatch · Cascade Skip<br/>Orphan Recovery"]
  C --> D{"4. Mode Guardrail"}
  D -->|SRC Mode| E["Deterministic Approval Gate<br/>Human Sign-Off per High-Risk Tool"]
  D -->|CTF / Competition| F["Pre-Authorized Execution<br/>Full audit.jsonl Trail"]
  E --> G["5. Converge & Retain<br/>Deliverables · Traffic Evidence<br/>Experience Distillation"]
  F --> G
```

| Mode | Typical Use | High-Risk Tool Policy | Audit Trail | Unattended |
| :--- | :--- | :--- | :---: | :---: |
| **SRC** | Authorized asset assessment, verification & reporting | Deterministic approval gate per high-risk tool | `audit.jsonl` | No |
| **CTF** | Web, Pwn, Reverse, Crypto, Misc challenges | Pre-authorized; Flag submission decided by model | `audit.jsonl` | Optional |
| **Competition** | Platform-hosted multi-challenge orchestration | Pre-authorized with isolated session lifecycles | `audit.jsonl` | Yes |

---

## Architecture

The entire system compiles from a single Rust Cargo workspace (Rust Edition 2024 + MSVC toolchain) and runs inside one port-free native process:

```mermaid
flowchart LR
  subgraph DESKTOP["spiritscout-desktop · GPUI Kit Native UI"]
    UI["Win11 Mica / Custom TitleBar / 16 Nav Pages<br/>uniform_list Virtualization · 10 Page GPUI Entities"]
  end

  subgraph API["spiritscout-api · Transport Layer"]
    TR["ApiTransport trait + SSE Parser<br/>In-Process Direct / Optional ureq Remote"]
  end

  subgraph SERVER["spiritscout-server · Embedded Axum 0.8 Backend"]
    IPC["InProcessTransport<br/>Fast-Path Dispatch + Router::oneshot"]
    ORCH["DAG Runner · SRC Approval Gate<br/>Model Gateway · MCP 1.x Client"]
    PX["traffic_proxy<br/>rcgen Ephemeral CA + Bounded Capture"]
  end

  subgraph STORE["resources/ · Persistent Storage & KB"]
    KB[("knowledge.db<br/>586 Insights + FTS5 + 298 Skills")]
    DB[("catalog.db / admin.db / workspace<br/>SqliteHandle + Fernet Crypto")]
  end

  UI --> TR --> IPC --> ORCH
  IPC --> PX
  ORCH --> KB
  ORCH --> DB
  PX --> DB
```

### Workspace Crates & Tech Stack

| Crate | Responsibility | Core Dependencies & Design |
| :--- | :--- | :--- |
| **`spiritscout-desktop`** | Native desktop workbench (16 sidebar pages + Task Workspace), 10 domain GPUI Entities, background SSE worker, headless `probe` | `gpui-kit =1.1.0` · Win11 DWM Mica · `uniform_list` · zero direct `tokio` dependency |
| **`spiritscout-api`** | Unified `ApiTransport` trait, typed models, and CRLF-tolerant `SseParser` | Optional default feature `http` (`ureq 3.6` + `native-tls`); builds cleanly with `--no-default-features` |
| **`spiritscout-server`** | Embedded Axum backend, zero-loopback transport, DAG runner, model gateway, MCP client, asset collector, traffic proxy, offline benchmarks | `axum 0.8` · `tokio 1` · `rusqlite 0.32 (bundled+FTS5)` · `reqwest 0.12` · `fernet (rustcrypto)` · `rcgen 0.14` · `sysinfo 0.33` |

---

## Workbench Panorama

The desktop app organizes **16 sidebar pages across 4 navigation groups plus a dedicated Task Workspace**, with embedded Lucide icons, `Esc` / `F5` / `Ctrl+R` shortcuts, and 60fps virtualized event streams:

| Group | Pages | Capabilities |
| :--- | :--- | :--- |
| **Workspace (5 + Workspace)** | `Tasks` · `Projects` · `Assets` · `Dashboard` · `Schedules` · `Task Workspace` | Multi-mode session dispatch, project-scoped assets & findings, campaign orchestration with formula-safe CSV export, live cost & resource telemetry, recurring schedules, interactive DAG & approval workspace |
| **Agents & Capabilities (6)** | `Agents` · `Models` · `MCP` · `Skills` · `Local Tools` · `Experience` | Specialized sub-agent roster; OpenAI/Anthropic provider CRUD, live balance queries (DeepSeek / OpenRouter / Kimi) & OAuth device flow; MCP HTTP/stdio 1.x; Skill preview/editor & sanitized ZIP export; local tool probing; 586-insight FTS5 search, similarity merge & rollback |
| **Connections & Data (4)** | `Intelligence` · `Proxies` · `Browser Accounts` · `Traffic` | Recon & attribution providers; proxy pool & egress routing; Chromium/CDP profile isolation & lifecycle control; native Rust traffic recording proxy, inspection & session CA controls |
| **System (1)** | `Settings` | Human-readable system resource metrics (CPU / RAM / process count / UTC timestamp), backend status, local paths & read-only SemVer-aware GitHub Release update checker |

---

## Security & Engineering Guarantees

| Area | Mechanism |
| :--- | :--- |
| **Port-Free Local IPC** | Desktop communicates with the embedded server in memory via `InProcessTransport` by default — zero local TCP sockets, zero loopback exposure, zero firewall prompts |
| **Deterministic SRC Gate** | High-risk tools (`run_command`, `mcp_stdio`, `mcp_http`) pause deterministically in SRC mode with atomic approval queue persistence and explicit failure auditing |
| **Pure-Rust Crypto & Auth** | Config secrets encrypted via `fernet` (`rustcrypto`, zero OpenSSL); optional admin auth uses `scrypt`, HMAC-SHA256, CSPRNG nonces, login rate limiting & same-origin checks |
| **Outbound & Exec Limits** | Shared redirect-disabled `reqwest::Client` pool prevents cross-origin API key leaks; 4 MiB response body cap; bounded subprocess pipes with UTF-8 safe truncation and drain timeouts |
| **File, Path & Error Hygiene** | `canonicalize`-anchored workspace boundaries (`api_error::ensure_within_root`) block symlink escapes; sanitized HTTP 500 responses (`api_error::internal_error`); strict Skill path & Zip-Slip checks; CSV formula neutralization; atomic temp-file writes |
| **Bounded Traffic Proxy** | Ephemeral per-session CA via `rcgen`, 32 MiB streaming capture cap with SHA-256 hashing, and constant-time CSPRNG `Basic` authentication |

---

## Build & Benchmarks

**Prerequisites**: Windows 10/11, Rust `stable` (`>= 1.88`, Edition 2024, MSVC toolchain), and Visual Studio C++ Build Tools ([.cargo/config.toml](.cargo/config.toml) enables `rust-lld.exe` automatically).

```powershell
# 1. Format, zero-warning lint, and full test suite (matches CI)
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked -- --test-threads=1

# 2. Run pure-offline performance & FTS5 baseline (writes benchmarks/results/latest.json)
.\benchmarks\run-baseline.ps1

# 3. Build Windows portable archive (-Fast uses opt-level=1 incremental; -NoZip skips ZIP)
.\packaging\build-windows.ps1
.\packaging\build-windows.ps1 -Fast

# 4. Real-window smoke test (core native endpoints + zero Python child processes)
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

<details>
<summary><strong>Repository Structure, Build Profiles &amp; v2.3.0 Offline Baseline</strong></summary>

#### Repository Layout

```text
spiritscout/
├── Cargo.toml / Cargo.lock      Workspace root (single version source, currently 2.3.0)
├── .cargo/config.toml           Windows MSVC rust-lld.exe linker config
├── crates/
│   ├── spiritscout-api/         ApiTransport trait, optional ureq client & SSE parser
│   ├── spiritscout-desktop/     GPUI Kit native desktop (16 nav pages + 10 page entities)
│   └── spiritscout-server/      Embedded Axum backend (InProcessTransport / SqliteHandle / DAG / MCP / proxy)
├── benchmarks/                  Pure-offline performance & FTS5 baseline suite (run-baseline.ps1)
├── resources/
│   ├── knowledge.db             Canonical knowledge DB (586 insights + FTS5 + 298 skills, tracked)
│   ├── configs/                 Local private config (gitignored)
│   └── logs/ & workspace/       Runtime logs & session workspaces (gitignored)
├── packaging/                   Windows build (build-windows.ps1) & smoke test (smoke.ps1)
├── docs/                        Pure-Rust architecture & security docs (design/) and app logo (images/logo.png)
└── .github/                     CI & Release workflows, DCO script, governance docs
```

#### Build Profile Strategy

| Profile | Target Use | Key Settings |
| :--- | :--- | :--- |
| `release` | Official portable releases | `opt-level = 2` · `lto = "off"` · `codegen-units = 16` · `debug = false` · `strip = "symbols"` · `build-override` `opt-level = 0` |
| `release-fast` | Fast local `-Fast` test builds | `opt-level = 1` · `incremental = true` · `codegen-units = 32` |
| `test` / `dev` | Daily development & test runs | `test` `debug = 0`; `dev` `debug = "line-tables-only"` for faster Windows PDB writes |

#### v2.3.0 Offline Baseline Reference

| Metric | Measured | Methodology |
| :--- | :--- | :--- |
| `in_process_health_p50_us` / `p95_us` | `2 µs` / `2 µs` | `InProcessTransport` `GET /api/health` × 100 |
| `in_process_resources_avg_ms` | `1.50 ms` | `GET /api/system/resources` × 20 average |
| `knowledge_experience_count` | `586` | Isolated copy of bundled `resources/knowledge.db` |
| `fts5_hits` / `fts5_hit_rate` | `6 / 6` (`1.0`) | FTS5 `bm25` + CJK substring fallback hit rate |
| `mock_multi_turn_dag_ok` / `tokens` | `true` / `95` | Pure-offline Mock LLM multi-turn tool DAG & exact token accounting |
| `src_approval_gate_hit_rate` | `1.0` | Deterministic SRC high-risk tool approval interception |
| `cancel_latency_ms` | `69 ms` | Cooperative cancellation abort latency for stalled LLM calls |
| `report_export_ok` | `true` | Dynamic session Markdown report synthesis & export check |

</details>

---

## CI & Releases

| Trigger (Unified [`ci.yml`](.github/workflows/ci.yml)) | Jobs & Responsibilities |
| :--- | :--- |
| PRs / default manual dispatch | `check`: pre-installed Rust toolchain + pre-cache Defender exclusions → fast `fmt` check → `rust-cache@v2` → `clippy -D warnings` → `cargo test --no-fail-fast` → headless `probe` smoke (**`2m 24s`** warm measured) |
| Push to `main` | Runs `check` and `release-cache` in parallel (warms `v3-rust-release` dependency cache on `main`; skipped on exact hit in **`43s`** measured) |
| `v*` tag push / manual release on `main` | Runs single-job `release` only (skips redundant gate, hits `main`'s warm cache, skips dead tag uploads via `save-if`) → desktop-only build (`81s` compile + ZIP) + `SHA256SUMS.txt` verification → single-step GitHub Release from `CHANGELOG.md` (**`2m 22s`** end-to-end measured, **4.4×** faster than `10m 28s`) |

---

## Documentation & Contributing

| Resource | Description |
| :--- | :--- |
| [docs/README.md](docs/README.md) | Full documentation index (architecture, security design, algorithms, maturity & roadmap) |
| [CHANGELOG.md](CHANGELOG.md) | Detailed release history |
| [benchmarks/README.md](benchmarks/README.md) | Offline performance & FTS5 benchmark methodology |
| [packaging/README.md](packaging/README.md) | Windows packaging flags, smoke testing & SmartScreen troubleshooting |
| [AGENTS.md](AGENTS.md) | Engineering conventions, architecture constraints & safety rules |
| [.github/CONTRIBUTING.md](.github/CONTRIBUTING.md) | Contributing guide and DCO 1.1 sign-off (`git commit -s`) |

## License

Released under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE) for copyright and third-party attributions.

<div align="right">
  <a href="#readme-top">↑ Back to top</a>
</div>
