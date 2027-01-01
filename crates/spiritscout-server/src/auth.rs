// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 兼容 Python `src/spiritscout/web/auth.py` 的 `admin.db` 认证模块。
//!
//! - 密码哈希格式：`scrypt$n$r$p$<b64url_nopad(salt)>$<b64url_nopad(hash)>`
//! - 会话密钥：`auth.key`（至少 32 字节十六进制文本）
//! - 会话令牌：`v1.<b64url_nopad(json)>.<b64url_nopad(hmac_sha256)>`

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use rusqlite::{Connection, params};
use scrypt::{Params as ScryptParams, scrypt};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::AppState;

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE: &str = "ss_session";
pub const SESSION_TTL_SECONDS: u64 = 7 * 24 * 3600;
const MAX_USERNAME_LEN: usize = 128;
const MAX_PASSWORD_LEN: usize = 4096;
/// 登录限流：同一用户名连续失败阈值
const LOGIN_MAX_FAILURES: usize = 5;
/// 登录限流：滑动窗口与锁定时长（秒）
const LOGIN_LOCKOUT_SECS: u64 = 60;
/// 登录限流表软上限，超出时顺手清理已过期记录
const LOGIN_MAX_TRACKED_USERS: usize = 1024;

#[derive(Debug, Default)]
struct LoginAttempt {
    failures: usize,
    first_failure_at: u64,
    locked_until: u64,
}

#[derive(Debug, Default)]
struct LoginRateLimiter {
    entries: HashMap<String, LoginAttempt>,
}

impl LoginRateLimiter {
    /// 检查指定用户名是否处于锁定期；若已锁定返回剩余秒数（至少 1 秒）。
    fn check_locked(&mut self, username: &str, now: u64) -> Option<u64> {
        let entry = self.entries.get(username)?;
        if entry.locked_until > now {
            return Some(entry.locked_until - now);
        }
        if entry.locked_until > 0
            || now.saturating_sub(entry.first_failure_at) >= LOGIN_LOCKOUT_SECS
        {
            self.entries.remove(username);
        }
        None
    }

    /// 记录一次登录失败；若本次恰好触发锁定则返回锁定时长（秒）。
    fn record_failure(&mut self, username: &str, now: u64) -> Option<u64> {
        if self.entries.len() >= LOGIN_MAX_TRACKED_USERS {
            self.entries.retain(|_, entry| {
                entry.locked_until > now
                    || (entry.locked_until == 0
                        && now.saturating_sub(entry.first_failure_at) < LOGIN_LOCKOUT_SECS)
            });
        }
        let entry = self.entries.entry(username.to_owned()).or_default();
        if entry.failures == 0
            || entry.locked_until > 0
            || now.saturating_sub(entry.first_failure_at) >= LOGIN_LOCKOUT_SECS
        {
            entry.failures = 0;
            entry.first_failure_at = now;
            entry.locked_until = 0;
        }
        entry.failures += 1;
        if entry.failures >= LOGIN_MAX_FAILURES {
            entry.locked_until = now.saturating_add(LOGIN_LOCKOUT_SECS);
            return Some(LOGIN_LOCKOUT_SECS);
        }
        None
    }

    /// 登录成功后清除该用户名的失败计数与锁定状态。
    fn record_success(&mut self, username: &str) {
        self.entries.remove(username);
    }
}

fn login_rate_limiter() -> &'static Mutex<LoginRateLimiter> {
    static LIMITER: OnceLock<Mutex<LoginRateLimiter>> = OnceLock::new();
    LIMITER.get_or_init(|| Mutex::new(LoginRateLimiter::default()))
}

fn too_many_requests_response(retry_after: u64) -> Response {
    let mut resp = (
        StatusCode::TOO_MANY_REQUESTS,
        Json(serde_json::json!({ "detail": "登录失败次数过多，请稍后再试" })),
    )
        .into_response();
    if let Ok(val) = HeaderValue::from_str(&retry_after.max(1).to_string()) {
        resp.headers_mut().insert(header::RETRY_AFTER, val);
    }
    resp
}

/// 复用 `fernet::Fernet::generate_key()`（CSPRNG）生成会话随机 nonce（32 位十六进制字符）。
fn generate_nonce() -> String {
    let random_key = fernet::Fernet::generate_key();
    let digest = Sha256::digest(random_key.as_bytes());
    hex::encode(digest)[..32].to_owned()
}

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("SQLite 错误：{0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("读取会话密钥失败")]
    KeyIo(String),
    #[error("会话密钥文件损坏")]
    InvalidKey,
    #[error("异步任务执行失败：{0}")]
    Blocking(String),
}

#[derive(Debug, Clone)]
pub struct AdminStore {
    db_path: Arc<PathBuf>,
    key_path: Arc<PathBuf>,
}

#[derive(Debug, Deserialize)]
pub struct LoginPayload {
    pub username: String,
    pub password: String,
}

impl AdminStore {
    pub fn open(db_path: impl AsRef<Path>, key_path: impl AsRef<Path>) -> Result<Self, AuthError> {
        let db_path = db_path.as_ref().to_path_buf();
        let key_path = key_path.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(&db_path)?;
        crate::db::configure_sqlite(&conn);
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS admins (
                username TEXT PRIMARY KEY,
                password_hash TEXT NOT NULL,
                created_at REAL NOT NULL,
                updated_at REAL NOT NULL
            );",
        )?;
        Ok(Self {
            db_path: Arc::new(db_path),
            key_path: Arc::new(key_path),
        })
    }

    pub fn has_admins(&self) -> Result<bool, AuthError> {
        let conn = Connection::open(self.db_path.as_path())?;
        crate::db::configure_sqlite(&conn);
        match conn.query_row("SELECT 1 FROM admins LIMIT 1", [], |_| Ok(true)) {
            Ok(v) => Ok(v),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(false),
            Err(err) => Err(AuthError::Sqlite(err)),
        }
    }

    /// 在阻塞线程池中执行 [`Self::has_admins`]，避免阻塞 Tokio worker 线程。
    pub async fn has_admins_async(&self) -> Result<bool, AuthError> {
        let store = self.clone();
        tokio::task::spawn_blocking(move || store.has_admins())
            .await
            .map_err(|err| AuthError::Blocking(err.to_string()))?
    }

    fn hash_for(&self, username: &str) -> Option<String> {
        let conn = Connection::open(self.db_path.as_path()).ok()?;
        crate::db::configure_sqlite(&conn);
        conn.query_row(
            "SELECT password_hash FROM admins WHERE username=?1",
            params![username],
            |row| row.get::<_, String>(0),
        )
        .ok()
    }

    pub fn verify(&self, username: &str, password: &str) -> bool {
        let Some(stored) = self.hash_for(username) else {
            return false;
        };
        verify_password(password, &stored)
    }

    pub fn password_fingerprint(&self, username: &str) -> Option<String> {
        let stored = self.hash_for(username)?;
        let digest = Sha256::digest(stored.as_bytes());
        Some(hex::encode(digest)[..16].to_owned())
    }

    fn secret(&self) -> Result<Vec<u8>, AuthError> {
        let raw = std::fs::read_to_string(self.key_path.as_path())
            .map_err(|e| AuthError::KeyIo(e.to_string()))?;
        let key = hex::decode(raw.trim()).map_err(|_| AuthError::InvalidKey)?;
        if key.len() < 32 {
            return Err(AuthError::InvalidKey);
        }
        Ok(key)
    }

    fn sign(&self, body: &str) -> Result<String, AuthError> {
        let key = self.secret()?;
        let mut mac = HmacSha256::new_from_slice(&key).map_err(|_| AuthError::InvalidKey)?;
        mac.update(body.as_bytes());
        Ok(URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
    }

    pub fn issue_session(&self, username: &str) -> Result<String, AuthError> {
        let now = now_secs();
        let pv = self.password_fingerprint(username).unwrap_or_default();
        let nonce = generate_nonce();
        let payload = serde_json::json!({
            "u": username,
            "iat": now,
            "exp": now + SESSION_TTL_SECONDS,
            "pv": pv,
            "n": nonce,
        });
        let encoded = URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
        let body = format!("v1.{encoded}");
        let sig = self.sign(&body)?;
        Ok(format!("{body}.{sig}"))
    }

    pub fn verify_session(&self, token: &str) -> Option<String> {
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() != 3 || parts[0] != "v1" {
            return None;
        }
        let body = format!("{}.{}", parts[0], parts[1]);
        let expected_sig = self.sign(&body).ok()?;
        if !ct_eq(parts[2].as_bytes(), expected_sig.as_bytes()) {
            return None;
        }
        let decoded = URL_SAFE_NO_PAD.decode(parts[1]).ok()?;
        let payload: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
        let username = payload.get("u")?.as_str()?;
        let exp = payload.get("exp")?.as_u64()?;
        let pv = payload.get("pv")?.as_str()?;
        if username.is_empty() || exp < now_secs() {
            return None;
        }
        let current_pv = self.password_fingerprint(username)?;
        if !ct_eq(pv.as_bytes(), current_pv.as_bytes()) {
            return None;
        }
        Some(username.to_owned())
    }
}

/// 校验 Python `cryptography` / `hashlib.scrypt` 生成的 `scrypt$n$r$p$salt$hash`。
pub fn verify_password(password: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 6 || parts[0] != "scrypt" {
        return false;
    }
    let Ok(n) = parts[1].parse::<u64>() else {
        return false;
    };
    let Ok(r) = parts[2].parse::<u32>() else {
        return false;
    };
    let Ok(p) = parts[3].parse::<u32>() else {
        return false;
    };
    if !n.is_power_of_two()
        || !(1..=(1 << 18)).contains(&n)
        || !(1..=32).contains(&r)
        || !(1..=16).contains(&p)
    {
        return false;
    }
    let log_n = n.trailing_zeros() as u8;
    let Ok(salt) = URL_SAFE_NO_PAD.decode(parts[4]) else {
        return false;
    };
    let Ok(expected) = URL_SAFE_NO_PAD.decode(parts[5]) else {
        return false;
    };
    if !(8..=64).contains(&salt.len()) || !(16..=64).contains(&expected.len()) {
        return false;
    }
    let Ok(params) = ScryptParams::new(log_n, r, p, expected.len()) else {
        return false;
    };
    let mut derived = vec![0u8; expected.len()];
    if scrypt(password.as_bytes(), &salt, &params, &mut derived).is_err() {
        return false;
    }
    ct_eq(&derived, &expected)
}

pub fn hash_password(password: &str, salt: &[u8]) -> String {
    let log_n = 14u8;
    let r = 8u32;
    let p = 1u32;
    let params = ScryptParams::new(log_n, r, p, 32).expect("valid scrypt params");
    let mut derived = vec![0u8; 32];
    scrypt(password.as_bytes(), salt, &params, &mut derived).expect("scrypt compute");
    format!(
        "scrypt${}${}${}${}${}",
        1u64 << log_n,
        r,
        p,
        URL_SAFE_NO_PAD.encode(salt),
        URL_SAFE_NO_PAD.encode(&derived)
    )
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub async fn login(State(state): State<AppState>, Json(payload): Json<LoginPayload>) -> Response {
    let Some(auth) = &state.auth else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "未配置管理员凭据" })),
        )
            .into_response();
    };
    match auth.has_admins_async().await {
        Ok(true) => {}
        Ok(false) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "detail": "未配置管理员凭据" })),
            )
                .into_response();
        }
        Err(_) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({ "detail": "认证数据库暂时不可用" })),
            )
                .into_response();
        }
    }
    let username = payload.username.trim().to_owned();
    let password = payload.password;
    if username.is_empty() || username.len() > MAX_USERNAME_LEN || password.len() > MAX_PASSWORD_LEN
    {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "detail": "用户名或密码错误" })),
        )
            .into_response();
    }
    if let Some(retry_after) = login_rate_limiter()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .check_locked(&username, now_secs())
    {
        return too_many_requests_response(retry_after);
    }
    let auth_clone = auth.clone();
    let user_clone = username.clone();
    let verified = tokio::task::spawn_blocking(move || auth_clone.verify(&user_clone, &password))
        .await
        .unwrap_or(false);
    if !verified {
        if let Some(retry_after) = login_rate_limiter()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record_failure(&username, now_secs())
        {
            return too_many_requests_response(retry_after);
        }
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "detail": "用户名或密码错误" })),
        )
            .into_response();
    }
    login_rate_limiter()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .record_success(&username);
    match auth.issue_session(&username) {
        Ok(token) => {
            let mut resp =
                Json(serde_json::json!({ "ok": true, "username": username })).into_response();
            let cookie = format!(
                "{SESSION_COOKIE}={token}; Max-Age={SESSION_TTL_SECONDS}; HttpOnly; SameSite=Lax; Path=/"
            );
            if let Ok(val) = HeaderValue::from_str(&cookie) {
                resp.headers_mut().insert(header::SET_COOKIE, val);
            }
            resp
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
    }
}

pub async fn logout() -> Response {
    let mut resp = StatusCode::NO_CONTENT.into_response();
    let cookie = format!("{SESSION_COOKIE}=; Max-Age=0; HttpOnly; SameSite=Lax; Path=/");
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrypt_hash_and_session_roundtrip() {
        let salt = b"0123456789abcdef";
        let hash = hash_password("test-secret", salt);
        assert!(verify_password("test-secret", &hash));
        assert!(!verify_password("wrong-secret", &hash));

        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/test-auth");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("admin.db");
        let key_file = dir.join("auth.key");
        std::fs::write(&key_file, hex::encode([7u8; 32])).unwrap();

        let store = AdminStore::open(&db, &key_file).unwrap();
        let conn = Connection::open(&db).unwrap();
        conn.execute(
            "INSERT INTO admins(username, password_hash, created_at, updated_at) VALUES(?1,?2,0,0)",
            params!["spiritscout", hash],
        )
        .unwrap();
        assert!(store.verify("spiritscout", "test-secret"));
        let token = store.issue_session("spiritscout").unwrap();
        assert_eq!(store.verify_session(&token).as_deref(), Some("spiritscout"));
        assert!(store.verify_session(&format!("{token}x")).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn key_io_error_does_not_leak_raw_message() {
        let err = AuthError::KeyIo(r"C:\secret\auth.key: permission denied".to_owned());
        let text = err.to_string();
        assert_eq!(text, "读取会话密钥失败");
        assert!(!text.contains("auth.key"));
        assert!(!text.contains("permission"));
    }

    #[test]
    fn session_nonce_is_csprng_and_unique() {
        use std::collections::HashSet;

        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-auth-nonce");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("admin.db");
        let key_file = dir.join("auth.key");
        std::fs::write(&key_file, hex::encode([9u8; 32])).unwrap();

        let store = AdminStore::open(&db, &key_file).unwrap();
        let mut nonces = HashSet::new();
        let pid = std::process::id() as u128;
        for _ in 0..16 {
            let token = store.issue_session("spiritscout").unwrap();
            let parts: Vec<&str> = token.split('.').collect();
            assert_eq!(parts.len(), 3);
            let decoded = URL_SAFE_NO_PAD.decode(parts[1]).unwrap();
            let payload: serde_json::Value = serde_json::from_slice(&decoded).unwrap();
            let nonce = payload.get("n").unwrap().as_str().unwrap();
            let iat = payload.get("iat").unwrap().as_u64().unwrap() as u128;
            let legacy = format!("{:x}", iat ^ pid);
            assert_eq!(nonce.len(), 32);
            assert!(nonce.chars().all(|c| c.is_ascii_hexdigit()));
            assert_ne!(nonce, legacy);
            assert!(nonces.insert(nonce.to_owned()), "nonce 出现重复");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn login_rate_limiter_locks_and_resets_on_success() {
        let mut limiter = LoginRateLimiter::default();
        let t0 = 1_700_000_000u64;

        // 连续失败 4 次不锁定
        for i in 0..4 {
            assert_eq!(limiter.record_failure("alice", t0 + i), None);
            assert_eq!(limiter.check_locked("alice", t0 + i), None);
        }

        // 第 5 次连续失败触发 60 秒锁定
        assert_eq!(
            limiter.record_failure("alice", t0 + 4),
            Some(LOGIN_LOCKOUT_SECS)
        );
        assert_eq!(
            limiter.check_locked("alice", t0 + 4),
            Some(LOGIN_LOCKOUT_SECS)
        );
        assert_eq!(
            limiter.check_locked("alice", t0 + 34),
            Some(LOGIN_LOCKOUT_SECS - 30)
        );
        // 其他用户不受影响
        assert_eq!(limiter.check_locked("bob", t0 + 4), None);

        // 锁定期满后自动解除
        assert_eq!(
            limiter.check_locked("alice", t0 + 4 + LOGIN_LOCKOUT_SECS),
            None
        );

        // 失败 3 次后成功登录应清零，再连续失败 4 次不锁定
        for i in 0..3 {
            assert_eq!(limiter.record_failure("bob", t0 + i), None);
        }
        limiter.record_success("bob");
        for i in 0..4 {
            assert_eq!(limiter.record_failure("bob", t0 + 10 + i), None);
            assert_eq!(limiter.check_locked("bob", t0 + 10 + i), None);
        }

        // 滑动窗口过期后重新计数，不提前锁定
        assert_eq!(
            limiter.record_failure("bob", t0 + 10 + LOGIN_LOCKOUT_SECS),
            None
        );
        assert_eq!(
            limiter.check_locked("bob", t0 + 10 + LOGIN_LOCKOUT_SECS),
            None
        );
    }

    #[tokio::test]
    async fn has_admins_async_matches_sync() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-auth-async");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("admin.db");
        let key_file = dir.join("auth.key");
        std::fs::write(&key_file, hex::encode([3u8; 32])).unwrap();

        let store = AdminStore::open(&db, &key_file).unwrap();
        assert!(!store.has_admins().unwrap());
        assert_eq!(
            store.has_admins_async().await.unwrap(),
            store.has_admins().unwrap()
        );

        let hash = hash_password("test-secret", b"0123456789abcdef");
        let conn = Connection::open(&db).unwrap();
        conn.execute(
            "INSERT INTO admins(username, password_hash, created_at, updated_at) VALUES(?1,?2,0,0)",
            params!["admin", hash],
        )
        .unwrap();
        assert!(store.has_admins().unwrap());
        assert_eq!(
            store.has_admins_async().await.unwrap(),
            store.has_admins().unwrap()
        );

        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
