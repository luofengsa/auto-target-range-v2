// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 项目、资产测绘、代理池、浏览器账号、本地工具、定时任务、流量、API 调试与运维操作。

use gpui_kit::{AppContext as _, Context, Window};
use serde_json::Value;
use spiritscout_api::ApiError;

use crate::nav::Section;
use crate::pages;

use super::AppView;

static TRAFFIC_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl AppView {
    pub fn create_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (name, desc) = {
            let p = self.projects.read(cx);
            (
                p.name.read(cx).value().trim().to_owned(),
                p.desc.read(cx).value().trim().to_owned(),
            )
        };
        if name.is_empty() {
            self.set_toast("请先输入项目名称", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.create_project(&name, &desc) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let (pn, pd) = {
                            let p = view.projects.read(cx);
                            (p.name.clone(), p.desc.clone())
                        };
                        pn.update(cx, |s, cx| s.set_value("", window, cx));
                        pd.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_page(Section::Projects, cx);
                        view.set_toast("项目已创建", cx);
                    }
                    Err(err) => view.set_toast(format!("创建项目失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn delete_project(&mut self, project_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_project(&project_id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Projects, cx);
                        view.set_toast("项目已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除项目失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn refresh_local_tools(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.refresh_local_tools() })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::LocalTools, cx);
                        view.set_toast("本地工具索引已刷新", cx);
                    }
                    Err(err) => view.set_toast(format!("刷新失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn cleanup_local_tools(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.cleanup_local_tools() })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => view.set_toast("已清理暂存目录", cx),
                    Err(err) => view.set_toast(format!("清理失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_schedule(&mut self, schedule_id: String, enabled: bool, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.toggle_schedule(&schedule_id, enabled) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Schedules, cx);
                        view.set_toast(
                            if enabled {
                                "任务已启用"
                            } else {
                                "任务已停用"
                            },
                            cx,
                        );
                    }
                    Err(err) => view.set_toast(format!("操作失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn delete_schedule(&mut self, schedule_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_schedule(&schedule_id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Schedules, cx);
                        view.set_toast("自动任务已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn proxy_subscribe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (name, url, version) = {
            let n = self.network.read(cx);
            (
                n.proxy_sub_name.read(cx).value().trim().to_owned(),
                n.proxy_sub_url.read(cx).value().trim().to_owned(),
                n.proxy_version,
            )
        };
        if name.is_empty() || url.is_empty() {
            self.set_toast("请填写订阅名称和链接", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.proxy_subscribe(&name, &url, version) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let (sub_name, sub_url) = {
                            let n = view.network.read(cx);
                            (n.proxy_sub_name.clone(), n.proxy_sub_url.clone())
                        };
                        sub_name.update(cx, |s, cx| s.set_value("", window, cx));
                        sub_url.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_page(Section::Proxies, cx);
                        view.set_toast("代理订阅已添加", cx);
                    }
                    Err(err) => view.set_toast(format!("添加订阅失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn proxy_cancel_benchmark(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.proxy_cancel_benchmark() })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => view.set_toast("已取消测速", cx),
                    Err(err) => view.set_toast(format!("取消测速失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn save_browser_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (key, name, origins_raw, version) = {
            let n = self.network.read(cx);
            (
                n.bacc_key_input.read(cx).value().trim().to_owned(),
                n.bacc_name_input.read(cx).value().trim().to_owned(),
                n.bacc_origin_input.read(cx).value().to_string(),
                n.bacc_version,
            )
        };
        let origins: Vec<String> = origins_raw
            .split([',', '，'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if key.is_empty() || name.is_empty() || origins.is_empty() {
            self.set_toast("请填写账号标识、显示名称和网站地址", cx);
            cx.notify();
            return;
        }
        let data = serde_json::json!({ "name": name, "origins": origins });
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.save_browser_account(&key, version, &data) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let (bk, bn, bo) = view.network.update(cx, |n, cx| {
                            n.bacc_version = 0;
                            cx.notify();
                            (
                                n.bacc_key_input.clone(),
                                n.bacc_name_input.clone(),
                                n.bacc_origin_input.clone(),
                            )
                        });
                        bk.update(cx, |s, cx| s.set_value("", window, cx));
                        bn.update(cx, |s, cx| s.set_value("", window, cx));
                        bo.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_page(Section::BrowserAccounts, cx);
                        view.set_toast("浏览器账号已保存", cx);
                    }
                    Err(err) => view.set_toast(format!("保存账号失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn browser_account_action(
        &mut self,
        key: String,
        action: &'static str,
        version: i64,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { client.browser_account_action(&key, action, version) },
                )
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::BrowserAccounts, cx);
                        view.set_toast(format!("账号操作 {action} 已完成"), cx);
                    }
                    Err(err) => view.set_toast(format!("账号操作失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn start_edit_browser_account(
        &mut self,
        key: String,
        name: String,
        version: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (bk, bn) = self.network.update(cx, |n, cx| {
            n.bacc_version = version;
            cx.notify();
            (n.bacc_key_input.clone(), n.bacc_name_input.clone())
        });
        bk.update(cx, |s, cx| s.set_value(key, window, cx));
        bn.update(cx, |s, cx| s.set_value(name, window, cx));
        self.set_toast("已回填账号标识与名称，补充网站地址后保存", cx);
        cx.notify();
    }

    pub fn create_asset_campaign(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let pid = self
            .assets
            .read(cx)
            .project_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let raw_targets = self
            .assets
            .read(cx)
            .targets_input
            .read(cx)
            .value()
            .to_string();
        let targets: Vec<String> = raw_targets
            .split([',', '，', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if pid.is_empty() || targets.is_empty() {
            self.set_toast("请填写项目 ID 和至少一个目标", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.create_asset_campaign(&pid, &targets) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let input = view.assets.read(cx).targets_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_asset_campaigns(cx);
                        view.set_toast("资产收集任务已创建", cx);
                    }
                    Err(err) => view.set_toast(format!("创建收集任务失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn save_intel_provider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let provider = self
            .assets
            .read(cx)
            .intel_provider_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let secret = self
            .assets
            .read(cx)
            .intel_secret_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if provider.is_empty() || secret.is_empty() {
            self.set_toast("请填写 Provider 名称和 API Key / Cookie", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { client.save_asset_provider(&provider, true, 0, &secret) },
                )
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let input = view.assets.read(cx).intel_secret_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_page(Section::Intelligence, cx);
                        view.set_toast("资产情报 Provider 已保存", cx);
                    }
                    Err(err) => view.set_toast(format!("保存 Provider 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn load_asset_campaigns(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let pid = self
            .assets
            .read(cx)
            .project_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if pid.is_empty() {
            self.set_toast("请先输入项目 ID", cx);
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.asset_campaigns(&pid) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        let rows = pages::rows_from(&value);
                        let count = rows.len();
                        view.assets.update(cx, |assets, cx| {
                            assets.campaigns = rows;
                            cx.notify();
                        });
                        view.set_toast(format!("已加载 {count} 个收集任务"), cx);
                    }
                    Err(err) => view.set_toast(format!("加载收集任务失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn asset_campaign_op(
        &mut self,
        campaign_id: String,
        action: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.asset_campaign_action(&campaign_id, action) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_asset_campaigns(cx);
                        view.set_toast(format!("收集任务操作 {action} 已提交"), cx);
                    }
                    Err(err) => view.set_toast(format!("操作失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn delete_asset_campaign(&mut self, campaign_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_asset_campaign(&campaign_id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_asset_campaigns(cx);
                        view.set_toast("收集任务已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn proxy_import_nodes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (text, version) = {
            let n = self.network.read(cx);
            (
                n.proxy_import_input.read(cx).value().trim().to_owned(),
                n.proxy_version,
            )
        };
        if text.is_empty() {
            self.set_toast("请输入要导入的代理节点 URI", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let body = serde_json::json!({ "text": text, "version": version });
            let result = cx
                .background_spawn(async move { client.proxy_operation("import", &body) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let input = view.network.read(cx).proxy_import_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_page(Section::Proxies, cx);
                        view.set_toast("代理节点已导入", cx);
                    }
                    Err(err) => view.set_toast(format!("导入节点失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn view_asset_campaign_targets(&mut self, campaign_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.asset_campaign_targets(&campaign_id) })
                .await;
            this.update(cx, |view, cx| {
                let detail = match result {
                    Ok(value) => serde_json::to_string_pretty(&value)
                        .unwrap_or_else(|_| value.to_string())
                        .chars()
                        .take(2000)
                        .collect::<String>(),
                    Err(err) => format!("读取收集目标失败：{err}"),
                };
                view.assets.update(cx, |assets, cx| {
                    assets.campaign_detail = Some(detail.into());
                    cx.notify();
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn export_asset_campaign_csv(&mut self, campaign_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let cid = campaign_id.clone();
            let result = cx
                .background_spawn(async move {
                    let bytes = client.export_asset_campaign_csv(&cid)?;
                    let dir = crate::paths::resources_dir().join("exports");
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| ApiError::Transport(e.to_string()))?;
                    let target = dir.join(format!("{}.csv", super::safe_export_filename(&cid)));
                    std::fs::write(&target, bytes)
                        .map_err(|e| ApiError::Transport(e.to_string()))?;
                    Ok::<String, ApiError>(target.display().to_string())
                })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(path) => view.set_toast(format!("已导出 CSV：{path}"), cx),
                    Err(err) => view.set_toast(format!("导出 CSV 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_traffic_hex(&mut self, cx: &mut Context<Self>) {
        self.traffic.update(cx, |t, cx| {
            t.hex_mode = !t.hex_mode;
            cx.notify();
        });
        cx.notify();
    }

    pub fn toggle_traffic_errors(&mut self, cx: &mut Context<Self>) {
        self.traffic.update(cx, |t, cx| {
            t.errors_only = !t.errors_only;
            cx.notify();
        });
        cx.notify();
    }

    pub fn select_traffic_detail(&mut self, detail: String, cx: &mut Context<Self>) {
        self.traffic.update(cx, |t, cx| {
            t.detail = Some(detail.into());
            cx.notify();
        });
        cx.notify();
    }

    pub fn load_session_traffic(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let sid = self
            .traffic
            .read(cx)
            .session_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let seq = TRAFFIC_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if sid.is_empty() {
            self.set_toast("请先输入会话 ID", cx);
            cx.notify();
            return;
        }
        let query = self
            .traffic
            .read(cx)
            .query_input
            .read(cx)
            .value()
            .to_string();
        let errors_only = self.traffic.read(cx).errors_only;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.session_traffic(&sid, &query, errors_only) })
                .await;
            this.update(cx, |view, cx| {
                // 丢弃快速切换会话 ID 或过滤条件后的过期响应。
                if TRAFFIC_SEQ.load(std::sync::atomic::Ordering::SeqCst) != seq {
                    return;
                }
                match result {
                    Ok(value) => {
                        let records = pages::rows_from(&value);
                        let raw_records = pages::find_items(&value)
                            .into_iter()
                            .map(|item| {
                                serde_json::to_string_pretty(item)
                                    .unwrap_or_else(|_| item.to_string())
                            })
                            .collect();
                        let count = records.len();
                        view.traffic.update(cx, |t, cx| {
                            t.records = records;
                            t.raw_records = raw_records;
                            t.detail = None;
                            cx.notify();
                        });
                        view.set_toast(format!("已加载 {count} 条流量记录"), cx);
                    }
                    Err(err) => view.set_toast(format!("加载流量失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn send_api_request(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (method, path, body_raw) = {
            let sp = self.settings_page.read(cx);
            (
                sp.api_method_input.read(cx).value().trim().to_owned(),
                sp.api_path_input.read(cx).value().trim().to_owned(),
                sp.api_body_input.read(cx).value().trim().to_owned(),
            )
        };
        let body = if body_raw.is_empty() {
            None
        } else {
            match serde_json::from_str::<Value>(&body_raw) {
                Ok(v) => Some(v),
                Err(err) => {
                    self.settings_page.update(cx, |sp, cx| {
                        sp.api_response = Some(format!("请求体 JSON 解析失败：{err}").into());
                        cx.notify();
                    });
                    cx.notify();
                    return;
                }
            }
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.raw_request(&method, &path, body.as_ref()) })
                .await;
            this.update(cx, |view, cx| {
                let text = match result {
                    Ok(value) => serde_json::to_string_pretty(&value)
                        .unwrap_or_else(|_| value.to_string())
                        .chars()
                        .take(4000)
                        .collect::<String>(),
                    Err(err) => format!("请求失败：{err}"),
                };
                view.settings_page.update(cx, |sp, cx| {
                    sp.api_response = Some(text.into());
                    cx.notify();
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn inspect_storage(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let sid = self
            .settings_page
            .read(cx)
            .storage_session_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if sid.is_empty() {
            self.set_toast("请输入会话 ID", cx);
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.session_storage(&sid) })
                .await;
            this.update(cx, |view, cx| {
                let text = match result {
                    Ok(value) => serde_json::to_string_pretty(&value)
                        .unwrap_or_else(|_| value.to_string())
                        .chars()
                        .take(1500)
                        .collect::<String>(),
                    Err(err) => format!("查询存储失败：{err}"),
                };
                view.settings_page.update(cx, |sp, cx| {
                    sp.storage_result = Some(text.into());
                    cx.notify();
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn cleanup_storage(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let sid = self
            .settings_page
            .read(cx)
            .storage_session_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if sid.is_empty() {
            self.set_toast("请输入会话 ID", cx);
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.cleanup_session_storage(&sid, true, true) })
                .await;
            this.update(cx, |view, cx| {
                let text = match result {
                    Ok(value) => format!(
                        "已触发清理：{}",
                        serde_json::to_string(&value).unwrap_or_default()
                    ),
                    Err(err) => format!("清理失败：{err}"),
                };
                view.settings_page.update(cx, |sp, cx| {
                    sp.storage_result = Some(text.into());
                    cx.notify();
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn check_updates(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.settings_page.update(cx, |sp, cx| {
            sp.update_status = "正在检查更新…".into();
            cx.notify();
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.check_updates() })
                .await;
            this.update(cx, |view, cx| {
                let status: gpui_kit::SharedString = match result {
                    Ok(value) => {
                        let available = value
                            .get("update_available")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let latest = value
                            .get("latest_version")
                            .and_then(Value::as_str)
                            .unwrap_or("-");
                        if available {
                            format!("发现新版本：{latest}").into()
                        } else {
                            format!("当前已是最新（最新检查：{latest}）").into()
                        }
                    }
                    Err(err) => format!("检查更新失败：{err}").into(),
                };
                view.settings_page.update(cx, |sp, cx| {
                    sp.update_status = status;
                    cx.notify();
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn proxy_quick_op(&mut self, op: &'static str, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let version = self.network.read(cx).proxy_version;
        self.set_toast(format!("正在执行代理操作：{op}…"), cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let body = serde_json::json!({ "version": version });
            let result = cx
                .background_spawn(async move { client.proxy_operation(op, &body) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Proxies, cx);
                        view.set_toast(format!("代理操作 {op} 已发起"), cx);
                    }
                    Err(err) => view.set_toast(format!("代理操作 {op} 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
