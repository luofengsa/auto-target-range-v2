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
    AppContext as _, ClipboardItem, Context, Entity, Pixels, SharedString, Size, Subscription,
    Task, Window,
};
use serde_json::Value;
use spiritscout_api::{ApiError, Client, PendingApproval, PendingQuestion, SessionItem};

use crate::nav::Section;
use crate::pages::{self, Row};
use crate::shell::SidebarStatus;
use crate::stream::EventRow;
use crate::theme;

mod assets_ops;
mod experience;
mod mcp_skills;
mod models;
mod workspace;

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
    pub rows: Rc<Vec<Row>>,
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

/// 经验提炼页面独立状态实体（为后续按页面拆出局部刷新实体奠定统一样板）。
pub struct ExperienceState {
    pub grid_mode: bool,
    pub viewing: Option<Row>,
    pub merge_preview_token: Option<String>,
    pub merge_preview_text: Option<SharedString>,
    pub merge_candidates_ids: Vec<String>,
    pub merge_candidate_groups: usize,
    pub merge_restore_input: Entity<InputState>,
    pub search_input: Entity<InputState>,
}

/// 资产收集与情报配置页面独立状态实体。
pub struct AssetsState {
    pub project_input: Entity<InputState>,
    pub targets_input: Entity<InputState>,
    pub campaigns: Vec<Row>,
    pub campaign_detail: Option<SharedString>,
    pub intel_provider_input: Entity<InputState>,
    pub intel_secret_input: Entity<InputState>,
}

/// 流量浏览器页面独立状态实体。
pub struct TrafficState {
    pub session_input: Entity<InputState>,
    pub query_input: Entity<InputState>,
    pub errors_only: bool,
    pub hex_mode: bool,
    pub records: Vec<Row>,
    /// 与 `records` 一一对应的完整原始 JSON 文本（供详情面板完整展示）。
    pub raw_records: Vec<String>,
    pub detail: Option<SharedString>,
}

/// 设置页面（API 控制台 / 存储清理 / 更新检查）独立状态实体。
pub struct SettingsState {
    pub api_method_input: Entity<InputState>,
    pub api_path_input: Entity<InputState>,
    pub api_body_input: Entity<InputState>,
    pub api_response: Option<SharedString>,
    pub storage_session_input: Entity<InputState>,
    pub storage_result: Option<SharedString>,
    pub update_status: SharedString,
}

/// 模型、供应商、命名链、OAuth 与智能体模型绑定独立状态实体。
pub struct ModelsState {
    pub provider_name: Entity<InputState>,
    pub provider_base_url: Entity<InputState>,
    pub provider_api_key: Entity<InputState>,
    pub new_model_provider: Entity<InputState>,
    pub new_model_id: Entity<InputState>,
    pub providers: Vec<Row>,
    pub editing_provider: Option<String>,
    pub naming_chain: Vec<String>,
    pub naming_input: Entity<InputState>,
    pub agent_assignments: HashMap<String, String>,
    pub agent_model_input: Entity<InputState>,
    /// 最近一次 OAuth flow_id：provider_name -> flow_id。
    pub oauth_flows: HashMap<String, String>,
}

/// MCP 与 Skill 管理页面独立状态实体。
pub struct McpSkillsState {
    pub editing_mcp: Option<(String, i64)>,
    pub mcp_name_input: Entity<InputState>,
    pub mcp_editor: Entity<TextareaState>,
    pub skill_query: Entity<InputState>,
    /// 正在编辑的 Skill：`(skill_id, expected_version, file_path)`。
    pub editing_skill: Option<(String, i64, String)>,
    /// Skill 弹窗是否处于只读全文浏览模式（`false` 为编辑模式）。
    pub skill_preview_mode: bool,
    /// Skill 列表视图模式：`true` 为 3 列卡片网格，`false` 为单列列表。
    pub skill_grid_mode: bool,
    pub skill_editor: Entity<TextareaState>,
}

/// 代理池与浏览器账号页面独立状态实体。
pub struct NetworkState {
    pub proxy_sub_name: Entity<InputState>,
    pub proxy_sub_url: Entity<InputState>,
    pub proxy_import_input: Entity<InputState>,
    pub proxy_version: i64,
    pub bacc_key_input: Entity<InputState>,
    pub bacc_name_input: Entity<InputState>,
    pub bacc_origin_input: Entity<InputState>,
    pub bacc_version: i64,
}

/// 任务工作区交互表单与报告独立状态实体（保留 SSE 事件缓冲在 `AppView` 热路径上）。
pub struct WorkspaceState {
    pub rename_input: Entity<InputState>,
    pub session_model_input: Entity<InputState>,
    pub report: Option<SharedString>,
    pub question_reply_input: Entity<InputState>,
    /// 多选提问已勾选的选项下标：question_id -> 下标集合。
    pub question_choices: HashMap<String, Vec<i64>>,
    pub side_actor_input: Entity<InputState>,
    pub side_mission_input: Entity<InputState>,
}

/// 新建任务弹窗独立状态实体。
pub struct NewTaskState {
    pub open: bool,
    pub mode: String,
    pub title: Entity<InputState>,
    pub target: Entity<InputState>,
    pub mission: Entity<InputState>,
    pub project_id: Entity<InputState>,
    pub model: Entity<InputState>,
    pub excluded: Entity<InputState>,
    pub no_llm: bool,
    pub generate_wp: bool,
    pub error: Option<SharedString>,
    pub creating: bool,
}

/// 项目快捷创建表单独立状态实体。
pub struct ProjectsState {
    pub name: Entity<InputState>,
    pub desc: Entity<InputState>,
}

/// 经验列表加载/检索共用单调序号，防止慢响应覆盖新结果。
pub(super) static EXPERIENCE_SEQ: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// 任务工作区快照摘要（`GET /api/sessions/{id}`）。
#[derive(Default)]
pub struct WorkspaceSummary {
    pub findings: usize,
    pub vulnerabilities: usize,
    pub flags: usize,
    pub task_rows: Rc<Vec<Row>>,
    pub finding_rows: Rc<Vec<Row>>,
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
    pub task_filter_input: Entity<InputState>,
    pub task_mode_filter: String,
    pub quick_switch_open: bool,
    pub quick_switch_input: Entity<InputState>,
    pub pages: HashMap<Section, PageState>,
    /// 仪表盘 / 设置的键值数据。
    pub metrics: Vec<(String, String)>,

    /// 新建任务弹窗独立状态实体。
    pub new_task: Entity<NewTaskState>,
    /// 项目快捷创建表单独立状态实体。
    pub projects: Entity<ProjectsState>,
    /// 模型、供应商、命名链与智能体指派独立状态实体。
    pub models: Entity<ModelsState>,
    /// MCP 与 Skill 管理页面独立状态实体。
    pub mcp_skills: Entity<McpSkillsState>,
    /// 代理池与浏览器账号页面独立状态实体。
    pub network: Entity<NetworkState>,
    /// 经验提炼页面独立状态实体。
    pub experience: Entity<ExperienceState>,
    /// 任务工作区表单与报告独立状态实体。
    pub workspace_state: Entity<WorkspaceState>,
    /// 资产收集与情报配置页面独立状态实体。
    pub assets: Entity<AssetsState>,
    /// 流量浏览器页面独立状态实体。
    pub traffic: Entity<TrafficState>,
    /// 设置页面独立状态实体。
    pub settings_page: Entity<SettingsState>,
    /// 独立 `impl Render` 的页面子视图实体（页内状态变更仅触发局部重绘）。
    pub traffic_view: Entity<crate::views::TrafficPageView>,
    pub experience_view: Entity<crate::views::ExperiencePageView>,
    pub settings_view: Entity<crate::views::SettingsPageView>,
    pub assets_view: Entity<crate::views::AssetsPageView>,
    pub mcp_view: Entity<crate::views::McpPageView>,
    pub skills_view: Entity<crate::views::SkillsPageView>,

    // 任务工作区
    pub selected: Option<String>,
    pub workspace_tab: WorkspaceTab,
    pub workspace: WorkspaceSummary,
    pub workspace_tabs: HashMap<WorkspaceTab, PageState>,
    pub events: Vec<EventRow>,
    pub event_sizes: Rc<Vec<Size<Pixels>>>,
    pub events_scroll: VirtualListScrollHandle,
    pub stream_status: SharedString,
    stream_task: Option<Task<()>>,
    _poll_task: Option<Task<()>>,
    pub composer: Entity<InputState>,

    // 启动 / 登录 / 远程后端连接
    pub boot_started: Instant,
    pub boot_elapsed: Option<Duration>,
    pub remote_url: Entity<InputState>,
    pub username: Entity<InputState>,
    pub password: Entity<InputState>,
    pub login_error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

/// 单行输入框快捷构造。
fn new_input(
    window: &mut Window,
    cx: &mut Context<AppView>,
    placeholder: &'static str,
) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}

/// 掩码输入框快捷构造（密码 / API Key / Secret）。
fn new_masked_input(
    window: &mut Window,
    cx: &mut Context<AppView>,
    placeholder: &'static str,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .masked(true)
    })
}

/// 带初始值的单行输入框快捷构造。
fn new_input_with_value(
    window: &mut Window,
    cx: &mut Context<AppView>,
    placeholder: &'static str,
    value: &'static str,
) -> Entity<InputState> {
    cx.new(|cx| {
        let mut state = InputState::new(window, cx).placeholder(placeholder);
        state.set_value(value, window, cx);
        state
    })
}

/// 多行文本编辑框快捷构造。
fn new_textarea(
    window: &mut Window,
    cx: &mut Context<AppView>,
    placeholder: &'static str,
) -> Entity<TextareaState> {
    cx.new(|cx| TextareaState::new(window, cx).placeholder(placeholder))
}

/// 登录与远程连接输入实体。
struct AuthInputs {
    remote_url: Entity<InputState>,
    username: Entity<InputState>,
    password: Entity<InputState>,
}

impl AuthInputs {
    fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        Self {
            remote_url: new_input(window, cx, "远程后端地址，如 http://127.0.0.1:8010"),
            username: new_input(window, cx, "管理员用户名"),
            password: new_masked_input(window, cx, "密码"),
        }
    }
}

/// 新建任务弹窗输入实体。
struct NewTaskInputs {
    title: Entity<InputState>,
    target: Entity<InputState>,
    mission: Entity<InputState>,
    project_id: Entity<InputState>,
    model: Entity<InputState>,
    excluded: Entity<InputState>,
}

impl NewTaskInputs {
    fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        Self {
            title: new_input(window, cx, "任务标题（可选）"),
            target: new_input(window, cx, "目标 URL / IP / 题面地址"),
            mission: new_input(window, cx, "任务目标、规则或说明"),
            project_id: new_input(window, cx, "归属项目 ID（可选）"),
            model: new_input(window, cx, "首选模型 key（可选）"),
            excluded: new_input(window, cx, "排除资产，逗号分隔（可选）"),
        }
    }
}

/// 任务工作区与会话操作输入实体。
struct WorkspaceInputs {
    composer: Entity<InputState>,
    question_reply_input: Entity<InputState>,
    side_actor_input: Entity<InputState>,
    side_mission_input: Entity<InputState>,
    rename_input: Entity<InputState>,
    session_model_input: Entity<InputState>,
}

impl WorkspaceInputs {
    fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        Self {
            composer: new_input(window, cx, "给灵枢发消息，Enter 发送"),
            question_reply_input: new_input(window, cx, "自由文本答复或补充说明…"),
            side_actor_input: new_input(window, cx, "子 Agent 角色（如 web）"),
            side_mission_input: new_input(window, cx, "旁路任务说明"),
            rename_input: new_input(window, cx, "新会话标题"),
            session_model_input: new_input(window, cx, "会话首选模型（空=跟随默认）"),
        }
    }
}

/// 项目、模型、MCP、代理、账号与技能配置输入实体。
struct ResourceInputs {
    project_name: Entity<InputState>,
    project_desc: Entity<InputState>,
    provider_name: Entity<InputState>,
    provider_base_url: Entity<InputState>,
    provider_api_key: Entity<InputState>,
    new_model_provider: Entity<InputState>,
    new_model_id: Entity<InputState>,
    naming_input: Entity<InputState>,
    mcp_name_input: Entity<InputState>,
    mcp_editor: Entity<TextareaState>,
    proxy_sub_name: Entity<InputState>,
    proxy_sub_url: Entity<InputState>,
    proxy_import_input: Entity<InputState>,
    bacc_key_input: Entity<InputState>,
    bacc_name_input: Entity<InputState>,
    bacc_origin_input: Entity<InputState>,
    agent_model_input: Entity<InputState>,
    skill_query: Entity<InputState>,
    skill_editor: Entity<TextareaState>,
}

impl ResourceInputs {
    fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        Self {
            project_name: new_input(window, cx, "项目名称"),
            project_desc: new_input(window, cx, "项目说明（可选）"),
            provider_name: new_input(window, cx, "供应商名称"),
            provider_base_url: new_input(window, cx, "Base URL（如 https://api.openai.com/v1）"),
            provider_api_key: new_masked_input(window, cx, "API Key（可选，留空不修改）"),
            new_model_provider: new_input(window, cx, "所属供应商名称"),
            new_model_id: new_input(window, cx, "模型 ID（如 gpt-4o）"),
            naming_input: new_input(window, cx, "命名链模型 key，逗号分隔（空=跟随默认）"),
            mcp_name_input: new_input(window, cx, "MCP 服务名称（如 my-mcp）"),
            mcp_editor: new_textarea(window, cx, "MCP 配置 JSON 对象"),
            proxy_sub_name: new_input(window, cx, "订阅名称"),
            proxy_sub_url: new_input(window, cx, "订阅链接（http/https）"),
            proxy_import_input: new_input(window, cx, "直接导入节点文本（URI 逗号/空格分隔）"),
            bacc_key_input: new_input(window, cx, "账号标识（字母/数字/_/-）"),
            bacc_name_input: new_input(window, cx, "显示名称（如 测试管理员）"),
            bacc_origin_input: new_input(window, cx, "网站地址（如 https://example.com）"),
            agent_model_input: new_input(window, cx, "输入要指派的模型 ID（留空后点清除）"),
            skill_query: new_input(window, cx, "搜索 Skill 名称或关键词，Enter 查询"),
            skill_editor: new_textarea(window, cx, "Skill 文件内容"),
        }
    }
}

/// 资产、情报、经验、流量与调试工具输入实体。
struct OpsInputs {
    asset_project_input: Entity<InputState>,
    asset_targets_input: Entity<InputState>,
    intel_provider_input: Entity<InputState>,
    intel_secret_input: Entity<InputState>,
    merge_restore_input: Entity<InputState>,
    experience_search_input: Entity<InputState>,
    traffic_session_input: Entity<InputState>,
    traffic_query_input: Entity<InputState>,
    api_method_input: Entity<InputState>,
    api_path_input: Entity<InputState>,
    api_body_input: Entity<InputState>,
    storage_session_input: Entity<InputState>,
}

impl OpsInputs {
    fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        Self {
            asset_project_input: new_input(window, cx, "输入项目 ID 查询资产收集任务"),
            asset_targets_input: new_input(window, cx, "目标域名/IP，逗号分隔"),
            intel_provider_input: new_input(
                window,
                cx,
                "Provider（hunter/quake/zoomeye/aiqicha/qichacha）",
            ),
            intel_secret_input: new_masked_input(window, cx, "API Key 或 Cookie"),
            merge_restore_input: new_input(window, cx, "已合并记录 ID（撤销用）"),
            experience_search_input: new_input(window, cx, "FTS5 检索经验（中英文关键词）"),
            traffic_session_input: new_input(window, cx, "会话 ID"),
            traffic_query_input: new_input(window, cx, "筛选 URL / 方法 / 关键词"),
            api_method_input: new_input_with_value(window, cx, "GET/POST", "GET"),
            api_path_input: new_input_with_value(window, cx, "/api/health", "/api/health"),
            api_body_input: new_input(window, cx, "请求体 JSON（可选）"),
            storage_session_input: new_input(window, cx, "输入会话 ID 检查/清理存储"),
        }
    }
}

/// 统一注册所有输入框回车事件订阅。
fn register_input_subscriptions(
    window: &mut Window,
    cx: &mut Context<AppView>,
    auth: &AuthInputs,
    workspace: &WorkspaceInputs,
    resources: &ResourceInputs,
    ops: &OpsInputs,
) -> Vec<Subscription> {
    let submit = cx.subscribe_in(&workspace.composer, window, |this, _, event, window, cx| {
        if matches!(event, InputEvent::PressEnter { .. }) {
            this.send_message(window, cx);
        }
    });
    let skill_submit = cx.subscribe_in(&resources.skill_query, window, |this, _, event, _, cx| {
        if matches!(event, InputEvent::PressEnter { .. }) {
            this.load_skills(cx);
        }
    });
    let password_submit = cx.subscribe_in(&auth.password, window, |this, _, event, _, cx| {
        if matches!(event, InputEvent::PressEnter { .. }) && matches!(this.phase, Phase::Login) {
            this.login(cx);
        }
    });
    let exp_submit = cx.subscribe_in(
        &ops.experience_search_input,
        window,
        |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.search_experience(cx);
            }
        },
    );
    let traffic_q_submit =
        cx.subscribe_in(&ops.traffic_query_input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.load_session_traffic(cx);
            }
        });
    let traffic_s_submit = cx.subscribe_in(
        &ops.traffic_session_input,
        window,
        |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.load_session_traffic(cx);
            }
        },
    );
    let asset_p_submit =
        cx.subscribe_in(&ops.asset_project_input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.load_asset_campaigns(cx);
            }
        });
    vec![
        submit,
        skill_submit,
        password_submit,
        exp_submit,
        traffic_q_submit,
        traffic_s_submit,
        asset_p_submit,
    ]
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let auth = AuthInputs::new(window, cx);
        let new_task = NewTaskInputs::new(window, cx);
        let workspace = WorkspaceInputs::new(window, cx);
        let resources = ResourceInputs::new(window, cx);
        let ops = OpsInputs::new(window, cx);
        let task_filter_input = new_input(window, cx, "按任务标题、目标或会话 ID 筛选…");
        let quick_switch_input = new_input(window, cx, "输入页面名称或任务关键词，Enter 跳转…");
        let mut subscriptions =
            register_input_subscriptions(window, cx, &auth, &workspace, &resources, &ops);
        subscriptions.push(
            cx.subscribe_in(&task_filter_input, window, |_, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        );
        subscriptions.push(cx.subscribe_in(
            &quick_switch_input,
            window,
            |this, _, event, _, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.jump_quick_switch_first(cx),
                _ => {}
            },
        ));
        let experience = cx.new(|_| ExperienceState {
            grid_mode: false,
            viewing: None,
            merge_preview_token: None,
            merge_preview_text: None,
            merge_candidates_ids: Vec::new(),
            merge_candidate_groups: 0,
            merge_restore_input: ops.merge_restore_input,
            search_input: ops.experience_search_input,
        });
        let assets = cx.new(|_| AssetsState {
            project_input: ops.asset_project_input,
            targets_input: ops.asset_targets_input,
            campaigns: Vec::new(),
            campaign_detail: None,
            intel_provider_input: ops.intel_provider_input,
            intel_secret_input: ops.intel_secret_input,
        });
        let traffic = cx.new(|_| TrafficState {
            session_input: ops.traffic_session_input,
            query_input: ops.traffic_query_input,
            errors_only: false,
            hex_mode: false,
            records: Vec::new(),
            raw_records: Vec::new(),
            detail: None,
        });
        let settings_page = cx.new(|_| SettingsState {
            api_method_input: ops.api_method_input,
            api_path_input: ops.api_path_input,
            api_body_input: ops.api_body_input,
            api_response: None,
            storage_session_input: ops.storage_session_input,
            storage_result: None,
            update_status: "尚未检查更新".into(),
        });
        let models = cx.new(|_| ModelsState {
            provider_name: resources.provider_name,
            provider_base_url: resources.provider_base_url,
            provider_api_key: resources.provider_api_key,
            new_model_provider: resources.new_model_provider,
            new_model_id: resources.new_model_id,
            providers: Vec::new(),
            editing_provider: None,
            naming_chain: Vec::new(),
            naming_input: resources.naming_input,
            agent_assignments: HashMap::new(),
            agent_model_input: resources.agent_model_input,
            oauth_flows: HashMap::new(),
        });
        let mcp_skills = cx.new(|_| McpSkillsState {
            editing_mcp: None,
            mcp_name_input: resources.mcp_name_input,
            mcp_editor: resources.mcp_editor,
            skill_query: resources.skill_query,
            editing_skill: None,
            skill_preview_mode: false,
            skill_grid_mode: true,
            skill_editor: resources.skill_editor,
        });
        let network = cx.new(|_| NetworkState {
            proxy_sub_name: resources.proxy_sub_name,
            proxy_sub_url: resources.proxy_sub_url,
            proxy_import_input: resources.proxy_import_input,
            proxy_version: 0,
            bacc_key_input: resources.bacc_key_input,
            bacc_name_input: resources.bacc_name_input,
            bacc_origin_input: resources.bacc_origin_input,
            bacc_version: 0,
        });
        let workspace_state = cx.new(|_| WorkspaceState {
            rename_input: workspace.rename_input,
            session_model_input: workspace.session_model_input,
            report: None,
            question_reply_input: workspace.question_reply_input,
            question_choices: HashMap::new(),
            side_actor_input: workspace.side_actor_input,
            side_mission_input: workspace.side_mission_input,
        });
        let new_task_state = cx.new(|_| NewTaskState {
            open: false,
            mode: "src".to_owned(),
            title: new_task.title,
            target: new_task.target,
            mission: new_task.mission,
            project_id: new_task.project_id,
            model: new_task.model,
            excluded: new_task.excluded,
            no_llm: false,
            generate_wp: false,
            error: None,
            creating: false,
        });
        let projects = cx.new(|_| ProjectsState {
            name: resources.project_name,
            desc: resources.project_desc,
        });
        let weak_app = cx.entity().downgrade();
        let traffic_view =
            cx.new(|cx| crate::views::TrafficPageView::new(weak_app.clone(), traffic.clone(), cx));
        let experience_view = cx.new(|cx| {
            crate::views::ExperiencePageView::new(weak_app.clone(), experience.clone(), cx)
        });
        let settings_view = cx.new(|cx| {
            crate::views::SettingsPageView::new(weak_app.clone(), settings_page.clone(), cx)
        });
        let assets_view =
            cx.new(|cx| crate::views::AssetsPageView::new(weak_app.clone(), assets.clone(), cx));
        let mcp_view =
            cx.new(|cx| crate::views::McpPageView::new(weak_app.clone(), mcp_skills.clone(), cx));
        let skills_view = cx
            .new(|cx| crate::views::SkillsPageView::new(weak_app.clone(), mcp_skills.clone(), cx));
        let mut view = Self {
            phase: Phase::Booting("正在确认运行环境…".into()),
            client: None,
            section: Section::Tasks,
            dark: false,
            status: SidebarStatus::default(),
            toast: None,
            toast_seq: 0,
            sessions: Vec::new(),
            task_filter_input,
            task_mode_filter: String::new(),
            quick_switch_open: false,
            quick_switch_input,
            pages: HashMap::new(),
            metrics: Vec::new(),
            new_task: new_task_state,
            projects,
            models,
            mcp_skills,
            network,
            experience,
            workspace_state,
            assets,
            traffic,
            settings_page,
            traffic_view,
            experience_view,
            settings_view,
            assets_view,
            mcp_view,
            skills_view,
            selected: None,
            workspace_tab: WorkspaceTab::Events,
            workspace: WorkspaceSummary::default(),
            workspace_tabs: HashMap::new(),
            events: Vec::new(),
            event_sizes: Rc::new(Vec::new()),
            events_scroll: VirtualListScrollHandle::new(),
            stream_status: SharedString::default(),
            stream_task: None,
            _poll_task: None,
            composer: workspace.composer,
            boot_started: Instant::now(),
            boot_elapsed: None,
            remote_url: auth.remote_url,
            username: auth.username,
            password: auth.password,
            login_error: None,
            _subscriptions: subscriptions,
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
        use std::sync::OnceLock;
        use std::sync::atomic::{AtomicU64, Ordering};

        static BOOT_SEQ: AtomicU64 = AtomicU64::new(0);
        static EMBEDDED_CLIENT: OnceLock<Client> = OnceLock::new();

        let seq = BOOT_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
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
                    // 进程内复用同一个内嵌后端实例，零 TCP 回环、零端口占用。
                    if let Some(client) = EMBEDDED_CLIENT.get() {
                        return Ok::<_, String>(client.clone());
                    }
                    let log = Arc::new(LogSink::open_in(&crate::paths::logs_dir()));
                    let client = match crate::embedded_server::start_in_process() {
                        Ok(client) => client,
                        Err(err) => {
                            log.append(&format!("内嵌后端启动失败：{err}"));
                            return Err(err);
                        }
                    };
                    let _ = EMBEDDED_CLIENT.set(client.clone());
                    log.append(&format!("内嵌后端已就绪：{}", client.base_url()));
                    Ok::<_, String>(client)
                })
                .await;
            this.update(cx, |view, cx| {
                // 丢弃过期连接结果，防止重连/切远程竞态覆盖当前状态。
                if BOOT_SEQ.load(Ordering::SeqCst) != seq {
                    return;
                }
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
                                        view.settings_view.update(cx, |_, cx| cx.notify());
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
        self.quick_switch_open = false;
        self.refresh(cx);
        self.notify_active_subview(cx);
        cx.notify();
    }

    pub fn notify_active_subview(&self, cx: &mut Context<Self>) {
        match self.section {
            Section::Traffic => self.traffic_view.update(cx, |_, cx| cx.notify()),
            Section::Experience => self.experience_view.update(cx, |_, cx| cx.notify()),
            Section::Settings => self.settings_view.update(cx, |_, cx| cx.notify()),
            Section::Assets => self.assets_view.update(cx, |_, cx| cx.notify()),
            Section::Mcp => self.mcp_view.update(cx, |_, cx| cx.notify()),
            Section::Skills => self.skills_view.update(cx, |_, cx| cx.notify()),
            _ => {}
        }
    }

    pub fn notify_all_subviews(&self, cx: &mut Context<Self>) {
        self.traffic_view.update(cx, |_, cx| cx.notify());
        self.experience_view.update(cx, |_, cx| cx.notify());
        self.settings_view.update(cx, |_, cx| cx.notify());
        self.assets_view.update(cx, |_, cx| cx.notify());
        self.mcp_view.update(cx, |_, cx| cx.notify());
        self.skills_view.update(cx, |_, cx| cx.notify());
    }

    /// 将文本复制到系统剪贴板并弹出轻提示。
    pub fn copy_to_clipboard(&mut self, label: &str, text: String, cx: &mut Context<Self>) {
        if text.trim().is_empty() {
            self.set_toast(format!("{label}为空，未复制"), cx);
            cx.notify();
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.set_toast(format!("已复制{label}到剪贴板"), cx);
        cx.notify();
    }

    pub fn set_task_mode_filter(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.task_mode_filter = mode.to_owned();
        cx.notify();
    }

    pub fn open_quick_switch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quick_switch_open = true;
        self.quick_switch_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    pub fn close_quick_switch(&mut self, cx: &mut Context<Self>) {
        if self.quick_switch_open {
            self.quick_switch_open = false;
            cx.notify();
        }
    }

    /// 在 `Ctrl+K` 快切面板中按回车直接跳转到首个匹配的页面或会话。
    pub fn jump_quick_switch_first(&mut self, cx: &mut Context<Self>) {
        let needle = self
            .quick_switch_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        if let Some(section) = Section::NAVIGABLE.into_iter().find(|s| {
            needle.is_empty()
                || s.title().to_lowercase().contains(&needle)
                || s.subtitle().to_lowercase().contains(&needle)
        }) {
            self.quick_switch_open = false;
            self.navigate(section, cx);
            return;
        }
        if let Some(session_id) = self
            .sessions
            .iter()
            .find(|s| {
                s.display_title().to_lowercase().contains(&needle)
                    || s.session_id.to_lowercase().contains(&needle)
                    || s.target.to_lowercase().contains(&needle)
            })
            .map(|s| s.session_id.clone())
        {
            self.quick_switch_open = false;
            self.open_session(session_id, cx);
        }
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

    pub fn close_active_modal(&mut self, cx: &mut Context<Self>) {
        let closed_quick = std::mem::take(&mut self.quick_switch_open);
        let closed_exp = self.experience.update(cx, |exp, cx| {
            let had = exp.viewing.take().is_some();
            if had {
                cx.notify();
            }
            had
        });
        let closed_ms = self.mcp_skills.update(cx, |ms, cx| {
            let had_skill = ms.editing_skill.take().is_some();
            let had_mcp = ms.editing_mcp.take().is_some();
            if had_skill || had_mcp {
                cx.notify();
            }
            had_skill || had_mcp
        });
        let closed_new_task = self.new_task.update(cx, |nt, cx| {
            let had = std::mem::take(&mut nt.open);
            if had {
                nt.error = None;
                cx.notify();
            }
            had
        });
        if closed_quick || closed_exp || closed_ms || closed_new_task {
            cx.notify();
        }
    }

    fn load_page(&mut self, section: Section, cx: &mut Context<Self>) {
        let (Some(client), Some(path)) = (self.client.clone(), section.endpoint()) else {
            return;
        };
        let exp_seq = (section == Section::Experience)
            .then(|| EXPERIENCE_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1);
        self.pages.entry(section).or_default().loading = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { client.get_value(path) })
                .await;
            this.update(cx, |view, cx| {
                if let Some(seq) = exp_seq
                    && EXPERIENCE_SEQ.load(std::sync::atomic::Ordering::SeqCst) != seq
                {
                    return;
                }
                let page = view.pages.entry(section).or_default();
                page.loading = false;
                match result {
                    Ok(value) => {
                        if section == Section::Proxies
                            && let Some(ver) = value.get("version").and_then(Value::as_i64)
                        {
                            view.network.update(cx, |n, _| n.proxy_version = ver);
                        }
                        if section == Section::Agents
                            && let Some(map) = value.get("assignments").and_then(Value::as_object)
                        {
                            let assignments: HashMap<String, String> = map
                                .iter()
                                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                                .collect();
                            view.models.update(cx, |m, cx| {
                                m.agent_assignments = assignments;
                                cx.notify();
                            });
                        }
                        page.rows = Rc::new(pages::rows_from(&value));
                        page.error = None;
                    }
                    Err(ApiError::Unauthorized) => view.phase = Phase::Login,
                    Err(err) => page.error = Some(err.to_string().into()),
                }
                match section {
                    Section::Traffic => view.traffic_view.update(cx, |_, cx| cx.notify()),
                    Section::Experience => view.experience_view.update(cx, |_, cx| cx.notify()),
                    Section::Assets => view.assets_view.update(cx, |_, cx| cx.notify()),
                    Section::Mcp => view.mcp_view.update(cx, |_, cx| cx.notify()),
                    Section::Skills => view.skills_view.update(cx, |_, cx| cx.notify()),
                    _ => {}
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
                view.settings_view.update(cx, |_, cx| cx.notify());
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
        self.notify_all_subviews(cx);
        cx.notify();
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
}

/// 将后端返回的 ID 净化为安全文件名，防止路径穿越或 Windows 非法字符。
pub(super) fn safe_export_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '.' || c == '_');
    if trimmed.is_empty() {
        "export".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn parse_workspace_summary(value: &Value) -> WorkspaceSummary {
    let array_len = |key: &str| value.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    let task_rows = Rc::new(value.get("tasks").map(pages::rows_from).unwrap_or_default());
    let finding_rows = Rc::new(
        value
            .get("findings")
            .map(pages::rows_from)
            .unwrap_or_default(),
    );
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
