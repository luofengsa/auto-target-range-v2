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

#[derive(Debug, Clone)]
pub struct WorkspaceReader {
    root: Arc<PathBuf>,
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
        }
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
        let dir = self.root.join("sessions").join(session_id);
        dir.is_dir().then_some(dir)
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
            if let Ok(text) = std::fs::read_to_string(&path) {
                return Some(text);
            }
        }
        Some(String::new())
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

pub async fn get_sessions(State(state): State<AppState>, req: axum::extract::Request) -> Response {
    let Some(reader) = &state.workspace else {
        return crate::proxy::forward_handler(State(state), req).await;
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
    match reader.session_report(&session_id) {
        Some(report) => Json(serde_json::json!({ "content": report })).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id}") })),
        )
            .into_response(),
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
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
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

pub async fn get_experience(
    State(state): State<AppState>,
    Query(query): Query<ExperienceQuery>,
    req: axum::extract::Request,
) -> Response {
    let Some(reader) = &state.workspace else {
        return crate::proxy::forward_handler(State(state), req).await;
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

pub async fn get_dashboard(State(state): State<AppState>) -> Response {
    let session_count = state
        .workspace
        .as_ref()
        .map(|w| w.list_sessions().len())
        .unwrap_or(0);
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
}
