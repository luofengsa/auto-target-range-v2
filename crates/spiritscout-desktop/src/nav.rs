// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 导航模型，与 Kotlin `Section` / `NavGroup`（`model/Models.kt`）一一对应。
//! 页面标题与副标题沿用中文原文，接口路径沿用后端真实路由。

use gpui_kit::assets::IconName;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavGroup {
    Workspace,
    Capability,
    Connection,
    System,
}

impl NavGroup {
    pub const ALL: [NavGroup; 4] = [
        NavGroup::Workspace,
        NavGroup::Capability,
        NavGroup::Connection,
        NavGroup::System,
    ];

    pub fn title(self) -> &'static str {
        match self {
            NavGroup::Workspace => "工作空间",
            NavGroup::Capability => "智能体与能力",
            NavGroup::Connection => "连接与数据",
            NavGroup::System => "系统",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Tasks,
    Projects,
    Assets,
    Dashboard,
    Schedules,
    Agents,
    Models,
    Mcp,
    Skills,
    LocalTools,
    Experience,
    Intelligence,
    Proxies,
    BrowserAccounts,
    Traffic,
    Settings,
    /// 任务工作区：不在导航里，从任务列表点进去。
    Workspace,
}

impl Section {
    /// 出现在侧栏里的页面，按 Kotlin 版的顺序。
    pub const NAVIGABLE: [Section; 16] = [
        Section::Tasks,
        Section::Projects,
        Section::Assets,
        Section::Dashboard,
        Section::Schedules,
        Section::Agents,
        Section::Models,
        Section::Mcp,
        Section::Skills,
        Section::LocalTools,
        Section::Experience,
        Section::Intelligence,
        Section::Proxies,
        Section::BrowserAccounts,
        Section::Traffic,
        Section::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::Tasks => "任务",
            Section::Projects => "项目",
            Section::Assets => "资产收集",
            Section::Dashboard => "仪表盘",
            Section::Schedules => "自动任务",
            Section::Agents => "编队",
            Section::Models => "模型",
            Section::Mcp => "MCP 管理",
            Section::Skills => "Skill 管理",
            Section::LocalTools => "本地工具",
            Section::Experience => "经验提炼",
            Section::Intelligence => "资产情报",
            Section::Proxies => "代理池",
            Section::BrowserAccounts => "浏览器账号",
            Section::Traffic => "流量",
            Section::Settings => "设置",
            Section::Workspace => "任务工作区",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Section::Tasks => "创建任务、跟踪执行与继续对话",
            Section::Projects => "按项目组织资产、漏洞和会话",
            Section::Assets => "入口、域名、应用与观测范围",
            Section::Dashboard => "执行、费用、缓存和系统态势",
            Section::Schedules => "定时触发和周期运行",
            Section::Agents => "专项智能体职责、工具与状态",
            Section::Models => "供应商、模型能力和路由",
            Section::Mcp => "本地与远程工具接入",
            Section::Skills => "知识技能目录和适用条件",
            Section::LocalTools => "暂存、扫描和隔离运行",
            Section::Experience => "沉淀可复用的测试经验",
            Section::Intelligence => "空间测绘与企业归属 Provider",
            Section::Proxies => "节点、线路和出口计划",
            Section::BrowserAccounts => "会话隔离与账号绑定",
            Section::Traffic => "HTTP、DNS、TCP 和会话代理记录",
            Section::Settings => "系统资源、后端状态和本地路径",
            Section::Workspace => "与灵枢对话并查看执行状态",
        }
    }

    pub fn group(self) -> Option<NavGroup> {
        match self {
            Section::Tasks
            | Section::Projects
            | Section::Assets
            | Section::Dashboard
            | Section::Schedules => Some(NavGroup::Workspace),
            Section::Agents
            | Section::Models
            | Section::Mcp
            | Section::Skills
            | Section::LocalTools
            | Section::Experience => Some(NavGroup::Capability),
            Section::Intelligence
            | Section::Proxies
            | Section::BrowserAccounts
            | Section::Traffic => Some(NavGroup::Connection),
            Section::Settings => Some(NavGroup::System),
            Section::Workspace => None,
        }
    }

    /// 页面的主列表接口；仪表盘、设置没有单一列表接口。
    pub fn endpoint(self) -> Option<&'static str> {
        match self {
            Section::Tasks => Some("/api/sessions"),
            Section::Projects => Some("/api/projects"),
            Section::Assets => Some("/api/assets"),
            Section::Schedules => Some("/api/schedules"),
            Section::Agents => Some("/api/agents"),
            Section::Models => Some("/api/models"),
            Section::Mcp => Some("/api/resources/mcp"),
            Section::Skills => Some("/api/resources/skills"),
            Section::LocalTools => Some("/api/local-tools"),
            Section::Experience => Some("/api/experience"),
            Section::Intelligence => Some("/api/resources/assets/providers"),
            Section::Proxies => Some("/api/proxies"),
            Section::BrowserAccounts => Some("/api/browser-accounts"),
            Section::Traffic => Some("/api/traffic"),
            Section::Dashboard | Section::Settings | Section::Workspace => None,
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Section::Tasks => IconName::ListTodo,
            Section::Projects => IconName::FolderKanban,
            Section::Assets => IconName::Globe,
            Section::Dashboard => IconName::LayoutDashboard,
            Section::Schedules => IconName::CalendarClock,
            Section::Agents => IconName::Users,
            Section::Models => IconName::Bot,
            Section::Mcp => IconName::Network,
            Section::Skills => IconName::BookOpen,
            Section::LocalTools => IconName::SquareTerminal,
            Section::Experience => IconName::Lightbulb,
            Section::Intelligence => IconName::Radar,
            Section::Proxies => IconName::Route,
            Section::BrowserAccounts => IconName::UserCog,
            Section::Traffic => IconName::ArrowLeftRight,
            Section::Settings => IconName::Settings,
            Section::Workspace => IconName::GitBranch,
        }
    }

    /// 是否出现在侧栏。
    #[cfg(test)]
    pub fn is_navigation(self) -> bool {
        self.group().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn navigable_sections_are_exactly_the_grouped_ones() {
        assert_eq!(Section::NAVIGABLE.len(), 16);
        assert!(Section::NAVIGABLE.iter().all(|s| s.is_navigation()));
        assert!(!Section::Workspace.is_navigation());
    }

    #[test]
    fn titles_are_unique_and_nonempty() {
        let titles: HashSet<_> = Section::NAVIGABLE.iter().map(|s| s.title()).collect();
        assert_eq!(titles.len(), Section::NAVIGABLE.len());
        assert!(titles.iter().all(|t| !t.is_empty()));
    }

    #[test]
    fn every_group_has_at_least_one_page_in_kotlin_order() {
        let by_group = |g| {
            Section::NAVIGABLE
                .iter()
                .filter(|s| s.group() == Some(g))
                .count()
        };
        assert_eq!(by_group(NavGroup::Workspace), 5);
        assert_eq!(by_group(NavGroup::Capability), 6);
        assert_eq!(by_group(NavGroup::Connection), 4);
        assert_eq!(by_group(NavGroup::System), 1);
        // 同一分组在 NAVIGABLE 中必须连续，侧栏才能按组渲染
        let mut seen = Vec::new();
        for s in Section::NAVIGABLE {
            let g = s.group().unwrap();
            if seen.last() != Some(&g) {
                assert!(!seen.contains(&g), "{g:?} 不连续");
                seen.push(g);
            }
        }
    }

    #[test]
    fn endpoints_are_real_api_paths() {
        for s in Section::NAVIGABLE {
            if let Some(path) = s.endpoint() {
                assert!(path.starts_with("/api/"), "{s:?}");
            }
        }
        assert_eq!(Section::Tasks.endpoint(), Some("/api/sessions"));
    }
}
