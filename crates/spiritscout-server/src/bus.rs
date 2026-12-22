// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 3 SSE 事件总线：支持按字节偏移续传会话审计日志（`GET /api/sessions/{id}/events?cursor=bytes&offset=N`）。

use std::convert::Infallible;
use std::time::Duration;

use axum::{
    extract::{Path as AxumPath, Query, State},
    response::sse::{Event, KeepAlive, Sse},
};
use futures_util::stream::Stream;
use serde::Deserialize;

use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    #[serde(default)]
    pub offset: u64,
}

pub async fn stream_session_events(
    State(state): State<AppState>,
    AxumPath(session_id): AxumPath<String>,
    Query(query): Query<EventsQuery>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let initial_offset = query.offset;
    let workspace = state.workspace.clone();
    let stream = async_stream_events(workspace, session_id, initial_offset);
    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}

fn async_stream_events(
    workspace: Option<crate::queries::WorkspaceReader>,
    session_id: String,
    start_offset: u64,
) -> impl Stream<Item = Result<Event, Infallible>> {
    futures_util::stream::unfold(
        (workspace, session_id, start_offset, 0u32),
        |(ws, sid, offset, idle_ticks)| async move {
            if let Some(reader) = &ws
                && let Some((lines, next_offset)) = reader.read_event_lines(&sid, offset)
                && !lines.is_empty()
            {
                let payload = lines.join("\n");
                let event = Event::default()
                    .id(next_offset.to_string())
                    .event("audit")
                    .data(payload);
                return Some((Ok(event), (ws, sid, next_offset, 0)));
            }
            // 短轮询等待新事件；若无新数据则定期发送轻量心跳帧避免阻塞。
            tokio::time::sleep(Duration::from_millis(500)).await;
            if idle_ticks >= 30 {
                return Some((
                    Ok(Event::default().event("heartbeat").data("{}")),
                    (ws, sid, offset, 0),
                ));
            }
            Some((
                Ok(Event::default().comment("tick")),
                (ws, sid, offset, idle_ticks + 1),
            ))
        },
    )
}
