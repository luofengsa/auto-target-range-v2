// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 4 主 Agent DAG 编排执行循环：
//! 连接 `dag::TaskGraph`、`gateway::chat_with_tools`、`executor::run_command` 与 `audit.jsonl`。

use std::io::Write;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

use crate::dag::{DagError, NodeStatus, TaskGraph};
use crate::executor;
use crate::gateway::{self, ChatMessage};
use crate::mcp_client;

#[derive(Debug, Clone, Serialize)]
pub struct RunStepReport {
    pub node_id: String,
    pub status: NodeStatus,
    pub output_preview: String,
}

/// 默认暴露给模型的 OpenAI function-calling 工具定义。
pub fn default_tools_schema() -> Value {
    serde_json::json!([
        {
            "type": "function",
            "function": {
                "name": "run_command",
                "description": "在当前会话工作目录执行受控本地命令并返回 stdout/stderr 与退出码。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "program": { "type": "string", "description": "可执行文件名称或路径" },
                        "args": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "命令参数列表"
                        },
                        "timeout_secs": { "type": "integer", "description": "单次命令超时秒数，默认 60" }
                    },
                    "required": ["program"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "mcp_http",
                "description": "通过 HTTP JSON-RPC 2.0 调用外部 MCP 服务工具。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "MCP HTTP 端点 URL" },
                        "method": { "type": "string", "description": "JSON-RPC 方法名，例如 tools/call" },
                        "params": { "type": "object", "description": "JSON-RPC params" },
                        "timeout_secs": { "type": "integer", "description": "超时秒数，默认 60" }
                    },
                    "required": ["url", "method"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "mcp_stdio",
                "description": "通过一次性 stdio 子进程发送单个 MCP JSON-RPC 2.0 请求。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "MCP 服务可执行文件" },
                        "args": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "启动参数"
                        },
                        "method": { "type": "string", "description": "JSON-RPC 方法名" },
                        "params": { "type": "object", "description": "JSON-RPC params" },
                        "timeout_secs": { "type": "integer", "description": "超时秒数，默认 60" }
                    },
                    "required": ["command", "method"]
                }
            }
        }
    ])
}

/// 回填给 LLM 的单次 MCP 工具输出最大字节数。
const MAX_TOOL_OUTPUT_BYTES: usize = 20_000;

/// 按 UTF-8 字符边界安全截断文本，避免在多字节字符中间切片触发 panic。
fn truncate_utf8_bytes(s: String, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let omitted = s.len() - end;
    format!("{}\n...[已截断 {omitted} 字节]", &s[..end])
}

/// 解析并校验工具参数中的 `args` 字符串数组，拒绝非字符串项以避免静默丢弃。
fn parse_string_args(args: &Value) -> Result<Vec<String>, String> {
    let Some(raw) = args.get("args") else {
        return Ok(Vec::new());
    };
    let Some(arr) = raw.as_array() else {
        return Err("args 参数必须是字符串数组".to_owned());
    };
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        match item.as_str() {
            Some(s) => out.push(s.to_owned()),
            None => return Err(format!("args[{idx}] 必须是字符串")),
        }
    }
    Ok(out)
}

/// 校验 `mcp_http` 的 URL 协议，仅允许 `http://` 与 `https://`。
fn validate_mcp_http_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("缺少 url 参数".to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("mcp_http url 仅允许 http:// 或 https:// 协议".to_owned());
    }
    Ok(())
}

/// 判断工具是否属于 SRC 模式下需用户审批的高风险动作。
fn is_high_risk_tool(name: &str) -> bool {
    matches!(name, "run_command" | "mcp_stdio" | "mcp_http")
}

/// 判断会话模式是否为 SRC 模式（大小写不敏感）。
fn is_src_mode(mode: &str) -> bool {
    mode.trim().eq_ignore_ascii_case("src")
}

/// 生成稳定的工具调用审批签名（用于匹配用户已批准记录）。
pub(crate) fn approval_signature(tool: &str, args: &Value) -> String {
    let args_json = serde_json::to_string(args).unwrap_or_else(|_| "{}".to_owned());
    format!("{tool}:{args_json}")
}

/// 从会话目录的 `session.json` 读取 `mode`，缺失时返回空字符串。
fn read_session_mode(session_dir: &Path) -> String {
    std::fs::read_to_string(session_dir.join("session.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("mode").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default()
}

/// 检查 `session.json` 的 `approved_tools` 是否已批准指定工具调用签名。
fn is_tool_approved(session_dir: &Path, signature: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(session_dir.join("session.json")) else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let Some(arr) = val.get("approved_tools").and_then(Value::as_array) else {
        return false;
    };
    arr.iter().any(|item| {
        item.as_str() == Some(signature)
            || item.get("signature").and_then(Value::as_str) == Some(signature)
    })
}

/// 向 `session.json` 的 `pending_approvals` 原子追加一条待审批记录，返回 `approval_id`。
fn enqueue_pending_approval(
    session_dir: &Path,
    tool: &str,
    args: &Value,
    signature: &str,
) -> Result<String, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static APPR_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = APPR_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let approval_id = format!("appr_{nanos}_{seq}");
    let args_summary = truncate_utf8_bytes(
        serde_json::to_string(args).unwrap_or_else(|_| "{}".to_owned()),
        500,
    );

    let session_path = session_dir.join("session.json");
    let mut meta: Value = std::fs::read_to_string(&session_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(obj) = meta.as_object_mut() {
        let entry = obj
            .entry("pending_approvals".to_owned())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(arr) = entry.as_array_mut() {
            arr.push(serde_json::json!({
                "approval_id": approval_id,
                "tool": tool,
                "args": args_summary,
                "signature": signature,
                "created_at": created_at,
            }));
        }
    }
    let text = serde_json::to_string_pretty(&meta).unwrap_or_else(|_| meta.to_string());
    crate::db::write_atomic(&session_path, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(approval_id)
}

/// 等待取消信号触发；若未提供取消通道则永久挂起。
async fn wait_cancel(cancel: Option<&mut tokio::sync::watch::Receiver<bool>>) {
    match cancel {
        Some(rx) => {
            if *rx.borrow() {
                return;
            }
            while rx.changed().await.is_ok() {
                if *rx.borrow() {
                    return;
                }
            }
            std::future::pending::<()>().await
        }
        None => std::future::pending::<()>().await,
    }
}

fn is_cancelled(cancel: Option<&tokio::sync::watch::Receiver<bool>>) -> bool {
    cancel.is_some_and(|rx| *rx.borrow())
}

/// 将本步消耗的 Token 与轮次原子累加至 `session.json`，便于桌面端实时展示。
fn accumulate_session_usage(
    session_dir: &Path,
    prompt_delta: u64,
    completion_delta: u64,
    rounds_delta: u64,
) {
    if prompt_delta == 0 && completion_delta == 0 && rounds_delta == 0 {
        return;
    }
    let session_path = session_dir.join("session.json");
    let Ok(text) = std::fs::read_to_string(&session_path) else {
        return;
    };
    let Ok(mut meta) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    if let Some(obj) = meta.as_object_mut() {
        let prev_prompt = obj
            .get("prompt_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let prev_comp = obj
            .get("completion_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let prev_total = obj.get("tokens").and_then(Value::as_u64).unwrap_or(0);
        let prev_rounds = obj.get("rounds").and_then(Value::as_u64).unwrap_or(0);
        let delta_total = prompt_delta.saturating_add(completion_delta);
        obj.insert(
            "prompt_tokens".to_owned(),
            Value::from(prev_prompt.saturating_add(prompt_delta)),
        );
        obj.insert(
            "completion_tokens".to_owned(),
            Value::from(prev_comp.saturating_add(completion_delta)),
        );
        obj.insert(
            "tokens".to_owned(),
            Value::from(prev_total.saturating_add(delta_total)),
        );
        obj.insert(
            "rounds".to_owned(),
            Value::from(prev_rounds.saturating_add(rounds_delta)),
        );
        if let Ok(pretty) = serde_json::to_string_pretty(&meta) {
            let _ = crate::db::write_atomic(&session_path, pretty.as_bytes());
        }
    }
}

/// 分发执行单个 OpenAI `tool_call`，支持传入取消信号及时中止命令或外部 MCP 调用。
async fn dispatch_tool_call(
    session_dir: &Path,
    agent: &str,
    mode: &str,
    call: &Value,
    cancel: Option<tokio::sync::watch::Receiver<bool>>,
) -> String {
    let func = call.get("function").unwrap_or(&Value::Null);
    let name = func.get("name").and_then(Value::as_str).unwrap_or("");
    let raw_args = func
        .get("arguments")
        .and_then(Value::as_str)
        .unwrap_or("{}");
    let args: Value = match serde_json::from_str(raw_args) {
        Ok(v) => v,
        Err(err) => {
            return serde_json::json!({ "error": format!("工具参数 JSON 解析失败：{err}") })
                .to_string();
        }
    };

    if is_src_mode(mode) && is_high_risk_tool(name) {
        let signature = approval_signature(name, &args);
        if is_tool_approved(session_dir, &signature) {
            log_event(
                session_dir,
                "approval.allowed",
                agent,
                serde_json::json!({ "tool": name, "signature": signature }),
            );
        } else {
            let approval_id = match enqueue_pending_approval(session_dir, name, &args, &signature) {
                Ok(id) => id,
                Err(err) => {
                    log_event(
                        session_dir,
                        "approval.enqueue_failed",
                        agent,
                        serde_json::json!({ "tool": name, "error": err }),
                    );
                    return serde_json::json!({
                        "error": "approval_persist_failed",
                        "detail": format!("写入审批请求失败：{err}"),
                    })
                    .to_string();
                }
            };
            let args_summary = truncate_utf8_bytes(
                serde_json::to_string(&args).unwrap_or_else(|_| "{}".to_owned()),
                500,
            );
            log_event(
                session_dir,
                "approval.requested",
                agent,
                serde_json::json!({
                    "approval_id": approval_id,
                    "tool": name,
                    "args": args_summary,
                }),
            );
            return serde_json::json!({
                "error": "approval_required",
                "approval_id": approval_id,
                "detail": "SRC 模式高风险动作需先经用户审批",
            })
            .to_string();
        }
    }

    match name {
        "run_command" => {
            let program = args.get("program").and_then(Value::as_str).unwrap_or("");
            if program.trim().is_empty() {
                return serde_json::json!({ "error": "缺少 program 参数" }).to_string();
            }
            let cmd_args = match parse_string_args(&args) {
                Ok(v) => v,
                Err(msg) => return serde_json::json!({ "error": msg }).to_string(),
            };
            let timeout_secs = args
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(60)
                .clamp(1, 600);
            match run_tool_command_cancellable(
                session_dir,
                agent,
                program,
                &cmd_args,
                timeout_secs,
                cancel,
            )
            .await
            {
                Ok(res) => serde_json::to_string(&res).unwrap_or_else(|_| "{}".to_owned()),
                Err(err) => serde_json::json!({ "error": err.to_string() }).to_string(),
            }
        }
        "mcp_http" => {
            let url = args.get("url").and_then(Value::as_str).unwrap_or("");
            if let Err(msg) = validate_mcp_http_url(url) {
                return serde_json::json!({ "error": msg }).to_string();
            }
            let method = args.get("method").and_then(Value::as_str).unwrap_or("");
            let params = args
                .get("params")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            let timeout_secs = args
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(60)
                .clamp(1, 600);
            let mut cancel_rx = cancel;
            let res = tokio::select! {
                r = mcp_client::call_http(url, method, params, Duration::from_secs(timeout_secs)) => Some(r),
                _ = wait_cancel(cancel_rx.as_mut()) => None,
            };
            let Some(res) = res else {
                return serde_json::json!({ "error": "cancelled", "detail": "会话已中止，MCP 调用已取消" }).to_string();
            };
            log_event(
                session_dir,
                "mcp.called",
                agent,
                serde_json::json!({ "transport": "http", "url": url, "method": method, "ok": res.is_ok() }),
            );
            match res {
                Ok(v) => truncate_utf8_bytes(v.to_string(), MAX_TOOL_OUTPUT_BYTES),
                Err(err) => serde_json::json!({ "error": err.to_string() }).to_string(),
            }
        }
        "mcp_stdio" => {
            let command = args.get("command").and_then(Value::as_str).unwrap_or("");
            if command.trim().is_empty() {
                return serde_json::json!({ "error": "缺少 command 参数" }).to_string();
            }
            let cmd_args = match parse_string_args(&args) {
                Ok(v) => v,
                Err(msg) => return serde_json::json!({ "error": msg }).to_string(),
            };
            let method = args.get("method").and_then(Value::as_str).unwrap_or("");
            let params = args
                .get("params")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            let timeout_secs = args
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(60)
                .clamp(1, 600);
            let mut cancel_rx = cancel;
            let res = tokio::select! {
                r = mcp_client::call_stdio_once(
                    command,
                    &cmd_args,
                    method,
                    params,
                    Duration::from_secs(timeout_secs),
                ) => Some(r),
                _ = wait_cancel(cancel_rx.as_mut()) => None,
            };
            let Some(res) = res else {
                return serde_json::json!({ "error": "cancelled", "detail": "会话已中止，MCP stdio 调用已取消" }).to_string();
            };
            log_event(
                session_dir,
                "mcp.called",
                agent,
                serde_json::json!({ "transport": "stdio", "command": command, "method": method, "ok": res.is_ok() }),
            );
            match res {
                Ok(v) => truncate_utf8_bytes(v.to_string(), MAX_TOOL_OUTPUT_BYTES),
                Err(err) => serde_json::json!({ "error": err.to_string() }).to_string(),
            }
        }
        other => serde_json::json!({ "error": format!("未知工具：{other}") }).to_string(),
    }
}

fn log_event(session_dir: &Path, event_type: &str, actor: &str, payload: Value) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let line = serde_json::json!({
        "ts": ts,
        "type": event_type,
        "agent": actor,
        "data": payload,
    });
    // 序列化为带换行符的单次缓冲并 write_all，避免并发写入交错撕裂 JSON 行。
    let mut text = match serde_json::to_string(&line) {
        Ok(s) => s,
        Err(_) => return,
    };
    text.push('\n');
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(session_dir.join("audit.jsonl"))
    {
        let _ = file.write_all(text.as_bytes());
    }
}

/// 在确认当前会话无活跃 runner 时，将遗留的 `Running` 节点重置为 `Pending` 并落盘。
///
/// 集成说明（需修改 `AppState` 时按此接入）：
/// - 会话级并发防重入：在 `AppState` 中维护 `session_id -> Arc<tokio::sync::Mutex<()>>` 锁表，
///   启动 `run_dag_with_context` 前先持锁，确保仅在无活跃 runner 时执行本恢复逻辑。
/// - SRC 审批门控：高风险工具调用应在 `dispatch_tool_call` 前按会话模式接入审批回调，
///   仅在 SRC 模式即时请示用户；CTF 与 competition 模式保持预授权并留审计日志。
pub fn recover_orphaned_running_nodes(
    session_dir: &Path,
    dag: &mut TaskGraph,
) -> Result<Vec<String>, DagError> {
    let mut recovered = Vec::new();
    for node in &mut dag.nodes {
        if node.status == NodeStatus::Running {
            node.status = NodeStatus::Pending;
            recovered.push(node.id.clone());
        }
    }
    if !recovered.is_empty() {
        dag.save_to_session(session_dir)?;
        log_event(
            session_dir,
            "task.recovered",
            "orchestrator",
            serde_json::json!({ "node_ids": recovered }),
        );
    }
    Ok(recovered)
}

/// 检查会话是否处于暂停或已停止状态。
fn session_paused_or_stopped(session_dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(session_dir.join("session.json")) else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let paused = val.get("paused").and_then(Value::as_bool).unwrap_or(false);
    let status = val.get("status").and_then(Value::as_str).unwrap_or("");
    paused || matches!(status, "stopped" | "completed" | "failed")
}

/// 编排执行上下文（可选的协议类型、注入给模型的资源摘要、会话模式与即时取消信号）。
#[derive(Debug, Clone, Default)]
pub struct RunContext {
    pub provider_type: String,
    pub extra_context: String,
    pub mode: String,
    pub cancel: Option<tokio::sync::watch::Receiver<bool>>,
}

/// 执行会话 DAG 中所有就绪节点，并在每步落盘 `tasks.json` 与 `audit.jsonl`。
pub async fn run_dag_once(
    session_dir: &Path,
    dag: &mut TaskGraph,
    base_url: &str,
    api_key: &str,
    model: &str,
) -> Result<Vec<RunStepReport>, DagError> {
    run_dag_with_context(
        session_dir,
        dag,
        base_url,
        api_key,
        model,
        &RunContext::default(),
    )
    .await
}

/// 带协议类型与资源上下文的 DAG 编排执行。
pub async fn run_dag_with_context(
    session_dir: &Path,
    dag: &mut TaskGraph,
    base_url: &str,
    api_key: &str,
    model: &str,
    ctx: &RunContext,
) -> Result<Vec<RunStepReport>, DagError> {
    let mut reports = Vec::new();
    recover_orphaned_running_nodes(session_dir, dag)?;
    let session_mode = if ctx.mode.trim().is_empty() {
        read_session_mode(session_dir)
    } else {
        ctx.mode.trim().to_owned()
    };
    let is_anthropic = ctx.provider_type.to_lowercase().contains("anthropic")
        || base_url.to_lowercase().contains("anthropic.com");
    let mut cancel_rx = ctx.cancel.clone();
    while !session_paused_or_stopped(session_dir) && !is_cancelled(cancel_rx.as_ref()) {
        let ready = dag.ready_nodes();
        if ready.is_empty() {
            break;
        }
        for node_id in ready {
            if session_paused_or_stopped(session_dir) || is_cancelled(cancel_rx.as_ref()) {
                break;
            }
            let (title, agent) = dag
                .nodes
                .iter()
                .find(|n| n.id == node_id)
                .map(|n| (n.title.clone(), n.agent.clone()))
                .unwrap_or_default();
            dag.set_status(&node_id, NodeStatus::Running, None);
            dag.save_to_session(session_dir)?;
            log_event(
                session_dir,
                "task.started",
                &agent,
                serde_json::json!({ "node_id": node_id, "title": title }),
            );

            let system_prompt = if ctx.extra_context.trim().is_empty() {
                format!("你是灵枢子智能体（{agent}）。可调用工具完成任务，完成后简洁输出执行结论。")
            } else {
                format!(
                    "你是灵枢子智能体（{agent}）。可调用工具完成任务，完成后简洁输出执行结论。\n\n{}",
                    ctx.extra_context.trim()
                )
            };

            let mut total_prompt_tokens = 0u64;
            let mut total_completion_tokens = 0u64;
            let mut node_rounds = 0u64;
            let mut node_result: Result<String, String> = Ok(String::new());
            let mut paused_mid_node = false;
            let mut cancelled_mid_node = false;

            if is_anthropic {
                let res = tokio::select! {
                    r = gateway::chat_anthropic(
                        base_url,
                        api_key,
                        model,
                        &system_prompt,
                        &title,
                        2048,
                    ) => Some(r),
                    _ = wait_cancel(cancel_rx.as_mut()) => None,
                };
                match res {
                    None => cancelled_mid_node = true,
                    Some(Ok(resp)) => {
                        total_prompt_tokens = resp.prompt_tokens;
                        total_completion_tokens = resp.completion_tokens;
                        node_rounds = 1;
                        accumulate_session_usage(
                            session_dir,
                            resp.prompt_tokens,
                            resp.completion_tokens,
                            1,
                        );
                        node_result = Ok(resp.content.unwrap_or_default());
                    }
                    Some(Err(err)) => node_result = Err(err),
                }
            } else {
                let mut messages = vec![
                    ChatMessage {
                        role: "system".to_owned(),
                        content: Some(system_prompt),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                    ChatMessage {
                        role: "user".to_owned(),
                        content: Some(title.clone()),
                        tool_calls: None,
                        tool_call_id: None,
                    },
                ];
                let tools = default_tools_schema();

                loop {
                    if is_cancelled(cancel_rx.as_ref()) {
                        cancelled_mid_node = true;
                        break;
                    }
                    if session_paused_or_stopped(session_dir) {
                        paused_mid_node = true;
                        break;
                    }
                    let res = tokio::select! {
                        r = gateway::chat_with_tools(
                            base_url,
                            api_key,
                            model,
                            &messages,
                            Some(&tools),
                        ) => Some(r),
                        _ = wait_cancel(cancel_rx.as_mut()) => None,
                    };
                    let Some(res) = res else {
                        cancelled_mid_node = true;
                        break;
                    };
                    match res {
                        Ok(resp) => {
                            total_prompt_tokens += resp.prompt_tokens;
                            total_completion_tokens += resp.completion_tokens;
                            node_rounds += 1;
                            accumulate_session_usage(
                                session_dir,
                                resp.prompt_tokens,
                                resp.completion_tokens,
                                1,
                            );
                            if resp.tool_calls.is_empty() {
                                node_result = Ok(resp.content.unwrap_or_default());
                                break;
                            }
                            messages.push(ChatMessage {
                                role: "assistant".to_owned(),
                                content: resp.content,
                                tool_calls: Some(Value::Array(resp.tool_calls.clone())),
                                tool_call_id: None,
                            });
                            for (idx, call) in resp.tool_calls.iter().enumerate() {
                                if is_cancelled(cancel_rx.as_ref()) {
                                    cancelled_mid_node = true;
                                    break;
                                }
                                if session_paused_or_stopped(session_dir) {
                                    paused_mid_node = true;
                                    break;
                                }
                                let call_id = call
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| format!("call_{idx}"));
                                let tool_name = call
                                    .get("function")
                                    .and_then(|f| f.get("name"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                log_event(
                                    session_dir,
                                    "tool.requested",
                                    &agent,
                                    serde_json::json!({ "node_id": node_id, "call_id": call_id, "tool": tool_name }),
                                );
                                let output = dispatch_tool_call(
                                    session_dir,
                                    &agent,
                                    &session_mode,
                                    call,
                                    cancel_rx.clone(),
                                )
                                .await;
                                messages.push(ChatMessage {
                                    role: "tool".to_owned(),
                                    content: Some(output),
                                    tool_calls: None,
                                    tool_call_id: Some(call_id),
                                });
                            }
                            if paused_mid_node || cancelled_mid_node {
                                break;
                            }
                        }
                        Err(err) => {
                            node_result = Err(err);
                            break;
                        }
                    }
                }
            }

            if cancelled_mid_node || paused_mid_node {
                dag.set_status(&node_id, NodeStatus::Pending, None);
                dag.save_to_session(session_dir)?;
                let event = if cancelled_mid_node {
                    "task.cancelled"
                } else {
                    "task.paused"
                };
                log_event(
                    session_dir,
                    event,
                    &agent,
                    serde_json::json!({ "node_id": node_id, "rounds": node_rounds }),
                );
                break;
            }

            match node_result {
                Ok(text) => {
                    let preview: String = text.chars().take(300).collect();
                    dag.set_status(&node_id, NodeStatus::Completed, Some(text));
                    dag.save_to_session(session_dir)?;
                    log_event(
                        session_dir,
                        "task.completed",
                        &agent,
                        serde_json::json!({
                            "node_id": node_id,
                            "prompt_tokens": total_prompt_tokens,
                            "completion_tokens": total_completion_tokens,
                            "preview": preview,
                        }),
                    );
                    reports.push(RunStepReport {
                        node_id,
                        status: NodeStatus::Completed,
                        output_preview: preview,
                    });
                }
                Err(err) => {
                    dag.set_status(&node_id, NodeStatus::Failed, Some(err.clone()));
                    let skipped = dag.propagate_blocked();
                    dag.save_to_session(session_dir)?;
                    log_event(
                        session_dir,
                        "task.failed",
                        &agent,
                        serde_json::json!({ "node_id": node_id, "error": err }),
                    );
                    reports.push(RunStepReport {
                        node_id,
                        status: NodeStatus::Failed,
                        output_preview: err,
                    });
                    for sid in skipped {
                        log_event(
                            session_dir,
                            "task.skipped",
                            "orchestrator",
                            serde_json::json!({ "node_id": sid, "reason": "upstream_blocked" }),
                        );
                        reports.push(RunStepReport {
                            node_id: sid,
                            status: NodeStatus::Skipped,
                            output_preview: "上游依赖失败或已跳过，节点已阻塞跳过".to_owned(),
                        });
                    }
                }
            }
        }
    }
    Ok(reports)
}

/// 辅助：直接执行本地受控命令并记录审计日志（供后续 tool-call 分发器复用）。
pub async fn run_tool_command(
    session_dir: &Path,
    agent: &str,
    program: &str,
    args: &[String],
    timeout_secs: u64,
) -> Result<executor::ExecResult, std::io::Error> {
    run_tool_command_cancellable(session_dir, agent, program, args, timeout_secs, None).await
}

/// 辅助：支持合作式取消信号执行本地受控命令并记录审计日志。
pub async fn run_tool_command_cancellable(
    session_dir: &Path,
    agent: &str,
    program: &str,
    args: &[String],
    timeout_secs: u64,
    cancel: Option<tokio::sync::watch::Receiver<bool>>,
) -> Result<executor::ExecResult, std::io::Error> {
    let result = executor::run_command_cancellable(
        program,
        args,
        Some(session_dir),
        Duration::from_secs(timeout_secs),
        20_000,
        cancel,
    )
    .await?;
    log_event(
        session_dir,
        "tool.executed",
        agent,
        serde_json::json!({
            "program": program,
            "exit_code": result.exit_code,
            "timed_out": result.timed_out,
            "cancelled": result.cancelled,
            "duration_ms": result.duration_ms,
        }),
    );
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dag::DagNode;
    use axum::{Json, Router, routing::post};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn executes_dag_end_to_end_against_mock_llm() {
        let mock = Router::new().route(
            "/v1/chat/completions",
            post(|| async {
                Json(serde_json::json!({
                    "choices": [{ "message": { "content": "done" } }],
                    "usage": { "prompt_tokens": 10, "completion_tokens": 5 }
                }))
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock).await;
        });

        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/test-orch");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("session.json"),
            r#"{"status":"running","paused":false}"#,
        )
        .unwrap();

        let mut dag = TaskGraph::new(vec![
            DagNode {
                id: "n1".to_owned(),
                title: "step 1".to_owned(),
                agent: "web".to_owned(),
                deps: vec![],
                status: NodeStatus::Pending,
                output: String::new(),
            },
            DagNode {
                id: "n2".to_owned(),
                title: "step 2".to_owned(),
                agent: "report".to_owned(),
                deps: vec!["n1".to_owned()],
                status: NodeStatus::Pending,
                output: String::new(),
            },
        ])
        .unwrap();

        let reports = run_dag_once(&dir, &mut dag, &format!("http://{addr}/v1"), "sk-x", "m")
            .await
            .unwrap();
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].node_id, "n1");
        assert_eq!(reports[1].node_id, "n2");
        assert!(dir.join("tasks.json").is_file());
        assert!(dir.join("audit.jsonl").is_file());
        let meta: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("session.json")).unwrap())
                .unwrap();
        assert_eq!(meta.get("prompt_tokens").and_then(Value::as_u64), Some(20));
        assert_eq!(
            meta.get("completion_tokens").and_then(Value::as_u64),
            Some(10)
        );
        assert_eq!(meta.get("tokens").and_then(Value::as_u64), Some(30));
        assert_eq!(meta.get("rounds").and_then(Value::as_u64), Some(2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn cancel_signal_aborts_in_flight_llm_request_promptly() {
        let mock = Router::new().route(
            "/v1/chat/completions",
            post(|| async {
                tokio::time::sleep(Duration::from_secs(15)).await;
                Json(serde_json::json!({
                    "choices": [{ "message": { "content": "late" } }],
                    "usage": { "prompt_tokens": 1, "completion_tokens": 1 }
                }))
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock).await;
        });

        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-orch-cancel");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("session.json"),
            r#"{"status":"running","paused":false}"#,
        )
        .unwrap();

        let mut dag = TaskGraph::new(vec![DagNode {
            id: "n1".to_owned(),
            title: "slow step".to_owned(),
            agent: "web".to_owned(),
            deps: vec![],
            status: NodeStatus::Pending,
            output: String::new(),
        }])
        .unwrap();

        let (tx, rx) = tokio::sync::watch::channel(false);
        let ctx = RunContext {
            cancel: Some(rx),
            ..RunContext::default()
        };
        let started = std::time::Instant::now();
        let cancel_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(80)).await;
            let _ = tx.send(true);
        });
        let reports = run_dag_with_context(
            &dir,
            &mut dag,
            &format!("http://{addr}/v1"),
            "sk-x",
            "m",
            &ctx,
        )
        .await
        .unwrap();
        let _ = cancel_task.await;
        assert!(reports.is_empty());
        assert_eq!(dag.nodes[0].status, NodeStatus::Pending);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "取消应迅速中断阻塞中的 LLM 调用，实际 {:?}",
            started.elapsed()
        );
        let audit = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
        assert!(audit.contains("task.cancelled"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn helpers_validate_truncate_and_parse_args() {
        let s = "你好world".repeat(5);
        let truncated = truncate_utf8_bytes(s.clone(), 8);
        assert!(truncated.starts_with("你好"));
        assert!(truncated.contains("[已截断"));
        assert_eq!(truncate_utf8_bytes("ok".to_owned(), 10), "ok");

        assert!(validate_mcp_http_url("http://127.0.0.1:8080/mcp").is_ok());
        assert!(validate_mcp_http_url("https://example.com/mcp").is_ok());
        assert!(validate_mcp_http_url("file:///etc/passwd").is_err());
        assert!(validate_mcp_http_url("   ").is_err());

        assert_eq!(
            parse_string_args(&serde_json::json!({ "args": ["-n", "1"] })).unwrap(),
            vec!["-n", "1"]
        );
        assert!(parse_string_args(&serde_json::json!({ "args": ["ok", 42] })).is_err());
        assert!(parse_string_args(&serde_json::json!({ "args": "bad" })).is_err());
    }

    #[test]
    fn recover_orphaned_running_nodes_resets_and_logs() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-orch-recover");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut dag = TaskGraph::new(vec![
            DagNode {
                id: "n1".to_owned(),
                title: "t1".to_owned(),
                agent: "web".to_owned(),
                deps: vec![],
                status: NodeStatus::Running,
                output: String::new(),
            },
            DagNode {
                id: "n2".to_owned(),
                title: "t2".to_owned(),
                agent: "web".to_owned(),
                deps: vec![],
                status: NodeStatus::Completed,
                output: "ok".to_owned(),
            },
        ])
        .unwrap();

        let recovered = recover_orphaned_running_nodes(&dir, &mut dag).unwrap();
        assert_eq!(recovered, vec!["n1"]);
        assert_eq!(dag.nodes[0].status, NodeStatus::Pending);
        assert_eq!(dag.nodes[1].status, NodeStatus::Completed);
        let audit = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
        assert!(audit.contains("task.recovered"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn make_echo_tool_call() -> Value {
        let (program, args) = if cfg!(windows) {
            ("cmd", serde_json::json!(["/C", "echo", "hello-src"]))
        } else {
            ("echo", serde_json::json!(["hello-src"]))
        };
        let raw_args = serde_json::json!({
            "program": program,
            "args": args,
        })
        .to_string();
        serde_json::json!({
            "id": "call_1",
            "type": "function",
            "function": {
                "name": "run_command",
                "arguments": raw_args,
            }
        })
    }

    #[tokio::test]
    async fn ctf_and_competition_modes_execute_run_command_without_approval() {
        for mode in ["ctf", "competition"] {
            let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../resources/test-orch-mode-{mode}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("session.json"),
                serde_json::json!({ "mode": mode, "status": "running", "paused": false })
                    .to_string(),
            )
            .unwrap();

            let out = dispatch_tool_call(&dir, "web", mode, &make_echo_tool_call(), None).await;
            let parsed: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(parsed.get("exit_code").and_then(Value::as_i64), Some(0));
            assert!(
                parsed
                    .get("stdout")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .contains("hello-src")
            );
            let meta: Value =
                serde_json::from_str(&std::fs::read_to_string(dir.join("session.json")).unwrap())
                    .unwrap();
            assert!(meta.get("pending_approvals").is_none());
            let audit = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
            assert!(audit.contains("tool.executed"));

            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test]
    async fn src_mode_blocks_unapproved_and_allows_after_approval() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-orch-src-approval");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("session.json"),
            r#"{"mode":"src","status":"running","paused":false}"#,
        )
        .unwrap();

        let call = make_echo_tool_call();
        // 未审批时拦截（大小写不敏感）
        let blocked = dispatch_tool_call(&dir, "web", "SRC", &call, None).await;
        let blocked_val: Value = serde_json::from_str(&blocked).unwrap();
        assert_eq!(
            blocked_val.get("error").and_then(Value::as_str),
            Some("approval_required")
        );
        let approval_id = blocked_val
            .get("approval_id")
            .and_then(Value::as_str)
            .unwrap()
            .to_owned();
        assert!(!approval_id.is_empty());

        let meta_after_block: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("session.json")).unwrap())
                .unwrap();
        let pending = meta_after_block
            .get("pending_approvals")
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(
            pending[0].get("approval_id").and_then(Value::as_str),
            Some(approval_id.as_str())
        );
        assert_eq!(
            pending[0].get("tool").and_then(Value::as_str),
            Some("run_command")
        );
        assert!(pending[0].get("created_at").is_some());
        let sig = pending[0]
            .get("signature")
            .and_then(Value::as_str)
            .unwrap()
            .to_owned();

        let audit_after_block = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
        assert!(audit_after_block.contains("approval.requested"));
        assert!(!audit_after_block.contains("tool.executed"));

        // 模拟用户批准后写入 approved_tools
        let mut updated = meta_after_block;
        updated
            .as_object_mut()
            .unwrap()
            .insert("pending_approvals".to_owned(), serde_json::json!([]));
        updated
            .as_object_mut()
            .unwrap()
            .insert("approved_tools".to_owned(), serde_json::json!([sig]));
        std::fs::write(
            dir.join("session.json"),
            serde_json::to_string_pretty(&updated).unwrap(),
        )
        .unwrap();

        // 再次调用应放行执行
        let allowed = dispatch_tool_call(&dir, "web", "src", &call, None).await;
        let allowed_val: Value = serde_json::from_str(&allowed).unwrap();
        assert_eq!(
            allowed_val.get("exit_code").and_then(Value::as_i64),
            Some(0)
        );
        assert!(
            allowed_val
                .get("stdout")
                .and_then(Value::as_str)
                .unwrap_or("")
                .contains("hello-src")
        );
        let audit_after_allow = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
        assert!(audit_after_allow.contains("approval.allowed"));
        assert!(audit_after_allow.contains("tool.executed"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
