// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 主视图状态与流程：启动后端、远程连接、登录、导航、新建任务、页面加载、
//! 任务工作区多标签页、审批与提问裁决、系统状态轮询。各页面的渲染在 `views.rs`。

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::{
    VirtualListScrollHandle,
    input::{InputEvent, InputState, TextareaState},
};
// 不要 `use gpui_kit::*`：它会导入 GPUI 的 `test` 宏，盖住标准库的 `#[test]`。
use crate::log::LogSink;
use gpui_kit::{
    AppContext as _, Context, Entity, Pixels, SharedString, Size, Subscription, Task, Window, px,
    size,
};
use serde_json::Value;
use spiritscout_api::{
    ApiError, Client, CreateSessionRequest, PendingApproval, PendingQuestion, SessionItem,
};

use crate::nav::Section;
use crate::pages::{self, Row};
use crate::shell::SidebarStatus;
use crate::stream::{self, EventRow, StreamMessage};
use crate::theme;

pub const ROW_HEIGHT: f32 = 26.;
/// 每帧最多合并的事件数，避免一次长批量阻塞界面。
const MAX_BATCH: usize = 500;
/// 系统状态轮询间隔，与 Kotlin 版保持同量级。
const STATUS_POLL: Duration = Duration::from_secs(12);

pub enum Phase {
    Booting(SharedString),
    Failed(SharedString),
    Login,
    Ready,
}

/// 通用资源页或工作区标签页的加载状态。
#[derive(Default)]
pub struct PageState {
    pub loading: bool,
    pub error: Option<SharedString>,
    pub rows: Vec<Row>,
}

/// 任务工作区标签页（接口与 Kotlin `AppController.kt` 一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkspaceTab {
    Events,
    Tasks,
    Findings,
    Vulnerabilities,
    Flags,
    Files,
    Background,
    Experience,
    Report,
}

impl WorkspaceTab {
    pub const ALL: [WorkspaceTab; 9] = [
        WorkspaceTab::Events,
        WorkspaceTab::Tasks,
        WorkspaceTab::Findings,
        WorkspaceTab::Vulnerabilities,
        WorkspaceTab::Flags,
        WorkspaceTab::Files,
        WorkspaceTab::Background,
        WorkspaceTab::Experience,
        WorkspaceTab::Report,
    ];

    pub fn label(self) -> &'static str {
        match self {
            WorkspaceTab::Events => "事件流",
            WorkspaceTab::Tasks => "任务",
            WorkspaceTab::Findings => "发现",
            WorkspaceTab::Vulnerabilities => "漏洞",
            WorkspaceTab::Flags => "Flag",
            WorkspaceTab::Files => "文件",
            WorkspaceTab::Background => "后台任务",
            WorkspaceTab::Experience => "经验",
            WorkspaceTab::Report => "报告",
        }
    }

    pub fn endpoint(self, session_id: &str) -> Option<String> {
        let sid = spiritscout_api::encode_path_segment(session_id);
        match self {
            WorkspaceTab::Events | WorkspaceTab::Tasks | WorkspaceTab::Findings => None,
            WorkspaceTab::Vulnerabilities => {
                Some(format!("/api/sessions/{sid}/vulnerabilities?limit=100"))
            }
            WorkspaceTab::Flags => Some(format!("/api/sessions/{sid}/state")),
            WorkspaceTab::Files => Some(format!("/api/sessions/{sid}/deliverables?limit=100")),
            WorkspaceTab::Background => Some(format!("/api/sessions/{sid}/background-tasks")),
            WorkspaceTab::Experience => Some(format!("/api/sessions/{sid}/experience")),
            WorkspaceTab::Report => Some(format!("/api/sessions/{sid}/report")),
        }
    }
}

/// 任务工作区快照摘要（`GET /api/sessions/{id}`）。
#[derive(Default)]
pub struct WorkspaceSummary {
    pub findings: usize,
    pub vulnerabilities: usize,
    pub flags: usize,
    pub task_rows: Vec<Row>,
    pub finding_rows: Vec<Row>,
    pub pending_approvals: Vec<PendingApproval>,
    pub pending_questions: Vec<PendingQuestion>,
}

pub struct AppView {
    pub phase: Phase,
    /// 本机后端；进程退出时由 Job Object 兜底回收，这里持有以便正常关闭。
    pub client: Option<Client>,
    pub section: Section,
    pub dark: bool,
    pub status: SidebarStatus,
    pub toast: Option<SharedString>,
    toast_seq: u64,

    pub sessions: Vec<SessionItem>,
    pub pages: HashMap<Section, PageState>,
    /// 仪表盘 / 设置的键值数据。
    pub metrics: Vec<(String, String)>,

    // 新建任务弹窗
    pub show_new_task: bool,
    pub new_task_mode: String,
    pub new_task_title: Entity<InputState>,
    pub new_task_target: Entity<InputState>,
    pub new_task_mission: Entity<InputState>,
    pub new_task_project_id: Entity<InputState>,
    pub new_task_model: Entity<InputState>,
    pub new_task_excluded: Entity<InputState>,
    pub new_task_no_llm: bool,
    pub new_task_generate_wp: bool,
    pub new_task_error: Option<SharedString>,
    pub creating_task: bool,

    // 专用业务页输入与状态
    pub project_name: Entity<InputState>,
    pub project_desc: Entity<InputState>,
    pub provider_name: Entity<InputState>,
    pub provider_base_url: Entity<InputState>,
    pub provider_api_key: Entity<InputState>,
    pub new_model_provider: Entity<InputState>,
    pub new_model_id: Entity<InputState>,
    pub providers: Vec<Row>,
    pub editing_provider: Option<String>,
    pub naming_chain: Vec<String>,
    pub naming_input: Entity<InputState>,
    pub editing_mcp: Option<(String, i64)>,
    pub mcp_name_input: Entity<InputState>,
    pub mcp_editor: Entity<TextareaState>,
    pub proxy_sub_name: Entity<InputState>,
    pub proxy_sub_url: Entity<InputState>,
    pub proxy_import_input: Entity<InputState>,
    pub proxy_version: i64,
    pub bacc_key_input: Entity<InputState>,
    pub bacc_name_input: Entity<InputState>,
    pub bacc_origin_input: Entity<InputState>,
    pub bacc_version: i64,
    pub agent_assignments: HashMap<String, String>,
    pub agent_model_input: Entity<InputState>,
    pub skill_query: Entity<InputState>,
    /// 正在编辑的 Skill：`(skill_id, expected_version, file_path)`。
    pub editing_skill: Option<(String, i64, String)>,
    /// Skill 弹窗是否处于只读全文浏览模式（`false` 为编辑模式）。
    pub skill_preview_mode: bool,
    /// Skill 列表视图模式：`true` 为 3 列卡片网格，`false` 为单列列表。
    pub skill_grid_mode: bool,
    /// Skill 列表当前渲染条数上限（避免一次挂载 298 张卡片造成滚动卡顿）。
    pub skill_visible_limit: usize,
    pub skill_editor: Entity<TextareaState>,
    /// 经验列表视图模式：`true` 为 3 列卡片网格，`false` 为单列列表。
    pub experience_grid_mode: bool,
    /// 经验列表当前渲染条数上限（避免一次挂载 586 张卡片造成滚动卡顿）。
    pub experience_visible_limit: usize,
    /// 正在全文浏览的经验条目。
    pub viewing_experience: Option<Row>,
    pub rename_input: Entity<InputState>,
    pub session_model_input: Entity<InputState>,
    pub asset_project_input: Entity<InputState>,
    pub asset_targets_input: Entity<InputState>,
    pub asset_campaigns: Vec<Row>,
    pub asset_campaign_detail: Option<SharedString>,
    pub intel_provider_input: Entity<InputState>,
    pub intel_secret_input: Entity<InputState>,
    pub traffic_session_input: Entity<InputState>,
    pub traffic_query_input: Entity<InputState>,
    pub traffic_errors_only: bool,
    pub traffic_hex_mode: bool,
    pub traffic_records: Vec<Row>,
    pub traffic_detail: Option<SharedString>,
    pub api_method_input: Entity<InputState>,
    pub api_path_input: Entity<InputState>,
    pub api_body_input: Entity<InputState>,
    pub api_response: Option<SharedString>,
    pub storage_session_input: Entity<InputState>,
    pub storage_result: Option<SharedString>,
    pub update_status: SharedString,

    // 任务工作区
    pub selected: Option<String>,
    pub workspace_tab: WorkspaceTab,
    pub workspace: WorkspaceSummary,
    pub workspace_tabs: HashMap<WorkspaceTab, PageState>,
    pub workspace_report: Option<SharedString>,
    pub events: Vec<EventRow>,
    pub event_sizes: Rc<Vec<Size<Pixels>>>,
    pub events_scroll: VirtualListScrollHandle,
    pub stream_status: SharedString,
    stream_task: Option<Task<()>>,
    _poll_task: Option<Task<()>>,
    pub composer: Entity<InputState>,
    pub question_reply_input: Entity<InputState>,
    /// 多选提问已勾选的选项下标：question_id -> 下标集合。
    pub question_choices: HashMap<String, Vec<i64>>,
    pub side_actor_input: Entity<InputState>,
    pub side_mission_input: Entity<InputState>,
    /// 最近一次 OAuth flow_id：provider_name -> flow_id。
    pub oauth_flows: HashMap<String, String>,
    /// 经验合并预览 token 与摘要文本。
    pub merge_preview_token: Option<String>,
    pub merge_preview_text: Option<SharedString>,
    pub merge_candidates_ids: Vec<String>,
    pub merge_restore_input: Entity<InputState>,
    pub experience_search_input: Entity<InputState>,

    // 启动 / 登录 / 远程后端连接
    pub boot_started: Instant,
    pub boot_elapsed: Option<Duration>,
    pub remote_url: Entity<InputState>,
    pub username: Entity<InputState>,
    pub password: Entity<InputState>,
    pub login_error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let remote_url = cx.new(|cx| {
            InputState::new(window, cx).placeholder("远程后端地址，如 http://127.0.0.1:8010")
        });
        let username = cx.new(|cx| InputState::new(window, cx).placeholder("管理员用户名"));
        let password = cx.new(|cx| InputState::new(window, cx).placeholder("密码").masked(true));
        let new_task_title =
            cx.new(|cx| InputState::new(window, cx).placeholder("任务标题（可选）"));
        let new_task_target =
            cx.new(|cx| InputState::new(window, cx).placeholder("目标 URL / IP / 题面地址"));
        let new_task_mission =
            cx.new(|cx| InputState::new(window, cx).placeholder("任务目标、规则或说明"));
        let new_task_project_id =
            cx.new(|cx| InputState::new(window, cx).placeholder("归属项目 ID（可选）"));
        let new_task_model =
            cx.new(|cx| InputState::new(window, cx).placeholder("首选模型 key（可选）"));
        let new_task_excluded =
            cx.new(|cx| InputState::new(window, cx).placeholder("排除资产，逗号分隔（可选）"));
        let question_reply_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("自由文本答复或补充说明…"));
        let side_actor_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("子 Agent 角色（如 web）"));
        let side_mission_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("旁路任务说明"));
        let project_name = cx.new(|cx| InputState::new(window, cx).placeholder("项目名称"));
        let project_desc = cx.new(|cx| InputState::new(window, cx).placeholder("项目说明（可选）"));
        let provider_name = cx.new(|cx| InputState::new(window, cx).placeholder("供应商名称"));
        let provider_base_url = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Base URL（如 https://api.openai.com/v1）")
        });
        let provider_api_key = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("API Key（可选，留空不修改）")
                .masked(true)
        });
        let new_model_provider =
            cx.new(|cx| InputState::new(window, cx).placeholder("所属供应商名称"));
        let new_model_id =
            cx.new(|cx| InputState::new(window, cx).placeholder("模型 ID（如 gpt-4o）"));
        let naming_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("命名链模型 key，逗号分隔（空=跟随默认）")
        });
        let mcp_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("MCP 服务名称（如 my-mcp）"));
        let mcp_editor =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("MCP 配置 JSON 对象"));
        let proxy_sub_name = cx.new(|cx| InputState::new(window, cx).placeholder("订阅名称"));
        let proxy_sub_url =
            cx.new(|cx| InputState::new(window, cx).placeholder("订阅链接（http/https）"));
        let proxy_import_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("直接导入节点文本（URI 逗号/空格分隔）")
        });
        let bacc_key_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("账号标识（字母/数字/_/-）"));
        let bacc_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("显示名称（如 测试管理员）"));
        let bacc_origin_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("网站地址（如 https://example.com）")
        });
        let agent_model_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("输入要指派的模型 ID（留空后点清除）")
        });
        let skill_editor =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("Skill 文件内容"));
        let rename_input = cx.new(|cx| InputState::new(window, cx).placeholder("新会话标题"));
        let session_model_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("会话首选模型（空=跟随默认）"));
        let asset_project_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入项目 ID 查询资产收集任务"));
        let asset_targets_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("目标域名/IP，逗号分隔"));
        let intel_provider_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Provider（hunter/quake/zoomeye/aiqicha/qichacha）")
        });
        let intel_secret_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("API Key 或 Cookie")
                .masked(true)
        });
        let merge_restore_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("已合并记录 ID（撤销用）"));
        let experience_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("FTS5 检索经验（中英文关键词）"));
        let traffic_session_input = cx.new(|cx| InputState::new(window, cx).placeholder("会话 ID"));
        let traffic_query_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("筛选 URL / 方法 / 关键词"));
        let api_method_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("GET/POST");
            s.set_value("GET", window, cx);
            s
        });
        let api_path_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("/api/health");
            s.set_value("/api/health", window, cx);
            s
        });
        let api_body_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("请求体 JSON（可选）"));
        let storage_session_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入会话 ID 检查/清理存储"));
        let skill_query = cx.new(|cx| {
            InputState::new(window, cx).placeholder("搜索 Skill 名称或关键词，Enter 查询")
        });
        let composer =
            cx.new(|cx| InputState::new(window, cx).placeholder("给灵枢发消息，Enter 发送"));
        let submit = cx.subscribe_in(&composer, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.send_message(window, cx);
            }
        });
        let skill_submit = cx.subscribe_in(&skill_query, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.load_skills(cx);
            }
        });
        let password_submit = cx.subscribe_in(&password, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) && matches!(this.phase, Phase::Login)
            {
                this.login(cx);
            }
        });
        let exp_submit =
            cx.subscribe_in(&experience_search_input, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.search_experience(cx);
                }
            });
        let traffic_q_submit =
            cx.subscribe_in(&traffic_query_input, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.load_session_traffic(cx);
                }
            });
        let traffic_s_submit =
            cx.subscribe_in(&traffic_session_input, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.load_session_traffic(cx);
                }
            });
        let asset_p_submit =
            cx.subscribe_in(&asset_project_input, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.load_asset_campaigns(cx);
                }
            });
        let mut view = Self {
            phase: Phase::Booting("正在确认运行环境…".into()),
            client: None,
            section: Section::Tasks,
            dark: false,
            status: SidebarStatus::default(),
            toast: None,
            toast_seq: 0,
            sessions: Vec::new(),
            pages: HashMap::new(),
            metrics: Vec::new(),
            show_new_task: false,
            new_task_mode: "src".to_owned(),
            new_task_title,
            new_task_target,
            new_task_mission,
            new_task_project_id,
            new_task_model,
            new_task_excluded,
            new_task_no_llm: false,
            new_task_generate_wp: false,
            new_task_error: None,
            creating_task: false,
            project_name,
            project_desc,
            provider_name,
            provider_base_url,
            provider_api_key,
            new_model_provider,
            new_model_id,
            providers: Vec::new(),
            editing_provider: None,
            naming_chain: Vec::new(),
            naming_input,
            editing_mcp: None,
            mcp_name_input,
            mcp_editor,
            proxy_sub_name,
            proxy_sub_url,
            proxy_import_input,
            proxy_version: 0,
            bacc_key_input,
            bacc_name_input,
            bacc_origin_input,
            bacc_version: 0,
            agent_assignments: HashMap::new(),
            agent_model_input,
            skill_query,
            editing_skill: None,
            skill_preview_mode: false,
            skill_grid_mode: true,
            skill_visible_limit: 60,
            skill_editor,
            experience_grid_mode: false,
            experience_visible_limit: 60,
            viewing_experience: None,
            rename_input,
            session_model_input,
            asset_project_input,
            asset_targets_input,
            asset_campaigns: Vec::new(),
            asset_campaign_detail: None,
            intel_provider_input,
            intel_secret_input,
            traffic_session_input,
            traffic_query_input,
            traffic_errors_only: false,
            traffic_hex_mode: false,
            traffic_records: Vec::new(),
            traffic_detail: None,
            api_method_input,
            api_path_input,
            api_body_input,
            api_response: None,
            storage_session_input,
            storage_result: None,
            update_status: "尚未检查更新".into(),
            selected: None,
            workspace_tab: WorkspaceTab::Events,
            workspace: WorkspaceSummary::default(),
            workspace_tabs: HashMap::new(),
            workspace_report: None,
            events: Vec::new(),
            event_sizes: Rc::new(Vec::new()),
            events_scroll: VirtualListScrollHandle::new(),
            stream_status: SharedString::default(),
            stream_task: None,
            _poll_task: None,
            composer,
            question_reply_input,
            question_choices: HashMap::new(),
            side_actor_input,
            side_mission_input,
            oauth_flows: HashMap::new(),
            merge_preview_token: None,
            merge_preview_text: None,
            merge_candidates_ids: Vec::new(),
            merge_restore_input,
            experience_search_input,
            boot_started: Instant::now(),
            boot_elapsed: None,
            remote_url,
            username,
            password,
            login_error: None,
            _subscriptions: vec![
                submit,
                skill_submit,
                password_submit,
                exp_submit,
                traffic_q_submit,
                traffic_s_submit,
                asset_p_submit,
            ],
        };
        view.dark = std::env::args().any(|arg| arg == "--dark");
        let external = std::env::var("SPIRITSCOUT_BACKEND_URL")
            .ok()
            .filter(|v| !v.trim().is_empty());
        view.boot_with(external, cx);
        view
    }

    // ------------------------------------------------------------------ 启动与连接

    fn boot_with(&mut self, external: Option<String>, cx: &mut Context<Self>) {
        self.boot_started = Instant::now();
        self.phase = Phase::Booting(if external.is_some() {
            "正在连接远程后端…".into()
        } else {
            "正在确认运行环境…".into()
        });
        self.stream_task = None;
        self._poll_task = None;
        self.client = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let started = cx
                .background_spawn(async move {
                    if let Some(url) = external {
                        let client = Client::new(url);
                        client.health().map_err(|err| err.to_string())?;
                        return Ok(client);
                    }
                    // 纯 Rust 前后端一体化：直接在进程内启动 spiritscout-server（零外部进程）。
                    let log = Arc::new(LogSink::open_in(&crate::paths::logs_dir()));
                    let server_url = match crate::embedded_server::start(None) {
                        Ok(url) => url,
                        Err(err) => {
                            log.append(&format!("内嵌后端启动失败：{err}"));
                            return Err(err);
                        }
                    };
                    log.append(&format!("内嵌后端已就绪：{server_url}"));
                    let client = Client::new(server_url);
                    Ok::<_, String>(client)
                })
                .await;
            this.update(cx, |view, cx| {
                match started {
                    Ok(client) => {
                        view.boot_elapsed = Some(view.boot_started.elapsed());
                        view.client = Some(client);
                        view.status.online = true;
                        view.phase = Phase::Booting("正在加载工作区…".into());
                        view.load_sessions(cx);
                        view.start_status_poll(cx);
                    }
                    Err(err) => view.phase = Phase::Failed(err.into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 连接输入框里填写的远程后端地址。
    pub fn connect_remote(&mut self, cx: &mut Context<Self>) {
        let url = self.remote_url.read(cx).value().trim().to_owned();
        if url.is_empty() {
            self.set_toast("请先输入远程后端地址", cx);
            cx.notify();
            return;
        }
        if !url.starts_with("http://") && !url.starts_with("https://") {
            self.set_toast("地址需以 http:// 或 https:// 开头", cx);
            cx.notify();
            return;
        }
        self.boot_with(Some(url), cx);
    }

    /// 切回本机托管后端。
    pub fn reconnect_local(&mut self, cx: &mut Context<Self>) {
        self.boot_with(None, cx);
    }

    pub fn login(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let username = self.username.read(cx).value().to_string();
        let password = self.password.read(cx).value().to_string();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.login(&username, &password) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(()) => {
                        view.login_error = None;
                        view.load_sessions(cx);
                    }
                    Err(err) => view.login_error = Some(err.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------------ 数据

    pub fn load_sessions(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { client.sessions() }).await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(list) => {
                        view.sessions = list.sessions;
                        view.phase = Phase::Ready;
                    }
                    Err(ApiError::Unauthorized) => view.phase = Phase::Login,
                    Err(err) => view.phase = Phase::Failed(err.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 周期刷新系统资源和工作区审批/提问状态。
    fn start_status_poll(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self._poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let probe = client.clone();
                let (online, resources) = cx
                    .background_spawn(async move {
                        let online = probe.health().is_ok();
                        (online, probe.get_value("/api/system/resources").ok())
                    })
                    .await;
                let alive = this
                    .update(cx, |view, cx| {
                        let mut changed = view.status.online != online;
                        view.status.online = online;
                        if let Some(value) = resources.as_ref() {
                            let next_cpu = number(value, &["system", "cpu_percent"]);
                            let next_mem = number(value, &["system", "memory_percent"]);
                            if (view.status.cpu_percent - next_cpu).abs() >= 0.5
                                || (view.status.memory_percent - next_mem).abs() >= 0.5
                            {
                                changed = true;
                            }
                            view.status.cpu_percent = next_cpu;
                            view.status.memory_percent = next_mem;
                        }
                        match view.section {
                            Section::Settings => {
                                if let Some(value) = resources.as_ref() {
                                    let mut out = Vec::new();
                                    pages::flatten(value, "", &mut out);
                                    if !out.is_empty() && view.metrics != out {
                                        view.metrics = out;
                                        changed = true;
                                    }
                                }
                            }
                            Section::Dashboard => {
                                view.load_metrics(&["/api/dashboard", "/api/system/resources"], cx);
                            }
                            Section::Workspace => {
                                view.load_workspace_detail(cx);
                            }
                            _ => {}
                        }
                        if changed {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
                cx.background_executor().timer(STATUS_POLL).await;
            }
        }));
    }

    /// 打开某个页面并（按需）加载数据。
    pub fn navigate(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        self.refresh(cx);
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        match self.section {
            Section::Tasks => self.load_sessions(cx),
            Section::Skills => self.load_skills(cx),
            Section::Models => {
                self.load_page(Section::Models, cx);
                self.load_models_extras(cx);
            }
            Section::Dashboard => {
                self.load_metrics(&["/api/dashboard", "/api/system/resources"], cx)
            }
            Section::Settings => self.load_metrics(&["/api/system/resources"], cx),
            Section::Workspace => {
                self.load_workspace_detail(cx);
                self.load_workspace_tab(self.workspace_tab, cx);
            }
            other => self.load_page(other, cx),
        }
    }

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
                    view.providers = pages::rows_from(&value);
                }
                if let Ok(value) = naming_res
                    && let Some(arr) = value.get("chain").and_then(Value::as_array)
                {
                    view.naming_chain = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 自动翻页拉取全部 Skill（支持关键词过滤）。
    pub fn load_skills(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let query = self.skill_query.read(cx).value().to_string();
        self.pages.entry(Section::Skills).or_default().loading = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.list_skills_all(&query) })
                .await;
            this.update(cx, |view, cx| {
                let page = view.pages.entry(Section::Skills).or_default();
                page.loading = false;
                match result {
                    Ok(items) => {
                        page.rows = pages::rows_from_slice(&items);
                        page.error = None;
                    }
                    Err(ApiError::Unauthorized) => view.phase = Phase::Login,
                    Err(err) => page.error = Some(err.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn create_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let name = self.project_name.read(cx).value().trim().to_owned();
        let desc = self.project_desc.read(cx).value().trim().to_owned();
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
                        view.project_name
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.project_desc
                            .update(cx, |s, cx| s.set_value("", window, cx));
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

    pub fn delete_experience(&mut self, insight_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_experience(&insight_id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Experience, cx);
                        view.set_toast("经验已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除经验失败：{err}"), cx),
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
        let name = self.provider_name.read(cx).value().trim().to_owned();
        let base_url = self.provider_base_url.read(cx).value().trim().to_owned();
        let api_key = self.provider_api_key.read(cx).value().trim().to_owned();
        if name.is_empty() || base_url.is_empty() {
            self.set_toast("请填写供应商名称和 Base URL", cx);
            cx.notify();
            return;
        }
        let editing = self.editing_provider.clone();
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
                        view.editing_provider = None;
                        view.provider_name
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.provider_base_url
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.provider_api_key
                            .update(cx, |s, cx| s.set_value("", window, cx));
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
        self.editing_provider = Some(name.clone());
        self.provider_name
            .update(cx, |s, cx| s.set_value(name, window, cx));
        self.provider_base_url
            .update(cx, |s, cx| s.set_value(base_url, window, cx));
        self.provider_api_key
            .update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    pub fn cancel_edit_provider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_provider = None;
        self.provider_name
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.provider_base_url
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.provider_api_key
            .update(cx, |s, cx| s.set_value("", window, cx));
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
        let raw = self.naming_input.read(cx).value().to_string();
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
                            view.naming_chain = arr
                                .iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect();
                        }
                        view.naming_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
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

    pub fn open_mcp_creator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let template = serde_json::json!({
            "transport": "stdio",
            "command": "",
            "args": [],
            "enabled": true
        });
        self.mcp_name_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.mcp_editor.update(cx, |s, cx| {
            s.set_value(
                serde_json::to_string_pretty(&template).unwrap_or_default(),
                window,
                cx,
            )
        });
        self.editing_mcp = Some((String::new(), 0));
        cx.notify();
    }

    pub fn open_mcp_editor(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.set_toast(format!("正在读取 MCP {name} 配置…"), cx);
        cx.spawn_in(window, async move |this, cx| {
            let target = name.clone();
            let result = cx
                .background_spawn(async move { client.mcp_config(&target) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(detail) => {
                        let version = detail.get("version").and_then(Value::as_i64).unwrap_or(0);
                        view.mcp_name_input
                            .update(cx, |s, cx| s.set_value(name.clone(), window, cx));
                        view.mcp_editor.update(cx, |s, cx| {
                            s.set_value(
                                serde_json::to_string_pretty(&detail).unwrap_or_default(),
                                window,
                                cx,
                            )
                        });
                        view.editing_mcp = Some((name, version));
                    }
                    Err(err) => view.set_toast(format!("读取 MCP 配置失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn close_mcp_editor(&mut self, cx: &mut Context<Self>) {
        self.editing_mcp = None;
        cx.notify();
    }

    pub fn save_mcp_editor(&mut self, cx: &mut Context<Self>) {
        let (Some(client), Some((orig_name, version))) =
            (self.client.clone(), self.editing_mcp.clone())
        else {
            return;
        };
        let typed_name = self.mcp_name_input.read(cx).value().trim().to_owned();
        let name = if typed_name.is_empty() {
            orig_name
        } else {
            typed_name
        };
        if name.is_empty() {
            self.set_toast("请填写 MCP 服务名称", cx);
            cx.notify();
            return;
        }
        let raw = self.mcp_editor.read(cx).value().to_string();
        let parsed: Value = match serde_json::from_str::<Value>(&raw) {
            Ok(v) if v.is_object() => v,
            Ok(_) => {
                self.set_toast("MCP 配置必须是 JSON 对象", cx);
                cx.notify();
                return;
            }
            Err(err) => {
                self.set_toast(format!("JSON 解析失败：{err}"), cx);
                cx.notify();
                return;
            }
        };
        cx.spawn(async move |this, cx| {
            let target = name.clone();
            let result = cx
                .background_spawn(async move { client.save_mcp_config(&target, version, &parsed) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.editing_mcp = None;
                        view.load_page(Section::Mcp, cx);
                        view.set_toast(format!("MCP {name} 已保存"), cx);
                    }
                    Err(err) => view.set_toast(format!("保存 MCP 失败：{err}"), cx),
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
        let provider = self.new_model_provider.read(cx).value().trim().to_owned();
        let model = self.new_model_id.read(cx).value().trim().to_owned();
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
                        view.new_model_id
                            .update(cx, |s, cx| s.set_value("", window, cx));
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

    pub fn toggle_mcp(
        &mut self,
        name: String,
        version: i64,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.save_mcp_enabled(&name, version, enabled) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Mcp, cx);
                        view.set_toast(
                            if enabled {
                                "MCP 已启用"
                            } else {
                                "MCP 已停用"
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

    pub fn delete_mcp(&mut self, name: String, version: i64, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_mcp(&name, version) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_page(Section::Mcp, cx);
                        view.set_toast("MCP 已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除 MCP 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_skill(
        &mut self,
        skill_id: String,
        version: i64,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { client.save_skill_enabled(&skill_id, version, enabled) },
                )
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_skills(cx);
                        view.set_toast(
                            if enabled {
                                "Skill 已启用"
                            } else {
                                "Skill 已停用"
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

    pub fn delete_skill(&mut self, skill_id: String, version: i64, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.delete_skill(&skill_id, version) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_skills(cx);
                        view.set_toast("Skill 已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除 Skill 失败：{err}"), cx),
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
        let name = self.proxy_sub_name.read(cx).value().trim().to_owned();
        let url = self.proxy_sub_url.read(cx).value().trim().to_owned();
        if name.is_empty() || url.is_empty() {
            self.set_toast("请填写订阅名称和链接", cx);
            cx.notify();
            return;
        }
        let version = self.proxy_version;
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.proxy_subscribe(&name, &url, version) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        view.proxy_sub_name
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.proxy_sub_url
                            .update(cx, |s, cx| s.set_value("", window, cx));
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
        let key = self.bacc_key_input.read(cx).value().trim().to_owned();
        let name = self.bacc_name_input.read(cx).value().trim().to_owned();
        let origins_raw = self.bacc_origin_input.read(cx).value().to_string();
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
        let version = self.bacc_version;
        let data = serde_json::json!({ "name": name, "origins": origins });
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.save_browser_account(&key, version, &data) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        view.bacc_version = 0;
                        view.bacc_key_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.bacc_name_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.bacc_origin_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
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
                            view.agent_assignments = map
                                .iter()
                                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                                .collect();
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

    pub fn open_skill_viewer(
        &mut self,
        skill_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_skill_modal(skill_id, true, window, cx);
    }

    pub fn open_skill_editor(
        &mut self,
        skill_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_skill_modal(skill_id, false, window, cx);
    }

    pub fn toggle_skill_preview_mode(&mut self, cx: &mut Context<Self>) {
        self.skill_preview_mode = !self.skill_preview_mode;
        cx.notify();
    }

    pub fn set_skill_grid_mode(&mut self, grid: bool, cx: &mut Context<Self>) {
        self.skill_grid_mode = grid;
        cx.notify();
    }

    pub fn load_more_skills(&mut self, cx: &mut Context<Self>) {
        self.skill_visible_limit += 60;
        cx.notify();
    }

    pub fn show_all_skills(&mut self, total: usize, cx: &mut Context<Self>) {
        self.skill_visible_limit = total.max(60);
        cx.notify();
    }

    pub fn set_experience_grid_mode(&mut self, grid: bool, cx: &mut Context<Self>) {
        self.experience_grid_mode = grid;
        cx.notify();
    }

    pub fn load_more_experience(&mut self, cx: &mut Context<Self>) {
        self.experience_visible_limit += 60;
        cx.notify();
    }

    pub fn show_all_experience(&mut self, total: usize, cx: &mut Context<Self>) {
        self.experience_visible_limit = total.max(60);
        cx.notify();
    }

    pub fn clear_experience_merge_candidates(&mut self, cx: &mut Context<Self>) {
        self.merge_candidates_ids.clear();
        self.merge_preview_token = None;
        self.merge_preview_text = None;
        self.set_toast("已退出相似候选模式", cx);
        cx.notify();
    }

    fn open_skill_modal(
        &mut self,
        skill_id: String,
        preview_mode: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.set_toast("正在读取 Skill 内容…", cx);
        cx.spawn_in(window, async move |this, cx| {
            let target = skill_id.clone();
            let result = cx
                .background_spawn(async move { client.skill_detail(&target) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(detail) => {
                        let version = detail.get("version").and_then(Value::as_i64).unwrap_or(0);
                        let (path, content) = detail
                            .get("files")
                            .and_then(Value::as_object)
                            .and_then(|files| {
                                files
                                    .get("SKILL.md")
                                    .and_then(Value::as_str)
                                    .map(|body| ("SKILL.md".to_owned(), body.to_owned()))
                                    .or_else(|| {
                                        files.iter().next().and_then(|(k, v)| {
                                            Some((k.clone(), v.as_str()?.to_owned()))
                                        })
                                    })
                            })
                            .unwrap_or_else(|| {
                                let body = detail
                                    .get("body")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned();
                                ("SKILL.md".to_owned(), body)
                            });
                        view.skill_editor
                            .update(cx, |s, cx| s.set_value(content, window, cx));
                        view.skill_preview_mode = preview_mode;
                        view.editing_skill = Some((skill_id, version, path));
                    }
                    Err(err) => view.set_toast(format!("读取 Skill 失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn close_skill_editor(&mut self, cx: &mut Context<Self>) {
        self.editing_skill = None;
        cx.notify();
    }

    pub fn open_experience_viewer(&mut self, row: Row, cx: &mut Context<Self>) {
        self.viewing_experience = Some(row);
        cx.notify();
    }

    pub fn close_experience_viewer(&mut self, cx: &mut Context<Self>) {
        self.viewing_experience = None;
        cx.notify();
    }

    pub fn dismiss_experience_merge_preview(&mut self, cx: &mut Context<Self>) {
        self.merge_preview_token = None;
        self.merge_preview_text = None;
        cx.notify();
    }

    pub fn close_active_modal(&mut self, cx: &mut Context<Self>) {
        if self.viewing_experience.take().is_some()
            || self.editing_skill.take().is_some()
            || self.editing_mcp.take().is_some()
            || std::mem::take(&mut self.show_new_task)
        {
            self.new_task_error = None;
            cx.notify();
        }
    }

    pub fn save_skill_editor(&mut self, cx: &mut Context<Self>) {
        let (Some(client), Some((skill_id, version, path))) =
            (self.client.clone(), self.editing_skill.clone())
        else {
            return;
        };
        let content = self.skill_editor.read(cx).value().to_string();
        cx.spawn(async move |this, cx| {
            let sid = skill_id.clone();
            let p = path.clone();
            let result = cx
                .background_spawn(
                    async move { client.save_skill_file(&sid, version, &p, &content) },
                )
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(saved) => {
                        let next_ver = saved
                            .get("version")
                            .and_then(Value::as_i64)
                            .unwrap_or(version + 1);
                        view.editing_skill = Some((skill_id, next_ver, path));
                        view.load_skills(cx);
                        view.set_toast("Skill 文件已保存", cx);
                    }
                    Err(err) => view.set_toast(format!("保存失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn rename_selected_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let title = self.rename_input.read(cx).value().trim().to_owned();
        if title.is_empty() {
            self.set_toast("请先输入新标题", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let sid = id.clone();
            let next_title = title.clone();
            let result = cx
                .background_spawn(async move { client.rename_session(&sid, &next_title) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        if let Some(session) = view.sessions.iter_mut().find(|s| s.session_id == id)
                        {
                            session.title = title;
                        }
                        view.rename_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.set_toast("会话已重命名", cx);
                    }
                    Err(err) => view.set_toast(format!("重命名失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn set_selected_session_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let model = self.session_model_input.read(cx).value().trim().to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let sid = id.clone();
            let target = model.clone();
            let result = cx
                .background_spawn(async move { client.set_session_model(&sid, &target) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        if let Some(session) = view.sessions.iter_mut().find(|s| s.session_id == id)
                        {
                            session.model = model;
                        }
                        view.session_model_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.set_toast("会话模型已更新", cx);
                    }
                    Err(err) => view.set_toast(format!("切换模型失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn stop_background_task(&mut self, job_id: String, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.stop_background_task(&id, &job_id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.load_workspace_tab(WorkspaceTab::Background, cx);
                        view.set_toast("已请求停止后台任务", cx);
                    }
                    Err(err) => view.set_toast(format!("停止失败：{err}"), cx),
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
        self.bacc_version = version;
        self.bacc_key_input
            .update(cx, |s, cx| s.set_value(key, window, cx));
        self.bacc_name_input
            .update(cx, |s, cx| s.set_value(name, window, cx));
        self.set_toast("已回填账号标识与名称，补充网站地址后保存", cx);
        cx.notify();
    }

    pub fn create_asset_campaign(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let pid = self.asset_project_input.read(cx).value().trim().to_owned();
        let raw_targets = self.asset_targets_input.read(cx).value().to_string();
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
                        view.asset_targets_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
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
            .intel_provider_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let secret = self.intel_secret_input.read(cx).value().trim().to_owned();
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
                        view.intel_secret_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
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

    pub fn export_skill(&mut self, skill_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let sid = skill_id.clone();
            let result = cx
                .background_spawn(async move {
                    let bytes = client.export_skill_zip(&sid)?;
                    let dir = crate::paths::resources_dir().join("exports");
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| ApiError::Transport(e.to_string()))?;
                    let target = dir.join(format!("{sid}.zip"));
                    std::fs::write(&target, bytes)
                        .map_err(|e| ApiError::Transport(e.to_string()))?;
                    Ok::<String, ApiError>(target.display().to_string())
                })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(path) => view.set_toast(format!("已导出 Skill：{path}"), cx),
                    Err(err) => view.set_toast(format!("导出失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn restore_experience_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let merged_id = self.merge_restore_input.read(cx).value().trim().to_owned();
        if merged_id.is_empty() {
            self.set_toast("请填写要撤销的合并记录 ID", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.experience_merge_restore(&merged_id) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        view.merge_restore_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_page(Section::Experience, cx);
                        view.set_toast("已撤销经验合并", cx);
                    }
                    Err(err) => view.set_toast(format!("撤销失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 使用后端 SQLite FTS5 搜索经验记录。
    pub fn search_experience(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let query = self
            .experience_search_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if let Some(page) = self.pages.get_mut(&Section::Experience) {
            page.loading = true;
            page.error = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.search_experience(&query) })
                .await;
            this.update(cx, |view, cx| {
                let toast = {
                    let page = view.pages.entry(Section::Experience).or_default();
                    page.loading = false;
                    match result {
                        Ok(value) => {
                            page.rows = pages::rows_from(&value);
                            page.error = None;
                            format!("检索完成，共 {} 条", page.rows.len())
                        }
                        Err(err) => {
                            page.error = Some(err.to_string().into());
                            format!("经验检索失败：{err}")
                        }
                    }
                };
                view.set_toast(toast, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 清空经验搜索词并恢复全部列表。
    pub fn clear_experience_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.experience_search_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.load_page(Section::Experience, cx);
    }

    pub fn load_asset_campaigns(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let pid = self.asset_project_input.read(cx).value().trim().to_owned();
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
                        view.asset_campaigns = pages::rows_from(&value);
                        view.set_toast(
                            format!("已加载 {} 个收集任务", view.asset_campaigns.len()),
                            cx,
                        );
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
        let text = self.proxy_import_input.read(cx).value().trim().to_owned();
        if text.is_empty() {
            self.set_toast("请输入要导入的代理节点 URI", cx);
            cx.notify();
            return;
        }
        let version = self.proxy_version;
        cx.spawn_in(window, async move |this, cx| {
            let body = serde_json::json!({ "text": text, "version": version });
            let result = cx
                .background_spawn(async move { client.proxy_operation("import", &body) })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        view.proxy_import_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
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
                view.asset_campaign_detail = Some(
                    match result {
                        Ok(value) => serde_json::to_string_pretty(&value)
                            .unwrap_or_else(|_| value.to_string())
                            .chars()
                            .take(2000)
                            .collect::<String>(),
                        Err(err) => format!("读取收集目标失败：{err}"),
                    }
                    .into(),
                );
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
                    let target = dir.join(format!("{cid}.csv"));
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
        self.traffic_hex_mode = !self.traffic_hex_mode;
        cx.notify();
    }

    pub fn toggle_traffic_errors(&mut self, cx: &mut Context<Self>) {
        self.traffic_errors_only = !self.traffic_errors_only;
        cx.notify();
    }

    pub fn select_traffic_detail(&mut self, detail: String, cx: &mut Context<Self>) {
        self.traffic_detail = Some(detail.into());
        cx.notify();
    }

    pub fn load_session_traffic(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let sid = self
            .traffic_session_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if sid.is_empty() {
            self.set_toast("请先输入会话 ID", cx);
            cx.notify();
            return;
        }
        let query = self.traffic_query_input.read(cx).value().to_string();
        let errors_only = self.traffic_errors_only;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.session_traffic(&sid, &query, errors_only) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        view.traffic_records = pages::rows_from(&value);
                        view.set_toast(
                            format!("已加载 {} 条流量记录", view.traffic_records.len()),
                            cx,
                        );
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
        let method = self.api_method_input.read(cx).value().trim().to_owned();
        let path = self.api_path_input.read(cx).value().trim().to_owned();
        let body_raw = self.api_body_input.read(cx).value().trim().to_owned();
        let body = if body_raw.is_empty() {
            None
        } else {
            match serde_json::from_str::<Value>(&body_raw) {
                Ok(v) => Some(v),
                Err(err) => {
                    self.api_response = Some(format!("请求体 JSON 解析失败：{err}").into());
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
                view.api_response = Some(
                    match result {
                        Ok(value) => {
                            let text = serde_json::to_string_pretty(&value)
                                .unwrap_or_else(|_| value.to_string());
                            text.chars().take(4000).collect::<String>()
                        }
                        Err(err) => format!("请求失败：{err}"),
                    }
                    .into(),
                );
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
                view.storage_result = Some(
                    match result {
                        Ok(value) => serde_json::to_string_pretty(&value)
                            .unwrap_or_else(|_| value.to_string())
                            .chars()
                            .take(1500)
                            .collect::<String>(),
                        Err(err) => format!("查询存储失败：{err}"),
                    }
                    .into(),
                );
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
                view.storage_result = Some(
                    match result {
                        Ok(value) => format!(
                            "已触发清理：{}",
                            serde_json::to_string(&value).unwrap_or_default()
                        ),
                        Err(err) => format!("清理失败：{err}"),
                    }
                    .into(),
                );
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
        self.update_status = "正在检查更新…".into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.check_updates() })
                .await;
            this.update(cx, |view, cx| {
                view.update_status = match result {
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
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_page(&mut self, section: Section, cx: &mut Context<Self>) {
        let (Some(client), Some(path)) = (self.client.clone(), section.endpoint()) else {
            return;
        };
        self.pages.entry(section).or_default().loading = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.get_value(path) })
                .await;
            this.update(cx, |view, cx| {
                let page = view.pages.entry(section).or_default();
                page.loading = false;
                match result {
                    Ok(value) => {
                        if section == Section::Proxies
                            && let Some(ver) = value.get("version").and_then(Value::as_i64)
                        {
                            view.proxy_version = ver;
                        }
                        if section == Section::Agents
                            && let Some(map) = value.get("assignments").and_then(Value::as_object)
                        {
                            view.agent_assignments = map
                                .iter()
                                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                                .collect();
                        }
                        page.rows = pages::rows_from(&value);
                        page.error = None;
                    }
                    Err(ApiError::Unauthorized) => view.phase = Phase::Login,
                    Err(err) => page.error = Some(err.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_metrics(&mut self, paths: &'static [&'static str], cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let merged = cx
                .background_spawn(async move {
                    let mut out = Vec::new();
                    for path in paths {
                        if let Ok(value) = client.get_value(path) {
                            pages::flatten(&value, "", &mut out);
                        }
                    }
                    out
                })
                .await;
            this.update(cx, |view, cx| {
                view.metrics = merged;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------------ 主题

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.dark = !self.dark;
        theme::apply(self.dark, cx);
        cx.notify();
    }

    // ------------------------------------------------------------------ 新建任务

    pub fn open_new_task(&mut self, cx: &mut Context<Self>) {
        self.show_new_task = true;
        self.new_task_error = None;
        cx.notify();
    }

    pub fn close_new_task(&mut self, cx: &mut Context<Self>) {
        self.show_new_task = false;
        self.new_task_error = None;
        cx.notify();
    }

    pub fn set_new_task_mode(&mut self, mode: &'static str, cx: &mut Context<Self>) {
        self.new_task_mode = mode.to_owned();
        cx.notify();
    }

    pub fn toggle_new_task_no_llm(&mut self, cx: &mut Context<Self>) {
        self.new_task_no_llm = !self.new_task_no_llm;
        cx.notify();
    }

    pub fn toggle_new_task_generate_wp(&mut self, cx: &mut Context<Self>) {
        self.new_task_generate_wp = !self.new_task_generate_wp;
        cx.notify();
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
                            view.oauth_flows.insert(name.clone(), flow_id.to_owned());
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
        let flow_id = self.oauth_flows.get(&name).cloned().unwrap_or_default();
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
                            view.oauth_flows.remove(&name);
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
                        view.oauth_flows.remove(&name);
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

    pub fn check_experience_merge_candidates(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.experience_merge_candidates() })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        let groups = value
                            .get("groups")
                            .or_else(|| value.get("candidates"))
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let count = groups.len();
                        let first_ids = groups
                            .first()
                            .and_then(|g| g.get("insight_ids").or_else(|| g.get("ids")))
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        view.merge_candidates_ids = first_ids;
                        view.merge_preview_token = None;
                        view.merge_preview_text = if count > 0 {
                            Some(format!("发现 {count} 组相似候选，可点击「预览首组合并」").into())
                        } else {
                            Some("未检测到可合并的相似经验".into())
                        };
                        view.set_toast(format!("检测到 {count} 组相似经验候选"), cx);
                    }
                    Err(err) => view.set_toast(format!("查询合并候选失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn preview_experience_merge(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        if self.merge_candidates_ids.len() < 2 {
            self.set_toast("当前没有可预览的候选组", cx);
            cx.notify();
            return;
        }
        let ids = self.merge_candidates_ids.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.experience_merge_preview(&ids) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(value) => {
                        view.merge_preview_token = value
                            .get("token")
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                        let mut lines: Vec<String> = Vec::new();
                        if let Some(records) = value.get("records").and_then(Value::as_array) {
                            lines.push(format!("待合并 {} 条记录：", records.len()));
                            for (i, rec) in records.iter().enumerate() {
                                let id =
                                    rec.get("insight_id").and_then(Value::as_str).unwrap_or("—");
                                let text = rec
                                    .get("insight")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .trim();
                                lines.push(format!("{}. [{}] {}", i + 1, id, text));
                            }
                        }
                        if let Some(merged) = value.get("merged_insight").and_then(Value::as_str) {
                            lines.push(String::new());
                            lines.push(format!("合并后内容：\n{}", merged.trim()));
                        }
                        let summary = if lines.is_empty() {
                            "已生成合并预览，可点击「确认合并」执行。".to_owned()
                        } else {
                            lines.join("\n")
                        };
                        view.merge_preview_text = Some(summary.into());
                        view.set_toast("已生成合并预览", cx);
                    }
                    Err(err) => view.set_toast(format!("预览失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn apply_experience_merge(&mut self, cx: &mut Context<Self>) {
        let (Some(client), Some(token)) = (self.client.clone(), self.merge_preview_token.clone())
        else {
            self.set_toast("请先生成合并预览", cx);
            cx.notify();
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.experience_merge_apply(&token) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        view.merge_preview_token = None;
                        view.merge_preview_text = None;
                        view.merge_candidates_ids.clear();
                        view.load_page(Section::Experience, cx);
                        view.set_toast("经验合并已执行", cx);
                    }
                    Err(err) => view.set_toast(format!("合并失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_question_choice(&mut self, qid: String, idx: i64, cx: &mut Context<Self>) {
        let entry = self.question_choices.entry(qid).or_default();
        if let Some(pos) = entry.iter().position(|v| *v == idx) {
            entry.remove(pos);
        } else {
            entry.push(idx);
            entry.sort_unstable();
        }
        cx.notify();
    }

    pub fn submit_question_choices(
        &mut self,
        question_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let choices = self
            .question_choices
            .get(&question_id)
            .cloned()
            .unwrap_or_default();
        let text = self.question_reply_input.read(cx).value().trim().to_owned();
        if choices.is_empty() && text.is_empty() {
            self.set_toast("请至少勾选一项或填写说明", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let qid = question_id.clone();
            let result = cx
                .background_spawn(async move {
                    client.answer_question_full(&id, &qid, None, Some(&choices), &text)
                })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        view.question_choices.remove(&question_id);
                        view.question_reply_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.set_toast("已提交多选答复", cx);
                    }
                    Err(err) => view.set_toast(format!("提交失败：{err}"), cx),
                }
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn launch_side_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let actor = self.side_actor_input.read(cx).value().trim().to_owned();
        let mission = self.side_mission_input.read(cx).value().trim().to_owned();
        if actor.is_empty() || mission.is_empty() {
            self.set_toast("请填写子 Agent 角色与旁路任务说明", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    client.create_agent_side_session(&id, &actor, "", &mission)
                })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        view.side_mission_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.load_sessions(cx);
                        view.set_toast("已发起子 Agent 旁路会话", cx);
                    }
                    Err(err) => view.set_toast(format!("发起旁路失败：{err}"), cx),
                }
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
        let version = self.proxy_version;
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

    /// 显示轻提示并在 3 秒后自动消失（避免长期遮挡底部操作）。
    fn set_toast(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.toast = Some(message.into());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            this.update(cx, |view, cx| {
                if view.toast_seq == seq {
                    view.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn submit_new_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let title = self.new_task_title.read(cx).value().trim().to_owned();
        let target = self.new_task_target.read(cx).value().trim().to_owned();
        let mission = self.new_task_mission.read(cx).value().trim().to_owned();
        let project_id = self.new_task_project_id.read(cx).value().trim().to_owned();
        let model = self.new_task_model.read(cx).value().trim().to_owned();
        let excluded_assets: Vec<String> = self
            .new_task_excluded
            .read(cx)
            .value()
            .split([',', '，'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if target.is_empty() && mission.is_empty() {
            self.new_task_error = Some("请至少填写目标或任务说明".into());
            cx.notify();
            return;
        }
        let request = CreateSessionRequest {
            mode: self.new_task_mode.clone(),
            title,
            target,
            mission,
            project_id,
            model,
            excluded_assets,
            no_llm: self.new_task_no_llm,
            generate_wp: self.new_task_generate_wp,
            ..Default::default()
        };
        self.creating_task = true;
        self.new_task_error = None;
        cx.notify();

        // 仅在服务端创建成功后清空输入框，失败时保留用户输入。
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.create_session(&request) })
                .await;
            this.update_in(cx, |view, window, cx| {
                view.creating_task = false;
                match result {
                    Ok(created) => {
                        let id = created.session_id.clone();
                        view.new_task_title
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.new_task_target
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.new_task_mission
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.new_task_project_id
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.new_task_model
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.new_task_excluded
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.new_task_no_llm = false;
                        view.new_task_generate_wp = false;
                        view.sessions.insert(0, created);
                        view.show_new_task = false;
                        view.set_toast("任务已创建", cx);
                        view.open_session(id, cx);
                    }
                    Err(err) => view.new_task_error = Some(err.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn delete_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let target = session_id.clone();
            let result = cx
                .background_spawn(async move { client.delete_session(&target) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => {
                        if view.selected.as_deref() == Some(session_id.as_str()) {
                            view.close_workspace(cx);
                        } else {
                            view.sessions.retain(|s| s.session_id != session_id);
                        }
                        view.set_toast("会话已删除", cx);
                    }
                    Err(err) => view.set_toast(format!("删除会话失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------------ 任务工作区

    pub fn open_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        // 丢弃旧任务即丢弃旧接收端，旧读取线程随之退出。
        self.stream_task = None;
        self.selected = Some(session_id.clone());
        self.section = Section::Workspace;
        self.workspace_tab = WorkspaceTab::Events;
        self.workspace = WorkspaceSummary::default();
        self.workspace_tabs.clear();
        self.workspace_report = None;
        self.events.clear();
        self.event_sizes = Rc::new(Vec::new());
        self.stream_status = "正在连接事件流…".into();
        self.load_workspace_detail(cx);
        cx.notify();

        let rx = stream::spawn(client, session_id);
        self.stream_task = Some(cx.spawn(async move |this, cx| {
            let mut rx = Some(rx);
            loop {
                let receiver = rx.take().expect("receiver");
                let (receiver, batch) = cx
                    .background_spawn(async move {
                        let batch = stream::drain(&receiver, Duration::from_millis(120), MAX_BATCH);
                        (receiver, batch)
                    })
                    .await;
                rx = Some(receiver);
                let Some(batch) = batch else { break };
                if batch.is_empty() {
                    continue;
                }
                let alive = this
                    .update(cx, |view, cx| {
                        view.apply_batch(batch);
                        cx.notify();
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        }));
    }

    pub fn select_workspace_tab(&mut self, tab: WorkspaceTab, cx: &mut Context<Self>) {
        self.workspace_tab = tab;
        self.load_workspace_tab(tab, cx);
        cx.notify();
    }

    fn load_workspace_tab(&mut self, tab: WorkspaceTab, cx: &mut Context<Self>) {
        let (Some(client), Some(session_id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        let Some(path) = tab.endpoint(&session_id) else {
            return;
        };
        self.workspace_tabs.entry(tab).or_default().loading = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.get_value(&path) })
                .await;
            this.update(cx, |view, cx| {
                let state = view.workspace_tabs.entry(tab).or_default();
                state.loading = false;
                match result {
                    Ok(value) => {
                        if tab == WorkspaceTab::Flags {
                            state.rows = value
                                .get("flags")
                                .map(pages::rows_from)
                                .unwrap_or_else(|| pages::rows_from(&value));
                        } else if tab == WorkspaceTab::Report {
                            view.workspace_report = Some(extract_report_text(&value).into());
                            state.rows.clear();
                        } else {
                            state.rows = pages::rows_from(&value);
                        }
                        state.error = None;
                    }
                    Err(ApiError::Unauthorized) => view.phase = Phase::Login,
                    Err(err) => state.error = Some(err.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn load_workspace_detail(&mut self, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.session_detail(&id) })
                .await;
            this.update(cx, |view, cx| {
                if let Ok(value) = result {
                    view.workspace = parse_workspace_summary(&value);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn apply_batch(&mut self, batch: Vec<StreamMessage>) {
        for message in batch {
            match message {
                StreamMessage::Event(row) => self.events.push(row),
                StreamMessage::Status(status) => self.stream_status = status.into(),
                StreamMessage::Finished => self.stream_status = "事件流已结束".into(),
            }
        }
        let row = size(px(1000.), px(ROW_HEIGHT));
        self.event_sizes = Rc::new(vec![row; self.events.len()]);
        if self.stream_status.as_ref() != "事件流已结束" {
            self.stream_status = format!("已接收 {} 条事件", self.events.len()).into();
        }
    }

    pub fn close_workspace(&mut self, cx: &mut Context<Self>) {
        self.stream_task = None;
        self.selected = None;
        self.section = Section::Tasks;
        self.load_sessions(cx);
        cx.notify();
    }

    /// 暂停 / 继续 / 结束当前会话。
    pub fn control_session(&mut self, action: &'static str, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.control_session(&id, action) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => view.set_toast(format!("已{}", action_label(action)), cx),
                    Err(err) => {
                        view.set_toast(format!("{}失败：{err}", action_label(action)), cx);
                    }
                }
                view.load_sessions(cx);
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 触发当前会话的原生 DAG 编排执行（`POST /api/sessions/{id}/run`）。
    pub fn run_selected_dag(&mut self, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        self.set_toast("正在启动 DAG 编排执行…", cx);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.run_session_dag(&id) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(v) => {
                        let count = v
                            .get("executed")
                            .and_then(serde_json::Value::as_array)
                            .map_or(0, Vec::len);
                        view.set_toast(format!("DAG 执行完成，共运行 {count} 个节点"), cx);
                    }
                    Err(err) => view.set_toast(format!("DAG 启动失败：{err}"), cx),
                }
                view.load_sessions(cx);
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 审批高风险动作。
    pub fn decide_approval(&mut self, approval_id: String, allow: bool, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.decide_approval(&id, &approval_id, allow) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => view.set_toast(
                        if allow {
                            "已允许本次调用"
                        } else {
                            "已拒绝本次调用"
                        },
                        cx,
                    ),
                    Err(err) => view.set_toast(format!("审批失败：{err}"), cx),
                }
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 回答 Agent 提问（自由文本）。
    pub fn answer_question_text(
        &mut self,
        question_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.question_reply_input.read(cx).value().trim().to_owned();
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        if text.is_empty() {
            self.set_toast("请输入答复内容", cx);
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    client.answer_question_full(&id, &question_id, None, None, &text)
                })
                .await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(_) => {
                        view.question_reply_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        view.set_toast("已提交答复", cx);
                    }
                    Err(err) => view.set_toast(format!("提交答复失败：{err}"), cx),
                }
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 回答 Agent 提问（选项下标）。
    pub fn answer_question(&mut self, question_id: String, choice: i64, cx: &mut Context<Self>) {
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    client.answer_question(&id, &question_id, Some(choice), "")
                })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => view.set_toast("已提交答复", cx),
                    Err(err) => view.set_toast(format!("提交答复失败：{err}"), cx),
                }
                view.load_workspace_detail(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 给灵枢发消息并清空输入框。
    pub fn send_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().trim().to_owned();
        let (Some(client), Some(id)) = (self.client.clone(), self.selected.clone()) else {
            return;
        };
        if text.is_empty() {
            return;
        }
        self.composer
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.spawn(async move |this, cx| {
            let content = text.clone();
            let result = cx
                .background_spawn(async move { client.post_message(&id, &content) })
                .await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(_) => view.set_toast("消息已发送", cx),
                    Err(err) => view.set_toast(format!("发送失败：{err}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn selected_session(&self) -> Option<&SessionItem> {
        let id = self.selected.as_deref()?;
        self.sessions.iter().find(|s| s.session_id == id)
    }
}

fn parse_workspace_summary(value: &Value) -> WorkspaceSummary {
    let array_len = |key: &str| value.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    let task_rows = value.get("tasks").map(pages::rows_from).unwrap_or_default();
    let finding_rows = value
        .get("findings")
        .map(pages::rows_from)
        .unwrap_or_default();
    let approvals = value
        .get("pending_approvals")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let questions = value
        .get("pending_questions")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    WorkspaceSummary {
        findings: finding_rows.len(),
        vulnerabilities: array_len("vulnerabilities"),
        flags: array_len("flags"),
        task_rows,
        finding_rows,
        pending_approvals: approvals,
        pending_questions: questions,
    }
}

fn extract_report_text(value: &Value) -> String {
    for key in ["markdown", "content", "report", "text"] {
        if let Some(text) = value.get(key).and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            return text.to_owned();
        }
    }
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn action_label(action: &str) -> &'static str {
    match action {
        "pause" => "暂停",
        "resume" => "继续",
        "stop" => "结束",
        _ => "操作",
    }
}

/// 按路径取数值，缺失时为 0。
fn number(value: &Value, path: &[&str]) -> f32 {
    let mut current = value;
    for key in path {
        match current.get(*key) {
            Some(next) => current = next,
            None => return 0.0,
        }
    }
    current.as_f64().unwrap_or(0.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn number_reads_nested_values() {
        let value = json!({"system": {"cpu_percent": 12.5}});
        assert_eq!(number(&value, &["system", "cpu_percent"]), 12.5);
        assert_eq!(number(&value, &["system", "missing"]), 0.0);
    }

    #[test]
    fn action_labels() {
        assert_eq!(action_label("pause"), "暂停");
        assert_eq!(action_label("stop"), "结束");
    }
}
