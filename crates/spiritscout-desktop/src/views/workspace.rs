// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 任务工作区：审批/提问、多标签页、SSE 虚拟事件流与消息输入栏。

use gpui_kit::assets::IconName;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    v_flex, v_virtual_list,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, ROW_HEIGHT, WorkspaceTab};
use crate::theme;

use super::common::{card, empty_hint, tag};

impl AppView {
    pub(crate) fn render_pending_cards(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.workspace.pending_approvals.is_empty()
            && self.workspace.pending_questions.is_empty()
        {
            return None;
        }
        let mut stack = v_flex().gap(px(8.));
        for approval in &self.workspace.pending_approvals {
            let aid = approval.key().to_owned();
            let allow_id = aid.clone();
            let deny_id = aid.clone();
            let copy_payload = if approval.summary().is_empty() {
                approval.action.clone()
            } else {
                format!("{}\n{}", approval.action, approval.summary())
            };
            stack = stack.child(
                card(cx)
                    .p(px(12.))
                    .gap(px(6.))
                    .child(
                        h_flex()
                            .justify_between()
                            .gap(px(8.))
                            .child(tag("待审批".into(), cx))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(approval.action.clone()),
                            )
                            .child(
                                Button::new(SharedString::from(format!("copy-appr-{aid}")))
                                    .label("复制参数")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.copy_to_clipboard("审批参数", copy_payload.clone(), cx)
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("allow-{aid}")))
                                    .primary()
                                    .label("允许")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.decide_approval(allow_id.clone(), true, cx)
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("deny-{aid}")))
                                    .danger()
                                    .label("拒绝")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.decide_approval(deny_id.clone(), false, cx)
                                    })),
                            ),
                    )
                    .when(!approval.summary().is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(theme::FONT_SIZE_SUB))
                                .text_color(cx.theme().muted_foreground)
                                .child(approval.summary().to_owned()),
                        )
                    }),
            );
        }
        for question in &self.workspace.pending_questions {
            let qid = question.key().to_owned();
            let qid_text = qid.clone();
            let qid_multi = qid.clone();
            let is_multiple = question.multiple;
            let selected = self
                .workspace_state
                .read(cx)
                .question_choices
                .get(&qid)
                .cloned()
                .unwrap_or_default();
            let mut options_row = h_flex().gap(px(6.));
            for (index, label) in question.options.iter().enumerate() {
                let target_qid = qid.clone();
                let choice = index as i64;
                let checked = selected.contains(&choice);
                let btn = Button::new(SharedString::from(format!("q-{qid}-{index}"))).label(
                    if is_multiple && checked {
                        format!("✓ {label}")
                    } else {
                        label.clone()
                    },
                );
                let btn = if is_multiple && checked {
                    btn.primary()
                } else {
                    btn
                };
                options_row =
                    options_row.child(btn.on_click(cx.listener(move |view, _, _, cx| {
                        if is_multiple {
                            view.toggle_question_choice(target_qid.clone(), choice, cx);
                        } else {
                            view.answer_question(target_qid.clone(), choice, cx);
                        }
                    })));
            }
            if is_multiple && !question.options.is_empty() {
                options_row = options_row.child(
                    Button::new(SharedString::from(format!("q-multi-submit-{qid_multi}")))
                        .primary()
                        .label("提交多选")
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.submit_question_choices(qid_multi.clone(), window, cx)
                        })),
                );
            }
            stack = stack.child(
                card(cx)
                    .p(px(12.))
                    .gap(px(6.))
                    .child(
                        h_flex().gap(px(8.)).child(tag("待提问".into(), cx)).child(
                            div()
                                .flex_1()
                                .font_weight(FontWeight::MEDIUM)
                                .child(question.question.clone()),
                        ),
                    )
                    .when(!question.options.is_empty(), |el| el.child(options_row))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(div().flex_1().child(Input::new(
                                &self.workspace_state.read(cx).question_reply_input,
                            )))
                            .child(
                                Button::new(SharedString::from(format!("q-send-{qid_text}")))
                                    .primary()
                                    .label("提交文本答复")
                                    .on_click(cx.listener(move |view, _, window, cx| {
                                        view.answer_question_text(qid_text.clone(), window, cx)
                                    })),
                            ),
                    ),
            );
        }
        Some(stack)
    }

    pub(crate) fn render_workspace_tabs(&self, cx: &mut Context<Self>) -> Div {
        let mut bar = h_flex().gap(px(6.)).pb(px(4.));
        for tab in WorkspaceTab::ALL {
            let active = self.workspace_tab == tab;
            let button = if active {
                Button::new(SharedString::from(format!("wtab-{tab:?}")))
                    .primary()
                    .label(tab.label())
            } else {
                Button::new(SharedString::from(format!("wtab-{tab:?}"))).label(tab.label())
            }
            .on_click(cx.listener(move |view, _, _, cx| view.select_workspace_tab(tab, cx)));
            bar = bar.child(button);
        }
        bar
    }

    pub(crate) fn render_workspace_body(&self, cx: &mut Context<Self>) -> Div {
        match self.workspace_tab {
            WorkspaceTab::Events => {
                let events = v_virtual_list(
                    cx.entity().clone(),
                    "session-events",
                    self.event_sizes.clone(),
                    |view, range, _, cx| {
                        let theme = cx.theme();
                        range
                            .filter_map(|ix| {
                                let row = view.events.get(ix)?;
                                Some(
                                    h_flex()
                                        .w_full()
                                        .h(px(ROW_HEIGHT))
                                        .px_3()
                                        .gap_3()
                                        .text_size(px(theme::FONT_SIZE_SUB))
                                        .when(ix % 2 == 1, |el| el.bg(theme.muted))
                                        .child(
                                            div()
                                                .w(px(48.))
                                                .text_color(theme.muted_foreground)
                                                .child(format!("{}", ix + 1)),
                                        )
                                        .child(div().w(px(180.)).truncate().child(row.kind.clone()))
                                        .child(
                                            div().flex_1().truncate().child(row.summary.clone()),
                                        ),
                                )
                            })
                            .collect()
                    },
                )
                .track_scroll(&self.events_scroll);
                let border_color = cx.theme().border;
                let muted_fg = cx.theme().muted_foreground;
                let recent_log = self
                    .events
                    .iter()
                    .rev()
                    .take(50)
                    .rev()
                    .map(|e| format!("[{}] {}", e.kind, e.summary))
                    .collect::<Vec<_>>()
                    .join("\n");
                card(cx)
                    .flex_1()
                    .min_h_0()
                    .child(
                        h_flex()
                            .px(px(16.))
                            .py(px(8.))
                            .justify_between()
                            .gap(px(8.))
                            .border_b_1()
                            .border_color(border_color)
                            .text_size(px(theme::FONT_SIZE_SUB))
                            .text_color(muted_fg)
                            .child(self.stream_status.clone())
                            .child(
                                Button::new("copy-recent-events")
                                    .label("复制最近日志")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.copy_to_clipboard("最近日志", recent_log.clone(), cx)
                                    })),
                            ),
                    )
                    .child(div().flex_1().min_h_0().child(events))
            }
            WorkspaceTab::Tasks => {
                if self.workspace.task_rows.is_empty() {
                    card(cx).child(empty_hint("暂无任务节点", cx))
                } else {
                    let total = self.workspace.task_rows.len();
                    let summary = card(cx).px(px(14.)).py(px(8.)).child(
                        h_flex()
                            .gap(px(8.))
                            .child(tag(format!("节点 {total}"), cx))
                            .child(
                                div()
                                    .text_size(px(theme::FONT_SIZE_SUB))
                                    .text_color(cx.theme().muted_foreground)
                                    .child("按执行顺序展示当前会话 DAG 任务节点"),
                            ),
                    );
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .gap(px(8.))
                        .child(summary)
                        .child(div().flex_1().min_h_0().child(self.render_rows(
                            Rc::clone(&self.workspace.task_rows),
                            "wtasks",
                            cx,
                        )))
                }
            }
            WorkspaceTab::Findings => {
                if self.workspace.finding_rows.is_empty() {
                    card(cx).child(empty_hint("暂无发现记录", cx))
                } else {
                    div().flex_1().min_h_0().child(self.render_rows(
                        Rc::clone(&self.workspace.finding_rows),
                        "wfindings",
                        cx,
                    ))
                }
            }
            WorkspaceTab::Report => {
                if let Some(text) = &self.workspace_state.read(cx).report {
                    let report_copy = text.to_string();
                    let theme = cx.theme();
                    let mut doc = v_flex()
                        .id("wreport")
                        .size_full()
                        .overflow_y_scroll()
                        .p(px(16.))
                        .gap(px(6.));
                    let mut in_code = false;
                    for raw_line in text.lines() {
                        let line = raw_line.trim_end();
                        if line.starts_with("```") {
                            in_code = !in_code;
                            continue;
                        }
                        if in_code {
                            doc = doc.child(
                                div()
                                    .px(px(10.))
                                    .py(px(2.))
                                    .bg(theme.background)
                                    .text_size(px(theme::FONT_SIZE_SUB))
                                    .child(raw_line.to_owned()),
                            );
                        } else if let Some(rest) = line.strip_prefix("# ") {
                            doc = doc.child(
                                div()
                                    .pt(px(6.))
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(rest.to_owned()),
                            );
                        } else if let Some(rest) = line.strip_prefix("## ") {
                            doc = doc.child(
                                div()
                                    .pt(px(4.))
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(rest.to_owned()),
                            );
                        } else if let Some(rest) = line.strip_prefix("### ") {
                            doc = doc.child(
                                div()
                                    .pt(px(2.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(rest.to_owned()),
                            );
                        } else if let Some(rest) =
                            line.strip_prefix("- ").or_else(|| line.strip_prefix("* "))
                        {
                            doc = doc.child(div().pl(px(12.)).child(format!("• {rest}")));
                        } else if !line.is_empty() {
                            doc = doc.child(
                                div().text_size(px(theme::FONT_SIZE)).child(line.to_owned()),
                            );
                        }
                    }
                    let report_actions = h_flex()
                        .justify_end()
                        .gap(px(8.))
                        .px(px(16.))
                        .py(px(8.))
                        .border_b_1()
                        .border_color(theme.border)
                        .child(Button::new("copy-report-md").label("复制报告").on_click(
                            cx.listener(move |view, _, _, cx| {
                                view.copy_to_clipboard("会话报告", report_copy.clone(), cx)
                            }),
                        ))
                        .child(
                            Button::new("export-report-md-tab")
                                .primary()
                                .label("导出 Markdown")
                                .on_click(
                                    cx.listener(|view, _, _, cx| view.export_selected_report(cx)),
                                ),
                        );
                    div().flex_1().min_h_0().child(
                        card(cx)
                            .size_full()
                            .child(report_actions)
                            .child(div().flex_1().min_h_0().child(doc)),
                    )
                } else if let Some(err) = self
                    .workspace_tabs
                    .get(&WorkspaceTab::Report)
                    .and_then(|s| s.error.clone())
                {
                    card(cx).child(empty_hint(&format!("加载报告失败：{err}"), cx))
                } else {
                    card(cx).child(empty_hint("正在加载报告…", cx))
                }
            }
            WorkspaceTab::Background => {
                let Some(state) = self.workspace_tabs.get(&WorkspaceTab::Background) else {
                    return card(cx).child(empty_hint("正在加载…", cx));
                };
                if state.loading && state.rows.is_empty() {
                    return card(cx).child(empty_hint("正在加载…", cx));
                }
                if let Some(error) = &state.error {
                    return card(cx).child(empty_hint(&format!("加载失败：{error}"), cx));
                }
                if state.rows.is_empty() {
                    return card(cx).child(empty_hint("暂无后台任务", cx));
                }
                let mut list = v_flex()
                    .id("wtab-bg-list")
                    .size_full()
                    .overflow_y_scroll()
                    .gap(px(8.));
                for (index, row) in state.rows.iter().enumerate() {
                    let job_id = row.id.clone();
                    let mut tags = h_flex().gap(px(6.));
                    for text in &row.tags {
                        tags = tags.child(tag(text.clone(), cx));
                    }
                    list = list.child(
                        card(cx)
                            .id(SharedString::from(format!("wbg-{index}")))
                            .px(px(16.))
                            .py(px(12.))
                            .gap(px(4.))
                            .child(
                                h_flex()
                                    .gap(px(8.))
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .gap(px(2.))
                                            .child(
                                                div()
                                                    .truncate()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(row.title.clone()),
                                            )
                                            .when(!row.subtitle.is_empty(), |el| {
                                                el.child(
                                                    div()
                                                        .text_size(px(theme::FONT_SIZE_SUB))
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(row.subtitle.clone()),
                                                )
                                            }),
                                    )
                                    .when(!job_id.is_empty(), |el| {
                                        el.child(
                                            Button::new(SharedString::from(format!(
                                                "stop-bg-{index}"
                                            )))
                                            .danger()
                                            .label("停止")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.stop_background_task(job_id.clone(), cx)
                                            })),
                                        )
                                    }),
                            )
                            .when(!row.tags.is_empty(), |el| el.child(tags)),
                    );
                }
                div().flex_1().min_h_0().child(list)
            }
            tab => {
                let Some(state) = self.workspace_tabs.get(&tab) else {
                    return card(cx).child(empty_hint("正在加载…", cx));
                };
                if state.loading && state.rows.is_empty() {
                    return card(cx).child(empty_hint("正在加载…", cx));
                }
                if let Some(error) = &state.error {
                    return card(cx).child(empty_hint(&format!("加载失败：{error}"), cx));
                }
                if state.rows.is_empty() {
                    return card(cx).child(empty_hint("暂无数据", cx));
                }
                div().flex_1().min_h_0().child(self.render_rows(
                    Rc::clone(&state.rows),
                    &format!("wtab-{tab:?}"),
                    cx,
                ))
            }
        }
    }

    /// 任务工作区：标题 + 统计 + 控制按钮 + 多标签页 + 待审批/提问 + 主体 + 输入框。
    pub(crate) fn render_workspace(&self, cx: &mut Context<Self>) -> Div {
        let title = self
            .selected_session()
            .map(|s| s.display_title().to_owned())
            .or_else(|| self.selected.clone())
            .unwrap_or_default();
        let paused = self.selected_session().is_some_and(|s| s.paused);
        let (tokens, rounds) = self
            .selected_session()
            .map(|s| (s.tokens, s.rounds))
            .unwrap_or((0, 0));
        let dag_total = self.workspace.task_rows.len();
        let dag_done = self
            .workspace
            .task_rows
            .iter()
            .filter(|r| {
                r.tags.iter().any(|t| {
                    let lower = t.to_lowercase();
                    lower.contains("completed") || lower.contains("done") || lower.contains("完成")
                })
            })
            .count();
        let toolbar = h_flex()
            .gap(px(8.))
            .pb(px(8.))
            .child(
                Button::new("back")
                    .icon(IconName::ArrowLeftRight)
                    .label("返回任务列表")
                    .on_click(cx.listener(|view, _, _, cx| view.close_workspace(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .when(dag_total > 0, |el| {
                el.child(tag(format!("DAG {dag_done}/{dag_total}"), cx))
            })
            .child(tag(format!("第 {rounds} 轮 · {tokens} tok"), cx))
            .child(tag(format!("发现 {}", self.workspace.findings), cx))
            .child(tag(format!("漏洞 {}", self.workspace.vulnerabilities), cx))
            .child(tag(format!("Flag {}", self.workspace.flags), cx))
            .child(
                Button::new("export-session-report")
                    .label("导出报告")
                    .on_click(cx.listener(|view, _, _, cx| view.export_selected_report(cx))),
            )
            .child(
                Button::new("run-dag")
                    .primary()
                    .label("启动 DAG")
                    .on_click(cx.listener(|view, _, _, cx| view.run_selected_dag(cx))),
            )
            .child(
                Button::new("pause-resume")
                    .label(if paused { "继续" } else { "暂停" })
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.control_session(if paused { "resume" } else { "pause" }, cx)
                    })),
            )
            .child(
                Button::new("stop")
                    .danger()
                    .label("结束")
                    .on_click(cx.listener(|view, _, _, cx| view.control_session("stop", cx))),
            );
        let (rename_input, session_model_input, side_actor_input, side_mission_input) = {
            let ws = self.workspace_state.read(cx);
            (
                ws.rename_input.clone(),
                ws.session_model_input.clone(),
                ws.side_actor_input.clone(),
                ws.side_mission_input.clone(),
            )
        };
        let meta_bar = h_flex()
            .gap(px(8.))
            .child(div().flex_1().child(Input::new(&rename_input)))
            .child(Button::new("rename-session").label("重命名").on_click(
                cx.listener(|view, _, window, cx| view.rename_selected_session(window, cx)),
            ))
            .child(div().w(px(240.)).child(Input::new(&session_model_input)))
            .child(Button::new("set-session-model").label("切模型").on_click(
                cx.listener(|view, _, window, cx| view.set_selected_session_model(window, cx)),
            ));
        let side_bar =
            h_flex()
                .gap(px(8.))
                .child(div().w(px(200.)).child(Input::new(&side_actor_input)))
                .child(div().flex_1().child(Input::new(&side_mission_input)))
                .child(Button::new("launch-side").label("发起旁路").on_click(
                    cx.listener(|view, _, window, cx| view.launch_side_session(window, cx)),
                ));
        let tabs = self.render_workspace_tabs(cx);
        let pending_cards = self.render_pending_cards(cx);
        let body = self.render_workspace_body(cx);
        v_flex()
            .size_full()
            .gap(px(8.))
            .child(toolbar)
            .child(meta_bar)
            .child(side_bar)
            .child(tabs)
            .when_some(pending_cards, |el, cards| el.child(cards))
            .child(body)
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(div().flex_1().child(Input::new(&self.composer)))
                    .child(
                        Button::new("send")
                            .primary()
                            .icon(IconName::Send)
                            .label("发送")
                            .on_click(
                                cx.listener(|view, _, window, cx| view.send_message(window, cx)),
                            ),
                    ),
            )
    }
}
