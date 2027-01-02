// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 代理池与浏览器账号页面。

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

use super::common::{card, empty_hint, section_title};

impl AppView {
    pub(crate) fn render_proxies_page(&self, cx: &mut Context<Self>) -> Div {
        let (proxy_sub_name, proxy_sub_url, proxy_import_input) = {
            let n = self.network.read(cx);
            (
                n.proxy_sub_name.clone(),
                n.proxy_sub_url.clone(),
                n.proxy_import_input.clone(),
            )
        };
        let bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().w(px(180.)).child(Input::new(&proxy_sub_name)))
                .child(div().flex_1().child(Input::new(&proxy_sub_url)))
                .child(
                    Button::new("proxy-subscribe")
                        .primary()
                        .label("添加订阅")
                        .on_click(
                            cx.listener(|view, _, window, cx| view.proxy_subscribe(window, cx)),
                        ),
                )
                .child(
                    Button::new("proxy-refresh")
                        .label("刷新订阅")
                        .on_click(cx.listener(|view, _, _, cx| view.proxy_quick_op("refresh", cx))),
                )
                .child(
                    Button::new("proxy-benchmark").label("测速").on_click(
                        cx.listener(|view, _, _, cx| view.proxy_quick_op("benchmark", cx)),
                    ),
                )
                .child(
                    Button::new("proxy-cancel-bench")
                        .label("取消测速")
                        .on_click(cx.listener(|view, _, _, cx| view.proxy_cancel_benchmark(cx))),
                ),
        );
        let import_bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().flex_1().child(Input::new(&proxy_import_input)))
                .child(
                    Button::new("proxy-import-nodes")
                        .label("导入节点")
                        .on_click(
                            cx.listener(|view, _, window, cx| view.proxy_import_nodes(window, cx)),
                        ),
                ),
        );
        let body = div()
            .flex_1()
            .min_h_0()
            .child(self.render_resource_page(Section::Proxies, cx));
        v_flex()
            .size_full()
            .gap(px(12.))
            .child(section_title("订阅与测速", cx))
            .child(bar)
            .child(section_title("手动导入节点", cx))
            .child(import_bar)
            .child(section_title("代理节点列表", cx))
            .child(body)
    }

    pub(crate) fn render_browser_accounts_page(&self, cx: &mut Context<Self>) -> Div {
        let (bacc_key_input, bacc_name_input, bacc_origin_input) = {
            let n = self.network.read(cx);
            (
                n.bacc_key_input.clone(),
                n.bacc_name_input.clone(),
                n.bacc_origin_input.clone(),
            )
        };
        let create_bar =
            card(cx).p(px(12.)).child(
                h_flex()
                    .gap(px(8.))
                    .child(div().w(px(180.)).child(Input::new(&bacc_key_input)))
                    .child(div().w(px(180.)).child(Input::new(&bacc_name_input)))
                    .child(div().flex_1().child(Input::new(&bacc_origin_input)))
                    .child(
                        Button::new("save-bacc")
                            .primary()
                            .label("保存账号")
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.save_browser_account(window, cx)
                            })),
                    ),
            );
        let body = match self.pages.get(&Section::BrowserAccounts) {
            None => card(cx).child(empty_hint("正在加载…", cx)),
            Some(page) if page.loading && page.rows.is_empty() => {
                card(cx).child(empty_hint("正在加载…", cx))
            }
            Some(page) if page.error.is_some() => {
                let error = page.error.clone().unwrap_or_default();
                card(cx).child(empty_hint(&format!("加载失败：{error}"), cx))
            }
            Some(page) if page.rows.is_empty() => card(cx).child(empty_hint("暂无浏览器账号", cx)),
            Some(page) => {
                let mut list = v_flex()
                    .id("browser-accounts-list")
                    .size_full()
                    .overflow_y_scroll()
                    .gap(px(8.));
                for (index, row) in page.rows.iter().enumerate() {
                    let key_edit = row.id.clone();
                    let name_edit = row.title.clone();
                    let key_open = row.id.clone();
                    let key_capture = row.id.clone();
                    let key_close = row.id.clone();
                    let key_clear = row.id.clone();
                    let key_del = row.id.clone();
                    let ver = row.version.unwrap_or(0);
                    list =
                        list.child(
                            card(cx)
                                .id(SharedString::from(format!("bacc-{index}")))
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
                                            Button::new(SharedString::from(format!(
                                                "bacc-edit-{index}"
                                            )))
                                            .label("编辑")
                                            .on_click(cx.listener(move |view, _, window, cx| {
                                                view.start_edit_browser_account(
                                                    key_edit.clone(),
                                                    name_edit.clone(),
                                                    ver,
                                                    window,
                                                    cx,
                                                )
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "bacc-open-{index}"
                                            )))
                                            .label("打开")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.browser_account_action(
                                                    key_open.clone(),
                                                    "open",
                                                    ver,
                                                    cx,
                                                )
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "bacc-cap-{index}"
                                            )))
                                            .label("捕获")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.browser_account_action(
                                                    key_capture.clone(),
                                                    "capture",
                                                    ver,
                                                    cx,
                                                )
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "bacc-close-{index}"
                                            )))
                                            .label("关闭")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.browser_account_action(
                                                    key_close.clone(),
                                                    "close",
                                                    ver,
                                                    cx,
                                                )
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "bacc-clear-{index}"
                                            )))
                                            .label("清理态")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.browser_account_action(
                                                    key_clear.clone(),
                                                    "clear",
                                                    ver,
                                                    cx,
                                                )
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "bacc-del-{index}"
                                            )))
                                            .danger()
                                            .label("删除")
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.browser_account_action(
                                                    key_del.clone(),
                                                    "delete",
                                                    ver,
                                                    cx,
                                                )
                                            })),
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
            .child(section_title("新增或更新账号", cx))
            .child(create_bar)
            .child(section_title("已绑定账号", cx))
            .child(body)
    }
}
