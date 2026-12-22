// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 桌面端的所有运行时落盘位置严格收敛在 `spiritscout-rust/resources/` 内，不写系统目录：
//!
//! ```text
//! resources/
//! ├── workspace/              内嵌后端工作区（SQLite / 审计 / 密钥库…）
//! └── logs/                   桌面端日志
//! ```
//!
//! 该目录已被 git 忽略；删除 `spiritscout-rust/` 时一并消失。

use std::path::PathBuf;

/// 资源目录。`SPIRITSCOUT_RUST_RESOURCES` 可覆盖（测试用），默认随源码位置。
pub fn resources_dir() -> PathBuf {
    std::env::var_os("SPIRITSCOUT_RUST_RESOURCES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources")))
}

pub fn logs_dir() -> PathBuf {
    resources_dir().join("logs")
}
