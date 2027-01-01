// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 兼容 Python `cryptography.fernet` 的 `settings` 表加密读写层，
//! 支撑 `MCP`、`Skill`、`BrowserAccounts` 等资源配置接口。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use fernet::Fernet;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::AppState;

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("读取 catalog.key 失败：{0}")]
    KeyIo(String),
    #[error("无效的 Fernet 密钥")]
    InvalidKey,
    #[error("Fernet 解密失败：{0}")]
    Decrypt(String),
    #[error("JSON 解析失败：{0}")]
    Json(#[from] serde_json::Error),
    #[error("SQLite 错误：{0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("配置已被其他操作更新，请刷新后再保存")]
    VersionConflict,
    #[error("资源不存在：{0}")]
    NotFound(String),
}

#[derive(Clone)]
pub struct SettingsStore {
    db_path: Arc<PathBuf>,
    cipher: Arc<Fernet>,
}

impl std::fmt::Debug for SettingsStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsStore")
            .field("db_path", &self.db_path)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingRow {
    pub id: String,
    pub version: i64,
    pub updated_at: f64,
    pub data: Value,
}

#[derive(Debug, Deserialize)]
pub struct ResourceChange {
    #[serde(default)]
    pub expected_version: i64,
    #[serde(default)]
    pub data: Value,
}

#[derive(Debug, Deserialize)]
pub struct ExpectedVersionQuery {
    pub expected_version: i64,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    40
}

impl SettingsStore {
    pub fn open(
        db_path: impl AsRef<Path>,
        key_path: impl AsRef<Path>,
    ) -> Result<Self, SettingsError> {
        let key_raw = std::fs::read_to_string(key_path.as_ref())
            .map_err(|e| SettingsError::KeyIo(e.to_string()))?;
        let key = key_raw.trim();
        let cipher = Fernet::new(key).ok_or(SettingsError::InvalidKey)?;
        let db_path = db_path.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(&db_path)?;
        crate::db::configure_sqlite(&conn);
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS settings(
                kind TEXT,
                id TEXT,
                version INTEGER,
                data BLOB,
                updated_at REAL,
                PRIMARY KEY(kind, id)
            );",
        )?;
        Ok(Self {
            db_path: Arc::new(db_path),
            cipher: Arc::new(cipher),
        })
    }

    fn connect(&self) -> Result<Connection, SettingsError> {
        let conn = Connection::open(self.db_path.as_path())?;
        crate::db::configure_sqlite(&conn);
        Ok(conn)
    }

    fn decrypt_json(&self, blob: &[u8]) -> Result<Value, SettingsError> {
        let token = std::str::from_utf8(blob).map_err(|e| SettingsError::Decrypt(e.to_string()))?;
        let plain = self
            .cipher
            .decrypt(token)
            .map_err(|e| SettingsError::Decrypt(format!("{e:?}")))?;
        Ok(serde_json::from_slice(&plain)?)
    }

    fn encrypt_json(&self, value: &Value) -> Result<Vec<u8>, SettingsError> {
        let bytes = serde_json::to_vec(value)?;
        Ok(self.cipher.encrypt(&bytes).into_bytes())
    }

    pub fn list(&self, kind: &str) -> Result<Vec<SettingRow>, SettingsError> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT id, version, updated_at, data FROM settings WHERE kind=?1 ORDER BY id",
        )?;
        let raw_rows = stmt
            .query_map(params![kind], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, Vec<u8>>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut out = Vec::with_capacity(raw_rows.len());
        for (id, version, updated_at, blob) in raw_rows {
            out.push(SettingRow {
                id,
                version,
                updated_at,
                data: self.decrypt_json(&blob)?,
            });
        }
        Ok(out)
    }

    pub fn get(&self, kind: &str, id: &str) -> Result<Option<SettingRow>, SettingsError> {
        let conn = self.connect()?;
        let row = conn.query_row(
            "SELECT id, version, updated_at, data FROM settings WHERE kind=?1 AND id=?2",
            params![kind, id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, Vec<u8>>(3)?,
                ))
            },
        );
        match row {
            Ok((id, version, updated_at, blob)) => Ok(Some(SettingRow {
                id,
                version,
                updated_at,
                data: self.decrypt_json(&blob)?,
            })),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(err) => Err(SettingsError::Sqlite(err)),
        }
    }

    pub fn save(
        &self,
        kind: &str,
        id: &str,
        data: &Value,
        expected_version: i64,
    ) -> Result<i64, SettingsError> {
        let mut conn = self.connect()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let current = tx.query_row(
            "SELECT version FROM settings WHERE kind=?1 AND id=?2",
            params![kind, id],
            |row| row.get::<_, i64>(0),
        );
        let version = match current {
            Ok(v) => v,
            Err(rusqlite::Error::QueryReturnedNoRows) => 0,
            Err(err) => return Err(SettingsError::Sqlite(err)),
        };
        if version != expected_version {
            return Err(SettingsError::VersionConflict);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let payload = self.encrypt_json(data)?;
        tx.execute(
            "INSERT INTO settings(kind, id, version, data, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(kind, id) DO UPDATE SET
               version=excluded.version,
               data=excluded.data,
               updated_at=excluded.updated_at",
            params![kind, id, version + 1, payload, now],
        )?;
        tx.commit()?;
        Ok(version + 1)
    }

    pub fn delete(&self, kind: &str, id: &str, expected_version: i64) -> Result<(), SettingsError> {
        let mut conn = self.connect()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let current = tx.query_row(
            "SELECT version FROM settings WHERE kind=?1 AND id=?2",
            params![kind, id],
            |row| row.get::<_, i64>(0),
        );
        let version = match current {
            Ok(v) => v,
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                return Err(SettingsError::NotFound(id.to_owned()));
            }
            Err(err) => return Err(SettingsError::Sqlite(err)),
        };
        if version != expected_version {
            return Err(SettingsError::VersionConflict);
        }
        tx.execute(
            "DELETE FROM settings WHERE kind=?1 AND id=?2",
            params![kind, id],
        )?;
        tx.commit()?;
        Ok(())
    }
}

fn error_response(err: SettingsError) -> Response {
    let status = match &err {
        SettingsError::VersionConflict => StatusCode::CONFLICT,
        SettingsError::NotFound(_) => StatusCode::NOT_FOUND,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        Json(serde_json::json!({ "detail": err.to_string() })),
    )
        .into_response()
}

fn project_item(row: SettingRow) -> Value {
    let mut obj = row.data.as_object().cloned().unwrap_or_default();
    obj.insert("id".to_owned(), Value::String(row.id.clone()));
    obj.entry("name".to_owned())
        .or_insert_with(|| Value::String(row.id));
    obj.insert("version".to_owned(), Value::from(row.version));
    obj.insert("updated_at".to_owned(), Value::from(row.updated_at));
    Value::Object(obj)
}

fn list_filtered(store: &SettingsStore, kind: &str, query: &ListQuery) -> Response {
    match store.list(kind) {
        Ok(rows) => {
            let needle = query.q.trim().to_lowercase();
            let filtered: Vec<Value> = rows
                .into_iter()
                .filter(|row| {
                    if needle.is_empty() {
                        return true;
                    }
                    row.id.to_lowercase().contains(&needle)
                        || row.data.to_string().to_lowercase().contains(&needle)
                })
                .map(project_item)
                .collect();
            let total = filtered.len();
            let limit = query.limit.clamp(1, 100);
            let items: Vec<Value> = filtered
                .into_iter()
                .skip(query.offset)
                .take(limit)
                .collect();
            Json(serde_json::json!({
                "items": items,
                "total": total,
                "offset": query.offset,
                "limit": limit,
            }))
            .into_response()
        }
        Err(err) => error_response(err),
    }
}

pub async fn mcp_list(State(state): State<AppState>, Query(query): Query<ListQuery>) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    list_filtered(store, "mcp", &query)
}

pub async fn mcp_detail(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    match store.get("mcp", &name) {
        Ok(Some(row)) => Json(project_item(row)).into_response(),
        Ok(None) => error_response(SettingsError::NotFound(name)),
        Err(err) => error_response(err),
    }
}

pub async fn mcp_save(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
    Json(payload): Json<ResourceChange>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    let mut data = payload.data.as_object().cloned().unwrap_or_default();
    data.insert("name".to_owned(), Value::String(name.clone()));
    let merged = Value::Object(data);
    match store.save("mcp", &name, &merged, payload.expected_version) {
        Ok(version) => Json(serde_json::json!({
            "name": name,
            "id": name,
            "version": version,
            "data": merged,
        }))
        .into_response(),
        Err(err) => error_response(err),
    }
}

pub async fn mcp_delete(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
    Query(query): Query<ExpectedVersionQuery>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    match store.delete("mcp", &name, query.expected_version) {
        Ok(()) => Json(serde_json::json!({ "id": name, "deleted": true })).into_response(),
        Err(err) => error_response(err),
    }
}

pub async fn skill_list(State(state): State<AppState>, Query(query): Query<ListQuery>) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    list_filtered(store, "skill", &query)
}

pub async fn skill_detail(
    State(state): State<AppState>,
    AxumPath(key): AxumPath<String>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    match store.get("skill", &key) {
        Ok(Some(row)) => Json(project_item(row)).into_response(),
        Ok(None) => error_response(SettingsError::NotFound(key)),
        Err(err) => error_response(err),
    }
}

pub async fn skill_save(
    State(state): State<AppState>,
    AxumPath(key): AxumPath<String>,
    Json(payload): Json<ResourceChange>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    let mut data = payload.data.as_object().cloned().unwrap_or_default();
    data.insert("skill_id".to_owned(), Value::String(key.clone()));
    match store.save(
        "skill",
        &key,
        &Value::Object(data),
        payload.expected_version,
    ) {
        Ok(version) => {
            Json(serde_json::json!({ "skill_id": key, "version": version })).into_response()
        }
        Err(err) => error_response(err),
    }
}

pub async fn skill_delete(
    State(state): State<AppState>,
    AxumPath(key): AxumPath<String>,
    Query(query): Query<ExpectedVersionQuery>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    match store.delete("skill", &key, query.expected_version) {
        Ok(()) => Json(serde_json::json!({ "deleted": key })).into_response(),
        Err(err) => error_response(err),
    }
}

pub async fn browser_accounts_list(State(state): State<AppState>) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    match store.list("browser_account") {
        Ok(rows) => {
            let items: Vec<Value> = rows
                .into_iter()
                .filter(|r| r.data.get("deleted").and_then(Value::as_bool) != Some(true))
                .map(project_item)
                .collect();
            Json(serde_json::json!({ "items": items })).into_response()
        }
        Err(err) => error_response(err),
    }
}

pub async fn browser_account_save(
    State(state): State<AppState>,
    AxumPath(key): AxumPath<String>,
    Json(payload): Json<ResourceChange>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    let mut data = payload.data.as_object().cloned().unwrap_or_default();
    // 禁止客户端伪造服务端托管的浏览器运行时字段（避免任意 PID 查杀与本机 CDP SSRF）。
    for field in ["pid", "cdp_port", "browser_path"] {
        data.remove(field);
    }
    if let Ok(Some(existing)) = store.get("browser_account", &key)
        && let Some(old_obj) = existing.data.as_object()
    {
        for field in ["pid", "cdp_port", "browser_path"] {
            if let Some(val) = old_obj.get(field) {
                data.insert(field.to_owned(), val.clone());
            }
        }
    }
    data.insert("id".to_owned(), Value::String(key.clone()));
    match store.save(
        "browser_account",
        &key,
        &Value::Object(data),
        payload.expected_version,
    ) {
        Ok(version) => Json(serde_json::json!({ "id": key, "version": version })).into_response(),
        Err(err) => error_response(err),
    }
}

pub async fn browser_account_delete(
    State(state): State<AppState>,
    AxumPath(key): AxumPath<String>,
    Json(payload): Json<ResourceChange>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    match store.delete("browser_account", &key, payload.expected_version) {
        Ok(()) => Json(serde_json::json!({ "deleted": key })).into_response(),
        Err(err) => error_response(err),
    }
}

/// 查找本机可用的 Chromium 系浏览器可执行文件路径。
fn find_chromium_binary() -> Option<PathBuf> {
    let candidates: &[&str] = if cfg!(windows) {
        &[
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ]
    } else {
        &[
            "/usr/bin/google-chrome",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/microsoft-edge",
        ]
    };
    for p in candidates {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let names: &[&str] = if cfg!(windows) {
        &["chrome.exe", "msedge.exe", "chromium.exe", "brave.exe"]
    } else {
        &[
            "google-chrome",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
        ]
    };
    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// 分配一个本机空闲 TCP 端口供浏览器 CDP 调试端口使用。
fn pick_free_local_port() -> Option<u16> {
    std::net::TcpListener::bind("127.0.0.1:0")
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.port())
}

/// 通过 CDP `/json/list` 读取已打开标签页摘要。
async fn fetch_cdp_tabs(port: u16) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .no_proxy()
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(format!("http://127.0.0.1:{port}/json/list"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let text = resp.text().await.map_err(|e| e.to_string())?;
    let raw: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let tabs: Vec<Value> = raw
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t.get("type").and_then(Value::as_str) == Some("page"))
        .map(|t| {
            serde_json::json!({
                "title": t.get("title").and_then(Value::as_str).unwrap_or(""),
                "url": t.get("url").and_then(Value::as_str).unwrap_or(""),
            })
        })
        .collect();
    Ok(Value::Array(tabs))
}

/// 结束记录的浏览器进程 PID（尽力回收，不因进程已退出报错）。
fn kill_pid_best_effort(pid: u32) {
    if cfg!(windows) {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    } else {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// 将浏览器账号键名映射为安全的目录名；若发生字符替换，追加原始键名的短 SHA-256 后缀避免碰撞。
fn browser_profile_dir_name(key: &str) -> String {
    let sanitized = key.replace(['/', '\\', '.'], "_");
    if sanitized == key {
        sanitized
    } else {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(key.as_bytes());
        let suffix = &hex::encode(digest)[..8];
        format!("{sanitized}_{suffix}")
    }
}

/// 浏览器账号生命周期操作（`POST /api/browser-accounts/{key}/{action}`：
/// `open` / `capture` / `close` / `clear` / `delete`）。
pub async fn browser_account_action(
    State(state): State<AppState>,
    AxumPath((key, action)): AxumPath<(String, String)>,
    payload: Option<Json<Value>>,
) -> Response {
    if action == "delete" {
        let ver = payload
            .as_ref()
            .and_then(|Json(v)| v.get("expected_version"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        return browser_account_delete(
            State(state),
            AxumPath(key),
            Json(ResourceChange {
                expected_version: ver,
                data: Value::Null,
            }),
        )
        .await;
    }
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    if key.is_empty() || key.contains("..") || key.contains('/') || key.contains('\\') {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "无效的浏览器账号标识" })),
        )
            .into_response();
    }
    let Some(row) = store.get("browser_account", &key).ok().flatten() else {
        return error_response(SettingsError::NotFound(key));
    };
    let mut data = row.data.as_object().cloned().unwrap_or_default();
    let profile_dir = state.workspace.as_ref().map(|w| {
        w.root()
            .join("browser-accounts")
            .join(browser_profile_dir_name(&key))
    });
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);

    match action.as_str() {
        "open" => {
            if let Some(dir) = &profile_dir {
                let _ = std::fs::create_dir_all(dir);
            }
            let mut launched = false;
            if let (Some(bin), Some(dir)) = (find_chromium_binary(), profile_dir.as_ref()) {
                let cdp_port = pick_free_local_port();
                let mut cmd = std::process::Command::new(&bin);
                cmd.arg(format!("--user-data-dir={}", dir.display()))
                    .arg("--no-first-run")
                    .arg("--no-default-browser-check");
                if let Some(port) = cdp_port {
                    cmd.arg("--remote-debugging-address=127.0.0.1")
                        .arg(format!("--remote-debugging-port={port}"));
                }
                if let Some(url) = data
                    .get("url")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                {
                    cmd.arg("--").arg(url);
                }
                cmd.stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                if let Ok(child) = cmd.spawn() {
                    data.insert("pid".to_owned(), Value::from(child.id()));
                    data.insert(
                        "browser_path".to_owned(),
                        Value::String(bin.to_string_lossy().into_owned()),
                    );
                    if let Some(port) = cdp_port {
                        data.insert("cdp_port".to_owned(), Value::from(port));
                    }
                    launched = true;
                }
            }
            data.insert(
                "status".to_owned(),
                Value::String(if launched { "open" } else { "profile_ready" }.to_owned()),
            );
            data.insert("last_opened_at".to_owned(), Value::from(now));
        }
        "capture" => {
            let captured_at = now;
            let tabs = if let Some(port) = data.get("cdp_port").and_then(Value::as_u64) {
                fetch_cdp_tabs(port as u16)
                    .await
                    .unwrap_or_else(|_| Value::Array(Vec::new()))
            } else {
                Value::Array(Vec::new())
            };
            if let Some(dir) = &profile_dir {
                let _ = std::fs::create_dir_all(dir);
                let snapshot = serde_json::json!({
                    "account": key,
                    "captured_at": captured_at,
                    "url": data.get("url").cloned().unwrap_or(Value::String(String::new())),
                    "tabs": tabs,
                });
                let _ = std::fs::write(dir.join("snapshot.json"), snapshot.to_string());
            }
            data.insert("captured_tabs".to_owned(), tabs);
            data.insert("status".to_owned(), Value::String("captured".to_owned()));
            data.insert("last_captured_at".to_owned(), Value::from(captured_at));
        }
        "close" => {
            if let Some(pid) = data.get("pid").and_then(Value::as_u64) {
                kill_pid_best_effort(pid as u32);
            }
            data.remove("pid");
            data.remove("cdp_port");
            data.insert("status".to_owned(), Value::String("closed".to_owned()));
            data.insert("last_closed_at".to_owned(), Value::from(now));
        }
        "clear" => {
            if let Some(pid) = data.get("pid").and_then(Value::as_u64) {
                kill_pid_best_effort(pid as u32);
            }
            data.remove("pid");
            data.remove("cdp_port");
            data.remove("captured_tabs");
            if let Some(dir) = &profile_dir
                && dir.is_dir()
            {
                let _ = std::fs::remove_dir_all(dir);
            }
            data.insert("status".to_owned(), Value::String("idle".to_owned()));
            data.remove("last_captured_at");
        }
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "detail": format!("不支持的浏览器账号操作：{other}") })),
            )
                .into_response();
        }
    }

    match store.save(
        "browser_account",
        &key,
        &Value::Object(data.clone()),
        row.version,
    ) {
        Ok(version) => {
            data.insert("id".to_owned(), Value::String(key));
            data.insert("version".to_owned(), Value::from(version));
            Json(Value::Object(data)).into_response()
        }
        Err(err) => error_response(err),
    }
}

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

#[derive(Debug, Deserialize)]
pub struct SkillFileChange {
    pub expected_version: i64,
    #[serde(default = "default_skill_file_path")]
    pub path: String,
    pub content: String,
}

fn default_skill_file_path() -> String {
    "SKILL.md".to_owned()
}

fn is_safe_relative_path(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.contains('\0')
        || trimmed.contains(':')
    {
        return false;
    }
    !trimmed
        .split(['/', '\\'])
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
}

fn sanitize_zip_key(key: &str) -> String {
    let cleaned: String = key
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
        "skill".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub async fn skill_file_save(
    State(state): State<AppState>,
    AxumPath(key): AxumPath<String>,
    Json(payload): Json<SkillFileChange>,
) -> Response {
    if !is_safe_relative_path(&payload.path) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "非法的文件相对路径" })),
        )
            .into_response();
    }
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    let Some(row) = store.get("skill", &key).ok().flatten() else {
        return error_response(SettingsError::NotFound(key));
    };
    let mut data = row.data.as_object().cloned().unwrap_or_default();
    let mut files = data
        .get("files")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    files.insert(payload.path.clone(), Value::String(payload.content.clone()));
    data.insert("files".to_owned(), Value::Object(files));
    if payload.path == "SKILL.md" {
        data.insert("body".to_owned(), Value::String(payload.content));
    }
    match store.save(
        "skill",
        &key,
        &Value::Object(data),
        payload.expected_version,
    ) {
        Ok(version) => Json(serde_json::json!({
            "skill_id": key,
            "path": payload.path,
            "version": version,
        }))
        .into_response(),
        Err(err) => error_response(err),
    }
}

pub async fn skill_export(
    State(state): State<AppState>,
    AxumPath(key): AxumPath<String>,
) -> Response {
    let Some(store) = &state.settings else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --catalog-key" })),
        )
            .into_response();
    };
    match store.get("skill", &key) {
        Ok(Some(row)) => {
            let content = row
                .data
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or("")
                .as_bytes()
                .to_vec();
            let safe_key = sanitize_zip_key(&key);
            let zip = build_stored_zip(&format!("{safe_key}/SKILL.md"), &content);
            Response::builder()
                .status(StatusCode::OK)
                .header("content-type", "application/zip")
                .header(
                    "content-disposition",
                    format!("attachment; filename=\"{safe_key}.zip\""),
                )
                .body(axum::body::Body::from(zip))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Ok(None) => error_response(SettingsError::NotFound(key)),
        Err(err) => error_response(err),
    }
}

/// 生成零依赖的最小 stored ZIP（用于 Skill 导出）。
fn build_stored_zip(filename: &str, data: &[u8]) -> Vec<u8> {
    let name_bytes = filename.as_bytes();
    let crc = crc32_ieee(data);
    let len = data.len() as u32;
    let mut out = Vec::with_capacity(128 + name_bytes.len() * 2 + data.len());

    // Local file header
    out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0u16.to_le_bytes()); // flags
    out.extend_from_slice(&0u16.to_le_bytes()); // compression (stored)
    out.extend_from_slice(&0u16.to_le_bytes()); // mod time
    out.extend_from_slice(&0u16.to_le_bytes()); // mod date
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // extra len
    out.extend_from_slice(name_bytes);
    out.extend_from_slice(data);

    let cd_offset = out.len() as u32;
    // Central directory header
    out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes()); // version made by
    out.extend_from_slice(&20u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // extra
    out.extend_from_slice(&0u16.to_le_bytes()); // comment
    out.extend_from_slice(&0u16.to_le_bytes()); // disk
    out.extend_from_slice(&0u16.to_le_bytes()); // internal attr
    out.extend_from_slice(&0u32.to_le_bytes()); // external attr
    out.extend_from_slice(&0u32.to_le_bytes()); // local header offset
    out.extend_from_slice(name_bytes);

    let cd_size = (out.len() as u32) - cd_offset;
    // End of central directory
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320u32 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fernet_roundtrip_and_version_conflict() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-settings");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("resources.db");
        let key_file = dir.join("catalog.key");
        let key = Fernet::generate_key();
        std::fs::write(&key_file, &key).unwrap();

        let store = SettingsStore::open(&db, &key_file).unwrap();
        let v1 = store
            .save(
                "mcp",
                "demo",
                &serde_json::json!({ "transport": "stdio", "enabled": true }),
                0,
            )
            .unwrap();
        assert_eq!(v1, 1);
        assert!(matches!(
            store.save("mcp", "demo", &serde_json::json!({}), 0),
            Err(SettingsError::VersionConflict)
        ));
        let row = store.get("mcp", "demo").unwrap().unwrap();
        assert_eq!(row.version, 1);
        assert_eq!(row.data["transport"], "stdio");
        store.delete("mcp", "demo", 1).unwrap();
        assert!(store.get("mcp", "demo").unwrap().is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unsafe_paths_and_sanitizes_zip_key() {
        assert!(is_safe_relative_path("SKILL.md"));
        assert!(is_safe_relative_path("refs/notes.md"));
        assert!(!is_safe_relative_path("../escape.md"));
        assert!(!is_safe_relative_path("/etc/passwd"));
        assert!(!is_safe_relative_path("C:\\windows\\win.ini"));
        assert!(!is_safe_relative_path(""));
        assert_eq!(sanitize_zip_key("a/b\r\n\"c"), "a_b___c");
        assert_eq!(sanitize_zip_key(".."), "skill");
    }

    #[test]
    fn browser_profile_dir_name_avoids_collisions() {
        assert_eq!(browser_profile_dir_name("default"), "default");
        let dotted = browser_profile_dir_name("a.b");
        let underscored = browser_profile_dir_name("a_b");
        assert_eq!(underscored, "a_b");
        assert_ne!(dotted, underscored);
        assert!(dotted.starts_with("a_b_"));
    }
}
