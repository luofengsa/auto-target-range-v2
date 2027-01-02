// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 4 基础：原生会话创建、状态控制（pause/resume/stop/rename/model）、消息追加与审计落盘。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    extract::{Path as AxumPath, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::Value;

use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct CreateSessionPayload {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub mission: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub model: String,
}

fn default_mode() -> String {
    "src".to_owned()
}

#[derive(Debug, Deserialize)]
pub struct PatchSessionPayload {
    pub title: Option<String>,
    pub project_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SessionModelPayload {
    #[serde(default)]
    pub model: String,
}

#[derive(Debug, Deserialize)]
pub struct MessagePayload {
    pub content: String,
    #[serde(default)]
    pub message_id: String,
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn workspace_session_dir(state: &AppState, session_id: &str) -> Result<PathBuf, Response> {
    let Some(reader) = &state.workspace else {
        return Err((
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response());
    };
    if session_id.is_empty()
        || session_id.contains("..")
        || session_id.contains('/')
        || session_id.contains('\\')
    {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "无效的会话 ID" })),
        )
            .into_response());
    }
    let dir = reader.root().join("sessions").join(session_id);
    if !dir.is_dir() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id}") })),
        )
            .into_response());
    }
    Ok(dir)
}

fn append_audit(dir: &Path, event_type: &str, actor: &str, payload: Value) {
    let path = dir.join("audit.jsonl");
    let record = serde_json::json!({
        "ts": now_secs(),
        "type": event_type,
        "agent": actor,
        "data": payload,
    });
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let line = format!("{record}\n");
        let _ = file.write_all(line.as_bytes());
    }
}

fn read_meta(dir: &Path) -> Value {
    std::fs::read_to_string(dir.join("session.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

fn write_meta(dir: &Path, value: &Value) -> Result<(), Response> {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    crate::db::write_atomic(&dir.join("session.json"), text.as_bytes()).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": e.to_string() })),
        )
            .into_response()
    })
}

pub async fn create_session(
    State(state): State<AppState>,
    Json(payload): Json<CreateSessionPayload>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let now = now_secs();
    let seq = {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SESS_SEQ: AtomicU64 = AtomicU64::new(0);
        SESS_SEQ.fetch_add(1, Ordering::Relaxed)
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let session_id = format!("sess_{nanos}_{seq}");
    let dir = reader.root().join("sessions").join(&session_id);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": e.to_string() })),
        )
            .into_response();
    }
    let meta = serde_json::json!({
        "session_id": session_id,
        "mode": payload.mode,
        "title": payload.title,
        "target": payload.target,
        "mission": payload.mission,
        "project_id": payload.project_id,
        "model": payload.model,
        "status": "running",
        "phase": "planning",
        "paused": false,
        "rounds": 0,
        "tokens": 0,
        "cost_usd": 0.0,
        "created_at": now,
    });
    if let Err(resp) = write_meta(&dir, &meta) {
        return resp;
    }
    append_audit(
        &dir,
        "session.created",
        "server",
        serde_json::json!({ "mode": payload.mode, "target": payload.target }),
    );
    (StatusCode::CREATED, Json(meta)).into_response()
}

pub async fn delete_session(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    state.traffic_proxies.stop(&session_id);
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => Json(serde_json::json!({ "deleted": session_id })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn patch_session(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
    Json(payload): Json<PatchSessionPayload>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let mut meta = read_meta(&dir);
    if let Some(obj) = meta.as_object_mut() {
        if let Some(title) = payload.title {
            obj.insert("title".to_owned(), Value::String(title));
        }
        if let Some(pid) = payload.project_id {
            obj.insert("project_id".to_owned(), Value::String(pid));
        }
    }
    if let Err(resp) = write_meta(&dir, &meta) {
        return resp;
    }
    Json(meta).into_response()
}

pub async fn set_session_model(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
    Json(payload): Json<SessionModelPayload>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let mut meta = read_meta(&dir);
    if let Some(obj) = meta.as_object_mut() {
        obj.insert("model".to_owned(), Value::String(payload.model));
    }
    if let Err(resp) = write_meta(&dir, &meta) {
        return resp;
    }
    Json(meta).into_response()
}

pub async fn control_session(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
    action: &'static str,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let mut meta = read_meta(&dir);
    if let Some(obj) = meta.as_object_mut() {
        match action {
            "pause" => {
                obj.insert("paused".to_owned(), Value::Bool(true));
            }
            "resume" => {
                obj.insert("paused".to_owned(), Value::Bool(false));
            }
            "stop" => {
                obj.insert("status".to_owned(), Value::String("stopped".to_owned()));
                obj.insert("paused".to_owned(), Value::Bool(false));
            }
            _ => {}
        }
    }
    if let Err(resp) = write_meta(&dir, &meta) {
        return resp;
    }
    append_audit(
        &dir,
        &format!("session.{action}"),
        "user",
        serde_json::json!({}),
    );
    Json(meta).into_response()
}

#[derive(Debug, Deserialize)]
pub struct ApprovalDecisionPayload {
    pub allow: bool,
}

#[derive(Debug, Deserialize)]
pub struct QuestionAnswerPayload {
    pub choice: Option<i64>,
    pub choices: Option<Vec<i64>>,
    #[serde(default)]
    pub text: String,
}

pub async fn post_message(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
    Json(payload): Json<MessagePayload>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    append_audit(
        &dir,
        "user.message",
        "user",
        serde_json::json!({
            "message_id": payload.message_id,
            "content": payload.content,
        }),
    );
    Json(serde_json::json!({ "ok": true, "session_id": session_id })).into_response()
}

/// 裁决待审批高风险动作（`POST /api/sessions/{id}/approvals/{approval_id}`）。
pub async fn decide_approval(
    State(state): State<AppState>,
    AxumPath((session_id, approval_id)): AxumPath<(String, String)>,
    Json(payload): Json<ApprovalDecisionPayload>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let mut meta = read_meta(&dir);
    let mut approved_sig: Option<String> = None;
    let mut removed = false;
    if let Some(arr) = meta
        .get_mut("pending_approvals")
        .and_then(Value::as_array_mut)
    {
        let before = arr.len();
        arr.retain(|item| {
            let id = item
                .get("approval_id")
                .or_else(|| item.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if id == approval_id {
                let sig = item
                    .get("signature")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| {
                        let tool = item.get("tool").and_then(Value::as_str)?;
                        let args = item.get("args").unwrap_or(&Value::Null);
                        Some(crate::orchestrator::approval_signature(tool, args))
                    });
                approved_sig = sig;
                false
            } else {
                true
            }
        });
        removed = arr.len() < before;
    }
    if !removed {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("审批项不存在：{approval_id}") })),
        )
            .into_response();
    }
    if payload.allow
        && let Some(sig) = approved_sig
        && let Some(obj) = meta.as_object_mut()
    {
        let entry = obj
            .entry("approved_tools".to_owned())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(arr) = entry.as_array_mut()
            && !arr.iter().any(|item| item.as_str() == Some(sig.as_str()))
        {
            arr.push(Value::String(sig));
        }
    }
    if let Err(resp) = write_meta(&dir, &meta) {
        return resp;
    }
    append_audit(
        &dir,
        "approval.decided",
        "user",
        serde_json::json!({
            "approval_id": approval_id,
            "allow": payload.allow,
        }),
    );
    Json(serde_json::json!({
        "ok": true,
        "approval_id": approval_id,
        "allow": payload.allow,
    }))
    .into_response()
}

/// 回答 Agent 提问（`POST /api/sessions/{id}/questions/{question_id}`）。
pub async fn answer_question(
    State(state): State<AppState>,
    AxumPath((session_id, question_id)): AxumPath<(String, String)>,
    Json(payload): Json<QuestionAnswerPayload>,
) -> Response {
    if payload.choice.is_none()
        && payload.choices.as_ref().is_none_or(Vec::is_empty)
        && payload.text.trim().is_empty()
    {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "请选择选项或填写答复" })),
        )
            .into_response();
    }
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let mut meta = read_meta(&dir);
    let mut removed = false;
    if let Some(arr) = meta
        .get_mut("pending_questions")
        .and_then(Value::as_array_mut)
    {
        let before = arr.len();
        arr.retain(|item| {
            let id = item
                .get("question_id")
                .or_else(|| item.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            id != question_id
        });
        removed = arr.len() < before;
    }
    if !removed {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("提问项不存在：{question_id}") })),
        )
            .into_response();
    }
    if let Err(resp) = write_meta(&dir, &meta) {
        return resp;
    }
    append_audit(
        &dir,
        "question.answered",
        "user",
        serde_json::json!({
            "question_id": question_id,
            "choice": payload.choice,
            "choices": payload.choices,
            "text": payload.text,
        }),
    );
    Json(serde_json::json!({
        "ok": true,
        "question_id": question_id,
    }))
    .into_response()
}

#[derive(Debug, Deserialize)]
pub struct SideSessionPayload {
    pub actor: String,
    #[serde(default)]
    pub task_id: String,
    pub mission: String,
}

/// 发起子 Agent 旁路会话（`POST /api/sessions/{id}/agent-sessions`）。
pub async fn create_side_session(
    State(state): State<AppState>,
    AxumPath(parent_id): AxumPath<String>,
    Json(payload): Json<SideSessionPayload>,
) -> Response {
    let parent_dir = match workspace_session_dir(&state, &parent_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let now = now_secs();
    let seq = {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SIDE_SESS_SEQ: AtomicU64 = AtomicU64::new(0);
        SIDE_SESS_SEQ.fetch_add(1, Ordering::Relaxed)
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let side_id = format!("side_{nanos}_{seq}");
    let dir = reader.root().join("sessions").join(&side_id);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": e.to_string() })),
        )
            .into_response();
    }
    let meta = serde_json::json!({
        "session_id": side_id,
        "parent_session_id": parent_id,
        "actor": payload.actor,
        "task_id": payload.task_id,
        "title": format!("[{}] {}", payload.actor, payload.mission.chars().take(32).collect::<String>()),
        "mission": payload.mission,
        "status": "running",
        "phase": "side",
        "paused": false,
        "created_at": now,
    });
    if let Err(resp) = write_meta(&dir, &meta) {
        return resp;
    }
    append_audit(
        &parent_dir,
        "agent.side_session",
        &payload.actor,
        serde_json::json!({ "side_session_id": side_id, "mission": payload.mission }),
    );
    (StatusCode::CREATED, Json(meta)).into_response()
}

/// 查询会话存储占用（`GET /api/sessions/{id}/storage`）。
pub async fn get_storage(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let total_bytes = dir_size_bytes(&dir);
    Json(serde_json::json!({
        "session_id": session_id,
        "total_bytes": total_bytes,
        "total_mb": (total_bytes as f64) / (1024.0 * 1024.0),
    }))
    .into_response()
}

/// 清理会话缓存文件（`POST /api/sessions/{id}/storage/cleanup`）。
pub async fn cleanup_storage(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let cache_dir = dir.join("cache");
    let freed = if cache_dir.is_dir() {
        let size = dir_size_bytes(&cache_dir);
        let _ = std::fs::remove_dir_all(&cache_dir);
        size
    } else {
        0
    };
    Json(serde_json::json!({
        "ok": true,
        "session_id": session_id,
        "freed_bytes": freed,
    }))
    .into_response()
}

/// 列出后台任务（`GET /api/sessions/{id}/background-tasks`）。
pub async fn list_background_tasks(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let meta = read_meta(&dir);
    let jobs = meta
        .get("background_tasks")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    Json(serde_json::json!({ "items": jobs })).into_response()
}

/// 停止后台任务（`POST /api/sessions/{id}/background-tasks/{job_id}/stop`）。
pub async fn stop_background_task(
    State(state): State<AppState>,
    AxumPath((session_id, job_id)): AxumPath<(String, String)>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let mut meta = read_meta(&dir);
    if let Some(arr) = meta
        .get_mut("background_tasks")
        .and_then(Value::as_array_mut)
    {
        for job in arr.iter_mut() {
            if job.get("id").and_then(Value::as_str) == Some(job_id.as_str())
                && let Some(obj) = job.as_object_mut()
            {
                obj.insert("status".to_owned(), Value::String("stopped".to_owned()));
            }
        }
    }
    let _ = write_meta(&dir, &meta);
    append_audit(
        &dir,
        "background_task.stopped",
        "user",
        serde_json::json!({ "job_id": job_id }),
    );
    Json(serde_json::json!({ "ok": true, "job_id": job_id })).into_response()
}

#[derive(Debug, Deserialize)]
pub struct RunDagPayload {
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
}

/// 尝试从 `settings` 与 `session.json` 自动解析 `base_url` / `api_key` / `model` / `provider_type`。
fn resolve_model_credentials(
    state: &AppState,
    session_dir: &Path,
    payload: &RunDagPayload,
) -> (String, String, String, String) {
    let meta = read_meta(session_dir);
    let mut model = payload.model.trim().to_owned();
    if model.is_empty() {
        model = meta
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
    }
    let mut base_url = payload.base_url.trim().to_owned();
    let mut api_key = payload.api_key.trim().to_owned();
    let mut provider_type = String::new();

    if (base_url.is_empty() || api_key.is_empty() || model.is_empty())
        && let Some(store) = &state.settings
    {
        let mut provider_name = String::new();
        if let Some((p, m)) = model.split_once(':') {
            provider_name = p.to_owned();
            model = m.to_owned();
        } else if let Ok(models) = store.list("model_entry")
            && let Some(found) = models.iter().find(|r| {
                r.data.get("model").and_then(Value::as_str) == Some(model.as_str())
                    || model.is_empty()
            })
        {
            if model.is_empty() {
                model = found
                    .data
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
            }
            provider_name = found
                .data
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
        }
        if let Ok(providers) = store.list("model_provider") {
            let chosen = if !provider_name.is_empty() {
                providers.iter().find(|r| r.id == provider_name)
            } else {
                providers.first()
            };
            if let Some(p) = chosen {
                provider_type = p
                    .data
                    .get("provider")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                if base_url.is_empty() {
                    base_url = p
                        .data
                        .get("base_url")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                }
                if api_key.is_empty() {
                    api_key = p
                        .data
                        .get("api_key")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                }
            }
        }
    }
    (base_url, api_key, model, provider_type)
}

/// 收集当前已启用的 MCP / Skill 摘要，并按任务目标通过 FTS5 检索最相关的经验规则注入提示词。
fn build_resource_context(state: &AppState, mission_hint: &str) -> String {
    let mut parts = Vec::new();
    if let Some(store) = &state.settings {
        if let Ok(mcps) = store.list("mcp") {
            let enabled: Vec<String> = mcps
                .into_iter()
                .filter(|r| r.data.get("enabled").and_then(Value::as_bool) != Some(false))
                .map(|r| {
                    let transport = r
                        .data
                        .get("url")
                        .and_then(Value::as_str)
                        .map(|u| format!("http:{u}"))
                        .or_else(|| {
                            r.data
                                .get("command")
                                .and_then(Value::as_str)
                                .map(|c| format!("stdio:{c}"))
                        })
                        .unwrap_or_default();
                    if transport.is_empty() {
                        r.id
                    } else {
                        format!("{} ({transport})", r.id)
                    }
                })
                .collect();
            if !enabled.is_empty() {
                parts.push(format!("已启用 MCP：{}", enabled.join(", ")));
            }
        }
        if let Ok(skills) = store.list("skill") {
            let needle = mission_hint.trim().to_lowercase();
            let mut matched: Vec<String> = Vec::new();
            let mut all_enabled: Vec<String> = Vec::new();
            for r in skills
                .into_iter()
                .filter(|r| r.data.get("enabled").and_then(Value::as_bool) != Some(false))
            {
                let desc = r
                    .data
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let domain = r
                    .data
                    .get("domain")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let is_match = !needle.is_empty()
                    && (r.id.to_lowercase().contains(&needle)
                        || (!domain.is_empty() && needle.contains(&domain.to_lowercase()))
                        || needle.split_whitespace().any(|tok| {
                            tok.len() >= 2
                                && (r.id.to_lowercase().contains(tok)
                                    || desc.to_lowercase().contains(tok))
                        }));
                if is_match && matched.len() < 5 {
                    if desc.is_empty() {
                        matched.push(format!("- {}", r.id));
                    } else {
                        matched.push(format!("- {}：{desc}", r.id));
                    }
                }
                all_enabled.push(r.id);
            }
            if !matched.is_empty() {
                parts.push(format!("匹配 Skills：\n{}", matched.join("\n")));
            } else if !all_enabled.is_empty() {
                let preview = all_enabled.into_iter().take(20).collect::<Vec<_>>();
                parts.push(format!("已启用 Skills（节选）：{}", preview.join(", ")));
            }
        }
    }
    if let Some(reader) = &state.workspace
        && !mission_hint.trim().is_empty()
    {
        let related = reader.search_experience(mission_hint, 5);
        if !related.is_empty() {
            let lines: Vec<String> = related
                .iter()
                .filter_map(|v| v.get("insight").and_then(Value::as_str))
                .map(|s| format!("- {s}"))
                .collect();
            if !lines.is_empty() {
                parts.push(format!("相关经验参考：\n{}", lines.join("\n")));
            }
        }
    }
    parts.join("\n")
}

/// 触发当前会话的原生 Rust DAG 编排执行（`POST /api/sessions/{id}/run`）。
pub async fn trigger_dag_run(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
    payload: Option<Json<RunDagPayload>>,
) -> Response {
    let dir = match workspace_session_dir(&state, &session_id) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let Some(_run_guard) = state.try_acquire_run(&session_id) else {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "detail": "当前会话已有任务正在运行" })),
        )
            .into_response();
    };
    let req = payload.map(|Json(p)| p).unwrap_or(RunDagPayload {
        base_url: String::new(),
        api_key: String::new(),
        model: String::new(),
    });
    let (base_url, api_key, model, provider_type) = resolve_model_credentials(&state, &dir, &req);
    if base_url.is_empty() || model.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "未找到可用模型配置，请先在模型设置中添加供应商与模型" })),
        )
            .into_response();
    }
    let mut dag = match crate::dag::TaskGraph::load_from_session(&dir) {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({ "detail": e.to_string() })),
            )
                .into_response();
        }
    };
    let meta = read_meta(&dir);
    let mission_hint = meta
        .get("mission")
        .or_else(|| meta.get("target"))
        .or_else(|| meta.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let mode = meta
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let ctx = crate::orchestrator::RunContext {
        provider_type,
        extra_context: build_resource_context(&state, mission_hint),
        mode,
    };
    match crate::orchestrator::run_dag_with_context(
        &dir, &mut dag, &base_url, &api_key, &model, &ctx,
    )
    .await
    {
        Ok(reports) => Json(serde_json::json!({
            "ok": true,
            "session_id": session_id,
            "executed": reports,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": e.to_string() })),
        )
            .into_response(),
    }
}

fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            total += p.metadata().map(|m| m.len()).unwrap_or(0);
        } else if p.is_dir() {
            total += dir_size_bytes(&p);
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queries::WorkspaceReader;

    #[tokio::test]
    async fn decide_approval_allow_records_approved_tools_and_audits() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-sessions-mgr-approval");
        let _ = std::fs::remove_dir_all(&root);
        let session_id = "sess_appr_test";
        let dir = root.join("sessions").join(session_id);
        std::fs::create_dir_all(&dir).unwrap();
        let sig = r#"run_command:{"program":"echo"}"#;
        std::fs::write(
            dir.join("session.json"),
            serde_json::json!({
                "session_id": session_id,
                "mode": "src",
                "pending_approvals": [{
                    "approval_id": "appr_1",
                    "tool": "run_command",
                    "args": r#"{"program":"echo"}"#,
                    "signature": sig,
                    "created_at": 1.0
                }]
            })
            .to_string(),
        )
        .unwrap();

        let state = AppState {
            db: None,
            settings: None,
            auth: None,
            workspace: Some(WorkspaceReader::new(root.clone())),
            resources: crate::system_resources::ResourceMonitor::new(),
            traffic_proxies: crate::traffic_proxy::ProxyRegistry::new(),
            active_runs: std::sync::Arc::new(std::sync::Mutex::new(
                std::collections::HashSet::new(),
            )),
            enforce_loopback_host: true,
        };
        let resp = decide_approval(
            State(state),
            AxumPath((session_id.to_owned(), "appr_1".to_owned())),
            Json(ApprovalDecisionPayload { allow: true }),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::OK);

        let meta = read_meta(&dir);
        assert!(
            meta.get("pending_approvals")
                .and_then(Value::as_array)
                .unwrap()
                .is_empty()
        );
        let approved = meta
            .get("approved_tools")
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(approved.len(), 1);
        assert_eq!(approved[0].as_str(), Some(sig));

        let audit = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
        assert!(audit.contains("approval.decided"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
