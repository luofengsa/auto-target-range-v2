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
mod nav;
mod pages;
mod paths;
mod shell;
mod stream;
mod theme;
mod views;

use gpui_kit::*;

actions!(spiritscout, [Quit]);

pub const VERSION: &str = env!("SPIRITSCOUT_VERSION");

fn main() {
    let dark = std::env::args().any(|arg| arg == "--dark");
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);

            cx.bind_keys([KeyBinding::new("alt-f4", Quit, None)]);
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
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                window.activate_window();
                window.set_window_title("灵枢 · SpiritScout");
                // 默认浅色；`--dark` 启动为深色，与 Kotlin 端主题切换一致
                theme::apply(dark, cx);
                cx.new(|cx| app::AppView::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
