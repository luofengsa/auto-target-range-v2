// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 原生只读版本更新检查（不接受请求体传入任意仓库地址或执行命令）。

use std::time::Duration;

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use reqwest::Client;
use serde_json::Value;

pub const REPOSITORY: &str = "luofengsa/auto-target-range-v2";

/// 将版本字符串（如 `v2.0.1`、`2.1.0`）解析为 `(major, minor, patch)`。
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw
        .trim()
        .strip_prefix('v')
        .or_else(|| raw.trim().strip_prefix('V'))
        .unwrap_or(raw.trim());
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// 更新子系统健康检查（`GET /api/updates/health`）。
pub async fn health() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "ok",
        "version": crate::VERSION,
        "repository": REPOSITORY,
    }))
}

/// 向固定仓库 GitHub Releases API 查询最新版本（`POST /api/updates/check`）。
pub async fn check() -> Response {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    let client = match Client::builder().timeout(Duration::from_secs(12)).build() {
        Ok(c) => c,
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "ok": false,
                    "current_version": crate::VERSION,
                    "update_available": false,
                    "detail": err.to_string(),
                })),
            )
                .into_response();
        }
    };
    match client
        .get(&url)
        .header("user-agent", format!("SpiritScout/{}", crate::VERSION))
        .header("accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let text = match resp.text().await {
                Ok(t) => t,
                Err(err) => {
                    return (
                        StatusCode::BAD_GATEWAY,
                        Json(serde_json::json!({
                            "ok": false,
                            "repository": REPOSITORY,
                            "current_version": crate::VERSION,
                            "detail": format!("读取更新响应失败：{err}"),
                        })),
                    )
                        .into_response();
                }
            };
            let parsed: Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(err) => {
                    return (
                        StatusCode::BAD_GATEWAY,
                        Json(serde_json::json!({
                            "ok": false,
                            "repository": REPOSITORY,
                            "current_version": crate::VERSION,
                            "detail": format!("解析更新响应失败：{err}"),
                        })),
                    )
                        .into_response();
                }
            };
            let latest = parsed
                .get("tag_name")
                .or_else(|| parsed.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            let html_url = parsed
                .get("html_url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let update_available = !latest.is_empty() && is_newer(crate::VERSION, &latest);
            Json(serde_json::json!({
                "ok": true,
                "repository": REPOSITORY,
                "current_version": crate::VERSION,
                "latest_version": latest,
                "update_available": update_available,
                "release_url": html_url,
            }))
            .into_response()
        }
        Ok(resp) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({
                "ok": false,
                "repository": REPOSITORY,
                "current_version": crate::VERSION,
                "update_available": false,
                "detail": format!("检查更新失败：HTTP {}", resp.status().as_u16()),
            })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({
                "ok": false,
                "repository": REPOSITORY,
                "current_version": crate::VERSION,
                "update_available": false,
                "detail": format!("无法连接更新源：{err}"),
            })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_tags() {
        assert!(is_newer("2.0.0", "v2.0.1"));
        assert!(is_newer("2.0.0", "2.1.0"));
        assert!(!is_newer("2.0.0", "v2.0.0"));
        assert!(!is_newer("2.1.0", "2.0.9"));
        assert!(!is_newer("2.0.0", "nightly"));
    }
}
