// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 进程内传输实现：通过 `axum::Router::oneshot` 直接在内存中分发请求与 SSE 流，
//! 彻底消除本机 `127.0.0.1:0` TCP 回环、端口占用与本地防火墙弹窗，同时 100% 复用现有路由与鉴权。

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, header};
use futures_util::StreamExt;
use serde_json::Value;
use spiritscout_api::{
    ApiError, ApiResult, ApiTransport, Client, RawResponse, SseEvent, SseParser,
};
use tower::ServiceExt;

use crate::{AppState, ServerConfig, build_router_with_state};

/// 单次内存响应体上限（64 MiB，覆盖导出 CSV/Zip 场景）。
const MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;

/// 进程内 `ApiTransport`：复用同一个 2 线程 Tokio 运行时与 Axum `Router`。
pub struct InProcessTransport {
    router: Router,
    state: Option<AppState>,
    rt: Arc<tokio::runtime::Runtime>,
    /// 简易 Cookie 缓存（仅保存 `name=value` 对），与远程 `ureq` 的 CookieJar 行为对齐。
    cookie: Mutex<Option<String>>,
}

impl InProcessTransport {
    pub fn new(router: Router, rt: Arc<tokio::runtime::Runtime>) -> Self {
        Self {
            router,
            state: None,
            rt,
            cookie: Mutex::new(None),
        }
    }

    /// 携带共享 `AppState` 构造进程内传输层，启用高频只读接口直调快路径。
    pub fn with_state(router: Router, state: AppState, rt: Arc<tokio::runtime::Runtime>) -> Self {
        Self {
            router,
            state: Some(state),
            rt,
            cookie: Mutex::new(None),
        }
    }

    /// 仅在未启用认证或已持有有效会话 Cookie 时允许走直调快路径；
    /// 其他情况一律回退到 `router.oneshot(req)` 走完整的 Fail-Closed 鉴权。
    fn is_fast_path_authorized(&self, state: &AppState) -> bool {
        let Some(auth) = &state.auth else {
            return true;
        };
        match auth.has_admins() {
            Ok(false) => true,
            _ => {
                let Some(cookie) = self
                    .cookie
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                else {
                    return false;
                };
                let token = cookie.strip_prefix("ss_session=").unwrap_or("");
                auth.verify_session(token).is_some()
            }
        }
    }

    /// 高频只读接口跳过 Axum 路由匹配、中间件与 Tokio `block_on`，直接在内存中生成 JSON 字节。
    fn try_fast_path(&self, method: &str, path: &str) -> Option<RawResponse> {
        if method != "GET" {
            return None;
        }
        let path_only = path.split('?').next().unwrap_or(path);
        if path_only == "/api/health" {
            let body = serde_json::to_vec(&serde_json::json!({
                "status": "ok",
                "version": crate::VERSION,
            }))
            .ok()?;
            return Some(RawResponse { status: 200, body });
        }
        let state = self.state.as_ref()?;
        if !self.is_fast_path_authorized(state) {
            return None;
        }
        match path_only {
            "/api/system/resources" => {
                let snapshot = state.resources.snapshot();
                let body = serde_json::to_vec(&snapshot).ok()?;
                Some(RawResponse { status: 200, body })
            }
            "/api/sessions" => {
                let workspace = state.workspace.as_ref()?;
                let sessions = workspace.list_sessions();
                let body = serde_json::to_vec(&serde_json::json!({ "sessions": sessions })).ok()?;
                Some(RawResponse { status: 200, body })
            }
            _ => None,
        }
    }

    fn build_request(
        &self,
        method: &str,
        path: &str,
        json_body: Option<&Value>,
        accept: &str,
    ) -> ApiResult<Request<Body>> {
        let method = Method::from_bytes(method.as_bytes())
            .map_err(|e| ApiError::Transport(format!("非法 HTTP 方法 {method}：{e}")))?;
        let uri = if path.starts_with('/') {
            path.to_owned()
        } else {
            format!("/{path}")
        };
        let mut builder = Request::builder()
            .method(method)
            .uri(&uri)
            .header(header::HOST, "127.0.0.1")
            .header(header::ACCEPT, accept);
        if let Some(cookie) = self
            .cookie
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            builder = builder.header(header::COOKIE, cookie);
        }
        let body = if let Some(val) = json_body {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            let bytes = serde_json::to_vec(val).map_err(|e| ApiError::Decode(e.to_string()))?;
            Body::from(bytes)
        } else {
            Body::empty()
        };
        builder
            .body(body)
            .map_err(|e| ApiError::Transport(format!("构造进程内请求失败：{e}")))
    }

    fn store_set_cookie(&self, headers: &axum::http::HeaderMap) {
        if let Some(raw) = headers
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            && let Some(pair) = raw.split(';').next().map(str::trim)
            && !pair.is_empty()
        {
            *self.cookie.lock().unwrap_or_else(|e| e.into_inner()) = Some(pair.to_owned());
        }
    }
}

impl ApiTransport for InProcessTransport {
    fn base_url(&self) -> &str {
        "in-process://spiritscout"
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        json_body: Option<&Value>,
        accept: &str,
    ) -> ApiResult<RawResponse> {
        if let Some(fast) = self.try_fast_path(method, path) {
            return Ok(fast);
        }
        let req = self.build_request(method, path, json_body, accept)?;
        let router = self.router.clone();
        let (status, headers, bytes) = self.rt.block_on(async move {
            let Ok(response) = router.oneshot(req).await;
            let status = response.status().as_u16();
            let headers = response.headers().clone();
            let body = to_bytes(response.into_body(), MAX_RESPONSE_BYTES)
                .await
                .map_err(|e| ApiError::Transport(e.to_string()))?;
            Ok::<_, ApiError>((status, headers, body.to_vec()))
        })?;
        self.store_set_cookie(&headers);
        Ok(RawResponse {
            status,
            body: bytes,
        })
    }

    fn stream_sse(
        &self,
        path: &str,
        initial_offset: u64,
        on_event: &mut dyn FnMut(&SseEvent) -> bool,
    ) -> ApiResult<u64> {
        let req = self.build_request("GET", path, None, "text/event-stream")?;
        let router = self.router.clone();
        self.rt.block_on(async move {
            let Ok(response) = router.oneshot(req).await;
            let status = response.status().as_u16();
            if status != 200 {
                let bytes = to_bytes(response.into_body(), 1024 * 1024)
                    .await
                    .unwrap_or_default();
                let detail = String::from_utf8_lossy(&bytes).into_owned();
                return Err(if status == 401 {
                    ApiError::Unauthorized
                } else {
                    ApiError::Status { status, detail }
                });
            }

            let mut stream = response.into_body().into_data_stream();
            let mut parser = SseParser::new();
            let mut last_offset = initial_offset;
            let mut line_buf = String::new();

            while let Some(chunk) = stream.next().await {
                let bytes = chunk.map_err(|e| ApiError::Transport(e.to_string()))?;
                let text = String::from_utf8_lossy(&bytes);
                line_buf.push_str(&text);
                while let Some(pos) = line_buf.find('\n') {
                    let line: String = line_buf.drain(..=pos).collect();
                    let line = line.trim_end_matches(['\r', '\n']);
                    if let Some(event) = parser.feed_line(line) {
                        if let Some(next) = event.offset() {
                            last_offset = next;
                        }
                        let done = event.event == "done";
                        if !on_event(&event) || done {
                            return Ok(last_offset);
                        }
                    }
                }
            }
            if !line_buf.is_empty()
                && let Some(event) = parser.feed_line(line_buf.trim_end_matches(['\r', '\n']))
            {
                if let Some(next) = event.offset() {
                    last_offset = next;
                }
                let _ = on_event(&event);
            }
            Ok(last_offset)
        })
    }
}

/// 在当前进程内创建 2 线程 Tokio 运行时与 Axum `Router`，返回零回环 `Client`。
pub fn spawn_in_process(cfg: ServerConfig) -> Result<Client, String> {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| format!("创建 tokio 运行时失败：{e}"))?,
    );
    let (router, state) = rt.block_on(async move { build_router_with_state(&cfg) })?;
    let transport = Arc::new(InProcessTransport::with_state(router, state, rt));
    Ok(Client::from_transport(transport))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_process_health_and_not_found_without_tcp() {
        let cfg = ServerConfig {
            host: "127.0.0.1".to_owned(),
            port: 0,
            resources_db: None,
            catalog_key: None,
            admin_db: None,
            auth_key: None,
            workspace_root: None,
            enforce_loopback_host: true,
        };
        let client = spawn_in_process(cfg).unwrap();
        assert_eq!(client.base_url(), "in-process://spiritscout");
        let health = client.health().unwrap();
        assert_eq!(health.status, "ok");
        let resources = client.get_value("/api/system/resources").unwrap();
        assert!(resources["system"].get("cpu_percent").is_some());
        assert!(matches!(
            client.get_value("/api/definitely-missing"),
            Err(ApiError::Status { status: 404, .. })
        ));
    }
}
