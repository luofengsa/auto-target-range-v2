// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 内嵌式 Rust 后端启动器：将 `spiritscout-server` 直接运行在桌面端进程内的
//! 后台 tokio 线程中，实现前后端一体化启动（毫秒级就绪，无需额外手动启动服务进程）。

use std::sync::mpsc;

use spiritscout_server::{ServerConfig, build_router};

/// 启动内嵌 `spiritscout-server` 并返回其监听地址（如 `http://127.0.0.1:54321`）。
///
/// 所有运行时文件严格放在唯一约定目录：`spiritscout-rust/resources/workspace/`。
pub fn start(upstream_url: Option<String>) -> Result<String, String> {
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

    let cfg = ServerConfig {
        host: "127.0.0.1".to_owned(),
        port: 0,
        upstream_url,
        resources_db: Some(resources_db),
        catalog_key: Some(catalog_key),
        admin_db: admin_db.is_file().then_some(admin_db),
        auth_key: auth_key.is_file().then_some(auth_key),
        workspace_root: Some(ws),
        enforce_loopback_host: true,
    };

    let (tx, rx) = mpsc::channel::<Result<String, String>>();
    std::thread::Builder::new()
        .name("spiritscout-server".to_owned())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = tx.send(Err(format!("创建 tokio 运行时失败：{e}")));
                    return;
                }
            };
            rt.block_on(async move {
                let router = match build_router(&cfg) {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = tx.send(Err(format!("构建后端路由失败：{e}")));
                        return;
                    }
                };
                let listener = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
                    Ok(l) => l,
                    Err(e) => {
                        let _ = tx.send(Err(format!("绑定本地端口失败：{e}")));
                        return;
                    }
                };
                let addr = match listener.local_addr() {
                    Ok(a) => a,
                    Err(e) => {
                        let _ = tx.send(Err(format!("读取本地监听地址失败：{e}")));
                        return;
                    }
                };
                let url = format!("http://{addr}");
                let _ = tx.send(Ok(url));
                let _ = spiritscout_server::serve(listener, router).await;
            });
        })
        .map_err(|e| format!("启动内嵌后端线程失败：{e}"))?;

    rx.recv().map_err(|_| "内嵌后端线程意外退出".to_owned())?
}
