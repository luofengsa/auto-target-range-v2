// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 版本唯一来源为根目录 `Cargo.toml` 的 `[workspace.package].version`；
//! 这里将其注入 `SPIRITSCOUT_VERSION`，并在 Windows 下把应用图标嵌入可执行文件。

fn main() {
    let version = std::env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    println!("cargo:rustc-env=SPIRITSCOUT_VERSION={version}");

    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=spiritscout.rc");
        println!("cargo:rerun-if-changed=assets/icon.ico");
        embed_resource::compile("spiritscout.rc", embed_resource::NONE)
            .manifest_required()
            .expect("嵌入 Windows 图标资源 spiritscout.rc 失败");
    }
}
