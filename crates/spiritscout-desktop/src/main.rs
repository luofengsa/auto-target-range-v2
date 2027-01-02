// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 灵枢 SpiritScout 原生桌面端（GPUI Kit，SaltUI 视觉风格）。
//!
//! 当前阶段：外壳（侧栏/页头/主题）+ 登录 + 任务列表与工作区（事件流、发消息、
//! 暂停/继续/结束）+ 15 个页面的通用列表，专用页面按迁移矩阵逐个替换。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod embedded_server;
mod log;
mod metrics;
mod nav;
mod pages;
mod paths;
mod shell;
mod stream;
mod theme;
mod views;

use std::borrow::Cow;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

gpui_kit::assets::icon_assets!(
    AppIcons,
    [
        ArrowLeftRight,
        BookOpen,
        Bot,
        CalendarClock,
        CircleCheck,
        Close,
        CloudOff,
        FolderKanban,
        GitBranch,
        Globe,
        LayoutDashboard,
        Lightbulb,
        ListTodo,
        Moon,
        Network,
        Plus,
        Radar,
        RefreshCw,
        Route,
        Send,
        Settings,
        SquareTerminal,
        Sun,
        UserCog,
        Users,
        WindowClose,
        WindowMaximize,
        WindowMinimize,
        WindowRestore,
    ]
);

/// 内嵌品牌图标路径（供侧栏与登录页使用）。
pub const BRAND_ICON_PATH: &str = "spiritscout/icon.png";
const BRAND_ICON_BYTES: &[u8] = include_bytes!("../assets/icon.png");

/// 优先加载品牌图标与 `AppIcons` 中的 Lucide 图标，其余回落到 GPUI Kit 默认组件图标集。
struct CombinedAssets;

impl AssetSource for CombinedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == BRAND_ICON_PATH {
            return Ok(Some(Cow::Borrowed(BRAND_ICON_BYTES)));
        }
        if let Ok(Some(bytes)) = AppIcons.load(path) {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = AppIcons.list(path).unwrap_or_default();
        if let Ok(base) = gpui_kit::assets::Assets.list(path) {
            for item in base {
                if !items.contains(&item) {
                    items.push(item);
                }
            }
        }
        Ok(items)
    }
}

actions!(spiritscout, [Quit, CloseModal, RefreshPage, QuickSwitch]);

pub const VERSION: &str = env!("SPIRITSCOUT_VERSION");

fn main() {
    let dark = std::env::args().any(|arg| arg == "--dark");
    gpui_kit::application()
        .with_assets(CombinedAssets)
        .run(move |cx| {
            gpui_kit::init(cx);

            cx.bind_keys([
                KeyBinding::new("alt-f4", Quit, None),
                KeyBinding::new("escape", CloseModal, None),
                KeyBinding::new("f5", RefreshPage, None),
                KeyBinding::new("ctrl-r", RefreshPage, None),
                KeyBinding::new("ctrl-k", QuickSwitch, None),
            ]);
            cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
            // 关闭最后一个窗口即退出；进程退出时 Job Object 回收后端进程树。
            cx.on_window_closed(|cx, _window_id| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(820.)), cx)),
                window_min_size: Some(size(px(960.), px(640.))),
                window_background: WindowBackgroundAppearance::MicaBackdrop,
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                window.set_background_appearance(WindowBackgroundAppearance::MicaBackdrop);
                window.activate_window();
                window.set_window_title("灵枢 · SpiritScout");
                // 默认浅色；`--dark` 启动为深色，与 Kotlin 端主题切换一致
                theme::apply(dark, cx);
                cx.new(|cx| app::AppView::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use gpui_kit::AssetSource;

    use crate::CombinedAssets;
    use crate::nav::Section;

    #[test]
    fn combined_assets_embed_every_navigation_icon() {
        for section in Section::NAVIGABLE {
            let path = section.icon().path();
            let bytes = CombinedAssets
                .load(path.as_ref())
                .unwrap_or_else(|error| panic!("加载图标 {path} 失败：{error}"))
                .unwrap_or_else(|| panic!("{} 的导航图标 {path} 未嵌入", section.title()));
            assert!(!bytes.is_empty());
        }
    }

    #[test]
    fn combined_assets_keep_component_fallback_icons() {
        let path = gpui_kit::assets::IconName::Search.path();
        assert!(
            CombinedAssets.load(path.as_ref()).unwrap().is_some(),
            "GPUI Kit 组件默认图标不应被应用图标集遮蔽"
        );
    }
}
