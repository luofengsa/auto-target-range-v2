// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 版本唯一来源为 `spiritscout-rust/Cargo.toml` 的 `[workspace.package].version`；
//! 这里将其注入 `SPIRITSCOUT_VERSION`。

fn main() {
    let version = std::env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    println!("cargo:rustc-env=SPIRITSCOUT_VERSION={version}");
}
