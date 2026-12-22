// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 跨页面复用的 SaltUI 风格基础组件。

use gpui_kit::component::{ActiveTheme, v_flex};
use gpui_kit::*;

use crate::theme;

/// SaltUI `Card`：subBackground + hairline 描边 + medium 圆角。
pub(crate) fn card(cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .rounded(px(theme::RADIUS_MEDIUM))
        .bg(theme.muted)
        .border_1()
        .border_color(theme.border)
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
        .p(px(24.))
        .text_color(cx.theme().muted_foreground)
        .child(text.to_owned())
}

pub(crate) fn tag(text: String, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .px(px(7.))
        .py(px(2.))
        .rounded_full()
        .text_size(px(theme::FONT_SIZE_SUB))
        .bg(theme.accent)
        .text_color(theme.primary)
        .child(text)
}
