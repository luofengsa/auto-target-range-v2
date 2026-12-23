<!-- SPDX-License-Identifier: Apache-2.0 -->

<div align="center">

<img src="docs/images/logo.png" alt="SpiritScout Logo" width="112" height="112" />

# SpiritScout

**Pure-Rust, all-in-one multi-agent security testing workbench**

GPUI Kit native desktop + embedded Axum backend + unified `resources/knowledge.db` (586 experience insights with FTS5 + 298 skills).
Zero Python, zero Go, zero Web frontend — ready out of the box.

**[简体中文](README.md) · English**

[![Version](https://img.shields.io/badge/version-v2.0.1-2563eb?style=flat-square)](CHANGELOG.md) [![Rust](https://img.shields.io/badge/Rust-edition%202024-orange?style=flat-square)](Cargo.toml) [![CI](https://github.com/luofengsa/auto-target-range-v2/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/luofengsa/auto-target-range-v2/actions/workflows/ci.yml) [![License](https://img.shields.io/badge/license-Apache--2.0-16a34a?style=flat-square)](LICENSE) [![DCO](https://img.shields.io/badge/DCO-1.1-16a34a?style=flat-square)](DCO)

[Quick Start](#quick-start) · [Structure](#repository-structure) · [Modes](#modes) · [Capabilities](#capabilities) · [Docs](docs/README.md) · [Changelog](CHANGELOG.md)

</div>

> **Maintenance**: Independently developed; no longer tracks or syncs the original [FLIAZ/SpiritScout](https://github.com/FLIAZ/SpiritScout). See [NOTICE](NOTICE) for copyright attribution.
>
> **Authorization**: Use only against authorized targets and competitions. Report security issues privately per [SECURITY.md](.github/SECURITY.md).

## 2.0.0 Pure-Rust Architecture

Starting from `v2.0.0`, the legacy Python backend, Go traffic proxy, Kotlin Compose desktop, and Web frontend have all been removed:

- **Single binary**: `spiritscout-desktop` launches `spiritscout-server` in-process on a background Tokio thread (`127.0.0.1:0`), with zero external child processes.
- **Single knowledge DB**: All **586 experience insights** (with pre-built SQLite **FTS5** index and sync triggers) and **298 deduplicated skills** live in `resources/knowledge.db` (2.22 MB). Supports bulk upsert via `POST /api/experience/import`.
- **Reliable storage**: Unified SQLite `WAL` / `synchronous=NORMAL` / `busy_timeout=5000` / `foreign_keys=ON`, plus atomic temp-file writes for `session.json` and `tasks.json`.
- **Native Windows polish**: App icon embedded from `crates/spiritscout-desktop/assets/icon.ico`; secrets encrypted with pure-Rust `fernet` (`rustcrypto`, no OpenSSL).

## Repository Structure

```text
.
├── Cargo.toml / Cargo.lock      Workspace root (single version source: 2.0.1)
├── crates/
│   ├── spiritscout-api/         Typed sync HTTP client & SSE parser
│   ├── spiritscout-desktop/     GPUI Kit native desktop (16 pages + Workspace + icon)
│   └── spiritscout-server/      Embedded Axum backend (DAG / gateway / MCP / proxy / FTS5)
├── resources/
│   ├── knowledge.db             Canonical knowledge DB (tracked in Git)
│   ├── configs/                 Local private models.yaml / system.yaml (gitignored)
│   ├── logs/                    Runtime logs (gitignored)
│   └── workspace/               Runtime workspace (gitignored)
├── packaging/                   Windows build (build-windows.ps1) & smoke test (smoke.ps1)
├── docs/                        Design docs (design/), guides (guides/), screenshots (images/)
└── .github/                     CI & Release workflows, DCO script, governance docs
```

## Quick Start

Requires Rust (stable, MSVC toolchain on Windows) and Visual Studio Build Tools.

```powershell
# Format, lint, and test
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# Build Windows portable zip (dist\windows\desktop-rust\SpiritScout-2.0.1-windows-x64-rust.zip)
.\packaging\build-windows.ps1

# Real-window smoke test (16 core endpoints, zero Python child processes)
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

## Modes

| Mode | Typical use | High-risk actions | Unattended |
| --- | --- | --- | --- |
| **SRC** | Authorized asset assessment & reports | Approval per action | No |
| **CTF** | Web, Pwn, Reverse, Crypto, Misc | Pre-authorized, audited | Optional |
| **Competition** | Platform-hosted multi-challenge runs | Pre-authorized, audited | Yes |

## Capabilities

- **Model gateway & DAG**: OpenAI-compatible multi-turn `tool_calls` and native Anthropic support; DAG runner injects top-5 relevant experiences (FTS5 `bm25` + substring fallback) and top-5 matching skills into agent prompts.
- **Providers & auth**: Provider CRUD, live balance queries (DeepSeek / OpenRouter / Kimi), OAuth device flow, naming chains, and credential auto-resolution for model tests.
- **MCP / Skills / Experience**: MCP HTTP & stdio 1.x client; Skill editing with safe path checks and sanitized ZIP export; experience FTS5 search, archive-backed merge/restore, and bulk upsert (`POST /api/experience/import`).
- **Traffic & browser**: Native Rust recording proxy (32 MiB cap/SHA-256, constant-time `Basic` auth, `rcgen` ephemeral session CA, live `traffic.db` inserts); Chromium/CDP browser account lifecycle management.
- **Assets & ops**: Asset campaign management, formula-safe CSV export, live SSE, read-only GitHub Release update checks, and local tool availability scanning.

## Links

- Documentation index: [docs/README.md](docs/README.md)
- Changelog: [CHANGELOG.md](CHANGELOG.md)
- Agent coding guidelines: [AGENTS.md](AGENTS.md)
- Contributing: [.github/CONTRIBUTING.md](.github/CONTRIBUTING.md)
- Security policy: [.github/SECURITY.md](.github/SECURITY.md)

## License

Released under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE) for copyright and third-party attributions.
