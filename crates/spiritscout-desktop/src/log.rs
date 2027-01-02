// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 桌面端日志：统一落盘到 `resources/logs/desktop-YYYY-MM-DD.log`。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct LogSink {
    dir: Option<PathBuf>,
}

impl LogSink {
    pub fn open_in(dir: &Path) -> Self {
        let dir = std::fs::create_dir_all(dir)
            .ok()
            .map(|()| dir.to_path_buf());
        Self { dir }
    }

    pub fn append(&self, message: &str) {
        let line = format!("[{}] {message}\n", clock_utc());
        if let Some(dir) = &self.dir {
            let path = dir.join(format!("desktop-{}.log", today_utc()));
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
                let _ = file.write_all(line.as_bytes());
            }
        }
    }
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn today_utc() -> String {
    let days = (unix_secs() / 86_400) as i64;
    // Howard Hinnant civil-from-days 算法（UTC）。
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
}

fn clock_utc() -> String {
    let secs = unix_secs() % 86_400;
    format!(
        "{:02}:{:02}:{:02}Z",
        secs / 3_600,
        (secs % 3_600) / 60,
        secs % 60
    )
}
