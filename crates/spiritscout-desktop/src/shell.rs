// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! SaltUI 风格外壳：侧栏、品牌区、页头、状态卡。
//!
//! 尺寸取自 Kotlin 桌面端（`ui/Shell.kt`）和 SaltUI 3.1.0：
//! 侧栏 238 宽、内边距 14；导航行圆角 9、横 11 纵 9、图标 18、间距 11；
//! 选中态底色 = highlight 的 13%，文字/图标 = highlight；徽标圆角全圆；
//! 状态卡 = subBackground + 12 内边距。

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
// 不要 `use gpui_kit::*`：它会导入 GPUI 的 `test` 宏，盖住标准库的 `#[test]`。
use gpui_kit::{
    App, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Rgba,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::nav::{NavGroup, Section};
use crate::theme;

pub const SIDEBAR_WIDTH: f32 = 238.0;
pub const SIDEBAR_PADDING: f32 = 14.0;
pub const NAV_RADIUS: f32 = 9.0;
pub const PAGE_PADDING_X: f32 = 28.0;

/// 侧栏底部状态卡所需的数据。
#[derive(Debug, Clone, Default)]
pub struct SidebarStatus {
    pub online: bool,
    pub cpu_percent: f32,
    pub memory_percent: f32,
}

/// 状态卡里的文案，与 Kotlin 版一致（仅单测校验历史文案）。
#[cfg(test)]
pub fn status_line(status: &SidebarStatus) -> String {
    format!(
        "CPU {:.0}% · 内存 {:.0}%",
        status.cpu_percent, status.memory_percent
    )
}

pub fn online_label(online: bool) -> &'static str {
    if online {
        "本机控制台在线"
    } else {
        "控制台离线"
    }
}

/// 导航行徽标：只有任务页且有会话时显示数量。
pub fn badge_for(section: Section, session_count: usize) -> Option<String> {
    (section == Section::Tasks && session_count > 0).then(|| session_count.to_string())
}

/// 选中判定：任务工作区属于“任务”入口。
pub fn is_active(current: Section, row: Section) -> bool {
    current == row || (current == Section::Workspace && row == Section::Tasks)
}

fn nav_row(section: Section, active: bool, badge: Option<String>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (fg, bg) = if active {
        (theme.primary, theme.accent)
    } else {
        (theme.foreground, theme.transparent)
    };
    h_flex()
        .id(SharedString::from(format!("nav-{section:?}")))
        .w_full()
        .gap(px(11.))
        .px(px(11.))
        .py(px(9.))
        .rounded(px(NAV_RADIUS))
        .bg(bg)
        .border_1()
        .border_color(if active {
            theme.border
        } else {
            theme.transparent
        })
        .text_color(fg)
        .cursor_pointer()
        .when(!active, |el| el.hover(|style| style.bg(theme.secondary)))
        .child(Icon::new(section.icon()).size(px(18.)).text_color(fg))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(active, |el| el.font_weight(FontWeight::SEMIBOLD))
                .child(section.title()),
        )
        .when_some(badge, |el, text| {
            el.child(
                div()
                    .flex_shrink_0()
                    .px(px(7.))
                    .py(px(2.))
                    .rounded_full()
                    .text_size(px(theme::FONT_SIZE_SUB))
                    .bg(theme.accent)
                    .child(text),
            )
        })
}

fn group_caption(group: NavGroup, cx: &App) -> Div {
    div()
        .pt(px(12.))
        .pb(px(6.))
        .px(px(6.))
        .text_size(px(theme::FONT_SIZE_SUB))
        .text_color(cx.theme().muted_foreground)
        .child(group.title())
}

fn brand(online: bool, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .gap(px(12.))
        .px(px(6.))
        .py(px(6.))
        .child(
            div()
                .size(px(36.))
                .rounded(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.primary)
                .text_color(theme.primary_foreground)
                .child(Icon::new(IconName::Radar).size(px(20.))),
        )
        .child(
            v_flex()
                .flex_1()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(17.))
                        .child("灵枢"),
                )
                .child(
                    div()
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .text_color(theme.muted_foreground)
                        .child(format!("SpiritScout · v{}", crate::VERSION)),
                ),
        )
        .child(div().size(px(8.)).rounded_full().bg(if online {
            theme.success
        } else {
            theme.danger
        }))
}

fn status_meter(label: &'static str, percent: f32, fill: gpui_kit::Hsla, cx: &App) -> Div {
    let theme = cx.theme();
    let clamped = percent.clamp(0.0, 100.0);
    let ratio = clamped / 100.0;
    v_flex()
        .w_full()
        .gap(px(4.))
        .child(
            h_flex()
                .justify_between()
                .text_size(px(theme::FONT_SIZE_SUB))
                .child(div().text_color(theme.muted_foreground).child(label))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child(format!("{clamped:.1}%")),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .overflow_hidden()
                .bg(theme.secondary)
                .child(
                    div()
                        .h_full()
                        .w(gpui_kit::relative(ratio))
                        .rounded_full()
                        .bg(fill),
                ),
        )
}

fn status_card(status: &SidebarStatus, cx: &App) -> Div {
    let theme = cx.theme();
    let tone = if status.online {
        theme.success
    } else {
        theme.danger
    };
    let mem_tone = if status.memory_percent >= 85.0 {
        theme.danger
    } else if status.memory_percent >= 70.0 {
        theme.warning
    } else {
        theme.success
    };
    v_flex()
        .flex_shrink_0()
        .w_full()
        .mt(px(10.))
        .p(px(12.))
        .gap(px(8.))
        .rounded(px(theme::RADIUS_LARGE))
        .bg(theme.muted)
        .border_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .justify_between()
                .gap(px(8.))
                .text_size(px(theme::FONT_SIZE_SUB))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .text_color(theme.foreground)
                        .font_weight(FontWeight::MEDIUM)
                        .child(
                            Icon::new(if status.online {
                                IconName::CircleCheck
                            } else {
                                IconName::CloudOff
                            })
                            .size(px(15.))
                            .text_color(tone),
                        )
                        .child(online_label(status.online)),
                )
                .child(div().size(px(7.)).rounded_full().bg(tone)),
        )
        .child(status_meter("CPU", status.cpu_percent, theme.primary, cx))
        .child(status_meter("内存", status.memory_percent, mem_tone, cx))
}

/// 渲染侧栏。`on_select` 在点击导航行时调用。
pub fn sidebar<V: 'static>(
    current: Section,
    session_count: usize,
    status: &SidebarStatus,
    dark: bool,
    on_select: impl Fn(&mut V, Section, &mut Window, &mut Context<V>) + Clone + 'static,
    cx: &mut Context<V>,
) -> Div {
    let palette = theme::palette(dark);
    let mut list = v_flex()
        .id("sidebar-nav")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .gap(px(4.));
    for group in NavGroup::ALL {
        list = list.child(group_caption(group, cx));
        for section in Section::NAVIGABLE
            .into_iter()
            .filter(|s| s.group() == Some(group))
        {
            let handler = on_select.clone();
            let row = nav_row(
                section,
                is_active(current, section),
                badge_for(section, session_count),
                cx,
            )
            .on_click(cx.listener(move |view, _, window, cx| handler(view, section, window, cx)));
            list = list.child(row);
        }
    }
    let mut sidebar_bg = rgba_hex(palette.sidebar);
    sidebar_bg.a = if dark { 0.45 } else { 0.35 };
    v_flex()
        .flex_shrink_0()
        .w(px(SIDEBAR_WIDTH))
        .h_full()
        .overflow_hidden()
        .px(px(SIDEBAR_PADDING))
        .pt(px(SIDEBAR_PADDING + 14.))
        .pb(px(SIDEBAR_PADDING))
        .bg(sidebar_bg)
        .border_r_1()
        .border_color(cx.theme().border)
        .child(brand(status.online, cx))
        .child(div().h(px(18.)))
        .child(list)
        .child(status_card(status, cx))
}

/// 页头：标题 + 副标题，右侧放操作按钮。
pub fn page_header(section: Section, actions: impl IntoElement, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .flex_shrink_0()
        .w_full()
        .px(px(PAGE_PADDING_X))
        .pt(px(30.))
        .pb(px(16.))
        .gap(px(12.))
        .border_b_1()
        .border_color(theme.border)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(section.title()),
                )
                .child(div().w(px(24.)).h(px(2.)).rounded_full().bg(theme.primary))
                .child(
                    div()
                        .text_size(px(theme::FONT_SIZE))
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(section.subtitle()),
                ),
        )
        .child(div().flex_shrink_0().child(actions))
}

/// `#RRGGBB[AA]` → GPUI 颜色。
pub fn rgba_hex(hex: &str) -> Rgba {
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
    Rgba {
        r: byte(1),
        g: byte(3),
        b: byte(5),
        a: if hex.len() >= 9 { byte(7) } else { 1.0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_only_for_tasks_with_sessions() {
        assert_eq!(badge_for(Section::Tasks, 12).as_deref(), Some("12"));
        assert_eq!(badge_for(Section::Tasks, 0), None);
        assert_eq!(badge_for(Section::Projects, 12), None);
    }

    #[test]
    fn workspace_highlights_tasks_entry() {
        assert!(is_active(Section::Workspace, Section::Tasks));
        assert!(is_active(Section::Tasks, Section::Tasks));
        assert!(!is_active(Section::Workspace, Section::Projects));
    }

    #[test]
    fn status_texts_match_kotlin() {
        let status = SidebarStatus {
            online: true,
            cpu_percent: 12.4,
            memory_percent: 55.6,
        };
        assert_eq!(status_line(&status), "CPU 12% · 内存 56%");
        assert_eq!(online_label(true), "本机控制台在线");
        assert_eq!(online_label(false), "控制台离线");
    }

    #[test]
    fn hex_parsing_handles_alpha() {
        let c = rgba_hex("#121920");
        assert!((c.a - 1.0).abs() < f32::EPSILON);
        assert!((c.r - 18.0 / 255.0).abs() < 1e-6);
        assert!((rgba_hex("#8C8C8C26").a - 38.0 / 255.0).abs() < 1e-6);
    }
}
