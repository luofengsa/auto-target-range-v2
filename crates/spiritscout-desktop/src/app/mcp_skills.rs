// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! MCP 服务与 Skill 管理（列表加载、启停、删除、查看/编辑弹窗与导出）。

use std::rc::Rc;

use gpui_kit::{AppContext as _, Context, Window};
use serde_json::Value;
use spiritscout_api::ApiError;

use crate::nav::Section;
use crate::pages;

use super::{AppView, Phase};

static SKILLS_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static OPEN_MCP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static OPEN_SKILL_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl AppView {
    /// 自动翻页拉取全部 Skill（支持关键词过滤）。
    pub fn load_skills(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let query = self
            .mcp_skills
            .read(cx)
            .skill_query
            .read(cx)
            .value()
            .to_string();
        let seq = SKILLS_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        self.pages.entry(Section::Skills).or_default().loading = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.list_skills_all(&query) })
                .await;
            this.update(cx, |view, cx| {
                // 丢弃快速检索或刷新产生的过期响应，避免旧结果覆盖新列表。
                if SKILLS_SEQ.load(std::sync::atomic::Ordering::SeqCst) != seq {
                    return;
                }
                let page = view.pages.entry(Section::Skills).or_default();
                page.loading = false;
                match result {
                    Ok(items) => {
                        page.rows = Rc::new(pages::rows_from_slice(&items));
                        page.error = None;
                    }
                    Err(ApiError::Unauthorized) => view.phase = Phase::Login,
                    Err(err) => page.error = Some(err.to_string().into()),
                }
                view.skills_view.update(cx, |_, cx| cx.notify());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn open_mcp_creator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let template = serde_json::json!({
            "transport": "stdio",
            "command": "",
            "args": [],
            "enabled": true
        });
        let (name_input, editor) = self.mcp_skills.update(cx, |ms, cx| {
            ms.editing_mcp = Some((String::new(), 0));
            cx.notify();
            (ms.mcp_name_input.clone(), ms.mcp_editor.clone())
        });
        name_input.update(cx, |s, cx| s.set_value("", window, cx));
        editor.update(cx, |s, cx| {
            s.set_value(
                serde_json::to_string_pretty(&template).unwrap_or_default(),
                window,
                cx,
            )
        });
        cx.notify();
    }

    pub fn open_mcp_editor(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let seq = OPEN_MCP_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        self.set_toast(format!("正在读取 MCP {name} 配置…"), cx);
        cx.spawn_in(window, async move |this, cx| {
            let target = name.clone();
            let result = cx
                .background_spawn(async move { client.mcp_config(&target) })
                .await;
            this.update_in(cx, |view, window, cx| {
                // 丢弃已切换或已关闭弹窗的过期响应。
                if OPEN_MCP_SEQ.load(std::sync::atomic::Ordering::SeqCst) != seq {
                    return;
                }
                match result {
                    Ok(detail) => {
                        let version = detail.get("version").and_then(Value::as_i64).unwrap_or(0);
                        let (name_input, editor) = view.mcp_skills.update(cx, |ms, cx| {
                            ms.editing_mcp = Some((name.clone(), version));
                            cx.notify();
                            (ms.mcp_name_input.clone(), ms.mcp_editor.clone())
                        });
                        name_input.update(cx, |s, cx| s.set_value(name, window, cx));
                        editor.update(cx, |s, cx| {
                            s.set_value(
                                serde_json::to_string_pretty(&detail).unwrap_or_default(),
                                window,
                                cx,
                            )
                        });
                    }
                    Err(err) => view.set_toast(format!("读取 MCP 配置失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn close_mcp_editor(&mut self, cx: &mut Context<Self>) {
        OPEN_MCP_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.mcp_skills.update(cx, |ms, cx| {
            ms.editing_mcp = None;
            cx.notify();
        });
        cx.notify();
    }

    pub fn save_mcp_editor(&mut self, cx: &mut Context<Self>) {
        let editing_mcp = self.mcp_skills.read(cx).editing_mcp.clone();
        let (Some(client), Some((orig_name, version))) = (self.client.clone(), editing_mcp) else {
            return;
        };
        let typed_name = self
            .mcp_skills
            .read(cx)
            .mcp_name_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let name = if typed_name.is_empty() {
            orig_name
        } else {
            typed_name
        };
        if name.is_empty() {
            self.set_toast("请填写 MCP 服务名称", cx);
            cx.notify();
            return;
        }
        let raw = self
            .mcp_skills
            .read(cx)
            .mcp_editor
            .read(cx)
            .value()
            .to_string();
        let parsed: Value = match serde_json::from_str::<Value>(&raw) {
            Ok(v) if v.is_object() => v,
            Ok(_) => {
                self.set_toast("MCP 配置必须是 JSON 对象", cx);
                cx.notify();
                return;
            }
            Err(err) => {
                self.set_toast(format!("JSON 解析失败：{err}"), cx);
                cx.notify();
                return;
            }
        };
        cx.spawn(async move |this, cx| {
            let target = name.clone();
            let result = cx
                .background_spawn(async move { client.save_mcp_config(&target, version, &parsed) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.mcp_skills.update(cx, |ms, cx| {
                            ms.editing_mcp = None;
                            cx.notify();
                        });
                        view.load_page(Section::Mcp, cx);
                        view.set_toast(format!("MCP {name} 已保存"), cx);
                    }
                    Err(err) => view.set_toast(format!("保存 MCP 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_mcp(
        &mut self,
        name: String,
        version: i64,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.save_mcp_enabled(&name, version, enabled) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Mcp, cx);
                        view.set_toast(
                            if enabled {
                                "MCP 已启用"
                            } else {
                                "MCP 已停用"
                            },
                            cx,
                        );
                    }
                    Err(err) => view.set_toast(format!("操作失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn delete_mcp(&mut self, name: String, version: i64, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_mcp(&name, version) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Mcp, cx);
                        view.set_toast("MCP 已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除 MCP 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_skill(
        &mut self,
        skill_id: String,
        version: i64,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { client.save_skill_enabled(&skill_id, version, enabled) },
                )
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_skills(cx);
                        view.set_toast(
                            if enabled {
                                "Skill 已启用"
                            } else {
                                "Skill 已停用"
                            },
                            cx,
                        );
                    }
                    Err(err) => view.set_toast(format!("操作失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn delete_skill(&mut self, skill_id: String, version: i64, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_skill(&skill_id, version) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_skills(cx);
                        view.set_toast("Skill 已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除 Skill 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn open_skill_viewer(
        &mut self,
        skill_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_skill_modal(skill_id, true, window, cx);
    }

    pub fn open_skill_editor(
        &mut self,
        skill_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_skill_modal(skill_id, false, window, cx);
    }

    pub fn toggle_skill_preview_mode(&mut self, cx: &mut Context<Self>) {
        self.mcp_skills.update(cx, |ms, cx| {
            ms.skill_preview_mode = !ms.skill_preview_mode;
            cx.notify();
        });
        cx.notify();
    }

    pub fn set_skill_grid_mode(&mut self, grid: bool, cx: &mut Context<Self>) {
        self.mcp_skills.update(cx, |ms, cx| {
            ms.skill_grid_mode = grid;
            cx.notify();
        });
    }

    fn open_skill_modal(
        &mut self,
        skill_id: String,
        preview_mode: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let seq = OPEN_SKILL_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        self.set_toast("正在读取 Skill 内容…", cx);
        cx.spawn_in(window, async move |this, cx| {
            let target = skill_id.clone();
            let result = cx
                .background_spawn(async move { client.skill_detail(&target) })
                .await;
            this.update_in(cx, |view, window, cx| {
                if OPEN_SKILL_SEQ.load(std::sync::atomic::Ordering::SeqCst) != seq {
                    return;
                }
                match result {
                    Ok(detail) => {
                        let version = detail.get("version").and_then(Value::as_i64).unwrap_or(0);
                        let (path, content) = detail
                            .get("files")
                            .and_then(Value::as_object)
                            .and_then(|files| {
                                files
                                    .get("SKILL.md")
                                    .and_then(Value::as_str)
                                    .map(|body| ("SKILL.md".to_owned(), body.to_owned()))
                                    .or_else(|| {
                                        files.iter().next().and_then(|(k, v)| {
                                            Some((k.clone(), v.as_str()?.to_owned()))
                                        })
                                    })
                            })
                            .unwrap_or_else(|| {
                                let body = detail
                                    .get("body")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned();
                                ("SKILL.md".to_owned(), body)
                            });
                        let editor = view.mcp_skills.update(cx, |ms, cx| {
                            ms.skill_preview_mode = preview_mode;
                            ms.editing_skill = Some((skill_id, version, path));
                            cx.notify();
                            ms.skill_editor.clone()
                        });
                        editor.update(cx, |s, cx| s.set_value(content, window, cx));
                    }
                    Err(err) => view.set_toast(format!("读取 Skill 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn close_skill_editor(&mut self, cx: &mut Context<Self>) {
        OPEN_SKILL_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.mcp_skills.update(cx, |ms, cx| {
            ms.editing_skill = None;
            cx.notify();
        });
        cx.notify();
    }

    pub fn save_skill_editor(&mut self, cx: &mut Context<Self>) {
        let editing_skill = self.mcp_skills.read(cx).editing_skill.clone();
        let (Some(client), Some((skill_id, version, path))) = (self.client.clone(), editing_skill)
        else {
            return;
        };
        let content = self
            .mcp_skills
            .read(cx)
            .skill_editor
            .read(cx)
            .value()
            .to_string();
        cx.spawn(async move |this, cx| {
            let sid = skill_id.clone();
            let p = path.clone();
            let result = cx
                .background_spawn(
                    async move { client.save_skill_file(&sid, version, &p, &content) },
                )
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(saved) => {
                        let next_ver = saved
                            .get("version")
                            .and_then(Value::as_i64)
                            .unwrap_or(version + 1);
                        view.mcp_skills.update(cx, |ms, cx| {
                            ms.editing_skill = Some((skill_id, next_ver, path));
                            cx.notify();
                        });
                        view.load_skills(cx);
                        view.set_toast("Skill 文件已保存", cx);
                    }
                    Err(err) => view.set_toast(format!("保存失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn export_skill(&mut self, skill_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let sid = skill_id.clone();
            let result = cx
                .background_spawn(async move {
                    let bytes = client.export_skill_zip(&sid)?;
                    let dir = crate::paths::resources_dir().join("exports");
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| ApiError::Transport(e.to_string()))?;
                    let target = dir.join(format!("{}.zip", super::safe_export_filename(&sid)));
                    std::fs::write(&target, bytes)
                        .map_err(|e| ApiError::Transport(e.to_string()))?;
                    Ok::<String, ApiError>(target.display().to_string())
                })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(path) => view.set_toast(format!("已导出 Skill：{path}"), cx),
                    Err(err) => view.set_toast(format!("导出失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
