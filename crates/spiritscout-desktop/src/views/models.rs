// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 模型、供应商与智能体编队页面。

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
use crate::theme;

use super::common::{card, empty_hint, section_title, tag};

impl AppView {
    pub(crate) fn render_models_page(&self, cx: &mut Context<Self>) -> Div {
        let (
            editing,
            provider_name,
            provider_base_url,
            provider_api_key,
            providers,
            naming_input,
            naming_chain,
            new_model_provider,
            new_model_id,
        ) = {
            let m = self.models.read(cx);
            (
                m.editing_provider.is_some(),
                m.provider_name.clone(),
                m.provider_base_url.clone(),
                m.provider_api_key.clone(),
                m.providers.clone(),
                m.naming_input.clone(),
                m.naming_chain.clone(),
                m.new_model_provider.clone(),
                m.new_model_id.clone(),
            )
        };
        let provider_bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().w(px(160.)).child(Input::new(&provider_name)))
                .child(div().flex_1().child(Input::new(&provider_base_url)))
                .child(div().w(px(160.)).child(Input::new(&provider_api_key)))
                .child(
                    Button::new("add-provider")
                        .primary()
                        .label(if editing {
                            "保存修改"
                        } else {
                            "添加供应商"
                        })
                        .on_click(cx.listener(|view, _, window, cx| view.add_provider(window, cx))),
                )
                .when(editing, |el| {
                    el.child(Button::new("cancel-edit-provider").label("取消").on_click(
                        cx.listener(|view, _, window, cx| view.cancel_edit_provider(window, cx)),
                    ))
                }),
        );

        let has_providers = !providers.is_empty();
        let mut providers_section = v_flex().gap(px(6.));
        if has_providers {
            for (index, row) in providers.iter().enumerate() {
                let name_edit = row.title.clone();
                let url_edit = row.subtitle.clone();
                let name_quota = row.title.clone();
                let name_oauth = row.title.clone();
                let name_poll = row.title.clone();
                let name_logout = row.title.clone();
                let name_fetch = row.title.clone();
                let name_del = row.title.clone();
                let mut tags = h_flex().gap(px(6.));
                for text in &row.tags {
                    tags = tags.child(tag(text.clone(), cx));
                }
                providers_section = providers_section.child(
                    card(cx)
                        .id(SharedString::from(format!("provider-{index}")))
                        .px(px(16.))
                        .py(px(10.))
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
                                    Button::new(SharedString::from(format!(
                                        "oauth-provider-{index}"
                                    )))
                                    .label("OAuth")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.oauth_start_provider(name_oauth.clone(), cx)
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("oauth-poll-{index}")))
                                        .label("轮询")
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.oauth_poll_provider(name_poll.clone(), cx)
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "oauth-logout-{index}"
                                    )))
                                    .label("登出")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.oauth_logout_provider(name_logout.clone(), cx)
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "quota-provider-{index}"
                                    )))
                                    .label("查询额度")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.query_provider_quota(name_quota.clone(), cx)
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "fetch-provider-{index}"
                                    )))
                                    .label("拉取模型")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.fetch_provider_models(name_fetch.clone(), cx)
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "edit-provider-{index}"
                                    )))
                                    .label("编辑")
                                    .on_click(cx.listener(move |view, _, window, cx| {
                                        view.start_edit_provider(
                                            name_edit.clone(),
                                            url_edit.clone(),
                                            window,
                                            cx,
                                        )
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "del-provider-{index}"
                                    )))
                                    .danger()
                                    .label("删除")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.delete_provider(name_del.clone(), cx)
                                    })),
                                ),
                        )
                        .when(!row.tags.is_empty(), |el| el.child(tags)),
                );
            }
        }

        let naming_bar = card(cx)
            .p(px(12.))
            .gap(px(6.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(div().flex_1().child(Input::new(&naming_input)))
                    .child(
                        Button::new("save-naming-chain")
                            .label("保存命名链")
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.save_naming_chain(window, cx)
                            })),
                    ),
            )
            .when(!naming_chain.is_empty(), |el| {
                el.child(
                    div()
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("当前命名链：{}", naming_chain.join(" → "))),
                )
            });

        let model_bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().w(px(200.)).child(Input::new(&new_model_provider)))
                .child(div().flex_1().child(Input::new(&new_model_id)))
                .child(
                    Button::new("add-model")
                        .label("添加模型")
                        .on_click(cx.listener(|view, _, window, cx| view.add_model(window, cx))),
                ),
        );
        let models_list = match self.pages.get(&Section::Models) {
            None => card(cx).child(empty_hint("正在加载…", cx)),
            Some(page) if page.loading && page.rows.is_empty() => {
                card(cx).child(empty_hint("正在加载…", cx))
            }
            Some(page) if page.error.is_some() => {
                let err = page.error.clone().unwrap_or_default();
                card(cx).child(empty_hint(&format!("加载失败：{err}"), cx))
            }
            Some(page) if page.rows.is_empty() => card(cx).child(empty_hint("暂无已注册模型", cx)),
            Some(page) => {
                let mut list = v_flex().gap(px(8.));
                for (index, row) in page.rows.iter().enumerate() {
                    let model_label = row.title.clone();
                    let test_key = row.id.clone();
                    let del_key = row.id.clone();
                    let mut tags = h_flex().gap(px(6.));
                    for text in &row.tags {
                        tags = tags.child(tag(text.clone(), cx));
                    }
                    list =
                        list.child(
                            card(cx)
                                .id(SharedString::from(format!("model-{index}")))
                                .px(px(16.))
                                .py(px(12.))
                                .gap(px(6.))
                                .child(
                                    h_flex()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(model_label),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "test-model-{index}"
                                            )))
                                            .label("测试连通性")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.test_model(test_key.clone(), cx)
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "del-model-{index}"
                                            )))
                                            .danger()
                                            .label("删除")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.delete_model(del_key.clone(), cx)
                                            })),
                                        ),
                                )
                                .when(!row.tags.is_empty(), |el| el.child(tags)),
                        );
                }
                list
            }
        };
        div().size_full().child(
            v_flex()
                .id("models-page-scroll")
                .size_full()
                .overflow_y_scroll()
                .gap(px(12.))
                .child(section_title("供应商配置", cx))
                .child(provider_bar)
                .when(has_providers, |el| el.child(providers_section))
                .child(section_title("会话命名链", cx))
                .child(naming_bar)
                .child(section_title("已注册模型", cx))
                .child(model_bar)
                .child(models_list),
        )
    }

    pub(crate) fn render_agents_page(&self, cx: &mut Context<Self>) -> Div {
        let (agent_model_input, agent_assignments) = {
            let m = self.models.read(cx);
            (m.agent_model_input.clone(), m.agent_assignments.clone())
        };
        let model_bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().flex_1().child(Input::new(&agent_model_input)))
                .child(
                    div()
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .text_color(cx.theme().muted_foreground)
                        .child("在下方行点击「指派」写入该模型，点「清除」恢复默认"),
                ),
        );
        let body = match self.pages.get(&Section::Agents) {
            None => card(cx).child(empty_hint("正在加载…", cx)),
            Some(page) if page.loading && page.rows.is_empty() => {
                card(cx).child(empty_hint("正在加载…", cx))
            }
            Some(page) if page.error.is_some() => {
                let err = page.error.clone().unwrap_or_default();
                card(cx).child(empty_hint(&format!("加载失败：{err}"), cx))
            }
            Some(page) if page.rows.is_empty() => card(cx).child(empty_hint("暂无智能体定义", cx)),
            Some(page) => {
                let mut list = v_flex()
                    .id("agents-list")
                    .size_full()
                    .overflow_y_scroll()
                    .gap(px(12.));
                let cols = 3usize;
                for (row_idx, chunk) in page.rows.chunks(cols).enumerate() {
                    let mut grid_row = h_flex().w_full().gap(px(12.)).items_stretch();
                    for (col_idx, row) in chunk.iter().enumerate() {
                        let index = row_idx * cols + col_idx;
                        let key_assign = row.id.clone();
                        let key_clear = row.id.clone();
                        let assigned = agent_assignments.get(&row.id).cloned().unwrap_or_default();
                        let mut tags = h_flex().flex_wrap().gap(px(6.));
                        if !assigned.is_empty() {
                            tags = tags.child(tag(format!("已指派: {assigned}"), cx));
                        }
                        for text in &row.tags {
                            tags = tags.child(tag(text.clone(), cx));
                        }
                        grid_row = grid_row.child(
                            card(cx)
                                .id(SharedString::from(format!("agent-{index}")))
                                .flex_1()
                                .min_w_0()
                                .p(px(16.))
                                .gap(px(10.))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(6.))
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(8.))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(px(15.))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .child(row.title.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .text_size(px(theme::FONT_SIZE_SUB))
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(row.id.clone()),
                                                ),
                                        )
                                        .when(!row.subtitle.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .text_size(px(theme::FONT_SIZE_SUB))
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(row.subtitle.clone()),
                                            )
                                        })
                                        .when(!assigned.is_empty() || !row.tags.is_empty(), |el| {
                                            el.child(tags)
                                        }),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .pt(px(10.))
                                        .border_t_1()
                                        .border_color(cx.theme().border)
                                        .justify_end()
                                        .gap(px(8.))
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "clear-agent-{index}"
                                            )))
                                            .label("清除")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.assign_agent_model(
                                                    key_clear.clone(),
                                                    String::new(),
                                                    cx,
                                                );
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "assign-agent-{index}"
                                            )))
                                            .primary()
                                            .label("指派模型")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                let model = view
                                                    .models
                                                    .read(cx)
                                                    .agent_model_input
                                                    .read(cx)
                                                    .value()
                                                    .trim()
                                                    .to_owned();
                                                view.assign_agent_model(
                                                    key_assign.clone(),
                                                    model,
                                                    cx,
                                                );
                                            })),
                                        ),
                                ),
                        );
                    }
                    // 末尾不足 3 列时补透明占位，保持等宽网格对齐
                    for _ in chunk.len()..cols {
                        grid_row = grid_row.child(div().flex_1().min_w_0());
                    }
                    list = list.child(grid_row);
                }
                div().flex_1().min_h_0().child(list)
            }
        };
        v_flex()
            .size_full()
            .gap(px(12.))
            .child(model_bar)
            .child(body)
    }
}
