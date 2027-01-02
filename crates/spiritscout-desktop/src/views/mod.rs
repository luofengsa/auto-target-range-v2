// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 各页面渲染入口：按业务域拆分为子模块，共享 `AppView`。

mod assets;
mod common;
mod experience;
mod mcp_skills;
mod models;
mod network;
mod settings;
mod sub_views;
mod tasks;
mod traffic;
mod workspace;

pub use sub_views::{
    AssetsPageView, ExperiencePageView, McpPageView, SettingsPageView, SkillsPageView,
    TrafficPageView,
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, TitleBar,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Phase};
use crate::nav::Section;
use crate::shell::{self, PAGE_PADDING_X};
use crate::theme;

use common::{card, center_message};

impl AppView {
    /// 透明悬浮的原生自定义标题栏：零重复文字、无分割线、零底色，仅保留拖拽区与右上角窗口按钮。
    fn render_title_bar(&self, _cx: &App) -> impl IntoElement {
        div().absolute().top_0().left_0().right_0().child(
            TitleBar::new()
                .bg(gpui_kit::transparent_black())
                .border_b_0(),
        )
    }

    /// 远程后端连接表单（用于登录页与启动失败页）。
    pub(crate) fn render_remote_connector(&self, cx: &mut Context<Self>) -> Div {
        card(cx)
            .w(px(420.))
            .p(px(16.))
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(theme::FONT_SIZE_SUB))
                    .text_color(cx.theme().muted_foreground)
                    .child("或连接已有远程 / 本机后端（支持 http:// 与 https://）"),
            )
            .child(Input::new(&self.remote_url))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("connect-remote")
                            .label("连接远程后端")
                            .on_click(cx.listener(|view, _, _, cx| view.connect_remote(cx))),
                    )
                    .child(
                        Button::new("reconnect-local")
                            .label("切回本机后端")
                            .on_click(cx.listener(|view, _, _, cx| view.reconnect_local(cx))),
                    ),
            )
    }

    pub fn render_failed(&self, error: SharedString, cx: &mut Context<Self>) -> Div {
        let connector = self.render_remote_connector(cx);
        center_message("启动失败", error, cx).child(connector)
    }

    pub fn render_login(&self, cx: &mut Context<Self>) -> Div {
        let connector = self.render_remote_connector(cx);
        let theme = cx.theme();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                card(cx)
                    .w(px(440.))
                    .p(px(28.))
                    .gap(px(14.))
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(12.))
                            .child(img(crate::BRAND_ICON_PATH).size(px(40.)).flex_shrink_0())
                            .child(
                                v_flex()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(20.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("灵枢 · SpiritScout"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(theme::FONT_SIZE_SUB))
                                            .text_color(theme.muted_foreground)
                                            .child("请输入管理员凭据以登录工作台"),
                                    ),
                            ),
                    )
                    .child(Input::new(&self.username))
                    .child(Input::new(&self.password))
                    .when_some(self.login_error.clone(), |el, err| {
                        el.child(
                            div()
                                .text_size(px(theme::FONT_SIZE_SUB))
                                .text_color(cx.theme().danger)
                                .child(err),
                        )
                    })
                    .child(
                        Button::new("login")
                            .primary()
                            .label("登录")
                            .on_click(cx.listener(|view, _, _, cx| view.login(cx))),
                    ),
            )
            .child(connector)
    }

    /// 页头右侧的操作区：快切面板、新建任务、刷新、主题切换。
    fn header_actions(&self, cx: &mut Context<Self>) -> Div {
        let theme_icon = if self.dark {
            IconName::Sun
        } else {
            IconName::Moon
        };
        h_flex()
            .gap(px(8.))
            .child(
                Button::new("quick-switch")
                    .icon(IconName::Search)
                    .label("快切 Ctrl+K")
                    .on_click(
                        cx.listener(|view, _, window, cx| view.open_quick_switch(window, cx)),
                    ),
            )
            .child(
                Button::new("new-task")
                    .primary()
                    .icon(IconName::Plus)
                    .label("新建任务")
                    .on_click(cx.listener(|view, _, _, cx| view.open_new_task(cx))),
            )
            .child(
                Button::new("refresh")
                    .icon(IconName::RefreshCw)
                    .label("刷新")
                    .on_click(cx.listener(|view, _, _, cx| view.refresh(cx))),
            )
            .child(
                Button::new("theme")
                    .icon(theme_icon)
                    .on_click(cx.listener(|view, _, _, cx| view.toggle_theme(cx))),
            )
    }

    /// `Ctrl+K` 全局命令/页面/会话快切弹窗。
    fn render_quick_switch_modal(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let needle = self
            .quick_switch_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let mut results = v_flex()
            .id("quick-switch-results")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(6.));
        let mut count = 0usize;
        for section in Section::NAVIGABLE {
            if !needle.is_empty()
                && !section.title().to_lowercase().contains(&needle)
                && !section.subtitle().to_lowercase().contains(&needle)
            {
                continue;
            }
            count += 1;
            results = results.child(
                card(cx)
                    .id(SharedString::from(format!("qs-sec-{section:?}")))
                    .px(px(14.))
                    .py(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.secondary))
                    .on_click(cx.listener(move |view, _, _, cx| view.navigate(section, cx)))
                    .child(
                        h_flex()
                            .justify_between()
                            .gap(px(8.))
                            .child(div().font_weight(FontWeight::MEDIUM).child(section.title()))
                            .child(
                                div()
                                    .text_size(px(theme::FONT_SIZE_SUB))
                                    .text_color(theme.muted_foreground)
                                    .truncate()
                                    .child(section.subtitle()),
                            ),
                    ),
            );
        }
        for (idx, session) in self.sessions.iter().enumerate() {
            if !needle.is_empty()
                && !session.display_title().to_lowercase().contains(&needle)
                && !session.session_id.to_lowercase().contains(&needle)
                && !session.target.to_lowercase().contains(&needle)
            {
                continue;
            }
            if count >= 24 {
                break;
            }
            count += 1;
            let sid = session.session_id.clone();
            results = results.child(
                card(cx)
                    .id(SharedString::from(format!("qs-sess-{idx}")))
                    .px(px(14.))
                    .py(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.secondary))
                    .on_click(cx.listener(move |view, _, _, cx| view.open_session(sid.clone(), cx)))
                    .child(
                        h_flex()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(format!("会话 · {}", session.display_title())),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::FONT_SIZE_SUB))
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{} · {}", session.mode, session.status)),
                            ),
                    ),
            );
        }
        if count == 0 {
            results = results.child(common::empty_hint("未找到匹配的页面或会话", cx));
        }
        div()
            .id("quick-switch-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .items_start()
            .justify_center()
            .pt(px(84.))
            .bg(shell::rgba_hex("#00000055"))
            .on_click(cx.listener(|view, _, _, cx| view.close_quick_switch(cx)))
            .child(
                v_flex()
                    .w(px(580.))
                    .max_h(px(520.))
                    .p(px(18.))
                    .gap(px(10.))
                    .rounded(px(theme::RADIUS_LARGE))
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .text_color(theme.foreground)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("快速跳转（页面 / 会话）"),
                            )
                            .child(
                                Button::new("close-quick-switch")
                                    .icon(IconName::Close)
                                    .on_click(
                                        cx.listener(|view, _, _, cx| view.close_quick_switch(cx)),
                                    ),
                            ),
                    )
                    .child(Input::new(&self.quick_switch_input))
                    .child(results),
            )
    }

    fn render_page(&self, cx: &mut Context<Self>) -> Div {
        match self.section {
            Section::Tasks => div().size_full().child(self.render_session_list(cx)),
            Section::Projects => self.render_projects_page(cx),
            Section::Assets => div().size_full().child(self.assets_view.clone()),
            Section::Schedules => self.render_schedules_page(cx),
            Section::Models => self.render_models_page(cx),
            Section::Agents => self.render_agents_page(cx),
            Section::Mcp => div().size_full().child(self.mcp_view.clone()),
            Section::Skills => div().size_full().child(self.skills_view.clone()),
            Section::LocalTools => self.render_local_tools_page(cx),
            Section::Experience => div().size_full().child(self.experience_view.clone()),
            Section::Intelligence => self.render_intelligence_page(cx),
            Section::Proxies => self.render_proxies_page(cx),
            Section::BrowserAccounts => self.render_browser_accounts_page(cx),
            Section::Traffic => div().size_full().child(self.traffic_view.clone()),
            Section::Workspace => self.render_workspace(cx),
            Section::Dashboard => self.render_dashboard_page(cx),
            Section::Settings => div().size_full().child(self.settings_view.clone()),
        }
    }

    pub fn render_ready(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let main = v_flex()
            .flex_1()
            .h_full()
            .min_w_0()
            .overflow_hidden()
            .bg(theme
                .background
                .opacity(if self.dark { 0.50 } else { 0.42 }))
            .text_color(theme.foreground)
            .when(self.section != Section::Workspace, |el| {
                let actions = self.header_actions(cx);
                el.child(shell::page_header(self.section, actions, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .px(px(PAGE_PADDING_X))
                    .py(px(16.))
                    .child(self.render_page(cx)),
            )
            .when_some(self.toast.clone(), |el, message| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(26.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px(px(18.))
                                .py(px(10.))
                                .rounded_full()
                                .bg(cx.theme().popover)
                                .border_1()
                                .border_color(cx.theme().border)
                                .child(message),
                        ),
                )
            });
        let sidebar = shell::sidebar::<AppView>(
            self.section,
            self.sessions.len(),
            &self.status,
            self.dark,
            |view, section, _, cx| view.navigate(section, cx),
            cx,
        );
        h_flex()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(sidebar)
            .child(main)
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.phase {
            Phase::Booting(message) => center_message("正在启动", message.clone(), cx),
            Phase::Failed(error) => self.render_failed(error.clone(), cx),
            Phase::Login => self.render_login(cx),
            Phase::Ready => self.render_ready(cx),
        };
        let is_ready = matches!(self.phase, Phase::Ready);
        v_flex()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(gpui_kit::transparent_black())
            .on_action(cx.listener(|view, _: &crate::CloseModal, _, cx| {
                view.close_active_modal(cx);
            }))
            .on_action(cx.listener(|view, _: &crate::RefreshPage, _, cx| {
                if matches!(view.phase, Phase::Ready) {
                    view.refresh(cx);
                }
            }))
            .on_action(cx.listener(|view, _: &crate::QuickSwitch, window, cx| {
                if matches!(view.phase, Phase::Ready) {
                    view.open_quick_switch(window, cx);
                }
            }))
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
            .child(self.render_title_bar(cx))
            .when(is_ready && self.quick_switch_open, |el| {
                el.child(self.render_quick_switch_modal(cx))
            })
            .when(is_ready && self.new_task.read(cx).open, |el| {
                el.child(self.render_new_task_modal(cx))
            })
            .when(
                is_ready && self.mcp_skills.read(cx).editing_skill.is_some(),
                |el| el.child(self.render_skill_editor_modal(cx)),
            )
            .when(
                is_ready && self.mcp_skills.read(cx).editing_mcp.is_some(),
                |el| el.child(self.render_mcp_editor_modal(cx)),
            )
            .when(
                is_ready && self.experience.read(cx).viewing.is_some(),
                |el| el.child(self.render_experience_viewer_modal(cx)),
            )
    }
}
