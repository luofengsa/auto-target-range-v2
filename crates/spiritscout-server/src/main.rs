// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! `spiritscout-server` 可执行入口：
//!
//! ```text
//! spiritscout-server --host 127.0.0.1 --port 8010 --upstream http://127.0.0.1:8011
//! ```

use spiritscout_server::{ServerConfig, VERSION, build_router};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() {
    let config = parse_args(std::env::args().skip(1));
    let addr = format!("{}:{}", config.host, config.port);
    let app = match build_router(&config) {
        Ok(router) => router,
        Err(err) => {
            eprintln!("配置错误：{err}");
            std::process::exit(2);
        }
    };
    let listener = match TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(err) => {
            eprintln!("监听 {addr} 失败：{err}");
            std::process::exit(1);
        }
    };
    println!("spiritscout-server v{VERSION} 监听 http://{addr}");
    if let Some(upstream) = &config.upstream_url {
        println!("未迁移路由透明反向代理至：{upstream}");
    }
    if let Err(err) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        eprintln!("服务异常退出：{err}");
        std::process::exit(1);
    }
}

fn parse_args(args: impl Iterator<Item = String>) -> ServerConfig {
    let mut cfg = ServerConfig::default();
    let mut iter = args;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--host" => {
                if let Some(v) = iter.next() {
                    cfg.enforce_loopback_host =
                        matches!(v.as_str(), "127.0.0.1" | "localhost" | "::1");
                    cfg.host = v;
                }
            }
            "--port" => {
                if let Some(v) = iter.next()
                    && let Ok(port) = v.parse::<u16>()
                {
                    cfg.port = port;
                }
            }
            "--upstream" => {
                cfg.upstream_url = iter.next();
            }
            "--resources-db" => {
                cfg.resources_db = iter.next().map(std::path::PathBuf::from);
            }
            "--catalog-key" => {
                cfg.catalog_key = iter.next().map(std::path::PathBuf::from);
            }
            "--admin-db" => {
                cfg.admin_db = iter.next().map(std::path::PathBuf::from);
            }
            "--auth-key" => {
                cfg.auth_key = iter.next().map(std::path::PathBuf::from);
            }
            "--workspace" => {
                cfg.workspace_root = iter.next().map(std::path::PathBuf::from);
            }
            "--help" | "-h" => {
                println!(
                    "spiritscout-server v{VERSION}\n\
                     用法：spiritscout-server [--host 127.0.0.1] [--port 8010] [--upstream http://127.0.0.1:8011] [--workspace path] [--resources-db path] [--catalog-key path] [--admin-db path] [--auth-key path]"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    cfg
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
