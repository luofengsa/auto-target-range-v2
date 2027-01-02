// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 经验库 FTS5 检索、导入、删除与相似经验合并/撤销接口。

use axum::{
    Json,
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, params};
use serde_json::Value;

use crate::AppState;

use super::{ExperienceQuery, WorkspaceReader, build_fts_query, ensure_experience_fts};

impl WorkspaceReader {
    /// 读取工作区 `knowledge.db` 中的经验记录。
    pub fn list_experience(&self) -> Vec<Value> {
        let db_path = self.root.join("knowledge.db");
        if !db_path.is_file() {
            return Vec::new();
        }
        let Ok(conn) = Connection::open(&db_path) else {
            return Vec::new();
        };
        crate::db::configure_sqlite(&conn);
        let mut stmt = match conn.prepare(
            "SELECT insight_id, insight, context, confidence, created_at
             FROM experience_insights ORDER BY created_at DESC LIMIT 2000",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        stmt.query_map([], |row| {
            Ok(serde_json::json!({
                "insight_id": row.get::<_, String>(0)?,
                "insight": row.get::<_, String>(1)?,
                "context": row.get::<_, String>(2).unwrap_or_default(),
                "confidence": row.get::<_, f64>(3).unwrap_or(0.0),
                "created_at": row.get::<_, f64>(4).unwrap_or(0.0),
            }))
        })
        .map(|iter| iter.flatten().collect())
        .unwrap_or_default()
    }

    /// 基于 SQLite FTS5（`bm25` 排序）检索经验；中文连续子串未命中时自动回退 `LIKE`。
    pub fn search_experience(&self, query: &str, limit: usize) -> Vec<Value> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return self.list_experience();
        }
        let db_path = self.root.join("knowledge.db");
        if !db_path.is_file() {
            return Vec::new();
        }
        let Ok(conn) = Connection::open(&db_path) else {
            return Vec::new();
        };
        crate::db::configure_sqlite(&conn);
        let _ = ensure_experience_fts(&conn);
        let max_rows = limit.clamp(1, 2000) as i64;
        let fts_query = build_fts_query(trimmed);
        let mut results: Vec<Value> = if !fts_query.is_empty()
            && let Ok(mut stmt) = conn.prepare(
                "SELECT e.insight_id, e.insight, e.context, e.confidence, e.created_at
                 FROM experience_fts f
                 JOIN experience_insights e ON e.insight_id = f.insight_id
                 WHERE experience_fts MATCH ?1
                 ORDER BY bm25(experience_fts), e.confidence DESC
                 LIMIT ?2",
            ) {
            stmt.query_map(params![fts_query, max_rows], |row| {
                Ok(serde_json::json!({
                    "insight_id": row.get::<_, String>(0)?,
                    "insight": row.get::<_, String>(1)?,
                    "context": row.get::<_, String>(2).unwrap_or_default(),
                    "confidence": row.get::<_, f64>(3).unwrap_or(0.0),
                    "created_at": row.get::<_, f64>(4).unwrap_or(0.0),
                }))
            })
            .map(|iter| iter.flatten().collect())
            .unwrap_or_default()
        } else {
            Vec::new()
        };

        if results.is_empty() {
            let pattern = format!("%{trimmed}%");
            if let Ok(mut stmt) = conn.prepare(
                "SELECT insight_id, insight, context, confidence, created_at
                 FROM experience_insights
                 WHERE insight LIKE ?1 OR context LIKE ?1
                 ORDER BY confidence DESC, created_at DESC
                 LIMIT ?2",
            ) {
                results = stmt
                    .query_map(params![pattern, max_rows], |row| {
                        Ok(serde_json::json!({
                            "insight_id": row.get::<_, String>(0)?,
                            "insight": row.get::<_, String>(1)?,
                            "context": row.get::<_, String>(2).unwrap_or_default(),
                            "confidence": row.get::<_, f64>(3).unwrap_or(0.0),
                            "created_at": row.get::<_, f64>(4).unwrap_or(0.0),
                        }))
                    })
                    .map(|iter| iter.flatten().collect())
                    .unwrap_or_default();
            }
        }
        results
    }

    pub fn delete_experience(&self, insight_id: &str) -> bool {
        let db_path = self.root.join("knowledge.db");
        if !db_path.is_file() {
            return false;
        }
        let Ok(conn) = Connection::open(&db_path) else {
            return false;
        };
        crate::db::configure_sqlite(&conn);
        conn.execute(
            "DELETE FROM experience_insights WHERE insight_id=?1",
            params![insight_id],
        )
        .map(|n| n > 0)
        .unwrap_or(false)
    }

    /// 批量导入或更新经验规则到 `knowledge.db`（FTS5 索引通过触发器自动同步）。
    pub fn import_experience(&self, items: &[Value]) -> Result<Value, String> {
        let _ = std::fs::create_dir_all(self.root.as_path());
        let db_path = self.root.join("knowledge.db");
        let mut conn = Connection::open(&db_path).map_err(|e| e.to_string())?;
        crate::db::configure_sqlite(&conn);
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS experience_insights (
                insight_id TEXT PRIMARY KEY,
                insight TEXT NOT NULL,
                context TEXT DEFAULT '',
                confidence REAL DEFAULT 0.85,
                created_at REAL DEFAULT 0.0
            );",
        )
        .map_err(|e| e.to_string())?;
        ensure_experience_fts(&conn).map_err(|e| e.to_string())?;

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let mut imported = 0usize;
        let mut skipped = 0usize;
        for (idx, item) in items.iter().enumerate() {
            let Some(insight) = item
                .get("insight")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                skipped += 1;
                continue;
            };
            let insight_id = item
                .get("insight_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("exp_imp_{}_{idx}", (now * 1000.0) as u64));
            let context = item
                .get("context")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let confidence = item
                .get("confidence")
                .and_then(Value::as_f64)
                .unwrap_or(0.85)
                .clamp(0.0, 1.0);
            let ts = item
                .get("ts")
                .or_else(|| item.get("created_at"))
                .and_then(Value::as_f64)
                .unwrap_or(now);
            tx.execute(
                "INSERT INTO experience_insights (insight_id, insight, context, confidence, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(insight_id) DO UPDATE SET
                   insight=excluded.insight,
                   context=excluded.context,
                   confidence=excluded.confidence,
                   created_at=excluded.created_at",
                params![insight_id, insight, context, confidence, ts],
            )
            .map_err(|e| e.to_string())?;
            imported += 1;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "ok": true,
            "imported": imported,
            "skipped": skipped,
        }))
    }

    /// 简易相似经验分组（按归一化前缀匹配，供 `/api/experience/merge/candidates`）。
    pub fn experience_merge_candidates(&self) -> Vec<Value> {
        let items = self.list_experience();
        let mut groups: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for item in &items {
            let id = item.get("insight_id").and_then(Value::as_str).unwrap_or("");
            let text = item.get("insight").and_then(Value::as_str).unwrap_or("");
            let key: String = text.trim().to_lowercase().chars().take(16).collect();
            if !key.is_empty() && !id.is_empty() {
                groups.entry(key).or_default().push(id.to_owned());
            }
        }
        groups
            .into_iter()
            .filter(|(_, ids)| ids.len() >= 2)
            .map(|(prefix, ids)| {
                serde_json::json!({
                    "prefix": prefix,
                    "insight_ids": ids,
                })
            })
            .collect()
    }

    /// 合并预览：从 `knowledge.db` 读取指定记录并生成合并后草稿与 token。
    pub fn experience_merge_preview(&self, ids: &[String]) -> Result<Value, String> {
        let db_path = self.root.join("knowledge.db");
        if !db_path.is_file() {
            return Err("经验库不存在".to_owned());
        }
        let conn = Connection::open(&db_path).map_err(|e| e.to_string())?;
        crate::db::configure_sqlite(&conn);
        let mut seen = std::collections::HashSet::new();
        let mut records = Vec::new();
        for id in ids.iter().filter(|id| seen.insert(id.as_str())) {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT insight_id, insight, context, confidence, created_at
                 FROM experience_insights WHERE insight_id=?1",
            ) && let Ok(row) = stmt.query_row(params![id], |r| {
                Ok(serde_json::json!({
                    "insight_id": r.get::<_, String>(0)?,
                    "insight": r.get::<_, String>(1)?,
                    "context": r.get::<_, String>(2).unwrap_or_default(),
                    "confidence": r.get::<_, f64>(3).unwrap_or(0.0),
                    "created_at": r.get::<_, f64>(4).unwrap_or(0.0),
                }))
            }) {
                records.push(row);
            }
        }
        if records.len() < 2 {
            return Err("至少需要两条存在的经验记录才能合并".to_owned());
        }
        let merged_insight = records
            .iter()
            .filter_map(|r| r.get("insight").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n---\n");
        let token = format!(
            "mrg_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        Ok(serde_json::json!({
            "token": token,
            "insight_ids": ids,
            "records": records,
            "merged_insight": merged_insight,
        }))
    }

    /// 执行经验合并：将原始记录备份到 `experience_merge_archives`，删除原条目并写入新合并条目。
    pub fn experience_merge_apply(
        &self,
        ids: &[String],
        merged_insight: Option<&str>,
    ) -> Result<Value, String> {
        let db_path = self.root.join("knowledge.db");
        if !db_path.is_file() {
            return Err("经验库不存在".to_owned());
        }
        let mut conn = Connection::open(&db_path).map_err(|e| e.to_string())?;
        crate::db::configure_sqlite(&conn);
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS experience_merge_archives (
                merged_id TEXT PRIMARY KEY,
                sources_json TEXT NOT NULL,
                created_at REAL NOT NULL
            );",
        )
        .map_err(|e| e.to_string())?;

        let mut seen = std::collections::HashSet::new();
        let unique_ids: Vec<&String> = ids.iter().filter(|id| seen.insert(id.as_str())).collect();
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let mut sources = Vec::new();
        let mut max_conf = 0.0f64;
        let mut first_ctx = String::new();
        let mut texts = Vec::new();

        for id in unique_ids {
            let mut stmt = tx
                .prepare(
                    "SELECT insight_id, insight, context, confidence, created_at
                     FROM experience_insights WHERE insight_id=?1",
                )
                .map_err(|e| e.to_string())?;
            if let Ok(row) = stmt.query_row(params![id], |r| {
                let insight_id = r.get::<_, String>(0)?;
                let insight = r.get::<_, String>(1)?;
                let context = r.get::<_, String>(2).unwrap_or_default();
                let confidence = r.get::<_, f64>(3).unwrap_or(0.0);
                let created_at = r.get::<_, f64>(4).unwrap_or(0.0);
                Ok((insight_id, insight, context, confidence, created_at))
            }) {
                if first_ctx.is_empty() {
                    first_ctx = row.2.clone();
                }
                if row.3 > max_conf {
                    max_conf = row.3;
                }
                texts.push(row.1.clone());
                sources.push(serde_json::json!({
                    "insight_id": row.0,
                    "insight": row.1,
                    "context": row.2,
                    "confidence": row.3,
                    "created_at": row.4,
                }));
            }
        }
        if sources.len() < 2 {
            return Err("至少需要两条存在的经验记录才能合并".to_owned());
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let merged_id = format!("ins_mrg_{}", (now * 1_000_000.0) as u64);
        let final_text = merged_insight
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| texts.join("\n---\n"));

        let sources_json = serde_json::to_string(&sources).map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO experience_merge_archives (merged_id, sources_json, created_at)
             VALUES (?1, ?2, ?3)",
            params![merged_id, sources_json, now],
        )
        .map_err(|e| e.to_string())?;

        for src in &sources {
            let sid = src.get("insight_id").and_then(Value::as_str).unwrap_or("");
            tx.execute(
                "DELETE FROM experience_insights WHERE insight_id=?1",
                params![sid],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.execute(
            "INSERT INTO experience_insights (insight_id, insight, context, confidence, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![merged_id, final_text, first_ctx, max_conf, now],
        )
        .map_err(|e| e.to_string())?;

        tx.commit().map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "ok": true,
            "merged_id": merged_id,
            "restored_count": 0,
            "merged_count": sources.len(),
        }))
    }

    /// 恢复已合并经验：删除合并条目，从 `experience_merge_archives` 回滚原条目。
    pub fn experience_merge_restore(&self, merged_id: &str) -> Result<Value, String> {
        let db_path = self.root.join("knowledge.db");
        if !db_path.is_file() {
            return Err("经验库不存在".to_owned());
        }
        let mut conn = Connection::open(&db_path).map_err(|e| e.to_string())?;
        crate::db::configure_sqlite(&conn);
        let sources_json: String = conn
            .query_row(
                "SELECT sources_json FROM experience_merge_archives WHERE merged_id=?1",
                params![merged_id],
                |r| r.get(0),
            )
            .map_err(|_| format!("未找到合并归档：{merged_id}"))?;
        let sources: Vec<Value> = serde_json::from_str(&sources_json).map_err(|e| e.to_string())?;

        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        tx.execute(
            "DELETE FROM experience_insights WHERE insight_id=?1",
            params![merged_id],
        )
        .map_err(|e| e.to_string())?;
        for src in &sources {
            let sid = src.get("insight_id").and_then(Value::as_str).unwrap_or("");
            let insight = src.get("insight").and_then(Value::as_str).unwrap_or("");
            let context = src.get("context").and_then(Value::as_str).unwrap_or("");
            let confidence = src.get("confidence").and_then(Value::as_f64).unwrap_or(0.0);
            let created_at = src.get("created_at").and_then(Value::as_f64).unwrap_or(0.0);
            if !sid.is_empty() {
                tx.execute(
                    "INSERT OR REPLACE INTO experience_insights (insight_id, insight, context, confidence, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![sid, insight, context, confidence, created_at],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.execute(
            "DELETE FROM experience_merge_archives WHERE merged_id=?1",
            params![merged_id],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "ok": true,
            "merged_id": merged_id,
            "restored_count": sources.len(),
        }))
    }
}

pub async fn get_experience(
    State(state): State<AppState>,
    Query(query): Query<ExperienceQuery>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let reader = reader.clone();
    let q = query.q;
    let limit = query.limit;
    match crate::db::run_blocking(move || Ok(reader.search_experience(&q, limit))).await {
        Ok(items) => {
            Json(serde_json::json!({ "items": items, "history": [], "fts": true })).into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
    }
}

/// 批量导入/更新经验规则（`POST /api/experience/import`），兼容 `{ "items": [...] }` 或顶层数组。
pub async fn import_experience(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let items = payload
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| payload.as_array())
        .cloned()
        .unwrap_or_default();
    if items.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "请提供至少一条经验规则（items 数组）" })),
        )
            .into_response();
    }
    let reader = reader.clone();
    match crate::db::run_blocking(move || Ok(reader.import_experience(&items))).await {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(err)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
    }
}

pub async fn delete_experience(
    State(state): State<AppState>,
    AxumPath(insight_id): AxumPath<String>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let reader = reader.clone();
    let id = insight_id.clone();
    match crate::db::run_blocking(move || Ok(reader.delete_experience(&id))).await {
        Ok(true) => Json(serde_json::json!({ "deleted": insight_id })).into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("经验记录不存在：{insight_id}") })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
    }
}

pub async fn experience_merge_candidates(State(state): State<AppState>) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let reader = reader.clone();
    match crate::db::run_blocking(move || Ok(reader.experience_merge_candidates())).await {
        Ok(groups) => Json(serde_json::json!({ "groups": groups })).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
    }
}

pub async fn experience_merge_preview(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let ids: Vec<String> = payload
        .get("insight_ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let reader = reader.clone();
    match crate::db::run_blocking(move || Ok(reader.experience_merge_preview(&ids))).await {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(err)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": err })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
    }
}

pub async fn experience_merge_apply(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let ids: Vec<String> = payload
        .get("insight_ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let merged_insight = payload
        .get("merged_insight")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let reader = reader.clone();
    match crate::db::run_blocking(move || {
        Ok(reader.experience_merge_apply(&ids, merged_insight.as_deref()))
    })
    .await
    {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(err)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": err })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
    }
}

pub async fn experience_merge_restore(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let Some(reader) = &state.workspace else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --workspace" })),
        )
            .into_response();
    };
    let merged_id = payload
        .get("merged_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    if merged_id.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "缺少 merged_id" })),
        )
            .into_response();
    }
    let merged_id = merged_id.to_owned();
    let reader = reader.clone();
    match crate::db::run_blocking(move || Ok(reader.experience_merge_restore(&merged_id))).await {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(err)) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": err })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
    }
}
