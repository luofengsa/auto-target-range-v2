// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 服务端推送事件（SSE）逐行解析。
//!
//! 行为与 Kotlin 桌面端 `startWorkspaceEventStream` 保持一致：
//! - 空行分发一个事件，但只有累积到 `data` 时才分发；
//! - `event` 缺省为 `message`，`data` 多行以 `\n` 连接；
//! - 冒号后的前导空白全部去掉（与 Kotlin `trimStart()` 对齐）；
//! - `id` 在会话事件流中是字节偏移，供断线续传使用。

/// 一个完整的 SSE 事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub event: String,
    pub id: Option<String>,
    pub data: String,
}

impl SseEvent {
    /// 会话事件流里 `id` 是字节偏移；无法解析时返回 `None`。
    pub fn offset(&self) -> Option<u64> {
        self.id.as_deref().and_then(|id| id.trim().parse().ok())
    }
}

/// 增量解析器：逐行喂入，遇到空行时可能产出一个事件。
#[derive(Debug, Default)]
pub struct SseParser {
    event: Option<String>,
    id: Option<String>,
    data: String,
    has_data: bool,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// 喂入一行（不含行尾换行；容忍残留的 `\r`）。
    pub fn feed_line(&mut self, raw: &str) -> Option<SseEvent> {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.trim().is_empty() {
            return self.dispatch();
        }
        if let Some(value) = field(line, "event") {
            self.event = Some(value.trim().to_owned());
        } else if let Some(value) = field(line, "id") {
            self.id = Some(value.trim().to_owned());
        } else if let Some(value) = field(line, "data") {
            if self.has_data {
                self.data.push('\n');
            }
            self.data.push_str(value.trim_start());
            self.has_data = true;
        }
        // 注释行（以 `:` 开头）与未知字段按规范忽略。
        None
    }

    fn dispatch(&mut self) -> Option<SseEvent> {
        let event = self.event.take().unwrap_or_else(|| "message".to_owned());
        let id = self.id.take();
        if !self.has_data {
            self.data.clear();
            return None;
        }
        self.has_data = false;
        Some(SseEvent {
            event,
            id,
            data: std::mem::take(&mut self.data),
        })
    }
}

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.strip_prefix(name)?.strip_prefix(':')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: &str) -> Vec<SseEvent> {
        let mut parser = SseParser::new();
        input
            .split('\n')
            .filter_map(|line| parser.feed_line(line))
            .collect()
    }

    #[test]
    fn dispatches_on_blank_line_with_defaults() {
        let events = parse("data: hello\n\n");
        assert_eq!(
            events,
            vec![SseEvent {
                event: "message".into(),
                id: None,
                data: "hello".into()
            }]
        );
    }

    #[test]
    fn keeps_event_type_id_and_multiline_data() {
        let events = parse("event: audit\nid: 1024\ndata: {\"a\":1,\ndata:  \"b\":2}\n\n");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "audit");
        assert_eq!(events[0].offset(), Some(1024));
        assert_eq!(events[0].data, "{\"a\":1,\n\"b\":2}");
    }

    #[test]
    fn blank_line_without_data_resets_state() {
        let events = parse("event: done\nid: 7\n\ndata: x\n\n");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "message");
        assert_eq!(events[0].id, None);
    }

    #[test]
    fn tolerates_crlf_and_comments() {
        let events = parse(": keepalive\r\nevent: done\r\ndata: end\r\n\r\n");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "done");
        assert_eq!(events[0].data, "end");
    }

    #[test]
    fn non_numeric_id_has_no_offset() {
        let events = parse("id: abc\ndata: x\n\n");
        assert_eq!(events[0].offset(), None);
    }
}
