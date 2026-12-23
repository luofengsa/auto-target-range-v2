// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 各页面渲染入口：按业务域拆分为子模块，共享 `AppView`。

mod assets;
mod common;
mod mcp_skills;
mod models;
mod network;
mod settings;
mod tasks;
mod traffic;
mod workspace;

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
    /// 透明悬浮的原生自定义标题栏：无分割线、零底色，直接融合在云母侧栏与主区之上。
    fn render_title_bar(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        div().absolute().top_0().left_0().right_0().child(
            TitleBar::new()
                .bg(gpui_kit::transparent_black())
                .border_b_0()
                .child(
                    div()
                        .pl(px(6.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child(format!("灵枢 · SpiritScout v{}", crate::VERSION)),
                ),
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
                            .child(
                                div()
                                    .size(px(40.))
                                    .rounded(px(10.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(theme.primary)
                                    .text_color(theme.primary_foreground)
                                    .child(
                                        gpui_kit::component::Icon::new(IconName::Radar)
                                            .size(px(22.)),
                                    ),
                            )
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

    /// 页头右侧的操作区：新建任务、刷新、主题切换。
    fn header_actions(&self, cx: &mut Context<Self>) -> Div {
        let theme_icon = if self.dark {
            IconName::Sun
        } else {
            IconName::Moon
        };
        h_flex()
            .gap(px(8.))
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

    fn render_page(&self, cx: &mut Context<Self>) -> Div {
        match self.section {
            Section::Tasks => div().size_full().child(self.render_session_list(cx)),
            Section::Projects => self.render_projects_page(cx),
            Section::Assets => self.render_assets_page(cx),
            Section::Schedules => self.render_schedules_page(cx),
            Section::Models => self.render_models_page(cx),
            Section::Agents => self.render_agents_page(cx),
            Section::Mcp => self.render_mcp_page(cx),
            Section::Skills => self.render_skills_page(cx),
            Section::LocalTools => self.render_local_tools_page(cx),
            Section::Experience => self.render_experience_page(cx),
            Section::Intelligence => self.render_intelligence_page(cx),
            Section::Proxies => self.render_proxies_page(cx),
            Section::BrowserAccounts => self.render_browser_accounts_page(cx),
            Section::Traffic => self.render_traffic_page(cx),
            Section::Workspace => self.render_workspace(cx),
            Section::Dashboard => self.render_dashboard_page(cx),
            Section::Settings => div().size_full().child(self.render_settings_page(cx)),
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
                .opacity(if self.dark { 0.68 } else { 0.55 }))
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
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
            .child(self.render_title_bar(cx))
            .when(is_ready && self.show_new_task, |el| {
                el.child(self.render_new_task_modal(cx))
            })
            .when(is_ready && self.editing_skill.is_some(), |el| {
                el.child(self.render_skill_editor_modal(cx))
            })
            .when(is_ready && self.editing_mcp.is_some(), |el| {
                el.child(self.render_mcp_editor_modal(cx))
            })
            .when(is_ready && self.viewing_experience.is_some(), |el| {
                el.child(self.render_experience_viewer_modal(cx))
            })
    }
}
