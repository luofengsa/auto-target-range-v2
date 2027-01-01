# 一体化真窗冒烟：启动 Rust 桌面端（内嵌 spiritscout-server）→ 等内嵌后端就绪 → 实测核心原生 API 联通 → 检查窗口与零 Python 子进程 → 关闭回收。
param(
    [int]$WaitSeconds = 30,
    [string]$ExePath = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $ExePath) {
    $releaseExe = Join-Path $root 'target\release\spiritscout-desktop.exe'
    $debugExe = Join-Path $root 'target\debug\spiritscout-desktop.exe'
    $ExePath = if (Test-Path $releaseExe) { $releaseExe } else { $debugExe }
}
if (-not (Test-Path $ExePath)) { throw "未找到 $ExePath，请先构建 spiritscout-desktop" }

$exeDir = Split-Path -Parent $ExePath
$resDir = if ($env:SPIRITSCOUT_RUST_RESOURCES) {
    $env:SPIRITSCOUT_RUST_RESOURCES
} elseif (Test-Path -LiteralPath (Join-Path $exeDir 'resources')) {
    Join-Path $exeDir 'resources'
} else {
    Join-Path $root 'resources'
}
$logDir = Join-Path $resDir 'logs'
$logFile = Join-Path $logDir ("desktop-{0}.log" -f (Get-Date).ToUniversalTime().ToString('yyyy-MM-dd'))
$offset = if (Test-Path $logFile) { (Get-Item $logFile).Length } else { 0 }

$sw = [Diagnostics.Stopwatch]::StartNew()
$proc = Start-Process -FilePath $ExePath -WorkingDirectory $root -PassThru
$port = $null; $ready = $false
while ($sw.Elapsed.TotalSeconds -lt $WaitSeconds) {
    if ($proc.HasExited) { throw "桌面进程提前退出 exit=$($proc.ExitCode)" }
    if (Test-Path $logFile) {
        $fs = [IO.File]::Open($logFile, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
        try {
            $seek = [Math]::Min([long]$offset, $fs.Length)
            $fs.Seek($seek, [IO.SeekOrigin]::Begin) | Out-Null
            $reader = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)
            $text = $reader.ReadToEnd()
        } finally {
            $fs.Dispose()
        }
        $m = [regex]::Matches($text, 'http://127\.0\.0\.1:(\d+)')
        if ($m.Count -gt 0) {
            $port = [int]$m[$m.Count - 1].Groups[1].Value
            $ready = $true
            break
        }
    }
    Start-Sleep -Milliseconds 250
}
if (-not $ready) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue; throw "等待内嵌后端就绪超时（port=$port）" }
$bootSeconds = [Math]::Round($sw.Elapsed.TotalSeconds, 2)

$base = "http://127.0.0.1:$port"
$health = Invoke-RestMethod -Uri "$base/api/health" -TimeoutSec 5
$endpoints = @(
    '/api/system/resources',
    '/api/dashboard',
    '/api/sessions',
    '/api/providers',
    '/api/models',
    '/api/agents',
    '/api/resources/mcp',
    '/api/resources/skills',
    '/api/browser-accounts',
    '/api/proxies',
    '/api/schedules',
    '/api/assets',
    '/api/experience',
    '/api/traffic',
    '/api/local-tools',
    '/api/updates/health'
)
$okCount = 0
$failed = @()
foreach ($ep in $endpoints) {
    try {
        $resp = Invoke-WebRequest -Uri "$base$ep" -TimeoutSec 5 -UseBasicParsing
        if ($resp.StatusCode -ge 200 -and $resp.StatusCode -lt 300) {
            $okCount++
        } else {
            $failed += "$ep=$($resp.StatusCode)"
        }
    } catch {
        $failed += "$ep=ERR"
    }
}

Start-Sleep -Seconds 2
if ($proc.HasExited) { throw "窗口在就绪后退出 exit=$($proc.ExitCode)" }
$proc.Refresh()
$title = $proc.MainWindowTitle
$mem = [Math]::Round($proc.WorkingSet64 / 1MB, 1)

# 验证无外部 Python 后端子进程被拉起
$pyChildren = Get-CimInstance Win32_Process | Where-Object { $_.ParentProcessId -eq $proc.Id -and $_.Name -match 'python' }
$pyCount = ($pyChildren | Measure-Object).Count

$proc.CloseMainWindow() | Out-Null
if (-not $proc.WaitForExit(8000)) { Stop-Process -Id $proc.Id -Force }

[pscustomobject]@{
    exe                = $ExePath
    boot_seconds       = $bootSeconds
    health             = ($health | ConvertTo-Json -Compress)
    endpoints_ok       = "$okCount/$($endpoints.Count)"
    endpoints_failed   = ($failed -join ', ')
    python_children    = $pyCount
    window_title       = $title
    desktop_mem_mb     = $mem
} | Format-List

if ($failed.Count -gt 0) { throw "存在未联通端点：$($failed -join ', ')" }
if ($pyCount -gt 0) { throw "检测到非预期的 Python 子进程：$pyCount" }
Write-Output 'SMOKE OK'
