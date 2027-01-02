// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! SQLite 资源库访问层（与 Python `src/spiritscout/resources/store.py` Schema 完全兼容）。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::AppState;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite 错误：{0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("项目名称不能为空")]
    EmptyName,
    #[error("项目已存在：{0}")]
    Conflict(String),
    #[error("项目不存在：{0}")]
    NotFound(String),
    #[error("异步数据库任务失败：{0}")]
    Blocking(String),
}

/// 线程安全的持久 SQLite 连接句柄：启动时仅建连并执行一次 PRAGMA，
/// 消除高频请求重复 `Connection::open` 与 PRAGMA 开销，并在进程内串行化访问。
#[derive(Clone)]
pub struct SqliteHandle {
    path: Arc<PathBuf>,
    conn: Arc<std::sync::Mutex<Connection>>,
}

impl std::fmt::Debug for SqliteHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteHandle")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl SqliteHandle {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, rusqlite::Error> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(&path)?;
        configure_sqlite(&conn);
        Ok(Self {
            path: Arc::new(path),
            conn: Arc::new(std::sync::Mutex::new(conn)),
        })
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn path(&self) -> &Path {
        self.path.as_path()
    }

    #[cfg(test)]
    pub(crate) fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.conn, &other.conn)
    }
}

#[derive(Debug, Clone)]
pub struct ResourceDb {
    handle: SqliteHandle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRecord {
    pub project_id: String,
    pub name: String,
    pub description: String,
    pub created_at: f64,
    pub updated_at: f64,
}

#[derive(Debug, Deserialize)]
pub struct CreateProjectPayload {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Deserialize)]
pub struct PatchProjectPayload {
    pub name: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteQuery {
    #[serde(default)]
    pub confirm: bool,
}

/// 统一 SQLite 连接优化：WAL 日志、NORMAL 同步、5s 忙等待与外键约束。
pub fn configure_sqlite(conn: &Connection) {
    let _ = conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 5000;
         PRAGMA foreign_keys = ON;",
    );
}

/// 在 Tokio 阻塞线程池中执行同步数据库操作，避免阻塞异步 worker 线程。
pub async fn run_blocking<T, F>(f: F) -> Result<T, DbError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, DbError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|err| DbError::Blocking(err.to_string()))?
}

/// 原子写文件（先写同目录唯一临时文件再 rename），避免并发写竞争与异常退出产生半截 JSON。
pub fn write_atomic(path: &Path, content: &[u8]) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{file_name}.{pid}.{seq}.tmp"));
    if let Err(err) = std::fs::write(&tmp, content) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    if std::fs::rename(&tmp, path).is_err() {
        // Windows 下目标文件可能正在被读取，覆盖回退
        let _ = std::fs::remove_file(path);
        if let Err(err) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(err);
        }
    }
    Ok(())
}

impl ResourceDb {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, DbError> {
        let handle = SqliteHandle::open(path)?;
        handle.lock().execute_batch(
            "CREATE TABLE IF NOT EXISTS projects(
                project_id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                name_key TEXT NOT NULL UNIQUE,
                description TEXT NOT NULL DEFAULT '',
                created_at REAL NOT NULL,
                updated_at REAL NOT NULL
            );
            CREATE TABLE IF NOT EXISTS session_projects(
                session_id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                created_at REAL
            );
            CREATE TABLE IF NOT EXISTS observations(
                id INTEGER PRIMARY KEY,
                asset_id TEXT,
                source TEXT,
                observed_at REAL,
                digest TEXT,
                data TEXT,
                campaign TEXT NOT NULL DEFAULT '',
                project_id TEXT NOT NULL DEFAULT '',
                UNIQUE(asset_id, source)
            );",
        )?;
        Ok(Self { handle })
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectRecord>, DbError> {
        let conn = self.handle.lock();
        let mut stmt = conn.prepare(
            "SELECT project_id, name, description, created_at, updated_at
             FROM projects ORDER BY updated_at DESC, created_at DESC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ProjectRecord {
                    project_id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    created_at: row.get(3)?,
                    updated_at: row.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// 在阻塞线程池中执行 [`Self::list_projects`]，避免阻塞 Tokio worker 线程。
    pub async fn list_projects_async(&self) -> Result<Vec<ProjectRecord>, DbError> {
        let db = self.clone();
        run_blocking(move || db.list_projects()).await
    }

    pub fn create_project(&self, name: &str, description: &str) -> Result<ProjectRecord, DbError> {
        let clean = name.trim();
        if clean.is_empty() {
            return Err(DbError::EmptyName);
        }
        let key = clean.to_lowercase();
        let desc = description.trim();
        let now = now_secs();
        let seq = {
            use std::sync::atomic::{AtomicU64, Ordering};
            static PRJ_SEQ: AtomicU64 = AtomicU64::new(0);
            PRJ_SEQ.fetch_add(1, Ordering::Relaxed)
        };
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let id = format!("prj_{nanos}_{seq}");
        let conn = self.handle.lock();
        match conn.execute(
            "INSERT INTO projects(project_id,name,name_key,description,created_at,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![id, clean, key, desc, now, now],
        ) {
            Ok(_) => Ok(ProjectRecord {
                project_id: id,
                name: clean.to_owned(),
                description: desc.to_owned(),
                created_at: now,
                updated_at: now,
            }),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                Err(DbError::Conflict(clean.to_owned()))
            }
            Err(err) => Err(DbError::Sqlite(err)),
        }
    }

    pub fn update_project(
        &self,
        project_id: &str,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<ProjectRecord, DbError> {
        let conn = self.handle.lock();
        let current = conn
            .query_row(
                "SELECT project_id, name, description, created_at, updated_at
                 FROM projects WHERE project_id=?1",
                params![project_id],
                |row| {
                    Ok(ProjectRecord {
                        project_id: row.get(0)?,
                        name: row.get(1)?,
                        description: row.get(2)?,
                        created_at: row.get(3)?,
                        updated_at: row.get(4)?,
                    })
                },
            )
            .map_err(|err| match err {
                rusqlite::Error::QueryReturnedNoRows => DbError::NotFound(project_id.to_owned()),
                other => DbError::Sqlite(other),
            })?;
        let next_name = name.map(str::trim).unwrap_or(current.name.as_str());
        if next_name.is_empty() {
            return Err(DbError::EmptyName);
        }
        let next_key = next_name.to_lowercase();
        let next_desc = description
            .map(str::trim)
            .unwrap_or(current.description.as_str());
        let now = now_secs();
        match conn.execute(
            "UPDATE projects SET name=?1, name_key=?2, description=?3, updated_at=?4
             WHERE project_id=?5",
            params![next_name, next_key, next_desc, now, project_id],
        ) {
            Ok(_) => Ok(ProjectRecord {
                project_id: current.project_id,
                name: next_name.to_owned(),
                description: next_desc.to_owned(),
                created_at: current.created_at,
                updated_at: now,
            }),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                Err(DbError::Conflict(next_name.to_owned()))
            }
            Err(err) => Err(DbError::Sqlite(err)),
        }
    }

    pub fn delete_project(&self, project_id: &str) -> Result<bool, DbError> {
        let mut conn = self.handle.lock();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE observations SET project_id='' WHERE project_id=?1",
            params![project_id],
        )?;
        tx.execute(
            "UPDATE session_projects SET project_id='' WHERE project_id=?1",
            params![project_id],
        )?;
        let affected = tx.execute(
            "DELETE FROM projects WHERE project_id=?1",
            params![project_id],
        )?;
        tx.commit()?;
        Ok(affected > 0)
    }
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn db_error_response(err: DbError) -> Response {
    match err {
        DbError::EmptyName => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
        DbError::Conflict(_) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
        DbError::NotFound(_) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
        DbError::Sqlite(_) | DbError::Blocking(_) => {
            crate::api_error::internal_error("数据库操作", err)
        }
    }
}

pub async fn list_projects(State(state): State<AppState>) -> Response {
    let Some(db) = state.db.clone() else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --resources-db" })),
        )
            .into_response();
    };
    match db.list_projects_async().await {
        Ok(projects) => {
            let count = projects.len();
            Json(serde_json::json!({
                "projects": projects,
                "unclassified": { "project_id": "", "name": "未分类", "description": "", "read_only": true },
                "all": { "project_id": "*", "name": "全部", "count": count },
            }))
            .into_response()
        }
        Err(err) => db_error_response(err),
    }
}

pub async fn create_project(
    State(state): State<AppState>,
    Json(payload): Json<CreateProjectPayload>,
) -> Response {
    let Some(db) = state.db.clone() else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 resources.db，请启用 --resources-db 或上游反代" })),
        )
            .into_response();
    };
    match db.create_project(&payload.name, &payload.description) {
        Ok(project) => (StatusCode::CREATED, Json(project)).into_response(),
        Err(err) => db_error_response(err),
    }
}

pub async fn update_project(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    Json(payload): Json<PatchProjectPayload>,
) -> Response {
    let Some(db) = state.db.clone() else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 resources.db" })),
        )
            .into_response();
    };
    if payload.name.is_none() && payload.description.is_none() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "未提供要修改的字段" })),
        )
            .into_response();
    }
    match db.update_project(
        &project_id,
        payload.name.as_deref(),
        payload.description.as_deref(),
    ) {
        Ok(project) => Json(project).into_response(),
        Err(err) => db_error_response(err),
    }
}

pub async fn delete_project(
    State(state): State<AppState>,
    AxumPath(project_id): AxumPath<String>,
    Query(query): Query<DeleteQuery>,
) -> Response {
    let Some(db) = state.db.clone() else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 resources.db" })),
        )
            .into_response();
    };
    if !query.confirm {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "detail": "删除项目需显式 confirm=true（资产与发现保留并转为未分类）"
            })),
        )
            .into_response();
    }
    match db.delete_project(&project_id) {
        Ok(true) => Json(serde_json::json!({ "deleted": project_id })).into_response(),
        Ok(false) => db_error_response(DbError::NotFound(project_id)),
        Err(err) => db_error_response(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(projects: &[ProjectRecord]) -> Vec<(String, String, String, u64, u64)> {
        projects
            .iter()
            .map(|p| {
                (
                    p.project_id.clone(),
                    p.name.clone(),
                    p.description.clone(),
                    p.created_at.to_bits(),
                    p.updated_at.to_bits(),
                )
            })
            .collect()
    }

    #[tokio::test]
    async fn list_projects_async_matches_sync() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-db-async");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = ResourceDb::open(dir.join("resources.db")).unwrap();

        let sync_empty = db.list_projects().unwrap();
        let async_empty = db.list_projects_async().await.unwrap();
        assert!(sync_empty.is_empty());
        assert_eq!(snapshot(&async_empty), snapshot(&sync_empty));

        let p1 = db.create_project("Alpha", "第一个项目").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let p2 = db.create_project("Beta", "第二个项目").unwrap();

        let sync_list = db.list_projects().unwrap();
        let async_list = db.list_projects_async().await.unwrap();
        assert_eq!(sync_list.len(), 2);
        assert_eq!(snapshot(&async_list), snapshot(&sync_list));
        assert_eq!(async_list[0].project_id, p2.project_id);
        assert_eq!(async_list[1].project_id, p1.project_id);

        assert!(db.delete_project(&p2.project_id).unwrap());
        let sync_after = db.list_projects().unwrap();
        let async_after = db.list_projects_async().await.unwrap();
        assert_eq!(snapshot(&async_after), snapshot(&sync_after));
        assert_eq!(async_after.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn run_blocking_propagates_error_and_panic() {
        let err = run_blocking::<(), _>(|| Err(DbError::EmptyName))
            .await
            .unwrap_err();
        assert!(matches!(err, DbError::EmptyName));

        let panic_err = run_blocking::<(), _>(|| panic!("boom")).await.unwrap_err();
        assert!(matches!(panic_err, DbError::Blocking(_)));
    }
}
