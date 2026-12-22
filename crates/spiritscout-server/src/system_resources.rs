// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 原生系统资源采样（`GET /api/system/resources`），对齐 Python `system_resources.py`。

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{Json, extract::State};
use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, RefreshKind, System};

use crate::AppState;

#[derive(Debug, Clone)]
pub struct ResourceMonitor {
    inner: Arc<Mutex<System>>,
    pid: Pid,
}

impl Default for ResourceMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl ResourceMonitor {
    pub fn new() -> Self {
        let sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(sysinfo::CpuRefreshKind::everything())
                .with_memory(sysinfo::MemoryRefreshKind::everything())
                .with_processes(ProcessRefreshKind::nothing().with_memory().with_cpu()),
        );
        Self {
            inner: Arc::new(Mutex::new(sys)),
            pid: Pid::from_u32(std::process::id()),
        }
    }

    pub fn snapshot(&self) -> ResourceSnapshot {
        let mut sys = self.inner.lock().expect("resource monitor mutex poisoned");
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&[self.pid]),
            false,
            ProcessRefreshKind::nothing().with_memory().with_cpu(),
        );
        let sampled_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let total = sys.total_memory();
        let available = sys.available_memory().min(total);
        let used = total.saturating_sub(available);
        let mem_pct = if total > 0 {
            100.0 * (used as f64) / (total as f64)
        } else {
            0.0
        };
        let cpu_pct = sys.global_cpu_usage() as f64;
        let app_info = sys.process(self.pid).map(|p| ApplicationResources {
            cpu_percent: p.cpu_usage() as f64,
            memory_rss: p.memory(),
            process_count: 1,
            partial: false,
        });
        ResourceSnapshot {
            available: total > 0,
            sampled_at,
            system: SystemResources {
                cpu_percent: cpu_pct,
                memory_total: total,
                memory_used: used,
                memory_available: available,
                memory_percent: mem_pct,
            },
            application: app_info,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ResourceSnapshot {
    pub available: bool,
    pub sampled_at: f64,
    pub system: SystemResources,
    pub application: Option<ApplicationResources>,
}

#[derive(Debug, Serialize)]
pub struct SystemResources {
    pub cpu_percent: f64,
    pub memory_total: u64,
    pub memory_used: u64,
    pub memory_available: u64,
    pub memory_percent: f64,
}

#[derive(Debug, Serialize)]
pub struct ApplicationResources {
    pub cpu_percent: f64,
    pub memory_rss: u64,
    pub process_count: usize,
    pub partial: bool,
}

pub async fn get_system_resources(State(state): State<AppState>) -> Json<ResourceSnapshot> {
    Json(state.resources.snapshot())
}
