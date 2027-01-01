// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 项目管理、自动任务、经验与设置页面。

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
use crate::nav::Section;
use crate::shell;
use crate::theme;

use super::common::{card, empty_hint, section_title, tag};

impl AppView {
    pub(crate) fn render_projects_page(&self, cx: &mut Context<Self>) -> Div {
        let create_bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().w(px(220.)).child(Input::new(&self.project_name)))
                .child(div().flex_1().child(Input::new(&self.project_desc)))
                .child(
                    Button::new("create-project")
                        .primary()
                        .icon(IconName::Plus)
                        .label("新建项目")
                        .on_click(
                            cx.listener(|view, _, window, cx| view.create_project(window, cx)),
                        ),
                ),
        );
        let list_body = match self.pages.get(&Section::Projects) {
            None => card(cx).child(empty_hint("正在加载…", cx)),
            Some(page) if page.loading && page.rows.is_empty() => {
                card(cx).child(empty_hint("正在加载…", cx))
            }
            Some(page) if page.error.is_some() => {
                let err = page.error.clone().unwrap_or_default();
                card(cx).child(empty_hint(&format!("加载失败：{err}"), cx))
            }
            Some(page) if page.rows.is_empty() => card(cx).child(empty_hint("暂无项目", cx)),
            Some(page) => {
                let mut list = v_flex()
                    .id("projects-list")
                    .size_full()
                    .overflow_y_scroll()
                    .gap(px(8.));
                for (index, row) in page.rows.iter().enumerate() {
                    let pid = row.id.clone();
                    list = list.child(
                        card(cx)
                            .id(SharedString::from(format!("proj-{index}")))
                            .px(px(16.))
                            .py(px(12.))
                            .child(
                                h_flex()
                                    .gap(px(8.))
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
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
                                                        .truncate()
                                                        .child(row.subtitle.clone()),
                                                )
                                            }),
                                    )
                                    .child(
                                        div().flex_shrink_0().child(
                                            Button::new(SharedString::from(format!(
                                                "del-proj-{index}"
                                            )))
                                            .danger()
                                            .label("删除")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.delete_project(pid.clone(), cx)
                                            })),
                                        ),
                                    ),
                            ),
                    );
                }
                div().flex_1().min_h_0().child(list)
            }
        };
        v_flex()
            .size_full()
            .gap(px(12.))
            .child(create_bar)
            .child(list_body)
    }

    pub(crate) fn render_schedules_page(&self, cx: &mut Context<Self>) -> Div {
        let Some(page) = self.pages.get(&Section::Schedules) else {
            return div().child(empty_hint("正在加载…", cx));
        };
        if page.loading && page.rows.is_empty() {
            return div().child(empty_hint("正在加载…", cx));
        }
        if let Some(error) = &page.error {
            return div().child(card(cx).child(empty_hint(&format!("加载失败：{error}"), cx)));
        }
        if page.rows.is_empty() {
            return div().child(card(cx).child(empty_hint("暂无自动任务", cx)));
        }
        let mut list = v_flex()
            .id("schedules-list")
            .size_full()
            .overflow_y_scroll()
            .gap(px(8.));
        for (index, row) in page.rows.iter().enumerate() {
            let sid_toggle = row.id.clone();
            let sid_del = row.id.clone();
            let enabled = row.enabled.unwrap_or(true);
            let mut tags = h_flex().gap(px(6.));
            for text in &row.tags {
                tags = tags.child(tag(text.clone(), cx));
            }
            list =
                list.child(
                    card(cx)
                        .id(SharedString::from(format!("sched-{index}")))
                        .px(px(16.))
                        .py(px(12.))
                        .gap(px(4.))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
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
                                                    .truncate()
                                                    .child(row.subtitle.clone()),
                                            )
                                        }),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .gap(px(6.))
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "toggle-sched-{index}"
                                            )))
                                            .label(if enabled { "停用" } else { "启用" })
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.toggle_schedule(
                                                    sid_toggle.clone(),
                                                    !enabled,
                                                    cx,
                                                )
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "del-sched-{index}"
                                            )))
                                            .danger()
                                            .label("删除")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.delete_schedule(sid_del.clone(), cx)
                                            })),
                                        ),
                                ),
                        )
                        .when(!row.tags.is_empty(), |el| el.child(tags)),
                );
        }
        div().size_full().child(list)
    }

    pub(crate) fn render_experience_viewer_modal(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let row = self.viewing_experience.clone();
        let (id, title, subtitle, tags) = match row {
            Some(r) => (r.id, r.title, r.subtitle, r.tags),
            None => (String::new(), String::new(), String::new(), Vec::new()),
        };
        let del_id = id.clone();
        let mut tag_row = h_flex().gap(px(6.)).flex_shrink_0();
        for text in &tags {
            tag_row = tag_row.child(tag(text.clone(), cx));
        }
        div()
            .id("experience-viewer-backdrop")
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
            .on_click(cx.listener(|view, _, _, cx| view.close_experience_viewer(cx)))
            .child(
                v_flex()
                    .w(relative(0.86))
                    .max_w(px(960.))
                    .h(relative(0.78))
                    .max_h(px(680.))
                    .p(px(24.))
                    .gap(px(12.))
                    .rounded(px(theme::RADIUS_LARGE))
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .text_color(theme.foreground)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("经验详情"),
                            )
                            .child(
                                Button::new("close-exp-viewer-top")
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.close_experience_viewer(cx)
                                    })),
                            ),
                    )
                    .when(!id.is_empty(), |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(theme::FONT_SIZE_SUB))
                                .text_color(theme.muted_foreground)
                                .child(format!("ID：{id}")),
                        )
                    })
                    .when(!tags.is_empty(), |el| el.child(tag_row))
                    .child(
                        v_flex()
                            .id("exp-viewer-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .p(px(16.))
                            .gap(px(12.))
                            .rounded(px(theme::RADIUS_MEDIUM))
                            .bg(theme.background)
                            .border_1()
                            .border_color(theme.border)
                            .child(
                                div()
                                    .w_full()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(15.))
                                    .child(title),
                            )
                            .when(!subtitle.is_empty(), |el| {
                                el.child(
                                    div()
                                        .w_full()
                                        .text_size(px(theme::FONT_SIZE))
                                        .text_color(theme.muted_foreground)
                                        .child(subtitle),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .justify_end()
                            .gap(px(8.))
                            .when(!del_id.is_empty(), |el| {
                                el.child(
                                    Button::new("del-exp-from-viewer")
                                        .danger()
                                        .label("删除该经验")
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.close_experience_viewer(cx);
                                            view.delete_experience(del_id.clone(), cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("close-exp-viewer")
                                    .primary()
                                    .label("关闭")
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.close_experience_viewer(cx)
                                    })),
                            ),
                    ),
            )
    }

    pub(crate) fn render_experience_page(&self, cx: &mut Context<Self>) -> Div {
        let exp_count = self
            .pages
            .get(&Section::Experience)
            .map_or(0, |p| p.rows.len());
        let is_exp_grid = self.experience_grid_mode;
        let candidate_count = self.merge_candidate_groups;
        let has_preview = self.merge_preview_token.is_some();
        let stats_row = h_flex()
            .flex_shrink_0()
            .w_full()
            .px(px(4.))
            .py(px(2.))
            .justify_between()
            .gap(px(16.))
            .child(
                h_flex()
                    .gap(px(20.))
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(6.))
                            .child(div().size(px(6.)).rounded_full().bg(cx.theme().primary))
                            .child(
                                div()
                                    .text_size(px(theme::FONT_SIZE_SUB))
                                    .text_color(cx.theme().muted_foreground)
                                    .child("经验记录"),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::FONT_SIZE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("{exp_count} 条")),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(theme::FONT_SIZE_SUB))
                                    .text_color(cx.theme().muted_foreground)
                                    .child("相似候选"),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::FONT_SIZE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if candidate_count >= 2 {
                                        cx.theme().primary
                                    } else {
                                        cx.theme().foreground
                                    })
                                    .child(format!("{candidate_count} 组")),
                            ),
                    )
                    .when(has_preview, |el| el.child(tag("待确认合并".to_owned(), cx))),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(6.))
                    .child(
                        if is_exp_grid {
                            Button::new("exp-view-grid").primary().label("卡片")
                        } else {
                            Button::new("exp-view-grid").label("卡片")
                        }
                        .on_click(
                            cx.listener(|view, _, _, cx| view.set_experience_grid_mode(true, cx)),
                        ),
                    )
                    .child(
                        if !is_exp_grid {
                            Button::new("exp-view-list").primary().label("列表")
                        } else {
                            Button::new("exp-view-list").label("列表")
                        }
                        .on_click(
                            cx.listener(|view, _, _, cx| view.set_experience_grid_mode(false, cx)),
                        ),
                    )
                    .child(
                        Button::new("exp-merge-candidates")
                            .label("检测相似候选")
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.check_experience_merge_candidates(cx)
                            })),
                    )
                    .when(self.merge_candidates_ids.len() >= 2, |el| {
                        el.child(
                            Button::new("exp-merge-preview")
                                .label("预览首组合并")
                                .on_click(
                                    cx.listener(|view, _, _, cx| view.preview_experience_merge(cx)),
                                ),
                        )
                    })
                    .when(self.merge_preview_token.is_some(), |el| {
                        el.child(
                            Button::new("exp-merge-apply")
                                .primary()
                                .label("确认合并")
                                .on_click(
                                    cx.listener(|view, _, _, cx| view.apply_experience_merge(cx)),
                                ),
                        )
                    })
                    .when(
                        !self.merge_candidates_ids.is_empty() || self.merge_preview_token.is_some(),
                        |el| {
                            el.child(Button::new("exp-merge-exit").label("退出候选").on_click(
                                cx.listener(|view, _, _, cx| {
                                    view.clear_experience_merge_candidates(cx)
                                }),
                            ))
                        },
                    ),
            );
        let top_bar = card(cx)
            .flex_shrink_0()
            .px(px(14.))
            .py(px(10.))
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.experience_search_input)),
                    )
                    .child(
                        Button::new("exp-search-go")
                            .primary()
                            .label("检索")
                            .on_click(cx.listener(|view, _, _, cx| view.search_experience(cx))),
                    )
                    .child(Button::new("exp-search-clear").label("清空").on_click(
                        cx.listener(|view, _, window, cx| view.clear_experience_search(window, cx)),
                    ))
                    .child(
                        div()
                            .w(px(200.))
                            .flex_shrink_0()
                            .child(Input::new(&self.merge_restore_input)),
                    )
                    .child(
                        Button::new("exp-merge-restore")
                            .label("撤销")
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.restore_experience_merge(window, cx)
                            })),
                    ),
            )
            .when_some(self.merge_preview_text.clone(), |el, text| {
                let theme = cx.theme();
                el.child(
                    v_flex()
                        .w_full()
                        .gap(px(6.))
                        .p(px(10.))
                        .rounded(px(theme::RADIUS_MEDIUM))
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .justify_between()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_size(px(theme::FONT_SIZE_SUB))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.foreground)
                                        .child("合并预览（可上下滚动）"),
                                )
                                .child(
                                    Button::new("exp-merge-dismiss").label("关闭预览").on_click(
                                        cx.listener(|view, _, _, cx| {
                                            view.dismiss_experience_merge_preview(cx)
                                        }),
                                    ),
                                ),
                        )
                        .child(
                            v_flex()
                                .id("exp-merge-preview-scroll")
                                .w_full()
                                .max_h(px(180.))
                                .overflow_y_scroll()
                                .text_size(px(theme::FONT_SIZE_SUB))
                                .text_color(theme.muted_foreground)
                                .child(text),
                        ),
                )
            });
        let body = match self.pages.get(&Section::Experience) {
            None => card(cx).child(empty_hint("正在加载…", cx)),
            Some(page) if page.loading && page.rows.is_empty() => {
                card(cx).child(empty_hint("正在加载…", cx))
            }
            Some(page) if page.error.is_some() => {
                let error = page.error.clone().unwrap_or_default();
                card(cx).child(empty_hint(&format!("加载失败：{error}"), cx))
            }
            Some(page) if page.rows.is_empty() => card(cx).child(empty_hint("暂无经验记录", cx)),
            Some(page) if is_exp_grid => {
                let rows = std::rc::Rc::clone(&page.rows);
                let cols = 3usize;
                let row_count = rows.len().div_ceil(cols);
                let list = uniform_list(
                    "experience-grid-vlist",
                    row_count,
                    cx.processor(move |_view, range: std::ops::Range<usize>, _window, cx| {
                        let mut out = Vec::with_capacity(range.len());
                        for row_idx in range {
                            let start = row_idx * cols;
                            let end = (start + cols).min(rows.len());
                            let mut grid_row = h_flex().w_full().pb(px(12.)).gap(px(12.));
                            for (col_idx, row) in rows[start..end].iter().enumerate() {
                                let index = start + col_idx;
                                let id = row.id.clone();
                                let row_for_view = row.clone();
                                grid_row = grid_row.child(
                                    card(cx)
                                        .id(SharedString::from(format!("exp-card-{index}")))
                                        .flex_1()
                                        .min_w_0()
                                        .h(px(148.))
                                        .p(px(16.))
                                        .gap(px(8.))
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .hover(|style| style.bg(cx.theme().secondary))
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.open_experience_viewer(row_for_view.clone(), cx)
                                        }))
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .gap(px(6.))
                                                .child(
                                                    div()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .truncate()
                                                        .child(row.title.clone()),
                                                )
                                                .when(!row.subtitle.is_empty(), |el| {
                                                    el.child(
                                                        div()
                                                            .text_size(px(theme::FONT_SIZE_SUB))
                                                            .text_color(cx.theme().muted_foreground)
                                                            .truncate()
                                                            .child(row.subtitle.clone()),
                                                    )
                                                }),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .pt(px(8.))
                                                .border_t_1()
                                                .border_color(cx.theme().border)
                                                .justify_between()
                                                .gap(px(8.))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(px(theme::FONT_SIZE_SUB))
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child("点击查看全文"),
                                                )
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "del-exp-g-{index}"
                                                    )))
                                                    .label("删除")
                                                    .on_click(cx.listener(move |view, _, _, cx| {
                                                        cx.stop_propagation();
                                                        view.delete_experience(id.clone(), cx)
                                                    })),
                                                ),
                                        ),
                                );
                            }
                            for _ in (end - start)..cols {
                                grid_row = grid_row.child(div().flex_1().min_w_0());
                            }
                            out.push(grid_row);
                        }
                        out
                    }),
                )
                .size_full();
                div().flex_1().min_h_0().overflow_hidden().child(list)
            }
            Some(page) => {
                let rows = std::rc::Rc::clone(&page.rows);
                let list = uniform_list(
                    "experience-list-vlist",
                    rows.len(),
                    cx.processor(move |_view, range: std::ops::Range<usize>, _window, cx| {
                        let mut out = Vec::with_capacity(range.len());
                        for index in range {
                            let row = &rows[index];
                            let id = row.id.clone();
                            let row_for_view = row.clone();
                            out.push(
                                div().w_full().pb(px(8.)).child(
                                    card(cx)
                                        .id(SharedString::from(format!("exp-{index}")))
                                        .px(px(16.))
                                        .py(px(12.))
                                        .h(px(68.))
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .hover(|style| style.bg(cx.theme().secondary))
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.open_experience_viewer(row_for_view.clone(), cx)
                                        }))
                                        .child(
                                            h_flex()
                                                .h_full()
                                                .items_center()
                                                .gap(px(12.))
                                                .child(
                                                    v_flex()
                                                        .flex_1()
                                                        .min_w_0()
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
                                                                    .text_size(px(
                                                                        theme::FONT_SIZE_SUB,
                                                                    ))
                                                                    .text_color(
                                                                        cx.theme().muted_foreground,
                                                                    )
                                                                    .truncate()
                                                                    .child(row.subtitle.clone()),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    div().flex_shrink_0().child(
                                                        Button::new(SharedString::from(format!(
                                                            "del-exp-{index}"
                                                        )))
                                                        .label("删除")
                                                        .on_click(cx.listener(
                                                            move |view, _, _, cx| {
                                                                cx.stop_propagation();
                                                                view.delete_experience(
                                                                    id.clone(),
                                                                    cx,
                                                                )
                                                            },
                                                        )),
                                                    ),
                                                ),
                                        ),
                                ),
                            );
                        }
                        out
                    }),
                )
                .size_full();
                div().flex_1().min_h_0().overflow_hidden().child(list)
            }
        };
        v_flex()
            .size_full()
            .gap(px(12.))
            .child(stats_row)
            .child(top_bar)
            .child(body)
    }

    pub(crate) fn render_settings_page(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let backend = self
            .client
            .as_ref()
            .map(|c| c.base_url().to_owned())
            .unwrap_or_else(|| "未连接".to_owned());
        let theme_label = if self.dark {
            "深色（Salt Dark）"
        } else {
            "浅色（Salt Light）"
        };
        let appearance_card = card(cx).p(px(16.)).child(
            h_flex()
                .justify_between()
                .gap(px(12.))
                .child(
                    v_flex()
                        .gap(px(2.))
                        .child(div().font_weight(FontWeight::MEDIUM).child("外观与主题"))
                        .child(
                            div()
                                .text_size(px(theme::FONT_SIZE_SUB))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("当前：{theme_label}")),
                        ),
                )
                .child(
                    Button::new("settings-toggle-theme")
                        .label(if self.dark {
                            "切换为浅色"
                        } else {
                            "切换为深色"
                        })
                        .on_click(cx.listener(|view, _, _, cx| view.toggle_theme(cx))),
                ),
        );
        let version_card = card(cx).p(px(16.)).child(
            h_flex()
                .justify_between()
                .gap(px(12.))
                .child(
                    v_flex()
                        .gap(px(2.))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!("灵枢 SpiritScout v{}", crate::VERSION)),
                        )
                        .child(
                            div()
                                .text_size(px(theme::FONT_SIZE_SUB))
                                .text_color(cx.theme().muted_foreground)
                                .child(self.update_status.clone()),
                        ),
                )
                .child(
                    Button::new("check-updates")
                        .label("检查更新")
                        .on_click(cx.listener(|view, _, _, cx| view.check_updates(cx))),
                ),
        );
        let backend_card = card(cx)
            .p(px(16.))
            .gap(px(8.))
            .child(div().font_weight(FontWeight::MEDIUM).child("后端连接"))
            .child(
                div()
                    .text_size(px(theme::FONT_SIZE_SUB))
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("当前连接：{backend}")),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(div().flex_1().child(Input::new(&self.remote_url)))
                    .child(
                        Button::new("settings-connect-remote")
                            .label("连接远程")
                            .on_click(cx.listener(|view, _, _, cx| view.connect_remote(cx))),
                    )
                    .child(
                        Button::new("settings-reconnect-local")
                            .label("切回本机")
                            .on_click(cx.listener(|view, _, _, cx| view.reconnect_local(cx))),
                    ),
            );
        let api_console_card = card(cx)
            .p(px(16.))
            .gap(px(8.))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child("高级 API 调试控制台"),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(div().w(px(100.)).child(Input::new(&self.api_method_input)))
                    .child(div().flex_1().child(Input::new(&self.api_path_input)))
                    .child(
                        Button::new("send-api-request")
                            .primary()
                            .label("发送请求")
                            .on_click(cx.listener(|view, _, _, cx| view.send_api_request(cx))),
                    ),
            )
            .child(Input::new(&self.api_body_input))
            .when_some(self.api_response.clone(), |el, resp| {
                el.child(
                    div()
                        .p(px(10.))
                        .rounded(px(theme::RADIUS_MEDIUM))
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .child(resp),
                )
            });
        let storage_card = card(cx)
            .p(px(16.))
            .gap(px(8.))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child("会话存储检查与清理"),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.storage_session_input)),
                    )
                    .child(
                        Button::new("inspect-storage")
                            .label("查看占用")
                            .on_click(cx.listener(|view, _, _, cx| view.inspect_storage(cx))),
                    )
                    .child(
                        Button::new("cleanup-storage")
                            .danger()
                            .label("清理缓存与库")
                            .on_click(cx.listener(|view, _, _, cx| view.cleanup_storage(cx))),
                    ),
            )
            .when_some(self.storage_result.clone(), |el, res| {
                el.child(
                    div()
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .text_color(cx.theme().muted_foreground)
                        .child(res),
                )
            });
        v_flex()
            .id("settings-page")
            .size_full()
            .overflow_y_scroll()
            .gap(px(12.))
            .child(section_title("外观与版本", cx))
            .child(appearance_card)
            .child(version_card)
            .child(section_title("连接与运维", cx))
            .child(backend_card)
            .child(storage_card)
            .child(api_console_card)
            .child(section_title("系统资源监控", cx))
            .child(self.render_metrics_card(cx))
    }
}
