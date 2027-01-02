// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 经验提炼：FTS5 检索、详情查看、相似合并候选检测/预览/执行与撤销。

use std::rc::Rc;

use gpui_kit::{AppContext as _, Context, Window};
use serde_json::Value;

use crate::nav::Section;
use crate::pages::{self, Row};

use super::AppView;

impl AppView {
    pub fn delete_experience(&mut self, insight_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_experience(&insight_id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Experience, cx);
                        view.set_toast("经验已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除经验失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn set_experience_grid_mode(&mut self, grid: bool, cx: &mut Context<Self>) {
        self.experience.update(cx, |exp, cx| {
            exp.grid_mode = grid;
            cx.notify();
        });
    }

    pub fn clear_experience_merge_candidates(&mut self, cx: &mut Context<Self>) {
        self.experience.update(cx, |exp, cx| {
            exp.merge_candidates_ids.clear();
            exp.merge_candidate_groups = 0;
            exp.merge_preview_token = None;
            exp.merge_preview_text = None;
            cx.notify();
        });
        self.set_toast("已退出相似候选模式", cx);
        cx.notify();
    }

    pub fn open_experience_viewer(&mut self, row: Row, cx: &mut Context<Self>) {
        self.experience.update(cx, |exp, cx| {
            exp.viewing = Some(row);
            cx.notify();
        });
        cx.notify();
    }

    pub fn close_experience_viewer(&mut self, cx: &mut Context<Self>) {
        self.experience.update(cx, |exp, cx| {
            exp.viewing = None;
            cx.notify();
        });
        cx.notify();
    }

    pub fn dismiss_experience_merge_preview(&mut self, cx: &mut Context<Self>) {
        self.experience.update(cx, |exp, cx| {
            exp.merge_preview_token = None;
            exp.merge_preview_text = None;
            cx.notify();
        });
        cx.notify();
    }

    pub fn restore_experience_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let merged_id = self
            .experience
            .read(cx)
            .merge_restore_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if merged_id.is_empty() {
            self.set_toast("请填写要撤销的合并记录 ID", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.experience_merge_restore(&merged_id) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let input = view.experience.read(cx).merge_restore_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_page(Section::Experience, cx);
                        view.set_toast("已撤销经验合并", cx);
                    }
                    Err(err) => view.set_toast(format!("撤销失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 使用后端 SQLite FTS5 搜索经验记录。
    pub fn search_experience(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let seq = super::EXPERIENCE_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let query = self
            .experience
            .read(cx)
            .search_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if let Some(page) = self.pages.get_mut(&Section::Experience) {
            page.loading = true;
            page.error = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.search_experience(&query) })
                .await;
            this.update(cx, |view, cx| {
                // 丢弃过期检索响应，防止慢检索覆盖新列表或新检索结果。
                if super::EXPERIENCE_SEQ.load(std::sync::atomic::Ordering::SeqCst) != seq {
                    return;
                }
                let toast = {
                    let page = view.pages.entry(Section::Experience).or_default();
                    page.loading = false;
                    match result {
                        Ok(value) => {
                            page.rows = Rc::new(pages::rows_from(&value));
                            page.error = None;
                            format!("检索完成，共 {} 条", page.rows.len())
                        }
                        Err(err) => {
                            page.error = Some(err.to_string().into());
                            format!("经验检索失败：{err}")
                        }
                    }
                };
                view.experience_view.update(cx, |_, cx| cx.notify());
                view.set_toast(toast, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 清空经验搜索词并恢复全部列表。
    pub fn clear_experience_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.experience.read(cx).search_input.clone();
        input.update(cx, |s, cx| s.set_value("", window, cx));
        self.load_page(Section::Experience, cx);
    }

    pub fn check_experience_merge_candidates(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.experience_merge_candidates() })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        let groups = value
                            .get("groups")
                            .or_else(|| value.get("candidates"))
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let count = groups.len();
                        let first_ids = groups
                            .first()
                            .and_then(|g| g.get("insight_ids").or_else(|| g.get("ids")))
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        view.experience.update(cx, |exp, cx| {
                            exp.merge_candidates_ids = first_ids;
                            exp.merge_candidate_groups = count;
                            exp.merge_preview_token = None;
                            exp.merge_preview_text = if count > 0 {
                                Some(
                                    format!("发现 {count} 组相似候选，可点击「预览首组合并」")
                                        .into(),
                                )
                            } else {
                                Some("未检测到可合并的相似经验".into())
                            };
                            cx.notify();
                        });
                        view.set_toast(format!("检测到 {count} 组相似经验候选"), cx);
                    }
                    Err(err) => view.set_toast(format!("查询合并候选失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn preview_experience_merge(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let ids = self.experience.read(cx).merge_candidates_ids.clone();
        if ids.len() < 2 {
            self.set_toast("当前没有可预览的候选组", cx);
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.experience_merge_preview(&ids) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        let token = value
                            .get("token")
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                        let mut lines: Vec<String> = Vec::new();
                        if let Some(records) = value.get("records").and_then(Value::as_array) {
                            lines.push(format!("待合并 {} 条记录：", records.len()));
                            for (i, rec) in records.iter().enumerate() {
                                let id =
                                    rec.get("insight_id").and_then(Value::as_str).unwrap_or("—");
                                let text = rec
                                    .get("insight")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .trim();
                                lines.push(format!("{}. [{}] {}", i + 1, id, text));
                            }
                        }
                        if let Some(merged) = value.get("merged_insight").and_then(Value::as_str) {
                            lines.push(String::new());
                            lines.push(format!("合并后内容：\n{}", merged.trim()));
                        }
                        let summary = if lines.is_empty() {
                            "已生成合并预览，可点击「确认合并」执行。".to_owned()
                        } else {
                            lines.join("\n")
                        };
                        view.experience.update(cx, |exp, cx| {
                            exp.merge_preview_token = token;
                            exp.merge_preview_text = Some(summary.into());
                            cx.notify();
                        });
                        view.set_toast("已生成合并预览", cx);
                    }
                    Err(err) => view.set_toast(format!("预览失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn apply_experience_merge(&mut self, cx: &mut Context<Self>) {
        let token = self.experience.read(cx).merge_preview_token.clone();
        let (Some(client), Some(token)) = (self.client.clone(), token) else {
            self.set_toast("请先生成合并预览", cx);
            cx.notify();
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.experience_merge_apply(&token) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.experience.update(cx, |exp, cx| {
                            exp.merge_preview_token = None;
                            exp.merge_preview_text = None;
                            exp.merge_candidates_ids.clear();
                            exp.merge_candidate_groups = 0;
                            cx.notify();
                        });
                        view.load_page(Section::Experience, cx);
                        view.set_toast("经验合并已执行", cx);
                    }
                    Err(err) => view.set_toast(format!("合并失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
