// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 会话事件流桥接：阻塞的 SSE 读取跑在独立线程，经 mpsc 交给界面批量消费。
//!
//! 接收端被丢弃（切换会话或关闭窗口）后，下一个事件到达时读取线程即退出。
//! 断线按 1.5s × 重试次数（上限 5 次）退避重连，与 Kotlin 版一致。

use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use serde_json::Value;
use spiritscout_api::{Client, SseEvent};

/// 界面上一行事件的摘要。
#[derive(Debug, Clone)]
pub struct EventRow {
    pub kind: String,
    pub summary: String,
}

impl EventRow {
    pub fn from_event(event: &SseEvent) -> Self {
        let parsed = serde_json::from_str::<Value>(&event.data).ok();
        let kind = parsed
            .as_ref()
            .and_then(|v| v.get("type").or_else(|| v.get("event")))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| event.event.clone());
        let agent = parsed
            .as_ref()
            .and_then(|v| v.get("agent_id").or_else(|| v.get("agent")))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let body: String = event.data.chars().take(200).collect();
        let summary = if agent.is_empty() {
            body
        } else {
            format!("{agent} | {body}")
        };
        Self { kind, summary }
    }
}

pub enum StreamMessage {
    Event(EventRow),
    Status(String),
    Finished,
}

/// 启动后台读取线程，返回接收端。
pub fn spawn(client: Client, session_id: String) -> Receiver<StreamMessage> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("spiritscout-session-events".into())
        .spawn(move || {
            let mut offset = 0u64;
            let mut retry = 0u32;
            loop {
                let mut receiver_gone = false;
                let mut done = false;
                let result = client.stream_session_events(&session_id, offset, |event| {
                    if event.event == "done" {
                        done = true;
                    }
                    if event.event == "audit" || event.event == "message" {
                        receiver_gone = tx
                            .send(StreamMessage::Event(EventRow::from_event(event)))
                            .is_err();
                    }
                    !receiver_gone
                });
                if receiver_gone {
                    return;
                }
                match result {
                    Ok(next) => {
                        offset = next;
                        retry = 0;
                        if done {
                            let _ = tx.send(StreamMessage::Finished);
                            return;
                        }
                    }
                    Err(err) => {
                        let permanent = matches!(
                            err,
                            spiritscout_api::ApiError::Unauthorized
                                | spiritscout_api::ApiError::Status {
                                    status: 401 | 403 | 404,
                                    ..
                                }
                        );
                        if permanent {
                            let _ = tx.send(StreamMessage::Status(format!("事件流已终止：{err}")));
                            let _ = tx.send(StreamMessage::Finished);
                            return;
                        }
                        retry += 1;
                        if retry > 5 {
                            let _ = tx.send(StreamMessage::Status(format!(
                                "事件流中断且已达重试上限：{err}"
                            )));
                            let _ = tx.send(StreamMessage::Finished);
                            return;
                        }
                        if tx
                            .send(StreamMessage::Status(format!(
                                "事件流中断，第 {retry}/5 次重试：{err}"
                            )))
                            .is_err()
                        {
                            return;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(1500 * u64::from(retry.max(1))));
            }
        });
    rx
}

/// 在后台执行器上调用：最多等待 `wait`，把已到达的消息一次取完（上限 `max`）。
/// 返回 `None` 表示读取线程已结束且没有剩余消息。
pub fn drain(
    rx: &Receiver<StreamMessage>,
    wait: Duration,
    max: usize,
) -> Option<Vec<StreamMessage>> {
    let mut batch = Vec::new();
    match rx.recv_timeout(wait) {
        Ok(message) => batch.push(message),
        Err(RecvTimeoutError::Timeout) => return Some(batch),
        Err(RecvTimeoutError::Disconnected) => return None,
    }
    while batch.len() < max {
        match rx.try_recv() {
            Ok(message) => batch.push(message),
            Err(_) => break,
        }
    }
    Some(batch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, data: &str) -> SseEvent {
        SseEvent {
            event: kind.into(),
            id: Some("10".into()),
            data: data.into(),
        }
    }

    #[test]
    fn row_prefers_payload_type_and_agent() {
        let row = EventRow::from_event(&event(
            "audit",
            r#"{"type":"tool.call","agent_id":"web-1"}"#,
        ));
        assert_eq!(row.kind, "tool.call");
        assert!(row.summary.starts_with("web-1 | "));
    }

    #[test]
    fn row_falls_back_to_sse_event_name() {
        let row = EventRow::from_event(&event("audit", "not json"));
        assert_eq!(row.kind, "audit");
        assert_eq!(row.summary, "not json");
    }

    #[test]
    fn summary_is_char_bounded_for_cjk() {
        let data = "灵".repeat(500);
        let row = EventRow::from_event(&event("message", &data));
        assert_eq!(row.summary.chars().count(), 200);
    }

    #[test]
    fn drain_batches_and_detects_disconnect() {
        let (tx, rx) = mpsc::channel();
        for i in 0..5 {
            tx.send(StreamMessage::Status(i.to_string())).unwrap();
        }
        let batch = drain(&rx, Duration::from_millis(10), 3).unwrap();
        assert_eq!(batch.len(), 3);
        drop(tx);
        assert_eq!(drain(&rx, Duration::from_millis(10), 10).unwrap().len(), 2);
        assert!(drain(&rx, Duration::from_millis(10), 10).is_none());
    }
}
