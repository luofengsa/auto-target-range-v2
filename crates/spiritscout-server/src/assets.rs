// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 资产与资产收集任务路由（兼容 Python `asset_campaigns.py` SQLite 表与接口）。

use std::convert::Infallible;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    extract::{Path as AxumPath, State},
    http::{StatusCode, header},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
};
use futures_util::stream;
use serde::Deserialize;
use serde_json::Value;

use crate::{AppState, settings::SettingsStore};

const KIND_CAMPAIGN: &str = "asset_campaign";
const KIND_INTEL: &str = "asset_provider";

#[derive(Debug, Deserialize)]
pub struct CreateCampaignPayload {
    pub targets: Vec<String>,
    #[serde(default)]
    pub instruction: String,
    #[serde(default = "default_proxy_plan")]
    pub proxy_plan_id: String,
}

fn default_proxy_plan() -> String {
    "direct".to_owned()
}

#[derive(Debug, Deserialize)]
pub struct IntelProviderPayload {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub expected_version: i64,
    pub api_key_value: Option<String>,
    pub cookie_value: Option<String>,
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

async fn run_assets_blocking<F>(state: &AppState, op: F) -> Response
where
    F: FnOnce(SettingsStore) -> Response + Send + 'static,
{
    let Some(store) = state.settings.clone() else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --resources-db / --catalog-key" })),
        )
            .into_response();
    };
    match tokio::task::spawn_blocking(move || op(store)).await {
        Ok(resp) => resp,
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("阻塞任务异常：{err}") })),
        )
            .into_response(),
    }
}

pub async fn list_assets(State(state): State<AppState>) -> Response {
    let Some(store) = state.settings.clone() else {
        return Json(serde_json::json!({ "items": [] })).into_response();
    };
    let items: Vec<Value> = tokio::task::spawn_blocking(move || {
        store
            .list(KIND_CAMPAIGN)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|row| {
                row.data
                    .get("targets")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |t| {
                        serde_json::json!({
                            "campaign_id": row.id,
                            "project_id": row.data.get("project_id").cloned().unwrap_or(Value::Null),
                            "target": t,
                            "status": row.data.get("status").cloned().unwrap_or(Value::String("pending".to_owned())),
                        })
                    })
            })
            .collect()
    })
    .await
    .unwrap_or_default();
    Json(serde_json::json!({ "items": items })).into_response()
}

pub async fn list_campaigns(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
) -> Response {
    run_assets_blocking(&state, move |store| {
        let campaigns: Vec<Value> = store
            .list(KIND_CAMPAIGN)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| {
                r.data
                    .get("project_id")
                    .and_then(Value::as_str)
                    .is_some_and(|p| p == project_id)
            })
            .map(|r| {
                let mut obj = r.data.as_object().cloned().unwrap_or_default();
                obj.insert("campaign_id".to_owned(), Value::String(r.id));
                obj.insert("version".to_owned(), Value::from(r.version));
                Value::Object(obj)
            })
            .collect();
        Json(serde_json::json!({ "campaigns": campaigns })).into_response()
    })
    .await
}

pub async fn create_campaign(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    Json(payload): Json<CreateCampaignPayload>,
) -> Response {
    let targets: Vec<String> = payload
        .targets
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    if targets.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "请至少提供一个收集目标" })),
        )
            .into_response();
    }
    let instruction = payload.instruction;
    let proxy_plan_id = payload.proxy_plan_id;
    run_assets_blocking(&state, move |store| {
        let now = now_secs();
        let seq = {
            use std::sync::atomic::{AtomicU64, Ordering};
            static CMP_SEQ: AtomicU64 = AtomicU64::new(0);
            CMP_SEQ.fetch_add(1, Ordering::Relaxed)
        };
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let id = format!("cmp_{nanos}_{seq}");
        let data = serde_json::json!({
            "campaign_id": id,
            "project_id": project_id,
            "targets": targets,
            "instruction": instruction,
            "proxy_plan_id": proxy_plan_id,
            "status": "pending",
            "created_at": now,
        });
        match store.save(KIND_CAMPAIGN, &id, &data, 0) {
            Ok(_) => (StatusCode::CREATED, Json(data)).into_response(),
            Err(err) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": err.to_string() })),
            )
                .into_response(),
        }
    })
    .await
}

pub async fn campaign_action(
    State(state): State<AppState>,
    AxumPath(campaign_id): AxumPath<String>,
    action: &'static str,
) -> Response {
    run_assets_blocking(&state, move |store| {
        let Some(row) = store.get(KIND_CAMPAIGN, &campaign_id).ok().flatten() else {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "资产收集任务不存在" })),
            )
                .into_response();
        };
        let next_status = match action {
            "start" | "resume" => "running",
            "pause" => "paused",
            "stop" => "stopped",
            _ => "pending",
        };
        let mut data = row.data.as_object().cloned().unwrap_or_default();
        data.insert("status".to_owned(), Value::String(next_status.to_owned()));
        match store.save(
            KIND_CAMPAIGN,
            &campaign_id,
            &Value::Object(data.clone()),
            row.version,
        ) {
            Ok(ver) => {
                data.insert("version".to_owned(), Value::from(ver));
                Json(Value::Object(data)).into_response()
            }
            Err(err) => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({ "detail": err.to_string() })),
            )
                .into_response(),
        }
    })
    .await
}

pub async fn campaign_targets(
    State(state): State<AppState>,
    AxumPath(campaign_id): AxumPath<String>,
) -> Response {
    run_assets_blocking(&state, move |store| {
        match store.get(KIND_CAMPAIGN, &campaign_id).ok().flatten() {
            Some(row) => {
                let targets = row
                    .data
                    .get("targets")
                    .cloned()
                    .unwrap_or_else(|| Value::Array(Vec::new()));
                Json(serde_json::json!({ "campaign_id": campaign_id, "targets": targets }))
                    .into_response()
            }
            None => (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "资产收集任务不存在" })),
            )
                .into_response(),
        }
    })
    .await
}

pub async fn delete_campaign(
    State(state): State<AppState>,
    AxumPath(campaign_id): AxumPath<String>,
) -> Response {
    run_assets_blocking(&state, move |store| {
        let Some(row) = store.get(KIND_CAMPAIGN, &campaign_id).ok().flatten() else {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "资产收集任务不存在" })),
            )
                .into_response();
        };
        match store.delete(KIND_CAMPAIGN, &campaign_id, row.version) {
            Ok(()) => Json(serde_json::json!({ "deleted": campaign_id })).into_response(),
            Err(err) => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({ "detail": err.to_string() })),
            )
                .into_response(),
        }
    })
    .await
}

pub async fn list_intel_providers(State(state): State<AppState>) -> Response {
    let Some(store) = state.settings.clone() else {
        return Json(serde_json::json!({ "providers": [] })).into_response();
    };
    let providers: Vec<Value> = tokio::task::spawn_blocking(move || {
        store
            .list(KIND_INTEL)
            .unwrap_or_default()
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "provider": row.id,
                    "enabled": row.data.get("enabled").and_then(Value::as_bool).unwrap_or(false),
                    "configured": row.data.get("secret").and_then(Value::as_str).is_some_and(|s| !s.is_empty()),
                    "version": row.version,
                })
            })
            .collect()
    })
    .await
    .unwrap_or_default();
    Json(serde_json::json!({ "providers": providers })).into_response()
}

pub async fn save_intel_provider(
    State(state): State<AppState>,
    AxumPath(provider): AxumPath<String>,
    Json(payload): Json<IntelProviderPayload>,
) -> Response {
    run_assets_blocking(&state, move |store| {
        let secret = match payload.api_key_value.or(payload.cookie_value) {
            Some(v) => v,
            None => store
                .get(KIND_INTEL, &provider)
                .ok()
                .flatten()
                .and_then(|r| {
                    r.data
                        .get("secret")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_default(),
        };
        let data = serde_json::json!({
            "enabled": payload.enabled,
            "secret": secret,
        });
        match store.save(KIND_INTEL, &provider, &data, payload.expected_version) {
            Ok(version) => Json(serde_json::json!({
                "provider": provider,
                "enabled": payload.enabled,
                "configured": !secret.is_empty(),
                "version": version,
            }))
            .into_response(),
            Err(err) => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({ "detail": err.to_string() })),
            )
                .into_response(),
        }
    })
    .await
}

fn csv_escape(field: &str) -> String {
    // 防止 Excel/LibreOffice 将以 = + - @ 开头的单元格解释为公式。
    let safe = if field.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{field}")
    } else {
        field.to_owned()
    };
    if safe.contains(',') || safe.contains('"') || safe.contains('\n') || safe.contains('\r') {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

fn sanitize_filename_segment(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        "export".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// 导出指定资产收集任务的目标为 CSV（`GET /api/asset-campaigns/{id}/export.csv`）。
pub async fn export_campaign_csv(
    State(state): State<AppState>,
    AxumPath(campaign_id): AxumPath<String>,
) -> Response {
    run_assets_blocking(&state, move |store| {
        let Some(row) = store.get(KIND_CAMPAIGN, &campaign_id).ok().flatten() else {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "资产收集任务不存在" })),
            )
                .into_response();
        };
        let project_id = row
            .data
            .get("project_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        let status = row
            .data
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("pending");
        let proxy_plan = row
            .data
            .get("proxy_plan_id")
            .and_then(Value::as_str)
            .unwrap_or("direct");
        let mut csv = String::from("campaign_id,project_id,target,status,proxy_plan_id\r\n");
        if let Some(targets) = row.data.get("targets").and_then(Value::as_array) {
            for t in targets {
                let target = t.as_str().unwrap_or("");
                csv.push_str(&format!(
                    "{},{},{},{},{}\r\n",
                    csv_escape(&campaign_id),
                    csv_escape(project_id),
                    csv_escape(target),
                    csv_escape(status),
                    csv_escape(proxy_plan),
                ));
            }
        }
        let filename = format!(
            "attachment; filename=\"assets-{}.csv\"",
            sanitize_filename_segment(&campaign_id)
        );
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
                (header::CONTENT_DISPOSITION, filename),
            ],
            csv,
        )
            .into_response()
    })
    .await
}

/// 资产收集任务实时状态 SSE（`GET /api/asset-campaigns/{id}/events`）。
pub async fn campaign_events(
    State(state): State<AppState>,
    AxumPath(campaign_id): AxumPath<String>,
) -> Response {
    let store = match state.settings.clone() {
        Some(s) => s,
        None => {
            return (
                StatusCode::NOT_IMPLEMENTED,
                Json(serde_json::json!({ "detail": "未配置 --resources-db / --catalog-key" })),
            )
                .into_response();
        }
    };
    let s = stream::unfold(
        (store, campaign_id, None::<(String, i64)>),
        |(store, id, last_state)| async move {
            loop {
                if last_state.as_ref().is_some_and(|(s, _)| s == "__done__") {
                    return None;
                }
                let store_poll = store.clone();
                let id_poll = id.clone();
                let snapshot = tokio::task::spawn_blocking(move || {
                    store_poll.get(KIND_CAMPAIGN, &id_poll).ok().flatten()
                })
                .await
                .ok()
                .flatten();
                let Some(row) = snapshot else {
                    let data = serde_json::json!({ "campaign_id": id, "status": "deleted" });
                    let ev = Event::default().event("deleted").data(data.to_string());
                    // 返回一次事件后结束流
                    return Some((
                        Ok::<Event, Infallible>(ev),
                        (store, id, Some(("__done__".to_owned(), -1))),
                    ));
                };
                let status = row
                    .data
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("pending")
                    .to_owned();
                let key = (status.clone(), row.version);
                if last_state.as_ref() != Some(&key) {
                    let data = serde_json::json!({
                        "campaign_id": id,
                        "status": status,
                        "version": row.version,
                        "targets_count": row.data.get("targets").and_then(Value::as_array).map_or(0, Vec::len),
                    });
                    let ev = Event::default().event("status").data(data.to_string());
                    let next_key = if matches!(status.as_str(), "stopped" | "completed" | "failed")
                    {
                        Some(("__done__".to_owned(), row.version))
                    } else {
                        Some(key)
                    };
                    return Some((Ok::<Event, Infallible>(ev), (store, id, next_key)));
                }
                tokio::time::sleep(Duration::from_millis(800)).await;
            }
        },
    );
    Sse::new(s)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("ping"),
        )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_and_filename_sanitization() {
        assert_eq!(csv_escape("=cmd|' /C calc'!A0"), "'=cmd|' /C calc'!A0");
        assert_eq!(csv_escape("hello, \"world\""), "\"hello, \"\"world\"\"\"");
        assert_eq!(csv_escape("example.com"), "example.com");
        assert_eq!(sanitize_filename_segment("a/../b\r\n\"c"), "a_.._b___c");
        assert_eq!(sanitize_filename_segment("..."), "export");
    }
}
