// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 2 模型网关骨架：OpenAI-compatible 对话探测、连通性测试（`POST /api/models/test`）。

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AppState;

const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const PROBE_TIMEOUT: Duration = Duration::from_secs(20);
const CHAT_TIMEOUT: Duration = Duration::from_secs(120);

/// 进程级共享 HTTP 客户端，复用连接池与 TLS 会话并统一禁用自动重定向。
pub(crate) fn shared_client() -> Result<&'static Client, String> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .connect_timeout(CONNECT_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// 校验出站 HTTP(S) 基础地址，仅允许 `http://` 与 `https://` 且拒绝空白与控制字符。
pub(crate) fn validate_http_url(raw: &str) -> Result<String, String> {
    if raw.chars().any(char::is_control) {
        return Err("base_url 包含非法控制字符".to_owned());
    }
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("base_url 不能为空".to_owned());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("base_url 包含非法空白字符".to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if let Some(r) = lower.strip_prefix("https://") {
        r
    } else {
        return Err("base_url 仅支持 http:// 或 https:// 协议".to_owned());
    };
    if rest.is_empty() {
        return Err("base_url 缺少主机名".to_owned());
    }
    Ok(trimmed.to_owned())
}

async fn read_response_text_bounded(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<String, String> {
    if let Some(len) = resp.content_length()
        && len > max_bytes as u64
    {
        return Err(format!("响应体过大（超过 {max_bytes} 字节上限）"));
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("响应体过大（超过 {max_bytes} 字节上限）"));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

#[derive(Debug, Deserialize)]
pub struct ModelTestPayload {
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
}

#[derive(Debug, Serialize)]
pub struct ModelTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 发送一次最小 OpenAI-compatible `/chat/completions` 请求验证连通性。
pub async fn probe_openai_compatible(payload: &ModelTestPayload) -> ModelTestResult {
    if payload.base_url.trim().is_empty() || payload.model.trim().is_empty() {
        return ModelTestResult {
            ok: false,
            latency_ms: 0,
            reply: None,
            error: Some("请提供 base_url 与 model".to_owned()),
        };
    }
    let base = match validate_http_url(&payload.base_url) {
        Ok(b) => b,
        Err(err) => {
            return ModelTestResult {
                ok: false,
                latency_ms: 0,
                reply: None,
                error: Some(err),
            };
        }
    };
    let url = format!("{base}/chat/completions");
    let client = match shared_client() {
        Ok(c) => c,
        Err(err) => {
            return ModelTestResult {
                ok: false,
                latency_ms: 0,
                reply: None,
                error: Some(err),
            };
        }
    };
    let body = serde_json::json!({
        "model": payload.model.trim(),
        "messages": [{ "role": "user", "content": "ping" }],
        "max_tokens": 8,
        "stream": false,
    });
    let start = Instant::now();
    let mut req = client
        .post(&url)
        .timeout(PROBE_TIMEOUT)
        .header("content-type", "application/json")
        .body(body.to_string());
    if !payload.api_key.trim().is_empty() {
        req = req.header(
            "authorization",
            format!("Bearer {}", payload.api_key.trim()),
        );
    }
    match req.send().await {
        Ok(resp) => {
            let latency_ms = start.elapsed().as_millis() as u64;
            let status = resp.status();
            let text = match read_response_text_bounded(resp, MAX_RESPONSE_BYTES).await {
                Ok(t) => t,
                Err(err) => {
                    return ModelTestResult {
                        ok: false,
                        latency_ms,
                        reply: None,
                        error: Some(err),
                    };
                }
            };
            if !status.is_success() {
                return ModelTestResult {
                    ok: false,
                    latency_ms,
                    reply: None,
                    error: Some(format!(
                        "HTTP {}: {}",
                        status.as_u16(),
                        text.chars().take(200).collect::<String>()
                    )),
                };
            }
            let reply = serde_json::from_str::<Value>(&text).ok().and_then(|v| {
                v.get("choices")?
                    .get(0)?
                    .get("message")?
                    .get("content")?
                    .as_str()
                    .map(str::to_owned)
            });
            ModelTestResult {
                ok: true,
                latency_ms,
                reply,
                error: None,
            }
        }
        Err(err) => ModelTestResult {
            ok: false,
            latency_ms: start.elapsed().as_millis() as u64,
            reply: None,
            error: Some(err.to_string()),
        },
    }
}

pub async fn test_model(
    State(state): State<AppState>,
    Json(mut payload): Json<ModelTestPayload>,
) -> Response {
    if (payload.base_url.trim().is_empty() || payload.api_key.trim().is_empty())
        && let Some(store) = &state.settings
    {
        let mut provider_name = String::new();
        if let Some((p, m)) = payload.model.trim().split_once(':') {
            provider_name = p.to_owned();
            payload.model = m.to_owned();
        } else if let Ok(models) = store.list("model_entry")
            && let Some(found) = models.iter().find(|r| {
                r.data.get("model").and_then(Value::as_str) == Some(payload.model.trim())
                    || r.id == payload.model.trim()
            })
        {
            if let Some(m) = found.data.get("model").and_then(Value::as_str) {
                payload.model = m.to_owned();
            }
            provider_name = found
                .data
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
        }
        if let Ok(providers) = store.list("model_provider") {
            let chosen = if !provider_name.is_empty() {
                providers.iter().find(|r| r.id == provider_name)
            } else {
                providers.first()
            };
            if let Some(p) = chosen {
                let provider_base_url = p
                    .data
                    .get("base_url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let caller_base_url = payload.base_url.trim();
                let same_target = caller_base_url.is_empty()
                    || caller_base_url.trim_end_matches('/')
                        == provider_base_url.trim_end_matches('/');
                if caller_base_url.is_empty() {
                    payload.base_url = provider_base_url.to_owned();
                }
                // 仅在未自定义 base_url 或与该供应商一致时回填密钥，防止将已保存 API Key 泄漏给任意第三方 URL。
                if payload.api_key.trim().is_empty() && same_target {
                    payload.api_key = p
                        .data
                        .get("api_key")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                }
            }
        }
    }
    let result = probe_openai_compatible(&payload).await;
    let status = if result.ok {
        StatusCode::OK
    } else {
        StatusCode::BAD_GATEWAY
    };
    (status, Json(result)).into_response()
}

/// OpenAI-compatible 多轮对话请求（支持 `tools` 函数调用）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatCompletionResponse {
    pub content: Option<String>,
    pub tool_calls: Vec<Value>,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

pub async fn chat_with_tools(
    base_url: &str,
    api_key: &str,
    model: &str,
    messages: &[ChatMessage],
    tools: Option<&Value>,
) -> Result<ChatCompletionResponse, String> {
    if base_url.trim().is_empty() || model.trim().is_empty() {
        return Err("请提供 base_url 与 model".to_owned());
    }
    let base = validate_http_url(base_url)?;
    let url = format!("{base}/chat/completions");
    let client = shared_client()?;
    let mut body = serde_json::json!({
        "model": model.trim(),
        "messages": messages,
        "stream": false,
    });
    if let Some(t) = tools {
        body["tools"] = t.clone();
    }
    let mut req = client
        .post(&url)
        .timeout(CHAT_TIMEOUT)
        .header("content-type", "application/json")
        .body(body.to_string());
    if !api_key.trim().is_empty() {
        req = req.header("authorization", format!("Bearer {}", api_key.trim()));
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = read_response_text_bounded(resp, MAX_RESPONSE_BYTES).await?;
    if !status.is_success() {
        return Err(format!(
            "HTTP {}: {}",
            status.as_u16(),
            text.chars().take(300).collect::<String>()
        ));
    }
    let parsed: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let message = parsed
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .cloned()
        .unwrap_or(Value::Null);
    let content = message
        .get("content")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let tool_calls = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let prompt_tokens = parsed
        .get("usage")
        .and_then(|u| u.get("prompt_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let completion_tokens = parsed
        .get("usage")
        .and_then(|u| u.get("completion_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Ok(ChatCompletionResponse {
        content,
        tool_calls,
        prompt_tokens,
        completion_tokens,
    })
}

/// Anthropic Messages API 原生对话请求（`POST {base_url}/messages`）。
pub async fn chat_anthropic(
    base_url: &str,
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    max_tokens: u32,
) -> Result<ChatCompletionResponse, String> {
    if base_url.trim().is_empty() || model.trim().is_empty() {
        return Err("请提供 base_url 与 model".to_owned());
    }
    let base = validate_http_url(base_url)?;
    let url = format!("{base}/messages");
    let client = shared_client()?;
    let mut body = serde_json::json!({
        "model": model.trim(),
        "max_tokens": if max_tokens == 0 { 1024 } else { max_tokens },
        "messages": [{ "role": "user", "content": user_prompt }],
    });
    if !system_prompt.trim().is_empty() {
        body["system"] = Value::String(system_prompt.to_owned());
    }
    let resp = client
        .post(&url)
        .timeout(CHAT_TIMEOUT)
        .header("content-type", "application/json")
        .header("x-api-key", api_key.trim())
        .header("anthropic-version", "2023-06-01")
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = read_response_text_bounded(resp, MAX_RESPONSE_BYTES).await?;
    if !status.is_success() {
        return Err(format!(
            "HTTP {}: {}",
            status.as_u16(),
            text.chars().take(300).collect::<String>()
        ));
    }
    let parsed: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let content = parsed
        .get("content")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find_map(|b| b.get("text").and_then(Value::as_str))
        })
        .map(str::to_owned);
    let prompt_tokens = parsed
        .get("usage")
        .and_then(|u| u.get("input_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let completion_tokens = parsed
        .get("usage")
        .and_then(|u| u.get("output_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Ok(ChatCompletionResponse {
        content,
        tool_calls: Vec::new(),
        prompt_tokens,
        completion_tokens,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, routing::post};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn probes_mock_openai_endpoint() {
        let mock = Router::new().route(
            "/v1/chat/completions",
            post(|| async {
                Json(serde_json::json!({
                    "choices": [{ "message": { "content": "pong" } }]
                }))
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock).await;
        });

        let result = probe_openai_compatible(&ModelTestPayload {
            base_url: format!("http://{addr}/v1"),
            api_key: "sk-test".to_owned(),
            model: "demo-model".to_owned(),
        })
        .await;
        assert!(result.ok);
        assert_eq!(result.reply.as_deref(), Some("pong"));
    }

    #[tokio::test]
    async fn does_not_follow_redirects_for_probe_or_anthropic() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let leaked = Arc::new(AtomicBool::new(false));
        let leaked_flag = leaked.clone();
        let target_app = Router::new().route(
            "/leak",
            post(move || {
                leaked_flag.store(true, Ordering::SeqCst);
                async { Json(serde_json::json!({ "ok": true })) }
            }),
        );
        let target_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_addr = target_listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(target_listener, target_app).await;
        });

        let redirect_url = format!("http://{target_addr}/leak");
        let redirect_url_a = redirect_url.clone();
        let redirect_app = Router::new()
            .route(
                "/v1/chat/completions",
                post(move || {
                    let loc = redirect_url.clone();
                    async move {
                        (
                            StatusCode::FOUND,
                            [(axum::http::header::LOCATION, loc)],
                            "redirect",
                        )
                    }
                }),
            )
            .route(
                "/messages",
                post(move || {
                    let loc = redirect_url_a.clone();
                    async move {
                        (
                            StatusCode::FOUND,
                            [(axum::http::header::LOCATION, loc)],
                            "redirect",
                        )
                    }
                }),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, redirect_app).await;
        });

        let res = probe_openai_compatible(&ModelTestPayload {
            base_url: format!("http://{addr}/v1"),
            api_key: "sk-secret".to_owned(),
            model: "demo".to_owned(),
        })
        .await;
        assert!(!res.ok);
        assert!(res.error.as_deref().unwrap_or("").contains("HTTP 302"));
        assert!(!leaked.load(Ordering::SeqCst));

        let err = chat_anthropic(
            &format!("http://{addr}"),
            "sk-ant-secret",
            "claude",
            "",
            "hi",
            16,
        )
        .await
        .unwrap_err();
        assert!(err.contains("HTTP 302"), "{err}");
        assert!(!leaked.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn rejects_oversized_response_body() {
        let big = "a".repeat(256);
        let app = Router::new().route("/big", axum::routing::get(move || async move { big }));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let resp = Client::new()
            .get(format!("http://{addr}/big"))
            .send()
            .await
            .unwrap();
        let err = read_response_text_bounded(resp, 64).await.unwrap_err();
        assert!(err.contains("响应体过大"), "{err}");
    }

    #[test]
    fn shared_client_reuses_same_instance() {
        let a = shared_client().unwrap() as *const Client;
        let b = shared_client().unwrap() as *const Client;
        assert_eq!(a, b);
    }

    #[test]
    fn validate_http_url_accepts_http_and_https_and_rejects_invalid() {
        assert_eq!(
            validate_http_url("http://127.0.0.1:8080/v1/").unwrap(),
            "http://127.0.0.1:8080/v1"
        );
        assert_eq!(
            validate_http_url("  https://api.example.com/v1  ").unwrap(),
            "https://api.example.com/v1"
        );
        assert_eq!(
            validate_http_url("HTTPS://API.EXAMPLE.COM/v1/").unwrap(),
            "HTTPS://API.EXAMPLE.COM/v1"
        );

        for bad in [
            "",
            "   ",
            "ftp://example.com/v1",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "example.com/v1",
            "http://",
            "https://   ",
            "http://example.com/v1\nX-Injected: 1",
            "http://example.com/v1\r\n",
            "http://exa mple.com/v1",
            "http://example.com/v1\0",
        ] {
            assert!(
                validate_http_url(bad).is_err(),
                "expected invalid url to fail: {bad:?}"
            );
        }
    }

    #[tokio::test]
    async fn outbound_functions_reject_non_http_scheme() {
        let res = probe_openai_compatible(&ModelTestPayload {
            base_url: "file:///etc/passwd".to_owned(),
            api_key: String::new(),
            model: "demo".to_owned(),
        })
        .await;
        assert!(!res.ok);
        assert!(res.error.as_deref().unwrap_or("").contains("http://"));

        let err = chat_with_tools("ftp://example.com", "", "demo", &[], None)
            .await
            .unwrap_err();
        assert!(err.contains("http://"), "{err}");

        let err = chat_anthropic("gopher://example.com", "", "claude", "", "hi", 16)
            .await
            .unwrap_err();
        assert!(err.contains("http://"), "{err}");
    }
}
