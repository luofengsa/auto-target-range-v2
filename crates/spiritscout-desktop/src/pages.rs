// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 通用资源页的数据整理：把后端各种列表接口的 JSON 统一成「ID / 标题 / 副标题 / 标签」行。
//!
//! 精确覆盖各后端路由的真实字段名（`project_id`、`insight_id`、`key`、`insight` 等），
//! 避免删除、测试连通性等操作误传显示名称或序号。

use serde_json::Value;

/// 列表中的一行。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub tags: Vec<String>,
    /// 资源版本（MCP / Skill 等写操作需传 `expected_version`）。
    pub version: Option<i64>,
    /// 启停状态（若后端对象包含布尔 `enabled` 字段）。
    pub enabled: Option<bool>,
}

/// 按优先级挑稳定 ID（供删除/测试/编辑使用）。
const ID_KEYS: [&str; 10] = [
    "project_id",
    "insight_id",
    "skill_id",
    "schedule_id",
    "proxy_id",
    "account_id",
    "session_id",
    "key",
    "id",
    "name",
];

/// 按优先级挑标题。
const TITLE_KEYS: [&str; 11] = [
    "title",
    "name",
    "label",
    "display_name",
    "model",
    "insight",
    "target",
    "host",
    "url",
    "id",
    "key",
];

/// 按优先级挑副标题。
const SUBTITLE_KEYS: [&str; 9] = [
    "description",
    "context",
    "summary",
    "detail",
    "note",
    "path",
    "endpoint",
    "base_url",
    "type",
];

/// 作为标签展示的字段。
const TAG_KEYS: [&str; 9] = [
    "status", "mode", "kind", "category", "provider", "enabled", "state", "severity", "scope",
];

/// 后端各列表接口的主数组字段名（按优先顺序，防止误选中 `history` 或 `agents.models` 等附属数组）。
const LIST_KEYS: [&str; 18] = [
    "roster",
    "projects",
    "models",
    "skills",
    "sessions",
    "items",
    "servers",
    "mcp",
    "proxies",
    "accounts",
    "schedules",
    "agents",
    "assets",
    "providers",
    "vulnerabilities",
    "flags",
    "deliverables",
    "tasks",
];

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(if *flag { "是" } else { "否" }.to_owned()),
        _ => None,
    }
}

fn first_text(object: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| object.get(*key).and_then(scalar))
}

fn char_limit(text: String, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text;
    }
    let mut cut: String = text.chars().take(limit).collect();
    cut.push('…');
    cut
}

/// 找出响应里的主列表：根数组，或按 `LIST_KEYS` 优先级匹配的对象字段，
/// 最后才退回到第一个非空数组。
pub fn find_items(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(items) => items.iter().collect(),
        Value::Object(object) => {
            for key in LIST_KEYS {
                if let Some(Value::Array(items)) = object.get(key) {
                    return items.iter().collect();
                }
            }
            object
                .values()
                .find_map(|v| match v {
                    Value::Array(items) if !items.is_empty() => Some(items.iter().collect()),
                    _ => None,
                })
                .unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

pub fn row_from(value: &Value, index: usize) -> Row {
    let Some(object) = value.as_object() else {
        let text = scalar(value).unwrap_or_default();
        return Row {
            id: index.to_string(),
            title: char_limit(text, 120),
            ..Row::default()
        };
    };
    let id = first_text(object, &ID_KEYS).unwrap_or_else(|| index.to_string());
    let title = first_text(object, &TITLE_KEYS).unwrap_or_else(|| format!("#{}", index + 1));
    let subtitle = first_text(object, &SUBTITLE_KEYS)
        .filter(|s| *s != title)
        .unwrap_or_default();
    let tags = TAG_KEYS
        .iter()
        .filter_map(|key| {
            object
                .get(*key)
                .and_then(scalar)
                .map(|v| format!("{key}: {v}"))
        })
        .take(4)
        .collect();
    let version = object.get("version").and_then(Value::as_i64);
    let enabled = object.get("enabled").and_then(Value::as_bool);
    Row {
        id,
        title: char_limit(title, 120),
        subtitle: char_limit(subtitle, 200),
        tags,
        version,
        enabled,
    }
}

pub fn rows_from(value: &Value) -> Vec<Row> {
    find_items(value)
        .into_iter()
        .enumerate()
        .map(|(i, v)| row_from(v, i))
        .collect()
}

pub fn rows_from_slice(items: &[Value]) -> Vec<Row> {
    items
        .iter()
        .enumerate()
        .map(|(i, v)| row_from(v, i))
        .collect()
}

/// 把 `{"a": 1, "b": {"c": 2}}` 展平成「键: 值」列表，供仪表盘、设置等键值页使用。
pub fn flatten(value: &Value, prefix: &str, out: &mut Vec<(String, String)>) {
    match value {
        Value::Object(object) => {
            for (key, inner) in object {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(inner, &path, out);
            }
        }
        Value::Array(items) => out.push((prefix.to_owned(), format!("{} 项", items.len()))),
        other => {
            if let Some(text) = scalar(other) {
                out.push((prefix.to_owned(), text));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn projects_use_project_id() {
        let rows = rows_from(&json!({
            "projects": [{"project_id": "proj-abc", "name": "Demo", "description": "desc"}]
        }));
        assert_eq!(rows[0].id, "proj-abc");
        assert_eq!(rows[0].title, "Demo");
        assert_eq!(rows[0].subtitle, "desc");
    }

    #[test]
    fn experience_prefers_items_over_history_and_uses_insight_id() {
        let rows = rows_from(&json!({
            "history": [{"session_id": "s1", "title": "ignored"}],
            "items": [{"insight_id": "ins-1", "insight": "SQLi 绕过要点", "context": "MySQL"}]
        }));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "ins-1");
        assert_eq!(rows[0].title, "SQLi 绕过要点");
        assert_eq!(rows[0].subtitle, "MySQL");
    }

    #[test]
    fn experience_empty_items_does_not_fall_back_to_history() {
        let rows = rows_from(&json!({
            "history": [{"session_id": "s1", "title": "distill fail"}],
            "items": []
        }));
        assert!(rows.is_empty());
    }

    #[test]
    fn models_use_key_over_display_name() {
        let rows = rows_from(&json!({
            "models": [{"key": "openai/gpt-4o", "model": "gpt-4o", "display_name": "GPT 4o", "provider": "openai", "enabled": true}]
        }));
        assert_eq!(rows[0].id, "openai/gpt-4o");
        assert_eq!(rows[0].title, "GPT 4o");
        assert!(rows[0].tags.contains(&"enabled: 是".to_owned()));
    }

    #[test]
    fn flatten_nested_objects() {
        let mut out = Vec::new();
        flatten(
            &json!({"system": {"cpu_percent": 12.5}, "items": [1, 2]}),
            "",
            &mut out,
        );
        assert!(out.contains(&("system.cpu_percent".to_owned(), "12.5".to_owned())));
        assert!(out.contains(&("items".to_owned(), "2 项".to_owned())));
    }
}
