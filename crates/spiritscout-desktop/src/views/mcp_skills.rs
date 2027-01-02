// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! MCP 服务、Skill 知识库编辑器与本机工具页面。

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, Textarea},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::nav::Section;
use crate::shell;
use crate::theme;

use super::common::{card, empty_hint, tag};

impl AppView {
    pub(crate) fn render_mcp_editor_modal(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (orig_name, version, mcp_name_input, mcp_editor) = {
            let ms = self.mcp_skills.read(cx);
            let (orig_name, version) = ms.editing_mcp.clone().unwrap_or_default();
            (
                orig_name,
                version,
                ms.mcp_name_input.clone(),
                ms.mcp_editor.clone(),
            )
        };
        let title = if orig_name.is_empty() {
            "新建 MCP 服务".to_owned()
        } else {
            format!("编辑 MCP：{orig_name} (v{version})")
        };
        div()
            .id("mcp-editor-backdrop")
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
            .on_click(cx.listener(|view, _, _, cx| view.close_mcp_editor(cx)))
            .child(
                v_flex()
                    .w(relative(0.88))
                    .max_w(px(1080.))
                    .h(relative(0.86))
                    .max_h(px(780.))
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
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                Button::new("close-mcp-editor-top")
                                    .icon(IconName::Close)
                                    .on_click(
                                        cx.listener(|view, _, _, cx| view.close_mcp_editor(cx)),
                                    ),
                            ),
                    )
                    .child(div().flex_shrink_0().child(Input::new(&mcp_name_input)))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .child(Textarea::new(&mcp_editor).h(relative(1.))),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                Button::new("close-mcp-editor").label("关闭").on_click(
                                    cx.listener(|view, _, _, cx| view.close_mcp_editor(cx)),
                                ),
                            )
                            .child(
                                Button::new("save-mcp-editor")
                                    .primary()
                                    .label("保存")
                                    .on_click(
                                        cx.listener(|view, _, _, cx| view.save_mcp_editor(cx)),
                                    ),
                            ),
                    ),
            )
    }

    pub(crate) fn render_mcp_page(&self, cx: &mut Context<Self>) -> Div {
        let top_bar = card(cx).p(px(12.)).child(
            h_flex()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .text_color(cx.theme().muted_foreground)
                        .child("新启动会话生效；不会热替换正在执行的 MCP 连接"),
                )
                .child(
                    Button::new("new-mcp")
                        .primary()
                        .icon(IconName::Plus)
                        .label("新建 MCP")
                        .on_click(
                            cx.listener(|view, _, window, cx| view.open_mcp_creator(window, cx)),
                        ),
                ),
        );
        let body = match self.pages.get(&Section::Mcp) {
            None => card(cx).child(empty_hint("正在加载…", cx)),
            Some(page) if page.loading && page.rows.is_empty() => {
                card(cx).child(empty_hint("正在加载…", cx))
            }
            Some(page) if page.error.is_some() => {
                let err = page.error.clone().unwrap_or_default();
                card(cx).child(empty_hint(&format!("加载失败：{err}"), cx))
            }
            Some(page) if page.rows.is_empty() => {
                card(cx).child(empty_hint("暂无已配置的 MCP 服务", cx))
            }
            Some(page) => {
                let mut list = v_flex()
                    .id("mcp-list")
                    .size_full()
                    .overflow_y_scroll()
                    .gap(px(8.));
                for (index, row) in page.rows.iter().enumerate() {
                    let name_edit = row.id.clone();
                    let name_toggle = row.id.clone();
                    let name_del = row.id.clone();
                    let ver = row.version.unwrap_or(0);
                    let enabled = row.enabled.unwrap_or(true);
                    let mut tags = h_flex().gap(px(6.));
                    for text in &row.tags {
                        tags = tags.child(tag(text.clone(), cx));
                    }
                    list = list.child(
                        card(cx)
                            .id(SharedString::from(format!("mcp-{index}")))
                            .px(px(16.))
                            .py(px(12.))
                            .gap(px(6.))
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
                                                    "edit-mcp-{index}"
                                                )))
                                                .label("编辑")
                                                .on_click(cx.listener(
                                                    move |view, _, window, cx| {
                                                        view.open_mcp_editor(
                                                            name_edit.clone(),
                                                            window,
                                                            cx,
                                                        )
                                                    },
                                                )),
                                            )
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "toggle-mcp-{index}"
                                                )))
                                                .label(if enabled { "停用" } else { "启用" })
                                                .on_click(cx.listener(move |view, _, _, cx| {
                                                    view.toggle_mcp(
                                                        name_toggle.clone(),
                                                        ver,
                                                        !enabled,
                                                        cx,
                                                    )
                                                })),
                                            )
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "del-mcp-{index}"
                                                )))
                                                .danger()
                                                .label("删除")
                                                .on_click(cx.listener(move |view, _, _, cx| {
                                                    view.delete_mcp(name_del.clone(), ver, cx)
                                                })),
                                            ),
                                    ),
                            )
                            .when(!row.tags.is_empty(), |el| el.child(tags)),
                    );
                }
                div().flex_1().min_h_0().child(list)
            }
        };
        v_flex().size_full().gap(px(12.)).child(top_bar).child(body)
    }

    pub(crate) fn render_skill_editor_modal(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (skill_id, version, path, preview, skill_editor) = {
            let ms = self.mcp_skills.read(cx);
            let (skill_id, version, path) = ms.editing_skill.clone().unwrap_or_default();
            (
                skill_id,
                version,
                path,
                ms.skill_preview_mode,
                ms.skill_editor.clone(),
            )
        };
        let full_text = skill_editor.read(cx).value().to_string();
        let header_title = if preview {
            format!("浏览 Skill：{skill_id} ({path} · v{version})")
        } else {
            format!("编辑 Skill：{skill_id} ({path} · v{version})")
        };
        let body = if preview {
            v_flex()
                .id("skill-reader-scroll")
                .size_full()
                .overflow_y_scroll()
                .p(px(16.))
                .rounded(px(theme::RADIUS_MEDIUM))
                .bg(theme.background)
                .border_1()
                .border_color(theme.border)
                .text_size(px(theme::FONT_SIZE))
                .child(div().w_full().child(full_text))
                .into_any_element()
        } else {
            Textarea::new(&skill_editor)
                .h(relative(1.))
                .into_any_element()
        };
        div()
            .id("skill-editor-backdrop")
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
            .on_click(cx.listener(|view, _, _, cx| view.close_skill_editor(cx)))
            .child(
                v_flex()
                    .w(relative(0.9))
                    .max_w(px(1120.))
                    .h(relative(0.88))
                    .max_h(px(820.))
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
                                    .child(header_title),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .gap(px(8.))
                                    .child(
                                        Button::new("toggle-skill-preview")
                                            .label(if preview {
                                                "切换到编辑"
                                            } else {
                                                "全文浏览"
                                            })
                                            .on_click(cx.listener(|view, _, _, cx| {
                                                view.toggle_skill_preview_mode(cx)
                                            })),
                                    )
                                    .child(
                                        Button::new("close-skill-editor-top")
                                            .icon(IconName::Close)
                                            .on_click(cx.listener(|view, _, _, cx| {
                                                view.close_skill_editor(cx)
                                            })),
                                    ),
                            ),
                    )
                    .child(div().flex_1().min_h_0().child(body))
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .justify_end()
                            .gap(px(8.))
                            .child(Button::new("close-skill-editor").label("关闭").on_click(
                                cx.listener(|view, _, _, cx| view.close_skill_editor(cx)),
                            ))
                            .when(!preview, |el| {
                                el.child(
                                    Button::new("save-skill-editor")
                                        .primary()
                                        .label("保存")
                                        .on_click(
                                            cx.listener(|view, _, _, cx| {
                                                view.save_skill_editor(cx)
                                            }),
                                        ),
                                )
                            }),
                    ),
            )
    }

    pub(crate) fn render_skills_page(&self, cx: &mut Context<Self>) -> Div {
        let count = self.pages.get(&Section::Skills).map_or(0, |p| p.rows.len());
        let (is_grid, skill_query) = {
            let ms = self.mcp_skills.read(cx);
            (ms.skill_grid_mode, ms.skill_query.clone())
        };
        let search_bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().flex_1().child(Input::new(&skill_query)))
                .child(tag(format!("共 {count} 项"), cx))
                .child(
                    if is_grid {
                        Button::new("skill-view-grid").primary().label("卡片")
                    } else {
                        Button::new("skill-view-grid").label("卡片")
                    }
                    .on_click(cx.listener(|view, _, _, cx| view.set_skill_grid_mode(true, cx))),
                )
                .child(
                    if !is_grid {
                        Button::new("skill-view-list").primary().label("列表")
                    } else {
                        Button::new("skill-view-list").label("列表")
                    }
                    .on_click(cx.listener(|view, _, _, cx| view.set_skill_grid_mode(false, cx))),
                )
                .child(
                    Button::new("search-skills")
                        .primary()
                        .label("查询")
                        .on_click(cx.listener(|view, _, _, cx| view.load_skills(cx))),
                ),
        );
        let body = match self.pages.get(&Section::Skills) {
            None => card(cx).child(empty_hint("正在加载…", cx)),
            Some(page) if page.loading && page.rows.is_empty() => {
                card(cx).child(empty_hint("正在加载…", cx))
            }
            Some(page) if page.error.is_some() => {
                let err = page.error.clone().unwrap_or_default();
                card(cx).child(empty_hint(&format!("加载失败：{err}"), cx))
            }
            Some(page) if page.rows.is_empty() => {
                card(cx).child(empty_hint("未找到匹配 Skill", cx))
            }
            Some(page) if !is_grid => {
                let rows = std::rc::Rc::clone(&page.rows);
                let list = uniform_list(
                    "skills-list-vlist",
                    rows.len(),
                    cx.processor(move |_view, range: std::ops::Range<usize>, _window, cx| {
                        let mut out = Vec::with_capacity(range.len());
                        for index in range {
                            let row = &rows[index];
                            let sid_view = row.id.clone();
                            let sid_edit = row.id.clone();
                            let sid_export = row.id.clone();
                            let sid_toggle = row.id.clone();
                            let sid_del = row.id.clone();
                            let ver = row.version.unwrap_or(0);
                            let enabled = row.enabled.unwrap_or(true);
                            let mut tags = h_flex().gap(px(6.));
                            for text in &row.tags {
                                tags = tags.child(tag(text.clone(), cx));
                            }
                            out.push(
                                div().w_full().pb(px(8.)).child(
                                    card(cx)
                                        .id(SharedString::from(format!("skill-row-{index}")))
                                        .px(px(16.))
                                        .py(px(12.))
                                        .h(px(72.))
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .hover(|style| style.bg(cx.theme().secondary))
                                        .on_click(cx.listener(move |view, _, window, cx| {
                                            view.open_skill_viewer(sid_view.clone(), window, cx)
                                        }))
                                        .child(
                                            h_flex()
                                                .h_full()
                                                .items_center()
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
                                                    h_flex()
                                                        .flex_shrink_0()
                                                        .gap(px(6.))
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!("edit-skill-r-{index}"),
                                                            ))
                                                            .label("编辑")
                                                            .on_click(cx.listener(
                                                                move |view, _, window, cx| {
                                                                    cx.stop_propagation();
                                                                    view.open_skill_editor(
                                                                        sid_edit.clone(),
                                                                        window,
                                                                        cx,
                                                                    )
                                                                },
                                                            )),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!("export-skill-r-{index}"),
                                                            ))
                                                            .label("导出")
                                                            .on_click(cx.listener(
                                                                move |view, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    view.export_skill(
                                                                        sid_export.clone(),
                                                                        cx,
                                                                    )
                                                                },
                                                            )),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!("toggle-skill-r-{index}"),
                                                            ))
                                                            .label(if enabled {
                                                                "停用"
                                                            } else {
                                                                "启用"
                                                            })
                                                            .on_click(cx.listener(
                                                                move |view, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    view.toggle_skill(
                                                                        sid_toggle.clone(),
                                                                        ver,
                                                                        !enabled,
                                                                        cx,
                                                                    )
                                                                },
                                                            )),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!("del-skill-r-{index}"),
                                                            ))
                                                            .danger()
                                                            .label("删除")
                                                            .on_click(cx.listener(
                                                                move |view, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    view.delete_skill(
                                                                        sid_del.clone(),
                                                                        ver,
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
            Some(page) => {
                let rows = std::rc::Rc::clone(&page.rows);
                let cols = 3usize;
                let row_count = rows.len().div_ceil(cols);
                let list = uniform_list(
                    "skills-grid-vlist",
                    row_count,
                    cx.processor(move |_view, range: std::ops::Range<usize>, _window, cx| {
                        let mut out = Vec::with_capacity(range.len());
                        for row_idx in range {
                            let start = row_idx * cols;
                            let end = (start + cols).min(rows.len());
                            let mut grid_row = h_flex().w_full().pb(px(12.)).gap(px(12.));
                            for (col_idx, row) in rows[start..end].iter().enumerate() {
                                let index = start + col_idx;
                                let sid_view = row.id.clone();
                                let sid_edit = row.id.clone();
                                let sid_export = row.id.clone();
                                let sid_toggle = row.id.clone();
                                let sid_del = row.id.clone();
                                let ver = row.version.unwrap_or(0);
                                let enabled = row.enabled.unwrap_or(true);
                                let mut tags = h_flex().gap(px(6.));
                                for text in row.tags.iter().take(3) {
                                    tags = tags.child(tag(text.clone(), cx));
                                }
                                grid_row = grid_row.child(
                                    card(cx)
                                        .id(SharedString::from(format!("skill-{index}")))
                                        .flex_1()
                                        .min_w_0()
                                        .h(px(172.))
                                        .p(px(16.))
                                        .gap(px(10.))
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .hover(|style| style.bg(cx.theme().secondary))
                                        .on_click(cx.listener(move |view, _, window, cx| {
                                            view.open_skill_viewer(sid_view.clone(), window, cx)
                                        }))
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .gap(px(6.))
                                                .child(
                                                    div()
                                                        .truncate()
                                                        .text_size(px(15.))
                                                        .font_weight(FontWeight::SEMIBOLD)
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
                                                })
                                                .when(!row.tags.is_empty(), |el| el.child(tags)),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .pt(px(10.))
                                                .border_t_1()
                                                .border_color(cx.theme().border)
                                                .justify_between()
                                                .gap(px(6.))
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "toggle-skill-{index}"
                                                    )))
                                                    .label(if enabled {
                                                        "停用"
                                                    } else {
                                                        "启用"
                                                    })
                                                    .on_click(cx.listener(move |view, _, _, cx| {
                                                        cx.stop_propagation();
                                                        view.toggle_skill(
                                                            sid_toggle.clone(),
                                                            ver,
                                                            !enabled,
                                                            cx,
                                                        )
                                                    })),
                                                )
                                                .child(
                                                    h_flex()
                                                        .flex_shrink_0()
                                                        .gap(px(6.))
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!("edit-skill-{index}"),
                                                            ))
                                                            .label("编辑")
                                                            .on_click(cx.listener(
                                                                move |view, _, window, cx| {
                                                                    cx.stop_propagation();
                                                                    view.open_skill_editor(
                                                                        sid_edit.clone(),
                                                                        window,
                                                                        cx,
                                                                    )
                                                                },
                                                            )),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!("export-skill-{index}"),
                                                            ))
                                                            .label("导出")
                                                            .on_click(cx.listener(
                                                                move |view, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    view.export_skill(
                                                                        sid_export.clone(),
                                                                        cx,
                                                                    )
                                                                },
                                                            )),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(
                                                                format!("del-skill-{index}"),
                                                            ))
                                                            .danger()
                                                            .label("删除")
                                                            .on_click(cx.listener(
                                                                move |view, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    view.delete_skill(
                                                                        sid_del.clone(),
                                                                        ver,
                                                                        cx,
                                                                    )
                                                                },
                                                            )),
                                                        ),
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
        };
        v_flex()
            .size_full()
            .gap(px(12.))
            .child(search_bar)
            .child(body)
    }

    pub(crate) fn render_local_tools_page(&self, cx: &mut Context<Self>) -> Div {
        let bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .text_color(cx.theme().muted_foreground)
                        .child("管理本机工具索引与临时暂存目录"),
                )
                .child(
                    Button::new("refresh-local-tools")
                        .primary()
                        .label("刷新索引")
                        .on_click(cx.listener(|view, _, _, cx| view.refresh_local_tools(cx))),
                )
                .child(
                    Button::new("cleanup-local-tools")
                        .danger()
                        .label("清理暂存")
                        .on_click(cx.listener(|view, _, _, cx| view.cleanup_local_tools(cx))),
                ),
        );
        let body = div()
            .flex_1()
            .min_h_0()
            .child(self.render_resource_page(Section::LocalTools, cx));
        v_flex().size_full().gap(px(12.)).child(bar).child(body)
    }
}
