// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! HTTP / SSE 透明反向代理：将未迁移路由流式转发至上游 Python 后端。

use axum::{
    Json,
    body::Body,
    extract::{Request, State},
    http::{HeaderMap, HeaderName, StatusCode},
    response::{IntoResponse, Response},
};
use futures_util::TryStreamExt;
use reqwest::Client;
use thiserror::Error;

use crate::AppState;

/// 代理体大小上限（防止异常大请求耗尽内存；附件上传可按需放宽）。
const MAX_REQUEST_BODY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum ProxyError {
    #[error("无效的上游地址：{0}")]
    InvalidUpstream(String),
    #[error("创建 HTTP 代理客户端失败：{0}")]
    ClientInit(String),
}

#[derive(Debug, Clone)]
pub struct ProxyState {
    upstream: String,
    client: Client,
}

impl ProxyState {
    pub fn new(upstream_url: &str) -> Result<Self, ProxyError> {
        let normalized = upstream_url.trim().trim_end_matches('/').to_owned();
        if !normalized.starts_with("http://") && !normalized.starts_with("https://") {
            return Err(ProxyError::InvalidUpstream(normalized));
        }
        let client = Client::builder()
            .no_proxy()
            .connect_timeout(std::time::Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| ProxyError::ClientInit(err.to_string()))?;
        Ok(Self {
            upstream: normalized,
            client,
        })
    }

    pub fn target_url(&self, path_and_query: &str) -> String {
        if path_and_query.starts_with('/') {
            format!("{}{path_and_query}", self.upstream)
        } else {
            format!("{}/{path_and_query}", self.upstream)
        }
    }
}

pub async fn forward_handler(State(state): State<AppState>, request: Request) -> Response {
    let Some(proxy) = state.proxy else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": "接口尚未迁移且未配置上游 Python 后端" })),
        )
            .into_response();
    };

    let method = request.method().clone();
    let path_and_query = request
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let url = proxy.target_url(path_and_query);
    let mut req_headers = filter_hop_by_hop(request.headers(), true);
    // 重新构造缓冲请求体时移除旧的 content-length，由 reqwest 按实际字节数重算。
    req_headers.remove(reqwest::header::CONTENT_LENGTH);

    let body_bytes = match axum::body::to_bytes(request.into_body(), MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(err) => {
            return (
                body_read_error_status(&err),
                Json(serde_json::json!({ "detail": format!("读取请求体失败：{err}") })),
            )
                .into_response();
        }
    };

    let mut builder = proxy.client.request(method, &url).headers(req_headers);
    if !body_bytes.is_empty() {
        builder = builder.body(body_bytes);
    }

    let upstream_resp = match builder.send().await {
        Ok(resp) => resp,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "detail": format!("上游后端不可达：{err}") })),
            )
                .into_response();
        }
    };

    let status = upstream_resp.status();
    let resp_headers = filter_hop_by_hop(upstream_resp.headers(), false);
    let stream = upstream_resp.bytes_stream().map_err(std::io::Error::other);
    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() = status;
    *response.headers_mut() = resp_headers;
    response
}

/// 区分请求体长度超限（413）与其他读取错误（400）。
fn body_read_error_status(err: &axum::Error) -> StatusCode {
    if is_length_limit_error(err) {
        StatusCode::PAYLOAD_TOO_LARGE
    } else {
        StatusCode::BAD_REQUEST
    }
}

/// 沿着错误链判断 `axum::body::to_bytes` 返回的错误是否为长度超限。
fn is_length_limit_error(err: &axum::Error) -> bool {
    let mut source: Option<&(dyn std::error::Error + 'static)> = Some(err);
    while let Some(cur) = source {
        if cur.to_string().contains("length limit exceeded") {
            return true;
        }
        source = cur.source();
    }
    false
}

/// 过滤 hop-by-hop 头及 `Connection` 头中列出的自定义逐跳头（RFC 9110 §7.6.1）。
fn filter_hop_by_hop(source: &HeaderMap, drop_host: bool) -> HeaderMap {
    let mut connection_tokens = std::collections::HashSet::new();
    for value in source.get_all(axum::http::header::CONNECTION) {
        if let Ok(text) = value.to_str() {
            for token in text.split(',') {
                let normalized = token.trim().to_ascii_lowercase();
                if !normalized.is_empty() {
                    connection_tokens.insert(normalized);
                }
            }
        }
    }
    let mut out = HeaderMap::new();
    for (name, value) in source {
        if is_hop_by_hop(name)
            || connection_tokens.contains(name.as_str())
            || (drop_host && name == axum::http::header::HOST)
        {
            continue;
        }
        out.append(name.clone(), value.clone());
    }
    out
}

fn is_hop_by_hop(name: &HeaderName) -> bool {
    matches!(
        name.as_str(),
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailers"
            | "transfer-encoding"
            | "upgrade"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_upstream_scheme() {
        assert!(ProxyState::new("ftp://127.0.0.1:8010").is_err());
        let ok = ProxyState::new("http://127.0.0.1:8010/").unwrap();
        assert_eq!(
            ok.target_url("/api/sessions?limit=10"),
            "http://127.0.0.1:8010/api/sessions?limit=10"
        );
    }

    #[test]
    fn filters_connection_listed_hop_by_hop_headers() {
        let mut headers = HeaderMap::new();
        headers.insert("connection", "keep-alive, X-Custom-Hop".parse().unwrap());
        headers.append("connection", "X-Another".parse().unwrap());
        headers.insert("x-custom-hop", "secret".parse().unwrap());
        headers.insert("x-another", "value".parse().unwrap());
        headers.insert("x-forwarded-for", "127.0.0.1".parse().unwrap());
        headers.insert("host", "example.com".parse().unwrap());

        let filtered = filter_hop_by_hop(&headers, true);
        assert!(filtered.get("connection").is_none());
        assert!(filtered.get("x-custom-hop").is_none());
        assert!(filtered.get("x-another").is_none());
        assert!(filtered.get("host").is_none());
        assert_eq!(
            filtered
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok()),
            Some("127.0.0.1")
        );
    }

    #[tokio::test]
    async fn distinguishes_body_length_limit_from_other_errors() {
        let oversized = Body::from(vec![0u8; 16]);
        let limit_err = axum::body::to_bytes(oversized, 8).await.unwrap_err();
        assert_eq!(
            body_read_error_status(&limit_err),
            StatusCode::PAYLOAD_TOO_LARGE
        );

        let failing_stream = futures_util::stream::once(async {
            Err::<axum::body::Bytes, _>(std::io::Error::other("boom"))
        });
        let broken = Body::from_stream(failing_stream);
        let io_err = axum::body::to_bytes(broken, 64).await.unwrap_err();
        assert_eq!(body_read_error_status(&io_err), StatusCode::BAD_REQUEST);
    }
}
