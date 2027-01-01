// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 4 核心：Agent DAG 动态任务图与依赖调度引擎。
//!
//! 任务状态持久化到会话目录 `tasks.json`，供桌面端工作区实时读取。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DagNode {
    pub id: String,
    pub title: String,
    pub agent: String,
    #[serde(default)]
    pub deps: Vec<String>,
    pub status: NodeStatus,
    #[serde(default)]
    pub output: String,
}

#[derive(Debug, Error)]
pub enum DagError {
    #[error("节点 ID 重复：{0}")]
    DuplicateId(String),
    #[error("未知依赖节点：{node} -> {dep}")]
    UnknownDep { node: String, dep: String },
    #[error("任务图存在循环依赖")]
    CycleDetected,
    #[error("IO 错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("JSON 错误：{0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaskGraph {
    pub nodes: Vec<DagNode>,
}

impl TaskGraph {
    pub fn new(nodes: Vec<DagNode>) -> Result<Self, DagError> {
        let graph = Self { nodes };
        graph.validate()?;
        Ok(graph)
    }

    /// 校验节点唯一性、依赖存在性及无环性（Kahn 拓扑排序）。
    pub fn validate(&self) -> Result<(), DagError> {
        let mut ids = HashSet::new();
        for node in &self.nodes {
            if !ids.insert(node.id.as_str()) {
                return Err(DagError::DuplicateId(node.id.clone()));
            }
        }
        let mut indegree: HashMap<&str, usize> =
            self.nodes.iter().map(|n| (n.id.as_str(), 0usize)).collect();
        let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
        for node in &self.nodes {
            for dep in &node.deps {
                if !ids.contains(dep.as_str()) {
                    return Err(DagError::UnknownDep {
                        node: node.id.clone(),
                        dep: dep.clone(),
                    });
                }
                *indegree.entry(node.id.as_str()).or_insert(0) += 1;
                adj.entry(dep.as_str()).or_default().push(node.id.as_str());
            }
        }
        let mut queue: Vec<&str> = indegree
            .iter()
            .filter_map(|(&id, &deg)| (deg == 0).then_some(id))
            .collect();
        let mut visited = 0usize;
        while let Some(cur) = queue.pop() {
            visited += 1;
            if let Some(nexts) = adj.get(cur) {
                for &nxt in nexts {
                    if let Some(deg) = indegree.get_mut(nxt) {
                        *deg -= 1;
                        if *deg == 0 {
                            queue.push(nxt);
                        }
                    }
                }
            }
        }
        if visited != self.nodes.len() {
            return Err(DagError::CycleDetected);
        }
        Ok(())
    }

    /// 返回当前所有依赖已满足、可并行执行的 Pending 节点 ID。
    pub fn ready_nodes(&self) -> Vec<String> {
        let completed: HashSet<&str> = self
            .nodes
            .iter()
            .filter(|n| n.status == NodeStatus::Completed)
            .map(|n| n.id.as_str())
            .collect();
        self.nodes
            .iter()
            .filter(|n| n.status == NodeStatus::Pending)
            .filter(|n| n.deps.iter().all(|d| completed.contains(d.as_str())))
            .map(|n| n.id.clone())
            .collect()
    }

    /// 将所有上游依赖存在 `Failed` 或 `Skipped` 的 `Pending` 节点级联标记为 `Skipped`。
    /// 返回本次被阻塞跳过的节点 ID 列表（直至不动点收敛）。
    pub fn propagate_blocked(&mut self) -> Vec<String> {
        let mut skipped_ids = Vec::new();
        loop {
            let blocked: HashSet<String> = self
                .nodes
                .iter()
                .filter(|n| matches!(n.status, NodeStatus::Failed | NodeStatus::Skipped))
                .map(|n| n.id.clone())
                .collect();
            let to_skip: Vec<String> = self
                .nodes
                .iter()
                .filter(|n| n.status == NodeStatus::Pending)
                .filter(|n| n.deps.iter().any(|d| blocked.contains(d)))
                .map(|n| n.id.clone())
                .collect();
            if to_skip.is_empty() {
                break;
            }
            for id in to_skip {
                self.set_status(
                    &id,
                    NodeStatus::Skipped,
                    Some("上游依赖失败或已跳过，节点已阻塞跳过".to_owned()),
                );
                skipped_ids.push(id);
            }
        }
        skipped_ids
    }

    pub fn set_status(&mut self, id: &str, status: NodeStatus, output: Option<String>) -> bool {
        if let Some(node) = self.nodes.iter_mut().find(|n| n.id == id) {
            node.status = status;
            if let Some(text) = output {
                node.output = text;
            }
            true
        } else {
            false
        }
    }

    pub fn save_to_session(&self, session_dir: &Path) -> Result<(), DagError> {
        let path = session_dir.join("tasks.json");
        let text = serde_json::to_string_pretty(&self.nodes)?;
        crate::db::write_atomic(&path, text.as_bytes())?;
        Ok(())
    }

    pub fn load_from_session(session_dir: &Path) -> Result<Self, DagError> {
        let path = session_dir.join("tasks.json");
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        let nodes: Vec<DagNode> = serde_json::from_str(&text)?;
        Self::new(nodes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, deps: &[&str]) -> DagNode {
        DagNode {
            id: id.to_owned(),
            title: id.to_owned(),
            agent: "web".to_owned(),
            deps: deps.iter().map(|s| (*s).to_owned()).collect(),
            status: NodeStatus::Pending,
            output: String::new(),
        }
    }

    #[test]
    fn diamond_dag_schedules_in_topological_order() {
        let mut dag = TaskGraph::new(vec![
            node("recon", &[]),
            node("scan_a", &["recon"]),
            node("scan_b", &["recon"]),
            node("report", &["scan_a", "scan_b"]),
        ])
        .unwrap();

        assert_eq!(dag.ready_nodes(), vec!["recon"]);
        dag.set_status("recon", NodeStatus::Completed, Some("ok".to_owned()));
        let mut next = dag.ready_nodes();
        next.sort();
        assert_eq!(next, vec!["scan_a", "scan_b"]);

        dag.set_status("scan_a", NodeStatus::Completed, None);
        assert_eq!(dag.ready_nodes(), vec!["scan_b"]);
        dag.set_status("scan_b", NodeStatus::Completed, None);
        assert_eq!(dag.ready_nodes(), vec!["report"]);
    }

    #[test]
    fn rejects_cycle_and_unknown_dep() {
        assert!(matches!(
            TaskGraph::new(vec![node("a", &["b"]), node("b", &["a"])]),
            Err(DagError::CycleDetected)
        ));
        assert!(matches!(
            TaskGraph::new(vec![node("a", &["missing"])]),
            Err(DagError::UnknownDep { .. })
        ));
    }

    #[test]
    fn propagate_blocked_cascades_failed_and_skipped_deps() {
        let mut dag = TaskGraph::new(vec![
            node("recon", &[]),
            node("scan_a", &["recon"]),
            node("scan_b", &["recon"]),
            node("report", &["scan_a", "scan_b"]),
            node("final", &["report"]),
        ])
        .unwrap();

        dag.set_status("recon", NodeStatus::Completed, None);
        dag.set_status("scan_a", NodeStatus::Failed, Some("boom".to_owned()));

        let skipped = dag.propagate_blocked();
        assert_eq!(skipped, vec!["report", "final"]);
        assert_eq!(
            dag.nodes.iter().find(|n| n.id == "scan_b").unwrap().status,
            NodeStatus::Pending
        );
        assert_eq!(
            dag.nodes.iter().find(|n| n.id == "report").unwrap().status,
            NodeStatus::Skipped
        );
        assert_eq!(
            dag.nodes.iter().find(|n| n.id == "final").unwrap().status,
            NodeStatus::Skipped
        );
        assert_eq!(dag.ready_nodes(), vec!["scan_b"]);
    }
}
