// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 2 模型、供应商、智能体编队指派与命名链存储（基于 Fernet 加密 `settings` 表）。

use axum::{
    Json,
    extract::{Path as AxumPath, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

use crate::{AppState, settings::SettingsStore};

const KIND_PROVIDER: &str = "model_provider";
const KIND_MODEL: &str = "model_entry";
const KIND_AGENT: &str = "agent_assignment";
const KIND_NAMING: &str = "naming_chain";
const KIND_OAUTH: &str = "provider_oauth";

#[derive(Debug, Deserialize)]
pub struct ProviderPayload {
    pub name: String,
    #[serde(default = "default_provider_type")]
    pub provider: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(alias = "api_key")]
    pub api_key_value: Option<String>,
}

fn default_provider_type() -> String {
    "openai_compatible".to_owned()
}

#[derive(Debug, Deserialize)]
pub struct ModelPayload {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub display_name: String,
}

#[derive(Debug, Deserialize)]
pub struct NamingPayload {
    pub models: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct AgentAssignPayload {
    #[serde(default)]
    pub model: String,
}

fn save_latest(store: &SettingsStore, kind: &str, id: &str, value: &Value) -> Result<i64, String> {
    let ver = store
        .get(kind, id)
        .map_err(|e| e.to_string())?
        .map_or(0, |r| r.version);
    store.save(kind, id, value, ver).map_err(|e| e.to_string())
}

fn delete_latest(store: &SettingsStore, kind: &str, id: &str) -> Result<(), String> {
    let Some(row) = store.get(kind, id).map_err(|e| e.to_string())? else {
        return Err("不存在".to_owned());
    };
    store
        .delete(kind, id, row.version)
        .map_err(|e| e.to_string())
}

fn providers_view(store: &SettingsStore) -> Value {
    let providers: Vec<Value> = store
        .list(KIND_PROVIDER)
        .unwrap_or_default()
        .into_iter()
        .map(|row| {
            let key_configured = row
                .data
                .get("api_key")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty());
            serde_json::json!({
                "name": row.id,
                "provider": row.data.get("provider").and_then(Value::as_str).unwrap_or("openai_compatible"),
                "base_url": row.data.get("base_url").and_then(Value::as_str).unwrap_or(""),
                "key_configured": key_configured,
                "version": row.version,
            })
        })
        .collect();
    serde_json::json!({ "providers": providers })
}

fn models_view(store: &SettingsStore) -> Value {
    let models: Vec<Value> = store
        .list(KIND_MODEL)
        .unwrap_or_default()
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "key": row.id,
                "provider": row.data.get("provider").and_then(Value::as_str).unwrap_or(""),
                "model": row.data.get("model").and_then(Value::as_str).unwrap_or(&row.id),
                "display_name": row.data.get("display_name").and_then(Value::as_str).unwrap_or(""),
                "version": row.version,
            })
        })
        .collect();
    serde_json::json!({ "models": models })
}

fn require_store(state: &AppState) -> Result<&SettingsStore, Response> {
    state.settings.as_ref().ok_or_else(|| {
        (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "detail": "未配置 --resources-db / --catalog-key" })),
        )
            .into_response()
    })
}

pub async fn list_providers(State(state): State<AppState>) -> Response {
    match require_store(&state) {
        Ok(store) => Json(providers_view(store)).into_response(),
        Err(resp) => resp,
    }
}

pub async fn add_provider(
    State(state): State<AppState>,
    Json(payload): Json<ProviderPayload>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let name = payload.name.trim();
    if name.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "供应商名称不能为空" })),
        )
            .into_response();
    }
    let data = serde_json::json!({
        "name": name,
        "provider": payload.provider.trim(),
        "base_url": payload.base_url.trim().trim_end_matches('/'),
        "api_key": payload.api_key_value.unwrap_or_default().trim(),
    });
    match save_latest(store, KIND_PROVIDER, name, &data) {
        Ok(_) => (StatusCode::CREATED, Json(providers_view(store))).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err })),
        )
            .into_response(),
    }
}

pub async fn update_provider(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
    Json(payload): Json<ProviderPayload>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let existing = store.get(KIND_PROVIDER, &name).ok().flatten();
    let kept_key = existing
        .as_ref()
        .and_then(|r| r.data.get("api_key"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let next_key = match payload.api_key_value {
        Some(k) => k.trim().to_owned(),
        None => kept_key,
    };
    let next_name = if payload.name.trim().is_empty() {
        name.clone()
    } else {
        payload.name.trim().to_owned()
    };
    let mut data = existing
        .as_ref()
        .and_then(|r| r.data.as_object())
        .cloned()
        .unwrap_or_default();
    data.insert("name".to_owned(), Value::String(next_name.clone()));
    data.insert(
        "provider".to_owned(),
        Value::String(payload.provider.trim().to_owned()),
    );
    data.insert(
        "base_url".to_owned(),
        Value::String(payload.base_url.trim().trim_end_matches('/').to_owned()),
    );
    data.insert("api_key".to_owned(), Value::String(next_key));
    match save_latest(store, KIND_PROVIDER, &next_name, &Value::Object(data)) {
        Ok(_) => {
            if next_name != name {
                let _ = delete_latest(store, KIND_PROVIDER, &name);
            }
            Json(providers_view(store)).into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err })),
        )
            .into_response(),
    }
}

pub async fn delete_provider(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    match delete_latest(store, KIND_PROVIDER, &name) {
        Ok(()) => Json(providers_view(store)).into_response(),
        Err(_) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("供应商不存在：{name}") })),
        )
            .into_response(),
    }
}

pub async fn fetch_provider_models(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Some(row) = store.get(KIND_PROVIDER, &name).ok().flatten() else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "ok": false, "error": format!("供应商不存在：{name}"), "models": [] })),
        )
            .into_response();
    };
    let base_url = row
        .data
        .get("base_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_end_matches('/');
    let api_key = row
        .data
        .get("api_key")
        .and_then(Value::as_str)
        .unwrap_or("");
    let provider_type = row
        .data
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let is_anthropic =
        provider_type.contains("anthropic") || base_url.to_lowercase().contains("anthropic.com");
    let base_url = match crate::gateway::validate_http_url(base_url) {
        Ok(u) => u,
        Err(err) => {
            return Json(serde_json::json!({ "ok": false, "error": err, "models": [] }))
                .into_response();
        }
    };
    let url = format!("{base_url}/models");
    let client = match crate::gateway::shared_client() {
        Ok(c) => c,
        Err(err) => {
            return Json(serde_json::json!({ "ok": false, "error": err, "models": [] }))
                .into_response();
        }
    };
    let mut req = client.get(&url).timeout(Duration::from_secs(15));
    if !api_key.is_empty() {
        if is_anthropic {
            req = req
                .header("x-api-key", api_key)
                .header("anthropic-version", "2023-06-01");
        } else {
            req = req.header("authorization", format!("Bearer {api_key}"));
        }
    }
    match req.send().await {
        Ok(resp) if resp.status().is_success() => {
            let text = resp.text().await.unwrap_or_default();
            let models: Vec<String> = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| {
                    v.get("data")
                        .or_else(|| v.get("models"))
                        .and_then(Value::as_array)
                        .cloned()
                })
                .map(|arr| {
                    arr.into_iter()
                        .filter_map(|item| {
                            item.get("id")
                                .or_else(|| item.get("name"))
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                        })
                        .collect()
                })
                .unwrap_or_default();
            Json(serde_json::json!({ "ok": true, "models": models })).into_response()
        }
        Ok(resp) => Json(serde_json::json!({
            "ok": false,
            "error": format!("HTTP {}", resp.status().as_u16()),
            "models": [],
        }))
        .into_response(),
        Err(err) => Json(serde_json::json!({
            "ok": false,
            "error": err.to_string(),
            "models": [],
        }))
        .into_response(),
    }
}

pub async fn list_models(State(state): State<AppState>) -> Response {
    match require_store(&state) {
        Ok(store) => Json(models_view(store)).into_response(),
        Err(resp) => resp,
    }
}

pub async fn add_model(
    State(state): State<AppState>,
    Json(payload): Json<ModelPayload>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let provider = payload.provider.trim();
    let model = payload.model.trim();
    if provider.is_empty() || model.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "请填写 provider 与 model" })),
        )
            .into_response();
    }
    let key = format!("{provider}:{model}");
    let data = serde_json::json!({
        "provider": provider,
        "model": model,
        "display_name": if payload.display_name.trim().is_empty() { model } else { payload.display_name.trim() },
    });
    match save_latest(store, KIND_MODEL, &key, &data) {
        Ok(_) => (StatusCode::CREATED, Json(models_view(store))).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err })),
        )
            .into_response(),
    }
}

pub async fn delete_model(
    State(state): State<AppState>,
    AxumPath(model): AxumPath<String>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    match delete_latest(store, KIND_MODEL, &model) {
        Ok(()) => Json(models_view(store)).into_response(),
        Err(_) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("模型不存在：{model}") })),
        )
            .into_response(),
    }
}

pub async fn get_naming_chain(State(state): State<AppState>) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let chain = store
        .get(KIND_NAMING, "default")
        .ok()
        .flatten()
        .and_then(|r| r.data.get("chain").cloned())
        .unwrap_or_else(|| Value::Array(Vec::new()));
    Json(serde_json::json!({ "chain": chain })).into_response()
}

pub async fn set_naming_chain(
    State(state): State<AppState>,
    Json(payload): Json<NamingPayload>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let clean: Vec<String> = payload
        .models
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    let data = serde_json::json!({ "chain": clean });
    match save_latest(store, KIND_NAMING, "default", &data) {
        Ok(_) => Json(data).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err })),
        )
            .into_response(),
    }
}

fn agents_view(store: &SettingsStore) -> Value {
    let assignments: serde_json::Map<String, Value> = store
        .list(KIND_AGENT)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| {
            let model = row.data.get("model")?.as_str()?;
            (!model.is_empty()).then_some((row.id, Value::String(model.to_owned())))
        })
        .collect();
    let roster = serde_json::json!([
        { "key": "master", "name": "灵枢主控", "role": "规划与调度" },
        { "key": "web", "name": "Web 专项", "role": "Web 安全分析" },
        { "key": "pwn", "name": "Pwn 专项", "role": "二进制分析" },
        { "key": "reverse", "name": "逆向专项", "role": "逆向工程" },
        { "key": "crypto", "name": "密码专项", "role": "密码学分析" },
        { "key": "misc", "name": "Misc 专项", "role": "杂项分析" },
    ]);
    serde_json::json!({
        "roster": roster,
        "assignments": Value::Object(assignments),
        "models": models_view(store)["models"],
    })
}

pub async fn list_agents(State(state): State<AppState>) -> Response {
    match require_store(&state) {
        Ok(store) => Json(agents_view(store)).into_response(),
        Err(resp) => resp,
    }
}

pub async fn assign_agent(
    State(state): State<AppState>,
    AxumPath(agent_key): AxumPath<String>,
    Json(payload): Json<AgentAssignPayload>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let model = payload.model.trim();
    let res = if model.is_empty() {
        let _ = delete_latest(store, KIND_AGENT, &agent_key);
        Ok(0)
    } else {
        save_latest(
            store,
            KIND_AGENT,
            &agent_key,
            &serde_json::json!({ "model": model }),
        )
    };
    match res {
        Ok(_) => Json(agents_view(store)).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": err })),
        )
            .into_response(),
    }
}

/// 供应商额度查询（`GET /api/providers/{name}/quota`）：
/// 对 DeepSeek、OpenRouter、Kimi/Moonshot 及自定义 `quota_url` 发起真实 HTTP 查询；
/// 其余兼容供应商返回密钥配置状态。
pub async fn provider_quota(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Some(row) = store.get(KIND_PROVIDER, &name).ok().flatten() else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "status": "not_found", "message": format!("供应商不存在：{name}") })),
        )
            .into_response();
    };
    let api_key = row
        .data
        .get("api_key")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if api_key.is_empty() {
        return Json(serde_json::json!({
            "provider": name,
            "status": "missing_key",
            "message": "未配置 API Key",
        }))
        .into_response();
    }
    let provider_type = row
        .data
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let base_url = row
        .data
        .get("base_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_end_matches('/');
    let quota_url = row
        .data
        .get("quota_url")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| {
            if provider_type.contains("deepseek") || base_url.contains("api.deepseek.com") {
                Some("https://api.deepseek.com/user/balance".to_owned())
            } else if provider_type.contains("openrouter") || base_url.contains("openrouter.ai") {
                Some("https://openrouter.ai/api/v1/auth/key".to_owned())
            } else if provider_type.contains("kimi")
                || provider_type.contains("moonshot")
                || base_url.contains("api.moonshot.cn")
            {
                Some("https://api.moonshot.cn/v1/users/me/balance".to_owned())
            } else {
                None
            }
        });
    let Some(url) = quota_url else {
        return Json(serde_json::json!({
            "provider": name,
            "status": "configured",
            "message": "密钥已配置（该供应商未提供标准余额查询端点）",
        }))
        .into_response();
    };
    let url = match crate::gateway::validate_http_url(&url) {
        Ok(u) => u,
        Err(err) => {
            return Json(serde_json::json!({
                "provider": name,
                "status": "error",
                "message": err,
            }))
            .into_response();
        }
    };
    let client = match crate::gateway::shared_client() {
        Ok(c) => c,
        Err(err) => {
            return Json(serde_json::json!({
                "provider": name,
                "status": "error",
                "message": err,
            }))
            .into_response();
        }
    };
    match client
        .get(&url)
        .timeout(Duration::from_secs(12))
        .header("authorization", format!("Bearer {api_key}"))
        .send()
        .await
    {
        Ok(resp) => {
            let code = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            if !(200..300).contains(&code) {
                return Json(serde_json::json!({
                    "provider": name,
                    "status": "error",
                    "http_status": code,
                    "message": format!("余额查询失败：HTTP {code}"),
                }))
                .into_response();
            }
            let raw: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let message = if let Some(b) = raw
                .get("balance_infos")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|item| item.get("total_balance"))
                .and_then(Value::as_str)
            {
                let cur = raw
                    .get("balance_infos")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(|item| item.get("currency"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                format!("余额：{b} {cur}").trim().to_owned()
            } else if let Some(bal) = raw
                .get("data")
                .and_then(|d| d.get("available_balance"))
                .and_then(Value::as_f64)
            {
                format!("可用余额：{bal:.2}")
            } else if let Some(usage) = raw
                .get("data")
                .and_then(|d| d.get("usage"))
                .and_then(Value::as_f64)
            {
                match raw
                    .get("data")
                    .and_then(|d| d.get("limit"))
                    .and_then(Value::as_f64)
                {
                    Some(limit) => format!("已用 {usage:.4} / 限额 {limit:.4}"),
                    None => format!("已用 {usage:.4}"),
                }
            } else {
                "已获取余额".to_owned()
            };
            Json(serde_json::json!({
                "provider": name,
                "status": "ok",
                "message": message,
                "data": raw,
            }))
            .into_response()
        }
        Err(err) => Json(serde_json::json!({
            "provider": name,
            "status": "error",
            "message": err.to_string(),
        }))
        .into_response(),
    }
}

/// 启动供应商 OAuth 设备流（`POST /api/providers/{name}/oauth/start`）。
///
/// 若供应商 `oauth_device_url`（或环境变量配置）存在，则发起真实 OAuth Device Authorization 请求；
/// 否则返回明确的配置提示（不伪造 token）。
pub async fn oauth_start(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Some(row) = store.get(KIND_PROVIDER, &name).ok().flatten() else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "ok": false, "detail": format!("供应商不存在：{name}") })),
        )
            .into_response();
    };
    let provider_type = row
        .data
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("");
    let auth_url = row
        .data
        .get("oauth_device_url")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| match provider_type {
            "kimi" | "moonshot" => {
                Some("https://auth.kimi.com/api/oauth/device_authorization".to_owned())
            }
            _ => None,
        });
    let Some(device_url) = auth_url else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "ok": false,
                "status": "unsupported",
                "detail": format!("供应商 {name} 未配置 OAuth 设备授权端点"),
            })),
        )
            .into_response();
    };

    let client_id = row
        .data
        .get("oauth_client_id")
        .and_then(Value::as_str)
        .unwrap_or("spiritscout");
    let device_url = match crate::gateway::validate_http_url(&device_url) {
        Ok(u) => u,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "ok": false, "detail": err })),
            )
                .into_response();
        }
    };
    let client = match crate::gateway::shared_client() {
        Ok(c) => c,
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "ok": false, "detail": err })),
            )
                .into_response();
        }
    };
    match client
        .post(&device_url)
        .timeout(Duration::from_secs(15))
        .form(&[("client_id", client_id)])
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let text = resp.text().await.unwrap_or_default();
            let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let device_code = parsed
                .get("device_code")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let user_code = parsed
                .get("user_code")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let verification_uri = parsed
                .get("verification_uri_complete")
                .or_else(|| parsed.get("verification_uri"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let interval = parsed.get("interval").and_then(Value::as_u64).unwrap_or(5);
            let state_data = serde_json::json!({
                "status": "pending",
                "device_code": device_code,
                "user_code": user_code,
                "verification_uri": verification_uri,
                "interval": interval,
            });
            let _ = save_latest(store, KIND_OAUTH, &name, &state_data);
            Json(serde_json::json!({
                "ok": true,
                "provider": name,
                "status": "pending",
                "user_code": user_code,
                "verification_uri": verification_uri,
                "interval": interval,
            }))
            .into_response()
        }
        Ok(resp) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({
                "ok": false,
                "status": "error",
                "detail": format!("OAuth 设备授权请求失败：HTTP {}", resp.status().as_u16()),
            })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({
                "ok": false,
                "status": "error",
                "detail": err.to_string(),
            })),
        )
            .into_response(),
    }
}

/// 轮询 OAuth 设备流授权状态（`POST /api/providers/{name}/oauth/poll`）。
pub async fn oauth_poll(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Some(oauth_row) = store.get(KIND_OAUTH, &name).ok().flatten() else {
        return (
            StatusCode::NOT_FOUND,
            Json(
                serde_json::json!({ "ok": false, "status": "idle", "detail": "未启动 OAuth 流程" }),
            ),
        )
            .into_response();
    };
    let status = oauth_row
        .data
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("pending");
    if status == "authorized" {
        return Json(serde_json::json!({
            "ok": true,
            "provider": name,
            "status": "authorized",
        }))
        .into_response();
    }
    let Some(provider_row) = store.get(KIND_PROVIDER, &name).ok().flatten() else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "ok": false, "detail": "供应商不存在" })),
        )
            .into_response();
    };
    let provider_type = provider_row
        .data
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("");
    let token_url = provider_row
        .data
        .get("oauth_token_url")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| match provider_type {
            "kimi" | "moonshot" => Some("https://auth.kimi.com/api/oauth/token".to_owned()),
            _ => None,
        });
    let Some(token_url) = token_url else {
        return Json(serde_json::json!({
            "ok": false,
            "status": "pending",
            "detail": "未配置 OAuth token 轮询端点",
        }))
        .into_response();
    };
    let device_code = oauth_row
        .data
        .get("device_code")
        .and_then(Value::as_str)
        .unwrap_or("");
    let client_id = provider_row
        .data
        .get("oauth_client_id")
        .and_then(Value::as_str)
        .unwrap_or("spiritscout");
    let token_url = match crate::gateway::validate_http_url(&token_url) {
        Ok(u) => u,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "ok": false, "detail": err })),
            )
                .into_response();
        }
    };
    let client = match crate::gateway::shared_client() {
        Ok(c) => c,
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "ok": false, "detail": err })),
            )
                .into_response();
        }
    };
    match client
        .post(&token_url)
        .timeout(Duration::from_secs(15))
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", device_code),
            ("client_id", client_id),
        ])
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let text = resp.text().await.unwrap_or_default();
            let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if let Some(access_token) = parsed.get("access_token").and_then(Value::as_str)
                && !access_token.is_empty()
            {
                let mut pdata = provider_row.data.as_object().cloned().unwrap_or_default();
                pdata.insert("api_key".to_owned(), Value::String(access_token.to_owned()));
                let _ = save_latest(store, KIND_PROVIDER, &name, &Value::Object(pdata));
                let _ = save_latest(
                    store,
                    KIND_OAUTH,
                    &name,
                    &serde_json::json!({ "status": "authorized" }),
                );
                return Json(serde_json::json!({
                    "ok": true,
                    "provider": name,
                    "status": "authorized",
                }))
                .into_response();
            }
            Json(serde_json::json!({
                "ok": false,
                "provider": name,
                "status": "pending",
            }))
            .into_response()
        }
        Ok(resp) => {
            let status_code = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            if text.contains("authorization_pending") || text.contains("slow_down") {
                Json(serde_json::json!({
                    "ok": false,
                    "provider": name,
                    "status": "pending",
                }))
                .into_response()
            } else {
                Json(serde_json::json!({
                    "ok": false,
                    "provider": name,
                    "status": "error",
                    "detail": format!("HTTP {status_code}"),
                }))
                .into_response()
            }
        }
        Err(err) => Json(serde_json::json!({
            "ok": false,
            "provider": name,
            "status": "error",
            "detail": err.to_string(),
        }))
        .into_response(),
    }
}

/// 登出供应商 OAuth 会话（`DELETE /api/providers/{name}/oauth`）。
pub async fn oauth_logout(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    let store = match require_store(&state) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let _ = delete_latest(store, KIND_OAUTH, &name);
    if let Some(row) = store.get(KIND_PROVIDER, &name).ok().flatten() {
        let mut data = row.data.as_object().cloned().unwrap_or_default();
        data.insert("api_key".to_owned(), Value::String(String::new()));
        let _ = save_latest(store, KIND_PROVIDER, &name, &Value::Object(data));
    }
    Json(serde_json::json!({
        "ok": true,
        "provider": name,
        "status": "logged_out",
    }))
    .into_response()
}
