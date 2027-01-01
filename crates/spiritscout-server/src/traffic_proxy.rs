// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 原生 Rust 流量录制代理（移植自原 Go `traffic-proxy/main.go`）。
//!
//! 只监听回环地址 `127.0.0.1:0`；支持 `Basic` 代理鉴权（常量时间校验）、
//! hop-by-hop 头剥离、32 MiB 上限请求/响应体落盘与 SHA-256 计算、HTTP 转发录制及 `CONNECT` 隧道。

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    extract::{Path as AxumPath, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use base64::Engine as _;
use futures_util::StreamExt;
use rcgen::{BasicConstraints, CertificateParams, DistinguishedName, DnType, IsCa, KeyPair};
use rusqlite::{Connection, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

use crate::AppState;

pub const BODY_LIMIT: u64 = 32 << 20;
pub const HEADER_BUDGET: usize = 262_144;
pub const PROXY_ERROR_HEADER: &str = "X-SpiritScout-Proxy-Error";
pub const PROXY_TIMEOUT_HEADER: &str = "X-SpiritScout-Proxy-Timeout";

static KEY_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize)]
pub struct BodyInfo {
    pub file: String,
    pub bytes: u64,
    pub total: u64,
    pub complete: bool,
    pub truncated: bool,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 流式请求/响应体录制器：写入失败或超过 32 MiB 不中断目标流量。
pub struct BodyRecorder {
    file: Option<File>,
    info: BodyInfo,
    hasher: Sha256,
    closed: bool,
}

impl BodyRecorder {
    pub fn create(root: &Path, name: &str) -> Self {
        let _ = std::fs::create_dir_all(root);
        let path = root.join(name);
        let (file, error) = match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(f) => (Some(f), None),
            Err(_) => (None, Some("capture_write_failed".to_owned())),
        };
        Self {
            file,
            info: BodyInfo {
                file: name.to_owned(),
                bytes: 0,
                total: 0,
                complete: false,
                truncated: false,
                sha256: String::new(),
                error,
            },
            hasher: Sha256::new(),
            closed: false,
        }
    }

    pub fn write_chunk(&mut self, data: &[u8]) {
        if self.closed {
            return;
        }
        self.info.total += data.len() as u64;
        let remaining = BODY_LIMIT.saturating_sub(self.info.bytes) as usize;
        let keep = data.len().min(remaining);
        if keep > 0
            && let Some(file) = self.file.as_mut()
        {
            match file.write_all(&data[..keep]) {
                Ok(()) => {
                    self.info.bytes += keep as u64;
                    self.hasher.update(&data[..keep]);
                }
                Err(_) => {
                    self.info.error = Some("capture_write_failed".to_owned());
                    self.file = None;
                }
            }
        }
        self.info.truncated = self.info.total > self.info.bytes;
    }

    pub fn finish(mut self, complete: bool) -> BodyInfo {
        self.closed = true;
        if let Some(mut file) = self.file.take()
            && file.flush().is_err()
        {
            self.info.error = Some("capture_close_failed".to_owned());
        }
        self.info.complete = complete && !self.info.truncated && self.info.error.is_none();
        self.info.sha256 = hex::encode(self.hasher.finalize());
        self.info
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ExchangeRecord {
    pub kind: &'static str,
    pub key: String,
    pub context: String,
    pub protocol: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub started: f64,
    pub duration_ms: f64,
    pub request_headers: Vec<[String; 2]>,
    pub response_headers: Vec<[String; 2]>,
    pub request: BodyInfo,
    pub response: BodyInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 常量时间字节比较（避免认证密钥时序侧信道）。
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// 解析并校验 `Proxy-Authorization: Basic <base64(user:secret)>`。
pub fn verify_proxy_basic_auth(
    header_value: Option<&str>,
    expected_secret: &str,
) -> Option<String> {
    let raw = header_value?.trim().strip_prefix("Basic ")?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .ok()?;
    let text = std::str::from_utf8(&decoded).ok()?;
    let (user, secret) = text.split_once(':')?;
    if user.len() > 100 || !constant_time_eq(secret.as_bytes(), expected_secret.as_bytes()) {
        return None;
    }
    Some(user.to_owned())
}

/// 过滤 hop-by-hop 头（与 Go 版 `stripHop` 语义一致）。
pub fn strip_hop_headers(
    headers: &[(String, String)],
    keep_upgrade: bool,
) -> Vec<(String, String)> {
    let mut connection_tokens: Vec<String> = Vec::new();
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("connection") {
            for tok in v.split(',') {
                let t = tok.trim().to_ascii_lowercase();
                if !t.is_empty() && (!keep_upgrade || t != "upgrade") {
                    connection_tokens.push(t);
                }
            }
        }
    }
    headers
        .iter()
        .filter(|(k, _)| {
            let lower = k.to_ascii_lowercase();
            if connection_tokens.iter().any(|t| t == &lower) {
                return false;
            }
            if matches!(
                lower.as_str(),
                "proxy-authorization"
                    | "proxy-connection"
                    | "keep-alive"
                    | "te"
                    | "trailer"
                    | "transfer-encoding"
            ) {
                return false;
            }
            if !keep_upgrade && matches!(lower.as_str(), "connection" | "upgrade") {
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

/// 规范化记录用请求/响应头，并限制总字节数不超过 `HEADER_BUDGET`。
pub fn collect_headers(headers: &[(String, String)], host: Option<&str>) -> Vec<[String; 2]> {
    let mut out = Vec::new();
    let mut remaining = HEADER_BUDGET;
    if let Some(h) = host
        && !h.is_empty()
    {
        out.push(["Host".to_owned(), h.to_owned()]);
    }
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("proxy-authorization") {
            continue;
        }
        if remaining == 0 {
            break;
        }
        let clipped_len = v.len().min(remaining);
        let mut end = clipped_len;
        while !v.is_char_boundary(end) {
            end -= 1;
        }
        let val = &v[..end];
        remaining = remaining.saturating_sub(k.len() + val.len());
        out.push([k.clone(), val.to_owned()]);
    }
    out
}

fn next_exchange_key() -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = KEY_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{ts:x}{seq:08x}")
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[derive(Debug, Clone)]
pub struct ProxyConfig {
    pub root: PathBuf,
    pub secret: String,
}

#[derive(Clone)]
struct ProxyState {
    config: Arc<ProxyConfig>,
    client: reqwest::Client,
    sink: tokio::sync::mpsc::UnboundedSender<ExchangeRecord>,
}

pub struct ProxyHandle {
    pub addr: SocketAddr,
    pub ca_file: PathBuf,
    pub secret: String,
    shutdown_tx: watch::Sender<bool>,
}

impl ProxyHandle {
    pub fn address(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn stop(&self) {
        let _ = self.shutdown_tx.send(true);
    }
}

/// 生成会话级自签根 CA 并导出 `ca-cert.pem`（不修改系统信任库）。
pub fn generate_ephemeral_ca(root: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(root)?;
    let mut params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, "SpiritScout Session CA");
    params.distinguished_name = dn;
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let key_pair = KeyPair::generate().map_err(|e| std::io::Error::other(e.to_string()))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let ca_path = root.join("ca-cert.pem");
    std::fs::write(&ca_path, cert.pem())?;
    Ok(ca_path)
}

/// 将单条录制记录写入会话 `traffic.db`（与 `queries::WorkspaceReader::session_traffic` 表结构对齐）。
pub fn record_exchange_to_sqlite(db_path: &Path, rec: &ExchangeRecord) -> rusqlite::Result<()> {
    if let Some(parent) = db_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = Connection::open(db_path)?;
    crate::db::configure_sqlite(&conn);
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS requests (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            method TEXT,
            url TEXT,
            status INTEGER,
            duration_ms REAL,
            created_at REAL
        );",
    )?;
    conn.execute(
        "INSERT INTO requests (method, url, status, duration_ms, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            rec.method,
            rec.url,
            rec.status.map(i64::from).unwrap_or(0),
            rec.duration_ms,
            rec.started,
        ],
    )?;
    Ok(())
}

/// 生成 32 字节（64 位十六进制）CSPRNG 代理认证密钥。
fn generate_secret() -> String {
    let mut hasher = Sha256::new();
    hasher.update(fernet::Fernet::generate_key().as_bytes());
    hasher.update(KEY_SEQ.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    hex::encode(hasher.finalize())
}

/// 进程内会话级流量代理注册表。
#[derive(Debug, Clone, Default)]
pub struct ProxyRegistry {
    inner: Arc<Mutex<HashMap<String, ProxyInfo>>>,
}

#[derive(Debug)]
struct ProxyInfo {
    addr: SocketAddr,
    ca_file: PathBuf,
    shutdown_tx: watch::Sender<bool>,
}

impl ProxyRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, session_id: String, handle: &ProxyHandle) {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = map.insert(
            session_id,
            ProxyInfo {
                addr: handle.addr,
                ca_file: handle.ca_file.clone(),
                shutdown_tx: handle.shutdown_tx.clone(),
            },
        ) {
            let _ = prev.shutdown_tx.send(true);
        }
    }

    pub fn stop(&self, session_id: &str) -> bool {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(info) = map.remove(session_id) {
            let _ = info.shutdown_tx.send(true);
            true
        } else {
            false
        }
    }

    pub fn status(&self, session_id: &str) -> Option<(String, String)> {
        let map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        map.get(session_id).map(|info| {
            (
                format!("http://{}", info.addr),
                info.ca_file.to_string_lossy().into_owned(),
            )
        })
    }
}

/// 启动会话级流量录制代理并自动将记录写入 `traffic.db`（`POST /api/sessions/{id}/traffic-proxy/start`）。
pub async fn start_session_proxy(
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
    if session_id.is_empty()
        || session_id.contains("..")
        || session_id.contains('/')
        || session_id.contains('\\')
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "无效的会话 ID" })),
        )
            .into_response();
    }
    let session_dir = reader.root().join("sessions").join(&session_id);
    if !session_dir.is_dir() {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("会话不存在：{session_id}") })),
        )
            .into_response();
    }
    let root = session_dir.join("traffic-blobs");
    let db_path = session_dir.join("traffic.db");
    let secret = generate_secret();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ExchangeRecord>();
    tokio::spawn(async move {
        while let Some(rec) = rx.recv().await {
            let _ = record_exchange_to_sqlite(&db_path, &rec);
        }
    });
    match start_recording_proxy(
        ProxyConfig {
            root,
            secret: secret.clone(),
        },
        tx,
    )
    .await
    {
        Ok(handle) => {
            let address = handle.address();
            let ca_file = handle.ca_file.to_string_lossy().into_owned();
            state.traffic_proxies.insert(session_id.clone(), &handle);
            Json(serde_json::json!({
                "ok": true,
                "running": true,
                "session_id": session_id,
                "address": address,
                "ca_file": ca_file,
                "secret": secret,
            }))
            .into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err.to_string() })),
        )
            .into_response(),
    }
}

/// 停止会话级流量录制代理（`POST /api/sessions/{id}/traffic-proxy/stop`）。
pub async fn stop_session_proxy(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    let stopped = state.traffic_proxies.stop(&session_id);
    Json(serde_json::json!({
        "ok": true,
        "running": false,
        "stopped": stopped,
        "session_id": session_id,
    }))
    .into_response()
}

/// 查询会话级流量录制代理状态（`GET /api/sessions/{id}/traffic-proxy/status`）。
pub async fn session_proxy_status(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    match state.traffic_proxies.status(&session_id) {
        Some((address, ca_file)) => Json(serde_json::json!({
            "running": true,
            "session_id": session_id,
            "address": address,
            "ca_file": ca_file,
        }))
        .into_response(),
        None => Json(serde_json::json!({
            "running": false,
            "session_id": session_id,
        }))
        .into_response(),
    }
}

/// 在 `127.0.0.1:0` 启动原生 Rust 流量录制代理。
pub async fn start_recording_proxy(
    config: ProxyConfig,
    sink: tokio::sync::mpsc::UnboundedSender<ExchangeRecord>,
) -> std::io::Result<ProxyHandle> {
    if config.secret.len() < 32 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "代理密钥长度至少需要 32 字节",
        ));
    }
    let ca_file = generate_ephemeral_ca(&config.root)?;
    let secret = config.secret.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let state = ProxyState {
        config: Arc::new(config),
        client,
        sink,
    };

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else { continue };
                    let st = state.clone();
                    tokio::spawn(async move {
                        let _ = handle_client(stream, st).await;
                    });
                }
            }
        }
    });

    Ok(ProxyHandle {
        addr,
        ca_file,
        secret,
        shutdown_tx,
    })
}

async fn handle_client(mut client: TcpStream, state: ProxyState) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = client.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > 65_536 {
            let _ = client
                .write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\n\r\n")
                .await;
            return Ok(());
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end - 4]);
    let mut lines = head.lines();
    let Some(req_line) = lines.next() else {
        return Ok(());
    };
    let mut parts = req_line.split_whitespace();
    let (Some(method), Some(target), Some(_ver)) = (parts.next(), parts.next(), parts.next())
    else {
        return Ok(());
    };
    let mut req_headers = Vec::new();
    let mut proxy_auth = None;
    let mut host_header = None;
    let mut content_length: u64 = 0;
    let mut invalid_content_length = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_owned();
            let val = v.trim().to_owned();
            if key.eq_ignore_ascii_case("proxy-authorization") {
                proxy_auth = Some(val.clone());
            } else if key.eq_ignore_ascii_case("host") {
                host_header = Some(val.clone());
            } else if key.eq_ignore_ascii_case("content-length") {
                match val.parse::<u64>() {
                    Ok(len) => content_length = len,
                    Err(_) => invalid_content_length = true,
                }
            }
            req_headers.push((key, val));
        }
    }

    let Some(user) = verify_proxy_basic_auth(proxy_auth.as_deref(), &state.config.secret) else {
        client
            .write_all(
                b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"SpiritScout session\"\r\nContent-Length: 0\r\n\r\n",
            )
            .await?;
        return Ok(());
    };

    if method.eq_ignore_ascii_case("CONNECT") {
        let mut upstream = match TcpStream::connect(target).await {
            Ok(s) => s,
            Err(_) => {
                client
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                    .await?;
                return Ok(());
            }
        };
        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await?;
        let started_at = now_secs();
        let timer = Instant::now();
        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
        let key = next_exchange_key();
        let _ = state.sink.send(ExchangeRecord {
            kind: "exchange",
            key: key.clone(),
            context: user,
            protocol: "CONNECT".to_owned(),
            method: "CONNECT".to_owned(),
            url: format!("https://{target}"),
            status: Some(200),
            started: started_at,
            duration_ms: timer.elapsed().as_secs_f64() * 1000.0,
            request_headers: collect_headers(&req_headers, host_header.as_deref()),
            response_headers: Vec::new(),
            request: BodyRecorder::create(&state.config.root, &format!("{key}-request.bin"))
                .finish(true),
            response: BodyRecorder::create(&state.config.root, &format!("{key}-response.bin"))
                .finish(true),
            error: None,
        });
        return Ok(());
    }

    if !target.starts_with("http://") {
        client
            .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
            .await?;
        return Ok(());
    }

    if invalid_content_length {
        client
            .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
            .await?;
        return Ok(());
    }
    if content_length > BODY_LIMIT {
        client
            .write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\n\r\n")
            .await?;
        return Ok(());
    }

    let target_len = content_length as usize;
    let mut req_body = buf[header_end..].to_vec();
    if req_body.len() > target_len {
        req_body.truncate(target_len);
    }
    while req_body.len() < target_len {
        let to_read = (target_len - req_body.len()).min(chunk.len());
        let n = client.read(&mut chunk[..to_read]).await?;
        if n == 0 {
            break;
        }
        req_body.extend_from_slice(&chunk[..n]);
    }
    let key = next_exchange_key();
    let started_at = now_secs();
    let timer = Instant::now();
    let mut req_sink = BodyRecorder::create(&state.config.root, &format!("{key}-request.bin"));
    req_sink.write_chunk(&req_body);
    let mut res_sink = BodyRecorder::create(&state.config.root, &format!("{key}-response.bin"));

    let mut out_req = state
        .client
        .request(
            reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET),
            target,
        )
        .body(req_body);
    for (k, v) in strip_hop_headers(&req_headers, false) {
        if !k.eq_ignore_ascii_case("host") && !k.eq_ignore_ascii_case("content-length") {
            out_req = out_req.header(&k, &v);
        }
    }

    let (status, resp_headers, error) = match out_req.send().await {
        Ok(resp) => {
            let status_code = resp.status().as_u16();
            let reason = resp.status().canonical_reason().unwrap_or("");
            // 限制上游响应头累计字节数，避免恶意或异常响应导致无界内存分配。
            let mut header_bytes = 0usize;
            let mut raw_headers: Vec<(String, String)> = Vec::new();
            for (k, v) in resp.headers() {
                let name = k.as_str();
                if name.eq_ignore_ascii_case(PROXY_ERROR_HEADER)
                    || name.eq_ignore_ascii_case(PROXY_TIMEOUT_HEADER)
                {
                    continue;
                }
                let val = v.to_str().unwrap_or("");
                let entry_len = name.len().saturating_add(val.len());
                if header_bytes.saturating_add(entry_len) > HEADER_BUDGET {
                    break;
                }
                header_bytes += entry_len;
                raw_headers.push((name.to_owned(), val.to_owned()));
            }

            let mut stream = resp.bytes_stream();
            let mut body = Vec::new();
            let mut streaming = false;
            let mut body_ok = true;
            while let Some(item) = stream.next().await {
                match item {
                    Ok(chunk) => {
                        res_sink.write_chunk(&chunk);
                        if !streaming {
                            if body.len().saturating_add(chunk.len()) <= BODY_LIMIT as usize {
                                body.extend_from_slice(&chunk);
                            } else {
                                // 响应体超过 32 MiB：切换为直通流式写出，避免内存无界增长且不中断流量。
                                streaming = true;
                                let reply =
                                    format_response_head(status_code, reason, &raw_headers, None);
                                let _ = client.write_all(reply.as_bytes()).await;
                                let _ = client.write_all(&body).await;
                                body.clear();
                                body.shrink_to_fit();
                                let _ = client.write_all(&chunk).await;
                            }
                        } else {
                            let _ = client.write_all(&chunk).await;
                        }
                    }
                    Err(_) => {
                        body_ok = false;
                        break;
                    }
                }
            }
            if !streaming {
                if body_ok {
                    let reply =
                        format_response_head(status_code, reason, &raw_headers, Some(body.len()));
                    let _ = client.write_all(reply.as_bytes()).await;
                    let _ = client.write_all(&body).await;
                } else {
                    let reply = format!(
                        "HTTP/1.1 502 Bad Gateway\r\n{PROXY_ERROR_HEADER}: UpstreamBodyError\r\nContent-Length: 0\r\n\r\n"
                    );
                    let _ = client.write_all(reply.as_bytes()).await;
                }
            }
            let err_opt = if body_ok {
                None
            } else {
                Some("UpstreamBodyError".to_owned())
            };
            (Some(status_code), raw_headers, err_opt)
        }
        Err(err) => {
            let timeout = err.is_timeout();
            let mut reply = format!(
                "HTTP/1.1 502 Bad Gateway\r\n{PROXY_ERROR_HEADER}: UpstreamRequestError\r\n"
            );
            if timeout {
                reply.push_str(&format!("{PROXY_TIMEOUT_HEADER}: true\r\n"));
            }
            reply.push_str("Content-Length: 0\r\n\r\n");
            let _ = client.write_all(reply.as_bytes()).await;
            (None, Vec::new(), Some("UpstreamRequestError".to_owned()))
        }
    };

    let _ = state.sink.send(ExchangeRecord {
        kind: "exchange",
        key,
        context: user,
        protocol: "HTTP".to_owned(),
        method: method.to_owned(),
        url: target.to_owned(),
        status,
        started: started_at,
        duration_ms: timer.elapsed().as_secs_f64() * 1000.0,
        request_headers: collect_headers(&req_headers, host_header.as_deref()),
        response_headers: collect_headers(&resp_headers, None),
        request: req_sink.finish(true),
        response: res_sink.finish(error.is_none()),
        error,
    });
    Ok(())
}

/// 组装转发给客户端的 HTTP/1.1 响应头；`content_length` 为 `None` 时走无长度的 `Connection: close` 流式写出。
fn format_response_head(
    status_code: u16,
    reason: &str,
    headers: &[(String, String)],
    content_length: Option<usize>,
) -> String {
    let mut reply = format!("HTTP/1.1 {status_code} {reason}\r\n");
    for (k, v) in strip_hop_headers(headers, false) {
        if !k.eq_ignore_ascii_case("content-length") {
            reply.push_str(&format!("{k}: {v}\r\n"));
        }
    }
    match content_length {
        Some(len) => reply.push_str(&format!("Content-Length: {len}\r\n\r\n")),
        None => reply.push_str("Connection: close\r\n\r\n"),
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, routing::get};

    #[test]
    fn auth_and_hop_header_helpers() {
        let secret = "s".repeat(32);
        let token = base64::engine::general_purpose::STANDARD.encode(format!("alice:{secret}"));
        let auth = format!("Basic {token}");
        assert_eq!(
            verify_proxy_basic_auth(Some(&auth), &secret).as_deref(),
            Some("alice")
        );
        assert!(verify_proxy_basic_auth(Some("Basic bad"), &secret).is_none());

        let stripped = strip_hop_headers(
            &[
                ("Connection".to_owned(), "keep-alive, X-Custom".to_owned()),
                ("X-Custom".to_owned(), "1".to_owned()),
                ("Proxy-Authorization".to_owned(), auth),
                ("Accept".to_owned(), "*/*".to_owned()),
            ],
            false,
        );
        assert_eq!(stripped, vec![("Accept".to_owned(), "*/*".to_owned())]);
    }

    #[test]
    fn recorder_computes_sha256_and_completion() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-traffic-rec");
        let _ = std::fs::remove_dir_all(&dir);
        let mut rec = BodyRecorder::create(&dir, "req.bin");
        rec.write_chunk(b"hello ");
        rec.write_chunk(b"world");
        let info = rec.finish(true);
        assert!(info.complete);
        assert!(!info.truncated);
        assert_eq!(info.bytes, 11);
        assert_eq!(info.total, 11);
        assert_eq!(info.sha256.len(), 64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn forwards_and_records_http_exchange() {
        let upstream = Router::new().route("/ping", get(|| async { "pong" }));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, upstream).await;
        });

        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-traffic-proxy");
        let _ = std::fs::remove_dir_all(&dir);
        let secret = "k".repeat(32);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let proxy = start_recording_proxy(
            ProxyConfig {
                root: dir.clone(),
                secret: secret.clone(),
            },
            tx,
        )
        .await
        .unwrap();

        let mut stream = TcpStream::connect(proxy.addr).await.unwrap();
        let token = base64::engine::general_purpose::STANDARD.encode(format!("agent:{secret}"));
        let req = format!(
            "GET http://{up_addr}/ping HTTP/1.1\r\nHost: {up_addr}\r\nProxy-Authorization: Basic {token}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 200"));
        assert!(resp.ends_with("pong"));

        let record = rx.recv().await.unwrap();
        assert_eq!(record.context, "agent");
        assert_eq!(record.status, Some(200));
        assert!(record.response.complete);
        assert_eq!(record.response.bytes, 4);

        let ca_pem = std::fs::read_to_string(&proxy.ca_file).unwrap();
        assert!(ca_pem.contains("BEGIN CERTIFICATE"));

        let db_path = dir.join("traffic.db");
        record_exchange_to_sqlite(&db_path, &record).unwrap();
        let conn = Connection::open(&db_path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM requests", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        proxy.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn rejects_oversized_and_invalid_content_length() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-traffic-proxy-limit");
        let _ = std::fs::remove_dir_all(&dir);
        let secret = "k".repeat(32);
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let proxy = start_recording_proxy(
            ProxyConfig {
                root: dir.clone(),
                secret: secret.clone(),
            },
            tx,
        )
        .await
        .unwrap();
        let token = base64::engine::general_purpose::STANDARD.encode(format!("agent:{secret}"));

        // 超过 32 MiB 的 Content-Length 应直接返回 413 而不分配请求体内存。
        let mut stream = TcpStream::connect(proxy.addr).await.unwrap();
        let req = format!(
            "POST http://127.0.0.1:9/upload HTTP/1.1\r\nHost: 127.0.0.1:9\r\nProxy-Authorization: Basic {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            BODY_LIMIT + 1
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 413"), "unexpected resp: {resp}");

        // 非法的 Content-Length 应返回 400。
        let mut stream = TcpStream::connect(proxy.addr).await.unwrap();
        let req = format!(
            "POST http://127.0.0.1:9/upload HTTP/1.1\r\nHost: 127.0.0.1:9\r\nProxy-Authorization: Basic {token}\r\nContent-Length: abc\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 400"), "unexpected resp: {resp}");

        proxy.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
