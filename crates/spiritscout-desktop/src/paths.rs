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

/// 资源目录。优先 `SPIRITSCOUT_RUST_RESOURCES`；其次若可执行文件同级存在 `resources/` 则使用便携包目录；
/// 否则回退到源码仓库根目录下的 `resources/`。
pub fn resources_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SPIRITSCOUT_RUST_RESOURCES")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        let sibling = exe_dir.join("resources");
        if sibling.is_dir() {
            return sibling;
        }
    }
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"))
}

pub fn logs_dir() -> PathBuf {
    resources_dir().join("logs")
}
