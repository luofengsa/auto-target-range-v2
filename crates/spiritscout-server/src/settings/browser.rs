// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 浏览器账号管理、Chromium 发现、CDP 标签页抓取与进程回收。

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    extract::{Path as AxumPath, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::Value;

use crate::AppState;

use super::{ResourceChange, SettingsError, error_response, project_item};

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
pub(super) fn browser_profile_dir_name(key: &str) -> String {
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
            let tabs = if let Some(port) = data
                .get("cdp_port")
                .and_then(Value::as_u64)
                .and_then(|p| u16::try_from(p).ok())
                .filter(|&p| p > 0)
            {
                fetch_cdp_tabs(port)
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
