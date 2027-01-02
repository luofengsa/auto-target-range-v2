// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 统一传输层抽象：远程模式走 `ureq` HTTP，本机内嵌模式可直接注入内存服务实现。

#[cfg(feature = "http")]
use std::io::{BufRead, BufReader};
#[cfg(feature = "http")]
use std::time::Duration;

use serde_json::Value;

use crate::ApiResult;
use crate::sse::SseEvent;
#[cfg(feature = "http")]
use crate::sse::SseParser;
#[cfg(feature = "http")]
use crate::{ApiError, status_error};

/// 原始传输响应（状态码 + 字节体）。
#[derive(Debug, Clone)]
pub struct RawResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

/// 后端请求传输抽象。
///
/// 实现方需线程安全（`Send + Sync + 'static`），供 `Client` 通过 `Arc<dyn ApiTransport>` 零成本克隆共享。
pub trait ApiTransport: Send + Sync + 'static {
    /// 返回用于展示/日志的后端地址标识（如 `http://127.0.0.1:8010` 或 `in-process`）。
    fn base_url(&self) -> &str;

    /// 执行一次普通请求（JSON 或二进制响应）。
    fn request(
        &self,
        method: &str,
        path: &str,
        json_body: Option<&Value>,
        accept: &str,
    ) -> ApiResult<RawResponse>;

    /// 打开 SSE 长连接并逐事件回调；回调返回 `false` 或收到 `done` 事件时结束，返回最后确认的偏移。
    fn stream_sse(
        &self,
        path: &str,
        initial_offset: u64,
        on_event: &mut dyn FnMut(&SseEvent) -> bool,
    ) -> ApiResult<u64>;
}

/// 基于 `ureq` 的默认 HTTP/SSE 传输实现（保持与旧版完全一致的超时与 Cookie 行为）。
#[cfg(feature = "http")]
pub struct HttpTransport {
    base: String,
    agent: ureq::Agent,
}

#[cfg(feature = "http")]
impl HttpTransport {
    pub fn new(base_url: impl Into<String>) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_recv_body(Some(Duration::from_secs(60)))
            .timeout_global(Some(Duration::from_secs(60)))
            // 业务错误由上层根据状态码解析，不让 ureq 把 4xx/5xx 变成 Err。
            .http_status_as_error(false)
            .build();
        Self {
            base: base_url.into().trim_end_matches('/').to_owned(),
            agent: config.into(),
        }
    }

    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base, path.trim_start_matches('/'))
    }
}

#[cfg(feature = "http")]
fn map_ureq_err(err: ureq::Error) -> ApiError {
    ApiError::Transport(err.to_string())
}

#[cfg(feature = "http")]
impl ApiTransport for HttpTransport {
    fn base_url(&self) -> &str {
        &self.base
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        json_body: Option<&Value>,
        accept: &str,
    ) -> ApiResult<RawResponse> {
        let url = self.url(path);
        let response = match method {
            "GET" => self
                .agent
                .get(&url)
                .header("Accept", accept)
                .call()
                .map_err(map_ureq_err)?,
            "DELETE" => self
                .agent
                .delete(&url)
                .header("Accept", accept)
                .call()
                .map_err(map_ureq_err)?,
            "POST" => {
                let req = self.agent.post(&url).header("Accept", accept);
                match json_body {
                    Some(body) => req.send_json(body).map_err(map_ureq_err)?,
                    None => req.send_empty().map_err(map_ureq_err)?,
                }
            }
            "PUT" => {
                let req = self.agent.put(&url).header("Accept", accept);
                match json_body {
                    Some(body) => req.send_json(body).map_err(map_ureq_err)?,
                    None => req.send_empty().map_err(map_ureq_err)?,
                }
            }
            "PATCH" => {
                let req = self.agent.patch(&url).header("Accept", accept);
                match json_body {
                    Some(body) => req.send_json(body).map_err(map_ureq_err)?,
                    None => req.send_empty().map_err(map_ureq_err)?,
                }
            }
            other => {
                return Err(ApiError::Transport(format!("不支持的 HTTP 方法：{other}")));
            }
        };
        let status = response.status().as_u16();
        let body = response
            .into_body()
            .read_to_vec()
            .map_err(|err| ApiError::Transport(err.to_string()))?;
        Ok(RawResponse { status, body })
    }

    fn stream_sse(
        &self,
        path: &str,
        initial_offset: u64,
        on_event: &mut dyn FnMut(&SseEvent) -> bool,
    ) -> ApiResult<u64> {
        let response = self
            .agent
            .get(&self.url(path))
            .header("Accept", "text/event-stream")
            .config()
            // 事件流是长连接，读超时交给服务端心跳与上层重连。
            .timeout_global(None)
            .build()
            .call()
            .map_err(map_ureq_err)?;
        let status = response.status().as_u16();
        if status != 200 {
            let body = response.into_body().read_to_string().unwrap_or_default();
            return Err(status_error(status, body));
        }
        let reader = BufReader::new(response.into_body().into_reader());
        let mut parser = SseParser::new();
        let mut last_offset = initial_offset;
        for line in reader.lines() {
            let line = line.map_err(|err| ApiError::Transport(err.to_string()))?;
            if let Some(event) = parser.feed_line(&line) {
                if let Some(next) = event.offset() {
                    last_offset = next;
                }
                let done = event.event == "done";
                if !on_event(&event) || done {
                    break;
                }
            }
        }
        Ok(last_offset)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::{ApiError, Client};

    struct MockTransport {
        calls: Mutex<Vec<(String, String)>>,
    }

    impl ApiTransport for MockTransport {
        fn base_url(&self) -> &str {
            "in-process://mock"
        }

        fn request(
            &self,
            method: &str,
            path: &str,
            _json_body: Option<&Value>,
            _accept: &str,
        ) -> ApiResult<RawResponse> {
            self.calls
                .lock()
                .unwrap()
                .push((method.to_owned(), path.to_owned()));
            if path == "/api/secret" {
                return Ok(RawResponse {
                    status: 401,
                    body: Vec::new(),
                });
            }
            if path == "/api/health" {
                return Ok(RawResponse {
                    status: 200,
                    body: br#"{"status":"ok","version":"2.1.0"}"#.to_vec(),
                });
            }
            Ok(RawResponse {
                status: 200,
                body: br#"{"ok":true}"#.to_vec(),
            })
        }

        fn stream_sse(
            &self,
            _path: &str,
            initial_offset: u64,
            on_event: &mut dyn FnMut(&SseEvent) -> bool,
        ) -> ApiResult<u64> {
            let ev = SseEvent {
                id: Some((initial_offset + 12).to_string()),
                event: "done".to_owned(),
                data: r#"{"ok":true}"#.to_owned(),
            };
            let _ = on_event(&ev);
            Ok(initial_offset + 12)
        }
    }

    #[test]
    fn client_works_with_in_process_mock_transport() {
        let mock = Arc::new(MockTransport {
            calls: Mutex::new(Vec::new()),
        });
        let client = Client::from_transport(mock.clone());
        assert_eq!(client.base_url(), "in-process://mock");
        assert_eq!(client.health().unwrap().status, "ok");
        assert!(matches!(
            client.get_value("/api/secret"),
            Err(ApiError::Unauthorized)
        ));
        let mut seen = Vec::new();
        let next = client
            .stream_session_events("s1", 10, |ev| {
                seen.push(ev.event.clone());
                true
            })
            .unwrap();
        assert_eq!(next, 22);
        assert_eq!(seen, vec!["done"]);
        assert_eq!(
            *mock.calls.lock().unwrap(),
            vec![
                ("GET".to_owned(), "/api/health".to_owned()),
                ("GET".to_owned(), "/api/secret".to_owned()),
            ]
        );
    }
}
