#Requires -Version 5.1
# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

<#
.SYNOPSIS
    构建 Windows 纯 Rust 单体桌面端便携包（`SpiritScout.exe` + `resources/knowledge.db`）。
.PARAMETER Fast
    使用 `release-fast` 配置（关闭 LTO、开启增量编译）快速构建本地测试包；正式发版请勿使用。
#>

[CmdletBinding()]
param(
    [string]$OutputDir = '',
    [switch]$Fast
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
Push-Location $rustDir
try {
    if ($Fast) {
        cargo build --profile release-fast --locked -p spiritscout-desktop
    } else {
        cargo build --release --locked -p spiritscout-desktop
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo build 失败（退出码 $LASTEXITCODE）" }
} finally {
    Pop-Location
}

$exe = Join-Path $rustDir "target\$profileName\spiritscout-desktop.exe"
if (-not (Test-Path -LiteralPath $exe)) {
    throw "未找到构建产物：$exe"
}

$packageRoot = Join-Path $repoRoot 'build\windows-desktop-rust\SpiritScout'
if (Test-Path -LiteralPath $packageRoot) {
    Remove-Item -LiteralPath $packageRoot -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $packageRoot | Out-Null
Copy-Item -LiteralPath $exe -Destination (Join-Path $packageRoot 'SpiritScout.exe') -Force

$resOutDir = Join-Path $packageRoot 'resources'
New-Item -ItemType Directory -Force -Path $resOutDir | Out-Null
$knowledgeDb = Join-Path $rustDir 'resources\knowledge.db'
if (-not (Test-Path -LiteralPath $knowledgeDb)) {
    throw "缺少知识库文件：$knowledgeDb"
}
Copy-Item -LiteralPath $knowledgeDb -Destination (Join-Path $resOutDir 'knowledge.db') -Force

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$zipPath = Join-Path $OutputDir "SpiritScout-$version-windows-x64-rust.zip"
if (Test-Path -LiteralPath $zipPath) {
    Remove-Item -LiteralPath $zipPath -Force
}
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$compression = if ($Fast) {
    [System.IO.Compression.CompressionLevel]::Fastest
} else {
    [System.IO.Compression.CompressionLevel]::Optimal
}
# 显式使用 '/' 作为 ZIP 条目路径分隔符，兼容跨平台解压工具与 PowerShell 5.1 (.NET Framework 4.x)。
$zipArchive = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    $baseLen = $packageRoot.TrimEnd('\', '/').Length + 1
    Get-ChildItem -LiteralPath $packageRoot -Recurse -File | ForEach-Object {
        $entryName = $_.FullName.Substring($baseLen) -replace '\\', '/'
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zipArchive, $_.FullName, $entryName, $compression)
    }
} finally {
    $zipArchive.Dispose()
}
Write-Ok "打包完成：$zipPath"
