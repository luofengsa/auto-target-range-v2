// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 2 模型网关骨架：OpenAI-compatible 对话探测、连通性测试（`POST /api/models/test`）。

use std::time::{Duration, Instant};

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
    let base = payload.base_url.trim().trim_end_matches('/');
    if base.is_empty() || payload.model.trim().is_empty() {
        return ModelTestResult {
            ok: false,
            latency_ms: 0,
            reply: None,
            error: Some("请提供 base_url 与 model".to_owned()),
        };
    }
    let url = format!("{base}/chat/completions");
    let client = match Client::builder().timeout(Duration::from_secs(20)).build() {
        Ok(c) => c,
        Err(err) => {
            return ModelTestResult {
                ok: false,
                latency_ms: 0,
                reply: None,
                error: Some(err.to_string()),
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
            let text = resp.text().await.unwrap_or_default();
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
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() || model.trim().is_empty() {
        return Err("请提供 base_url 与 model".to_owned());
    }
    let url = format!("{base}/chat/completions");
    let client = Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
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
        .header("content-type", "application/json")
        .body(body.to_string());
    if !api_key.trim().is_empty() {
        req = req.header("authorization", format!("Bearer {}", api_key.trim()));
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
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
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() || model.trim().is_empty() {
        return Err("请提供 base_url 与 model".to_owned());
    }
    let url = format!("{base}/messages");
    let client = Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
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
        .header("content-type", "application/json")
        .header("x-api-key", api_key.trim())
        .header("anthropic-version", "2023-06-01")
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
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
}
