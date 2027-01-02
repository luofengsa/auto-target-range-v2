// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 任务列表、新建任务弹窗、通用资源列表与指标页。

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::metrics::localize_metric;
use crate::nav::Section;
use crate::pages::Row;
use crate::shell;
use crate::theme;

use super::common::{card, empty_hint, tag};

impl AppView {
    pub(crate) fn render_new_task_modal(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (
            mode,
            title_input,
            target_input,
            mission_input,
            project_id_input,
            model_input,
            excluded_input,
            no_llm,
            generate_wp,
            error,
            creating,
        ) = {
            let nt = self.new_task.read(cx);
            (
                nt.mode.clone(),
                nt.title.clone(),
                nt.target.clone(),
                nt.mission.clone(),
                nt.project_id.clone(),
                nt.model.clone(),
                nt.excluded.clone(),
                nt.no_llm,
                nt.generate_wp,
                nt.error.clone(),
                nt.creating,
            )
        };
        let modes = [
            ("src", "SRC 漏洞挖掘"),
            ("ctf", "CTF 解题"),
            ("competition", "智能体竞赛"),
        ];
        let mut mode_row = h_flex().w_full().gap(px(8.));
        for (value, label) in modes {
            let active = mode == value;
            let button = if active {
                Button::new(SharedString::from(format!("mode-{value}")))
                    .primary()
                    .label(label)
            } else {
                Button::new(SharedString::from(format!("mode-{value}"))).label(label)
            }
            .on_click(cx.listener(move |view, _, _, cx| view.set_new_task_mode(value, cx)));
            mode_row = mode_row.child(button);
        }
        let field_label = |text: &'static str, cx: &App| {
            div()
                .text_size(px(theme::FONT_SIZE_SUB))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(text)
        };
        div()
            .id("new-task-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(shell::rgba_hex("#00000055"))
            .on_click(cx.listener(|view, _, _, cx| view.close_new_task(cx)))
            .child(
                v_flex()
                    .w(px(620.))
                    .p(px(28.))
                    .gap(px(16.))
                    .rounded(px(theme::RADIUS_LARGE))
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .text_color(theme.foreground)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .items_start()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                v_flex()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .text_size(px(20.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("新建任务"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(theme::FONT_SIZE_SUB))
                                            .text_color(theme.muted_foreground)
                                            .child("选择运行模式并填写目标信息"),
                                    ),
                            )
                            .child(
                                Button::new("close-new-task")
                                    .icon(IconName::Close)
                                    .on_click(
                                        cx.listener(|view, _, _, cx| view.close_new_task(cx)),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap(px(8.))
                            .child(field_label("运行模式", cx))
                            .child(mode_row),
                    )
                    .child(
                        v_flex()
                            .gap(px(12.))
                            .child(
                                v_flex()
                                    .gap(px(6.))
                                    .child(field_label("任务标题（可选）", cx))
                                    .child(Input::new(&title_input)),
                            )
                            .child(
                                v_flex()
                                    .gap(px(6.))
                                    .child(field_label("目标地址", cx))
                                    .child(Input::new(&target_input)),
                            )
                            .child(
                                v_flex()
                                    .gap(px(6.))
                                    .child(field_label("任务目标与规则说明", cx))
                                    .child(Input::new(&mission_input)),
                            )
                            .child(
                                h_flex()
                                    .gap(px(12.))
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(px(6.))
                                            .child(field_label("归属项目 ID（可选）", cx))
                                            .child(Input::new(&project_id_input)),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(px(6.))
                                            .child(field_label("首选模型 Key（可选）", cx))
                                            .child(Input::new(&model_input)),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .gap(px(6.))
                                    .child(field_label("排除资产（逗号分隔，可选）", cx))
                                    .child(Input::new(&excluded_input)),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .px(px(14.))
                            .py(px(10.))
                            .rounded(px(theme::RADIUS_MEDIUM))
                            .bg(theme.muted)
                            .border_1()
                            .border_color(theme.border)
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(theme::FONT_SIZE_SUB))
                                    .text_color(theme.muted_foreground)
                                    .child("高级执行选项"),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .gap(px(8.))
                                    .child(
                                        if no_llm {
                                            Button::new("toggle-new-task-nollm")
                                                .primary()
                                                .label("无模型：开")
                                        } else {
                                            Button::new("toggle-new-task-nollm").label("无模型：关")
                                        }
                                        .on_click(
                                            cx.listener(|view, _, _, cx| {
                                                view.toggle_new_task_no_llm(cx)
                                            }),
                                        ),
                                    )
                                    .child(
                                        if generate_wp {
                                            Button::new("toggle-new-task-wp")
                                                .primary()
                                                .label("自动生成 WP：开")
                                        } else {
                                            Button::new("toggle-new-task-wp")
                                                .label("自动生成 WP：关")
                                        }
                                        .on_click(
                                            cx.listener(|view, _, _, cx| {
                                                view.toggle_new_task_generate_wp(cx)
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .when_some(error, |el, err| {
                        el.child(
                            div()
                                .text_size(px(theme::FONT_SIZE_SUB))
                                .text_color(cx.theme().danger)
                                .child(err),
                        )
                    })
                    .child(
                        h_flex()
                            .pt(px(12.))
                            .border_t_1()
                            .border_color(theme.border)
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                Button::new("cancel-new-task").label("取消").on_click(
                                    cx.listener(|view, _, _, cx| view.close_new_task(cx)),
                                ),
                            )
                            .child(
                                Button::new("submit-new-task")
                                    .primary()
                                    .label(if creating {
                                        "创建中…"
                                    } else {
                                        "创建任务"
                                    })
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.submit_new_task(window, cx)
                                    })),
                            ),
                    ),
            )
    }

    pub(crate) fn render_session_list(&self, cx: &mut Context<Self>) -> Div {
        if self.sessions.is_empty() {
            return div()
                .size_full()
                .child(card(cx).child(empty_hint("暂无任务，点击右上角「新建任务」开始。", cx)));
        }
        let needle = self
            .task_filter_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let mode_filter = self.task_mode_filter.as_str();
        let filtered_indices: Rc<Vec<usize>> = Rc::new(
            self.sessions
                .iter()
                .enumerate()
                .filter(|(_, s)| {
                    if !mode_filter.is_empty() && !s.mode.eq_ignore_ascii_case(mode_filter) {
                        return false;
                    }
                    if needle.is_empty() {
                        return true;
                    }
                    s.display_title().to_lowercase().contains(&needle)
                        || s.session_id.to_lowercase().contains(&needle)
                        || s.target.to_lowercase().contains(&needle)
                        || s.status.to_lowercase().contains(&needle)
                })
                .map(|(i, _)| i)
                .collect(),
        );
        let matched = filtered_indices.len();
        let total = self.sessions.len();
        let modes = [
            ("", "全部"),
            ("src", "SRC"),
            ("ctf", "CTF"),
            ("competition", "竞赛"),
        ];
        let mut mode_btns = h_flex().gap(px(6.)).flex_shrink_0();
        for (val, label) in modes {
            let active = self.task_mode_filter == val;
            let btn = if active {
                Button::new(SharedString::from(format!("task-filter-mode-{val}")))
                    .primary()
                    .label(label)
            } else {
                Button::new(SharedString::from(format!("task-filter-mode-{val}"))).label(label)
            }
            .on_click(cx.listener(move |view, _, _, cx| view.set_task_mode_filter(val, cx)));
            mode_btns = mode_btns.child(btn);
        }
        let filter_bar = card(cx).p(px(10.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().flex_1().child(Input::new(&self.task_filter_input)))
                .child(mode_btns)
                .child(tag(format!("{matched} / {total}"), cx)),
        );
        if matched == 0 {
            return v_flex()
                .size_full()
                .gap(px(10.))
                .child(filter_bar)
                .child(card(cx).child(empty_hint("没有符合筛选条件的任务。", cx)));
        }
        let idx_map = Rc::clone(&filtered_indices);
        let vlist = uniform_list(
            "session-list-vlist",
            matched,
            cx.processor(move |view, range: std::ops::Range<usize>, _window, cx| {
                let mut out = Vec::with_capacity(range.len());
                for pos in range {
                    let Some(&index) = idx_map.get(pos) else {
                        continue;
                    };
                    let Some(session) = view.sessions.get(index) else {
                        continue;
                    };
                    let id = session.session_id.clone();
                    let del_id = id.clone();
                    let theme = cx.theme();
                    let tone = if session.is_terminal() {
                        theme.muted_foreground
                    } else {
                        theme.success
                    };
                    out.push(
                        div().w_full().pb(px(8.)).child(
                            card(cx)
                                .id(SharedString::from(format!("session-{id}")))
                                .px(px(shell::PAGE_PADDING_X / 2.))
                                .py(px(12.))
                                .h(px(74.))
                                .overflow_hidden()
                                .gap(px(4.))
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.secondary))
                                .child(
                                    h_flex()
                                        .gap(px(8.))
                                        .child(div().size(px(8.)).rounded_full().bg(tone))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(session.display_title().to_owned()),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .child(tag(session.status.clone(), cx)),
                                        )
                                        .when(session.paused, |el| {
                                            el.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .child(tag("已暂停".into(), cx)),
                                            )
                                        })
                                        .child(
                                            div().flex_shrink_0().child(
                                                Button::new(SharedString::from(format!(
                                                    "del-session-{index}"
                                                )))
                                                .danger()
                                                .label("删除")
                                                .on_click(cx.listener(move |view, _, _, cx| {
                                                    cx.stop_propagation();
                                                    view.delete_session(del_id.clone(), cx);
                                                })),
                                            ),
                                        ),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(theme::FONT_SIZE_SUB))
                                        .text_color(theme.muted_foreground)
                                        .child(format!(
                                            "{} · {} · 第 {} 轮 · {} tokens",
                                            session.mode,
                                            session.phase,
                                            session.rounds,
                                            session.tokens
                                        )),
                                )
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.open_session(id.clone(), cx)
                                })),
                        ),
                    );
                }
                out
            }),
        )
        .size_full();
        v_flex()
            .size_full()
            .gap(px(10.))
            .child(filter_bar)
            .child(div().flex_1().min_h_0().overflow_hidden().child(vlist))
    }

    pub(crate) fn render_rows(
        &self,
        rows: Rc<Vec<Row>>,
        id_prefix: &str,
        _cx: &App,
    ) -> Stateful<Div> {
        let prefix = id_prefix.to_owned();
        let id = SharedString::from(format!("rows-{id_prefix}"));
        let vlist = uniform_list(
            SharedString::from(format!("vlist-{id_prefix}")),
            rows.len(),
            move |range: std::ops::Range<usize>, _window, cx| {
                let mut out = Vec::with_capacity(range.len());
                for index in range {
                    let Some(row) = rows.get(index) else {
                        continue;
                    };
                    let mut tags = h_flex().gap(px(6.));
                    for text in row.tags.iter().take(4) {
                        tags = tags.child(tag(text.clone(), cx));
                    }
                    out.push(
                        div().w_full().pb(px(8.)).child(
                            card(cx)
                                .id(SharedString::from(format!("{prefix}-{index}")))
                                .px(px(16.))
                                .py(px(12.))
                                .h(px(76.))
                                .overflow_hidden()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(row.title.clone()),
                                )
                                .when(!row.subtitle.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(theme::FONT_SIZE_SUB))
                                            .text_color(cx.theme().muted_foreground)
                                            .child(row.subtitle.clone()),
                                    )
                                })
                                .when(!row.tags.is_empty(), |el| el.child(tags)),
                        ),
                    );
                }
                out
            },
        )
        .size_full();
        div().id(id).size_full().overflow_hidden().child(vlist)
    }

    pub(crate) fn render_resource_page(&self, section: Section, cx: &mut Context<Self>) -> Div {
        let Some(page) = self.pages.get(&section) else {
            return div().child(empty_hint("正在加载…", cx));
        };
        if page.loading && page.rows.is_empty() {
            return div().child(empty_hint("正在加载…", cx));
        }
        if let Some(error) = &page.error {
            return div().child(card(cx).child(empty_hint(&format!("加载失败：{error}"), cx)));
        }
        if page.rows.is_empty() {
            return div().child(card(cx).child(empty_hint("暂无数据", cx)));
        }
        div().size_full().child(self.render_rows(
            Rc::clone(&page.rows),
            &format!("{section:?}"),
            cx,
        ))
    }

    pub(crate) fn render_metrics_card(&self, cx: &App) -> Div {
        let theme = cx.theme();
        if self.metrics.is_empty() {
            return card(cx).child(empty_hint("正在加载…", cx));
        }
        // 仪表盘同时包含 `/api/dashboard` 的 `resources.*` 与 `/api/system/resources`，
        // 按显示标签去重并保留较新的值（后者）。
        let mut dedup: Vec<(String, String)> = Vec::with_capacity(self.metrics.len());
        for (key, value) in &self.metrics {
            let (label, shown) = localize_metric(key, value);
            if let Some(pos) = dedup.iter().position(|(existing, _)| existing == &label) {
                dedup[pos].1 = shown;
            } else {
                dedup.push((label, shown));
            }
        }
        let mut grid = card(cx);
        for (label, shown) in dedup {
            grid = grid.child(
                h_flex()
                    .px(px(16.))
                    .py(px(8.))
                    .gap(px(16.))
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .w(px(320.))
                            .flex_shrink_0()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(label),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(shown)),
            );
        }
        grid
    }

    pub(crate) fn render_dashboard_page(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let active_tasks = self.sessions.iter().filter(|s| !s.is_terminal()).count();
        let total_tasks = self.sessions.len();
        let kpi = |label: &'static str, value: String, tone: Hsla, accent: Hsla, hint: String| {
            card(cx)
                .flex_1()
                .min_w_0()
                .p(px(16.))
                .gap(px(8.))
                .child(div().w(px(24.)).h(px(3.)).rounded_full().bg(accent))
                .child(
                    div()
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(26.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tone)
                        .truncate()
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(hint),
                )
        };
        let online_text = if self.status.online {
            "在线"
        } else {
            "离线"
        };
        let online_tone = if self.status.online {
            theme.success
        } else {
            theme.danger
        };
        let mem_accent = if self.status.memory_percent >= 85.0 {
            theme.danger
        } else if self.status.memory_percent >= 70.0 {
            theme.warning
        } else {
            theme.success
        };
        let kpi_row = h_flex()
            .flex_shrink_0()
            .w_full()
            .gap(px(12.))
            .child(kpi(
                "控制台状态",
                online_text.to_owned(),
                online_tone,
                online_tone,
                "内嵌后端实时探活".to_owned(),
            ))
            .child(kpi(
                "系统 CPU 使用率",
                format!("{:.1}%", self.status.cpu_percent),
                theme.foreground,
                theme.primary,
                "周期自动采样".to_owned(),
            ))
            .child(kpi(
                "系统内存使用率",
                format!("{:.1}%", self.status.memory_percent),
                theme.foreground,
                mem_accent,
                "周期自动采样".to_owned(),
            ))
            .child(kpi(
                "任务概览",
                format!("{active_tasks} / {total_tasks}"),
                theme.foreground,
                theme.primary,
                "运行中 / 总任务数".to_owned(),
            ));
        v_flex()
            .size_full()
            .gap(px(12.))
            .child(kpi_row)
            .child(div().flex_1().min_h_0().child(self.render_metrics(cx)))
    }

    pub(crate) fn render_metrics(&self, cx: &mut Context<Self>) -> Div {
        let body = v_flex()
            .id("metrics")
            .size_full()
            .overflow_y_scroll()
            .gap(px(8.))
            .child(self.render_metrics_card(cx));
        div().size_full().child(body)
    }
}
