// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! SpiritScout 纯 Rust 原生后端服务。
//!
//! 承载零回环 `InProcessTransport`、可选独立 HTTP 监听、DAG 多智能体编排、
//! 持久化 `SqliteHandle` 存储、模型网关、MCP 客户端与自签 CA 流量录制代理。

pub mod api_error;
pub mod assets;
pub mod auth;
pub mod bus;
pub mod dag;
pub mod db;
pub mod executor;
pub mod gateway;
pub mod in_process;
pub mod mcp_client;

pub use in_process::{InProcessTransport, spawn_in_process};
pub mod models_store;
pub mod orchestrator;
pub mod queries;
pub mod seed;
pub mod sessions_mgr;
pub mod settings;
pub mod system_resources;
pub mod traffic_proxy;
pub mod updates;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::Request,
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, patch, post, put},
};
use serde::Serialize;

pub const VERSION: &str = env!("SPIRITSCOUT_VERSION");

/// 服务启动配置。
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    /// SQLite 资源库路径（可选；配置后原生接管 `/api/projects*`）。
    pub resources_db: Option<std::path::PathBuf>,
    /// Fernet 密钥路径（`catalog.key`；与 `resources_db` 同时配置时接管 `settings` 加密表路由）。
    pub catalog_key: Option<std::path::PathBuf>,
    /// 管理员认证库路径（`admin.db`）。
    pub admin_db: Option<std::path::PathBuf>,
    /// 会话签名密钥路径（`auth.key`）。
    pub auth_key: Option<std::path::PathBuf>,
    /// 工作区根目录（用于读取 `sessions/`、`knowledge.db` 经验库与 `/api/dashboard`）。
    pub workspace_root: Option<std::path::PathBuf>,
    /// 本机回环模式是否启用 DNS 重绑定防护（拒绝非回环 Host 头）。
    pub enforce_loopback_host: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: 8010,
            resources_db: None,
            catalog_key: None,
            admin_db: None,
            auth_key: None,
            workspace_root: None,
            enforce_loopback_host: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub db: Option<db::ResourceDb>,
    pub settings: Option<settings::SettingsStore>,
    pub auth: Option<auth::AdminStore>,
    pub workspace: Option<queries::WorkspaceReader>,
    pub resources: system_resources::ResourceMonitor,
    pub traffic_proxies: traffic_proxy::ProxyRegistry,
    /// 当前正在执行 DAG 的会话与取消信号表，配合 [`SessionRunGuard`] 防并发重入并支持即时中止。
    pub active_runs: Arc<Mutex<HashMap<String, tokio::sync::watch::Sender<bool>>>>,
    pub enforce_loopback_host: bool,
}

/// 会话运行互斥守卫：持有期间标记对应会话正在执行，离开作用域或 panic 时自动移除。
pub struct SessionRunGuard {
    active_runs: Arc<Mutex<HashMap<String, tokio::sync::watch::Sender<bool>>>>,
    session_id: String,
}

impl Drop for SessionRunGuard {
    fn drop(&mut self) {
        let mut guard = self
            .active_runs
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        guard.remove(&self.session_id);
    }
}

impl AppState {
    /// 尝试获取指定会话的运行互斥守卫与取消信号接收端；若该会话已在执行则返回 `None`。
    pub fn try_acquire_run(
        &self,
        session_id: &str,
    ) -> Option<(SessionRunGuard, tokio::sync::watch::Receiver<bool>)> {
        let mut guard = self
            .active_runs
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if guard.contains_key(session_id) {
            return None;
        }
        let (tx, rx) = tokio::sync::watch::channel(false);
        guard.insert(session_id.to_owned(), tx);
        Some((
            SessionRunGuard {
                active_runs: Arc::clone(&self.active_runs),
                session_id: session_id.to_owned(),
            },
            rx,
        ))
    }

    /// 向正在执行的指定会话发送即时取消信号；返回是否命中了活跃运行中的会话。
    pub fn cancel_run(&self, session_id: &str) -> bool {
        let guard = self
            .active_runs
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if let Some(tx) = guard.get(session_id) {
            let _ = tx.send(true);
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
}

/// 使用已绑定的 `TcpListener` 启动 HTTP 服务（供桌面端内嵌调用）。
pub async fn serve(listener: tokio::net::TcpListener, router: Router) -> std::io::Result<()> {
    axum::serve(listener, router).await
}

/// 在后台线程创建 2 线程 Tokio 运行时并内嵌启动 HTTP 服务，返回实际监听地址（如 `http://127.0.0.1:54321`）。
pub fn spawn_embedded(cfg: ServerConfig) -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
    std::thread::Builder::new()
        .name("spiritscout-server".to_owned())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = tx.send(Err(format!("创建 tokio 运行时失败：{e}")));
                    return;
                }
            };
            rt.block_on(async move {
                let router = match build_router(&cfg) {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = tx.send(Err(format!("构建后端路由失败：{e}")));
                        return;
                    }
                };
                let bind_addr = format!("{}:{}", cfg.host, cfg.port);
                let listener = match tokio::net::TcpListener::bind(&bind_addr).await {
                    Ok(l) => l,
                    Err(e) => {
                        let _ = tx.send(Err(format!("绑定本地端口 {bind_addr} 失败：{e}")));
                        return;
                    }
                };
                let addr = match listener.local_addr() {
                    Ok(a) => a,
                    Err(e) => {
                        let _ = tx.send(Err(format!("读取本地监听地址失败：{e}")));
                        return;
                    }
                };
                let url = format!("http://{addr}");
                let _ = tx.send(Ok(url));
                let _ = axum::serve(listener, router).await;
            });
        })
        .map_err(|e| format!("启动内嵌后端线程失败：{e}"))?;

    rx.recv().map_err(|_| "内嵌后端线程意外退出".to_owned())?
}

/// 构造 `spiritscout-server` 路由。
pub fn build_router(config: &ServerConfig) -> Result<Router, String> {
    build_router_with_state(config).map(|(router, _)| router)
}

/// 构造 `spiritscout-server` 路由并返回共享 `AppState`（供进程内热路径直调复用）。
pub fn build_router_with_state(config: &ServerConfig) -> Result<(Router, AppState), String> {
    let resource_db = match &config.resources_db {
        Some(path) => Some(db::ResourceDb::open(path).map_err(|err| err.to_string())?),
        None => None,
    };
    let settings_store = match (&config.resources_db, &config.catalog_key) {
        (Some(db_path), Some(key_path)) => {
            Some(settings::SettingsStore::open(db_path, key_path).map_err(|err| err.to_string())?)
        }
        _ => None,
    };
    let auth_store = match (&config.admin_db, &config.auth_key) {
        (Some(db_path), Some(key_path)) => {
            Some(auth::AdminStore::open(db_path, key_path).map_err(|err| err.to_string())?)
        }
        _ => None,
    };
    let workspace_reader = config
        .workspace_root
        .as_ref()
        .map(queries::WorkspaceReader::new);
    seed::ensure_seeded(settings_store.as_ref(), config.workspace_root.as_deref());
    let state = AppState {
        db: resource_db,
        settings: settings_store,
        auth: auth_store,
        workspace: workspace_reader,
        resources: system_resources::ResourceMonitor::new(),
        traffic_proxies: traffic_proxy::ProxyRegistry::new(),
        active_runs: Arc::new(Mutex::new(HashMap::new())),
        enforce_loopback_host: config.enforce_loopback_host,
    };
    let router_state = state.clone();
    let mut router = Router::new()
        .route("/api/health", get(health))
        .route("/api/updates/health", get(updates::health))
        .route("/api/updates/check", post(updates::check))
        .route(
            "/api/system/resources",
            get(system_resources::get_system_resources),
        )
        .route("/api/dashboard", get(queries::get_dashboard))
        .route("/api/local-tools", get(settings::local_tools_list))
        .route(
            "/api/local-tools/refresh",
            post(settings::local_tools_refresh),
        )
        .route(
            "/api/local-tools/cleanup",
            post(settings::local_tools_cleanup),
        )
        .route("/api/models/test", post(gateway::test_model));
    if state.workspace.is_some() {
        router = router
            .route(
                "/api/sessions",
                get(queries::get_sessions).post(sessions_mgr::create_session),
            )
            .route(
                "/api/sessions/{session_id}",
                get(queries::get_session_detail)
                    .patch(sessions_mgr::patch_session)
                    .delete(sessions_mgr::delete_session),
            )
            .route(
                "/api/sessions/{session_id}/model",
                post(sessions_mgr::set_session_model),
            )
            .route(
                "/api/sessions/{session_id}/messages",
                post(sessions_mgr::post_message),
            )
            .route(
                "/api/sessions/{session_id}/approvals/{approval_id}",
                post(sessions_mgr::decide_approval),
            )
            .route(
                "/api/sessions/{session_id}/questions/{question_id}",
                post(sessions_mgr::answer_question),
            )
            .route(
                "/api/sessions/{session_id}/agent-sessions",
                post(sessions_mgr::create_side_session),
            )
            .route(
                "/api/sessions/{session_id}/storage",
                get(sessions_mgr::get_storage),
            )
            .route(
                "/api/sessions/{session_id}/storage/cleanup",
                post(sessions_mgr::cleanup_storage),
            )
            .route(
                "/api/sessions/{session_id}/background-tasks",
                get(sessions_mgr::list_background_tasks),
            )
            .route(
                "/api/sessions/{session_id}/background-tasks/{job_id}/stop",
                post(sessions_mgr::stop_background_task),
            )
            .route(
                "/api/sessions/{session_id}/run",
                post(sessions_mgr::trigger_dag_run),
            )
            .route(
                "/api/sessions/{session_id}/pause",
                post(|st, id| sessions_mgr::control_session(st, id, "pause")),
            )
            .route(
                "/api/sessions/{session_id}/resume",
                post(|st, id| sessions_mgr::control_session(st, id, "resume")),
            )
            .route(
                "/api/sessions/{session_id}/stop",
                post(|st, id| sessions_mgr::control_session(st, id, "stop")),
            )
            .route(
                "/api/sessions/{session_id}/vulnerabilities",
                get(queries::get_session_vulnerabilities),
            )
            .route(
                "/api/sessions/{session_id}/state",
                get(queries::get_session_state),
            )
            .route(
                "/api/sessions/{session_id}/deliverables",
                get(queries::get_session_deliverables),
            )
            .route(
                "/api/sessions/{session_id}/report",
                get(queries::get_session_report),
            )
            .route(
                "/api/sessions/{session_id}/report.md",
                get(queries::export_session_report_md),
            )
            .route(
                "/api/sessions/{session_id}/traffic",
                get(queries::get_session_traffic),
            )
            .route(
                "/api/sessions/{session_id}/traffic-proxy/start",
                post(traffic_proxy::start_session_proxy),
            )
            .route(
                "/api/sessions/{session_id}/traffic-proxy/stop",
                post(traffic_proxy::stop_session_proxy),
            )
            .route(
                "/api/sessions/{session_id}/traffic-proxy/status",
                get(traffic_proxy::session_proxy_status),
            )
            .route(
                "/api/sessions/{session_id}/events",
                get(bus::stream_session_events),
            )
            .route("/api/traffic", get(queries::get_traffic_catalog))
            .route(
                "/api/traffic/capabilities",
                get(queries::get_traffic_capabilities),
            )
            .route("/api/experience", get(queries::get_experience))
            .route("/api/experience/import", post(queries::import_experience))
            .route(
                "/api/experience/merge/candidates",
                get(queries::experience_merge_candidates),
            )
            .route(
                "/api/experience/merge/preview",
                post(queries::experience_merge_preview),
            )
            .route(
                "/api/experience/merge",
                post(queries::experience_merge_apply),
            )
            .route(
                "/api/experience/merge/restore",
                post(queries::experience_merge_restore),
            )
            .route(
                "/api/experience/{insight_id}",
                axum::routing::delete(queries::delete_experience),
            );
    }
    if state.auth.is_some() {
        router = router
            .route("/api/auth/login", post(auth::login))
            .route("/api/auth/logout", post(auth::logout));
    }
    if state.db.is_some() {
        router = router
            .route(
                "/api/projects",
                get(db::list_projects).post(db::create_project),
            )
            .route(
                "/api/projects/{project_id}",
                patch(db::update_project).delete(db::delete_project),
            );
    }
    if state.settings.is_some() {
        router = router
            .route("/api/resources/mcp", get(settings::mcp_list))
            .route(
                "/api/resources/mcp/{name}/config",
                get(settings::mcp_detail),
            )
            .route(
                "/api/resources/mcp/{name}",
                put(settings::mcp_save).delete(settings::mcp_delete),
            )
            .route("/api/resources/skills", get(settings::skill_list))
            .route(
                "/api/resources/skills/{key}",
                get(settings::skill_detail)
                    .put(settings::skill_save)
                    .delete(settings::skill_delete),
            )
            .route(
                "/api/resources/skills/{key}/file",
                put(settings::skill_file_save),
            )
            .route(
                "/api/resources/skills/{key}/export",
                get(settings::skill_export),
            )
            .route(
                "/api/browser-accounts",
                get(settings::browser_accounts_list),
            )
            .route(
                "/api/browser-accounts/{key}",
                put(settings::browser_account_save),
            )
            .route(
                "/api/browser-accounts/{key}/{action}",
                post(settings::browser_account_action),
            )
            .route("/api/proxies", get(settings::proxies_list))
            .route(
                "/api/proxies/benchmark/cancel",
                post(settings::proxies_benchmark_cancel),
            )
            .route(
                "/api/proxies/{operation}",
                post(settings::proxies_operation),
            )
            .route("/api/schedules", get(settings::schedules_list))
            .route(
                "/api/schedules/{schedule_id}/toggle",
                post(settings::schedule_toggle),
            )
            .route(
                "/api/schedules/{schedule_id}",
                patch(settings::schedule_toggle).delete(settings::schedule_delete),
            )
            .route(
                "/api/providers",
                get(models_store::list_providers).post(models_store::add_provider),
            )
            .route(
                "/api/providers/{name}",
                put(models_store::update_provider).delete(models_store::delete_provider),
            )
            .route(
                "/api/providers/{name}/models",
                post(models_store::fetch_provider_models),
            )
            .route(
                "/api/providers/{name}/quota",
                get(models_store::provider_quota),
            )
            .route(
                "/api/providers/{name}/oauth/start",
                post(models_store::oauth_start),
            )
            .route(
                "/api/providers/{name}/oauth/poll",
                post(models_store::oauth_poll),
            )
            .route(
                "/api/providers/{name}/oauth",
                axum::routing::delete(models_store::oauth_logout),
            )
            .route(
                "/api/models/naming",
                get(models_store::get_naming_chain).put(models_store::set_naming_chain),
            )
            .route(
                "/api/models",
                get(models_store::list_models).post(models_store::add_model),
            )
            .route(
                "/api/models/{model}",
                axum::routing::delete(models_store::delete_model),
            )
            .route("/api/agents", get(models_store::list_agents))
            .route("/api/agents/{agent_key}", put(models_store::assign_agent))
            .route("/api/assets", get(assets::list_assets))
            .route(
                "/api/projects/{project_id}/asset-campaigns",
                get(assets::list_campaigns).post(assets::create_campaign),
            )
            .route(
                "/api/asset-campaigns/{campaign_id}",
                axum::routing::delete(assets::delete_campaign),
            )
            .route(
                "/api/asset-campaigns/{campaign_id}/targets",
                get(assets::campaign_targets),
            )
            .route(
                "/api/asset-campaigns/{campaign_id}/export.csv",
                get(assets::export_campaign_csv),
            )
            .route(
                "/api/asset-campaigns/{campaign_id}/events",
                get(assets::campaign_events),
            )
            .route(
                "/api/asset-campaigns/{campaign_id}/start",
                post(|st, id| assets::campaign_action(st, id, "start")),
            )
            .route(
                "/api/asset-campaigns/{campaign_id}/pause",
                post(|st, id| assets::campaign_action(st, id, "pause")),
            )
            .route(
                "/api/asset-campaigns/{campaign_id}/resume",
                post(|st, id| assets::campaign_action(st, id, "resume")),
            )
            .route(
                "/api/asset-campaigns/{campaign_id}/stop",
                post(|st, id| assets::campaign_action(st, id, "stop")),
            )
            .route(
                "/api/resources/assets/providers",
                get(assets::list_intel_providers),
            )
            .route(
                "/api/resources/assets/providers/{provider}",
                put(assets::save_intel_provider),
            );
    }
    let built = router
        .fallback(not_found_handler)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security_middleware,
        ))
        .with_state(state);
    Ok((built, router_state))
}

async fn not_found_handler() -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "detail": "接口不存在" })),
    )
}

async fn health() -> impl IntoResponse {
    Json(HealthResponse {
        status: "ok",
        version: VERSION,
    })
}

/// 统一安全响应头与本机回环 DNS 重绑定防护。
async fn security_middleware(
    axum::extract::State(state): axum::extract::State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if state.enforce_loopback_host
        && let Some(host) = request.headers().get(header::HOST)
        && !is_loopback_host(host)
    {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "detail": "拒绝非本机 Host 访问" })),
        )
            .into_response();
    }

    let path = request.uri().path();
    let is_public = matches!(
        path,
        "/api/health" | "/api/auth/login" | "/api/auth/logout" | "/api/updates/health"
    );
    if !is_public && let Some(auth_store) = &state.auth {
        let has_admins = match auth_store.has_admins_async().await {
            Ok(v) => v,
            Err(_) => {
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(serde_json::json!({ "detail": "认证数据库暂时不可用" })),
                )
                    .into_response();
            }
        };
        if has_admins {
            let cookie_ok = request
                .headers()
                .get(header::COOKIE)
                .and_then(|v| v.to_str().ok())
                .and_then(|raw| {
                    raw.split(';').find_map(|pair| {
                        let (k, v) = pair.trim().split_once('=')?;
                        (k == auth::SESSION_COOKIE).then_some(v)
                    })
                })
                .and_then(|tok| auth_store.verify_session(tok))
                .is_some();
            if !cookie_ok {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(serde_json::json!({ "detail": "需要管理员登录" })),
                )
                    .into_response();
            }
            let is_state_changing = matches!(
                request.method(),
                &axum::http::Method::POST
                    | &axum::http::Method::PUT
                    | &axum::http::Method::PATCH
                    | &axum::http::Method::DELETE
            );
            if is_state_changing
                && let Some(origin) = request.headers().get(header::ORIGIN)
                && !origin_matches_host(origin, request.headers().get(header::HOST))
            {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({ "detail": "拒绝跨源状态变更请求" })),
                )
                    .into_response();
            }
        }
    }

    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers
        .entry(header::X_CONTENT_TYPE_OPTIONS)
        .or_insert_with(|| HeaderValue::from_static("nosniff"));
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert_with(|| HeaderValue::from_static("no-store"));
    response
}

fn is_loopback_host(value: &HeaderValue) -> bool {
    let Ok(raw) = value.to_str() else {
        return false;
    };
    let trimmed = raw.trim();
    if trimmed == "::1" {
        return true;
    }
    let host = if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        trimmed.split(':').next().unwrap_or("")
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn split_authority_host_port(authority: &str, default_port: u16) -> Option<(&str, u16)> {
    let trimmed = authority.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        if host.is_empty() {
            return None;
        }
        if after.is_empty() {
            return Some((host, default_port));
        }
        let port = after.strip_prefix(':')?.parse::<u16>().ok()?;
        return Some((host, port));
    }
    if let Some((host, port_str)) = trimmed.rsplit_once(':')
        && !host.contains(':')
    {
        let port = port_str.parse::<u16>().ok()?;
        if host.is_empty() {
            return None;
        }
        return Some((host, port));
    }
    Some((trimmed, default_port))
}

fn origin_matches_host(origin: &HeaderValue, host: Option<&HeaderValue>) -> bool {
    let Ok(origin_raw) = origin.to_str() else {
        return false;
    };
    let Some(host_val) = host else {
        return false;
    };
    let Ok(host_raw) = host_val.to_str() else {
        return false;
    };
    let origin_trimmed = origin_raw.trim();
    let (default_port, rest) = if let Some(r) = origin_trimmed
        .strip_prefix("http://")
        .or_else(|| origin_trimmed.strip_prefix("HTTP://"))
    {
        (80u16, r)
    } else if let Some(r) = origin_trimmed
        .strip_prefix("https://")
        .or_else(|| origin_trimmed.strip_prefix("HTTPS://"))
    {
        (443u16, r)
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let Some((origin_host, origin_port)) = split_authority_host_port(authority, default_port)
    else {
        return false;
    };
    let Some((req_host, req_port)) = split_authority_host_port(host_raw, default_port) else {
        return false;
    };
    origin_host.eq_ignore_ascii_case(req_host) && origin_port == req_port
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn loopback_host_check() {
        for ok in [
            "127.0.0.1",
            "127.0.0.1:8010",
            "localhost",
            "localhost:8010",
            "[::1]:8010",
            "::1",
        ] {
            assert!(is_loopback_host(&HeaderValue::from_static(ok)), "{ok}");
        }
        for bad in ["evil.example", "evil.example:8010", "127.0.0.1.evil.com"] {
            assert!(!is_loopback_host(&HeaderValue::from_static(bad)), "{bad}");
        }
    }

    #[test]
    fn origin_host_csrf_check() {
        assert!(origin_matches_host(
            &HeaderValue::from_static("http://127.0.0.1:8010"),
            Some(&HeaderValue::from_static("127.0.0.1:8010"))
        ));
        assert!(origin_matches_host(
            &HeaderValue::from_static("http://localhost:8010"),
            Some(&HeaderValue::from_static("LOCALHOST:8010"))
        ));
        assert!(origin_matches_host(
            &HeaderValue::from_static("http://[::1]:8010"),
            Some(&HeaderValue::from_static("[::1]:8010"))
        ));
        assert!(!origin_matches_host(
            &HeaderValue::from_static("http://127.0.0.1:9999"),
            Some(&HeaderValue::from_static("127.0.0.1:8010"))
        ));
        assert!(!origin_matches_host(
            &HeaderValue::from_static("http://evil.example:8010"),
            Some(&HeaderValue::from_static("127.0.0.1:8010"))
        ));
        assert!(!origin_matches_host(
            &HeaderValue::from_static("null"),
            Some(&HeaderValue::from_static("127.0.0.1:8010"))
        ));
        assert!(!origin_matches_host(
            &HeaderValue::from_static("http://127.0.0.1:8010"),
            None
        ));
    }

    #[tokio::test]
    async fn health_security_and_proxy_end_to_end() {
        // 模拟上游 Python 后端
        // 启动纯 Rust spiritscout-server + 独立临时 SQLite 资源库
        let tmp_db = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/test-server-projects.db");
        let _ = std::fs::remove_file(&tmp_db);
        let cfg = ServerConfig {
            host: "127.0.0.1".to_owned(),
            port: 0,
            resources_db: Some(tmp_db.clone()),
            catalog_key: None,
            admin_db: None,
            auth_key: None,
            workspace_root: None,
            enforce_loopback_host: true,
        };
        let app = build_router(&cfg).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server_addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::builder().no_proxy().build().unwrap();

        // 1. 原生 /api/health
        let health = client
            .get(format!("http://{server_addr}/api/health"))
            .send()
            .await
            .unwrap();
        assert_eq!(health.status(), 200);
        assert_eq!(
            health.headers().get("x-content-type-options").unwrap(),
            "nosniff"
        );
        let body: serde_json::Value = serde_json::from_str(&health.text().await.unwrap()).unwrap();
        assert_eq!(body["status"], "ok");
        assert_eq!(body["version"], VERSION);

        // 2. 未知路由返回 404 JSON
        let missing = client
            .get(format!("http://{server_addr}/api/does-not-exist"))
            .send()
            .await
            .unwrap();
        assert_eq!(missing.status(), 404);

        // 3. DNS 重绑定防护
        let blocked = client
            .get(format!("http://{server_addr}/api/health"))
            .header("Host", "evil.example")
            .send()
            .await
            .unwrap();
        assert_eq!(blocked.status(), 403);

        // 4. 原生 /api/system/resources
        let sys = client
            .get(format!("http://{server_addr}/api/system/resources"))
            .send()
            .await
            .unwrap();
        assert_eq!(sys.status(), 200);
        let sys_body: serde_json::Value = serde_json::from_str(&sys.text().await.unwrap()).unwrap();
        assert_eq!(sys_body["available"], true);
        assert!(sys_body["system"]["memory_total"].as_u64().unwrap() > 0);

        // 5. 原生 /api/projects SQLite CRUD
        let created = client
            .post(format!("http://{server_addr}/api/projects"))
            .header("content-type", "application/json")
            .body(r#"{"name":"rust-phase1","description":"demo"}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(created.status(), 201);
        let created_body: serde_json::Value =
            serde_json::from_str(&created.text().await.unwrap()).unwrap();
        let pid = created_body["project_id"].as_str().unwrap();

        let dup = client
            .post(format!("http://{server_addr}/api/projects"))
            .header("content-type", "application/json")
            .body(r#"{"name":"RUST-PHASE1"}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(dup.status(), 409);

        let del_unconfirmed = client
            .delete(format!("http://{server_addr}/api/projects/{pid}"))
            .send()
            .await
            .unwrap();
        assert_eq!(del_unconfirmed.status(), 409);

        let deleted = client
            .delete(format!(
                "http://{server_addr}/api/projects/{pid}?confirm=true"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(deleted.status(), 200);

        let _ = std::fs::remove_file(&tmp_db);
    }

    #[test]
    fn session_run_guard_prevents_concurrent_runs_and_releases_on_drop() {
        let state = AppState {
            db: None,
            settings: None,
            auth: None,
            workspace: None,
            resources: system_resources::ResourceMonitor::new(),
            traffic_proxies: traffic_proxy::ProxyRegistry::new(),
            active_runs: Arc::new(Mutex::new(HashMap::new())),
            enforce_loopback_host: true,
        };
        let (first_guard, first_rx) = state.try_acquire_run("sess_a").expect("首次获取守卫应成功");
        assert!(!*first_rx.borrow());
        assert!(
            state.try_acquire_run("sess_a").is_none(),
            "同会话并发获取应返回 None"
        );
        assert!(state.cancel_run("sess_a"), "对活跃会话取消应返回 true");
        assert!(*first_rx.borrow(), "取消信号应立即置为 true");
        assert!(!state.cancel_run("sess_missing"));
        let other = state.try_acquire_run("sess_b");
        assert!(other.is_some(), "不同会话应可独立获取运行守卫");
        drop(first_guard);
        assert!(
            state.try_acquire_run("sess_a").is_some(),
            "守卫 Drop 后同会话应可重新获取"
        );
    }
}
