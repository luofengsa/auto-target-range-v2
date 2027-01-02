// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 模型、供应商、命名链、配额查询、OAuth 与智能体模型绑定相关操作。

use gpui_kit::{AppContext as _, Context, Window};
use serde_json::Value;

use crate::nav::Section;
use crate::pages;

use super::AppView;

impl AppView {
    pub fn load_models_extras(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let (providers_res, naming_res) = cx
                .background_spawn(
                    async move { (client.list_providers(), client.get_naming_chain()) },
                )
                .await;
            this.update(cx, |view, cx| {
                if let Ok(value) = providers_res {
                    let rows = pages::rows_from(&value);
                    view.models.update(cx, |m, cx| {
                        m.providers = rows;
                        cx.notify();
                    });
                }
                if let Ok(value) = naming_res
                    && let Some(arr) = value.get("chain").and_then(Value::as_array)
                {
                    let chain: Vec<String> = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    view.models.update(cx, |m, cx| {
                        m.naming_chain = chain;
                        cx.notify();
                    });
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn test_model(&mut self, model: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.set_toast(format!("正在测试模型 {model}…"), cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let target = model.clone();
            let result = cx
                .background_spawn(async move { client.test_model(&target) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        if value.get("ok").and_then(Value::as_bool) == Some(true) {
                            view.set_toast(format!("模型 {model} 连通正常"), cx);
                        } else {
                            let err = value
                                .get("error")
                                .and_then(Value::as_str)
                                .unwrap_or("测试未通过");
                            view.set_toast(format!("模型 {model}：{err}"), cx);
                        }
                    }
                    Err(err) => view.set_toast(format!("测试失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn delete_model(&mut self, model: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_model(&model) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Models, cx);
                        view.set_toast("模型已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除模型失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn add_provider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (name, base_url, api_key, editing) = {
            let m = self.models.read(cx);
            (
                m.provider_name.read(cx).value().trim().to_owned(),
                m.provider_base_url.read(cx).value().trim().to_owned(),
                m.provider_api_key.read(cx).value().trim().to_owned(),
                m.editing_provider.clone(),
            )
        };
        if name.is_empty() || base_url.is_empty() {
            self.set_toast("请填写供应商名称和 Base URL", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if let Some(original) = editing {
                        let key_opt = if api_key.is_empty() {
                            None
                        } else {
                            Some(api_key.as_str())
                        };
                        client.update_provider(
                            &original,
                            &name,
                            "openai_compatible",
                            &base_url,
                            key_opt,
                        )
                    } else {
                        client.add_provider(&name, &base_url, &api_key)
                    }
                })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let (pn, pb, pk) = view.models.update(cx, |m, cx| {
                            m.editing_provider = None;
                            cx.notify();
                            (
                                m.provider_name.clone(),
                                m.provider_base_url.clone(),
                                m.provider_api_key.clone(),
                            )
                        });
                        pn.update(cx, |s, cx| s.set_value("", window, cx));
                        pb.update(cx, |s, cx| s.set_value("", window, cx));
                        pk.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_models_extras(cx);
                        view.load_page(Section::Models, cx);
                        view.set_toast("供应商已保存", cx);
                    }
                    Err(err) => view.set_toast(format!("保存供应商失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn start_edit_provider(
        &mut self,
        name: String,
        base_url: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (pn, pb, pk) = self.models.update(cx, |m, cx| {
            m.editing_provider = Some(name.clone());
            cx.notify();
            (
                m.provider_name.clone(),
                m.provider_base_url.clone(),
                m.provider_api_key.clone(),
            )
        });
        pn.update(cx, |s, cx| s.set_value(name, window, cx));
        pb.update(cx, |s, cx| s.set_value(base_url, window, cx));
        pk.update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    pub fn cancel_edit_provider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (pn, pb, pk) = self.models.update(cx, |m, cx| {
            m.editing_provider = None;
            cx.notify();
            (
                m.provider_name.clone(),
                m.provider_base_url.clone(),
                m.provider_api_key.clone(),
            )
        });
        pn.update(cx, |s, cx| s.set_value("", window, cx));
        pb.update(cx, |s, cx| s.set_value("", window, cx));
        pk.update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    pub fn delete_provider(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_provider(&name) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_models_extras(cx);
                        view.load_page(Section::Models, cx);
                        view.set_toast("供应商已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除供应商失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn fetch_provider_models(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.set_toast(format!("正在从 {name} 拉取模型列表…"), cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let target = name.clone();
            let result = cx
                .background_spawn(async move { client.fetch_provider_models(&target) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        let count = value
                            .get("models")
                            .and_then(Value::as_array)
                            .map_or(0, Vec::len);
                        if value.get("ok").and_then(Value::as_bool) == Some(true) {
                            view.set_toast(format!("{name} 可用模型 {count} 个"), cx);
                        } else {
                            let err = value
                                .get("error")
                                .and_then(Value::as_str)
                                .unwrap_or("拉取失败");
                            view.set_toast(format!("{name}：{err}"), cx);
                        }
                    }
                    Err(err) => view.set_toast(format!("拉取失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn save_naming_chain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let raw = self
            .models
            .read(cx)
            .naming_input
            .read(cx)
            .value()
            .to_string();
        let models: Vec<String> = raw
            .split([',', '，'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.set_naming_chain(&models) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(value) => {
                        if let Some(arr) = value.get("chain").and_then(Value::as_array) {
                            let chain: Vec<String> = arr
                                .iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect();
                            view.models.update(cx, |m, cx| {
                                m.naming_chain = chain;
                                cx.notify();
                            });
                        }
                        let input = view.models.read(cx).naming_input.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.set_toast("会话命名链已保存", cx);
                    }
                    Err(err) => view.set_toast(format!("保存命名链失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn add_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (provider, model) = {
            let m = self.models.read(cx);
            (
                m.new_model_provider.read(cx).value().trim().to_owned(),
                m.new_model_id.read(cx).value().trim().to_owned(),
            )
        };
        if provider.is_empty() || model.is_empty() {
            self.set_toast("请填写所属供应商与模型 ID", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.add_model(&provider, &model) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        let input = view.models.read(cx).new_model_id.clone();
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_page(Section::Models, cx);
                        view.set_toast("模型已添加", cx);
                    }
                    Err(err) => view.set_toast(format!("添加模型失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn assign_agent_model(&mut self, agent_key: String, model: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let target_key = agent_key.clone();
            let result = cx
                .background_spawn(async move { client.assign_agent_model(&target_key, &model) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        if let Some(map) = value.get("assignments").and_then(Value::as_object) {
                            let assignments = map
                                .iter()
                                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                                .collect();
                            view.models.update(cx, |m, cx| {
                                m.agent_assignments = assignments;
                                cx.notify();
                            });
                        }
                        view.set_toast(format!("已更新 {agent_key} 的模型指派"), cx);
                    }
                    Err(err) => view.set_toast(format!("指派失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn query_provider_quota(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.set_toast(format!("正在查询 {name} 额度…"), cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let target = name.clone();
            let result = cx
                .background_spawn(async move { client.provider_quota(&target, true) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        let status = value
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown");
                        let msg = value
                            .get("message")
                            .or_else(|| value.get("error"))
                            .and_then(Value::as_str)
                            .unwrap_or(status);
                        view.set_toast(format!("{name} 额度：{msg}"), cx);
                    }
                    Err(err) => view.set_toast(format!("查询额度失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn oauth_start_provider(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.set_toast(format!("正在启动 {name} OAuth 授权…"), cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let target = name.clone();
            let result = cx
                .background_spawn(async move { client.oauth_start(&target) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        if let Some(flow_id) = value.get("flow_id").and_then(Value::as_str) {
                            let flow = flow_id.to_owned();
                            let key = name.clone();
                            view.models.update(cx, |m, cx| {
                                m.oauth_flows.insert(key, flow);
                                cx.notify();
                            });
                        }
                        let code = value
                            .get("user_code")
                            .and_then(Value::as_str)
                            .unwrap_or("-");
                        let url = value
                            .get("verification_uri")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        view.set_toast(format!("OAuth 验证码：{code} {url}"), cx);
                    }
                    Err(err) => view.set_toast(format!("启动 OAuth 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn oauth_poll_provider(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let flow_id = self
            .models
            .read(cx)
            .oauth_flows
            .get(&name)
            .cloned()
            .unwrap_or_default();
        if flow_id.is_empty() {
            self.set_toast("请先点击「OAuth」启动授权", cx);
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            let target = name.clone();
            let result = cx
                .background_spawn(async move { client.oauth_poll(&target, &flow_id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        let status = value
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("pending");
                        if status == "authenticated" {
                            let key = name.clone();
                            view.models.update(cx, |m, cx| {
                                m.oauth_flows.remove(&key);
                                cx.notify();
                            });
                            view.load_models_extras(cx);
                        }
                        view.set_toast(format!("{name} OAuth 状态：{status}"), cx);
                    }
                    Err(err) => view.set_toast(format!("轮询 OAuth 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn oauth_logout_provider(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let target = name.clone();
            let result = cx
                .background_spawn(async move { client.oauth_logout(&target, false) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        let key = name.clone();
                        view.models.update(cx, |m, cx| {
                            m.oauth_flows.remove(&key);
                            cx.notify();
                        });
                        view.load_models_extras(cx);
                        view.set_toast(format!("{name} OAuth 已退出"), cx);
                    }
                    Err(err) => view.set_toast(format!("退出 OAuth 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
