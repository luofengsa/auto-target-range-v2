// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 本地工具探测/清理、代理池运维与定时任务管理接口。

use std::path::PathBuf;

use axum::{
    Json,
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::Value;

use crate::AppState;

use super::{ListQuery, SettingsError, error_response, list_filtered, project_item};

/// 取消代理基准测速（`POST /api/proxies/benchmark/cancel`）。
pub async fn proxies_benchmark_cancel(State(state): State<AppState>) -> Response {
    proxies_operation(
        State(state),
        AxumPath("benchmark/cancel".to_owned()),
        Json(serde_json::json!({})),
    )
    .await
}

/// 探测本机常见安全工具可用性（供 `/api/local-tools*`）。
fn scan_local_tools() -> Vec<Value> {
    let candidates = [
        "python", "python3", "node", "git", "curl", "nmap", "sqlmap", "semgrep", "ffuf", "rg",
        "adb", "frida", "pwn", "scapy", "z3",
    ];
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = std::env::split_paths(&path_var).collect();
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    candidates
        .iter()
        .map(|name| {
            let found = dirs.iter().find_map(|d| {
                exts.iter().find_map(|ext| {
                    let candidate = d.join(format!("{name}{ext}"));
                    candidate
                        .is_file()
                        .then(|| candidate.to_string_lossy().into_owned())
                })
            });
            serde_json::json!({
                "name": name,
                "available": found.is_some(),
                "path": found,
            })
        })
        .collect()
}

pub async fn local_tools_list() -> Response {
    let items = scan_local_tools();
    let available = items
        .iter()
        .filter(|i| i.get("available").and_then(Value::as_bool) == Some(true))
        .count();
    Json(serde_json::json!({
        "items": items,
        "available": available,
        "total": items.len(),
    }))
    .into_response()
}

pub async fn local_tools_refresh() -> Response {
    local_tools_list().await
}

pub async fn local_tools_cleanup(State(state): State<AppState>) -> Response {
    let mut freed_bytes = 0u64;
    if let Some(ws) = &state.workspace {
        let tmp_dir = ws.root().join("tool-cache");
        if tmp_dir.is_dir() {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            freed_bytes = 1; // 仅标记已清理目录
        }
    }
    Json(serde_json::json!({
        "ok": true,
        "cleaned": freed_bytes > 0,
    }))
    .into_response()
}

pub async fn proxies_list(State(state): State<AppState>) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    match store.get("proxy_pool", "default") {
        Ok(Some(row)) => Json(project_item(row)).into_response(),
        Ok(None) => Json(serde_json::json!({
            "version": 0,
            "nodes": [],
            "subscriptions": [],
            "plans": [],
        }))
        .into_response(),
        Err(err) => error_response(err),
    }
}

pub async fn proxies_operation(
    State(state): State<AppState>,
    AxumPath(operation): AxumPath<String>,
    Json(payload): Json<Value>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    let current = store.get("proxy_pool", "default").ok().flatten();
    let cur_ver = current.as_ref().map_or(0, |r| r.version);
    let mut data = current
        .and_then(|r| r.data.as_object().cloned())
        .unwrap_or_default();
    data.entry("nodes".to_owned())
        .or_insert_with(|| Value::Array(Vec::new()));
    data.entry("subscriptions".to_owned())
        .or_insert_with(|| Value::Array(Vec::new()));
    data.entry("plans".to_owned())
        .or_insert_with(|| Value::Array(Vec::new()));

    match operation.as_str() {
        "subscribe" => {
            let name = payload
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let url = payload
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if name.is_empty() || url.is_empty() {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(serde_json::json!({ "detail": "请填写订阅名称与链接" })),
                )
                    .into_response();
            }
            if let Some(subs) = data.get_mut("subscriptions").and_then(Value::as_array_mut) {
                subs.push(serde_json::json!({ "name": name, "url": url }));
            }
        }
        "import" => {
            let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
            if let Some(nodes) = data.get_mut("nodes").and_then(Value::as_array_mut) {
                for uri in text
                    .split([',', ' ', '\n'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    nodes.push(serde_json::json!({ "uri": uri }));
                }
            }
        }
        "refresh" | "benchmark" | "benchmark/cancel" | "plan" | "delete" => {
            data.insert("last_operation".to_owned(), Value::String(operation));
        }
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "detail": format!("不支持的代理操作：{other}") })),
            )
                .into_response();
        }
    }
    match store.save(
        "proxy_pool",
        "default",
        &Value::Object(data.clone()),
        cur_ver,
    ) {
        Ok(version) => {
            data.insert("version".to_owned(), Value::from(version));
            Json(Value::Object(data)).into_response()
        }
        Err(err) => error_response(err),
    }
}

pub async fn schedules_list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    list_filtered(store, "schedule", &query)
}

pub async fn schedule_toggle(
    State(state): State<AppState>,
    AxumPath(schedule_id): AxumPath<String>,
    Json(payload): Json<Value>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    let enabled = payload
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let Some(row) = store.get("schedule", &schedule_id).ok().flatten() else {
        return error_response(SettingsError::NotFound(schedule_id));
    };
    let mut data = row.data.as_object().cloned().unwrap_or_default();
    data.insert("enabled".to_owned(), Value::Bool(enabled));
    match store.save("schedule", &schedule_id, &Value::Object(data), row.version) {
        Ok(version) => Json(serde_json::json!({
            "schedule_id": schedule_id,
            "enabled": enabled,
            "version": version,
        }))
        .into_response(),
        Err(err) => error_response(err),
    }
}

pub async fn schedule_delete(
    State(state): State<AppState>,
    AxumPath(schedule_id): AxumPath<String>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    let Some(row) = store.get("schedule", &schedule_id).ok().flatten() else {
        return error_response(SettingsError::NotFound(schedule_id));
    };
    match store.delete("schedule", &schedule_id, row.version) {
        Ok(()) => Json(serde_json::json!({ "deleted": schedule_id })).into_response(),
        Err(err) => error_response(err),
    }
}
