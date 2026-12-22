# Windows 打包与冒烟说明

| 文件 | 作用 |
| --- | --- |
| `build-windows.ps1` | 构建单体 `SpiritScout.exe`（已嵌入图标、`spiritscout-server`、`traffic_proxy` 与 `knowledge.db`）并附带 `resources/knowledge.db`，输出 `dist\windows\desktop-rust\SpiritScout-<version>-windows-x64-rust.zip` |
| `smoke.ps1` | 一体化真窗冒烟脚本（校验 16 个核心原生端点与零 Python 子进程） |

## 使用方法（PowerShell）

```powershell
# 打包
.\packaging\build-windows.ps1

# 冒烟
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```
