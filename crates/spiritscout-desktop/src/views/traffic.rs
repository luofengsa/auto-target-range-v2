// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 流量浏览器专页：会话流量目录 + 单会话 HTTP 记录筛选与详情查看。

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
    pub(crate) fn render_traffic_page(&self, cx: &mut Context<Self>) -> Div {
        let (session_input, query_input, errors_only, hex_mode, records, raw_records, detail) = {
            let t = self.traffic.read(cx);
            (
                t.session_input.clone(),
                t.query_input.clone(),
                t.errors_only,
                t.hex_mode,
                t.records.clone(),
                t.raw_records.clone(),
                t.detail.clone(),
            )
        };
        let filter_bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().w(px(240.)).child(Input::new(&session_input)))
                .child(div().flex_1().child(Input::new(&query_input)))
                .child(
                    Button::new("traffic-errors-only")
                        .label(if errors_only {
                            "仅错误：开"
                        } else {
                            "仅错误：关"
                        })
                        .on_click(cx.listener(|view, _, _, cx| view.toggle_traffic_errors(cx))),
                )
                .child(
                    Button::new("traffic-hex-mode")
                        .label(if hex_mode {
                            "视图：Hex"
                        } else {
                            "视图：文本"
                        })
                        .on_click(cx.listener(|view, _, _, cx| view.toggle_traffic_hex(cx))),
                )
                .child(
                    Button::new("load-traffic")
                        .primary()
                        .label("查询流量")
                        .on_click(cx.listener(|view, _, _, cx| view.load_session_traffic(cx))),
                ),
        );

        let is_empty = records.is_empty();
        let body = if is_empty {
            div()
                .flex_1()
                .min_h_0()
                .child(self.render_resource_page(Section::Traffic, cx))
        } else {
            let mut list = v_flex()
                .id("traffic-records-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .gap(px(6.));
            for (index, row) in records.iter().enumerate() {
                let detail_json = raw_records
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| row.subtitle.clone());
                let mut tags = h_flex().gap(px(6.));
                for text in &row.tags {
                    tags = tags.child(tag(text.clone(), cx));
                }
                list = list.child(
                    card(cx)
                        .id(SharedString::from(format!("trec-{index}")))
                        .px(px(16.))
                        .py(px(10.))
                        .gap(px(4.))
                        .cursor_pointer()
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
                        })
                        .when(!row.tags.is_empty(), |el| el.child(tags))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.select_traffic_detail(detail_json.clone(), cx)
                        })),
                );
            }
            let copy_detail = detail.clone().map(|s| s.to_string()).unwrap_or_default();
            let detail_text = detail
                .map(|raw| {
                    if hex_mode {
                        format_hex_ascii(raw.as_bytes())
                    } else {
                        raw.to_string()
                    }
                })
                .unwrap_or_else(|| "点击上方任意一条流量记录查看详情".to_owned());
            let detail_pane = card(cx)
                .h(px(200.))
                .p(px(12.))
                .gap(px(6.))
                .child(
                    h_flex()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(theme::FONT_SIZE_SUB))
                                .text_color(cx.theme().muted_foreground)
                                .child("选中记录详情"),
                        )
                        .child(
                            Button::new("copy-traffic-detail")
                                .label("复制详情")
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.copy_to_clipboard("流量详情", copy_detail.clone(), cx)
                                })),
                        ),
                )
                .child(
                    v_flex()
                        .id("traffic-detail-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .child(detail_text),
                );
            v_flex()
                .flex_1()
                .min_h_0()
                .gap(px(8.))
                .child(list)
                .child(detail_pane)
        };

        let hint = if is_empty {
            Some(card(cx).child(empty_hint(
                "上方为按项目汇总的流量目录；填入会话 ID 可查询该会话的 HTTP 请求记录。",
                cx,
            )))
        } else {
            None
        };

        v_flex()
            .size_full()
            .gap(px(12.))
            .child(section_title("会话流量筛选", cx))
            .child(filter_bar)
            .when_some(hint, |el, h| el.child(h))
            .child(section_title("流量记录与详情", cx))
            .child(body)
    }
}

fn format_hex_ascii(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (i, chunk) in bytes.chunks(16).take(64).enumerate() {
        out.push_str(&format!("{:04x}: ", i * 16));
        for b in chunk {
            out.push_str(&format!("{b:02x} "));
        }
        for _ in chunk.len()..16 {
            out.push_str("   ");
        }
        out.push(' ');
        for b in chunk {
            let ch = if b.is_ascii_graphic() || *b == b' ' {
                *b as char
            } else {
                '.'
            };
            out.push(ch);
        }
        out.push('\n');
    }
    out
}
