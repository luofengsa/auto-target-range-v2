// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 3 本地工具进程执行器：支持超时强杀、输出截断（防上下文污染）与工作目录限定。

use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

const DEFAULT_MAX_OUTPUT_BYTES: usize = 20_000;
const PIPE_DRAIN_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Serialize)]
pub struct ExecResult {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

/// 在指定工作目录运行外部命令，带超时回收与输出长度截断。
pub async fn run_command(
    program: &str,
    args: &[String],
    cwd: Option<&Path>,
    timeout: Duration,
    max_output_bytes: usize,
) -> Result<ExecResult, std::io::Error> {
    let limit = if max_output_bytes == 0 {
        DEFAULT_MAX_OUTPUT_BYTES
    } else {
        max_output_bytes
    };
    let start = Instant::now();
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn()?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let cap = limit.saturating_add(1);
    let mut read_stdout = tokio::spawn(async move { read_bounded(stdout_pipe.take(), cap).await });
    let mut read_stderr = tokio::spawn(async move { read_bounded(stderr_pipe.take(), cap).await });

    let (status, timed_out) = match tokio::time::timeout(timeout, child.wait()).await {
        Ok(res) => (res.ok(), false),
        Err(_) => {
            let _ = child.kill().await;
            let _ = tokio::time::timeout(PIPE_DRAIN_TIMEOUT, child.wait()).await;
            (None, true)
        }
    };

    let raw_out = match tokio::time::timeout(PIPE_DRAIN_TIMEOUT, &mut read_stdout).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(_)) => Vec::new(),
        Err(_) => {
            read_stdout.abort();
            Vec::new()
        }
    };
    let raw_err = match tokio::time::timeout(PIPE_DRAIN_TIMEOUT, &mut read_stderr).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(_)) => Vec::new(),
        Err(_) => {
            read_stderr.abort();
            Vec::new()
        }
    };
    let (stdout, out_trunc) = truncate_utf8(&raw_out, limit);
    let (stderr, err_trunc) = truncate_utf8(&raw_err, limit);

    Ok(ExecResult {
        exit_code: status.and_then(|s| s.code()),
        timed_out,
        duration_ms: start.elapsed().as_millis() as u64,
        stdout,
        stderr,
        truncated: out_trunc || err_trunc,
    })
}

async fn read_bounded<R: tokio::io::AsyncRead + Unpin>(pipe: Option<R>, cap: usize) -> Vec<u8> {
    let Some(mut pipe) = pipe else {
        return Vec::new();
    };
    let mut kept = Vec::with_capacity(cap.min(64 * 1024));
    let mut scratch = [0u8; 8192];
    while let Ok(n) = pipe.read(&mut scratch).await {
        if n == 0 {
            break;
        }
        if kept.len() < cap {
            let take = (cap - kept.len()).min(n);
            kept.extend_from_slice(&scratch[..take]);
        }
    }
    kept
}

fn truncate_utf8(bytes: &[u8], limit: usize) -> (String, bool) {
    if bytes.len() <= limit {
        return (String::from_utf8_lossy(bytes).into_owned(), false);
    }
    let mut end = limit;
    while end > 0 && (bytes[end] & 0b1100_0000) == 0b1000_0000 {
        end -= 1;
    }
    (String::from_utf8_lossy(&bytes[..end]).into_owned(), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn runs_command_and_captures_output() {
        let args = if cfg!(windows) {
            vec!["/C".to_owned(), "echo spiritscout-ok".to_owned()]
        } else {
            vec!["-c".to_owned(), "echo spiritscout-ok".to_owned()]
        };
        let prog = if cfg!(windows) { "cmd" } else { "sh" };
        let res = run_command(prog, &args, None, Duration::from_secs(5), 4096)
            .await
            .unwrap();
        assert!(!res.timed_out);
        assert_eq!(res.exit_code, Some(0));
        assert!(res.stdout.contains("spiritscout-ok"));
    }
}
