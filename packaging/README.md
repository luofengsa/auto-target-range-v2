# Windows 打包与冒烟说明

| 文件 | 作用 |
| --- | --- |
| `build-windows.ps1` | 构建单体 `SpiritScout.exe`（已嵌入图标、`spiritscout-server`、`traffic_proxy` 与 `knowledge.db`）并附带 `resources/knowledge.db`，输出 `dist\windows\desktop-rust\SpiritScout-<version>-windows-x64-rust.zip` |
| `smoke.ps1` | 一体化真窗冒烟脚本（校验 16 个核心原生端点与零 Python 子进程） |

## 使用方法（PowerShell）

```powershell
# 正式打包（opt-level = 2，跳过 probe.exe，直写 ZIP）
.\packaging\build-windows.ps1

# 本地快速测试打包（opt-level = 1 + 增量编译，可加 -NoZip 跳过压缩）
.\packaging\build-windows.ps1 -Fast
.\packaging\build-windows.ps1 -Fast -NoZip

# 冒烟
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

## 常见问题：Windows 安全中心拦截提示

从 GitHub Release 下载的 ZIP 包未附带付费代码签名证书，Windows 会附加 Mark-of-the-Web 标记并在打开时提示「打开这些文件可能会对你的计算机有害」。解压前或解压后执行一次解除锁定即可：

```powershell
# 对 ZIP 包解除锁定后再解压
Unblock-File .\SpiritScout-2.2.0-windows-x64-rust.zip

# 若已解压，对目录内文件解除锁定
Get-ChildItem .\SpiritScout -Recurse | Unblock-File
```
