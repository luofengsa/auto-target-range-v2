// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 1 完整只读/管理查询：`sessions` 列表与详情（`vulnerabilities`/`state`/`deliverables`/`report`）、
//! `experience` 列表与删除、`traffic` 目录与单会话记录、`dashboard`。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::{
    Json,
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::Value;

use crate::AppState;

mod experience;

pub use experience::*;

#[derive(Debug, Clone)]
pub struct WorkspaceReader {
    root: Arc<PathBuf>,
    knowledge_db: Arc<std::sync::Mutex<Option<crate::db::SqliteHandle>>>,
}

#[derive(Debug, Deserialize)]
pub struct TrafficQuery {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub errors_only: bool,
    #[serde(default = "default_traffic_limit")]
    pub limit: usize,
}

#[derive(Debug, Deserialize)]
pub struct ExperienceQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default = "default_experience_limit")]
    pub limit: usize,
}

fn default_experience_limit() -> usize {
    200
}

/// 为 `experience_insights` 建好 FTS5 虚表与增删改同步触发器，并自动回填历史条目。
pub fn ensure_experience_fts(conn: &Connection) -> rusqlite::Result<()> {
    crate::db::configure_sqlite(conn);
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS experience_fts USING fts5(
            insight_id UNINDEXED,
            insight,
            context,
            tokenize='unicode61'
        );
        CREATE TRIGGER IF NOT EXISTS experience_ai AFTER INSERT ON experience_insights BEGIN
            INSERT INTO experience_fts(insight_id, insight, context)
            VALUES (new.insight_id, new.insight, COALESCE(new.context, ''));
        END;
        CREATE TRIGGER IF NOT EXISTS experience_ad AFTER DELETE ON experience_insights BEGIN
            DELETE FROM experience_fts WHERE insight_id = old.insight_id;
        END;
        CREATE TRIGGER IF NOT EXISTS experience_au AFTER UPDATE ON experience_insights BEGIN
            DELETE FROM experience_fts WHERE insight_id = old.insight_id;
            INSERT INTO experience_fts(insight_id, insight, context)
            VALUES (new.insight_id, new.insight, COALESCE(new.context, ''));
        END;",
    )?;
    let main_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM experience_insights", [], |r| r.get(0))
        .unwrap_or(0);
    let fts_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM experience_fts", [], |r| r.get(0))
        .unwrap_or(0);
    if main_count > 0 && fts_count == 0 {
        conn.execute(
            "INSERT INTO experience_fts(insight_id, insight, context)
             SELECT insight_id, insight, COALESCE(context, '') FROM experience_insights",
            [],
        )?;
    }
    Ok(())
}

/// 将用户输入安全包装为 FTS5 短语查询，避免特殊标点导致语法错误。
fn build_fts_query(raw: &str) -> String {
    raw.split_whitespace()
        .map(|tok| format!("\"{}\"", tok.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

fn default_traffic_limit() -> usize {
    50
}

impl WorkspaceReader {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: Arc::new(root.as_ref().to_path_buf()),
            knowledge_db: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    /// 懒加载并复用工作区 `knowledge.db` 的持久化 `SqliteHandle`；
    /// 文件被外部删除且 `create_if_missing == false` 时自动清空缓存并返回 `Ok(None)`。
    pub(super) fn knowledge_handle(
        &self,
        create_if_missing: bool,
    ) -> Result<Option<crate::db::SqliteHandle>, String> {
        let db_path = self.root.join("knowledge.db");
        let exists = db_path.is_file();
        let mut guard = self.knowledge_db.lock().unwrap_or_else(|e| e.into_inner());
        if !exists && !create_if_missing {
            *guard = None;
            return Ok(None);
        }
        if let Some(handle) = guard.as_ref() {
            return Ok(Some(handle.clone()));
        }
        if create_if_missing && !exists {
            let _ = std::fs::create_dir_all(self.root.as_path());
        }
        let handle = crate::db::SqliteHandle::open(&db_path).map_err(|e| e.to_string())?;
        *guard = Some(handle.clone());
        Ok(Some(handle))
    }

    pub fn root(&self) -> &Path {
        self.root.as_path()
    }

    fn session_dir(&self, session_id: &str) -> Option<PathBuf> {
        if session_id.is_empty()
            || session_id.contains("..")
            || session_id.contains('/')
            || session_id.contains('\\')
        {
            return None;
        }
        let sessions_root = self.root.join("sessions");
        let dir = sessions_root.join(session_id);
        if !dir.is_dir() {
            return None;
        }
        crate::api_error::ensure_within_root(&sessions_root, &dir).ok()
    }

    /// 读取工作区 `sessions/` 目录下的会话摘要（按创建时间倒序）。
    pub fn list_sessions(&self) -> Vec<Value> {
        let dir = self.root.join("sessions");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut sessions = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let session_id = entry.file_name().to_string_lossy().to_string();
            sessions.push(read_session_meta(&path, &session_id));
        }
        sessions.sort_by(|a, b| {
            let ta = a.get("created_at").and_then(Value::as_f64).unwrap_or(0.0);
            let tb = b.get("created_at").and_then(Value::as_f64).unwrap_or(0.0);
            tb.partial_cmp(&ta).unwrap_or(std::cmp::Ordering::Equal)
        });
        sessions
    }

    pub fn session_detail(&self, session_id: &str) -> Option<Value> {
        let dir = self.session_dir(session_id)?;
        let mut meta = read_session_meta(&dir, session_id);
        let findings = read_json_array(&dir.join("findings.json"));
        let tasks = read_json_array(&dir.join("tasks.json"));
        let vulns = read_json_array(&dir.join("vulnerabilities.json"));
        let flags = read_json_array(&dir.join("flags.json"));
        if let Some(obj) = meta.as_object_mut() {
            obj.entry("findings".to_owned())
                .or_insert_with(|| Value::Array(findings));
            obj.entry("tasks".to_owned())
                .or_insert_with(|| Value::Array(tasks));
            obj.entry("vulnerabilities".to_owned())
                .or_insert_with(|| Value::Array(vulns));
            obj.entry("flags".to_owned())
                .or_insert_with(|| Value::Array(flags));
            obj.entry("pending_approvals".to_owned())
                .or_insert_with(|| Value::Array(Vec::new()));
            obj.entry("pending_questions".to_owned())
                .or_insert_with(|| Value::Array(Vec::new()));
        }
        Some(meta)
    }

    pub fn session_deliverables(&self, session_id: &str) -> Option<Vec<Value>> {
        let dir = self.session_dir(session_id)?;
        let deliv_dir = dir.join("deliverables");
        let Ok(entries) = std::fs::read_dir(&deliv_dir) else {
            return Some(Vec::new());
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let name = entry.file_name().to_string_lossy().to_string();
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(serde_json::json!({
                    "name": name,
                    "path": name,
                    "size": size,
                }));
            }
        }
        Some(out)
    }

    pub fn session_report(&self, session_id: &str) -> Option<String> {
        let dir = self.session_dir(session_id)?;
        for candidate in ["report.md", "REPORT.md", "deliverables/report.md"] {
            let path = dir.join(candidate);
            if let Ok(text) = std::fs::read_to_string(&path)
                && !text.trim().is_empty()
            {
                return Some(text);
            }
        }
        Some(String::new())
    }

    /// 构造可导出的会话 Markdown 交付报告：优先返回已有报告文件，
    /// 若尚未生成则自动汇总 `session.json`、`tasks.json` 与 `audit.jsonl` 生成结构化报告。
    pub fn build_session_report_markdown(&self, session_id: &str) -> Option<String> {
        let existing = self.session_report(session_id)?;
        if !existing.trim().is_empty() {
            return Some(existing);
        }
        let dir = self.session_dir(session_id)?;
        let meta = read_session_meta(&dir, session_id);
        let title = meta
            .get("title")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(session_id);
        let mode = meta.get("mode").and_then(Value::as_str).unwrap_or("-");
        let status = meta.get("status").and_then(Value::as_str).unwrap_or("-");
        let target = meta.get("target").and_then(Value::as_str).unwrap_or("-");
        let mission = meta.get("mission").and_then(Value::as_str).unwrap_or("");
        let rounds = meta.get("rounds").and_then(Value::as_u64).unwrap_or(0);
        let tokens = meta.get("tokens").and_then(Value::as_u64).unwrap_or(0);
        let prompt_tokens = meta
            .get("prompt_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let completion_tokens = meta
            .get("completion_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);

        let mut md = String::new();
        md.push_str(&format!("# {title}\n\n"));
        md.push_str("## 会话概览\n\n");
        md.push_str("| 字段 | 内容 |\n| :--- | :--- |\n");
        md.push_str(&format!("| 会话 ID | `{session_id}` |\n"));
        md.push_str(&format!("| 运行模式 | `{mode}` |\n"));
        md.push_str(&format!("| 当前状态 | `{status}` |\n"));
        md.push_str(&format!("| 目标地址 | {target} |\n"));
        md.push_str(&format!(
            "| 执行轮次 / Token | {rounds} 轮 · {tokens} tokens（Prompt {prompt_tokens} / Completion {completion_tokens}） |\n\n"
        ));
        if !mission.trim().is_empty() {
            md.push_str("### 任务说明\n\n");
            md.push_str(mission.trim());
            md.push_str("\n\n");
        }

        md.push_str("## DAG 任务节点\n\n");
        let tasks_val = std::fs::read_to_string(dir.join("tasks.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let nodes = tasks_val.as_ref().and_then(|v| {
            v.get("nodes")
                .and_then(Value::as_array)
                .or_else(|| v.as_array())
        });
        if let Some(arr) = nodes
            && !arr.is_empty()
        {
            for node in arr {
                let nid = node.get("id").and_then(Value::as_str).unwrap_or("-");
                let ntitle = node.get("title").and_then(Value::as_str).unwrap_or("-");
                let nstatus = node.get("status").and_then(Value::as_str).unwrap_or("-");
                let agent = node.get("agent").and_then(Value::as_str).unwrap_or("-");
                let output = node
                    .get("output")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                md.push_str(&format!(
                    "### [{nstatus}] `{nid}` · {ntitle}（{agent}）\n\n"
                ));
                if !output.is_empty() {
                    md.push_str(output);
                    md.push_str("\n\n");
                }
            }
        } else {
            md.push_str("_暂无 DAG 任务节点记录。_\n\n");
        }

        md.push_str("## 审计事件摘要\n\n");
        let mut audit_count = 0usize;
        if let Ok(audit_text) = std::fs::read_to_string(dir.join("audit.jsonl")) {
            let lines: Vec<&str> = audit_text
                .lines()
                .filter(|l| !l.trim().is_empty())
                .collect();
            audit_count = lines.len();
            for line in lines.iter().rev().take(30).rev() {
                if let Ok(v) = serde_json::from_str::<Value>(line) {
                    let kind = v.get("type").and_then(Value::as_str).unwrap_or("event");
                    let actor = v.get("agent").and_then(Value::as_str).unwrap_or("-");
                    md.push_str(&format!("- `{kind}`（{actor}）\n"));
                }
            }
        }
        if audit_count == 0 {
            md.push_str("_暂无审计事件。_\n");
        } else {
            md.push_str(&format!(
                "\n> 共记录 {audit_count} 条审计事件（上方最多展示最近 30 条）。\n"
            ));
        }
        Some(md)
    }

    /// 读取会话 `traffic.db`（若存在）中的 HTTP 记录。
    pub fn session_traffic(&self, session_id: &str, query: &TrafficQuery) -> Option<Vec<Value>> {
        let dir = self.session_dir(session_id)?;
        let db_path = dir.join("traffic.db");
        if !db_path.is_file() {
            return Some(Vec::new());
        }
        let Ok(conn) = Connection::open(&db_path) else {
            return Some(Vec::new());
        };
        crate::db::configure_sqlite(&conn);
        let mut stmt = match conn.prepare(
            "SELECT id, method, url, status, duration_ms, created_at
             FROM requests ORDER BY id DESC LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(_) => return Some(Vec::new()),
        };
        let limit = query.limit.clamp(1, 200) as i64;
        let needle = query.query.trim().to_lowercase();
        let rows: Vec<Value> = stmt
            .query_map(params![limit], |row| {
                let id = row.get::<_, i64>(0)?;
                let method = row.get::<_, String>(1).unwrap_or_default();
                let url = row.get::<_, String>(2).unwrap_or_default();
                let status = row.get::<_, i64>(3).unwrap_or(0);
                let duration_ms = row.get::<_, f64>(4).unwrap_or(0.0);
                let created_at = row.get::<_, f64>(5).unwrap_or(0.0);
                Ok(serde_json::json!({
                    "id": id,
                    "method": method,
                    "url": url,
                    "status": status,
                    "duration_ms": duration_ms,
                    "created_at": created_at,
                }))
            })
            .map(|iter| {
                iter.flatten()
                    .filter(|item| {
                        if query.errors_only && item["status"].as_i64().unwrap_or(0) < 400 {
                            return false;
                        }
                        if needle.is_empty() {
                            return true;
                        }
                        item["url"]
                            .as_str()
                            .unwrap_or("")
                            .to_lowercase()
                            .contains(&needle)
                            || item["method"]
                                .as_str()
                                .unwrap_or("")
                                .to_lowercase()
                                .contains(&needle)
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(rows)
    }

    /// 从指定字节偏移读取会话 `audit.jsonl` 新增行（支撑 Phase 3 SSE 断点续传）。
    pub fn read_event_lines(&self, session_id: &str, offset: u64) -> Option<(Vec<String>, u64)> {
        use std::io::{Read, Seek, SeekFrom};
        let dir = self.session_dir(session_id)?;
        let path = dir.join("audit.jsonl");
        let mut file = std::fs::File::open(path).ok()?;
        let len = file.metadata().ok()?.len();
        if offset >= len {
            return Some((Vec::new(), len));
        }
        const INITIAL_WINDOW: u64 = 65_536;
        const MAX_WINDOW: u64 = 4 * 1024 * 1024;
        let mut window = INITIAL_WINDOW;
        let buf = loop {
            file.seek(SeekFrom::Start(offset)).ok()?;
            let mut chunk = Vec::with_capacity((len - offset).min(window) as usize);
            file.by_ref().take(window).read_to_end(&mut chunk).ok()?;
            let at_eof = offset + (chunk.len() as u64) >= len;
            if at_eof || chunk.contains(&b'\n') || window >= MAX_WINDOW {
                break chunk;
            }
            window = (window * 2).min(MAX_WINDOW);
        };
        let at_eof = offset + (buf.len() as u64) >= len;
        let slice = if at_eof {
            &buf[..]
        } else {
            // 未到文件末尾时只消费到最后一个换行符，防止截断半行 JSONL 或多字节 UTF-8 字符
            match buf.iter().rposition(|&b| b == b'\n') {
                Some(pos) => &buf[..=pos],
                None => {
                    // 单行超过 MAX_WINDOW，跳过该超长片段避免 SSE 永远停在同一偏移量卡死
                    return Some((Vec::new(), offset + (buf.len() as u64)));
                }
            }
        };
        let text = String::from_utf8_lossy(slice);
        let consumed = slice.len() as u64;
        let lines: Vec<String> = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_owned)
            .collect();
        Some((lines, offset + consumed))
    }
}

fn read_session_meta(dir: &Path, session_id: &str) -> Value {
    let meta_path = dir.join("session.json");
    if let Ok(text) = std::fs::read_to_string(&meta_path)
        && let Ok(mut value) = serde_json::from_str::<Value>(&text)
    {
        if let Some(obj) = value.as_object_mut() {
            obj.entry("session_id".to_owned())
                .or_insert_with(|| Value::String(session_id.to_owned()));
        }
        return value;
    }
    serde_json::json!({
        "session_id": session_id,
        "title": "",
        "status": "unknown",
    })
}

fn read_json_array(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub async fn get_sessions(State(state): State<AppState>) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    Json(serde_json::json!({ "sessions": reader.list_sessions() })).into_response()
}

pub async fn get_session_detail(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    match reader.session_detail(&session_id) {
        Some(detail) => Json(detail).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id}") })),
        )
            .into_response(),
    }
}

pub async fn get_session_vulnerabilities(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    match reader.session_detail(&session_id) {
        Some(detail) => {
            let items = detail
                .get("vulnerabilities")
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new()));
            Json(serde_json::json!({ "items": items })).into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id}") })),
        )
            .into_response(),
    }
}

pub async fn get_session_state(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    match reader.session_detail(&session_id) {
        Some(detail) => Json(serde_json::json!({
            "flags": detail.get("flags").cloned().unwrap_or_else(|| Value::Array(Vec::new())),
            "status": detail.get("status").cloned().unwrap_or(Value::Null),
            "phase": detail.get("phase").cloned().unwrap_or(Value::Null),
        }))
        .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id}") })),
        )
            .into_response(),
    }
}

pub async fn get_session_deliverables(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    match reader.session_deliverables(&session_id) {
        Some(items) => Json(serde_json::json!({ "items": items })).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id}") })),
        )
            .into_response(),
    }
}

pub async fn get_session_report(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    match reader.build_session_report_markdown(&session_id) {
        Some(report) => Json(serde_json::json!({ "content": report })).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id}") })),
        )
            .into_response(),
    }
}

/// 导出会话完整 Markdown 报告（`GET /api/sessions/{session_id}/report.md`）。
pub async fn export_session_report_md(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let reader = reader.clone();
    let sid = session_id.clone();
    match crate::db::run_blocking(move || Ok(reader.build_session_report_markdown(&sid))).await {
        Ok(Some(md)) => {
            let safe = crate::api_error::sanitize_filename_segment(&session_id, "session");
            Response::builder()
                .status(StatusCode::OK)
                .header("content-type", "text/markdown; charset=utf-8")
                .header(
                    "content-disposition",
                    format!("attachment; filename=\"report_{safe}.md\""),
                )
                .body(axum::body::Body::from(md))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id}") })),
        )
            .into_response(),
        Err(err) => crate::api_error::internal_error("导出会话报告", err),
    }
}

pub async fn get_session_traffic(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
    Query(query): Query<TrafficQuery>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let reader = reader.clone();
    let session_id_resp = session_id.clone();
    match crate::db::run_blocking(move || Ok(reader.session_traffic(&session_id, &query))).await {
        Ok(Some(items)) => Json(serde_json::json!({ "items": items })).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id_resp}") })),
        )
            .into_response(),
        Err(err) => crate::api_error::internal_error("查询会话流量", err),
    }
}

pub async fn get_traffic_catalog(State(state): State<AppState>) -> Response {
    let sessions: Vec<Value> = state
        .workspace
        .as_ref()
        .map(|w| w.list_sessions())
        .unwrap_or_default()
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "session_id": s["session_id"],
                "title": s.get("title").cloned().unwrap_or(Value::String(String::new())),
                "project_id": s.get("project_id").cloned().unwrap_or(Value::String(String::new())),
                "status": s.get("status").cloned().unwrap_or(Value::String(String::new())),
                "available": true,
            })
        })
        .collect();
    Json(serde_json::json!({
        "projects": [{ "project_id": "*", "name": "全部项目", "session_count": sessions.len() }],
        "sessions": sessions,
        "coverage": "rust-phase1",
    }))
    .into_response()
}

pub async fn get_traffic_capabilities() -> Response {
    Json(serde_json::json!({
        "http_recording": true,
        "pcap_import": false,
        "engine": "spiritscout-server",
    }))
    .into_response()
}

pub async fn get_dashboard(State(state): State<AppState>) -> Response {
    let session_count = match state.workspace.clone() {
        Some(w) => crate::db::run_blocking(move || Ok(w.list_sessions().len()))
            .await
            .unwrap_or(0),
        None => 0,
    };
    let project_count = match state.db.as_ref() {
        Some(d) => d.list_projects_async().await.map(|v| v.len()).unwrap_or(0),
        None => 0,
    };
    let res = state.resources.snapshot();
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "sessions": session_count,
            "projects": project_count,
            "resources": res,
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sessions_detail_deliverables_report_and_experience() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-queries");
        let _ = std::fs::remove_dir_all(&dir);
        let sess_dir = dir.join("sessions/sess-1");
        std::fs::create_dir_all(sess_dir.join("deliverables")).unwrap();
        std::fs::write(
            sess_dir.join("session.json"),
            r#"{"title":"demo","status":"running","created_at":123.0}"#,
        )
        .unwrap();
        std::fs::write(sess_dir.join("report.md"), "# Test Report").unwrap();
        std::fs::write(sess_dir.join("deliverables/poc.py"), "print(1)").unwrap();

        let reader = WorkspaceReader::new(&dir);
        let sessions = reader.list_sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0]["session_id"], "sess-1");
        assert!(reader.session_detail("sess-1").is_some());
        assert!(reader.session_detail("../escape").is_none());
        assert_eq!(
            reader.session_report("sess-1").as_deref(),
            Some("# Test Report")
        );
        assert_eq!(reader.session_deliverables("sess-1").unwrap().len(), 1);
        assert!(reader.list_experience().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fts5_searches_english_tokens_and_chinese_substrings() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-queries-fts");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("knowledge.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE experience_insights (
                insight_id TEXT PRIMARY KEY,
                insight TEXT NOT NULL,
                context TEXT DEFAULT '',
                confidence REAL DEFAULT 0.85,
                created_at REAL DEFAULT 0.0
            );
            INSERT INTO experience_insights VALUES
                ('e1', 'JWT alg:none bypass signature verification', 'api auth', 0.9, 1.0),
                ('e2', '命令注入点常绑定在 POST 表单字段上', 'web rce', 0.85, 2.0);",
        )
        .unwrap();
        ensure_experience_fts(&conn).unwrap();
        drop(conn);

        let reader = WorkspaceReader::new(&dir);
        let en = reader.search_experience("JWT", 5);
        assert_eq!(en.len(), 1);
        assert_eq!(en[0]["insight_id"], "e1");

        let zh = reader.search_experience("命令注入", 5);
        assert_eq!(zh.len(), 1);
        assert_eq!(zh[0]["insight_id"], "e2");

        // 含特殊标点的查询不能报错
        assert!(reader.search_experience("a:b* (c)", 5).is_empty());

        // 批量导入/更新并验证 FTS5 自动同步
        let res = reader
            .import_experience(&[
                serde_json::json!({
                    "insight_id": "e3",
                    "insight": "SSRF metadata token pivot",
                    "context": "cloud",
                }),
                serde_json::json!({
                    "insight_id": "e1",
                    "insight": "JWT kid traversal bypass",
                    "context": "api auth",
                }),
                serde_json::json!({ "insight": "   " }),
            ])
            .unwrap();
        assert_eq!(res["imported"], 2);
        assert_eq!(res["skipped"], 1);
        assert_eq!(reader.search_experience("SSRF", 5).len(), 1);
        assert_eq!(
            reader.search_experience("traversal", 5)[0]["insight_id"],
            "e1"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn knowledge_handle_reuses_connection_and_evicts_on_delete() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-queries-knowledge-handle");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let reader = WorkspaceReader::new(&dir);
        assert!(reader.knowledge_handle(false).unwrap().is_none());

        let first = reader.knowledge_handle(true).unwrap().unwrap();
        let second = reader.knowledge_handle(false).unwrap().unwrap();
        assert!(first.ptr_eq(&second));

        // 释放缓存句柄并删除文件后，非创建模式应返回 None（Windows 下打开的 SQLite 句柄会阻止直接删文件）
        drop(first);
        drop(second);
        *reader.knowledge_db.lock().unwrap() = None;
        std::fs::remove_file(dir.join("knowledge.db")).unwrap();
        assert!(reader.knowledge_handle(false).unwrap().is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
