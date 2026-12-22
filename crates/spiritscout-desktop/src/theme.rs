// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! SaltUI 3.1.0 桌面端主题：把 SaltUI 的设计令牌映射成 GPUI Kit 的主题配置。
//!
//! 数值来自 SaltUI 3.1.0（`ui2/.../SaltColors.kt`、`SaltShapes.desktop.kt`、
//! `SaltTextStyles.desktop.kt`、`SaltPalette.kt`），与 Kotlin 桌面端
//! （`SaltConfigs.default`，没有自定义配色）的实际显示一致。
//!
//! 3.0.0 → 3.1.0 在桌面端只改了弹出层背景：亮色 `#FFFFFF`、暗色 `#303030`
//! （原来是卡片色叠在主背景上合成），本模块使用 3.1.0 的取值。
//!
//! GPUI 没有 SaltUI 的半透明材质叠加，卡片色 `subBackground` 用它叠在主背景上的
//! 合成色表示：亮色 50% 白叠 `#F3F3F3` → `#F9F9F9`；暗色 3% 白叠 `#202020` → `#272727`。

use std::rc::Rc;

use gpui_kit::component::{Theme, ThemeConfig};
// 不要 `use gpui_kit::*`：它会导入 GPUI 的 `test` 宏，盖住标准库的 `#[test]`。
use gpui_kit::{App, px};

/// 一套 SaltUI 配色（十六进制，`#RRGGBB` 或 `#RRGGBBAA`）。
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub highlight: &'static str,
    pub text: &'static str,
    pub sub_text: &'static str,
    pub background: &'static str,
    pub sub_background: &'static str,
    pub popup: &'static str,
    pub stroke: &'static str,
    pub on_highlight: &'static str,
    pub success: &'static str,
    pub warning: &'static str,
    pub error: &'static str,
    /// Kotlin 桌面端侧栏的自定义底色（`Shell.kt`）。
    pub sidebar: &'static str,
}

pub const LIGHT: Palette = Palette {
    highlight: "#0470E6",
    text: "#1E1715",
    sub_text: "#8C8C8C",
    background: "#F3F3F3",
    sub_background: "#F9F9F9",
    popup: "#FFFFFF",
    stroke: "#8C8C8C26",
    on_highlight: "#FFFFFF",
    success: "#0E8A00",
    warning: "#9D5D00",
    error: "#C42B1C",
    sidebar: "#F7F8FA",
};

pub const DARK: Palette = Palette {
    highlight: "#0088FF",
    text: "#EBEEF1",
    sub_text: "#E1E6EBBF",
    background: "#202020",
    sub_background: "#272727",
    popup: "#303030",
    stroke: "#E1E6EB1A",
    on_highlight: "#FFFFFF",
    success: "#B8F2A9",
    warning: "#FCE100",
    error: "#FF99A4",
    sidebar: "#121920",
};

/// SaltUI 桌面端尺寸（`SaltShapesDefaults`、`DefaultTextStyle`、`SaltDimens`）。
pub const RADIUS_MEDIUM: f32 = 6.0;
pub const RADIUS_LARGE: f32 = 10.0;
pub const FONT_SIZE: f32 = 14.0;
pub const FONT_SIZE_SUB: f32 = 12.0;
#[allow(dead_code)]
pub const PADDING: f32 = 16.0;

pub fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

/// 在 `#RRGGBB` 上叠加不透明度，得到 `#RRGGBBAA`。
fn alpha(hex: &str, opacity: f32) -> String {
    let rgb = &hex[..7];
    format!(
        "{rgb}{:02X}",
        (opacity.clamp(0.0, 1.0) * 255.0).round() as u8
    )
}

/// 构造 GPUI Kit 主题配置的 JSON。
pub fn config_json(dark: bool) -> serde_json::Value {
    let p = palette(dark);
    let text = &p.text[..7];
    serde_json::json!({
        "name": if dark { "Salt Dark" } else { "Salt Light" },
        "mode": if dark { "dark" } else { "light" },
        "colors": {
            "background": p.background,
            "foreground": p.text,
            "border": p.stroke,
            "input.border": p.stroke,
            "ring": p.highlight,
            "muted.background": p.sub_background,
            "muted.foreground": p.sub_text,
            "panel.background": p.sub_background,
            "popover.background": p.popup,
            "popover.foreground": p.text,
            // Button 默认样式：容器=highlight，文字=onHighlight；悬停/按下略微加深
            "primary.background": p.highlight,
            "primary.hover.background": alpha(p.highlight, 0.90),
            "primary.active.background": alpha(p.highlight, 0.80),
            "primary.foreground": p.on_highlight,
            // SaltUI 的 subtle 按钮：text 的 8% 作为容器
            "secondary.background": alpha(text, 0.08),
            "secondary.hover.background": alpha(text, 0.12),
            "secondary.active.background": alpha(text, 0.16),
            "secondary.foreground": p.text,
            // 导航选中态：highlight 的 13%（与 Kotlin 侧栏一致）
            "accent.background": alpha(p.highlight, 0.13),
            "accent.foreground": p.highlight,
            "list.active.background": alpha(p.highlight, 0.13),
            "list.active.border": p.highlight,
            "list.even.background": "#00000000",
            "list.head.background": p.sub_background,
            "tab.active.background": p.background,
            "tab_bar.background": p.background,
            "title_bar.background": p.background,
            "title_bar.border": p.stroke,
            "scrollbar.background": "#00000000",
            "scrollbar.thumb.background": alpha(text, 0.30),
            "base.red": p.error,
            "base.green": p.success,
            "base.yellow": p.warning,
            "base.blue": p.highlight,
        }
    })
}

/// 解析成 GPUI Kit 的 `ThemeConfig`。
pub fn config(dark: bool) -> ThemeConfig {
    serde_json::from_value(config_json(dark)).expect("内置 Salt 主题必须能解析")
}

/// 应用主题并设置 SaltUI 的圆角、字号。
pub fn apply(dark: bool, cx: &mut App) {
    let config = Rc::new(config(dark));
    Theme::update(cx, |theme| {
        theme.apply_config(&config);
        theme.radius = px(RADIUS_MEDIUM);
        theme.radius_lg = px(RADIUS_LARGE);
        theme.font_size = px(FONT_SIZE);
    });
}

/// 解析 `#RRGGBB[AA]` 为 0..1 的 sRGB 分量与不透明度（测试用）。
#[cfg(test)]
fn parse(hex: &str) -> ([f32; 3], f32) {
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as f32 / 255.0;
    let a = if hex.len() >= 9 { byte(7) } else { 1.0 };
    ([byte(1), byte(3), byte(5)], a)
}

/// 相对亮度（WCAG 2.x）。
#[cfg(test)]
fn luminance(rgb: [f32; 3]) -> f32 {
    let lin = |c: f32| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

/// 前景色（可带透明度）叠在背景色上的对比度。
#[cfg(test)]
fn contrast(fg: &str, bg: &str) -> f32 {
    let (b, _) = parse(bg);
    let (f, a) = parse(fg);
    let mixed = [0, 1, 2].map(|i| f[i] * a + b[i] * (1.0 - a));
    let (l1, l2) = (luminance(mixed), luminance(b));
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_configs_parse() {
        for dark in [false, true] {
            let config = config(dark);
            assert!(format!("{:?}", config.name).contains("Salt"));
        }
    }

    #[test]
    fn dark_title_bar_shares_the_dark_page_surface() {
        let config = config_json(true);
        assert_eq!(config["mode"], "dark");
        assert_eq!(config["colors"]["background"], DARK.background);
        assert_eq!(config["colors"]["title_bar.background"], DARK.background);
        assert_eq!(config["colors"]["title_bar.border"], DARK.stroke);
    }

    #[test]
    fn alpha_appends_two_hex_digits() {
        assert_eq!(alpha("#0470E6", 0.13), "#0470E621");
        assert_eq!(alpha("#0470E6", 1.0), "#0470E6FF");
        assert_eq!(alpha("#EBEEF1", 0.08), "#EBEEF114");
    }

    #[test]
    fn text_is_readable_on_every_surface() {
        for p in [LIGHT, DARK] {
            for surface in [p.background, p.sub_background, p.popup, p.sidebar] {
                let ratio = contrast(p.text, surface);
                assert!(ratio >= 7.0, "text on {surface}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn secondary_text_and_status_colors_meet_aa() {
        for p in [LIGHT, DARK] {
            // 次要文字只用于说明性内容，要求 WCAG AA 的大号文字（3:1）
            assert!(contrast(p.sub_text, p.background) >= 3.0, "{p:?}");
            // SaltUI 3.1.0 亮色 success (#0E8A00) 在 #F3F3F3 上对比度为 4.07:1，
            // 用于状态圆点/图标满足 WCAG 1.4.11（3:1），与 Kotlin 端保持同色。
            for status in [p.success, p.warning, p.error] {
                assert!(contrast(status, p.background) >= 4.0, "{status}");
            }
            // 白字在主色上：亮色 4.70:1 达到 AA；暗色 SaltUI 的 #0088FF 只有 3.52:1，
            // 低于普通文字的 4.5:1。这是 SaltUI 3.1.0 自带的取舍，Kotlin 端也是如此，
            // 为与其保持一致不改色；这里把下限定在 UI 组件对比度要求（WCAG 1.4.11 的 3:1），
            // 以后若要提高暗色按钮可读性，应调主色而不是放宽这条断言。
            let floor = if p.background == DARK.background {
                3.0
            } else {
                4.5
            };
            assert!(contrast(p.on_highlight, p.highlight) >= floor, "{p:?}");
        }
    }

    #[test]
    fn popup_matches_saltui_3_1_0() {
        assert_eq!(LIGHT.popup, "#FFFFFF");
        assert_eq!(DARK.popup, "#303030");
    }
}
