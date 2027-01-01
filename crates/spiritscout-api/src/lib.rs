// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! SpiritScout 后端的类型化同步客户端。
//!
//! 只依赖 std + ureq，不依赖 GPUI：界面层在后台执行器里调用，纯逻辑可单测。
//! 认证沿用后端约定：登录接口写签名 Cookie，后续请求自动携带。

pub mod models;
pub mod sse;

use std::io::{BufRead, BufReader};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::Value;

pub use models::{
    CreateSessionRequest, Health, PendingApproval, PendingQuestion, SessionItem, SessionList,
};
pub use sse::{SseEvent, SseParser};

/// URL 路径段编码，避免桌面端直接依赖 `urlencoding`。
pub fn encode_path_segment(value: &str) -> String {
    urlencoding::encode(value).into_owned()
}

/// 接口错误：区分需要登录、HTTP 状态错误与传输错误，界面按类型给出不同提示。
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("需要管理员登录")]
    Unauthorized,
    #[error("HTTP {status}：{detail}")]
    Status { status: u16, detail: String },
    #[error("无法连接后端：{0}")]
    Transport(String),
    #[error("响应解析失败：{0}")]
    Decode(String),
}

pub type ApiResult<T> = Result<T, ApiError>;

/// 后端客户端；内部共享连接池与 Cookie，`Clone` 开销很小。
#[derive(Clone)]
pub struct Client {
    base: String,
    agent: ureq::Agent,
}

impl Client {
    pub fn new(base_url: impl Into<String>) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_recv_body(Some(Duration::from_secs(60)))
            .timeout_global(Some(Duration::from_secs(60)))
            // 业务错误由我们自己根据状态码解析，不让 ureq 把 4xx/5xx 变成 Err。
            .http_status_as_error(false)
            .build();
        Self {
            base: base_url.into().trim_end_matches('/').to_owned(),
            agent: config.into(),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base, path.trim_start_matches('/'))
    }

    /// 免登录探活；桌面端用它判断后端就绪。
    pub fn health(&self) -> ApiResult<Health> {
        self.get_json("/api/health")
    }

    /// 管理员登录；成功后 Cookie 留在 Agent 中。
    pub fn login(&self, username: &str, password: &str) -> ApiResult<()> {
        let body = serde_json::json!({ "username": username, "password": password });
        self.post_json::<Value>("/api/auth/login", &body)
            .map(|_| ())
    }

    pub fn sessions(&self) -> ApiResult<SessionList> {
        self.get_json("/api/sessions")
    }

    pub fn session_detail(&self, session_id: &str) -> ApiResult<Value> {
        let path = format!("/api/sessions/{}", urlencoding::encode(session_id));
        self.get_json(&path)
    }

    /// 创建新任务（`POST /api/sessions`）。
    pub fn create_session(&self, request: &CreateSessionRequest) -> ApiResult<SessionItem> {
        let body =
            serde_json::to_value(request).map_err(|err| ApiError::Decode(err.to_string()))?;
        self.post_json("/api/sessions", &body)
    }

    /// 任意接口的 JSON（通用资源页用）。
    pub fn get_value(&self, path: &str) -> ApiResult<Value> {
        self.get_json(path)
    }

    pub fn post_value(&self, path: &str, body: &Value) -> ApiResult<Value> {
        self.post_json(path, body)
    }

    pub fn put_value(&self, path: &str, body: &Value) -> ApiResult<Value> {
        let response = self
            .agent
            .put(&self.url(path))
            .header("Accept", "application/json")
            .send_json(body)
            .map_err(transport)?;
        decode(response)
    }

    pub fn delete_value(&self, path: &str) -> ApiResult<Value> {
        let response = self
            .agent
            .delete(&self.url(path))
            .header("Accept", "application/json")
            .call()
            .map_err(transport)?;
        decode(response)
    }

    pub fn create_project(&self, name: &str, description: &str) -> ApiResult<Value> {
        self.post_json(
            "/api/projects",
            &serde_json::json!({ "name": name, "description": description }),
        )
    }

    pub fn delete_project(&self, project_id: &str) -> ApiResult<Value> {
        let path = format!(
            "/api/projects/{}?confirm=true",
            encode_path_segment(project_id)
        );
        self.delete_value(&path)
    }

    pub fn test_model(&self, model: &str) -> ApiResult<Value> {
        self.post_json("/api/models/test", &serde_json::json!({ "model": model }))
    }

    pub fn delete_model(&self, model: &str) -> ApiResult<Value> {
        let path = format!("/api/models/{}", encode_path_segment(model));
        self.delete_value(&path)
    }

    pub fn delete_experience(&self, insight_id: &str) -> ApiResult<Value> {
        let path = format!("/api/experience/{}", encode_path_segment(insight_id));
        self.delete_value(&path)
    }

    /// 按关键词调用 SQLite FTS5 经验检索（`GET /api/experience?q=...`）。
    pub fn search_experience(&self, query: &str) -> ApiResult<Value> {
        let q = query.trim();
        let path = if q.is_empty() {
            "/api/experience".to_owned()
        } else {
            format!("/api/experience?q={}&limit=50", encode_path_segment(q))
        };
        self.get_json(&path)
    }

    pub fn delete_session(&self, session_id: &str) -> ApiResult<Value> {
        let path = format!("/api/sessions/{}", encode_path_segment(session_id));
        self.delete_value(&path)
    }

    pub fn patch_value(&self, path: &str, body: &Value) -> ApiResult<Value> {
        let response = self
            .agent
            .patch(&self.url(path))
            .header("Accept", "application/json")
            .send_json(body)
            .map_err(transport)?;
        decode(response)
    }

    pub fn save_mcp_enabled(
        &self,
        name: &str,
        expected_version: i64,
        enabled: bool,
    ) -> ApiResult<Value> {
        let path = format!("/api/resources/mcp/{}", encode_path_segment(name));
        self.put_value(
            &path,
            &serde_json::json!({
                "expected_version": expected_version,
                "data": { "enabled": enabled }
            }),
        )
    }

    pub fn delete_mcp(&self, name: &str, expected_version: i64) -> ApiResult<Value> {
        let path = format!(
            "/api/resources/mcp/{}?expected_version={expected_version}",
            encode_path_segment(name)
        );
        self.delete_value(&path)
    }

    pub fn save_skill_enabled(
        &self,
        skill_id: &str,
        expected_version: i64,
        enabled: bool,
    ) -> ApiResult<Value> {
        let path = format!("/api/resources/skills/{}", encode_path_segment(skill_id));
        self.put_value(
            &path,
            &serde_json::json!({
                "expected_version": expected_version,
                "data": { "enabled": enabled }
            }),
        )
    }

    pub fn delete_skill(&self, skill_id: &str, expected_version: i64) -> ApiResult<Value> {
        let path = format!(
            "/api/resources/skills/{}?expected_version={expected_version}",
            encode_path_segment(skill_id)
        );
        self.delete_value(&path)
    }

    pub fn refresh_local_tools(&self) -> ApiResult<Value> {
        self.post_json("/api/local-tools/refresh", &serde_json::json!({}))
    }

    pub fn cleanup_local_tools(&self) -> ApiResult<Value> {
        self.post_json("/api/local-tools/cleanup", &serde_json::json!({}))
    }

    pub fn toggle_schedule(&self, schedule_id: &str, enabled: bool) -> ApiResult<Value> {
        let path = format!("/api/schedules/{}", encode_path_segment(schedule_id));
        self.patch_value(&path, &serde_json::json!({ "enabled": enabled }))
    }

    pub fn delete_schedule(&self, schedule_id: &str) -> ApiResult<Value> {
        let path = format!("/api/schedules/{}", encode_path_segment(schedule_id));
        self.delete_value(&path)
    }

    pub fn add_provider(&self, name: &str, base_url: &str, api_key: &str) -> ApiResult<Value> {
        let mut body = serde_json::json!({
            "name": name,
            "base_url": base_url,
            "provider": "openai_compatible",
        });
        if !api_key.is_empty() {
            body["api_key"] = Value::String(api_key.to_owned());
        }
        self.post_json("/api/providers", &body)
    }

    /// 手动添加模型（`POST /api/models`）。
    pub fn add_model(&self, provider: &str, model: &str) -> ApiResult<Value> {
        self.post_json(
            "/api/models",
            &serde_json::json!({ "provider": provider, "model": model }),
        )
    }

    pub fn delete_provider(&self, name: &str) -> ApiResult<Value> {
        let path = format!("/api/providers/{}", encode_path_segment(name));
        self.delete_value(&path)
    }

    /// 更新供应商（`PUT /api/providers/{name}`）。`api_key` 为 `None` 时保留现有密钥。
    pub fn update_provider(
        &self,
        original_name: &str,
        name: &str,
        provider_type: &str,
        base_url: &str,
        api_key: Option<&str>,
    ) -> ApiResult<Value> {
        let mut body = serde_json::json!({
            "name": name,
            "provider": provider_type,
            "base_url": base_url,
        });
        if let Some(key) = api_key {
            body["api_key_value"] = Value::String(key.to_owned());
        }
        let path = format!("/api/providers/{}", encode_path_segment(original_name));
        self.put_value(&path, &body)
    }

    /// 获取供应商列表（`GET /api/providers`）。
    pub fn list_providers(&self) -> ApiResult<Value> {
        self.get_json("/api/providers")
    }

    /// 从供应商端点拉取可用模型列表（`POST /api/providers/{name}/models`）。
    pub fn fetch_provider_models(&self, name: &str) -> ApiResult<Value> {
        let path = format!("/api/providers/{}/models", encode_path_segment(name));
        self.post_json(&path, &serde_json::json!({}))
    }

    /// 获取会话命名候选链（`GET /api/models/naming`）。
    pub fn get_naming_chain(&self) -> ApiResult<Value> {
        self.get_json("/api/models/naming")
    }

    /// 查询供应商额度（`GET /api/providers/{name}/quota`）。
    pub fn provider_quota(&self, name: &str, refresh: bool) -> ApiResult<Value> {
        let path = format!(
            "/api/providers/{}/quota?refresh={refresh}",
            encode_path_segment(name)
        );
        self.get_json(&path)
    }

    /// 启动供应商 OAuth 设备流（`POST /api/providers/{name}/oauth/start`）。
    pub fn oauth_start(&self, name: &str) -> ApiResult<Value> {
        let path = format!("/api/providers/{}/oauth/start", encode_path_segment(name));
        self.post_json(&path, &serde_json::json!({}))
    }

    /// 轮询供应商 OAuth 状态（`POST /api/providers/{name}/oauth/poll`）。
    pub fn oauth_poll(&self, name: &str, flow_id: &str) -> ApiResult<Value> {
        let path = format!("/api/providers/{}/oauth/poll", encode_path_segment(name));
        self.post_json(&path, &serde_json::json!({ "flow_id": flow_id }))
    }

    /// 退出或取消供应商 OAuth（`DELETE /api/providers/{name}/oauth`）。
    pub fn oauth_logout(&self, name: &str, cancel_only: bool) -> ApiResult<Value> {
        let path = format!(
            "/api/providers/{}/oauth?cancel_only={cancel_only}",
            encode_path_segment(name)
        );
        self.delete_value(&path)
    }

    /// 获取相似经验合并候选（`GET /api/experience/merge/candidates`）。
    pub fn experience_merge_candidates(&self) -> ApiResult<Value> {
        self.get_json("/api/experience/merge/candidates")
    }

    /// 预览合并结果（`POST /api/experience/merge/preview`）。
    pub fn experience_merge_preview(&self, insight_ids: &[String]) -> ApiResult<Value> {
        self.post_json(
            "/api/experience/merge/preview",
            &serde_json::json!({ "insight_ids": insight_ids }),
        )
    }

    /// 执行经验合并（`POST /api/experience/merge`）。
    pub fn experience_merge_apply(&self, token: &str) -> ApiResult<Value> {
        self.post_json(
            "/api/experience/merge",
            &serde_json::json!({ "token": token, "confirmed": true }),
        )
    }

    /// 撤销已合并经验（`POST /api/experience/merge/restore`）。
    pub fn experience_merge_restore(&self, merged_id: &str) -> ApiResult<Value> {
        self.post_json(
            "/api/experience/merge/restore",
            &serde_json::json!({ "merged_id": merged_id }),
        )
    }

    /// 导出 Skill 压缩包字节（`GET /api/resources/skills/{key}/export`）。
    pub fn export_skill_zip(&self, skill_id: &str) -> ApiResult<Vec<u8>> {
        let path = format!(
            "/api/resources/skills/{}/export",
            encode_path_segment(skill_id)
        );
        let response = self.agent.get(&self.url(&path)).call().map_err(transport)?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let body = response.into_body().read_to_string().unwrap_or_default();
            return Err(status_error(status, body));
        }
        response
            .into_body()
            .read_to_vec()
            .map_err(|err| ApiError::Transport(err.to_string()))
    }

    /// 查询会话存储占用（`GET /api/sessions/{id}/storage`）。
    pub fn session_storage(&self, session_id: &str) -> ApiResult<Value> {
        let path = format!("/api/sessions/{}/storage", encode_path_segment(session_id));
        self.get_json(&path)
    }

    /// 清理会话存储（`POST /api/sessions/{id}/storage/cleanup`）。
    pub fn cleanup_session_storage(
        &self,
        session_id: &str,
        database: bool,
        caches: bool,
    ) -> ApiResult<Value> {
        let path = format!(
            "/api/sessions/{}/storage/cleanup",
            encode_path_segment(session_id)
        );
        self.post_json(
            &path,
            &serde_json::json!({
                "confirm": true,
                "database": database,
                "caches": caches,
            }),
        )
    }

    /// 启动子 Agent 旁路会话（`POST /api/sessions/{id}/agent-sessions`）。
    pub fn create_agent_side_session(
        &self,
        session_id: &str,
        actor: &str,
        task_id: &str,
        mission: &str,
    ) -> ApiResult<Value> {
        let path = format!(
            "/api/sessions/{}/agent-sessions",
            encode_path_segment(session_id)
        );
        self.post_json(
            &path,
            &serde_json::json!({
                "actor": actor,
                "task_id": task_id,
                "mission": mission,
            }),
        )
    }

    /// 代理池操作（`POST /api/proxies/{operation}`：`import`/`plan`/`refresh`/`benchmark`/`delete`）。
    pub fn proxy_operation(&self, operation: &str, body: &Value) -> ApiResult<Value> {
        let path = format!("/api/proxies/{}", encode_path_segment(operation));
        self.post_json(&path, body)
    }

    /// 查询资产收集任务列表（`GET /api/projects/{project_id}/asset-campaigns`）。
    pub fn asset_campaigns(&self, project_id: &str) -> ApiResult<Value> {
        let path = format!(
            "/api/projects/{}/asset-campaigns",
            encode_path_segment(project_id)
        );
        self.get_json(&path)
    }

    /// 创建资产收集任务（`POST /api/projects/{project_id}/asset-campaigns`）。
    pub fn create_asset_campaign(&self, project_id: &str, targets: &[String]) -> ApiResult<Value> {
        let path = format!(
            "/api/projects/{}/asset-campaigns",
            encode_path_segment(project_id)
        );
        self.post_json(&path, &serde_json::json!({ "targets": targets }))
    }

    /// 保存资产情报 Provider 凭据（`PUT /api/resources/assets/providers/{provider}`）。
    pub fn save_asset_provider(
        &self,
        provider: &str,
        enabled: bool,
        expected_version: i64,
        secret: &str,
    ) -> ApiResult<Value> {
        let path = format!(
            "/api/resources/assets/providers/{}",
            encode_path_segment(provider)
        );
        let mut body = serde_json::json!({
            "enabled": enabled,
            "expected_version": expected_version,
        });
        if matches!(provider, "aiqicha" | "qichacha") {
            body["cookie_value"] = Value::String(secret.to_owned());
        } else {
            body["api_key_value"] = Value::String(secret.to_owned());
        }
        self.put_value(&path, &body)
    }

    /// 资产收集任务操作（`start`/`stop`/`pause`/`resume`）。
    pub fn asset_campaign_action(&self, campaign_id: &str, action: &str) -> ApiResult<Value> {
        let path = format!(
            "/api/asset-campaigns/{}/{}",
            encode_path_segment(campaign_id),
            encode_path_segment(action)
        );
        self.post_json(&path, &serde_json::json!({}))
    }

    /// 删除资产收集任务（`DELETE /api/asset-campaigns/{id}`）。
    pub fn delete_asset_campaign(&self, campaign_id: &str) -> ApiResult<Value> {
        let path = format!("/api/asset-campaigns/{}", encode_path_segment(campaign_id));
        self.delete_value(&path)
    }

    /// 获取资产收集任务目标清单（`GET /api/asset-campaigns/{id}/targets`）。
    pub fn asset_campaign_targets(&self, campaign_id: &str) -> ApiResult<Value> {
        let path = format!(
            "/api/asset-campaigns/{}/targets",
            encode_path_segment(campaign_id)
        );
        self.get_json(&path)
    }

    /// 导出资产收集任务 CSV（`GET /api/asset-campaigns/{id}/export.csv`）。
    pub fn export_asset_campaign_csv(&self, campaign_id: &str) -> ApiResult<Vec<u8>> {
        let path = format!(
            "/api/asset-campaigns/{}/export.csv",
            encode_path_segment(campaign_id)
        );
        let response = self.agent.get(&self.url(&path)).call().map_err(transport)?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let body = response.into_body().read_to_string().unwrap_or_default();
            return Err(status_error(status, body));
        }
        response
            .into_body()
            .read_to_vec()
            .map_err(|err| ApiError::Transport(err.to_string()))
    }

    /// 查询流量记录（`GET /api/traffic`）。
    pub fn traffic_capabilities(&self) -> ApiResult<Value> {
        self.get_json("/api/traffic/capabilities")
    }

    /// 查询单个会话的 HTTP 流量记录（`GET /api/sessions/{id}/traffic`）。
    pub fn session_traffic(
        &self,
        session_id: &str,
        query: &str,
        errors_only: bool,
    ) -> ApiResult<Value> {
        let sid = encode_path_segment(session_id);
        let q = encode_path_segment(query.trim());
        let path =
            format!("/api/sessions/{sid}/traffic?limit=50&errors_only={errors_only}&query={q}");
        self.get_json(&path)
    }

    /// 通用调试请求（供设置页 API 控制台使用）。
    pub fn raw_request(&self, method: &str, path: &str, body: Option<&Value>) -> ApiResult<Value> {
        let normalized = if path.starts_with('/') {
            path.to_owned()
        } else {
            format!("/{path}")
        };
        match method.to_ascii_uppercase().as_str() {
            "GET" => self.get_value(&normalized),
            "POST" => self.post_value(&normalized, body.unwrap_or(&serde_json::json!({}))),
            "PUT" => self.put_value(&normalized, body.unwrap_or(&serde_json::json!({}))),
            "PATCH" => self.patch_value(&normalized, body.unwrap_or(&serde_json::json!({}))),
            "DELETE" => self.delete_value(&normalized),
            other => Err(ApiError::Transport(format!("不支持的 HTTP 方法：{other}"))),
        }
    }

    /// 保存会话命名候选链（`PUT /api/models/naming`）。
    pub fn set_naming_chain(&self, models: &[String]) -> ApiResult<Value> {
        self.put_value(
            "/api/models/naming",
            &serde_json::json!({ "models": models }),
        )
    }

    /// 获取单个 MCP 完整配置（`GET /api/resources/mcp/{name}/config`）。
    pub fn mcp_config(&self, name: &str) -> ApiResult<Value> {
        let path = format!("/api/resources/mcp/{}/config", encode_path_segment(name));
        self.get_json(&path)
    }

    /// 新建或完整保存 MCP 配置（`PUT /api/resources/mcp/{name}`）。
    pub fn save_mcp_config(
        &self,
        name: &str,
        expected_version: i64,
        data: &Value,
    ) -> ApiResult<Value> {
        let path = format!("/api/resources/mcp/{}", encode_path_segment(name));
        self.put_value(
            &path,
            &serde_json::json!({
                "expected_version": expected_version,
                "data": data,
            }),
        )
    }

    pub fn assign_agent_model(&self, agent_key: &str, model: &str) -> ApiResult<Value> {
        let path = format!("/api/agents/{}", encode_path_segment(agent_key));
        self.put_value(&path, &serde_json::json!({ "model": model }))
    }

    pub fn skill_detail(&self, skill_id: &str) -> ApiResult<Value> {
        let path = format!("/api/resources/skills/{}", encode_path_segment(skill_id));
        self.get_json(&path)
    }

    pub fn save_skill_file(
        &self,
        skill_id: &str,
        expected_version: i64,
        file_path: &str,
        content: &str,
    ) -> ApiResult<Value> {
        let path = format!(
            "/api/resources/skills/{}/file",
            encode_path_segment(skill_id)
        );
        self.put_value(
            &path,
            &serde_json::json!({
                "expected_version": expected_version,
                "path": file_path,
                "content": content,
            }),
        )
    }

    pub fn rename_session(&self, session_id: &str, title: &str) -> ApiResult<Value> {
        let path = format!("/api/sessions/{}", encode_path_segment(session_id));
        self.patch_value(&path, &serde_json::json!({ "title": title }))
    }

    pub fn set_session_model(&self, session_id: &str, model: &str) -> ApiResult<Value> {
        let path = format!("/api/sessions/{}/model", encode_path_segment(session_id));
        self.post_json(&path, &serde_json::json!({ "model": model }))
    }

    pub fn stop_background_task(&self, session_id: &str, job_id: &str) -> ApiResult<Value> {
        let path = format!(
            "/api/sessions/{}/background-tasks/{}/stop",
            encode_path_segment(session_id),
            encode_path_segment(job_id)
        );
        self.post_json(&path, &serde_json::json!({}))
    }

    pub fn proxy_subscribe(&self, name: &str, url: &str, version: i64) -> ApiResult<Value> {
        self.post_json(
            "/api/proxies/subscribe",
            &serde_json::json!({ "name": name, "url": url, "version": version }),
        )
    }

    pub fn proxy_cancel_benchmark(&self) -> ApiResult<Value> {
        self.post_json("/api/proxies/benchmark/cancel", &serde_json::json!({}))
    }

    pub fn browser_account_action(
        &self,
        key: &str,
        action: &str,
        expected_version: i64,
    ) -> ApiResult<Value> {
        let path = format!(
            "/api/browser-accounts/{}/{}",
            encode_path_segment(key),
            encode_path_segment(action)
        );
        self.post_json(
            &path,
            &serde_json::json!({ "expected_version": expected_version }),
        )
    }

    /// 新建或保存浏览器账号（`PUT /api/browser-accounts/{key}`）。
    pub fn save_browser_account(
        &self,
        key: &str,
        expected_version: i64,
        data: &Value,
    ) -> ApiResult<Value> {
        let path = format!("/api/browser-accounts/{}", encode_path_segment(key));
        self.put_value(
            &path,
            &serde_json::json!({
                "expected_version": expected_version,
                "data": data,
            }),
        )
    }

    /// 按 `limit=100` 自动翻页拉取全部 Skill（支持关键词过滤）。
    pub fn list_skills_all(&self, query: &str) -> ApiResult<Vec<Value>> {
        let mut all = Vec::new();
        let mut offset = 0usize;
        let q = encode_path_segment(query.trim());
        loop {
            let path = if q.is_empty() {
                format!("/api/resources/skills?limit=100&offset={offset}")
            } else {
                format!("/api/resources/skills?limit=100&offset={offset}&q={q}")
            };
            let page: Value = self.get_json(&path)?;
            let items = page
                .get("skills")
                .or_else(|| page.get("items"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let fetched = items.len();
            all.extend(items);
            let total = page
                .get("total")
                .and_then(Value::as_u64)
                .map(|v| v as usize);
            offset += fetched;
            if fetched < 100 || total.is_some_and(|t| offset >= t) || offset >= 2000 {
                break;
            }
        }
        Ok(all)
    }

    pub fn check_updates(&self) -> ApiResult<Value> {
        self.post_json("/api/updates/check", &serde_json::json!({}))
    }

    /// 会话控制：`pause` / `resume` / `stop`。
    pub fn control_session(&self, session_id: &str, action: &str) -> ApiResult<Value> {
        let path = format!(
            "/api/sessions/{}/{}",
            urlencoding::encode(session_id),
            encode_path_segment(action)
        );
        self.post_json(&path, &serde_json::json!({}))
    }

    /// 触发原生 Rust DAG 编排执行（`POST /api/sessions/{id}/run`）。
    pub fn run_session_dag(&self, session_id: &str) -> ApiResult<Value> {
        let path = format!("/api/sessions/{}/run", urlencoding::encode(session_id));
        self.post_json(&path, &serde_json::json!({}))
    }

    /// 给灵枢发消息（与 Kotlin `postMessage` 的负载一致）。
    pub fn post_message(&self, session_id: &str, content: &str) -> ApiResult<Value> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default();
        let body = serde_json::json!({
            "content": content,
            "message_id": format!("desktop-{stamp}"),
            "upload_ids": [],
        });
        let path = format!("/api/sessions/{}/messages", urlencoding::encode(session_id));
        self.post_json(&path, &body)
    }

    /// 高风险动作审批：`{"allow": bool}`。
    pub fn decide_approval(
        &self,
        session_id: &str,
        approval_id: &str,
        allow: bool,
    ) -> ApiResult<Value> {
        let path = format!(
            "/api/sessions/{}/approvals/{}",
            urlencoding::encode(session_id),
            urlencoding::encode(approval_id)
        );
        self.post_json(&path, &serde_json::json!({ "allow": allow }))
    }

    /// 回答 Agent 提问（对齐后端 `QuestionAnswerPayload`：`choice` / `choices` / `text`）。
    pub fn answer_question(
        &self,
        session_id: &str,
        question_id: &str,
        choice: Option<i64>,
        text: &str,
    ) -> ApiResult<Value> {
        self.answer_question_full(session_id, question_id, choice, None, text)
    }

    pub fn answer_question_full(
        &self,
        session_id: &str,
        question_id: &str,
        choice: Option<i64>,
        choices: Option<&[i64]>,
        text: &str,
    ) -> ApiResult<Value> {
        let path = format!(
            "/api/sessions/{}/questions/{}",
            urlencoding::encode(session_id),
            urlencoding::encode(question_id)
        );
        let mut body = serde_json::json!({ "text": text });
        if let Some(index) = choice {
            body["choice"] = serde_json::json!(index);
        } else if let Some(list) = choices
            && !list.is_empty()
        {
            body["choices"] = serde_json::json!(list);
        }
        self.post_json(&path, &body)
    }

    pub fn get_json<T: DeserializeOwned>(&self, path: &str) -> ApiResult<T> {
        let response = self
            .agent
            .get(&self.url(path))
            .header("Accept", "application/json")
            .call()
            .map_err(transport)?;
        decode(response)
    }

    pub fn post_json<T: DeserializeOwned>(&self, path: &str, body: &Value) -> ApiResult<T> {
        let response = self
            .agent
            .post(&self.url(path))
            .header("Accept", "application/json")
            .send_json(body)
            .map_err(transport)?;
        decode(response)
    }

    /// 打开会话审计事件流（字节偏移续传），逐个事件回调。
    ///
    /// 回调返回 `false` 时提前结束；流正常结束返回最后确认的偏移，
    /// 调用方据此决定是否重连。
    pub fn stream_session_events(
        &self,
        session_id: &str,
        offset: u64,
        mut on_event: impl FnMut(&SseEvent) -> bool,
    ) -> ApiResult<u64> {
        let path = format!(
            "/api/sessions/{}/events?cursor=bytes&offset={offset}",
            urlencoding::encode(session_id)
        );
        let response = self
            .agent
            .get(&self.url(&path))
            .header("Accept", "text/event-stream")
            .config()
            // 事件流是长连接，读超时交给服务端心跳与上层重连。
            .timeout_global(None)
            .build()
            .call()
            .map_err(transport)?;
        let status = response.status().as_u16();
        if status != 200 {
            let body = response.into_body().read_to_string().unwrap_or_default();
            return Err(status_error(status, body));
        }
        let reader = BufReader::new(response.into_body().into_reader());
        let mut parser = SseParser::new();
        let mut last_offset = offset;
        for line in reader.lines() {
            let line = line.map_err(|err| ApiError::Transport(err.to_string()))?;
            if let Some(event) = parser.feed_line(&line) {
                if let Some(next) = event.offset() {
                    last_offset = next;
                }
                let done = event.event == "done";
                if !on_event(&event) || done {
                    break;
                }
            }
        }
        Ok(last_offset)
    }
}

fn transport(err: ureq::Error) -> ApiError {
    ApiError::Transport(err.to_string())
}

fn decode<T: DeserializeOwned>(response: ureq::http::Response<ureq::Body>) -> ApiResult<T> {
    let status = response.status().as_u16();
    let text = response
        .into_body()
        .read_to_string()
        .map_err(|err| ApiError::Transport(err.to_string()))?;
    if !(200..300).contains(&status) {
        return Err(status_error(status, text));
    }
    let text = if text.trim().is_empty() {
        "null"
    } else {
        text.as_str()
    };
    serde_json::from_str(text).map_err(|err| ApiError::Decode(err.to_string()))
}

/// 后端错误体约定为 `{"detail": "..."}`；401 统一映射为需要登录。
fn status_error(status: u16, body: String) -> ApiError {
    if status == 401 {
        return ApiError::Unauthorized;
    }
    let detail = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|value| {
            value
                .get("detail")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| body.chars().take(300).collect());
    ApiError::Status { status, detail }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unauthorized_maps_to_login_error() {
        assert!(matches!(
            status_error(401, String::new()),
            ApiError::Unauthorized
        ));
    }

    #[test]
    fn detail_is_extracted_from_json_body() {
        let err = status_error(404, r#"{"detail":"会话不存在"}"#.into());
        assert_eq!(err.to_string(), "HTTP 404：会话不存在");
    }

    #[test]
    fn plain_body_is_truncated() {
        let err = status_error(500, "x".repeat(1000));
        match err {
            ApiError::Status { detail, .. } => assert_eq!(detail.chars().count(), 300),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn base_url_is_normalised() {
        let client = Client::new("http://127.0.0.1:8010/");
        assert_eq!(
            client.url("/api/health"),
            "http://127.0.0.1:8010/api/health"
        );
        assert_eq!(client.url("api/health"), "http://127.0.0.1:8010/api/health");
    }
}
