// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 新建任务、会话生命周期、任务工作区多标签页、事件流与审批/提问裁决。

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, Window, px, size};
use spiritscout_api::{ApiError, CreateSessionRequest, SessionItem};

use crate::nav::Section;
use crate::pages;
use crate::stream::{self, StreamMessage};

use super::{
    AppView, MAX_BATCH, Phase, ROW_HEIGHT, WorkspaceSummary, WorkspaceTab, action_label,
    extract_report_text, parse_workspace_summary,
};

impl AppView {
    pub fn rename_selected_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let title = self
            .workspace_state
            .read(cx)
            .rename_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if title.is_empty() {
            self.set_toast("请先输入新标题", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let sid = id.clone();
            let next_title = title.clone();
            let result = cx
                .background_spawn(async move { client.rename_session(&sid, &next_title) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        if let Some(session) = view.sessions.iter_mut().find(|s| s.session_id == id)
                        {
                            session.title = title;
                        }
                        let input = view.workspace_state.read(cx).rename_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.set_toast("会话已重命名", cx);
                    }
                    Err(err) => view.set_toast(format!("重命名失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn set_selected_session_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let model = self
            .workspace_state
            .read(cx)
            .session_model_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let sid = id.clone();
            let target = model.clone();
            let result = cx
                .background_spawn(async move { client.set_session_model(&sid, &target) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        if let Some(session) = view.sessions.iter_mut().find(|s| s.session_id == id)
                        {
                            session.model = model;
                        }
                        let input = view.workspace_state.read(cx).session_model_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.set_toast("会话模型已更新", cx);
                    }
                    Err(err) => view.set_toast(format!("切换模型失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn stop_background_task(&mut self, job_id: String, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.stop_background_task(&id, &job_id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_workspace_tab(WorkspaceTab::Background, cx);
                        view.set_toast("已请求停止后台任务", cx);
                    }
                    Err(err) => view.set_toast(format!("停止失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------------ 新建任务

    pub fn open_new_task(&mut self, cx: &mut Context<Self>) {
        self.new_task.update(cx, |nt, cx| {
            nt.open = true;
            nt.error = None;
            cx.notify();
        });
        cx.notify();
    }

    pub fn close_new_task(&mut self, cx: &mut Context<Self>) {
        self.new_task.update(cx, |nt, cx| {
            nt.open = false;
            nt.error = None;
            cx.notify();
        });
        cx.notify();
    }

    pub fn set_new_task_mode(&mut self, mode: &'static str, cx: &mut Context<Self>) {
        self.new_task.update(cx, |nt, cx| {
            nt.mode = mode.to_owned();
            cx.notify();
        });
        cx.notify();
    }

    pub fn toggle_new_task_no_llm(&mut self, cx: &mut Context<Self>) {
        self.new_task.update(cx, |nt, cx| {
            nt.no_llm = !nt.no_llm;
            cx.notify();
        });
        cx.notify();
    }

    pub fn toggle_new_task_generate_wp(&mut self, cx: &mut Context<Self>) {
        self.new_task.update(cx, |nt, cx| {
            nt.generate_wp = !nt.generate_wp;
            cx.notify();
        });
        cx.notify();
    }

    pub fn toggle_question_choice(&mut self, qid: String, idx: i64, cx: &mut Context<Self>) {
        self.workspace_state.update(cx, |ws, cx| {
            let entry = ws.question_choices.entry(qid).or_default();
            if let Some(pos) = entry.iter().position(|v| *v == idx) {
                entry.remove(pos);
            } else {
                entry.push(idx);
                entry.sort_unstable();
            }
            cx.notify();
        });
        cx.notify();
    }

    pub fn submit_question_choices(
        &mut self,
        question_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let (choices, text) = {
            let ws = self.workspace_state.read(cx);
            (
                ws.question_choices
                    .get(&question_id)
                    .cloned()
                    .unwrap_or_default(),
                ws.question_reply_input.read(cx).value().trim().to_owned(),
            )
        };
        if choices.is_empty() && text.is_empty() {
            self.set_toast("请至少勾选一项或填写说明", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let qid = question_id.clone();
            let result = cx
                .background_spawn(async move {
                    client.answer_question_full(&id, &qid, None, Some(&choices), &text)
                })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let input = view.workspace_state.update(cx, |ws, cx| {
                            ws.question_choices.remove(&question_id);
                            cx.notify();
                            ws.question_reply_input.clone()
                        });
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.set_toast("已提交多选答复", cx);
                    }
                    Err(err) => view.set_toast(format!("提交失败：{err}"), cx),
                }
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn launch_side_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let (actor, mission) = {
            let ws = self.workspace_state.read(cx);
            (
                ws.side_actor_input.read(cx).value().trim().to_owned(),
                ws.side_mission_input.read(cx).value().trim().to_owned(),
            )
        };
        if actor.is_empty() || mission.is_empty() {
            self.set_toast("请填写子 Agent 角色与旁路任务说明", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    client.create_agent_side_session(&id, &actor, "", &mission)
                })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let input = view.workspace_state.read(cx).side_mission_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_sessions(cx);
                        view.set_toast("已发起子 Agent 旁路会话", cx);
                    }
                    Err(err) => view.set_toast(format!("发起旁路失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn submit_new_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (title, target, mission, project_id, model, excluded_assets, mode, no_llm, generate_wp) = {
            let nt = self.new_task.read(cx);
            (
                nt.title.read(cx).value().trim().to_owned(),
                nt.target.read(cx).value().trim().to_owned(),
                nt.mission.read(cx).value().trim().to_owned(),
                nt.project_id.read(cx).value().trim().to_owned(),
                nt.model.read(cx).value().trim().to_owned(),
                nt.excluded
                    .read(cx)
                    .value()
                    .split([',', '，'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
                nt.mode.clone(),
                nt.no_llm,
                nt.generate_wp,
            )
        };
        if target.is_empty() && mission.is_empty() {
            self.new_task.update(cx, |nt, cx| {
                nt.error = Some("请至少填写目标或任务说明".into());
                cx.notify();
            });
            cx.notify();
            return;
        }
        let request = CreateSessionRequest {
            mode,
            title,
            target,
            mission,
            project_id,
            model,
            excluded_assets,
            no_llm,
            generate_wp,
            ..Default::default()
        };
        self.new_task.update(cx, |nt, cx| {
            nt.creating = true;
            nt.error = None;
            cx.notify();
        });
        cx.notify();

        // 仅在服务端创建成功后清空输入框，失败时保留用户输入。
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.create_session(&request) })
                .await;
            this.update_in(cx, |view, window, cx| {
                view.new_task.update(cx, |nt, cx| {
                    nt.creating = false;
                    cx.notify();
                });
                match result {
                    Ok(created) => {
                        let id = created.session_id.clone();
                        let (title, target, mission, project_id, model, excluded) =
                            view.new_task.update(cx, |nt, cx| {
                                nt.no_llm = false;
                                nt.generate_wp = false;
                                nt.open = false;
                                cx.notify();
                                (
                                    nt.title.clone(),
                                    nt.target.clone(),
                                    nt.mission.clone(),
                                    nt.project_id.clone(),
                                    nt.model.clone(),
                                    nt.excluded.clone(),
                                )
                            });
                        title.update(cx, |s, cx| s.set_value("", window, cx));
                        target.update(cx, |s, cx| s.set_value("", window, cx));
                        mission.update(cx, |s, cx| s.set_value("", window, cx));
                        project_id.update(cx, |s, cx| s.set_value("", window, cx));
                        model.update(cx, |s, cx| s.set_value("", window, cx));
                        excluded.update(cx, |s, cx| s.set_value("", window, cx));
                        view.sessions.insert(0, created);
                        view.set_toast("任务已创建", cx);
                        view.open_session(id, cx);
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        view.new_task.update(cx, |nt, cx| {
                            nt.error = Some(msg.into());
                            cx.notify();
                        });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn delete_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let target = session_id.clone();
            let result = cx
                .background_spawn(async move { client.delete_session(&target) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        if view.selected.as_deref() == Some(session_id.as_str()) {
                            view.close_workspace(cx);
                        } else {
                            view.sessions.retain(|s| s.session_id != session_id);
                        }
                        view.set_toast("会话已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除会话失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------------ 任务工作区

    pub fn open_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        // 丢弃旧任务即丢弃旧接收端，旧读取线程随之退出。
        self.stream_task = None;
        self.selected = Some(session_id.clone());
        self.section = Section::Workspace;
        self.workspace_tab = WorkspaceTab::Events;
        self.workspace = WorkspaceSummary::default();
        self.workspace_tabs.clear();
        self.workspace_state.update(cx, |ws, _| ws.report = None);
        self.events.clear();
        self.event_sizes = Rc::new(Vec::new());
        self.stream_status = "正在连接事件流…".into();
        self.load_workspace_detail(cx);
        cx.notify();

        let rx = stream::spawn(client, session_id);
        self.stream_task = Some(cx.spawn(async move |this, cx| {
            let mut rx = Some(rx);
            loop {
                let receiver = rx.take().expect("receiver");
                let (receiver, batch) = cx
                    .background_spawn(async move {
                        let batch = stream::drain(&receiver, Duration::from_millis(120), MAX_BATCH);
                        (receiver, batch)
                    })
                    .await;
                rx = Some(receiver);
                let Some(batch) = batch else { break };
                if batch.is_empty() {
                    continue;
                }
                let alive = this
                    .update(cx, |view, cx| {
                        view.apply_batch(batch);
                        cx.notify();
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        }));
    }

    pub fn select_workspace_tab(&mut self, tab: WorkspaceTab, cx: &mut Context<Self>) {
        self.workspace_tab = tab;
        self.load_workspace_tab(tab, cx);
        cx.notify();
    }

    pub(super) fn load_workspace_tab(&mut self, tab: WorkspaceTab, cx: &mut Context<Self>) {
        let (Some(client), Some(session_id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let Some(path) = tab.endpoint(&session_id) else {
            return;
        };
        let target_session = session_id.clone();
        self.workspace_tabs.entry(tab).or_default().loading = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.get_value(&path) })
                .await;
            this.update(cx, |view, cx| {
                // 丢弃已切换或已关闭会话的过期响应，防止旧数据覆盖当前工作区。
                if view.selected.as_deref() != Some(target_session.as_str()) {
                    return;
                }
                let state = view.workspace_tabs.entry(tab).or_default();
                state.loading = false;
                match result {
                    Ok(value) => {
                        if tab == WorkspaceTab::Flags {
                            state.rows = Rc::new(
                                value
                                    .get("flags")
                                    .map(pages::rows_from)
                                    .unwrap_or_else(|| pages::rows_from(&value)),
                            );
                        } else if tab == WorkspaceTab::Report {
                            let report_text = extract_report_text(&value);
                            view.workspace_state.update(cx, |ws, cx| {
                                ws.report = Some(report_text.into());
                                cx.notify();
                            });
                            state.rows = Rc::default();
                        } else {
                            state.rows = Rc::new(pages::rows_from(&value));
                        }
                        state.error = None;
                    }
                    Err(ApiError::Unauthorized) => view.phase = Phase::Login,
                    Err(err) => state.error = Some(err.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn load_workspace_detail(&mut self, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let target_session = id.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.session_detail(&id) })
                .await;
            this.update(cx, |view, cx| {
                if view.selected.as_deref() != Some(target_session.as_str()) {
                    return;
                }
                if let Ok(value) = result {
                    view.workspace = parse_workspace_summary(&value);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn apply_batch(&mut self, batch: Vec<StreamMessage>) {
        const MAX_EVENTS: usize = 5000;
        let mut added = 0usize;
        for message in batch {
            match message {
                StreamMessage::Event(row) => {
                    self.events.push(row);
                    added += 1;
                }
                StreamMessage::Status(status) => self.stream_status = status.into(),
                StreamMessage::Finished => self.stream_status = "事件流已结束".into(),
            }
        }
        if self.events.len() > MAX_EVENTS {
            let overflow = self.events.len() - MAX_EVENTS;
            self.events.drain(0..overflow);
            let row = size(px(1000.), px(ROW_HEIGHT));
            self.event_sizes = Rc::new(vec![row; self.events.len()]);
        } else if added > 0 {
            let row = size(px(1000.), px(ROW_HEIGHT));
            let sizes = Rc::make_mut(&mut self.event_sizes);
            sizes.resize(self.events.len(), row);
        }
        if self.stream_status.as_ref() != "事件流已结束" {
            self.stream_status = format!("已接收 {} 条事件", self.events.len()).into();
        }
    }

    pub fn close_workspace(&mut self, cx: &mut Context<Self>) {
        self.stream_task = None;
        self.selected = None;
        self.section = Section::Tasks;
        self.load_sessions(cx);
        cx.notify();
    }

    /// 暂停 / 继续 / 结束当前会话。
    pub fn control_session(&mut self, action: &'static str, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.control_session(&id, action) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => view.set_toast(format!("已{}", action_label(action)), cx),
                    Err(err) => {
                        view.set_toast(format!("{}失败：{err}", action_label(action)), cx);
                    }
                }
                view.load_sessions(cx);
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 触发当前会话的原生 DAG 编排执行（`POST /api/sessions/{id}/run`）。
    pub fn run_selected_dag(&mut self, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        self.set_toast("正在启动 DAG 编排执行…", cx);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.run_session_dag(&id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(v) => {
                        let count = v
                            .get("executed")
                            .and_then(serde_json::Value::as_array)
                            .map_or(0, Vec::len);
                        view.set_toast(format!("DAG 执行完成，共运行 {count} 个节点"), cx);
                    }
                    Err(err) => view.set_toast(format!("DAG 启动失败：{err}"), cx),
                }
                view.load_sessions(cx);
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 审批高风险动作。
    pub fn decide_approval(&mut self, approval_id: String, allow: bool, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.decide_approval(&id, &approval_id, allow) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => view.set_toast(
                        if allow {
                            "已允许本次调用"
                        } else {
                            "已拒绝本次调用"
                        },
                        cx,
                    ),
                    Err(err) => view.set_toast(format!("审批失败：{err}"), cx),
                }
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 回答 Agent 提问（自由文本）。
    pub fn answer_question_text(
        &mut self,
        question_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self
            .workspace_state
            .read(cx)
            .question_reply_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        if text.is_empty() {
            self.set_toast("请输入答复内容", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    client.answer_question_full(&id, &question_id, None, None, &text)
                })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let input = view.workspace_state.read(cx).question_reply_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.set_toast("已提交答复", cx);
                    }
                    Err(err) => view.set_toast(format!("提交答复失败：{err}"), cx),
                }
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 回答 Agent 提问（选项下标）。
    pub fn answer_question(&mut self, question_id: String, choice: i64, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    client.answer_question(&id, &question_id, Some(choice), "")
                })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => view.set_toast("已提交答复", cx),
                    Err(err) => view.set_toast(format!("提交答复失败：{err}"), cx),
                }
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 给灵枢发消息，仅在发送成功后清空输入框，避免失败丢失输入内容。
    pub fn send_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().trim().to_owned();
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        if text.is_empty() {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let content = text.clone();
            let result = cx
                .background_spawn(async move { client.post_message(&id, &content) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        view.composer
                            .update(cx, |state, cx| state.set_value("", window, cx));
                        view.set_toast("消息已发送", cx);
                    }
                    Err(err) => view.set_toast(format!("发送失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn selected_session(&self) -> Option<&SessionItem> {
        let id = self.selected.as_deref()?;
        self.sessions.iter().find(|s| s.session_id == id)
    }

    /// 一键导出当前会话的 Markdown 交付报告到 `resources/exports/`。
    pub fn export_selected_report(&mut self, cx: &mut Context<Self>) {
        let (Some(client), Some(sid)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let id = sid.clone();
            let result = cx
                .background_spawn(async move {
                    let bytes = client.export_session_report_md(&id)?;
                    let dir = crate::paths::resources_dir().join("exports");
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| ApiError::Transport(e.to_string()))?;
                    let target =
                        dir.join(format!("report_{}.md", super::safe_export_filename(&id)));
                    std::fs::write(&target, &bytes)
                        .map_err(|e| ApiError::Transport(e.to_string()))?;
                    Ok::<_, ApiError>(target)
                })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(path) => view.set_toast(format!("报告已导出：{}", path.display()), cx),
                    Err(err) => view.set_toast(format!("导出报告失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
