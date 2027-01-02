# Windows 打包与冒烟说明

| 文件 | 作用 |
| :--- | :--- |
| `build-windows.ps1` | 仅编译主桌面端单体 `SpiritScout.exe`（内嵌图标、Axum 后端与流量代理），并随包附带 `resources/knowledge.db`，零拷贝直写 `dist\windows\desktop-rust\SpiritScout-<version>-windows-x64-rust.zip` |
| `smoke.ps1` | 一体化真窗冒烟脚本（校验 16 个核心原生端点与零 Python 子进程） |

## 使用方法（PowerShell）

```powershell
# 正式打包（opt-level = 2，跳过 probe.exe，零拷贝直写 ZIP）
.\packaging\build-windows.ps1

# 本地快速测试打包（opt-level = 1 + 增量编译，可加 -NoZip 跳过压缩）
.\packaging\build-windows.ps1 -Fast
.\packaging\build-windows.ps1 -Fast -NoZip

# 真窗冒烟验证
.\packaging\smoke.ps1 -ExePath .\target\release\spiritscout-desktop.exe
```

## 常见问题：Windows 安全中心拦截提示

从 GitHub Release 下载的 ZIP 包未附带付费代码签名证书，Windows 会附加 Mark-of-the-Web 标记并在双击时提示「打开这些文件可能会对你的计算机有害」。解压前或解压后执行一次解除锁定即可：

```powershell
# 对 ZIP 包解除锁定后再解压
Unblock-File .\SpiritScout-2.3.0-windows-x64-rust.zip

# 若已解压，对目录内文件批量解除锁定
Get-ChildItem .\SpiritScout -Recurse | Unblock-File
```
