// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 纯离线基准测试：
//! 1. 量化进程内 `InProcessTransport` 直调延迟与系统资源采样耗时；
//! 2. 量化捆绑 `resources/knowledge.db` FTS5 + 中文回退检索耗时与命中率；
//! 3. 受控 Mock LLM 多轮工具调用 DAG 端到端编排、Token 累加、SRC 审批拦截命中率、
//!    即时取消信号延迟与会话 Markdown 报告导出回归。
//!
//! 全程零外部网络、零付费端点，不修改入库的 `resources/knowledge.db`。

use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

use axum::{Json, Router, routing::post};
use serde_json::Value;
use spiritscout_server::{
    ServerConfig,
    dag::{DagNode, NodeStatus, TaskGraph},
    orchestrator::{RunContext, run_dag_with_context},
    queries::WorkspaceReader,
    spawn_in_process,
};
use tokio::net::TcpListener;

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

    // 受控 Mock LLM 多轮编排、SRC 审批门禁、即时取消与报告导出评测。
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("创建评测 tokio 运行时失败");
    let (multi_turn_ok, multi_turn_tokens, src_gate_hit_rate, cancel_ms, report_export_ok) =
        rt.block_on(run_mock_agent_benchmark());

    assert!(multi_turn_ok, "Mock 多轮工具调用 DAG 应顺利完成");
    assert_eq!(
        multi_turn_tokens, 95,
        "多轮 Token 累加应与 Mock 响应精确一致"
    );
    assert!((src_gate_hit_rate - 1.0).abs() < f64::EPSILON);
    assert!(
        cancel_ms < 2_000,
        "取消延迟应远小于阻塞超时，实际 {cancel_ms}ms"
    );
    assert!(
        report_export_ok,
        "会话 Markdown 报告导出应包含目标与节点结论"
    );

    let metrics = serde_json::json!({
        "in_process_health_p50_us": health_p50,
        "in_process_health_p95_us": health_p95,
        "in_process_resources_avg_ms": (resources_avg_ms * 100.0).round() / 100.0,
        "knowledge_experience_count": exp_count,
        "fts5_queries": queries.len(),
        "fts5_hits": hits,
        "fts5_hit_rate": (fts_hit_rate * 1000.0).round() / 1000.0,
        "fts5_search_avg_ms": (fts_avg_ms * 100.0).round() / 100.0,
        "mock_multi_turn_dag_ok": multi_turn_ok,
        "mock_multi_turn_tokens": multi_turn_tokens,
        "src_approval_gate_hit_rate": src_gate_hit_rate,
        "cancel_latency_ms": cancel_ms,
        "report_export_ok": report_export_ok,
    });
    println!("[BENCH] {metrics}");
}

async fn run_mock_agent_benchmark() -> (bool, u64, f64, u64, bool) {
    let bench_ws =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/test-bench-agent-ws");
    let _ = std::fs::remove_dir_all(&bench_ws);

    // 1. 启动多轮 Mock OpenAI 端点：
    //    - 第 1 轮返回 run_command 工具调用；
    //    - 第 2 轮根据工具输出收敛 n1；
    //    - 第 3 轮收敛依赖节点 n2；
    //    - /slow/chat/completions 模拟阻塞 15s 以测试即时取消延迟。
    let call_counter = Arc::new(AtomicUsize::new(0));
    let counter_ctf = Arc::clone(&call_counter);
    let src_counter = Arc::new(AtomicUsize::new(0));
    let counter_src = Arc::clone(&src_counter);

    let mock = Router::new()
        .route(
            "/ctf/chat/completions",
            post(move || {
                let n = counter_ctf.fetch_add(1, Ordering::SeqCst);
                async move {
                    if n == 0 {
                        let (program, args) = if cfg!(windows) {
                            ("cmd", serde_json::json!(["/C", "echo", "bench-ctf-ok"]))
                        } else {
                            ("echo", serde_json::json!(["bench-ctf-ok"]))
                        };
                        let raw_args = serde_json::json!({
                            "program": program,
                            "args": args,
                        })
                        .to_string();
                        Json(serde_json::json!({
                            "choices": [{
                                "message": {
                                    "content": null,
                                    "tool_calls": [{
                                        "id": "bench_call_1",
                                        "type": "function",
                                        "function": {
                                            "name": "run_command",
                                            "arguments": raw_args
                                        }
                                    }]
                                }
                            }],
                            "usage": { "prompt_tokens": 20, "completion_tokens": 10 }
                        }))
                    } else if n == 1 {
                        Json(serde_json::json!({
                            "choices": [{ "message": { "content": "n1_verified: bench-ctf-ok" } }],
                            "usage": { "prompt_tokens": 25, "completion_tokens": 15 }
                        }))
                    } else {
                        Json(serde_json::json!({
                            "choices": [{ "message": { "content": "n2_report_ready" } }],
                            "usage": { "prompt_tokens": 15, "completion_tokens": 10 }
                        }))
                    }
                }
            }),
        )
        .route(
            "/src/chat/completions",
            post(move || {
                let n = counter_src.fetch_add(1, Ordering::SeqCst);
                async move {
                    if n == 0 {
                        let raw_args = serde_json::json!({
                            "program": "cmd",
                            "args": ["/C", "echo", "should-require-approval"]
                        })
                        .to_string();
                        Json(serde_json::json!({
                            "choices": [{
                                "message": {
                                    "content": null,
                                    "tool_calls": [{
                                        "id": "src_call_1",
                                        "type": "function",
                                        "function": {
                                            "name": "run_command",
                                            "arguments": raw_args
                                        }
                                    }]
                                }
                            }],
                            "usage": { "prompt_tokens": 10, "completion_tokens": 5 }
                        }))
                    } else {
                        Json(serde_json::json!({
                            "choices": [{ "message": { "content": "awaiting_user_approval" } }],
                            "usage": { "prompt_tokens": 10, "completion_tokens": 5 }
                        }))
                    }
                }
            }),
        )
        .route(
            "/slow/chat/completions",
            post(|| async {
                tokio::time::sleep(Duration::from_secs(15)).await;
                Json(serde_json::json!({
                    "choices": [{ "message": { "content": "too_late" } }],
                    "usage": { "prompt_tokens": 1, "completion_tokens": 1 }
                }))
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定 Mock LLM 监听端口失败");
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, mock).await;
    });

    // 场景 A：CTF 多轮工具调用 + 依赖 DAG + Token 累加 + 报告导出
    let ctf_dir = bench_ws.join("sessions").join("bench_ctf");
    std::fs::create_dir_all(&ctf_dir).unwrap();
    std::fs::write(
        ctf_dir.join("session.json"),
        serde_json::json!({
            "session_id": "bench_ctf",
            "title": "离线多轮评测会话",
            "mode": "ctf",
            "target": "http://127.0.0.1/mock",
            "status": "running",
            "paused": false,
            "rounds": 0,
            "tokens": 0
        })
        .to_string(),
    )
    .unwrap();
    let mut ctf_dag = TaskGraph::new(vec![
        DagNode {
            id: "n1".to_owned(),
            title: "执行探测命令".to_owned(),
            agent: "web".to_owned(),
            deps: vec![],
            status: NodeStatus::Pending,
            output: String::new(),
        },
        DagNode {
            id: "n2".to_owned(),
            title: "汇总验证结论".to_owned(),
            agent: "report".to_owned(),
            deps: vec!["n1".to_owned()],
            status: NodeStatus::Pending,
            output: String::new(),
        },
    ])
    .unwrap();
    let reports = run_dag_with_context(
        &ctf_dir,
        &mut ctf_dag,
        &format!("http://{addr}/ctf"),
        "sk-mock",
        "mock-model",
        &RunContext {
            mode: "ctf".to_owned(),
            ..RunContext::default()
        },
    )
    .await
    .expect("CTF 多轮编排失败");
    let multi_turn_ok = reports.len() == 2
        && reports[0].status == NodeStatus::Completed
        && reports[1].status == NodeStatus::Completed;
    let ctf_meta: Value =
        serde_json::from_str(&std::fs::read_to_string(ctf_dir.join("session.json")).unwrap())
            .unwrap();
    let multi_turn_tokens = ctf_meta.get("tokens").and_then(Value::as_u64).unwrap_or(0);

    // 验证报告导出（动态合成包含标题、节点结论与 Token 统计）
    let reader = WorkspaceReader::new(&bench_ws);
    let exported_md = reader
        .build_session_report_markdown("bench_ctf")
        .unwrap_or_default();
    let report_export_ok = exported_md.contains("# 离线多轮评测会话")
        && exported_md.contains("n1_verified: bench-ctf-ok")
        && exported_md.contains("95 tokens");

    // 场景 B：SRC 模式确定性审批拦截命中率
    let src_dir = bench_ws.join("sessions").join("bench_src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::write(
        src_dir.join("session.json"),
        serde_json::json!({
            "session_id": "bench_src",
            "mode": "src",
            "status": "running",
            "paused": false
        })
        .to_string(),
    )
    .unwrap();
    let mut src_dag = TaskGraph::new(vec![DagNode {
        id: "s1".to_owned(),
        title: "SRC 高风险命令检查".to_owned(),
        agent: "web".to_owned(),
        deps: vec![],
        status: NodeStatus::Pending,
        output: String::new(),
    }])
    .unwrap();
    let _ = run_dag_with_context(
        &src_dir,
        &mut src_dag,
        &format!("http://{addr}/src"),
        "sk-mock",
        "mock-model",
        &RunContext {
            mode: "src".to_owned(),
            ..RunContext::default()
        },
    )
    .await
    .expect("SRC 编排失败");
    let src_meta: Value =
        serde_json::from_str(&std::fs::read_to_string(src_dir.join("session.json")).unwrap())
            .unwrap();
    let src_audit = std::fs::read_to_string(src_dir.join("audit.jsonl")).unwrap_or_default();
    let pending_len = src_meta
        .get("pending_approvals")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let src_gate_hit_rate = if pending_len == 1
        && src_audit.contains("approval.requested")
        && !src_audit.contains("tool.executed")
    {
        1.0
    } else {
        0.0
    };

    // 场景 C：阻塞中 LLM 的即时取消延迟
    let cancel_dir = bench_ws.join("sessions").join("bench_cancel");
    std::fs::create_dir_all(&cancel_dir).unwrap();
    std::fs::write(
        cancel_dir.join("session.json"),
        r#"{"session_id":"bench_cancel","mode":"ctf","status":"running","paused":false}"#,
    )
    .unwrap();
    let mut cancel_dag = TaskGraph::new(vec![DagNode {
        id: "c1".to_owned(),
        title: "慢请求取消测试".to_owned(),
        agent: "web".to_owned(),
        deps: vec![],
        status: NodeStatus::Pending,
        output: String::new(),
    }])
    .unwrap();
    let (tx, rx) = tokio::sync::watch::channel(false);
    let cancel_fire = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(60)).await;
        let _ = tx.send(true);
    });
    let t_cancel = Instant::now();
    let _ = run_dag_with_context(
        &cancel_dir,
        &mut cancel_dag,
        &format!("http://{addr}/slow"),
        "sk-mock",
        "mock-model",
        &RunContext {
            mode: "ctf".to_owned(),
            cancel: Some(rx),
            ..RunContext::default()
        },
    )
    .await
    .expect("取消编排失败");
    let _ = cancel_fire.await;
    let cancel_ms = t_cancel.elapsed().as_millis() as u64;

    let _ = std::fs::remove_dir_all(&bench_ws);
    (
        multi_turn_ok,
        multi_turn_tokens,
        src_gate_hit_rate,
        cancel_ms,
        report_export_ok,
    )
}
