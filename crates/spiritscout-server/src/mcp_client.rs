// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 3 MCP 1.x 客户端基础：JSON-RPC 2.0 请求封装（HTTP 与 stdio 传输）。

use std::process::Stdio;
use std::time::Duration;

use reqwest::Client;
use serde_json::Value;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Error)]
pub enum McpError {
    #[error("传输失败：{0}")]
    Transport(String),
    #[error("JSON 解析失败：{0}")]
    Json(#[from] serde_json::Error),
    #[error("MCP 服务端返回空响应")]
    EmptyResponse,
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
    let client = Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| McpError::Transport(e.to_string()))?;
    let body = jsonrpc_request(1, method, params);
    let resp = client
        .post(url)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| McpError::Transport(e.to_string()))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| McpError::Transport(e.to_string()))?;
    if !status.is_success() {
        return Err(McpError::Transport(format!("HTTP {}", status.as_u16())));
    }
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

    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    match tokio::time::timeout(timeout, reader.read_line(&mut line)).await {
        Ok(Ok(0)) => Err(McpError::EmptyResponse),
        Ok(Ok(_)) => extract_result(&line),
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
}
