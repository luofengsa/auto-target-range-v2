<!-- SPDX-License-Identifier: Apache-2.0 -->

<div align="center">

<img src="docs/images/logo.png" alt="SpiritScout Logo" width="112" height="112" />

# SpiritScout

**Pure-Rust, all-in-one multi-agent security testing workbench**

GPUI Kit native desktop + in-process Axum backend + unified `resources/knowledge.db` (586 experience insights with FTS5 + 298 skills).  
Zero Python, zero Go, zero Web frontend — portable and ready out of the box.

**[简体中文](README.md) · English**

[![Release](https://img.shields.io/github/v/release/luofengsa/auto-target-range-v2?style=flat-square&color=2563eb&label=release)](https://github.com/luofengsa/auto-target-range-v2/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-edition%202024-orange?style=flat-square)](Cargo.toml)
[![CI](https://github.com/luofengsa/auto-target-range-v2/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/luofengsa/auto-target-range-v2/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-16a34a?style=flat-square)](LICENSE)
[![DCO](https://img.shields.io/badge/DCO-1.1-16a34a?style=flat-square)](DCO)

[Download](#download) · [Architecture](#architecture) · [Modes](#modes) · [Capabilities](#capabilities) · [Build from Source](#build-from-source) · [CI & Releases](#ci--releases) · [Docs](docs/README.md)

</div>

> **Maintenance**: Independently developed; no longer tracks or syncs the original [FLIAZ/SpiritScout](https://github.com/FLIAZ/SpiritScout). See [NOTICE](NOTICE) for copyright attribution.  
> **Authorization**: Use only against authorized targets and competitions. Report security issues privately per [SECURITY.md](.github/SECURITY.md).

---

## Download

Grab `SpiritScout-<version>-windows-x64-rust.zip` from [Releases](https://github.com/luofengsa/auto-target-range-v2/releases/latest) (Windows x64 portable bundle containing `SpiritScout.exe` and `resources/knowledge.db`), extract, and launch directly.

> **Note (Windows SmartScreen prompt)**: Release archives are not signed with a paid code-signing certificate, so Windows adds a Mark-of-the-Web tag on download. If prompted when launching, run once in PowerShell:
>
> ```powershell
> Unblock-File .\SpiritScout-*-windows-x64-rust.zip
> # Or unblock an already-extracted folder
> Get-ChildItem .\SpiritScout -Recurse | Unblock-File
> ```

---

## Architecture

Since `v2.0.0`, the legacy Python backend, Go traffic proxy, Kotlin Compose desktop, and Web frontend have all been replaced by a single Rust workspace:

```mermaid
flowchart LR
  UI["spiritscout-desktop<br/>GPUI Kit Native UI"] --> API["spiritscout-api<br/>Typed HTTP + SSE Client"]
  UI -. In-process Tokio thread .-> SRV["spiritscout-server<br/>Axum Backend (127.0.0.1:0)"]
  API --> SRV
  SRV --> DB["resources/knowledge.db<br/>586 Insights + FTS5 + 298 Skills"]
  SRV --> PX["traffic_proxy<br/>rcgen CA + traffic.db"]
  SRV --> WS["resources/workspace/<br/>WAL SQLite + Atomic Writes"]
```

- **Native desktop polish**: Theme-integrated custom `TitleBar` (native min/max/restore/close controls), full Lucide icon set, pinned sidebar & header, full-height responsive Skill/MCP editors with a read-only full-text preview toggle, Experience detail viewer, live-refreshing localized resource metrics, and a redesigned New Task modal.
- **Single knowledge DB**: All **586 experience insights** (with pre-built SQLite **FTS5** index and sync triggers) and **298 deduplicated skills** live in `resources/knowledge.db` (2.22 MB). Bulk upsert supported via `POST /api/experience/import`.
- **Reliable & encrypted storage**: Unified SQLite `WAL`, `synchronous=NORMAL`, `busy_timeout=5000`, `foreign_keys=ON`; atomic temp-file writes for state files; pure-Rust `fernet` (`rustcrypto`, no OpenSSL) for API keys and secrets.
- **Embedded Windows icon**: Multi-size [icon.ico](crates/spiritscout-desktop/assets/icon.ico) compiled at integer resource ID `1` via `spiritscout.rc` so Explorer, taskbar, Alt-Tab, and window frames stay consistent.

---

## Modes

| Mode | Typical use | High-risk actions | Unattended |
| --- | --- | --- | --- |
| **SRC** | Authorized asset assessment & reports | Approval per action | No |
| **CTF** | Web, Pwn, Reverse, Crypto, Misc | Pre-authorized, audited | Optional |
| **Competition** | Platform-hosted multi-challenge runs | Pre-authorized, audited | Yes |

---

## Capabilities

| Area | Highlights |
| --- | --- |
| **Model gateway & DAG** | OpenAI-compatible multi-turn `tool_calls` and native Anthropic support; DAG runner injects top-5 relevant experiences (FTS5 `bm25` + substring fallback) and top-5 matching skills into agent prompts; no hard turn cap. |
| **Providers & auth** | Provider CRUD, live balance queries (DeepSeek / OpenRouter / Kimi), OAuth device flow, naming chains, and credential auto-resolution for connectivity tests. |
| **MCP / Skills / Experience** | MCP HTTP & stdio 1.x client; Skill full-text reader, full-height editor, safe path checks, and sanitized ZIP export; experience FTS5 search, archive-backed merge/restore, and bulk upsert. |
| **Traffic & browser** | Native Rust recording proxy (32 MiB cap / SHA-256, constant-time `Basic` auth, `rcgen` ephemeral session CA, live `traffic.db` inserts); Chromium/CDP browser account lifecycle management. |
| **Assets & ops** | Asset campaign management, formula-safe CSV export, live SSE event stream, live resource metric refresh, read-only GitHub Release update checks, and local tool scanning. |

---

## Repository Structure

```text
spiritscout/
├── Cargo.toml / Cargo.lock      Workspace root (single version source)
├── crates/
│   ├── spiritscout-api/         Typed sync HTTP client & SSE parser
│   ├── spiritscout-desktop/     GPUI Kit native desktop (16 pages + Workspace)
│   │   ├── assets/              Multi-size icon.ico and icon.png
│   │   └── src/                 views / metrics / shell / theme / nav / stream
│   └── spiritscout-server/      Embedded Axum backend (DAG / gateway / MCP / proxy / FTS5)
├── resources/
│   ├── knowledge.db             Canonical knowledge DB (tracked in Git)
│   ├── configs/                 Local private models.yaml / system.yaml (gitignored)
│   ├── logs/                    Runtime logs (gitignored)
│   └── workspace/               Runtime workspace (gitignored)
├── packaging/                   Windows build (build-windows.ps1) & smoke test (smoke.ps1)
├── docs/                        Design docs (design/), guides (guides/), logo & screenshots (images/)
└── .github/                     CI & Release workflows, DCO script, governance docs
```

---

## Build from Source

Requires Windows 10/11, Rust `stable` (MSVC toolchain), and Visual Studio Build Tools.

```powershell
# 1. Format, lint, and unit tests (matches CI)
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# 2. Build Windows portable zip
.\packaging\build-windows.ps1

# 3. Real-window smoke test (16 core native endpoints, zero Python child processes)
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

---

## CI & Releases

| Workflow | Triggers | Purpose |
| --- | --- | --- |
| [`ci.yml`](.github/workflows/ci.yml) | PRs, pushes to `main`, manual | Fast `fmt` check before cache restore, `clippy -D warnings`, and `cargo test --no-fail-fast` (no duplicate packaging, CI debuginfo disabled) |
| [`windows-release.yml`](.github/workflows/windows-release.yml) | `v*` tag push, manual on `main` | Gate checks + single-exe portable ZIP build + size & SHA256 verification + auto-extracted `CHANGELOG.md` GitHub Release |

All workflows target `actions/checkout@v7` (native Node.js 24 support) with zero deprecation warnings.

---

## Links

- Documentation index: [docs/README.md](docs/README.md)
- Changelog: [CHANGELOG.md](CHANGELOG.md)
- Packaging & troubleshooting: [packaging/README.md](packaging/README.md)
- Agent coding guidelines: [AGENTS.md](AGENTS.md)
- Contributing (with DCO sign-off): [.github/CONTRIBUTING.md](.github/CONTRIBUTING.md)
- Security policy: [.github/SECURITY.md](.github/SECURITY.md)

## License

Released under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE) for copyright and third-party attributions.
