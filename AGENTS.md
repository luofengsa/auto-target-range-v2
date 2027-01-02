# AGENTS.md — AI 编码代理说明书

本文件约定 AI 编码助手在本仓库中的实现、验证与交付方式。本仓库已独立演进并完成 **2.0.0 纯 Rust 一体化迁移**，不再包含 Python 后端、Go 流量代理、Kotlin 桌面端或 Web 前端。

## 项目概述

灵枢（SpiritScout）是一个多智能体安全测试工作台。主 Agent「灵枢」通过自定义 DAG 动态规划与协调子 Agent 并行执行，覆盖 SRC 漏洞挖掘、CTF 解题、智能体竞赛与 AWDP 离线审计/修补场景。

## 当前技术栈与目录布局

- **仓库根目录（标准 Rust 工作区，Rust edition 2024 + MSVC 工具链，当前版本 `2.2.0`）**：
  - `crates/spiritscout-server`：原生 Rust 后端（Axum、Tokio、Reqwest 共享连接池、持久化 `SqliteHandle` + bundled `rusqlite`、零回环 `InProcessTransport`、纯 Rust `fernet` / `scrypt` / `hmac` / `sha2`、`sysinfo`、`rcgen` 自签 CA 流量录制代理）。
  - `crates/spiritscout-api`：`ApiTransport` 传输层抽象、可选默认 `http`（`ureq`）客户端与 SSE 解析器。
  - `crates/spiritscout-desktop`：GPUI Kit 原生桌面端（唯一界面，默认通过 `InProcessTransport` 进程内零端口直连后端；10 个独立业务页面 GPUI Entity）。
  - 统一资源目录 `resources/`：`knowledge.db`（586 条经验 + FTS5 + 298 条技能，入库跟踪）；`workspace/` 与 `logs/` 为运行时落盘（已被 git 忽略）。
  - 离线评测基线 `benchmarks/`：`run-baseline.ps1` 与 `crates/spiritscout-server/tests/benchmark_baseline.rs`（纯离线性能与 FTS5 检索基线，`results/` 已 git 忽略）。
- **打包与发布**：`packaging/build-windows.ps1` 与 `packaging/smoke.ps1`，CI 位于 `.github/workflows/ci.yml` 与 `.github/workflows/windows-release.yml`。

## Windows 终端规范

- 所有 Windows 本地命令必须使用 PowerShell 语法，并将命令工具的 `shell` 参数设为 `powershell`。
- 禁止在 Windows 本地命令中选择 Bash；只有命令明确针对 WSL/Linux 且用户明确要求时才允许使用 Bash。

## 关键产品约束

- **不要写死解题模板**：知识库存参考事实（平台特性 / 载荷 / 坑），不存步骤序列。
- **不要后端写死行为规则**：意图分类、派生时机由模型从提示词决策；新任务的模式由用户在前端选择，后端不改判。
- **回合顶已拆除**：不要重新加入固定回合数限制或预算熔断。
- **授权边界**：测试边界由模型结合用户原话、项目规则与后续答复在上下文中维护；后端不写硬性禁打列表，扩围由模型提问用户确认。
- **按模式执行审批**：SRC 模式高风险动作由审批机制即时请示用户；普通 CTF 与智能体（competition）模式所有工具操作预授权并留审计记录。
- **Flag 提交由模型判定**：不要恢复后端正则提取。

## 代码风格与安全红线

- Rust：`cargo fmt --all --check` 与 `cargo clippy --workspace --all-targets -- -D warnings` 零告警；中文注释。
- `fernet` 必须保持 `default-features = false, features = ["rustcrypto"]`，避免引入 OpenSSL。
- 不提交真实模型清单（`resources/configs/models.yaml`、`resources/configs/system.yaml`）、密钥、Cookie、工作区数据库、真实 flag 或构建产物（`dist/`、`target/`）。
- 仅使用用户已有或已授权的验证环境；不擅自调用真实付费端点验证。

## 版本管理

- 使用 `主版本.次版本.修订号`，唯一来源为根目录 `Cargo.toml` 的 `[workspace.package].version`。
- 桌面端与后端通过 `build.rs` 读取 `CARGO_PKG_VERSION` 注入 `SPIRITSCOUT_VERSION`；打包脚本与 GitHub Actions 均从此处读取。
- 每次独立交付的仓库变更升一次版本，并在 `CHANGELOG.md` 顶部记录。

## 测试与验证（与 CI 对齐）

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# 打包与真窗冒烟
.\packaging\build-windows.ps1
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

## 任务完成标准

1. **文档与注释同步**：改动行为、架构、安全边界或配置时同步更新 `README.md`、`README_EN.md`、`CHANGELOG.md`、`docs/`。
2. **测试覆盖与回归**：按改动范围运行 `cargo fmt`、`cargo clippy`、`cargo test`；打包或启动链路改动需跑通真窗冒烟。
