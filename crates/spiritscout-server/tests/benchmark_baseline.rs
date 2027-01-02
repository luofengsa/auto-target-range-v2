// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 纯离线基准测试：量化进程内直调延迟与捆绑 `knowledge.db` FTS5 检索耗时/命中率。
//! 不访问任何外部网络或付费模型端点，不修改入库的 `resources/knowledge.db`。

use std::path::PathBuf;
use std::time::Instant;

use spiritscout_server::{ServerConfig, queries::WorkspaceReader, spawn_in_process};

fn percentile_us(samples: &mut [u128], p: f64) -> u128 {
    samples.sort_unstable();
    let idx = (((samples.len().saturating_sub(1)) as f64) * p).round() as usize;
    samples[idx.min(samples.len() - 1)]
}

#[test]
fn offline_baseline_metrics() {
    let cfg = ServerConfig {
        host: "127.0.0.1".to_owned(),
        port: 0,
        resources_db: None,
        catalog_key: None,
        admin_db: None,
        auth_key: None,
        workspace_root: None,
        enforce_loopback_host: true,
    };
    let client = spawn_in_process(cfg).expect("spawn_in_process 应成功");

    // 预热一次
    assert_eq!(client.health().expect("health 预热失败").status, "ok");

    let mut health_us = Vec::with_capacity(100);
    for _ in 0..100 {
        let t0 = Instant::now();
        let h = client.health().expect("health 调用失败");
        assert_eq!(h.status, "ok");
        health_us.push(t0.elapsed().as_micros());
    }
    let health_p50 = percentile_us(&mut health_us, 0.50);
    let health_p95 = percentile_us(&mut health_us, 0.95);

    let t_res = Instant::now();
    for _ in 0..20 {
        let snap = client
            .get_value("/api/system/resources")
            .expect("system/resources 调用失败");
        assert!(snap["system"].get("cpu_percent").is_some());
    }
    let resources_avg_ms = t_res.elapsed().as_secs_f64() * 1000.0 / 20.0;

    // 将捆绑 knowledge.db 复制到临时测试目录，确保不污染仓库文件。
    let src_db = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/knowledge.db");
    let test_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/test-bench-baseline");
    let _ = std::fs::remove_dir_all(&test_dir);
    std::fs::create_dir_all(&test_dir).expect("创建临时基准目录失败");
    std::fs::copy(&src_db, test_dir.join("knowledge.db")).expect("复制 knowledge.db 失败");

    let reader = WorkspaceReader::new(&test_dir);
    let queries = ["CTF", "base64", "flag", "MCP", "权限", "注入"];
    let mut hits = 0usize;
    let t_fts = Instant::now();
    for q in queries {
        if !reader.search_experience(q, 20).is_empty() {
            hits += 1;
        }
    }
    let fts_avg_ms = t_fts.elapsed().as_secs_f64() * 1000.0 / (queries.len() as f64);
    let fts_hit_rate = (hits as f64) / (queries.len() as f64);
    let exp_count = reader.list_experience().len();

    drop(reader);
    let _ = std::fs::remove_dir_all(&test_dir);

    assert!(exp_count > 0, "knowledge.db 经验数量应大于 0");
    assert!(hits > 0, "基准查询至少应命中一条经验");

    let metrics = serde_json::json!({
        "in_process_health_p50_us": health_p50,
        "in_process_health_p95_us": health_p95,
        "in_process_resources_avg_ms": (resources_avg_ms * 100.0).round() / 100.0,
        "knowledge_experience_count": exp_count,
        "fts5_queries": queries.len(),
        "fts5_hits": hits,
        "fts5_hit_rate": (fts_hit_rate * 1000.0).round() / 1000.0,
        "fts5_search_avg_ms": (fts_avg_ms * 100.0).round() / 100.0,
    });
    println!("[BENCH] {metrics}");
}
