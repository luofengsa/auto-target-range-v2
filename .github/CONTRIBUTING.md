<!-- SPDX-License-Identifier: Apache-2.0 -->

# 贡献指南（Contributing Guide）

感谢参与 SpiritScout（灵枢）的开发。本仓库为**纯 Rust 一体化工作区**（Rust Edition 2024：GPUI Kit 原生桌面端 + 零回环内嵌 Axum 后端 + 单一 `resources/knowledge.db`）。

## 开发环境准备

- Windows 10/11、Rust `stable`（`>= 1.88`，Edition 2024，MSVC 工具链）
- Visual Studio Build Tools（含 C++ 桌面开发工具与 Windows SDK）
- `rustfmt` 与 `clippy` 组件：`rustup component add rustfmt clippy`
- 仓库已通过 [.cargo/config.toml](../.cargo/config.toml) 默认启用 `rust-lld.exe` 加速链接

## 本地检查与测试（与 CI 对齐）

在仓库根目录使用 PowerShell 执行：

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked -- --test-threads=1

# 纯离线性能与 FTS5 评测基线
.\benchmarks\run-baseline.ps1
```

打包与真窗冒烟（需要发布或验证启动链路时执行）：

```powershell
.\packaging\build-windows.ps1
.\packaging\build-windows.ps1 -Fast
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

## 提交规范与 SPDX / DCO

- 所有提交须遵守 **Developer Certificate of Origin 1.1**（见根目录 [DCO](../DCO)），使用 `git commit -s` 签名。
- 新增源码文件顶部应包含 SPDX 版权与许可标识（Rust 使用 `//`）：
  ```rust
  // SPDX-FileCopyrightText: 2026 <your name or handle>
  // SPDX-License-Identifier: Apache-2.0
  ```
- 贡献者权利与许可约定见 [CONTRIBUTOR_RIGHTS.md](../CONTRIBUTOR_RIGHTS.md)。

## 版本管理

- 唯一版本来源为根目录 [Cargo.toml](../Cargo.toml) 的 `[workspace.package].version`。
- `crates/spiritscout-desktop/build.rs`、`crates/spiritscout-server/build.rs`、打包脚本与 GitHub Actions 均自动读取该值，不要在其它代码里硬编码版本字面量。
- 每次独立交付的变更递增一次版本，并在 [CHANGELOG.md](../CHANGELOG.md) 顶部记录。

## 安全与红线

- 严禁提交真实模型配置（`resources/configs/models.yaml`、`resources/configs/system.yaml`）、密钥、Cookie、工作区数据库、真实 flag 或构建产物（`target/`、`dist/`）。
- `fernet` 必须保持 `default-features = false, features = ["rustcrypto"]`，避免引入 OpenSSL。
- 发现项目自身安全漏洞请勿提公开 Issue，按 [SECURITY.md](SECURITY.md) 私密报告。
