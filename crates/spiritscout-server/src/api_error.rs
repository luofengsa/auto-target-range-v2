// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 统一接口错误脱敏与防软链路径边界校验。
//!
//! - 对外 HTTP 500 统一隐藏内部 SQLite / 文件系统路径细节，仅返回脱敏中文提示与稳定错误码；
//! - 工作区会话与资源子路径经 `canonicalize` 锚定根目录，阻断 `..` 与符号链接逃逸。

use std::path::{Component, Path, PathBuf};

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

/// 记录服务端完整错误详情并返回对客户端脱敏的 500 JSON 响应。
pub fn internal_error(context: &str, err: impl std::fmt::Display) -> Response {
    eprintln!("[spiritscout-server] {context}失败: {err}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({
            "code": "internal_error",
            "detail": format!("{context}失败，请查看服务端日志"),
        })),
    )
        .into_response()
}

/// 净化导出文件名片段，仅保留 ASCII 字母数字、`-`、`_`、`.` 并去除首尾点号。
pub fn sanitize_filename_segment(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// 校验 `candidate` 经 `canonicalize` 解析后严格位于 `root` 目录之内（防路径穿越与符号链接逃逸）。
///
/// 当目标路径尚未创建时，向上查找最深已存在祖先并做 `canonicalize`，
/// 同时要求尚未创建的尾部路径仅由普通路径段（`Component::Normal`）组成。
pub fn ensure_within_root(root: &Path, candidate: &Path) -> Result<PathBuf, &'static str> {
    let canon_root = std::fs::canonicalize(root).map_err(|_| "根目录不可访问")?;
    let resolved = if candidate.exists() {
        std::fs::canonicalize(candidate).map_err(|_| "目标路径不可访问")?
    } else {
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        let mut cursor = candidate;
        while !cursor.exists() {
            let Some(name) = cursor.file_name() else {
                return Err("目标路径无效");
            };
            let s = name.to_string_lossy();
            if s == "." || s == ".." {
                return Err("目标路径不允许包含相对跳转");
            }
            tail.push(name.to_os_string());
            let Some(parent) = cursor.parent() else {
                return Err("目标路径超出根目录边界");
            };
            cursor = parent;
        }
        let mut base = std::fs::canonicalize(cursor).map_err(|_| "目标父目录不可访问")?;
        for seg in tail.into_iter().rev() {
            let p = Path::new(&seg);
            if p.components().count() != 1
                || !matches!(p.components().next(), Some(Component::Normal(_)))
            {
                return Err("目标路径包含非法段");
            }
            base.push(seg);
        }
        base
    };

    if resolved.starts_with(&canon_root) {
        Ok(resolved)
    } else {
        Err("目标路径超出允许根目录范围")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_within_root_accepts_inner_and_rejects_escape() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-api-error-root");
        let _ = std::fs::remove_dir_all(&root);
        let child = root.join("sessions").join("sess_1");
        std::fs::create_dir_all(&child).unwrap();

        assert!(ensure_within_root(&root, &child).is_ok());
        assert!(ensure_within_root(&root, &child.join("new_report.md")).is_ok());
        assert!(ensure_within_root(&root, &root.join("..").join("Cargo.toml")).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn internal_error_hides_raw_filesystem_details() {
        let resp = internal_error("写入会话", r"C:\secret\path\sqlite locked");
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let bytes = axum::body::to_bytes(resp.into_body(), 4096).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("internal_error"));
        assert!(text.contains("写入会话失败"));
        assert!(!text.contains(r"C:\secret\path"));
        assert!(!text.contains("sqlite locked"));
    }

    #[test]
    fn sanitize_filename_segment_strips_unsafe_chars() {
        assert_eq!(sanitize_filename_segment("../a b/c", "rep"), "_a_b_c");
        assert_eq!(sanitize_filename_segment("...", "rep"), "rep");
    }
}
