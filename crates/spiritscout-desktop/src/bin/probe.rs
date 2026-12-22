// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 无界面探针：直接验证纯 Rust 内嵌 `spiritscout-server` 的「启动 → 就绪探测 → 列会话」最小链路。

use std::time::Instant;

#[path = "../embedded_server.rs"]
mod embedded_server;
#[path = "../paths.rs"]
mod paths;

use spiritscout_api::Client;

fn main() {
    let started = Instant::now();
    println!("资源目录：{}", paths::resources_dir().display());
    println!("日志目录：{}", paths::logs_dir().display());

    let url = match embedded_server::start(None) {
        Ok(url) => url,
        Err(err) => return fail(&format!("启动内嵌后端失败：{err}")),
    };
    println!(
        "内嵌后端就绪：{url}（{:.2}s）",
        started.elapsed().as_secs_f32()
    );

    let client = Client::new(url);
    match client.health() {
        Ok(health) => println!("health：{health:?}"),
        Err(err) => return fail(&format!("health 失败：{err}")),
    }
    match client.sessions() {
        Ok(list) => println!("会话数：{}", list.sessions.len()),
        Err(err) => return fail(&format!("会话列表失败：{err}")),
    }
    println!("探针完成（纯 Rust，零 Python 进程）");
}

fn fail(message: &str) {
    eprintln!("{message}");
    std::process::exit(1);
}
