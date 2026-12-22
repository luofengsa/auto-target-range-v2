// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 单一随包知识库 `resources/knowledge.db`：
//! - `experience_insights`：586 条完整经验
//! - `experience_fts`：预建 SQLite FTS5 全文索引与自动同步触发器
//! - `skills`：298 条去重安全/AI/AWDP/自定义技能
//!
//! 首次启动时直接复制（优先读取可执行文件同级 `resources/knowledge.db`，缺失则回退编译期内嵌副本），
//! 绝不覆盖用户本地修改或删除。

use std::path::Path;

use rusqlite::Connection;

use crate::settings::SettingsStore;

const BUNDLED_KNOWLEDGE_DB: &[u8] = include_bytes!("../../../resources/knowledge.db");

/// 若 `workspace/knowledge.db` 尚不存在，则从随包 `resources/knowledge.db` 初始化。
fn ensure_knowledge_db_file(ws: &Path) -> std::path::PathBuf {
    let _ = std::fs::create_dir_all(ws);
    let target = ws.join("knowledge.db");
    if !target.is_file() {
        let external = std::env::current_exe().ok().and_then(|exe| {
            exe.parent()
                .map(|d| d.join("resources").join("knowledge.db"))
        });
        if let Some(src) = external.filter(|p| p.is_file()) {
            let _ = std::fs::copy(&src, &target);
        } else {
            let _ = crate::db::write_atomic(&target, BUNDLED_KNOWLEDGE_DB);
        }
    }
    target
}

/// 启动时幂等初始化单一 `knowledge.db` 并同步技能至加密 `settings` 表（仅在为空时执行一次）。
pub fn ensure_seeded(settings: Option<&SettingsStore>, workspace_root: Option<&Path>) {
    let Some(ws) = workspace_root else {
        return;
    };
    let db_path = ensure_knowledge_db_file(ws);
    let Ok(conn) = Connection::open(&db_path) else {
        return;
    };
    crate::db::configure_sqlite(&conn);
    let _ = crate::queries::ensure_experience_fts(&conn);

    if let Some(store) = settings
        && store.list("skill").is_ok_and(|rows| rows.is_empty())
        && let Ok(mut stmt) = conn.prepare(
            "SELECT skill_id, domain, description, body, source, enabled FROM skills ORDER BY skill_id",
        )
        && let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1).unwrap_or_default(),
                r.get::<_, String>(2).unwrap_or_default(),
                r.get::<_, String>(3).unwrap_or_default(),
                r.get::<_, String>(4).unwrap_or_else(|_| "builtin".to_owned()),
                r.get::<_, i64>(5).unwrap_or(1) != 0,
            ))
        })
    {
        for (skill_id, domain, description, body, source, enabled) in rows.flatten() {
            let value = serde_json::json!({
                "skill_id": skill_id,
                "name": skill_id,
                "domain": domain,
                "description": description,
                "body": body,
                "source": source,
                "enabled": enabled,
            });
            let _ = store.save("skill", &skill_id, &value, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_knowledge_db_has_experiences_fts_and_skills() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-seed-db");
        let _ = std::fs::remove_dir_all(&dir);
        ensure_seeded(None, Some(&dir));

        let conn = Connection::open(dir.join("knowledge.db")).unwrap();
        let exp: i64 = conn
            .query_row("SELECT COUNT(*) FROM experience_insights", [], |r| r.get(0))
            .unwrap();
        let fts: i64 = conn
            .query_row("SELECT COUNT(*) FROM experience_fts", [], |r| r.get(0))
            .unwrap();
        let skills: i64 = conn
            .query_row("SELECT COUNT(*) FROM skills", [], |r| r.get(0))
            .unwrap();
        assert_eq!(exp, 586);
        assert_eq!(fts, 586);
        assert!(skills >= 290, "expected >= 290 skills, got {skills}");

        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
