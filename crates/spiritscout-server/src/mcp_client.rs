// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 3 MCP 1.x 客户端基础：JSON-RPC 2.0 请求封装（HTTP 与 stdio 传输）。

use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

/// 单次 MCP HTTP / stdio 响应的最大允许字节数（4 MiB），防止恶意或异常响应导致 OOM。
pub const MAX_MCP_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum McpError {
    #[error("传输失败：{0}")]
    Transport(String),
    #[error("JSON 解析失败：{0}")]
    Json(#[from] serde_json::Error),
    #[error("MCP 服务端返回空响应")]
    EmptyResponse,
    #[error("MCP 响应超过最大限制（{0} 字节）")]
    ResponseTooLarge(usize),
    #[error("MCP 错误：{0}")]
    Rpc(String),
}

/// 构造标准 JSON-RPC 2.0 请求体。
pub fn jsonrpc_request(id: u64, method: &str, params: Value) -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    })
}

/// 通过 HTTP 传输调用 MCP JSON-RPC 方法。
pub async fn call_http(
    url: &str,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, McpError> {
    let url = crate::gateway::validate_http_url(url).map_err(McpError::Transport)?;
    let client = crate::gateway::shared_client().map_err(McpError::Transport)?;
    let body = jsonrpc_request(1, method, params);
    let mut resp = client
        .post(&url)
        .timeout(timeout)
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| McpError::Transport(e.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(McpError::Transport(format!("HTTP {}", status.as_u16())));
    }
    if let Some(len) = resp.content_length()
        && len > MAX_MCP_RESPONSE_BYTES as u64
    {
        return Err(McpError::ResponseTooLarge(MAX_MCP_RESPONSE_BYTES));
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| McpError::Transport(e.to_string()))?
    {
        if buf.len().saturating_add(chunk.len()) > MAX_MCP_RESPONSE_BYTES {
            return Err(McpError::ResponseTooLarge(MAX_MCP_RESPONSE_BYTES));
        }
        buf.extend_from_slice(&chunk);
    }
    let text = String::from_utf8(buf)
        .map_err(|e| McpError::Transport(format!("HTTP 响应非有效 UTF-8：{e}")))?;
    extract_result(&text)
}

/// 通过一次性 stdio 子进程发送单个 MCP JSON-RPC 请求并读取首行响应。
pub async fn call_stdio_once(
    command: &str,
    args: &[String],
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, McpError> {
    let mut child = Command::new(command)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| McpError::Transport(e.to_string()))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| McpError::Transport("无法打开 stdin".to_owned()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| McpError::Transport("无法打开 stdout".to_owned()))?;
    let payload = format!("{}\n", jsonrpc_request(1, method, params));
    stdin
        .write_all(payload.as_bytes())
        .await
        .map_err(|e| McpError::Transport(e.to_string()))?;
    stdin
        .flush()
        .await
        .map_err(|e| McpError::Transport(e.to_string()))?;

    let reader = BufReader::new(stdout);
    let mut limited = reader.take((MAX_MCP_RESPONSE_BYTES + 1) as u64);
    let mut buf = Vec::new();
    match tokio::time::timeout(timeout, limited.read_until(b'\n', &mut buf)).await {
        Ok(Ok(0)) => Err(McpError::EmptyResponse),
        Ok(Ok(_)) => {
            if buf.len() > MAX_MCP_RESPONSE_BYTES {
                return Err(McpError::ResponseTooLarge(MAX_MCP_RESPONSE_BYTES));
            }
            let line = String::from_utf8(buf)
                .map_err(|e| McpError::Transport(format!("stdio 响应非有效 UTF-8：{e}")))?;
            extract_result(&line)
        }
        Ok(Err(e)) => Err(McpError::Transport(e.to_string())),
        Err(_) => Err(McpError::Transport("stdio 响应超时".to_owned())),
    }
}

fn extract_result(raw: &str) -> Result<Value, McpError> {
    let value: Value = serde_json::from_str(raw.trim())?;
    if let Some(err) = value.get("error") {
        return Err(McpError::Rpc(err.to_string()));
    }
    Ok(value.get("result").cloned().unwrap_or(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, routing::post};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn http_jsonrpc_roundtrip() {
        let mock = Router::new().route(
            "/mcp",
            post(|Json(req): Json<Value>| async move {
                Json(serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": req["id"],
                    "result": { "tools": [{ "name": "ping" }] }
                }))
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock).await;
        });

        let result = call_http(
            &format!("http://{addr}/mcp"),
            "tools/list",
            serde_json::json!({}),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(result["tools"][0]["name"], "ping");
    }

    #[tokio::test]
    async fn http_rejects_oversized_response() {
        let mock = Router::new().route(
            "/big",
            post(|| async move { "x".repeat(MAX_MCP_RESPONSE_BYTES + 64) }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock).await;
        });

        let err = call_http(
            &format!("http://{addr}/big"),
            "tools/list",
            serde_json::json!({}),
            Duration::from_secs(5),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, McpError::ResponseTooLarge(_)));
    }
}
