// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 内嵌式 Rust 后端启动器：默认通过 `spiritscout_server::spawn_in_process` 在桌面端
//! 进程内直连后端服务（零端口、零回环、零防火墙弹窗），同时保留 `spawn_embedded` 兼容入口。

use spiritscout_server::ServerConfig;

/// 构造桌面端默认内嵌 `ServerConfig`（运行时文件统一落在 `resources/workspace/`）。
fn default_config() -> Result<ServerConfig, String> {
    let ws = crate::paths::resources_dir().join("workspace");
    let res_dir = ws.join("resources");
    std::fs::create_dir_all(ws.join("sessions"))
        .map_err(|e| format!("无法创建工作区目录 {}：{e}", ws.join("sessions").display()))?;
    std::fs::create_dir_all(&res_dir)
        .map_err(|e| format!("无法创建资源目录 {}：{e}", res_dir.display()))?;

    let catalog_key = res_dir.join("catalog.key");
    // 原子创建密钥文件（create_new），防止多实例并发首次启动时互相覆盖导致 catalog.db 无法解密。
    if !catalog_key.is_file() {
        use std::io::Write;
        let key = fernet::Fernet::generate_key();
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&catalog_key)
        {
            Ok(mut file) => file
                .write_all(key.as_bytes())
                .map_err(|e| format!("初始化 {} 失败：{e}", catalog_key.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("初始化 {} 失败：{e}", catalog_key.display())),
        }
    }
    let resources_db = res_dir.join("catalog.db");
    let admin_db = ws.join("admin.db");
    let auth_key = ws.join("auth.key");

    Ok(ServerConfig {
        host: "127.0.0.1".to_owned(),
        port: 0,
        resources_db: Some(resources_db),
        catalog_key: Some(catalog_key),
        admin_db: admin_db.is_file().then_some(admin_db),
        auth_key: auth_key.is_file().then_some(auth_key),
        workspace_root: Some(ws),
        enforce_loopback_host: true,
    })
}

/// 启动零回环进程内 `spiritscout-server` 并返回直连 `Client`（不绑定 TCP 端口）。
pub fn start_in_process() -> Result<spiritscout_api::Client, String> {
    spiritscout_server::spawn_in_process(default_config()?)
}

/// 启动内嵌 `spiritscout-server` HTTP 监听并返回地址（供需要本机端口的工具场景使用）。
#[allow(dead_code)]
pub fn start() -> Result<String, String> {
    spiritscout_server::spawn_embedded(default_config()?)
}
