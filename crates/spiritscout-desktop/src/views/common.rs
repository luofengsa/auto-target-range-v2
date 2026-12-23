// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 跨页面复用的 SaltUI 风格基础组件。

use gpui_kit::component::{ActiveTheme, v_flex};
use gpui_kit::*;

use crate::theme;

/// SaltUI `Card`：subBackground + hairline 描边 + large 圆角，全站统一容器风格。
pub(crate) fn card(cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .rounded(px(theme::RADIUS_LARGE))
        .bg(theme.muted.opacity(0.88))
        .border_1()
        .border_color(theme.border)
}

pub(crate) fn section_title(text: &'static str, cx: &App) -> Div {
    div()
        .px(px(2.))
        .pt(px(4.))
        .text_size(px(theme::FONT_SIZE_SUB))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

pub(crate) fn center_message(title: &str, detail: SharedString, cx: &App) -> Div {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .bg(cx.theme().background)
        .text_color(cx.theme().foreground)
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .child(
            div()
                .max_w(px(900.))
                .text_color(cx.theme().muted_foreground)
                .child(detail),
        )
}

pub(crate) fn empty_hint(text: &str, cx: &App) -> Div {
    div()
        .w_full()
        .px(px(24.))
        .py(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme::FONT_SIZE))
        .text_color(cx.theme().muted_foreground)
        .child(text.to_owned())
}

pub(crate) fn tag(text: String, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .flex_shrink_0()
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .text_size(px(theme::FONT_SIZE_SUB))
        .font_weight(FontWeight::MEDIUM)
        .bg(theme.accent)
        .text_color(theme.primary)
        .child(text)
}
