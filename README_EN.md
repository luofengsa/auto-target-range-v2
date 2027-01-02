<!-- SPDX-FileCopyrightText: 2026 luofengsa and contributors -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

<div align="center">

<br />

<img src="docs/images/logo.png" alt="SpiritScout Logo" width="112" height="112" />

<h1>SpiritScout · 灵枢</h1>

<p><strong>Pure-Rust, all-in-one multi-agent security testing workbench</strong></p>

<p>
  GPUI Kit native desktop · Zero-loopback <code>InProcessTransport</code> Axum backend · Unified FTS5 knowledge base<br />
  <sub>Zero Python · Zero Go · Zero Web frontend · Zero local port binding · Single portable executable</sub>
</p>

<p>
  <a href="README.md">简体中文</a> · <strong>English</strong>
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
  <a href="#quick-start">Quick Start</a> ·
  <a href="#architecture-highlights">Architecture</a> ·
  <a href="#modes">Modes</a> ·
  <a href="#capabilities">Capabilities</a> ·
  <a href="#build--benchmarks">Build &amp; Benchmarks</a> ·
  <a href="docs/README.md">Docs</a>
</p>

</div>

---

<div align="center">

| ⚡ In-Process Latency | 🚀 Zero-Port Startup | 📚 Unified Knowledge DB | 📦 Portable Archive | ✅ Quality Gate |
| :---: | :---: | :---: | :---: | :---: |
| **`2 µs`** | **`0.35 s`** | **`586` Insights + `298` Skills** | **`14.66 MiB`** | **`88 / 88` Passing** |
| `InProcessTransport` p50 / p95 | Zero loopback · No firewall prompt | Single `knowledge.db` + FTS5 | Single `SpiritScout.exe` ZIP | `fmt` + `clippy -D` + bench |

</div>

> [!IMPORTANT]
> **Authorization**: Use only against explicitly authorized targets, self-owned labs, and competitions. Report vulnerabilities in SpiritScout privately per [SECURITY.md](.github/SECURITY.md).  
> **Maintenance**: Independently evolved; no longer tracks or syncs [FLIAZ/SpiritScout](https://github.com/FLIAZ/SpiritScout). See [NOTICE](NOTICE) for copyright and third-party attributions.

---

## Quick Start

Download `SpiritScout-<version>-windows-x64-rust.zip` from [**GitHub Releases**](https://github.com/luofengsa/auto-target-range-v2/releases/latest) (portable bundle containing `SpiritScout.exe` and `resources/knowledge.db`), extract, and launch directly — no Python, Node.js, or external database required.

<details>
<summary><strong>Unblocking Windows SmartScreen (Mark-of-the-Web)</strong></summary>

Release archives are not signed with a paid code-signing certificate, so Windows adds a Mark-of-the-Web tag on browser download. Run once in PowerShell if prompted:

```powershell
# Unblock the archive before extracting
Unblock-File .\SpiritScout-2.2.0-windows-x64-rust.zip

# Or unblock an already-extracted folder
Get-ChildItem .\SpiritScout -Recurse | Unblock-File
```

</details>

---

## Architecture Highlights

Since the pure-Rust migration (`v2.0.0`) and `v2.2.0`'s zero-loopback transport & desktop entity consolidation, the entire stack compiles from a single Cargo workspace and runs in one port-free process:

```mermaid
flowchart LR
  subgraph DESKTOP["spiritscout-desktop · GPUI Kit Native UI"]
    UI["Mica Window / 16 Pages / uniform_list Virtualization<br/>10 Domain-Scoped GPUI Entities"]
  end

  subgraph API["spiritscout-api · Transport Layer"]
    TR["ApiTransport trait<br/>In-Process Direct / Optional ureq Remote"]
  end

  subgraph SERVER["spiritscout-server · Embedded Axum Backend"]
    IPC["InProcessTransport<br/>Fast-Path Dispatch + Router::oneshot"]
    ORCH["DAG Runner · SRC Approval Gate · MCP / Gateway"]
    PX["traffic_proxy · rcgen Ephemeral CA"]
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

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>⚡ Zero-Loopback In-Process Transport</h3>
      Local desktop sessions dispatch requests and SSE streams directly in memory via <code>InProcessTransport</code> — <strong>zero TCP ports, zero loopback overhead, zero Windows Firewall prompts</strong>. Hot read endpoints (<code>/api/health</code>, <code>/api/system/resources</code>, <code>/api/sessions</code>) bypass router middleware directly while preserving Fail-Closed auth; remote mode seamlessly switches to optional <code>HttpTransport</code>.
    </td>
    <td width="50%" valign="top">
      <h3>🎨 Native GPUI Kit &amp; Mica Polish</h3>
      Windows 11 DWM Mica surfaces, theme-integrated borderless <code>TitleBar</code>, full Lucide icon set, <code>uniform_list</code> virtualization with zero-copy <code>Rc&lt;Vec&lt;Row&gt;&gt;</code>; 77 domain fields refactored out of <code>AppView</code> into <strong>10 independent GPUI Entities</strong>, plus full-height Skill/MCP editors and Experience viewer modals.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>🗄️ Persistent SQLite &amp; Async Offload</h3>
      <code>catalog.db</code>, <code>admin.db</code>, and <code>knowledge.db</code> share persistent <code>SqliteHandle</code> connections (<code>WAL</code> + <code>busy_timeout=5000</code> + <code>foreign_keys=ON</code>); blocking DB and crypto handlers across <code>mcp</code> / <code>skill</code> / <code>assets</code> / <code>queries</code> / <code>auth</code> run on <code>spawn_blocking</code>; secrets use pure-Rust <code>fernet</code> (<code>rustcrypto</code>, zero OpenSSL).
    </td>
    <td width="50%" valign="top">
      <h3>🛡️ Deterministic Guardrails &amp; Benchmarks</h3>
      SRC mode enforces an approval gate on high-risk tools with atomic persistence; all outbound HTTP calls share a redirect-disabled <code>reqwest::Client</code> pool; built-in <code>benchmarks/</code> suite measures in-process latency and FTS5 recall offline with zero paid API calls.
    </td>
  </tr>
</table>

---

## Modes

| Mode | Typical Use | High-Risk Actions | Unattended |
| :--- | :--- | :--- | :---: |
| **SRC** | Authorized asset assessment, verification & reporting | Deterministic approval gate per action | No |
| **CTF** | Web, Pwn, Reverse, Crypto, Misc challenges | Pre-authorized + full `audit.jsonl` trail | Optional |
| **Competition** | Platform-hosted multi-challenge orchestration | Pre-authorized + full `audit.jsonl` trail | Yes |

---

## Capabilities

| Area | Highlights |
| :--- | :--- |
| **Model Gateway & DAG** | OpenAI-compatible multi-turn `tool_calls` and native Anthropic support; no hard turn cap; DAG runner with `propagate_blocked` cascade and orphan recovery injects top-5 experiences (FTS5 `bm25` + substring fallback) and top-5 skills into prompts. |
| **Providers & Auth** | Provider CRUD, live balance queries (DeepSeek / OpenRouter / Kimi), OAuth device flow, naming chains, shared redirect-disabled outbound pool, and domain-matched credential auto-resolution. |
| **MCP · Skills · Experience** | MCP HTTP & stdio 1.x client (4 MiB cap); Skill read-only preview / full-height editor, safe path validation, and sanitized ZIP export; FTS5 search, archive-backed merge/restore, and bulk upsert. |
| **Traffic & Browser** | Native Rust recording proxy (`rcgen` session CA, 32 MiB bounded streaming + SHA-256, constant-time CSPRNG `Basic` auth, live `traffic.db`); Chromium/CDP browser profile isolation and lifecycle management. |
| **Assets & Operations** | Asset campaign orchestration, formula-safe CSV export, live SSE status streams, live resource metrics, read-only GitHub Release update checks (SemVer prerelease-aware), and local tool scanning. |

---

## Build & Benchmarks

Requires Windows 10/11, Rust `stable` (edition 2024, `rust-version = "1.88"`, MSVC toolchain), and Visual Studio C++ Build Tools (`.cargo/config.toml` enables `rust-lld.exe` automatically).

```powershell
# 1. Format, lint, and full test suite (matches CI)
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked -- --test-threads=1

# 2. Run pure-offline performance & FTS5 baseline (writes benchmarks/results/latest.json)
.\benchmarks\run-baseline.ps1

# 3. Build Windows portable archive (-Fast uses opt-level=1 incremental; -NoZip skips compression)
.\packaging\build-windows.ps1
.\packaging\build-windows.ps1 -Fast

# 4. Real-window smoke test (core native endpoints + zero Python child processes)
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

<details>
<summary><strong>Repository Structure &amp; v2.2.0 Offline Baseline Metrics</strong></summary>

#### Repository Layout

```text
spiritscout/
├── Cargo.toml / Cargo.lock      Workspace root (single version source, currently 2.2.0)
├── .cargo/config.toml           Windows MSVC rust-lld.exe linker config
├── crates/
│   ├── spiritscout-api/         ApiTransport trait, optional ureq client & SSE parser
│   ├── spiritscout-desktop/     GPUI Kit native desktop (16 pages + 10 page entities)
│   └── spiritscout-server/      Embedded Axum backend (InProcessTransport / SqliteHandle / DAG / MCP / proxy)
├── benchmarks/                  Pure-offline performance & FTS5 baseline suite (run-baseline.ps1)
├── resources/
│   ├── knowledge.db             Canonical knowledge DB (586 insights + FTS5 + 298 skills, tracked)
│   ├── configs/                 Local private models.yaml / system.yaml (gitignored)
│   ├── logs/ & workspace/       Runtime logs & session workspaces (gitignored)
├── packaging/                   Windows build (build-windows.ps1) & smoke test (smoke.ps1)
├── docs/                        Design docs (design/), guides (guides/), logo & screenshots (images/)
└── .github/                     CI & Release workflows, DCO script, governance docs
```

#### v2.2.0 Offline Baseline Reference

| Metric | Measured | Notes |
| :--- | :--- | :--- |
| `in_process_health_p50_us` / `p95_us` | `2 µs` / `2 µs` | `InProcessTransport` `GET /api/health` × 100 |
| `in_process_resources_avg_ms` | `1.98 ms` | `GET /api/system/resources` × 20 average |
| `knowledge_experience_count` | `586` | Measured on copied bundled `resources/knowledge.db` |
| `fts5_hits` / `fts5_hit_rate` | `6 / 6` (`1.0`) | FTS5 + CJK substring fallback hit rate |
| `probe` zero-port startup | `0.35 s` | `in-process://spiritscout` ready & probed |

</details>

---

## CI & Releases

| Workflow | Triggers | Purpose |
| :--- | :--- | :--- |
| [`ci.yml`](.github/workflows/ci.yml) | PRs, pushes to `main`, manual | Fast `fmt` check before cache → `rust-cache@v2` → `clippy -D warnings` → `cargo test --no-fail-fast` (~**1.5–3 min**) |
| [`windows-release.yml`](.github/workflows/windows-release.yml) | `v*` tag push, manual on `main` | Parallel `gate` + `build` → desktop-only binary + zero-copy direct ZIP + integrity & SHA256 checks → auto-extracted `CHANGELOG.md` GitHub Release |

---

## Documentation & Community

| Resource | Description |
| :--- | :--- |
| [docs/README.md](docs/README.md) | Full documentation index (architecture, security boundaries, algorithms, guides) |
| [CHANGELOG.md](CHANGELOG.md) | Detailed release history |
| [benchmarks/README.md](benchmarks/README.md) | Offline performance & FTS5 benchmark methodology |
| [packaging/README.md](packaging/README.md) | Windows packaging, `-Fast`/`-NoZip` flags, and SmartScreen guide |
| [AGENTS.md](AGENTS.md) | Engineering conventions, architecture constraints, and safety rules |
| [.github/CONTRIBUTING.md](.github/CONTRIBUTING.md) | Contributing guide and DCO 1.1 sign-off (`git commit -s`) |

## License

Released under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE) for copyright and third-party attributions.
