// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 后端 JSON 模型。字段缺失时取默认值（与 Kotlin `objectOrEmpty()` 的容错一致），
//! 后端新增字段不会让桌面端解析失败。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Health {
    pub status: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SessionList {
    #[serde(default)]
    pub sessions: Vec<SessionItem>,
}

/// 会话摘要，对应 Kotlin `SessionItem.fromJson`。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SessionItem {
    pub session_id: String,
    pub title: String,
    pub target: String,
    pub mode: String,
    pub status: String,
    pub phase: String,
    pub model: String,
    pub tokens: i64,
    pub cost_usd: f64,
    pub rounds: i64,
    pub created_at: f64,
    pub paused: bool,
    pub project_id: String,
    pub execution_style: String,
}

impl SessionItem {
    /// 列表展示标题：标题 → 目标 → 「未命名任务」，与 Kotlin 版一致。
    pub fn display_title(&self) -> &str {
        [self.title.as_str(), self.target.as_str()]
            .into_iter()
            .find(|value| !value.trim().is_empty())
            .unwrap_or("未命名任务")
    }

    /// 终态会话不再需要保持事件流。
    pub fn is_terminal(&self) -> bool {
        matches!(
            self.status.as_str(),
            "completed" | "stopped" | "failed" | "interrupted"
        )
    }
}

/// 待审批高风险动作（`GET /api/sessions/{id}` 的 `pending_approvals` 元素）。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PendingApproval {
    pub approval_id: String,
    pub id: String,
    pub action: String,
    pub purpose: String,
    pub detail: String,
}

impl PendingApproval {
    pub fn key(&self) -> &str {
        if !self.approval_id.is_empty() {
            &self.approval_id
        } else {
            &self.id
        }
    }

    pub fn summary(&self) -> &str {
        if !self.purpose.is_empty() {
            &self.purpose
        } else {
            &self.detail
        }
    }
}

/// 待回答提问（`GET /api/sessions/{id}` 的 `pending_questions` 元素）。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PendingQuestion {
    pub question_id: String,
    pub id: String,
    pub agent: String,
    pub question: String,
    pub options: Vec<String>,
    pub multiple: bool,
    pub secret: bool,
}

impl PendingQuestion {
    pub fn key(&self) -> &str {
        if !self.question_id.is_empty() {
            &self.question_id
        } else {
            &self.id
        }
    }
}

/// 新建任务请求体（严格对齐后端 `SessionCreatePayload` 的 `extra="forbid"`）。
#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateSessionRequest {
    pub mode: String,
    pub title: String,
    pub target: String,
    pub mission: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub project_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub excluded_assets: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ctf_type_hints: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget_tokens: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rps: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_llm: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub generate_wp: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub accept_rule_conflicts: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerates_missing_and_extra_fields() {
        let list: SessionList = serde_json::from_str(
            r#"{"sessions":[{"session_id":"s1","status":"running","unknown":1}],"total":1}"#,
        )
        .unwrap();
        assert_eq!(list.sessions.len(), 1);
        let item = &list.sessions[0];
        assert_eq!(item.session_id, "s1");
        assert_eq!(item.display_title(), "未命名任务");
        assert!(!item.is_terminal());
    }

    #[test]
    fn title_falls_back_to_target() {
        let item = SessionItem {
            target: "http://demo".into(),
            ..Default::default()
        };
        assert_eq!(item.display_title(), "http://demo");
    }

    #[test]
    fn terminal_states_match_kotlin() {
        for status in ["completed", "stopped", "failed", "interrupted"] {
            let item = SessionItem {
                status: status.into(),
                ..Default::default()
            };
            assert!(item.is_terminal(), "{status}");
        }
    }
}
