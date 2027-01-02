#Requires -Version 5.1
# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

<#
.SYNOPSIS
    构建 Windows 纯 Rust 单体桌面端便携包（`SpiritScout.exe` + `resources/knowledge.db`）。
.PARAMETER Fast
    使用 `release-fast` 配置（`opt-level = 1`、开启增量编译）快速构建本地测试包；正式发版请勿使用。
.PARAMETER NoZip
    仅构建并输出 `SpiritScout.exe` 路径，跳过 ZIP 压缩（适合本地快速冒烟测试）。
#>

[CmdletBinding()]
param(
    [string]$OutputDir = '',
    [switch]$Fast,
    [switch]$NoZip
)

$ErrorActionPreference = 'Stop'

function Write-Step([string]$Text) { Write-Host "[>] $Text" -ForegroundColor Cyan }
function Write-Ok([string]$Text) { Write-Host "[+] $Text" -ForegroundColor Green }

$packagingDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent $packagingDir
$rustDir = $repoRoot
$versionFile = Join-Path $rustDir 'Cargo.toml'
$versionMatch = [regex]::Match((Get-Content -Raw -LiteralPath $versionFile), '(?m)^version\s*=\s*"([^"]+)"')
if (-not $versionMatch.Success) {
    throw "无法从 $versionFile 读取版本号"
}
$version = $versionMatch.Groups[1].Value

if (-not $OutputDir) {
    $OutputDir = Join-Path $repoRoot 'dist\windows\desktop-rust'
}
$OutputDir = [System.IO.Path]::GetFullPath($OutputDir)

$profileName = if ($Fast) { 'release-fast' } else { 'release' }
Write-Step "构建 SpiritScout Rust 单体桌面端 v$version ($profileName)"
$buildWatch = [System.Diagnostics.Stopwatch]::StartNew()
Push-Location $rustDir
try {
    # 仅编译主桌面端二进制，跳过 probe.exe，避免多余的 Release 编译与 ThinLTO 链接开销。
    if ($Fast) {
        cargo build --profile release-fast --locked -p spiritscout-desktop --bin spiritscout-desktop
    } else {
        cargo build --release --locked -p spiritscout-desktop --bin spiritscout-desktop
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo build 失败（退出码 $LASTEXITCODE）" }
} finally {
    Pop-Location
}
$buildWatch.Stop()
Write-Ok ("编译完成：耗时 {0:N1}s" -f $buildWatch.Elapsed.TotalSeconds)

$exe = Join-Path $rustDir "target\$profileName\spiritscout-desktop.exe"
if (-not (Test-Path -LiteralPath $exe)) {
    throw "未找到构建产物：$exe"
}

$knowledgeDb = Join-Path $rustDir 'resources\knowledge.db'
if (-not (Test-Path -LiteralPath $knowledgeDb)) {
    throw "缺少知识库文件：$knowledgeDb"
}

if ($NoZip) {
    $exeSizeMb = [math]::Round((Get-Item -LiteralPath $exe).Length / 1MB, 2)
    Write-Ok ("跳过 ZIP 压缩，主程序就绪：{0}（{1} MB）" -f $exe, $exeSizeMb)
    return
}

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$zipPath = Join-Path $OutputDir "SpiritScout-$version-windows-x64-rust.zip"
if (Test-Path -LiteralPath $zipPath) {
    Remove-Item -LiteralPath $zipPath -Force
}
$zipWatch = [System.Diagnostics.Stopwatch]::StartNew()
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$compression = if ($Fast) {
    [System.IO.Compression.CompressionLevel]::Fastest
} else {
    [System.IO.Compression.CompressionLevel]::Optimal
}
# 直接从源产物写入 ZIP（跳过中间 staging 拷贝），并显式使用 '/' 分隔符兼容跨平台解压。
$zipArchive = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zipArchive, $exe, 'SpiritScout.exe', $compression)
    [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zipArchive, $knowledgeDb, 'resources/knowledge.db', $compression)
} finally {
    $zipArchive.Dispose()
}
$zipWatch.Stop()
$zipSizeMb = [math]::Round((Get-Item -LiteralPath $zipPath).Length / 1MB, 2)
Write-Ok ("打包完成：{0}（{1} MB，压缩耗时 {2:N1}s）" -f $zipPath, $zipSizeMb, $zipWatch.Elapsed.TotalSeconds)
