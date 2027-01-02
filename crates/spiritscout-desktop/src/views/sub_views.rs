// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 独立 `impl Render` 页面子视图实体。
//!
//! 每个重业务页面由独立 GPUI Entity 承载并仅订阅对应域状态（`cx.observe`），
//! 当仅发生页内交互（如切换 Hex/网格/选中流量详情/API 调试回包）时仅局部重绘当前子视图，
//! 不触发顶层 `AppView` 全窗重排重绘。

use gpui_kit::*;

use crate::app::{
    AppView, AssetsState, ExperienceState, McpSkillsState, SettingsState, TrafficState,
};

macro_rules! define_page_subview {
    ($name:ident, $state_ty:ty, $render_method:ident) => {
        pub struct $name {
            app: WeakEntity<AppView>,
            _state: Entity<$state_ty>,
            _sub: Subscription,
        }

        impl $name {
            pub fn new(
                app: WeakEntity<AppView>,
                state: Entity<$state_ty>,
                cx: &mut Context<Self>,
            ) -> Self {
                let sub = cx.observe(&state, |_, _, cx| cx.notify());
                Self {
                    app,
                    _state: state,
                    _sub: sub,
                }
            }
        }

        impl Render for $name {
            fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let Some(app) = self.app.upgrade() else {
                    return div().into_any_element();
                };
                app.update(cx, |view, cx| view.$render_method(cx).into_any_element())
            }
        }
    };
}

define_page_subview!(TrafficPageView, TrafficState, render_traffic_page);
define_page_subview!(ExperiencePageView, ExperienceState, render_experience_page);
define_page_subview!(SettingsPageView, SettingsState, render_settings_page);
define_page_subview!(AssetsPageView, AssetsState, render_assets_page);
define_page_subview!(McpPageView, McpSkillsState, render_mcp_page);
define_page_subview!(SkillsPageView, McpSkillsState, render_skills_page);
