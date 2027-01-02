# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0
#
# SpiritScout 纯离线评测基线脚本（Windows PowerShell 5.1 兼容，零外部网络与付费端点依赖）。

[CmdletBinding()]
param(
    [string]$OutPath = "benchmarks/results/latest.json"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Push-Location $repoRoot
try {
    $outFull = Join-Path $repoRoot $OutPath
    $outDir = Split-Path -Parent $outFull
    if (-not (Test-Path $outDir)) {
        New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    }

    $commit = (git rev-parse --short HEAD).Trim()
    $branch = (git rev-parse --abbrev-ref HEAD).Trim()
    $timestamp = [DateTime]::UtcNow.ToString("o")

    Write-Host "[1/2] 运行离线基准测试 (benchmark_baseline)..." -ForegroundColor Cyan
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $benchOutput = & cargo test -p spiritscout-server --test benchmark_baseline --locked -- --nocapture --test-threads=1 2>&1 | ForEach-Object { $_.ToString() }
    $benchExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($benchExit -ne 0) {
        $benchOutput | ForEach-Object { Write-Host $_ }
        throw "benchmark_baseline 运行失败（exit=$benchExit）"
    }
    $benchLine = $benchOutput | Where-Object { $_ -match '\[BENCH\]\s+(\{.*\})' } | Select-Object -Last 1
    $benchMetrics = $null
    if ($benchLine -and $benchLine -match '\[BENCH\]\s+(\{.*\})') {
        $benchMetrics = $Matches[1] | ConvertFrom-Json
    }

    Write-Host "[2/2] 运行桌面端 probe 零端口启动计时..." -ForegroundColor Cyan
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $probeOutput = & cargo run -p spiritscout-desktop --bin probe --locked 2>&1 | ForEach-Object { $_.ToString() }
    $probeExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    $sw.Stop()
    if ($probeExit -ne 0) {
        $probeOutput | ForEach-Object { Write-Host $_ }
        throw "probe 运行失败（exit=$probeExit）"
    }
    $probeMs = [Math]::Round($sw.Elapsed.TotalMilliseconds, 1)

    $result = [ordered]@{
        timestamp = $timestamp
        branch    = $branch
        commit    = $commit
        probe_cmd_ms = $probeMs
        metrics   = $benchMetrics
    }

    $result | ConvertTo-Json -Depth 6 | Set-Content -Path $outFull -Encoding UTF8
    Write-Host "基线结果已写入: $outFull" -ForegroundColor Green
    $result | ConvertTo-Json -Depth 6
} finally {
    Pop-Location
}
