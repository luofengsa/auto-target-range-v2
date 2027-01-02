// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 资产收集任务专页：按项目查询收集任务并执行启动/暂停/继续/停止/删除。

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
    pub(crate) fn render_assets_page(&self, cx: &mut Context<Self>) -> Div {
        let (project_input, targets_input, campaigns, campaign_detail) = {
            let assets = self.assets.read(cx);
            (
                assets.project_input.clone(),
                assets.targets_input.clone(),
                assets.campaigns.clone(),
                assets.campaign_detail.clone(),
            )
        };
        let top_bar = card(cx).p(px(12.)).gap(px(8.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().w(px(220.)).child(Input::new(&project_input)))
                .child(
                    Button::new("load-asset-campaigns")
                        .primary()
                        .label("查收集任务")
                        .on_click(cx.listener(|view, _, _, cx| view.load_asset_campaigns(cx))),
                )
                .child(div().flex_1().child(Input::new(&targets_input)))
                .child(
                    Button::new("create-asset-campaign")
                        .label("新建收集任务")
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.create_asset_campaign(window, cx)
                        })),
                ),
        );

        let has_campaigns = !campaigns.is_empty();
        let campaigns_section = if campaigns.is_empty() {
            div()
        } else {
            let mut list = v_flex().gap(px(6.));
            for (index, row) in campaigns.iter().enumerate() {
                let cid_start = row.id.clone();
                let cid_pause = row.id.clone();
                let cid_resume = row.id.clone();
                let cid_stop = row.id.clone();
                let cid_targets = row.id.clone();
                let cid_csv = row.id.clone();
                let cid_del = row.id.clone();
                let mut tags = h_flex().gap(px(6.));
                for text in &row.tags {
                    tags = tags.child(tag(text.clone(), cx));
                }
                list = list.child(
                    card(cx)
                        .id(SharedString::from(format!("camp-{index}")))
                        .px(px(16.))
                        .py(px(10.))
                        .gap(px(4.))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(2.))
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
                                        }),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("camp-start-{index}")))
                                        .primary()
                                        .label("启动")
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.asset_campaign_op(cid_start.clone(), "start", cx)
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("camp-pause-{index}")))
                                        .label("暂停")
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.asset_campaign_op(cid_pause.clone(), "pause", cx)
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("camp-resume-{index}")))
                                        .label("继续")
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.asset_campaign_op(cid_resume.clone(), "resume", cx)
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("camp-stop-{index}")))
                                        .label("停止")
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.asset_campaign_op(cid_stop.clone(), "stop", cx)
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("camp-tgt-{index}")))
                                        .label("目标")
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.view_asset_campaign_targets(
                                                cid_targets.clone(),
                                                cx,
                                            )
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("camp-csv-{index}")))
                                        .label("导出CSV")
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.export_asset_campaign_csv(cid_csv.clone(), cx)
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("camp-del-{index}")))
                                        .danger()
                                        .label("删除")
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.delete_asset_campaign(cid_del.clone(), cx)
                                        })),
                                ),
                        )
                        .when(!row.tags.is_empty(), |el| el.child(tags)),
                );
            }
            div().child(list)
        };

        let assets_body = div()
            .flex_1()
            .min_h_0()
            .child(self.render_resource_page(Section::Assets, cx));

        v_flex()
            .size_full()
            .gap(px(12.))
            .child(section_title("收集任务检索与创建", cx))
            .child(top_bar)
            .when(has_campaigns, |el| {
                el.child(section_title("项目收集任务", cx))
                    .child(campaigns_section)
            })
            .when(!has_campaigns, |el| {
                el.child(card(cx).child(empty_hint(
                    "输入项目 ID 点击「查收集任务」可管理该项目下的资产收集任务。",
                    cx,
                )))
            })
            .when_some(campaign_detail, |el, detail| {
                el.child(
                    card(cx)
                        .p(px(12.))
                        .text_size(px(theme::FONT_SIZE_SUB))
                        .child(detail),
                )
            })
            .child(section_title("资产列表", cx))
            .child(assets_body)
    }

    pub(crate) fn render_intelligence_page(&self, cx: &mut Context<Self>) -> Div {
        let (provider_input, secret_input) = {
            let assets = self.assets.read(cx);
            (
                assets.intel_provider_input.clone(),
                assets.intel_secret_input.clone(),
            )
        };
        let bar = card(cx).p(px(12.)).child(
            h_flex()
                .gap(px(8.))
                .child(div().w(px(260.)).child(Input::new(&provider_input)))
                .child(div().flex_1().child(Input::new(&secret_input)))
                .child(
                    Button::new("save-intel-provider")
                        .primary()
                        .label("保存凭据")
                        .on_click(
                            cx.listener(|view, _, window, cx| view.save_intel_provider(window, cx)),
                        ),
                ),
        );
        let body = div()
            .flex_1()
            .min_h_0()
            .child(self.render_resource_page(Section::Intelligence, cx));
        v_flex()
            .size_full()
            .gap(px(12.))
            .child(section_title("Provider 凭据配置", cx))
            .child(bar)
            .child(section_title("已接入 Provider", cx))
            .child(body)
    }
}
