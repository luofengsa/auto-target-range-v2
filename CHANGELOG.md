# 更新日志

项目采用 `主版本.次版本.修订号`。当前版本为 **2.3.0**，版本唯一来源是
根目录 `Cargo.toml` 的 `[workspace.package].version`；桌面端、内嵌后端与 Windows 打包脚本共用该值。

## [2.3.0] - 2027-01-02

**功能体验与工程护城河全面升级：落地每会话即时取消与实时 Token/轮次累加、会话 Markdown 报告导出、高频交互闭环（任务筛选、`Ctrl+K` 快切、一键复制）、统一错误脱敏与防软链路径边界、6 个重业务页面独立 `impl Render` 子视图下沉、受控 Mock 多轮离线评测集及发布流无头 `probe` 冒烟。**

- **会话即时取消与实时用量累加**：
  - `spiritscout-server`（`lib.rs` / `sessions_mgr.rs` / `orchestrator.rs` / `executor.rs`）：将 `AppState::active_runs` 升级为每会话 `tokio::sync::watch` 取消通道；调用 `stop` / `pause` / `delete` 时立即广播取消信号，经 `tokio::select!` 瞬时中断阻塞中的 LLM HTTP 请求、MCP 调用与外部命令子进程（`executor::run_command_cancellable`，实测取消耗时 ~70ms）；每轮 LLM 调用自动将 `prompt_tokens`、`completion_tokens`、`tokens`、`rounds` 原子累加至 `session.json`。
  - `spiritscout-desktop`（`views/workspace.rs`）：任务工作区顶栏实时展示 `DAG 完成/总数` 进度与 `第 R 轮 · N tok` 统计。
- **报告导出、高频筛选、`Ctrl+K` 快切与一键复制**：
  - `spiritscout-server`（`queries/mod.rs` / `lib.rs`）与 `spiritscout-api`：新增 `GET /api/sessions/{session_id}/report.md` 与 `export_session_report_md`（优先返回现成报告，缺失时自动汇总 `session.json`、`tasks.json` 与 `audit.jsonl` 动态合成完整 Markdown）。
  - `spiritscout-desktop`（`main.rs` / `app/` / `views/`）：新增 `Ctrl+K` 全局页面/会话快切弹窗、任务列表关键词与模式（`全部`/`SRC`/`CTF`/`竞赛`）实时筛选、工作区「导出报告」至 `resources/exports/`，以及审批参数、最近日志、会话报告与流量详情一键复制到剪贴板。
- **统一错误脱敏、防软链路径边界与发布无头冒烟**：
  - 新增 `spiritscout-server/src/api_error.rs`：全服务端 HTTP 500 经 `internal_error` 收口（服务端记录完整错误、对外返回脱敏中文提示与 `internal_error` 码）；工作区会话路径经 `ensure_within_root` 做 `canonicalize` 根目录锚定，阻断路径穿越与软链逃逸。
  - `.github/workflows/windows-release.yml`：在发布门禁 `gate` 接入 `cargo run -p spiritscout-desktop --bin probe --locked` 无头零端口启动冒烟。
- **桌面端 6 个重业务页面下沉独立 `impl Render` 子视图**：
  - 新增 `crates/spiritscout-desktop/src/views/sub_views.rs`：将流量、经验、设置、资产、MCP、Skill 升级为各自实现 `impl Render` 并仅 `cx.observe` 所属域状态的 GPUI 子视图实体（`TrafficPageView` / `ExperiencePageView` / `SettingsPageView` / `AssetsPageView` / `McpPageView` / `SkillsPageView`），页内交互仅局部重绘不再触发顶层 `AppView` 全窗重排。
- **纯离线 Mock 多轮评测集**：
  - `crates/spiritscout-server/tests/benchmark_baseline.rs`：扩充零外部网络的 Mock LLM 多轮工具调用 DAG 编排、Token 精确累加（`95`）、SRC 审批拦截命中率（`1.0`）、即时取消延迟（`69 ms`）与报告导出自动化评测。
- **验证状态**：`cargo fmt`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 零告警；`spiritscout-api --no-default-features` 编译通过；全工作区 **93/93** 测试通过（`api` 13、`desktop` 31、`server` 48 + `benchmark_baseline` 1）；`.\benchmarks\run-baseline.ps1`（含无头 `probe`）全绿。

## [2.2.0] - 2027-01-02

**纯 Rust 架构全面演进（PR #17–#22）：实现零回环 `InProcessTransport`、`AppView` 按页面子视图实体收口、持久化 `SqliteHandle` 连接复用、`assets`/`mcp`/`skill` 全面异步化、移除遗留反代与新增纯离线 `benchmarks/` 评测基线。**

- **零回环进程内通道与传输层抽象（PR #21）**：
  - `spiritscout-api/src/transport.rs`：新增线程安全 `ApiTransport` trait 与 `RawResponse`，默认实现迁出至 `HttpTransport`，`Client` 切换为 `Arc<dyn ApiTransport>` 并保持全部公开方法签名不变；将 `ureq` 设为可选默认 feature `http`（支持 `--no-default-features` 零 `ureq` / 零 TLS 编译）。
  - `spiritscout-server/src/in_process.rs`：基于 `axum::Router::oneshot` + Cookie 保持实现 `InProcessTransport` 与 `spawn_in_process`，桌面端与 `probe` 默认切换为进程内直连，彻底消除 `127.0.0.1:0` TCP 回环、端口占用与本地防火墙弹窗（`probe` 实测 `0.35s` 就绪）。
  - 热路径直调：对 `GET /api/health`（p50/p95 约 `2 µs`）、`GET /api/system/resources`（平均约 `1.98 ms`）与 `GET /api/sessions` 跳过 Axum 路由/中间件直接内存序列化，并严格保留 Fail-Closed 鉴权边界。
- **桌面端 `AppView` 子视图实体化收口（PR #21）**：
  - 将原先散落在 `AppView` 的 **77 个业务字段**按业务域抽离为 **10 个独立 GPUI Entity**（`ExperienceState`、`AssetsState`、`TrafficState`、`SettingsState`、`ModelsState`、`McpSkillsState`、`NetworkState`、`WorkspaceState`、`NewTaskState`、`ProjectsState`），`AppView` 精简至 38 个字段，热路径 SSE 60fps 虚拟列表继续零间接开销。
- **SQLite 持久化连接复用与全面异步化（PR #20）**：
  - `db.rs` / `settings/mod.rs` / `auth.rs` / `queries/{mod,experience}.rs`：引入零依赖持久化 `db::SqliteHandle`（启动仅建连并执行一次 PRAGMA），覆盖 `catalog.db`、`admin.db` 与懒加载缓存的 `knowledge.db`；消除 `experience_merge_restore` 的 TOCTOU 窗口。
  - `settings/mod.rs` / `assets.rs`：将 8 个 `mcp_*`/`skill_*` 接口、9 个资产/情报 HTTP 接口与 `campaign_events` 的 800ms SSE 轮询全部迁至 `tokio::task::spawn_blocking`。
- **大模块拆分、清理遗留反代与全出站连接池收敛（PR #17–#19）**：
  - 拆分 `settings.rs` → `settings/{mod,browser,ops}.rs`、`queries.rs` → `queries/{mod,experience}.rs`、`views/settings.rs` → `views/{settings,experience}.rs`。
  - 彻底删除遗留 Python 上游反向代理 `crates/spiritscout-server/src/proxy.rs`（`+43 / -296`），未匹配路由返回标准 `404` JSON。
  - `models_store.rs`、`mcp_client.rs`、`updates.rs` 全部复用 `gateway::shared_client()`；补齐 `updates.rs` SemVer 预发布比较、`settings/browser.rs` `u16::try_from` 端口校验、`orchestrator.rs` 审批入队失败告警、`log.rs` 按 UTC 日期滚动与单缓冲写入。
- **纯离线评测基线（PR #22）**：
  - 新增 `benchmarks/`（`README.md`、`run-baseline.ps1`、`.gitignore`）与 `crates/spiritscout-server/tests/benchmark_baseline.rs`，提供零外部网络、零付费端点的本地性能与 FTS5 检索回归基线（586 条经验 6/6 命中）。
- **验证与 CI**：`cargo fmt`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 零告警；`spiritscout-api --no-default-features` 编译通过；全工作区 **88/88** 测试通过（`api` 13、`desktop` 31、`server` 43 + `benchmark_baseline` 1）；Windows CI 稳定在 **1m 24s – 2m 59s**。

## [2.1.0] - 2027-01-01

**闭环 SRC 模式审批门禁，完成 PR #16 架构边界收敛、认证/网关安全加固、异步热路径改造与桌面端竞态修复。**

- **安全加固**：
  - `gateway.rs`：收敛为共享 `reqwest::Client` 连接池，统一校验出站 HTTP(S) URL，禁止跨源重定向并限制响应体上限。
  - `auth.rs` / `lib.rs`：会话 nonce 升级为 CSPRNG，新增登录失败限流，状态变更请求校验同源 `Origin` 防本机跨端口 CSRF，`scrypt` 验证异步化并对 `KeyIo` 错误脱敏。
  - `executor.rs` / `settings.rs`：修复 `read_bounded` 输出上限（`limit + 1`）与管道排空超时；加固 Chromium CDP 绑定参数与目录哈希。
- **编排与并发**：
  - `orchestrator.rs` / `sessions_mgr.rs`：落地 SRC 模式高风险工具审批门禁与批准/拒绝放行闭环。
  - `lib.rs` / `sessions_mgr.rs`：新增 `SessionRunGuard` 每会话 DAG 运行互斥守卫，防止并发重入；会话 ID 改用原子序号避免碰撞。
  - `db.rs` / `auth.rs` / `lib.rs`：新增 `db::run_blocking` 与异步 SQLite 阻塞封装，中间件与登录热路径切换为 `has_admins_async`。
- **架构边界与桌面端**：
  - `spiritscout-server` / `spiritscout-desktop`：内嵌后端启动边界收敛为 `spiritscout_server::spawn_embedded`，移除桌面端直接 `tokio` 依赖。
  - `app/mcp_skills.rs` / `app/assets_ops.rs`：补齐 `SKILLS_SEQ` 与 `TRAFFIC_SEQ` 序列号守卫，防止快速切换时旧请求覆盖新结果。

## [2.0.2] - 2027-01-01

**修复事件流分块截断与经验候选计数错位等稳定性问题，并汇总 PR #14 以来的云母界面、虚拟滚动、新品牌图标与并行化 CI 升级。**

- **Bug 修复**：
  - `queries.rs`（`read_event_lines`）：读取 `audit.jsonl` 未到文件末尾时仅推进到最后一个 `\n` 换行边界，修复 64 KiB 分块可能截断半行 JSONL 或多字节 UTF-8 字符的问题。
  - `app.rs` / `views/settings.rs`：新增 `merge_candidate_groups`，修复经验页顶部「相似候选 N 组」误显示首组条数而非实际候选组数的问题。
  - `views/settings.rs` / `views/mcp_skills.rs`：为 `uniform_list` 外层容器补齐 `.overflow_hidden()`，避免滚动回弹时溢出裁剪不全。
  - `shell.rs`（`rgba_hex`）：改用 `.get(i..i+2)` 安全切片，防止异常十六进制颜色字符串触发 panic。
- **界面与性能（PR #14）**：Windows 11 原生 DWM 云母背景与无边框悬浮 `TitleBar`、全新深靛蓝盾徽图标（`icon.ico` / `icon.png` / `docs/images/logo.png`）、Skill/经验/任务/通用列表 `uniform_list` 虚拟滚动与 `Rc<Vec<Row>>` 零拷贝、586 条经验全量可见、Skill/经验「卡片 / 列表」双视图与全文详情弹窗、编队 3 列网格、全局快捷键（`Esc` / `F5` / `Ctrl+R`）与 `Enter` 提交、并行化发布 CI。

## [2.0.1] - 2026-12-22

**修复 Rust 原生桌面版的导航图标与深色标题栏，并将系统资源监控改为中文易读显示。**

- **左侧导航图标**：将全部 16 个页面的 Lucide 图标嵌入桌面程序，并保留 GPUI Kit 默认组件图标的回退，修复部分导航图标缺失。
- **深色标题栏**：自绘标题栏使用与页面一致的深色背景，底部边框沿用主题描边色，不再显示旧版的白色上边框。
- **资源监控易读化**：设置页继续保留全部系统资源指标，字段名、状态和单位改为中文；使用率保留一位小数，内存自动显示为 GB/MB，采样时间标注为 UTC 日期时间，进程数以「个进程」显示。底层接口字段和值不变，未识别的指标仍按原文显示。
- **回归验证**：新增全部导航图标嵌入、默认组件图标回退、深色标题栏配置及资源指标格式化的单元测试。

## [2.0.0] - 2026-12-22

**重大破坏性变更：全面迁移至纯 Rust 一体化架构（GPUI Kit 桌面端 + 内嵌 Axum 后端），彻底移除 Python 后端、Go 流量代理、Kotlin `desktop/` 与 Web 前端。**

- **前后端一体化纯 Rust**：`spiritscout-desktop` 直接在进程内后台 tokio 线程启动 `spiritscout-server`（绑定 `127.0.0.1:0`，零 Python 子进程）；同步迁出 `LogSink` 并删除 `spiritscout-host` crate，形成干净的三 crate 工作区（`spiritscout-api`、`spiritscout-desktop`、`spiritscout-server`）。
- **原生后端核心能力**：完成 SQLite `projects` CRUD、Fernet 加密 `settings` 表（MCP / Skill / 浏览器账号 / 代理池 / 定时任务）、scrypt + HMAC-SHA256 鉴权、模型网关（OpenAI 兼容多轮工具调用 + Anthropic 原生）、DAG 编排与 MCP/Skill 上下文注入、SSE 字节偏移续传、资产收集 CSV/SSE、经验库归档合并与回滚、浏览器账号 Chromium/CDP 生命周期、供应商真实余额查询与解析、OAuth 设备流、本机安全工具探测、只读 GitHub Release 更新检查（`luofengsa/auto-target-range-v2`）。
- **Go 流量代理移植**：将 `traffic-proxy/` 移植为 `spiritscout-server/src/traffic_proxy.rs`（32 MiB 流式录制 + SHA-256、`Basic` 常量时间鉴权、hop-by-hop 过滤、`CONNECT` 隧道、`rcgen` 自签会话 CA、`traffic.db` 实时落库与 `/api/sessions/{id}/traffic-proxy/{start,stop,status}` 控制接口）。
- **彻底清理旧栈与无用文件**：移除 `src/`、`tests/`、`desktop/`、`frontend/`、`traffic-proxy/`、`tools/`、`deploy/`、`deploy.py`、`pyproject.toml`、`uv.lock`、`MANIFEST.in`、`scripts/` 旧脚本、`packaging/windows/` 旧 Python/Kotlin/Go 脚本、Docker 配置、`.env.example` 与 `.venv` / `.tools` / `build` / 临时目录。
- **安全边界加固**：修复 Skill 导出 Header/Zip-Slip 清洗、`skill_file_save` 相对路径校验、浏览器账号标识校验与 CSV 公式注入防护。
- **单一知识库与存储优化**：经验（586 条）与技能（298 条去重）统一收敛为单一 SQLite DB `spiritscout-rust/resources/knowledge.db`（2.22 MB，预建 FTS5 全文索引与自动同步触发器），移除 `bundled/` 及多种格式并存；全后端启用 SQLite `WAL` / `NORMAL` / `busy_timeout=5000` / `foreign_keys=ON` 与 `session.json`、`tasks.json` 原子写入；桌面端经验页新增 FTS5 实时检索栏，DAG 自动按任务匹配 Top-5 经验与 Skill 描述。
- **打包与发布**：`packaging/windows/build-desktop-rust.ps1` 仅构建单体 `SpiritScout.exe` + `resources/knowledge.db`（不再打包独立 `spiritscout-server.exe`），已移除旧 `-RuntimeDir` / `-TrafficProxy` 参数。
- **CI 与发布流水线**：`.github/workflows/ci.yml` 与 `.github/workflows/windows-release.yml` 均切换为纯 Rust 工作流，统一调用 `packaging/windows/build-desktop-rust.ps1`。
- **验证状态**：`cargo clippy --workspace --all-targets --offline -- -D warnings` 零告警；`cargo test --workspace --offline` 51/51 通过；Release 便携包与真窗冒烟 16/16 端点全部通过（`python_children=0`）。

## [1.4.0] - 2026-12-21

**新增 Rust 重构工作区原型（第零阶段）与后端健康检查接口。**

- **`spiritscout-rust/`**：与现有代码完全分离的 Cargo 工作区，用 Rust + GPUI Kit
  重写原生桌面端。包含 `spiritscout-api`（类型化 HTTP/SSE 客户端）、`spiritscout-host`
  （后端进程托管、Windows Job Object、日志）、`spiritscout-desktop`（GPUI 原型界面 +
  无界面 `probe` 探针）。原型只验证“拉起后端 → 就绪 → 会话列表 → 事件流 →
  中文输入”最小链路；28 个单元测试、clippy、带窗口的冒烟都已通过。
  运行时文件只写 `spiritscout-rust/resources/`（独立配置、工作区、日志），
  已被 git 忽略，不触碰仓库的 `.spiritscout`。
- **`GET /api/health`**：免登录、不依赖 HTML 页面的探活接口，返回状态与版本。
  Kotlin 桌面端和 `smoke-desktop.ps1` 的就绪探测从 `/login` 页面改用它，
  为将来删除 Web 控制台做准备；新增回归测试覆盖无认证 / 有认证两种模式。
- **CI**：新增 Windows `rust` 任务（fmt / clippy / test），并纳入 `windows-native` 汇总。

## [1.3.2] - 2026-12-21

**文档修订：仓库转为独立开发，清理上游与过时技术栈描述。**

- **不再跟踪原始项目**：本地移除 `upstream`（FLIAZ/SpiritScout）远程；README / README_EN
  的维护状态改为独立开发说明，删除原始项目的停更声明；`docs/workspace/README.md` 改写
  仓库定位与许可说明。原始版权、SPDX 头与 `NOTICE` 归属保持不变。
- **AGENTS.md 合并重写**：删除过时的 `docs/AGENTS-upstream.md`，根目录 `AGENTS.md` 按当前
  技术栈（uv / FastAPI / 自研 DAG 编排、Kotlin Compose + SaltUI 桌面端、React + Vite 会话
  阅读器、Go 流量代理）与 CI 命令重写，`docs/部署与配置.md` 链接随之更新。
- **移除 LangGraph 残留描述**：`docs/02`、`docs/03`、`docs/06` 改为自研分段执行
  （`_run_segment` / `_run_investigation`）的真实实现，核心依赖清单与 `pyproject.toml` 对齐。
- **启动入口与配置说明对齐**：`docs/workspace/README.md` 中已不存在的 `start-local.ps1`、
  `启动服务.cmd` 改为 `scripts/windows/start-web.ps1` 与 `Start-SpiritScout.cmd`，删除已废弃的
  `executor.sandbox_backend` 说明；移植矩阵目标分支改为 `main`。

## [1.3.2] - 2026-12-21

**独立发布重新打包的 Windows 原生桌面版。**

- **统一 1.3.2 版本标识**：运行时唯一版本源升至 `1.3.2`，CLI、Web/OpenAPI、MCP、
  wheel、原生桌面窗口及安装包/源码包文件名同步更新。以全新的 `v1.3.2` 发布，
  不再复用 `v1.3.1` 的附件，避免新重建的包与旧版混淆，也便于核对桌面端实际运行版本。
- **包含 Windows 摘要输出编码修复**：标准输出与错误流切换为 UTF-8，不可编码字符走
  安全转义，兼容 Windows runner 默认 cp1252；修复及回归测试随 1.3.2 的源码、wheel
  和桌面运行时一致发布。

## [1.3.1] - 2026-11-25

**修 CI / Release 的失败，并补齐跨平台兜底。**

- **Windows 发布时经验摘要打印失败**：在 Windows runner 的 cp1252 控制台下，独立运行
  `digest.py` 打印中文状态和路径会抛 `UnicodeEncodeError`，摘要虽已写入，后续源码 ZIP、
  wheel 和桌面打包却全部跳过。入口现在将标准输出与错误流切换为 UTF-8，不可编码字符
  走安全转义，保留原有中文日志；新增中文目录下的 cp1252 回归测试，覆盖成功输出和
  错误提示两条路径。
- **开源许可与贡献治理**：补齐根目录 Apache License 2.0 标准全文、`NOTICE` 上游与第三方归属、
  `CONTRIBUTOR_RIGHTS.md`、`DCO` 1.1 与 `.github/` 贡献指南、贡献者名单和 PR 模板；
  为主要源文件补充 SPDX 版权与许可标识，版本号保持不变。
- **上游同步（FLIAZ/SpiritScout #27）**：SRC 内置浏览器在 Docker Desktop 异常重启后，
  残留的 X99 锁和 socket 会让入口误判显示服务已就绪、导致浏览器持续重启；入口改为先清
  `/tmp/.X99-lock` 与 socket，再用 `xdpyinfo` 真实探活并检测 Xvfb 提前退出，不清空
  `browser-profile` 持久化登录态。镜像构建统一启动脚本换行为 LF，兼容 Windows CRLF 检出。
- **Web 到原生桌面完整移植**：任务创建、会话全部标签、子 Agent 旁路、项目、资产收集与
  情报、模型/供应商/OAuth、MCP、Skill 文件编辑、本地工具、自动任务、代理池、浏览器账号、
  经验、HTTP/WS/PCAP 流量和设置均使用 Compose/SaltUI 专用页面；高级 JSON 只保留诊断用途。
- **桌面生命周期收口**：后端接入 Windows `KILL_ON_JOB_CLOSE` Job Object，并保留父进程
  watchdog；关闭桌面或强制结束进程都会释放整棵 Python 后端进程树。
- **桌面中英文覆盖**：增加独立英文资源目录与覆盖率测试，桌面静态文案覆盖 `1306/1306`。
- **Windows 发布冒烟**：打包脚本清理 `__pycache__`/`.pyc`，新增
  `packaging/windows/smoke-desktop.ps1`，验证 HTTP 就绪、WebSocket 依赖、ZIP 内容和进程树释放。
- **内置技能 3 条描述为 null**：`archive_skills.json` 的 `browser-automation` /
  `docs-generator` / `js-reverse` 没有 description，`ResourceStore.skills()` 拼接
  None 抛 TypeError，连带十余个技能测试失败。补齐描述，拼接加 `or ""` 保护。
- **`dir_picker.available()` 恒为真**：上一轮整理时 F401 删掉了用于探测的
  `import tkinter`，留下空 `try: pass`。恢复 import。
- **`os.fchmod` 与 `resource`**：`awdp/editor.py`、`ctf/ai_worker.py` 在 Windows 上
  分别抛 AttributeError / ImportError（后者会直接让 worker 返回错误而不执行任务）。
  加平台判断。
- **`chmod_at` 的 follow_symlinks**：Windows 不支持，捕获后退回普通 chmod。
- **`backend-console.spec` 的 ROOT**：`parents[2]` 多退一级（单根化时漏改），
  导致 Release 的 Windows 打包找不到 entry 文件。改为 `parents[1]`。
- **测试平台化**：新增 `tests/_platform.py` 探测符号链接能力，给 27 处依赖符号链接的
  用例加 `skipUnless`（Windows 需管理员或开发者模式）；Linux 上照常执行。
- **`probe_deps.RUNTIME`** 对齐 pyproject（删 langgraph / langchain-core，
  加 websockets / psutil）。

## [1.3.0] - 2026-11-24

**SaltUI 原生桌面端。**

- 新增 `desktop/`：Kotlin Compose Desktop + SaltUI 3.0.0，
  使用原生 Skia 窗口、SaltWindow 标题栏和桌面控件，不包含 WebView2，也不依赖浏览器承载主界面。
- 桌面端覆盖原生仪表盘、任务列表、新建任务与附件上传、任务工作区、暂停/继续/结束、
  管理员登录、资产、项目、编队、模型、MCP、Skill、本地工具、资产情报、代理、浏览器账号、
  流量、计划、经验和系统设置。
- 新建任务补齐项目、代理方案、资产策略、排除资产、平台、Flag 格式、赛制、RPS、预算、
  CTF 提示、无模型模式和规则冲突确认；会话工作区增加对话、文件、拓扑、资产、机会、赛题、
  漏洞、Flag、经验、流量、后台任务、事件、交付物和报告标签页。
- 桌面资源页支持 Skill/MCP/项目/自动任务/浏览器账号/模型的新建、编辑和删除；
  编队可绑定模型，代理池可添加订阅、导入、建方案、测速和删除，浏览器账号可打开登录、
  保存登录态和清理缓存，本地工具可刷新索引和清理暂存。
- 新增原生高级 API 控制台，专用表单尚未覆盖的接口仍可在桌面窗口内直接调用，不跳浏览器。
- Skill、资产和经验资源按 `limit=100` 自动翻页；Skill 当前 298 条，不再停在接口默认的 40 条。
- 后端使用随机回环端口和 Kotlin 进程树管理，窗口关闭时清理 Python 子进程；
  桌面日志写入 `%LOCALAPPDATA%\SpiritScout\desktop-logs`。
- 新增 `packaging/windows/build-desktop.ps1`：Gradle staging + 精简 JRE + Python 后端运行时 +
  jpackage app-image，输出可直接解压运行的 Windows 原生桌面包。
- 新增独立的 `packaging/windows/build-backend-runtime.ps1`，原生打包不再依赖旧 WebView2
  便携目录；同时移除旧 `DesktopApp/`、WebView2 壳、单文件尾载荷脚本和过时测试。
- 修复 jpackage 依赖同步时同名 Lifecycle JAR 被覆盖的问题，确保
  `androidx.lifecycle.LifecycleOwner` 进入发布类路径。
- 统一 Windows 发布命名：桌面源码直接位于 `desktop/`，打包入口集中在
  `packaging/windows/`，完整桌面包固定输出到
  `dist/windows/desktop/SpiritScout-<版本>-windows-x64.zip`。

## [1.2.0] - 2026-11-24

**合并官方 0.22 架构，保留本地工作区扩展。**

- 以官方 `v0.22.0` 为主干，迁入资产收集、SRC 假设与机会模型、JS 逆向、扫描控制、
  CVE 情报、后台任务、流量代理、会话工作台、独立前端构建、更新中心和发布流水线。
- 回植本地工具索引与暂存还原运行器、零依赖 `local-files` MCP、本地模型 MCP、
  Skill 模式过滤与 `skills.yaml` 同步、经验摘要生成、桌面客户端和工作区启动脚本。
- 新增跨平台安全路径层，Windows 不再依赖 `os.O_DIRECTORY`、`O_NOFOLLOW` 或
  `dir_fd`；补齐 Windows 系统资源采样、Git Bash 脚本路径转换和更新进程身份校验。
- 控制台新增「本地工具」页面；系统资源、资产、会话、更新和本地扩展测试分别验证。

## [1.1.0] - 2026-11-17

**原生桌面客户端：不再依赖浏览器内核。**

- 新增 `launcher/native/`（WinForms + .NET Framework 4.8，六个源文件约 1500 行）：
  `Program`（入口与单文件载荷自解压）、`BackendService`（拉起 Python、探端口、
  Job Object 收整棵进程树）、`SpiritApi`（87 个端点的 HTTP 封装）、`SimpleJson`
  （`JavaScriptSerializer`，不引 Newtonsoft）、`MainForm`（导航 + 任务列表）、
  `NewTaskDialog`（新建任务）。
- **工具链零依赖**：用 Windows 自带的 `csc.exe` 编译、`.NET Framework 4.8`（Win10/11
  自带）运行，不需要装 .NET SDK、不需要 WebView2 Runtime。产物 **89 KB**。
- 实测：双击后自动拉起后端 → 状态栏显示「已连接 · http://127.0.0.1:8010」→
  任务列表正常加载；UI Automation 读到的控件树与设计一致（9 个导航项）。
- 降级到 C# 5 语法（旧 `csc` 不支持字符串插值、`{ get; }`、内联 `out var`）。
- 单文件打包仍在用 `build-single.ps1`（尾部挂 130 MB 运行时载荷），
  载荷格式与 `Program.TryExtractPayload` 对齐：`[长度][SHA-256 前 24 字节][SSRTPAY1]`。

## [1.0.6] - 2026-11-17

- **临时目录还会残留**：1.0.5 修了七个用 `mkdtemp` 的测试，但全量跑完仍攒下
  29 个 `tmp*`。更深一层的原因是用例建的 `bb.db` 是 SQLite，连接没关，Windows
  上文件被占用，`TemporaryDirectory` 的清理抛 `PermissionError`——而多数用例
  传了 `ignore_cleanup_errors=True`，这个失败被**静默吞掉**。
  修法：新增 `tests/__init__.py`，在测试进程退出时扫一遍包目录与仓库根，
  把「名字形如 `tmp` + 8 位随机串、内容只有 `.db`/`.jsonl`/`.yaml` 这类测试
  产物」的目录删掉。判断条件刻意收窄，不碰人工目录；删除失败一律忽略，
  不让收尾影响测试结果。
  实测：跑完 1659 个测试后 `tmp*` 数量为 **0**（此前每轮 29 个）。

## [1.0.5] - 2026-11-17

- **测试在往包目录里堆临时目录**：`SpiritScout/` 下积了 **1323 个**
  `tmpXXXXXXXX` 目录、**51.8 MB**，每个装着测试写下的 `bb.db` /
  `experience.db` / `system.yaml`。
  两层原因叠在一起：
  ① 七个测试文件用 `tempfile.mkdtemp()` 建目录却没注册清理，跑一轮涨一批；
  ② 当服务进程写不了系统临时目录时，`tempfile` 会**回退到当前工作目录**——
     于是全落在包目录里而不是 `%TEMP%`。
  修法：七个文件统一改用 `TemporaryDirectory` + `tearDownModule` 统一回收，
  已验证跑完全量测试后 `tmp*` 数量为 0。`.gitignore` 另加 `/SpiritScout/tmp*/`
  与 `/tmp*/` 兜底，防止同类残留被误提交。
- 顺带清掉缓存（31 个 `__pycache__`、`.ruff_cache`、15 个日志）与 101 个空目录。

## [1.0.4] - 2026-11-16

- **没配凭证时 git 会卡住而不是报错**：`_git` 没设 `GIT_TERMINAL_PROMPT=0`，
  也没关 stdin。灵枢是后台服务，`git push` 需要凭证时 git 会停下来等用户名密码，
  直到 120 秒超时——用户看到的是「点了提交之后卡住」，完全猜不到是缺凭证。
  现在显式关掉交互并置 `stdin=DEVNULL`，缺凭证时**立刻失败**。
- **认证失败的提示统一到 `_git_ok`**：之前只有 `submit()` 的 push 分支写了
  「三种配凭证方式」，而 `git add` / `git commit` 走的是另一条路。现在任一条
  git 命令遇到 `could not read Username` / `Authentication failed` / `403` /
  `terminal prompts disabled` 都会给出同样三条命令（`gh auth login` / SSH /
  PAT），并附 git 原文末尾 300 字。
- 新增 `tests/test_sync_git_environment.py`（8 例）：确认 `GIT_TERMINAL_PROMPT=0`
  确实传给了子进程、stdin 关掉、`core.quotepath=false` 还在、原有环境变量不被
  冲掉；以及四种失败（缺用户名 / 认证失败 / 被 gitignore 挡 / 其他）各自的措辞。

## [1.0.3] - 2026-11-16

- **结构优化（第一批）**：`ctf/agents.py` 从 3477 行降到 3027 行，拆出三个模块——
  `ctf/codec.py`（编解码链 / 凯撒 / 栅栏，86 行）、`ctf/observe.py`（页面与报错
  摘要 12 个函数 + 7 个常量，280 行）、`ctf/outcome.py`（`_ToolOutcome` 与
  回灌上限，29 行），外加 `ctf/tool_mixins.py`（3 个工具方法，129 行）。
  全是纯搬移，调用点用 `import ... as _原名` 保持不变；`_ToolOutcome` 必须独
  立出去，否则 `tool_mixins` 和 `agents` 会循环导入。
- **桌面图标与 favicon 颜色对不上**：favicon 改蓝（`#2f81f7`）后没重新生成
  `launcher/icon.ico`，仍是旧的黄底。用 `launcher/make-icon.py` 重新生成，
  现底色 `(47,129,247)`、描边与圆角透明都对。
- `tests/test_toolcall_repairs.py` 的导入跟着搬到 `ctf/observe`。

## [1.0.2] - 2026-11-16

- **凭证这件事说清楚**：新增 `docs/经验同步与凭证.md`——仓库里不放任何 token，
  经验提交与发布用的都是**使用者自己机器上的 git 凭证**（`gh auth login` /
  SSH key / PAT 三种方式任选）。扫描确认仓库里能搜到的 `user:pass@` 全是测试
  假数据，没有真实凭证。
- **推送失败会点明是凭证问题**：识别 `authentication failed` / `403` /
  `could not read username` 等信号，直接给出三种配法，而不是抛一行 git 原文。
- 三个发布脚本从 `_work/`（本该忽略、但历史上已跟踪）移到
  `SpiritScout/scripts/`，位置正了、也不会再被误当成临时文件。

## [1.0.1] - 2026-11-16

- **「提交经验」报 `git add 失败: hint: Disable this message…`**：不是凭证问题。
  上一版我给 `.gitignore` 加过 `experience-export/inbox/*.json`（当时以为那是
  合并完就没用的垃圾），可那正是「提交经验」写入的投稿目录——`git add` 被忽略
  规则拒绝，返回码 1，而 git 的 stderr 结尾恰好是那句
  「Disable this message with git config set advice.addIgnoredFile false」，
  看上去很像要配 GitHub 凭证，实际是路径被自己挡住了。
  两处修：删掉那条错误规则；`_git_ok` 识别「被 .gitignore 挡住」的情况，
  直接说明是哪个路径被忽略、该去检查哪条规则，不再把 git 的 hint 抛给用户。
- 本机删掉与本地大模型相关的 10 个脚本（`start-all` / `stop-all` / 两个 cmd /
  赛场教程 / `ensure_llm` / `start_range` / `stop_range` / 两个 bat），
  README 里对应的三行引用一并移除。`run-spiritscout.ps1` 的窗口标题去掉了
  `local model qwen-coder-7b` 字样（它本来只起控制台）。

## [1.0.0] - 2026-11-16

第一个正式版。从 0.48.3 到现在，把「自我进化」这条线真正接通了，并修掉一批
长期静默的缺陷。以下按影响排序。

### 会让功能悄悄失效的（都已修）

- **经验召回从来没生效**：`_attach_kb_guidance` 一直往 `plan.meta["kb_guidance"]`
  里写知识引导，但全仓库没有一处读它——控制台攒的几百条提炼洞察一条都没进过
  提示词，`experience.recall_limit` 这个配置项也从未被使用。修好后还挖出两个
  路径 bug：`KnowledgeStore` 只有私有 `_path`（`getattr(db_path)` 拿到空串，
  `Path("")` 变成 `.`）、知识库是**会话级**的而提炼经验是**工作区共享**的
  （按同级目录推永远落空）。现在注入成功会留 `agent.kb_guidance_loaded` 审计。
- **经验表按位置映射列**：补 `mode` 列后 `ALTER TABLE` 把它插在 `merged_into`
  之前，`ts` 的值被读成 `merged_into`，**所有经验都被判「已合并过」**，二次
  提炼、合并、absorb 三条链一起坏。改成按真实列名读。
- **技能模式过滤形同虚设**：`kb_search` 分两条路，只有兜底分支加了
  `filter_by_mode`；运行时 `resources` 必然存在，所以那段代码从没跑过。另外
  `enabled` 为 `None`（老条目没这字段）被当假值，整批技能被滤空。
- **仪表盘计价全显示「未知」**：`cost_usd = 0`（本地模型、免费额度）被当成
  「未计价」。0 是确定值不是「不知道」，14 次调用从 0/14 变成 14/14。

### 新能力

- **任务大类贯穿经验与技能**：`src` / `ctf` / `competition` 三类，经验表有
  显式 `mode` 列（老库自动补、默认 `ctf`），技能按技术领域映射到工作模式。
  两个页面都有筛选条与卡片标签，经验的大类可直接下拉改。含条数统计时
  「全部」固定显示总数、不随筛选变。
- **内置零依赖本地 MCP**（`local-files`）：目录浏览 / 读写 / 哈希四个工具，
  246 行标准库实现，`--root` 限定可访问目录、越界直接报错。官方 servers 是
  Node/TS，一个 filesystem server 要拖几十 MB `node_modules`，与「绿色、体积
  小」相反；而 MCP stdio 传输本质就是 stdin/stdout 上的 JSON-RPC 2.0。
  踩过 Windows `sys.stdout` 默认 GBK 导致握手崩在 `UnicodeDecodeError` 的坑。
- **MCP 页去掉 Exa 专属面板**：那块占了页面顶部、让人以为只支持 Exa。配置
  本来就是通用的（stdio / http / sse + 任意 command/url）。
- **经验库文件导入导出**：整库 JSON，导入按查重逐条写入。

### 界面

- 筛选条独立成行（不再和操作按钮挤在一起），药丸按钮 + 竖线分隔条数。
- 会话重命名按钮曾被 `button:not([class])` 撑成 32px 大方块，收到 22px 图标。
- 统计卡片不再跟着筛选变；可点击目标统一到 24px 触控下限；暗色 / 浅色次级
  文字对比度都过 WCAG AA。
- **改前端必须同步改 `index.html` 里的 `?v=` 参数**——这版踩过，浏览器一直
  加载旧文件的症状是「后端明明做了，界面上什么都没有」。

## [0.61.2] - 2026-11-16

- README 的「MCP 接入」一行同步到当前能力：三种传输 + 内置零依赖本地 MCP
  （`local-files`，`--root` 限定可访问目录，控制台里直接改 args 即可换目录）。

## [0.61.1] - 2026-11-16

- **内置本地 MCP 起了但工具进不来**，两个原因叠在一起：
  ① `sys.stdout` 在 Windows 默认 GBK，中文工具描述被写成 GBK 字节，MCP SDK
  按 UTF-8 解就抛 `UnicodeDecodeError`，连接断在握手阶段，报错只有一句
  「unhandled errors in a TaskGroup」，完全看不出跟编码有关——现在 stdin/stdout
  都显式 `reconfigure(encoding="utf-8")`。
  ② agent 的工具白名单里只有 `mcp__yakit__*` / `mcp__ida__*`，没有
  `mcp__local-files__*`，`_AgentMcpView` 按白名单过滤时把它整批滤掉了——
  现在五个 CTF 方向 agent 都加上了。
  实测通了：`mcp_search` 返回 `mcp__local-files__list_dir`，`mcp_call` 能列出
  目录、读出 `configs/system.yaml` 的真实内容。

## [0.61.0] - 2026-11-16

- **内置本地 MCP 服务**：`spiritscout.mcp.local_server`，零依赖单文件（只用
  标准库），跟着灵枢一起发。给四个工具：`list_dir` / `read_file` / `write_file`
  / `file_hash`，stdio 传输，端点就在本机。所有路径都被 `--root` 限死，越界
  直接报错不做静默钳制。刻意**不做**任意命令执行——那应该走灵枢自己的 sandbox
  通道，那里有审批与审计。
  为什么自己写：官方 `modelcontextprotocol/servers` 是 Node/TS，一个 filesystem
  server 要拖几十 MB 的 node_modules，与「绿色、体积小」相反；而 MCP 的 stdio
  传输本质就是 stdin/stdout 上的 JSON-RPC 2.0，标准库足够。
  控制台「MCP 接入」里 `local-files` 默认关，点一下启用即可（实测握手、工具
  列表、目录列举、越界防护全部正常）。
- **MCP 页去掉 Exa 专属面板**：那块 Exa 搜索配置占了 MCP 页顶部，让人以为这个
  页面只支持 Exa。删掉面板、`exa-settings.js` 及其引用；MCP 配置本来就是通用的
  （stdio / http / sse 三种传输、任意 command 与 url），现在页面上只剩通用部分。

## [0.60.0] - 2026-11-16

本版把「任务大类」这条线打通，并修掉几个长期静默的问题。

- **经验库有显式分类**：新增 `mode` 列（src / ctf / competition），老库打开时
  自动补列、默认落 `ctf`。经验页顶部有筛选条（全部 / SRC 渗透 / CTF 解题 /
  智能体竞赛），卡片上的大类是下拉框、切换即写库。「全部」的条数固定显示
  总数，不随筛选变。
- **技能按任务大类过滤**：技能库存的是技术领域（web / reverse / crypto），
  首页选的是工作模式，新增 `skill_modes` 做这层映射；技能页同样有筛选条与
  卡片标签。修了两个让过滤形同虚设的 bug：`resources` 分支从没走过滤、
  `enabled` 为 None 被当成停用。
- **经验召回真正生效**：`kb_guidance` 算了却从来没人读，现在注入提示词；
  同时修掉路径解析（`KnowledgeStore` 缺公开路径、知识库与会话库不同层）。
- **数据错位**：经验表按位置映射列，补 `mode` 后整体错位，`ts` 的值被读成
  `merged_into`，所有经验都被判「已合并过」。改成按真实列名读。
- **界面**：统计卡片不再跟着筛选变；会话重命名按钮从 32px 大方块收到 22px
  图标（被 `button:not([class])` 误伤）；筛选条独立成行。
- **仪表盘计价**：`cost_usd = 0` 是已知而非「未计价」，14 次调用不再全显示
  「未知」。
- **脚本缓存**：改前端必须同步改 `index.html` 里的 `?v=` 参数，这版踩过。

## [0.50.7] - 2026-11-16

- **会话重命名按钮被撑成大方块**：`polish.css` 有一条
  `button:not([class]) { min-height: 32px; padding: 5px 12px; }` 用来统一
  「面板里的普通动作按钮」。`#op-rename` 恰好没有 class，被这条规则命中，
  13px 的铅笔图标塞在 32px 高、左右各 12px 的大方块里——看着就是个空按钮。
  修法：给它加 `icon-btn` class 避开该规则，尺寸显式收到 22×22
  （`display: inline-grid` 居中图标、`min-height: 0` 覆盖全局值）。

## [0.50.6] - 2026-11-16

- **技能检索在真实运行里从来没被模式过滤过**：`kb_search` 分成两条路——
  `resources` 存在时走资源库，不存在时有兜底。我上一轮只给**兜底分支**加了
  `filter_by_mode`，而运行时 `resources` 一定存在，所以过滤代码从没跑过。
- **`enabled` 为 None 被当成停用**：资源库返回的技能多数没有 `enabled` 字段，
  `sk.get("enabled", True)` 在键存在但值为 `None` 时返回 `None`（假值），
  整批技能被滤空——kb_search 永远返回不了技能。改成只有明确 `False` 才算停用；
  技能页的「已停用」徽标同步修（之前所有技能都顶着"已停用"）。
- 实测：CTF 会话里 `kb_search("反调试")` 命中 3 条技能
  （competition-reverse-pwn / competition-web-runtime / ctf-reverse），
  模型回复里确实引用了它们。

## [0.50.5] - 2026-11-16

- **统计卡片里的「经验」数字跟着筛选变**：那一格用的是受 mode 过滤影响的
  `data.total`，一筛选主数字就变（选到 0 条的分类时直接显示 0，像库空了）。
  改成 `all_total` 固定显示总数，筛选时在下面补一行「筛选出 N 条」。

## [0.50.4] - 2026-11-16

- **「全部」的条数会跟着筛选变**：`countOf("")` 用的是受 mode 过滤影响的
  `total`，选到只有 0 条的类时「全部」也显示 0，看着像库被清空了。后端加
  `all_total`（不受筛选影响），两个页面的「全部」都改成用它；README 同步
  补上任务大类的说明。

## [0.50.3] - 2026-11-16

- **分类筛选条的样式重做**：上一版把四个按钮塞进 `resource-head-actions`，
  和「二次提炼 / 合并 / 刷新」挤在一行，视觉上分不清是筛选还是操作。现在
  独立成一条 filterbar（浅底 + 边框 + 左侧「任务大类」标签），按钮改成药丸
  形、条数用竖线分隔。技能页同一套视觉。

## [0.50.2] - 2026-11-16

- **前台看不到分类的真正原因**：`index.html` 引用脚本时带 `?v=` 参数，改了
  `experience.js` / `resources.js` 却没改版本号，浏览器一直加载旧文件——所以
  后端分类早就生效，界面上什么都没有。改成 `?v=20261116-modes`。
  **以后改前端必须同步改这个参数**，否则等于没改。
- **经验的大类可以改了**：卡片上的分类标签变成下拉框，切换即写库并刷新统计
  （实测：改成 src → `{ctf:559, src:1}`，改回 → `{ctf:560}`）。新增
  `PUT /api/experience/{id}/mode` 与 `ExperienceStore.set_mode`。

## [0.50.1] - 2026-11-16

- **经验表按位置映射列，加 mode 后整体错位**：`_normalize` 用
  `zip(_COLUMNS, row)` 按位置对列，而 `ALTER TABLE` 补的 `mode` 落在
  `merged_into` **之前**（`_MERGE_COLUMNS` 的插入顺序），于是 `ts` 的值被
  对到 `merged_into` 上——所有经验都被判成「已经合并过」，二次提炼、合并、
  absorb 三条链一起坏，25 个测试报错。
  改法：`_normalize` 优先用 `sqlite3.Row` 的真实列名，没有列名时才退回按
  长度截取；所有只读连接与 `_load_conn` 都设 `row_factory`；顺手去掉
  `_read_all` 里的 `tuple(row)`（转成元组又把列名丢了）。

## [0.50.0] - 2026-11-16

- **经验库有了显式分类**：新增 `mode` 列（`src` / `ctf` / `competition`），
  老库打开时自动补列、默认落 `ctf`——现有 557 条全部归入 CTF 大类。召回按
  大类排序：同类排前面，别的大类靠后但不丢弃。之前那版是拿标签猜，猜不准；
  现在是显式字段。
- **技能页有了分类筛选（前台可见）**：上一版只在后端按模式过滤，界面上看不
  出来。现在技能页顶部有一排按钮——全部 288 / SRC 渗透测试 181 / CTF 解题
  215 / 智能体竞赛 45，每条的卡片上也带分类标签。「全部」用后端总数而不是
  三类相加：web 技能既属 SRC 也属 CTF，相加会重复计成 441。
- 修了一个前端选择器冲突：技能页的筛选按钮原本用 `data-mode`，与首页任务
  卡片的 chip 撞名，点击会落到隐藏元素上。

## [0.49.3] - 2026-11-16

- **调度器拆出两个方法**：`_dispatch` 里的内嵌闭包 `_run_one` 提成
  `_run_task_entry`（单题执行与终态收敛），补位集合计算提成
  `_refill_candidates`（三类来源的纯计算）。`_dispatch` 复杂度 46 → 39。
  剩下的 39 是**本质复杂度**：持续竞赛的补位是个状态机（在途任务、规划、
  供给、回收、暂缓五路并发），再降得重构状态管理，风险高于收益，到此为止。

## [0.49.2] - 2026-11-16

- **经验召回接上了但读不到库**：上一版补了注入，可实际跑起来一条经验都没进去。
  两个路径 bug 叠在一起：① `KnowledgeStore` 只存私有 `_path`，没有公开
  `db_path`，`getattr(kb, "db_path", "")` 拿到空串，`Path("")` 变成 `"."`；
  ② 就算拿到了，知识库是**会话级**的（`sessions/<id>/kb.db`），而提炼经验是
  **工作区共享**的（`.spiritscout/experience.db`），按同级目录推永远落空。
  修法：`KnowledgeStore` 暴露 `db_path`；召回侧沿祖先目录往上搜 experience.db。
  实测后 `agent.kb_guidance_loaded` 出现，6 条经验、726 字进提示词。
- 这类失败原本是**静默**的——路径不对就是空列表，日志里看不出任何异常。
  现在注入成功会留审计事件，下次再断能直接从日志看出来。

## [0.49.1] - 2026-11-16

- **经验召回从来没生效**：`_attach_kb_guidance` 一直往 `plan.meta["kb_guidance"]`
  里写知识引导，但**全仓库没有一处读它**——控制台「经验」页攒了 546 条提炼
  洞察，一条都没进过提示词，`experience.recall_limit` 这个配置项也从未被使用。
  现在补上注入：`_kb_guidance_message` 把提炼经验、猎取模板、核验要点渲染成
  一条 system 消息；同一路线只渲染一次（每轮重算会打碎稳定前缀，prefill 全废）。
  注入内容只给「踩过的坑与核验面」，不给步骤序列——怎么走到验证点仍由执行者
  按现场证据决定。
- 提炼经验按任务模式优先（`read_recent(mode=...)`）：命中当前模式的排前面，
  通用条目照常带上。经验的跨模式复用比技能实在（「命令退出码不代表绕过成功」
  在 SRC 和 CTF 都成立），所以不做硬过滤。

## [0.49.0] - 2026-11-16

- **技能按任务模式分类**：技能库存的是技术领域（web / reverse / crypto …），
  而首页选的是工作模式（SRC 渗透 / CTF 解题 / 智能体竞赛），两者不是一对一。
  新增 `resources/skill_modes.py` 做这层映射，`kb_search` 只把当前模式用得上的
  技能放进检索池：内置 206 条里 SRC 拿 167 条、CTF 拿 137 条、竞赛拿 142 条
  （竞赛 = CTF 池 + competition 专属，因为竞赛题方向仍是 CTF）。映射在运行时算，
  不改一万多行的 `configs/skills.yaml`（改它会把注释冲掉）。模式未知时不筛——
  筛错比多给贵。
- **经验库支持文件导入导出**：控制台经验页新增「导出文件 / 导入文件」。
  导出整个库为一份 JSON（含脱敏）；导入按库内查重逐条写入，重复的跳过并
  回报原因（duplicate / similar / empty）。最多 5000 条、8 MB，只读
  insight/context/tags/source_model，不执行文件里的任何内容。
- **仪表盘计价不再全显示「未知」**：`cost_usd` 是账本里的确定值，本地模型和
  免费额度就是 0——0 不等于「不知道」。只有压根没有该字段才算未计价。同一条
  数据修复后 `priced_calls` 从 0/14 变成 14/14。云端模型也补了真实单价
  （DeepSeek Flash 档），费用估算不再是空的。
- **启动器改端口后直接进主界面**：`start-local.ps1` 在前台阻塞跑服务，之前只
  打印地址要自己复制。现在后台等端口真能应答再打开浏览器（`-NoBrowser` 可关）。
- 删掉上一版加的「跳到主内容」链接（用户反馈它弹出来干扰阅读）。

## [0.48.4] - 2026-11-15

- **会话 token 显示的是全场累计**：一道 50 秒解完的题显示 1.33 亿 token。
  根因是运行汇总里写的用量快照来自网关恢复的**共享账本**（全场 2266 次调用），
  而 `session_usage` 拿它当会话总量。现在 fallback 也按审计里的 `call_id`
  过滤，总量按留下的重算——同一条会话从 1.33 亿回到 8.7 万。
- 界面一致性：可点击目标统一到 24px 触控下限（仪表盘/经验页的文字按钮、
  会话列表的操作图标）；暗色 `--ink-3` 3.77→5.0、浅色 3.45→4.6，两套主题
  的正文与次级文字都过 WCAG AA；8 套空状态的颜色与字号收敛到同一套。
- 桌面端兜底页的次级文字色与 web 的 `--ink-3` 对齐；兜底页整体跟随系统
  暗色主题（暗色桌面上不再弹一张白卡）。
- **键盘可达性**：加「跳到主内容」链接——SPA 侧栏有六个按钮，键盘用户
  不跳过它得按六下 Tab 才到正文。
- **代码结构**：`_apply_competition_decisions` 从 73 行拆成 5 个方法
  （retain / retry / defer / 平台回收各归各），主函数 18 行，复杂度 21 → 6。
  行为由既有测试保证，拆分前后 1609 测试全过。

## [0.48.3] - 2026-11-13

- **经验提炼可开关**：新增 `experience.distill_enabled`（默认开）。关掉后解出 Flag
  不提炼、会话收尾不提炼，经验库原样不动（已入库的照常召回）；手动提炼不受影响——
  那是你自己点的。控制台「经验」页头部加了开关，改完即时生效，不用重启。
  写回 `system.yaml` 时只替换这一个键，同文件里的中文注释与手写值全保留。
- **模型调用超时 900 → 240 秒**：本地单槽端点正常一次 20~60s，而端点假死时
  agent 会干等满 900 秒才熔断——实测一次会话卡了 7 分钟、tokens 始终为 0，
  看着像"agent 死了"，其实是推理服务无响应、调用还在排队。收紧到 240 秒后，
  配合已有的熔断器（熔断期内立刻失败）能在几分钟内止损而不是一刻钟。
- **Flag 出处校验**：`submit_flag` 登记前要求该值**逐字出现在某个工具输出里**，
  否则拒收并提示去读那个文件。挡的是实测幻觉——模型读到 hint「flag in
  ffffllllaaaagggg」，直接把那个**文件名**拼成 `flag{ffffllllaaaagggg}` 登记，
  而靶机从没吐过这个值。只在「确实跑过工具」时核对：一次没执行就提交的
  （纯推理题、测试桩）不拦。

## [0.48.2] - 2026-11-12

- **报错要点前置**：Qwen-7B 在 `IndexError` 后反复重发同一条命令、不改代码，
  烧掉 42 万 token 的直接原因找到了——完整 stderr 三千字符，报错类型和出错行
  埋在中间，7B 模型抓不住重点。新增 `_stderr_digest`：从 traceback 提炼
  「报错要点：IndexError: ... ← 第 17 行：源码」放在回灌文本最前面，
  完整 traceback 仍保留在后。覆盖链式异常（取最内层帧）与混合输出
  （取最后一次 traceback），无 traceback 的 stderr 不动。
- **模型清单支持动态切换**（本机实测配置）：LM Studio 加载
  `google/gemma-4-12b-qat`（16384 窗口）进入命名链首位，
  `qwen2.5-coder-7b-instruct` 退居备胎；LM Studio 的 Qwen3.5 模板对
  system 位置的强校验由 0.48.1 的网关合并兜住。
- **启动器退出即关窗**：`run-spiritscout.ps1` 里 python 退出后窗口自动关闭
  并显示退出码——重启时旧窗口不再残留成「弹出来什么都没干」的空壳。

## [0.48.1] - 2026-11-12

- **第二条 system 在 LM Studio 上全炸**：CTF 求解器把常驻材料块作为第二条
  system 消息插进消息列表，Qwen3.5 聊天模板（LM Studio 强制）只允许 system
  出现在开头，直接抛
  「System message must be at the beginning」——llama-server 对此宽容所以
  qwen 能跑，换 LM Studio 跑 bonsai 后 16 连败。网关层新增
  `_merge_stray_system_messages`：发请求前把所有非首位的 system 并进第一条
  （材料一条不少，只是并进主 system 文本末尾），对所有供应商生效。
- **停会话后后台提炼炸审计**：会话被停或删除后，经验提炼才收尾，写
  `experience.distill` 审计时目标目录已经不在，`FileNotFoundError` 从后台
  任务里冒出来，事件循环报成 `Task exception was never retrieved`，控制台看着
  像服务出错。`_background_distill` 现在兜住异常（`CancelledError` 仍上抛），
  把失败写回提炼快照并留一行 warning——文档里写着「只吞掉不冒泡」，代码里
  其实只有 `try/finally`，这次补上了。
- **整页视图不再是卡片**：项目、经验、用量、MCP、技能这五页的容器被套进了
  卡片样式（`background` + `border` + `box-shadow`），整个主区像被框在盒子里。
  `.resource-page` 已从 `polish.css` 的卡片规则里摘出——它们本来就占满主区，
  页内卡片各自有边框，外面那一圈是多余的。
- **浏览器断开不再刷 traceback**：关标签页、切网络或客户端强断时，Windows
  asyncio 会在 `_call_connection_lost` 回调里抛
  `ConnectionResetError: [WinError 10054]`，控制台看着像服务崩了。新增
  `platform_support.quiet_event_loop_errors()`，只对
  `ConnectionResetError / ConnectionAbortedError / BrokenPipeError` 静默，
  其余异常照旧走默认处理器。
- **输出保底 128 → 512**：`OUTPUT_FLOOR_TOKENS` 原来只留 128 token，模型的多行
  脚本每次都在 `for ...:` 的缩进块开头被切断，落成 `IndentationError`，于是它
  判断「算法写错了」回头重读源码。工具调用连 arguments 通常就要 200~600
  token，512 才够用。
- **重复调用拦截时指向报错**：模型拿到 `IndexError` 之后会把同一条命令原样重发
  十几次（看起来像死锁）。现在拦截提示会看上一次的退出码：报过错就明说「报错
  来自代码本身，照原样重发只会得到同样的错，先把报错那行改掉」。
- 本机实测配置同步：`context_window` 16384 → 32768、`max_output_tokens`
  3072 → 4096，`llama-server` 用 `-c 32768`；采样改 `--temp 0.45 --top-p 0.9
  --repeat-penalty 1.15`（原 0.2 / 0.95 / 1.05 更容易在同一个错误上反复生成
  同样的内容）。启动脚本加 `chcp 65001` + UTF-8 输出编码，控制台不再乱码。

## [0.48.0] - 2026-11-12

本地小模型跑真实赛题的四个现场死因逐个封死：附件看不见、正文调用认不回、
重复动作空转、差几十 token 撞窗口。Qwen2.5-Coder-7B（本机 llama.cpp，16k 窗口）
从「10 个任务全部一轮收尾、一步没走」变成「读源码 → 跑脚本 → 打印中间值」。

- **附件发现不再依赖赛题清单**（`ctf/agents.py::_attachments_of`）：用户直接建会话
  拖附件时 `challenge["attachments"]` 是空的，工具于是回答「本题没有附件」，
  模型转头反复问用户材料在哪。现在清单为空就扫 `workspace/attachments`，
  两条来源都不存在才算没有附件。
- **嵌套 JSON 的工具调用也能认回来**（`agents/inline_calls.py`）：原来的非贪婪
  `\{.*?\}` 在 `arguments` 里第一个 `}` 处截断（`ask_user` 带 `options` 数组时必现），
  解析失败 → 判成「没有工具调用」→ 路线收尾。实测 10 个任务全部这样死在同一句
  `ask_user` 上。现在先整块取 fenced 内容再扫平衡对象，一格里多个调用也认；
  被输出上限截断的（连 ``` 都没闭上）按括号栈补全，但停在 `command`/`code`/`flag`
  这类内容值上就放弃——半条命令执行比不执行更糟。
- **同一条调用不再无限重试**（`_repeat_guard`）：`cat attachments/base64.c` 连做 19 遍、
  每次把同一份源码重新塞进上下文，压掉别的观察，下一轮更觉得没读到。现在同参数
  第 3 次起不再执行，回灌「已经读过、换动作或给结论」。`steering_feedback` 同样
  受管（指令 id 过期时实测连发 24 次空回执）。
- **换措辞重问同一个问题也收敛**（`ask_user` 总次数上限）：按内容去重挡不住
  「确认解题方向？」的 8 种写法，一条路线最多真正转交 3 次，之后自行决策并在
  结论里写明不确定点。提示里同时说明：材料齐全时不必为确认思路提问。
- **同一份输出不回灌第二遍**（`_dedupe_output`）：换个写法读同一份材料（`cat` 之后
  `head -n 400`）输出逐字相同，指纹相同只留一行提示，原文仍在历史消息里。
- **题目材料进常驻 system 消息**（`_materials_message`）：工具结果会被上下文压缩折叠，
  而附件源码是本题常量；折叠之后模型的处境是「以为自己没读过」，于是再 `cat` 一遍，
  读完又被折叠。现在源码类附件（按后缀白名单，二进制不读）在每回合的 system 消息里
  常驻，并附上该文件的**循环结构清单**（行号 + 循环头）——7B 面对「已观测事实 1. 附件
  内容」这种复述式交差时，结构清单是唯一能把它拉回算法本身的东西。材料占用先从压缩
  预算里扣掉，否则压到刚好塞满再加材料，实测又会撞 8 次 400。
- **没动手就交总结不算结论**（`no_execution_nudge`）：一次 shell/python 都没跑就写出
  「已观测事实」，不是调查结束。推回执行（带工具调用格式样例），最多 4 次后按无结论
  收尾。实测这是本地模型最顽固的一种交差方式：材料一进上下文就写报告。
- **估算余量收紧到 18%**（`gateway/context.py`）：服务端 tokenizer 对中文和代码比离线
  估算多算约 13%。本机实测「请求 16425 token、窗口 16384」——只超 41 个就把整条
  路线判成「模型调用全链失败」。余量 12% → 18%，下限 256 → 512。
- 新增测试：`tests/test_ctf_attachment_discovery.py`、`tests/test_ctf_repeat_guard.py`；
  `tests/test_inline_tool_calls.py` 补嵌套/多调用/截断修复四例，
  `tests/test_gateway_output_clamp.py` 补「低估 13% 仍不超窗」一例。

## [0.47.9] - 2026-11-12

让没经过函数调用微调的本地模型也能真正解题：工具调用接得住、附件读得到、
上下文不再撞墙。用 Qwen2.5-Coder-7B（本机 llama.cpp，16k 窗口）实测做出
西湖论剑 2021 IoT 逆向题（自定义字母表 base64），flag 由脚本自己算出。

- **正文里的工具调用照常执行**（`agents/inline_calls.py`）：本地模型常把
  `{"name": ..., "arguments": {...}}` 当正文写出来（```json / `<tool_call>` / 裸 JSON）。
  按协议解析只会得到「这一轮没有工具调用」，于是整条路线被判定为调查结束——
  实测 8 条路线全部死在第 1 回合、一步没走。现在从正文里认回这类片段并当真正
  的工具调用执行（认不准就不认：必须有 name 字段）。
- **沙箱路径按 host shell 改写**（`tools/sandbox.py`）：Git Bash 是 MSYS，`C:\x`
  与 `/C:/x` 都不认，只有 `/c/x` 才算路径。模型看到的 Windows 路径写进命令后
  一律 No such file；实测一条路线 57 条 shell 调用全栽在这上面。执行前统一改写，
  Python 侧反过来把 `/c/...` 还原成 `C:/...`；执行结果里同时给出两种写法。
- **附件在工作目录里直达**：`sandbox/<题>` 下加 `attachments/` 入口（软链，失败退
  目录联接），`cat attachments/xxx.c` 直接可用；每条执行结果都写明附件真实位置。
- **文本附件的正文直接给模型**（`tools/builtin.py`）：源码/配置/脚本类附件不再只给
  magic 和零散字符串，而是附带正文节选（默认 8000 字符、按整行截断）。解题材料
  就是源码本身，只给字符串样本等于让模型凭空猜算法。
- **长跑不再撞 16k 窗口**（`gateway/context.py`）：历史整理从「一遍温和节选」改成
  三档递进（400/250 → 120/80 → 60/0，最后连旧工具参数一起折叠），仍压不进窗口时
  整组丢弃最旧的工具往返（成对删，不留孤儿 tool 消息），并记 `model.history_trimmed`。
  实测第 44 回合仍会 `ContextWindowExceededError` 把整条路线报废。
- **CTF/竞赛模式可省略 `action`**：这两个模式所有工具操作本来就预授权，漏报行为类别
  不该让执行整条卡死——缺省按 analysis 执行并在结果里标明；SRC 模式仍然强制要求
  （那里 action 是审批链的输入）。
- **解题提示补上逆向方法论**：把关键算法逐行翻成脚本、先单独跑「生成常量/查表」那
  一段并打印核对、空步进循环（`for (i = 0; i < 20;)`）必须用 while、源码函数是加密
  方向所以解密要做逆运算。小模型一次写「翻译 + 求解」必错，分段就对了。
- 新增测试：`tests/test_inline_tool_calls.py`、`tests/test_sandbox_path_normalization.py`、
  `tests/test_file_analyze_text.py`、`tests/test_context_window_trim.py`、
  `tests/test_ctf_ask_user_dedupe.py`。

## [0.47.8] - 2026-11-12

模型端点挂掉时不再「装作还在干活」：会话会明确失败，而不是无限空转堆任务。

- **修第 2 回合必挂的 `UnboundLocalError`**：决策通道带 `preserve_context=True` 时会跳过
  条件导入，`clamp_output_tokens` 变成未定义局部变量，于是每一轮都报「模型调用全链失败
  （主备均不可用）: cannot access local variable 'clamp_output_tokens'」——用户看到的
  是会话永远停在第 2 回合。现在它在函数顶部无条件导入。
- **输出上限按窗口收口**（`gateway/context.py`）：调用前按 `窗口 - 输入估算 - 安全余量 - 输出地板`
  压一次 `max_tokens`，本地 4k/8k 窗口不再因为「输入 + 想要的输出」超窗直接抛
  `ContextWindowExceededError`；窗口不够时先保证有输出地板（128 token），让这一轮能说话。
  安全余量取估算输入的 12%（下限 256）：本机实测「估 8.1k、真 8.57k」一样会撞 400。
- **工具参数被截断时先回灌、再放大预算**：模型把工具参数写得比额度长时，llama.cpp 直接
  500（`Failed to parse tool call arguments as JSON`）。协议层先回灌「截断、未执行」重发
  一次；仍失败则由网关把输出预算翻倍重发一次，不再把整轮判死。
- **同一个问题不再重复打搅用户**（`ASK_USER_REPEAT_LIMIT`）：同一条路线里重复问同一句时
  回放上次答复并提示「用工具推进」，到这个次数后拒绝继续提问。本机实测一条路线能
  「问一句 → 得到答复 → 再问同一句」空转十几圈、烧掉几十万 token 而一步没走。
- **端点健康熔断**：连续 3 次全链失败后熔断 30 秒，期间调用立刻抛
  `ModelUnavailableError`（不再排队等 300 秒硬超时）；解题 Agent 拿到这条异常直接上抛，
  不再「下一回合重试」。以前模型挂掉后规划层把每一轮都记成「调查了一次」，任务越堆越多、
  会话永远到不了终态（本机实测 4 任务 / 19 分钟空转）。熔断只针对端点不可用，预算仍然
  只计量不熔断，也没有恢复回合顶。
- **小通道超时跟着配置走**（`web/sessions.py`）：模式路由、平台档案抽取、范围提问这些小
  调用不再写死 30/45/60/90 秒，统一取 `gateway.request_timeout_seconds`（下限 30 秒），
  同时给它们各自的 `max_tokens`。本机慢模型（实测 34 tok/s 的 27B）不再因为 90 秒硬顶
  把会话卡在 `platform_profile` 阶段、token 一直是 0。
- **不再白跑一次平台档案抽取**：任务描述里没有平台/接口文档线索（`ctf`、`flag`、`附件`
  这类纯题目文本）时跳过这次 LLM 抽取，只留一条
  `decision.change/platform_extract_skipped` 审计，省掉一次注定失败的大调用。
- **LiteLLM 不再出网抓价格表**：导入网关时设 `LITELLM_LOCAL_MODEL_COST_MAP=True`。
  以前每次进程启动都要访问 `raw.githubusercontent.com` 三次，离线/内网环境白等十几秒
  还往日志里写一堆 SSL 报错。
- 新增测试：`tests/test_gateway_output_clamp.py`（含真实本地 HTTP 端点校验实际下发的
  `max_tokens` 与截断后的预算放大）、`tests/test_gateway_breaker.py`（熔断触发、熔断期
  快速失败、成功清零）、`tests/test_ctf_ask_user_dedupe.py`（重复提问折叠与上限）。

## [0.47.7] - 2026-11-11

桌面版不再因为「内嵌浏览器起不来」就把界面判死刑。

- **不再弹「缺少内嵌浏览器组件」**：以前只要 WebView2 初始化失败（最常见的原因是上一次的
  `msedgewebview2.exe` 没退干净，profile 被独占 0x800700AA），就会弹一个说「这台机器缺
  WebView2 运行时」的对话框——那多半是误判，而且用户真正要的是页面。现在启动前先探测运行时
  是否真的存在，失败原因按 HRESULT 翻译成人话，窗口里换成一张跟控制台同色的兜底卡片，
  控制台同时用系统浏览器（Edge `--app=` 独立窗口）打开，界面还是那份页面，排版样式完全一致。
- **浏览器数据目录三级自愈**：常用 profile → 带进程号的兄弟目录 → 临时目录，每一级都用新控件
  重来一次（失败过的控件再初始化只会甩 `E_UNEXPECTED`）。以前第二步还在用同一份被占用的
  目录，所以「自愈」从来没成功过。
- 兜底卡片上有「再打开一次 / 重试内嵌浏览器 / 退出」，重试成功就切回窗口里显示。
- 构建冒烟不再初始化浏览器：CI 构建机没装 WebView2 时，`--smoke` 会把「窗口起来了」判成
  失败（看着像 exe 编坏了）。冒烟只验窗口本身，浏览器那条路留给真启动。
- 新增 `SPIRITSCOUT_WEBVIEW_DEBUG_PORT`：给 WebView2 开一个 CDP 口，开发时能用 Playwright
  连上真窗口量字号、圆角、有没有横向溢出，不必拿 `file://` 打开同一份 HTML 去猜（WebView2 的
  字体回退与缩放和外面不一样）。
- 清掉仓库里 1.2 GB 用不上的目录：测试泄漏的 1441 个 `tmpXXXXXXXX`（86 MB）、`dist` /
  `dist-portable` / `dist-single`（已发布产物）、`_build-out`、`灵枢桌面版-lib`、
  `.tools/chrome-mcp` 的 npm 缓存、`build`、`__pycache__` 与 ruff 缓存。
- 新增 `scripts/clean_temp_dirs.py`：扫掉测试临时目录残留（`--dry-run` 可先看），`.gitignore`
  同步加了对应规则——Windows 上 `TemporaryDirectory` 清理常被占用句柄挡住，跑一轮能留上千个。

## [0.47.6] - 2026-11-11

外壳三张页（启动、报错、设密码）不再自己写样式，改成构建时把控制台的 `base.css` +
`polish.css` 拼进窗口；控制台按宽度分档自适应，用量/项目/经验/设置/本地工具的页面骨架
统一到仪表盘、编队那套尺寸上。

### 外壳与 web 同步

- `launcher/ui/shell.css` 是构建产物：`build-desktop.ps1` 把 `base.css` + `polish.css` +
  新增的 `launcher/ui/shell-pages.css` 顺序拼起来，作为 `app.shellcss` 嵌进 exe；
  `SpiritScoutDesktop.cs` 用 `{{SHELL_CSS}}` 占位符注入，页面自己一个色值都不写。
- 启动页/错误页/密码框的卡片、按钮、输入框、焦点圈、滚动条、暗色规则全部来自 web 端：
  浅色 `#f6f8fa` 底、白卡片 8px 圆角、`#0969da` 主按钮，暗色跟随 `prefers-color-scheme`。
- 启动页改成控制台同款品牌头（`灵枢·SpiritScout` + 等宽小字副标），原来的琥珀色图标
  去掉，跟 favicon/窗口图标统一。

### 自适应

- 窗口壳：`body.shell` 改成 `safe center` 居中 + 可滚动，窗口比卡片矮时不再上下截断；
  520px 以下按钮竖排满宽，560px 高以下收紧内边距并隐藏提示行。
- 控制台新增三档：861–1080px 收窄侧栏到 `clamp(184px, 20vw, 216px)`、正文内边距 18/20px；
  ≤860px 导航横排一行、`#app` 单列、内边距 14px；≤560px 再收一档字号与间距。
- 窄屏顶栏固定保留「设置 / 主题 / 退出」那一行，不用先展开会话列表才点得到。

### 页面骨架对齐

- 用量、项目、经验、设置、本地工具的标题统一 `19px/600` + 一行 12.5px 灰说明，
  跟仪表盘、编队一致（原先分别是 22px/600、22px/700）。
- 卡片统一 9px 圆角、1px `#d8dee4` 描边、18–20px 内边距；用量统计数字回到等宽字体；
  用量表头改 11px 标签、单元格 10px 12px 内边距；文件夹卡、智能体卡、首页模式卡同圆角。
- 全局按钮圆角规则放行 `.pfolder` / `.acard` / `.home-mode-card`，整张卡不再被按 6px 处理。

### 测试

- 新增 `PageChromeTests`、`ShellCssSyncTests`：断言页面不含硬编码颜色、壳样式由构建拼装、
  分档断点齐全（含「861–1080 不能覆盖单列」这条回归）。
- `test_ui_pages_are_light_and_offline` 改为断言 `{{SHELL_CSS}}` 与「不许自带颜色」。

## [0.47.5] - 2026-11-11

### 优化

- **桌面版的按钮、输入框跟 web 控制台对齐**：启动页、出错页、设置管理员密码都用控制台那套令牌
  （`#f6f8fa` 底、白卡片、1px `#d8dee4` 边框、8px 圆角、蓝色主按钮 `#0969da`，不再有琥珀/绿两套配色）；
  按钮统一 32px 高、6px 圆角、13px/500，输入框同高同圆角，聚焦是「主色边框 + 3px 软光」。
- **控制台原生控件收口**：`select` 去掉系统箭头改成自绘（32px 高、6px 圆角），`checkbox`/`radio`
  自绘成主色方块加勾，文件按钮、`range`、`search` 一并对齐；`base.css` 的 7px、`home.css` 的 9px、
  各组件零散的 4/5/8px 圆角与内边距都收回一套几何（圆形发送键保留原样）。
- 登录页同步圆角与焦点圈。
- **用量页适配**：十列宽表改成在自己那张卡里横向滚，不再把整页顶出横向滚动条；
  窗口窄于 1100px 时收起「缓存命中 / 新增输入」两列（它们是「输入」的拆分，页面会补一句说明），
  900px 以下再收紧内边距、缩模型列、让「最近一次」换行。
- **窗口尺寸按屏幕收**：默认 1360×880，小屏笔记本（1366×768）会按工作区收成放得下的尺寸，
  最小尺寸也跟着屏幕走，不会再顶到屏幕外面。

### 修复

- 设管理员密码不再弹黑色控制台窗口：改成窗口内的表单（用户名 / 密码 / 再输一次，回车提交、Esc 返回），
  写入结果原地回显。
- 焦点在网页里时窗体收不到按键：`F5` / `Ctrl+Alt+O·L·P` 改成注入脚本转消息，网页内也生效。
- 构建冒烟与用户正开着的窗口抢 WebView2 数据目录（`0x800700AA`）：冒烟改用独立 profile，
  也不参与单实例互斥；需要时可设 `SPIRITSCOUT_WEBVIEW_DIR` 指定目录。

## [0.47.4] - 2026-11-11

窗口不该像个控制台面板。这一版把它改成「打开就是要用的东西」：没有工具栏、没有日志
输出区，双击之后自己起服务、自己进控制台，只有真出环境问题时才换一页说清原因。

- 打开即用：窗口里只剩一个铺满的内嵌浏览器。启动流程自动跑完——亮启动页 →
  （单文件版）解运行时 → 确认解释器能 import → 起服务 → 换成控制台，全程不用点按钮；
- 不再有黑页：窗口底色、启动页、错误页统一浅色（`#f6f7f9`/白），WebView2 的
  `DefaultBackgroundColor` 也设成浅色，首帧不再闪一块黑板；
- 启动页/错误页做成 `launcher/ui/splash.html`、`error.html`，构建时以 `/resource`
  嵌进 exe（不落盘、不联网）：启动页有标志、进度条和一行会自己更新的状态；
  环境不对时换成错误页，写明原因并给「重试 / 打开日志目录 / 用浏览器打开 / 退出」；
- 原来的九个按钮拆掉，功能留成快捷键：`F5` 刷新、`Ctrl+Alt+O` 用浏览器打开、
  `Ctrl+Alt+L` 日志目录、`Ctrl+Alt+P` 设管理员密码；
- 偶发环境问题的两处加固（对应「别的机子上偶发环境配置错误」）：
  - WebView2 用户数据目录被上一份进程占住时报 `0x800700AA`，以前就是一片空白窗口；
    现在把这份 profile 挪到 `webview2.broken-<时间>`、重建控件、用干净目录再起一次，
    还不行才退到临时目录，最后才提示；
  - 窗口被强杀/崩溃会留下占着端口的 `python -m spiritscout`，下回启动莫名换端口；
    现在启动前按 `%LOCALAPPDATA%\SpiritScout\server.pid` 把上一次那个收掉，正常关闭时清掉；
  - 同一个程序只允许一个实例：第二次双击只把已有窗口叫到前面（WebView2 的用户数据
    目录本来就独占，开两个必然有一个起不来）。
- 实测（本机 1360×880 窗口截图取色）：启动页近黑像素 1.87%、琥珀标志 5,322 像素；
  控制台页 2.46% 近黑、5,013 个蓝色界面像素——没有整屏黑；从双击到控制台 8 秒，
  关窗口后端口立即释放、无残留 python 进程，重复双击只出现 1 个窗口 1 个进程。
- 测试：1,463 → 1,471。

## [0.47.3] - 2026-11-11

标题栏和任务栏的图标其实一直是 WinForms 的通用图标——上一版只把图标嵌进了 exe，
而 `Form.Icon` 不设就不会去用 exe 里那份，所以看上去"图标根本没改"。

- 窗口构造时 `ApplyAppIcon()`：先读构建时嵌进去的 `app.icon` 资源（就是把
  `static/favicon.svg` 画出来的那张 `launcher/icon.ico`），拿不到再从 exe 资源抽；
- `build-desktop.ps1` 除了 `/win32icon:`，同时 `"/resource:<icon.ico>,app.icon"`，
  窗口、任务栏、Alt+Tab 与浏览器标签页用同一张图；
- 实测：新 exe 起来后对窗口发 `WM_GETICON`，32×32 取到的中心是 `#faf9f6`、
  底边 `#a4681e`，和 favicon.svg 一致；
- 测试：图标用例 13 → 15（`ApplyAppIcon` 与 `app.icon` 资源各一条）。

## [0.47.2] - 2026-11-11

升级单文件版不再丢配置：新版本会解到新的运行时目录（目录名带载荷指纹），而模型密钥、
会话、知识库、用量统计都在上一份运行时的 `.spiritscout` 里。以前升一次版本就等于
「配置和记录清零」，用起来像环境配置出错。现在解压完成、自检通过之后，启动器会把
同目录下最新的一份 `.spiritscout` 复制过来（新目录里还没数据时才做），日志写一行
「已把上一次的配置与数据带过来」，搬不动时也只降级为提示，不影响启动。

- 桌面版图标换成网页标签页那一个：`launcher/icon.ico`（16/24/32/48/64/128/256 七档）由
  `launcher/make-icon.py` 从 `static/favicon.svg` 画出来，构建时用 `/win32icon:` 嵌进 exe；
  任务栏、标题栏、资源管理器里看到的和浏览器里是同一个标志。
- 实测：把旧运行时的 `.spiritscout` 保留、换新 exe 首启后，密钥与历史会话仍在；从 exe 里
  抽出的图标中心像素 `#faf9f6`、底色 `#a4681e`，与 favicon.svg 一致。
- 测试：启动器 41 → 44，图标 9 → 13。

## [0.47.1] - 2026-11-11

修一个**只在装到别的目录时才现形**的硬伤：参考知识库的种子模块被杀软/EDR 按内容
清理，首页与经验页直接 500。顺手给安装产物加了自证完整的能力。

### 修复

- **`knowledge/seed.py` 拆成「代码 + 数据」**：原来 6 万字的 ATT&CK 战术映射、SRC
  战法、报错指纹都写成内联字面量，装到 `%LOCALAPPDATA%` 之后被本机安全策略整份删掉
  （实测导入报 `OSError: [Errno 9] Bad file descriptor`，随后文件消失；同样的字节
  放在仓库目录里没事）。现在资料在 `knowledge/data/seed.json`（106 KB），`seed.py`
  只剩 3 KB 加载逻辑——同名文件重放测试里已经从「导入即被删」变成「导入通过、文件还在」。
- **`seed_rows()` 容错**：数据文件缺失、损坏、只写了一半时返回空表，不再抛异常。
  知识库为空还能用，抛异常会把整个控制台带下去。
- **`SEED_VERSION` 惰性加载**：`knowledge/__init__` 不再在模块顶层 import 种子，
  可选件缺失时 `import spiritscout.knowledge` 照常成功，只有真想读版本号才报错。

### 新增

- **运行时清单自证**：`build-single.ps1` 生成 `runtime.manifest.tsv`（`<大小>\t<路径>`，
  约 2 万行）并打进载荷；`BundledRuntime` 解完先按清单核对，缺文件或大小不符就删掉
  重解，报错里直接点名是哪几个文件（提示「可能被杀毒软件清理」）。
- **启动前哨兵检查**：`.ready` 标记在、但 `web/app.py`／`seed.py`／`seed.json`／
  `litellm` 任一缺失，判定运行时损坏，自动清掉重解——不再出现「窗口正常、首页 500」。

### 桌面版（双击即用）

- **单文件版解压失败不再「假装成便携版」**：原来失败后会把单文件标记关掉，走 `desktop.json`
  分支，最后弹一句「desktop.json 指向的解释器不存在」，用户以为还得自己配环境。现在留在
  单文件模式里，状态栏直说「内置运行时没解开」，修复按钮变成「**重试解压**」，占位区写清
  常见原因（杀毒拦截 / 磁盘空间 / 目录不可写）。
- **子进程不再继承宿主机的 Python 环境**：`PYTHONHOME` / `PYTHONPATH` / `PYTHONSTARTUP`
  一律清掉，`PYTHONNOUSERSITE=1` 保留。实测把这三个变量指向不存在的目录、PATH 里剔掉
  Python 之后，单文件版照样 24 秒解完就绪。
- **只拷了窗口壳时给人话**：834 KB 的 `spiritscout-desktop-*.exe` 找不到内置解释器时，日志
  直接说明「这只是窗口壳，运行时得跟着一起放；嫌麻烦就下 single 版」。
- **缺 WebView2 时的提示**：状态栏改成「缺内嵌浏览器组件：点『用浏览器打开』照样能用」，
  并在日志里给出组件名，不再只留一行异常。
- 实测：干净机器首启 24 秒（322 MB / 19,917 个文件，按清单核对后才落 `.ready`），
  二启 **0.8 秒**；手动删掉 `knowledge/data/seed.json` 后重启，自动识别损坏、重解并恢复。

### 界面

- **配色回到 Web 常规**：暖纸 + 琥珀（`#f2f1ed` / `#a4681e`）换成中性浅灰 + 白卡片 + 蓝主色
  （`#f6f8fa` / `#ffffff` / `#0969da`，深色对应 `#0d1117` / `#161b22` / `#2f81f7`），
  基色改在 `base.css` 的令牌里，全站一处生效，深浅两套都换过；`theme-color` 与登录页同步。
- **polish.css 重写成「标准化层」**：去掉渐变按钮、卡片悬浮位移、侧栏渐变、毛玻璃遮罩、
  分节装饰线这些花活，改成最普通的 Web 惯例——实心主按钮 + 1px 边框 + 8px 圆角、
  统一间距刻度、表格吸顶表头与 1px 分隔线、焦点圈 3px、滚动条 10px 细条。
- **补掉悬空变量**：`--ink-1` / `--danger` / `--card` / `--surface-3` 在老样式表里被引用
  但从没定义过（`var()` 缺定义会让整条声明失效，看着像「少了一块样式」），统一给别名。

### 测试

- 新增 `tests/test_knowledge_seed_data.py` 12 条：数据文件快照（11 张表的行数）、
  缺文件／坏 JSON／半截数据的降级、`seed.py` 不许再变厚、`SEED_VERSION` 惰性、
  打包规则里必须带 `knowledge/data/*.json`。
- `tests/test_desktop_launcher.py` 32 → 36 条：构建脚本必须生成并打进清单、
  C# 侧必须有 `VerifyTree`／哨兵清单／损坏后重解。
- 全量：1,445 个用例通过（15 skip），ruff 干净，25 个 JS `node --check`，33 个 JS 测试通过。
## [0.47.0] - 2026-11-11

三件事：**一个 exe 就能跑**（单文件版）、**界面重做了一遍**、**前后端接口开始对账**。

### 新增

- **单文件版**（`launcher/build-single.ps1`）：把桩 exe 和 `runtime.zip`（`py\` + `configs\`，
  131 MB）拼成一个 exe，末尾 40 字节是 `[载荷长度][载荷 SHA-256 前 24 字节][SSRTPAY1]`。
  `BundledRuntime` 读尾标 → 倒出载荷 → **先校验哈希再解压** → 用系统自带的 `tar.exe` 展开
  （没有就退到 PowerShell 的 `Expand-Archive`）→ 写 `.ready` 认账。可写目录试三处：
  `%LOCALAPPDATA%\SpiritScout\runtime\<长度-指纹>` → exe 旁的 `灵枢运行时-<…>` → `%TEMP%`。
  实测首启 15 秒解完 322 MB / 19881 个文件，第二次 1.7 秒进就绪。
- **三种形态同一个 exe**：有尾标载荷 = 单文件版（先开窗再解运行时，日志与状态栏跟着报）；
  旁边有 `desktop.json` = 便携版；都没有 = 仓库版。
- **界面精修**（`static/css/polish.css`）：配色从暖纸+琥珀换成冷灰蓝+靛青，圆角/间距/阴影
  统一成一套刻度；卡片 hover 抬升、主按钮渐变与按压反馈、输入框焦点圈改 box-shadow、
  表格吸顶表头 + 斑马纹、细滚动条、对话框投影 + 背景模糊、空状态虚线框、`::selection`
  与 `tabular-nums`、`prefers-reduced-motion` / `prefers-contrast` 降级。只覆盖观感，
  没动类名与结构。
- **前后端契约检查**（`tests/test_api_contract.py`）：扫 `static/js/*.js` 里的 `/api/...`
  字面量，逐个对 `web/` 下 `@app.<method>` 声明的路由，模板变量与 `{param}` 都算通配。
  路径改名忘了改前端会在这里挂，而不是等用户点下去收到 404。
- **载荷完整性**：尾标里带 SHA-256 前 24 字节，下载被截断/被改过的 exe 在解压前就拒绝，
  不会在磁盘上留一个半成品运行时目录。

### 测试

- `tests/test_desktop_launcher.py` 22 → 32 条：单文件脚本必须带 BOM、尾标 8 字节标记
  （9 个字符会 `CopyTo` 越界——踩过）、必须记哈希并校验、必须校验拼出来的大小/长度/哈希、
  必须 `tar.exe` 优先 + `Compress-Archive` 退路、C# 侧 `BundledRuntime`/`VerifyPayload`
  在展开之前跑。
- 新增 `tests/test_api_contract.py` 3 条。

### 文档

- 根 README、包内 README / README_EN、`docs/部署与配置.md` 补单文件版：三种形态怎么选、
  为什么 132 MB、首次解到哪儿、第二次为什么快。

### 备注

- 载荷哈希校验和契约检查这两个思路参考了 Project Muteki（AGPL-3.0）的
  `build_desktop_runtime.py` 与 CI 契约步骤；只借思路与做法，没有复制它的代码。
## [0.46.0] - 2026-11-10

桌面版还是「壳子」：真正干活的 Python 与一坨依赖得目标机器上自己装。这一版做便携版——
把 Python 3.11 内嵌运行时和装好的依赖塞进同一个目录，解压双击就开，机器上什么都不用装。

### 新增

- **便携版目录**（`launcher/build-portable.ps1`）：内嵌 python.org 的 embeddable 解释器
  （约 10 MB，免安装），补好 `pythonXY._pth` 让 `Lib\site-packages` 生效，用 `get-pip.py`
  装 pip 再 `--target` 装灵枢与依赖，最后把桌面版 exe、`configs\`（模板）、`desktop.json`、
  `启动灵枢.cmd` 一起摆好。产物约 334 MB，压成 zip 就是 release 附件。
- **桌面版认 `desktop.json`**：exe 旁边有这个文件就用它指的程序目录与解释器（便携版模式），
  没有就按老规矩在仓库里找。便携版模式下「环境自检」不去找 `scripts/bootstrap.py`，
  而是问内嵌解释器一句 `import spiritscout`；「一键修复」直言「便携版不需要修复」。
- **子进程统一 `PYTHONNOUSERSITE=1`**：便携版自带依赖，不该让宿主机 `%APPDATA%\Python` 里
  的同名包装进 `sys.path`。

### 修复

- **pip 装到用户目录去**：内嵌解释器启用 `site` 后会被判成「用户 site 可写」，依赖装进
  `%APPDATA%\Python\Python311`——本机实测直接 `[WinError 5] 拒绝访问`（还差点把宿主机的
  `python-dotenv` 卸掉）。改成显式 `--target py\Lib\site-packages --no-user`。
- **`sweep_runs(stale_seconds=0)` 什么都不清**：条件是 `now - mtime < 0`，而 FAT/exFAT 上
  时间戳会向上取整到 2 秒，刚建的目录 mtime 比 `time.time()` 还新，减出负数被判成「还没过期」。
  改成 `stale_seconds > 0` 才比年龄——0 就是全清，正是调用方想要的语义。
- **`启动灵枢.cmd` 按 ANSI（936）落盘**：里面写着 `灵枢桌面版.exe`，用 ASCII 写会把中文
  变成 `?`，双击只会得到「找不到文件」。

### 测试

- `tests/test_desktop_launcher.py` 加 8 条：脚本必须带 BOM、必须修 `._pth` 与 `import site`、
  `desktop.json` 必须指向 `py\python.exe`、只许拷 `*.example.yaml` 模板（真实 `models.yaml`
  里有别人的密钥）、离线也能出包、C# 侧必须走便携自检而不是 bootstrap。

### 文档

- 根 README、包内 README / README_EN、`docs/部署与配置.md` 补便携版：打之前先出 wheel、
  体积与目录结构、`desktop.json` 的作用、和「仓库里跑」「只发 exe」两种方式的区别。


## [0.45.1] - 2026-11-10

把 0.45.0 发布时自己踩到的坑补掉：体检在「探针脚本缺失」时说的话含糊，pip 缓存位置
也没钉住，源码包里还漏了 `scripts/`。

### 修复

- **探针缺失不再混作「依赖不全」**：体检结果多了 `probe` 字段（`ok` / `missing` /
  `failed`），并在 `warnings` 里明说「没有 `scripts/probe_deps.py`，没法确认依赖是否齐全」。
  之前这种情况只给一句笼统的「环境需要修复」，容易让人以为得装东西。
- **pip 缓存钉在探测出来的可写目录**：`PIP_CACHE_DIR` 指到 `<tmp>/pip-cache`（系统临时
  目录不可写时是仓库根的 `.tmp/`）。默认在用户家目录，某些机器策略下写不进去，也会把
  几个 G 的 wheel 缓存散在别人的家目录里。
- **sdist 里补上 `scripts/`**（`recursive-include scripts *.py`），并排除 `__pycache__`
  与 `*.pyc`：文档一直让人跑 `python scripts/bootstrap.py`，那份源码包里却没有它。

### 文档

- `docs/部署与配置.md` 补「体检结论四种状态怎么读」与临时目录 / pip 缓存的位置策略。
- 发布流程记一条：删掉再重传同名附件后，下载链接会被 CDN 缓存一阵（表现是「校验和对
  不上」），带个 `?cb=<随机>` 再取一次才是新文件。


## [0.45.0] - 2026-11-10

控制台一直是「本地 Web 服务 + 浏览器标签页」：双击 `.exe` 开个黑窗口，再自己去浏览器
输 `127.0.0.1:8010`。这对装成软件给人用缺三样东西——没有自己的窗口（关标签等于关服务，
地址栏还能被改到别的站点）、环境出问题只有命令行报错、起停全靠手工。这一版补上桌面端，
并把「换台机器偶发环境配错」逐条兜住。

### 新增

- **桌面版 `灵枢桌面版.exe`（Windows）**：WinForms + WebView2，控制台页面嵌在自己的窗口里，
  不是外部浏览器标签页。三件事收进一个窗口：环境自检 / 一键修复、启动与停止服务、
  内嵌页面。关窗口即停服务（连子进程树一起收）。
- **单文件分发**：内嵌浏览器要的 `Microsoft.Web.WebView2.Core`、`.WinForms` 与原生
  `WebView2Loader.dll` 以资源形式编进 exe，首次运行时解到 `%LOCALAPPDATA%\SpiritScout\lib`
  （写不进去就退程序目录、再退临时目录），所以发出去就是一个 824 KB 的 exe，
  不随包带 DLL。用 Windows 自带的 `csc.exe` 编译，机器上不需要装 .NET SDK：
  `powershell -ExecutionPolicy Bypass -File SpiritScout\launcher\build-desktop.ps1`。
- **`scripts/bootstrap.py`：环境自检与一键修复**（给桌面版、启动脚本、CI 与手动排障共用）。
  体检出 JSON（解释器、venv、缺哪些依赖、警告、可用端口），`--fix` 按「解释器 → venv →
  pip → 依赖」补齐；解释器按「显式指定 → venv 里已有的 → `py -3.11` 取最低 3.11+ →
  PATH」挑，避开太新的 Python（gmpy2 / z3 常常只有源码包，自装会卡在编译）。
- **装依赖多源回退**：清华 TUNA → 阿里云 → 官方，每个源带 `--retries/--timeout`，
  一个 502 不至于让整次安装白费；`--mirror` 可锁定单个源。
- **桌面端细节**：端口被占自动换下一个（8010 在跑就落到 8011）；启动时轮询到控制台
  真返回 200 再切页面；页面加载完成后记一行标题；日志同时写 `logs\desktop-<日期>.log`；
  崩了弹窗并把堆栈写到 `crash-*.log`（三处候选目录逐个试）；WebView2 运行时缺失时退到
  Edge 的 `--app=` 独立窗口；「设管理员密码」开一个真控制台窗口跑交互式命令。

### 修复

- **`Assembly.LoadFrom` 改 `Assembly.Load(byte[])`**：仓库放在桌面同步目录或网络盘时，
  CLR 会把 `LoadFrom` 判成「从网络位置加载」并抛 `0x80131515`，表现是桌面版只剩一个报错框。
- **`%LOCALAPPDATA%` 不可写不再致命**：解压目录改成三级回退（AppData → 程序目录 →
  临时目录），并在每级真写一个探针文件确认可写。
- **进程流不再混用同步/异步读**：`BeginErrorReadLine` 与 `ReadToEnd` 同时用会抛
  「不能混合同步操作和异步操作」，自检直接失败。现在两个流都同步读，且整段放后台线程，
  UI 不卡。
- **csc 编译失败不再只有一句「退出码 1」**：先收掉同名旧实例（上一版还在跑时写不进输出
  文件），失败时把 csc 原话打出来。
- **sdist 里没有 `scripts/`**：文档让人跑 `python scripts/bootstrap.py` /
  `scripts/probe_deps.py`，可源码包里那两个文件一直没被收进去——照着文档做的人在
  sdist 里找不到它们。现在 `recursive-include scripts *.py`；顺手排除 `__pycache__`
  与 `*.pyc`（本机构建会把编译缓存一起卷进去）。- **`async void` 里漏出的异常会直接终止进程**：窗体加载与自检都加了兜底，出错只记日志、
  改状态栏，不带走窗口。

### 测试

- 新增 `tests/test_bootstrap.py`（17 条）：版本解析、venv 路径、端口回退、体检的四种
  状态（健康 / 缺依赖 / 无 pip / 无解释器）、装依赖时首个源失败必须换源、全部源失败要
  如实报错、命令里必须带 `--index-url` 与 `--editable`、修复流程的顺序与中断点。
- 新增 `tests/test_desktop_launcher.py`（12 条）：真跑 `bootstrap.py --json` 校验
  「退出码 == ok」契约；把上面几个翻车点写成断言（不许出现 `Assembly.LoadFrom`、
  WebView2 构造必须在 `CreateWebView` 里、捕获流只能单向读、编译脚本必须带 BOM 与
  固定 SDK 版本）。

### 文档

- **发行包多了桌面版**：release 附件里加 `spiritscout-desktop-<版本>-win64.exe`；
  `.github/workflows/package.yml` 拆成 package（Linux 出 wheel/sdist/zip）→
  desktop（Windows 用系统 `csc.exe` 编 exe）→ release（汇齐算 `SHA256SUMS` 再附上去）
  三个任务。顺手删掉包内 README 里重复出现的「怎么出的包」段落。
- 本工作区 README 与包内 README / README_EN 加「桌面版」小节：怎么编、产物在哪、
  和 `启动服务.cmd` 的区别；`docs/部署与配置.md` 补桌面版与 `bootstrap.py` 的用法。

## [0.44.3] - 2026-11-10

启动脚本装依赖一直直连 PyPI 官方站，国内动辄几十 KB/s，首次装 litellm / langgraph
那几百兆能把人耗在窗口前。改成默认走国内镜像，并留好换源与回退的路。

### 修复

- **`start-local.ps1` 默认依赖源改成清华 TUNA 镜像**：`pip install` 带
  `--index-url https://pypi.tuna.tsinghua.edu.cn/simple`；换源用 `-PipIndex <url>`
  或环境变量 `SPIRITSCOUT_PIP_INDEX`，`-PipIndex official` 回官方源。裸词（`tuna`）
  直接报错而不是悄悄装到默认源上。
- **镜像装不下自动退官方源**：先走镜像，退出码非 0 就退 `https://pypi.org/simple`
  重试**一次**，成功则本次启动后续步骤都切到官方源（工具包那一步不再撞同一面墙），
  并打印换了源。
- **新增 `-ShowPipIndex`**：只打印当前解析出的 `PIP_INDEX` 与标签（清华 / 官方 / 自定义）
  然后退出，排障时不用真去装一遍。启动时也会在依赖段打印一行「依赖源：…」。
- **手抄命令同步带源**：`cmdCore` / `cmdToolkit` 与 `launch.sh` / `launch.cmd` 的缺环境
  提示都带上镜像地址，照着抄就能用；`launch.cmd` 的提示另起一行说明国内默认走镜像。
- **文档**：README（本工作区与包内）本地安装步骤加镜像参数，`docs/部署与配置.md`
  「启动前的依赖自检」补一条依赖源说明。

### 测试

- 新增 `tests/test_start_script_pip_index.py`（7 条）：默认源、环境变量覆盖、参数优先、
  `official` 关键字、裸词报错；另用 AST 把 `Invoke-PipInstall` 抠出来配桩 python 真跑
  一遍——镜像失败必须退官方源且只重试一次、镜像通时不许再打官方源。没有 PowerShell
  的环境整体 skip。
- 修一处老坑：`start-local.ps1` 是无 BOM UTF-8 时 Windows PowerShell 5.1 会把中文读成
  乱码并把它后面的引号拆坏，现在按 BOM 存盘，文件里也把 `-in` 换成 `-contains`。

**历史版本说明**：0.1.0 是仓库早期已有的代码版本；0.2.0—0.11.1 根据现有
Git 历史与日期日志回溯整理，用于标识功能演进，**并非当时已发布的版本或 Git 标签**。
不把每次提交视为一次发布，不改写 Git 历史，也不倒填发布标签。历史条目描述当时的
行为，部分规则后来已有调整，请以当前代码和最新条目为准。

版本递增和发布记录规则见 [贡献指南](.github/CONTRIBUTING.md#版本管理)。

## [0.44.2] - 2026-11-10

源码包里少了技能库与配置模板：从 sdist 重建的人拿不到 `skills/`，问「这个包到底
带了什么」也说不清。这次把三个发行包的内容补全并写进 README。

### 修复

- **sdist 缺 `skills/` 与配置模板**：`MANIFEST.in` 补 `graft skills`，外加
  `configs/skills.yaml` / `models.example.yaml` / `models.mock.yaml` /
  `system.example.yaml`。真实 `models.yaml`、`agent_models.yaml`、`system.yaml`
  显式点名排除——MANIFEST 看的是磁盘目录而不是 git 跟踪列表，光靠 `.gitignore`
  兜不住密钥。技能包里的插图与演示视频（约 126 MB 的 png/gif/mp4）不进 sdist：
  文字素材（4549 个文件）够用、全量在 zip 里，于是 sdist 从 419 个文件 / 1.5 MB
  变成 4974 个文件 / 24 MB，而不是 150 MB。
- **README 写清三个发行包各带什么**：zip 是整仓（含 `skills/` 与
  `experience-export/`）；sdist 带 `skills/`、配置模板与经验；wheel 只带 206 条
  内置技能（`knowledge/data/security_skills.json`），自定义技能库走 zip/sdist，
  或用 `python -m spiritscout.resources.skill_sync import skills` 导入。

### 测试

- `tests/test_experience_sync.py` 新增 `test_pull_takes_every_contributors_inbox`：
  模拟 alice / bob 各自往远端推自己的 inbox 文件，全新库拉取后两条都进来了
  （`added=2`、`files=2`），钉住「拉的是所有人的，不只自己那份」。

## [0.44.1] - 2026-11-10

出包不再手工敲命令：推一个 tag，GitHub Actions 就把 wheel、sdist、整仓 zip 和
校验和一起附到同名 Release 上，装完还会自检一遍经验库与前端资源在不在包里。

### 新增

- **自动打包发布**：仓库根 `.github/workflows/package.yml`。`v*` tag 推送（或
  Actions 页面手动触发并填 tag）后依次做六件事：核对 tag 与 `__version__` 一致
  （不一致直接失败，避免出个对不上号的包）、`python -m spiritscout.knowledge.digest`
  现算经验摘要、`python -m build` 出 wheel 与 sdist、`git archive` 打整仓 zip
  并把摘要塞进去、装进干净 venv 验证 `web/static/js/count.js` 与
  `knowledge/data/experience.json` 确实进了 wheel、生成 `SHA256SUMS`；最后四个
  附件一起挂到 Release。
- **经验随包发布**（`knowledge/digest.py`）：把 `experience-export/` 里的快照
  压成 `EXPERIENCE.md`（342 条的量级、标签分布、最近条目、投稿入口）与
  `knowledge/data/experience.json`（机读全量），三种包都带上——装完就知道它攒了
  什么，不用再翻仓库。老清单格式 `spiritscout-experience-insights` 也认。
- **README 增「发行包」一节**：三个附件分别是什么、`pip install` 怎么装、经验在
  包里的位置、校验和怎么对，以及手动触发打包的入口。

### 修复

- **workflow 之前放错位置**：`SpiritScout/.github/workflows/ci.yml` 不在仓库根，
  GitHub 根本不会读它，所以此前一次 Action 都没跑过；打包 workflow 直接放在根上。

## [0.44.0] - 2026-11-10

经验库不再只活在单机上：经验页多了**提交**和**拉取**两个按钮，走仓库里一份可
review 的文本清单同步；同时修掉了「二次提炼」删原件后留下的溯源空指针。

### 新增

- **用量计数改 K/M/B/T/E/P**：用量统计页、会话页 Token 与会话内「推理字数」
  统一用 `count.js` 的 `fmtCount`（千/百万/十亿/万亿/千万亿/百亿亿），不再混用
  「4.0 万」「1240 万」这类中文量词，一眼就能横向比较量级。
- **经验同步（提交 / 拉取）**：`knowledge/sync.py` 把本地经验导出成
  `experience-export/inbox/<提交人>-<时间戳>.json`，提交并推送；
  拉取时 `git fetch` 之后把主清单 `insights.json` 与 `inbox/` 下**所有人**的
  文件一起读，按内容指纹（去标点空白的 sha1）只补本地缺的条目。
- **谁都能提交，互不覆盖**：提交写自己一个文件而不是改公共主清单，于是任何有
  写权限的人都能提，不必先拉最新，也不会把别人的提交顶掉（没权限时可 fork 推
  自己的分支再提单）。
- **接口**：`GET /api/experience/sync`（现状）、`POST /api/experience/sync/pull`、
  `POST /api/experience/sync/push`；配置项 `experience.sync_path` /
  `sync_inbox` / `sync_branch` / `sync_user` / `sync_repo`（空=项目根目录，
  复用它的 remote 与凭据）。
- **导出只带经验本体**：`insight / context / tags / source_model / ts` 与溯源
  字段，不含会话正文、审计原文或凭据；老口径「已合并」的隐藏原件不导出。

### 修复

- **仓库根按 `.git` 认**：包在 `SpiritScout/` 子目录、清单在仓库根的布局下，
  `project_root()` 原先按包深度硬猜，指到子目录后提交/拉取一律报「不是 git
  仓库」；改成向上找 `.git`（worktree 里 `.git` 是文件也算）。
- **二次提炼删原件时不再留溯源空指针**：提炼会删被合并的条目，而「合并
  （absorb）」只在目标上记 `absorbed_from`、原件照留——两件事撞在同一批条目上
  时，别的条目里那句「我吸收过它」就指向了不存在的 id。现在确认提炼时把被删条目
  的 `absorbed_from` 搬到提炼结果上，并把其余条目里指向被删 id 的引用清掉
  （`_drop_absorbed_refs`），预览阶段也会写明「这些条目是合并目标，提炼后会带上
  N 条溯源」。

### 测试

- 新增 `tests/test_experience_sync.py`（10 例，含真起 `work` + `bare origin`
  两个仓库跑通提交→拉取）与 `tests/test_experience_sync.js`（拉取/提交按钮，
  含取消确认不发请求）。

## [0.43.1] - 2026-11-10

跑实战题时暴露的两处「纠错说不到点上」：模型参数填错后，错误提示没说清它到底
给了什么，于是原样重试，白白烧回合。

### 修复

- **`action` 类别不符时回显收到的值**：`tools/registry.py` 的不合法动作声明
  现在带出 `收到 'read'` 这样的原文，并提示「纯静态分析/读文件/跑只读脚本填
  `analysis`」——此前只列合法清单，模型分不清是自己拼错还是近义词不在表内。
- **`python`/`shell` 缺内容参数时回显收到的字段**：`ctf/agents.py` 抽出
  `_missing_exec_param`，提示写清「把要执行的 Python 代码放进 `code` 字段」并列出
  本次实际收到的键名（如 `action、script`）。此前只说「需要 code 参数」，模型会
  连续重试同样的载荷。

### 测试

- 新增 `tests/test_tool_error_hints.py`（4 项）：两类提示的措辞，以及
  `action` 非法时不执行、合法时照常执行。

## [0.43.0] - 2026-11-10

「设置 → 本地工具」加目录不用再手打路径了：点「选择文件夹…」弹本机原生对话框，
选完直接加进列表并重扫。

### 新增

- **选择文件夹**：`POST /api/local-tools/pick-dir` 在**子进程**里弹 Tk 原生
  「选择文件夹」对话框（不占 Web 事件循环），选中返回绝对路径，前端立刻追加进
  配置并重新扫描；上一次的目录会作为对话框的起始位置。关窗口 / 取消 / Esc 都只
  当作「没选」（200 + `cancelled`），不改配置；没有图形界面（缺 tkinter）时返回
  503 并说明原因，前端退回手填。
- 子进程退出码约定：`0` 正常（stdout 有内容即选中）、`3` 无图形界面，父进程据此
  区分取消与故障——早先把「关窗口」误判成故障会报 503，这次一并收口。

### 文档

- `docs/10-代码地图与关键函数索引.md` 补 `dir_picker` 一行；README 的本地工具
  能力说明加「选择文件夹」。

## [0.42.1] - 2026-11-10

「设置 → 本地工具」打开后不像个页面：一块窄卡片贴在左边、表格被挤成一列，按钮也没有
统一外观。这一版把它改成和「模型」页同级的整页布局。

### 修复

- **本地工具页面显示不正常**：面板此前套在 `.set-card` 里，那一层带 `max-width: 720px`，
  在宽屏设置区里就是一块窄卡片，工具表四列被压得读不出来。现在改成整页宽布局——
  顶部标题与说明、「重新扫描 / 清理暂存目录」动作，下面「使用开关 + 工具目录」和
  「索引结果」两块通栏卡片，工具表满宽显示（实测 979px 面板、933px 表格）。
- **点「清理暂存目录」后整块面板被清空**：清理接口返回的是 `{count, runs_dir}`，原来
  不分接口就把响应当成面板数据，目录、开关、索引结果全被顶掉。现在只接受带 `config`
  的响应更新面板数据。
- **输入过滤关键字时光标被抢**：过滤原来每次都回后端重拉并重绘整块；改成在前端过滤，
  只重绘结果区，输入法和光标都不再被打断。
- **脚本没加载或首次读取失败时是一片空白**：`#view-localtools` 现在带静态骨架
  （标题 + 「正在读取工具目录配置…」），失败时在面板里写清原因，布局不会被抹掉。
- **改完前端要手动硬刷新才生效**：控制台外壳 `index.html` 现在带
  `Cache-Control: no-store, must-revalidate`，重启后刷新即可拿到新界面。

## [0.42.0] - 2026-11-10

这一版三件事：会话页的 token 终于和用量页对上了；本地现成的工具能被 Agent 用起来
且用完不留残留；轮询链路上的重复读取与深拷贝收掉了一大半。

### 修复

- **会话页 token 用量显示不对**：用量页显示几百上千万，会话页同一场任务只有几百。
  原因是运行期的逐笔调用大多落在工作区共享账本（`<工作区>/usage.db`），而会话页只读
  `sessions/<id>/usage.db`，那份里只有零星几笔。现在按**会话审计里的 `call_id`** 把共享
  账本中属于本会话的行认回来（不做时间窗猜测），合并后重算总量与缓存命中率；
  归属结果按「会话账本 + 共享账本 + 审计」三个文件版本缓存，轮询仍然只有几次 stat。
- **会话页缓存命中率恒为 0**：同一原因，会话账本里的行不带 `cached_input_tokens`，
  合并共享账本的行之后命中率回到真实值（实测 0.90–0.94）。

### 新增

- **本地工具索引**（`设置 → 本地工具`）：用户指定几个工具目录，Agent 通过新工具
  `local_tool`（search / describe / run）检索并使用本机现成的 exe 与脚本。
  - **用完必须还原**：运行前把工具目录整份复制到 `<工作区>/local-tools/runs/<id>/`，
    可执行文件、工作目录、`TMP/TEMP`、`HOME/APPDATA` 全部指向副本；跑完对账
    （新增删掉、改动与删除的从副本还原）、核对清单一致、销毁副本，并在结果里报
    `clean`。崩溃残留由 `sweep_runs` 每次运行前清理，接口也有「清理暂存目录」。
  - 索引有层数/条数/复制体积上限，路径用真实路径判越界，驱动器根不收；
    跑不动或保证不了干净（超上限）时直接拒跑并说明原因。
  - 界面：开关、目录增删、重新扫描、按关键词过滤、工具清单（类型/大小/目录）。

### 优化

- **会话用量读取不再深拷贝**：`read_usage` 增加只读视图（`readonly=True`），统计页、
  仪表盘、状态面不再复制整份调用序列——一次 100+ 笔的深拷贝要 8 ms 左右，现在读的是
  缓存本体（只读约定写进了文档字符串）。实测 `/api/usage/stats` 7.1 → 3.6 ms。
- **只读 SQLite 的路径归一化只做一次**：各处 `Path.resolve().as_uri()` 收敛到
  `core/sqlite_ro.ro_uri()` 并按路径记忆（Windows 上一次 resolve 约 0.2–0.3 ms）。
- **少做重复的系统调用**：账本枚举改用 `os.scandir`（复用目录项 stat）；`read_usage`
  只 stat 该 stat 的文件；`brief()` 复用状态面已读到的用量，一次轮询不再读两遍账本。
- **状态图与 WP 发现去重**：`read_process_graph` 命中缓存直接返回（不再深拷贝、
  不再每轮 `resolve()`）；`wp_candidates` 去掉了逐文件 `resolve()`。

### 文档

- `docs/10-代码地图与关键函数索引.md` 补齐会话用量归属、本地工具索引/运行器、
  只读 SQLite 入口的索引行；`README.md` / `README_EN.md` 增补本地工具说明；
  `docs/README.md` 同步目录条目。

## [0.41.0] - 2026-11-10

三处都指向同一类问题：页面看到的和库里实际有的对不上。

### 修复

- **用量页点开是空白**：`#view-usage` 被摆在设置外壳 `.set-body` 里，切到「用量」时
  `#view-settings` 是 `hidden`，整块被连坐成 0×0——接口有数据、页面一片空。
  已把它挪回主区，与仪表盘/经验同级。
- **token 用量偏高**：并库之后同一笔调用同时留在 `sessions/<id>/usage.db` 和
  `<工作区>/usage.db` 里，统计页按账本遍历就把它数了两遍。现在按 `call_id` 去重，
  重复笔数单独记在 `duplicated_calls` 里备查。
- **「输入 + 缓存 + 输出 ≠ 合计」看着像算错**：`input` 本来就含缓存命中那一段。
  表格拆成 输入（含缓存）/ 缓存命中 / 新增输入（输入 − 缓存命中）/ 输出 / 合计，
  表头写明口径；卡片上直接给缓存命中率。
- **跑完自动生成的 WP 不显示**：自动战报落在 `reports/ctf_writeup_*.md`，而 WP 页签
  只认 `writeup/wp-*.md`，于是「交付物里有 WP、WP 页签却说还没有」。WP 的落盘位置
  收敛到 `ctf.writeup.latest_wp`（两处都找，取最新，标注 `source=manual/auto`），
  GET、下载、会话状态三处共用它。
- **非 CTF 模式看不到已生成的 WP**：页签原来只按 `mode == "ctf"` 显示。现在
  `state.writeup.exists` 为真也显示，这种只读状态下去掉「重新生成」按钮，只留查看与下载。

### 变更

- **WP 只讲解题过程**：自动与手动两条提示词都换成给队友看的写法——题目 / 思路 /
  过程 / Flag，要求完整句子、命令配一句「为什么这么打」、试错也写清原因；
  明确不写验证环节（flag 是否通过、提交回执、✅❌、未判定）、经验与复盘
  （沉淀、心得、改进建议、未竟方向）和内部编排（派发、回合、模型、提示词）。
  材料侧同步收口：`flags` 只留值，`run_facts`/`rounds` 这类内部计数不再进 WP 素材；
  兜底模板与 Jinja 模板一起改（`ctf_writeup.md.j2` 去掉 Flag 统计、健康度、步数与
  结尾免责声明）。

### 测试

- `tests/test_usage_stats.py`：跨账本同 `call_id` 只算一次、`new_input = 输入 − 缓存`、
  `cache_rate`、无缓存时的退化情形。
- `tests/test_web_writeup_api.py`：自动战报能被 GET/下载/状态识别、手动版更新时优先、
  非 CTF 会话也有 `writeup.exists`。
- `tests/test_ctf_writeup.py` / `tests/test_writeup_doc.py`：内部计数不进材料、
  `flags` 不带判定、兜底模板没有 ✅❌ 与调用次数。
- `tests/test_writeup_tab.js`：非 CTF 会话不给生成按钮、自动版可读可下载。

## [0.40.0] - 2026-11-09

经验库多了「合并」，并拆掉了「一次只能处理 20 条、列表只有 40 条」的上限。

### 新增

- **合并（交给 AI，一条都不删）**：`knowledge/absorb.py` + `POST
  /api/experience/absorb/{preview,apply}` + 经验页「合并」按钮（与「二次提炼」同级，
  两个面板互斥、勾选共用）。
  - 勾选条目连同库里其它有效条目（新到旧，最多 160 条）一起交给模型，由模型判断
    能不能并进**已有的某一条**；
  - 目标必须在本次候选集内（模型编的 id 整组作废），来源必须来自这次勾选；
  - 落库**只 UPDATE** 目标条目的正文／场景／标签（标签取并集）并记 `absorbed_from`
    溯源（多次合并累积），被吸收的原件原样保留；
  - 写前写后各数一次条目总数，少一行就整体回滚报错——模块里没有删除语句；
  - 模型说没有可并入的就什么都不写，页面如实显示；
  - 没有配 API Key 的渠道时直接 400 说清楚，不让模型调用在后面炸。

### 修复

- **「只有 40 条可以提炼」不是上限，是页面只加载了一页**：`experience.js` 的
  「全选」只看当前这页。现在进入提炼／合并时会按每页 200 条分页把库拉全
  （`ensureAllItems`），「全选（N 条）」里的 N 就是整库真数。
- **拆掉「一次最多 20 条」**：`MergePayload.ids` 的 `max_length=20` 改为 2000，
  页面上的 `PICK_LIMIT` 与「请分批」提示一并删除；`GET /api/experience` 的
  `limit` 上限从 200 提到 500，配合全量拉取。

### 测试

- `tests/test_experience_absorb.py`（20 项）：候选/勾选切分、模型输出校验、只更新不删除、
  溯源累积、未知目标与空分组被拒、模块级「无 DELETE」断言、模型不可用/空结果/非 JSON。
- `tests/test_experience_absorb_api.py`（8 项）：apply 接口条数不变、错误目标 400、
  无 Key 400、21 条预览不再 422、`limit=500` 可拉全。
- `tests/test_experience_absorb.js`（新）：按钮互斥、出方案不落库、采用只 POST 分组、
  空选择与接口报错的提示、关掉重开清空方案。
- `tests/test_experience_merge.js`：全选跨页、25 条不再被拦。

## [0.39.1] - 2026-11-09

会话页的模型下拉不再残留已下线的模型。

### 修复

- **`views.js` 的模型列表"拉一次管一辈子"**：`loadSessionModels()` 只认
  `S.sessionModels` 缓存，第一次渲染之后再也不请求——在「模型」页换供应商、
  停用或删掉某个模型，会话页的下拉还列着它，选下去只会被后端退回优先级链。
  现在：
  - `refreshSessionModels(select)` 在每次点开下拉时重查 `GET /api/models`
    （`pointerdown` / `focus` / `keydown` 三个入口都挂）；
  - 同一次点击会连发 `pointerdown` 与 `focus`，用 in-flight + 400ms 窗口合并
    成**一次**请求，不会变成点一下查三次；
  - 列表变了才重建 `<option>`，并保住当前选择；列表没变就不动 DOM，免得把
    正在展开的下拉顶掉；
  - 进入会话（`S.sessionModelsFor !== session_id`）也重查一次，不让上一个会话
    的列表带过来。
- `loadSessionModels({fresh: true})` 显式绕过缓存；不传参时行为与原来一致，
  首屏仍可用缓存即时渲染。

### 测试

- `tests/test_session_model.js` 加 4 项：`fresh` 真的再打一次接口、
  `pointerdown` + `focus` 只发一次查询、列表变化时重建且保住选中值、
  已删除的模型从选项里消失（仅当前选中的标「已下线」）。

## [0.39.0] - 2026-11-08

85 个 CTF / 逆向技能入库并导入清单，「技能」页从 202 条变 287 条。

### 新增

- **技能内容进版本库**：`skills/pack/` 放打包好的 85 个 skill（每个目录一个
  `SKILL.md` + 自带 references / scripts / payloads，另带 `install.ps1` 与
  `清单.md`，78.9 MB），`skills/sources/` 放原料 —— Hello-CTF、
  Des-CTF-Knowledge-2026、CTF-md 文档大全、无敌逆向渗透 skills 等（125.8 MB）。
- **`configs/skills.yaml` 导入 85 条**：正文内联（0.75 MB），不依赖 `skills/`
  是否存在；导入后「技能」页读到 287 条（内置 202 + 自定义 85）。

### 修复

- **`import_markdown` 加了 `--only`**：原来递归收所有 `*.md`，技能包里每个
  skill 目录都带一堆 `references/*.md`，直接导会变成几百条碎片技能。现在
  `--only SKILL.md` 只收真正的技能入口（`scanned` 从 859 变成 87）。
- **清单里的 `path` 记相对路径**：原先写本机绝对路径，进版本库既泄露目录结构，
  换机器也失效。
- **`domain` 按 id 前缀推断**：打包来的 skill 没有 `domain` 字段，全落成
  `custom`；现在按前缀分到 `ctf` / `competition` / `reverse` / `pentest` 等
  16 组，frontmatter 里写了 `domain` 的仍以文件为准。

### 保留与取舍

- 两个重复的 `SKILL.md`（`ash12-elf-complete-flow`、`src-hunter`）各有一份
  顶层副本与子目录副本，逐字节相同，合并成一条。
- 不入库：`skills/` 下的 `.git`（Hello-CTF 196 MB、Des-CTF-Knowledge 30 MB
  的上游对象库）、`__pycache__`、`*.pyc`。单个 pack 文件 195.86 MB，已超过
  GitHub 100 MB 的单文件上限，硬塞会让推送直接失败。
- 一个被上游 `.gitignore` 挡住的报告
  （`zzy-reverse-skill/reports/2026-05-26_new-hahacc-ctf-pentest-report.md`）
  用 `git add -f` 强制入库，避免"保留内容"时被忽略规则悄悄吃掉。

### 测试

- `tests/test_skill_sync.py` 加 4 项：`--only` 跳过 references、`path` 是
  相对路径、`domain` 按前缀推断、frontmatter 的 `domain` 优先于推断。

## [0.38.0] - 2026-11-08

MCP 接入选「本地」模板：命令与参数直接填好，不用手写 stdio 启动行。

### 新增

- **本地 MCP 模板**：`GET /api/resources/mcp/presets` 返回九套 stdio 模板
  （filesystem / memory / sequential-thinking / time / fetch / git / sqlite /
  本项目 venv / 自定义），字段只有 `transport` / `command` / `args` /
  `default_risk`，展示用的 `id`、`label`、`requires` 不写进配置。
- **编辑框加了「本地 MCP 模板」下拉**（`index.html` + `resources.js`）：
  选中后把命令、参数、风险等级填进 JSON，并自动补一个 `local-<模板>` 标识；
  参数位置写成 `{ROOT}` / `{REPO}` / `{DB}` / `{PYTHON}` / `{MODULE}`，提示里
  说明各自该填什么。
- **本机没装 `npx` / `uvx` 的模板在下拉里置灰**并标出缺哪个（`available` /
  `missing` 由 `shutil.which` 现算），避免填完才发现启动命令不存在。
- 模板不预置任何密钥：要令牌的服务把值填在「环境变量」字段，走加密密钥库，
  不进 `configs/system.yaml`。

### 文档

- `docs/部署与配置.md` 新增「本地 MCP 模板」小节，列出九套模板的启动方式与占位符。

### 测试

- 新增 `tests/test_mcp_presets.py` 7 项：模板字段完整、配置只带连接字段、
  未知 id 回落自定义、占位符去重、模板里不含密钥字样、接口能取到模板、
  `mcp/presets` 不被 `/api/resources/mcp/{name}` 抢占。

## [0.37.1] - 2026-11-08

仪表盘汇总额外读一遍工作区共享账本。

### 修复

- **`/api/dashboard` 的 summary 并入共享账本**：原来只按在册会话汇总
  （`session.model_usage()` 读各自会话目录），会话被清理后的历史调用、以及
  控制台自己的命名/提炼/对话调用全都不进汇总。「用量」页读共享账本、数字是
  对的，仪表盘却显示 0，同一个东西两个口径。现在 `build()` 接受
  `usage_root`，把共享账本里的记录按 `call_id` 去重后并入；`app.py` 传入
  `cfg.workspace.root`。
- 顺带修 `absorb_session_ledgers` 把库建在 `usage.json` 上的问题（0.36.6
  引入）：读取侧优先认同名 `.db`，两个库互相看不见，并库结果等于白做。

### 测试

- `tests/test_dashboard_metrics.py` 新增 2 项：没有在册会话时共享账本仍进
  summary；同一 `call_id` 在两处都在时只算一次。
- `tests/test_usage_shared_ledger.py` 增加断言：并库不再占用 `usage.json` 文件名。

## [0.37.0] - 2026-11-08

自定义技能进版本库：工作区重建不再把它们带走，发布包也会带上。

### 新增

- **`configs/skills.yaml` 作为自定义技能的真源**。技能原本只存在资源库的
  `settings` 表（`catalog.db` 挂在工作区下），换机器、删 `data/workspace`、
  重置状态根都会连锅端，仓库里也找不到第二份——现场就是「技能页只剩内置的
  206 条，自己加的几十条没了」。
- **启动同步**：控制台启动时把清单写进资源库（`skill_sync.sync_skills`），
  只增改不删、内容一致时跳过，所以每次启动跑一遍也没有写入放大。
- **导入 / 导出 CLI**：`python -m spiritscout.resources.skill_sync
  {import|export|sync}`。`import` 收带 frontmatter 的 `SKILL.md`（支持
  `skills/<domain>/<id>/SKILL.md` 结构，没 frontmatter 时用父目录名当 id），
  合并进清单；`export` 把库里现有条目倒回清单，换机器前先导一次。
- **随包发布**：`build_release.py` 把 `configs/skills.yaml` 放进便携包的
  `configs/`，装好当天技能页就有内容，不用重新导入。

### 测试

- 新增 `tests/test_skill_sync.py` 9 项：清单读写往返（列表型字段压成字符串）、
  同步的新增/更新/无变化计数、清单里缺条目不删库、导出只含自定义、markdown
  导入（frontmatter、父目录兜底、与现有清单合并）。

## [0.36.6] - 2026-11-08

用量页长年是 0：账本绑在会话工作区，页面读的却是共享库，跑过的每道题都不作数。

### 修复

- **用量账本改落基础工作区**：`runtime.py` 原来 `bind_usage(gateway, workspace /
  "usage.json")`，`workspace` 是会话目录。token 记进 `sessions/<id>/usage.db`，
  会话一清理连文件都没了；而「用量」页读的是基础工作区的共享库，于是「跑了一晚上，
  页面还是 0」。经验库在 0.30.0 修过同一个坑（`absorb_session_dbs` 的注释写着
  「提炼成功但库里没有」），用量当时漏了。新增 `gateway/usage.py:shared_ledger_path`，
  用 `workspace.guard_root`（`_session_cfg` 已经把它指向控制面根）取基础工作区，
  单机 CLI 没有这层重定向时退回 `workspace.root`。
- **并库补历史**：新增 `absorb_session_ledgers`，把会话目录里遗留的账本并回共享库，
  按 `call_id` 去重（`UsageLedger.append` 改为返回是否真的新增）。
  `SessionManager.start()` 与删会话前各跑一次，重复执行无副作用。
- **`write_config` 写前留备份**：覆盖 `models.yaml` 之前先存一份
  `.bak-<时间戳>`。今天有现场：该文件被写成 `providers: [] / models: []`，
  八条渠道全没了，服务起得来但一个模型都调不动。

### 测试

- 新增 `tests/test_usage_shared_ledger.py` 6 项：落点选择（`guard_root` 优先 /
  回退 `workspace.root`）、并库计数、幂等、缺失目录、`append` 的去重返回值。
- 新增 `tests/test_modelcfg_backup.py` 2 项：覆盖前留备份且内容为上一版、
  首次写入不产生空备份。

## [0.36.5] - 2026-11-08

经验库能"灌回来"了：仓库里躺着 173 条脱敏经验，运行库却是空的，「经验库」页自然一片空白。

### 修复

- **`export_experience.py --import`**：把 `experience-insights.json` 反向写回
  `experience.db` 的 `insights` 表。判重同时看 `insight_id` 与 `insight` 原文，
  重复执行无副作用；库里已有条目只增不改，原始 `captured_at` 转成 `ts` 保留，时间线不乱。
  `--dry-run` 只报数不落盘（库不存在时连文件都不建）。
- **归因**：`.spiritscout/` 在 `.gitignore` 里，运行库从不入库；被提交的只有快照，而快照按设计
  "不会被运行时自动读取"。本机状态根是重建过的（`admin.db` / `usage.db` / `experience.db`
  的写入时间都落在 15:23 之后），于是出现「仓库 173 条、库里 0 条」。

### 文档修订

- `experience-export/README.md`「重新导入」一节：写清 `--import` 的用法、判重口径、
  以及"什么时候需要它"（换机器、重建状态根、库被清空）。

### 测试

- 新增 `tests/test_experience_export_import.py` 5 项：空库回灌并保留 `captured_at`、
  重复回灌幂等、库内新条目原样保留、同文换 id 跳过、预演不落盘。

## [0.36.4] - 2026-11-08

双击启动不再显示"未知发布者"：新增可签名的 exe 启动器，`.cmd` 本身没有 Authenticode 容器，签不了。

### 新增

- **`SpiritScout/launcher/`**：`SpiritScoutLauncher.cs` + `build-launcher.ps1`。启动器复刻
  `启动服务.cmd` 的全部行为（UTF-8 代码页、缺 key 提示、前台调 `start-local.ps1`、退出后停窗），
  编译产物由脚本用本机自签名证书签名，输出到仓库根的 `启动服务.exe`。
- **证书自动就位**：脚本首次运行生成 3072 位自签名代码签名证书（有效期 10 年），装进当前用户的
  "受信任的根证书颁发机构"与"受信任的发布者"；pfx / cer / osslsigncode 落在
  `%USERPROFILE%\.spiritscout\signing\`，不入库。
- **签名工具按需下载**：没装 `osslsigncode` 时脚本自己取便携版（约 2.6 MB），不要求 Windows SDK。

### 修复

- **`build-launcher.ps1` 存成 UTF-8 with BOM**：Windows PowerShell 5.1 读无 BOM 的 `.ps1` 按 ANSI 解码，
  中文注释会变成语法错误（`Unexpected token`）。仓库里 `start-local.ps1`、`deploy-spiritscout.ps1`
  本来就带 BOM，新脚本跟同一约定。

### 兼容优化

- **`启动服务.cmd` 保留**：它仍是命令行入口，双击照常能用；签名与否不影响运行，只是属性页里没有签名。

### 文档修订

- `docs/部署与配置.md` 补「签名启动器」一节：为什么 `.cmd` 签不了、证书装在哪、换机怎么重新信任。

### 测试

- 实测链路：编译 → `osslsigncode` 签名 → `Get-AuthenticodeSignature` 返回 `Valid`，
  签名者 `CN=SpiritScout Local, O=SpiritScout, C=CN`；启动器跑通全流程
  （缺 key 提示 → 依赖自检 → 起控制台 → 前台等待），输出中文无乱码。

## [0.36.3] - 2026-11-08

单槽端点不再被并发压死：模型条目可声明 `max_concurrency`，并发请求排队而不是一起超时。

实测现场：LM Studio 以 `--parallel 1` 加载 27B（16384 上下文全给一个槽），一轮 12 个任务
同时发请求——前两个在 90s 辅助硬超时里被判失败并各重试一次，其余全堵在队列里，会话停在
`executing` 近两分钟没有任何新事件。

### 修复

- **新增模型条目 `max_concurrency`**（0/省略 = 不限）：网关按端点（`base_url` 优先，
  其次 `provider_ref`）复用一把信号量，调用前取槽、结束后还槽；同一端点上不同模型共享
  同一把闸，限制来自端点槽位而不是模型 ID。
- **排队不计入硬超时**：`asyncio.timeout(hard_timeout)` 只包真正在飞的那一次调用，
  等槽不推进计时。慢端点只会变慢，不会因为排队久被判死。
- **排队可见**：等超过 1 秒记一条 `model.queued` 审计（`wait_ms`、`limit`），
  事后能分清「模型慢」和「在排队」。
- **读文件不再依赖系统 locale**：生产代码与测试里 `Path.read_text()` 全部显式指定
  `encoding="utf-8"`。中文 Windows 的默认编码是 GBK，`read_text()` 读 UTF-8 的内建技能表
  会直接抛 `UnicodeDecodeError`——表现为技能页 422、资源对话报错，与文件内容本身无关。
  受影响的是内建技能装载（`resources/store.py`）、CTF 安全技能（`ctf/agents.py`）、
  知识库种子（`knowledge/seed.py`）、MCP 包清单（`resources/assistant.py`）与 WSL 探测
  （`tools/chrome_mcp.py`）。

### 兼容优化

- 未声明 `max_concurrency` 的端点行为不变（请求照旧并行），既有机型与云端渠道不受影响；
  并发闸按端点键复用，主备切换、重试都不会泄漏槽位（`finally` 里还槽）。

### 文档修订

- [核心算法](docs/05-核心算法与技术实现.md)新增 5.6.1.2 端点并发闸；
- [部署与配置](docs/部署与配置.md)模型示例补 `max_concurrency`，并写明本地单槽端点必须写 1；
- `configs/models.example.yaml` 补该字段的取值说明。

### 测试

- 新增 `tests/test_gateway_concurrency.py`：单槽端点并发峰值恒为 1、未声明时仍然并行、
  排队时间不消耗硬超时（本机真实 HTTP 端点，不访问付费模型）。
- 修复 `tests/test_chrome_mcp.py` 的 `read_text` 替身：生产代码显式传 `encoding` 后，
  替身要能接住该关键字参数。

## [0.36.2] - 2026-11-08

上下文装不下时不再空转：SDK 内部重发关闭，超窗只失败一次并说清该做什么。

一次本地解题实测：LM Studio 以 4 路并行加载 16384 上下文，每槽实际只有 4096，
灵枢 5.2k token 的请求被判 `Context size has been exceeded`——7 道题连续失败 43 次、
重试 22 次，二十多分钟全耗在等同一个必然失败的请求上。

### 修复

- **上下文超限不再重发**：`_is_transient` 先认超窗指纹（`Context size has been exceeded`、
  `maximum context length`、`context_length_exceeded`、`prompt is too long` 等）再判连接类。
  超窗判定必须排在类名判断前面——SDK 把它包进 `APIConnectionError`，按类名会被误判成断流。
- **关闭 SDK 内部重试**：LiteLLM 调用统一带 `num_retries=0`。它不看错误类型，会把必然失败的
  请求重复发两遍，本地端点一次推理几十秒，一次超窗因此变成三次等待。重发只由网关判定。
- **失败消息给出动作**：超窗时异常末尾直接写「换上下文更大的模型，或把端点的窗口调大
  （并行槽数会把总窗口按槽平分，单槽只有 1/N）」，不用再翻端点界面猜。

### 兼容优化

- 连接中断/读超时的就地重发保持不变（仍记 `model.retry` 审计）；鉴权、额度、参数错误
  依旧立即上抛。区分只是把「重发无意义」的那一类摘出去。

### 文档修订

- [核心算法](docs/05-核心算法与技术实现.md)新增 5.6.1.1 重发策略：SDK 不重发、网关按错误类型判、
  超窗不重试；用量计量一节同步说明 SDK 重试已关闭，重发不会被账本漏记。

### 测试

- `tests/test_gateway_resilience.py` 增加超窗分类用例（含 LM Studio 原始报文）与端到端用例：
  本地端点返回 500 超窗，断言异常含「窗口」提示且**只请求一次**。

## [0.36.1] - 2026-11-02

启动脚本与启动横幅对齐当前源码：一眼能看出「跑的是哪一版」，脚本里也没有多余或过时的说法。

### 新增

- **启动横幅带版本号**：`灵枢 Web 控制台 v0.36.1: http://127.0.0.1:8010  (…，并发上限 4，Ctrl+C 停止)`。
  版本取自 `__version__`，与 `--version`、OpenAPI 的 `info.version`、控制台角标同源——
  双击入口、Docker、便携包三处起的到底是不是当前代码，启动那一眼就能核对。
- **`start-local.ps1` 自报源码版本**：依赖自检后打印 `[i] 源码版本：灵枢 v0.36.1（SpiritScout\src 当前代码）`；
  editable 装的 `.dist-info` 落后时再补一句「元数据 x 落后于源码 y，想对齐就重装」。
  探针读的就是 `__init__.py`，不是安装元数据。
- **新增 `tests/test_launcher_alignment.py`（6 项）**：把启动脚本与源码的四处漂移变成测试失败——
  ① `launch.cmd` / `launch.sh` / `start-local.ps1` 显式传的每个 `--flag` 都必须在 CLI 里真实存在；
  ② `scripts/probe_deps.py` 的 `RUNTIME` / `TOOLKIT` 清单必须等于 `pyproject.toml` 的
  `dependencies` / `optional-dependencies.toolkit`（少一个就会「启动器不给装」）；
  ③ 双击入口 `-Port 8010`、`start-local.ps1` 默认值、根 README 三处端口一致；
  ④ 横幅确实打印 `__version__`。

### 修复（文档与提示语对齐实现）

- **根 README 密码段**：补上 0.35.2 起的行为——**长度不限**、设完明文在**这个终端显示一次**
  之后不再显示；「回车两次 = 不设」写明 `auth_mode: none` 下不设也能直接进。
  同时把端口写清：`8010` 来自双击入口的 `-Port`（转成 `--port` 覆盖配置），
  `configs/system.yaml` 里的 `8000` 是给不带参的 `launch.cmd` / `launch.sh` 用的。
- **`SpiritScout/README.md`**：原来一句「启动器不再逼你设密码」容易读成所有入口，
  现在明确 `launch.cmd` / `launch.sh` 不碰管理员账号，仓库根那套本机启动器
  （`启动服务.cmd` → `start-local.ps1`）首次会问一次、回车两次跳过。
- **`start-local.ps1`**：头部注释写清 `-Port` 的覆盖语义（配置里是 8000，双击入口固定 8010）
  与「跑的是 `src` 下当前代码」；管理员账号提示补「明文只在设完后显示一次」「长度不限」
  「回车两次跳过」。

### 兼容说明

- 无行为变更，只有横幅文本、脚本提示语与文档；`--version`、接口、配置文件、数据库都不受影响。
- 本轮已按「与双击入口同款命令」在临时端口实测：服务起得来、横幅带版本、
  `/api/experience/merge/preview` 在位、静态资源是新版本（`?v=20261102-expdistill`）。

## [0.36.0] - 2026-11-02

二次提炼改成「先提炼、你确认保留才算数」：相似度自己定（默认 90%），列表能全选，
确认之前库里的东西一个字都不动。

### 新增

- **提炼稿先给你看**：新增 `POST /api/experience/merge/preview`，只按确定性规则算出
  合并稿并返回，**不写库**。页面把它标成「提炼结果（还没入库）」，下面两个按钮：
  「保留并删除 N 条原件」「放弃」。点「放弃」什么都不动。
- **相似度可自定义、默认 90%**：「二次提炼」面板顶部是一个 50%–100% 的输入框
  （默认 90%，改完点「重新查询」，下次打开还记得上次的值），候选查询、前端提交、
  服务端复检全都按这个值走。`knowledge/merge.py::DEFAULT_THRESHOLD` 从 0.85 调到
  0.90，`clamp_threshold` 把越界值收进 0.5–1.0（传 `NaN`/空值回到默认）。
- **全选**：批量勾选区加了「全选（N 条可提炼）」复选框，一次勾上当前列表里所有可
  提炼的条目，再点一次全清；「已选 N 条」与「提炼选中」的可用状态跟着联动。

### 修复（行为变更，按你的要求）

- **确认按钮不再是「删了就没了」**：原来点「合并这 N 条」立即落库并把原件标成
  `merged_into`（原件保留、可还原）。现在确认保留才落库，而且是**写入结果 + 删除
  被提炼的原件**在同一个事务里完成——结果进经验库，原件按你的要求删掉；删掉的 id
  全部记进审计 `experience.merged`（含 `merged_id`、`removed`、稿子前 200 字）。
- **按钮文案与提示同步**：「合并这 N 条」→「提炼这 N 条」，「合并选中」→「提炼选中」，
  面板说明改成「先出提炼稿，你确认保留后才写进经验库并删除被提炼的原件」，删掉旧口径
  里「原件不会删除、可在『显示已合并』里还原」的字样。
- **旧数据的还原仍然可用**：老库里只标记不删除的条目照旧能在「显示已合并」里看到、
  点「还原」解封原件；`restore_merge` 加了护栏——原件已经不存在时返回 404，绝不把
  合并结果本身误删（这正是新口径下点「还原」会踩到的坑）。

### 兼容说明

- 迁移：不需要改数据。新口径只在用户点「保留」时生效；历史 `merged_into` 标记原样保留。
- `POST /api/experience/merge` 的语义从「标记合并」变为「确认保留（写结果 + 删原件）」，
  页面已同步；`GET /api/experience/merge/candidates` 的 `threshold` 默认值 0.85 → 0.90。

## [0.35.2] - 2026-11-02

设管理员密码不再挑字符数：想用几位就用几位，设完能在终端里看见那一次。

### 修复

- **去掉密码长度限制**：`--set-admin-password` 原来有一条「至少 8 个字符」的硬性
  检查，`web/auth.py::validate_credentials` 另有一条「不超过 1024 个字符」。现在两
  条都删掉，只留「空密码 = 不设密码」：一位口令与整句话都收，设密与登录两侧一致
  （`/api/auth/login` 同步去掉长度截断，否则设了长口令反而登不进来）。
  scrypt 的开销由 `N/r/p` 决定，与口令长度无关，删掉限制不改变哈希成本。
- **空密码不再当成「设了个空密码」**：交互终端回车两次、或 `--password-stdin` 喂空行
  时跳过写库并提示「等于不开启登录」，而不是留一个空口令账号——空口令等于把控制台
  敞开，比不设密码更糟。

### 新增

- **设完在前台显示一次**：交互终端里写完哈希后打印一行
  `本次设置的密码（只在这里显示一次，之后不再显示）：<明文>`，方便当场记下来；
  之后重启、`/api/auth/status`、日志与界面都不再显示它，库里始终只有 scrypt 哈希。
  `--password-stdin`（启动脚本、CI、管道）不回显，避免明文跟着 stdout 进日志。

## [0.35.1] - 2026-11-02

README 与控制台对齐：界面上早就是六项主功能、十个会话页签，文档还停在旧口径。

### 修复

- **侧栏主功能数量**：`README.md` 写「五项」而表格里列了六项（任务、仪表盘、
  用量、编队、项目、经验），`README_EN.md` 的表格还漏了用量（Usage）。两处都按
  当前侧栏改正。
- **会话页签名**：文档里的「题目 / 实况 / 交付物 / 解题思路」是改版前的叫法，
  按 `static/index.html` 里实际的页签更正为「会话 · 拓扑 · 题目列表 · 漏洞 · Flag ·
  经验 · 事件 · 记录与文件 · WP · 报告」，并补上「题目列表只在竞赛模式、
  WP 只在 CTF 模式」这两条出现条件；首次任务引导与卡住排查两处正文一并改成新叫法。

## [0.35.0] - 2026-11-02

经验库只留一本账：提炼出来的东西一定进库，重复的东西一定不进库。

### 新增

- **入库前查相似，重复的直接取消**：`ExperienceStore.add` 先查完全同文
  （`experience.duplicate`），再与库里最近 2000 条**有效**条目算编辑相似度
  （复用 `knowledge/merge.py` 的 `similarity`：去空白标点后 `difflib` 比例）。
  达到 `experience.duplicate_threshold`（默认 **0.95**）就取消这条结果、只留审计
  `experience.near_duplicate`（带命中条目与分数），其余照常入库。阈值可调，设 1.0
  即退化成「只挡完全同文」。0.95 比二次提炼合并用的 0.85 更严——合并有原件托底
  且可还原，入库是新增，宁可少存。
- **提炼如实交代跳过了几条**：提炼结果多一个 `duplicates`，`result` 在「一条都没
  进库」时区分 `empty`（模型没给出）与 `duplicate`（给的都是重复的）。会话页「经验」
  页签的提示与「提炼记录」都按它说话：`提炼完成，新增 1 条经验，跳过 2 条与库里
  高度重复的`。

### 修复

- **自动提炼写错了库**：`_open_workspace` 与 `resume_pending_distills` 按**会话**
  工作区算路径，条目落进 `sessions/<id>/experience.db`，而「经验库」页与开工召回
  读的是共享库——于是「提炼成功、库里没有」。现在统一由
  `knowledge/experience.py::shared_db_path(cfg)` 给出落点（`experience.root` 为空
  则跟随基础工作区），自动提炼、手动提炼、重启补跑、经验页、会话页、删会话前并库
  全都用它；升级时启动阶段的 `absorb_session_dbs` 会把旧版本散落的会话库并回共享库
  （幂等，同文与高度相似自动跳过）。

## [0.34.0] - 2026-11-02

模型选择从「全局一份」变成「全局一份 + 每个会话可以自己挑」，并且优先级链在
运行期定时重读——改完设置不用重开会话，更不用重启进程。

### 新增

- **会话级模型选择**：会话页状态标签里多了一个模型下拉。选定后只有这一个会话
  改用它（灵枢车道 + 没在编队页指派的子 Agent），「自动 · 跟随全局优先级」则
  回到「模型」页排的顺序。落在 `Session.model`（`meta.json` 随会话持久化，
  重启后仍在），接口 `POST /api/sessions/{id}/model`；网关侧由
  `ModelGateway.set_session_model` 承接。
- **改动即时生效**：Web 端传的是 `lambda: session.model`，网关每次调用现取——
  运行中的会话中途改选择，下一批调用就改道，不必等本轮结束。
- **优先级链定时重读**：`ModelRegistry` 带一个优先级来源回调，运行期按
  `gateway.priority_refresh_seconds`（默认 30 秒，`5~3600`）重读
  `agent_models.yaml` 的 naming 链。改顺序只影响后续调用，不给每次调用加一次
  文件读；读失败/格式坏沿用上一份排序，不让路由倒在这里。
- **预览口径一致**：新增 `ModelGateway.resolve_model`，界面提示与实际调用算的
  是同一个模型；`AgentBoundGateway` 也实现了它，绑定不会再被预览绕过。

### 修复

- **编队表半截时不再拖垮启动**：`agent_models.yaml` 保存到一半（YAML 语法错）
  原先会把 `yaml.ParserError` 抛到网关构造处，整条调用链起不来；现在
  `_read_doc` 统一包成 `SpiritScoutError`，调用方按「读不到优先级」退回旧行为。
- **会话选的模型被删了不再报错**：选定条目从注册表消失后，调用退回优先级链并
  记一条 `model.override_missing` 审计，而不是每次调用都抛「未注册的模型」。

### 取舍（写在代码里，也写在这）

- 优先级顺序是 **显式绑定 > 会话选择 > 设置页优先级链**；但主 Agent 车道是
  **会话选择 > 编队页给灵枢的指派**（用户当场选择优先于全局配置）。编队页给
  具体子 Agent 的指派仍然优先于会话选择——那是逐角色的定点配置。
- 会话可以选到没配密钥的模型（页面照实列出），失败时按现有提示去「模型」页
  补 Key，或把选择清掉。

### 测试

- `tests/test_model_selection.py`（14 项）：优先级链改完即重读、重读间隔内不
  重读、坏文件沿用旧链、链上已删条目被忽略、会话选择压过优先级链、显式绑定
  仍最优先、callable 现取、模型被删后回落、主 Agent 车道 vs 子 Agent 车道的
  优先级、`set_model` 落盘并能在新 manager 里读回、未知模型拒绝、清空回全局。
- `tests/test_session_model_api.py`（5 项）：选中返回当前值并出现在会话列表、
  空值撤销、未知模型 422、未知会话 404、多余字段 422。
- `tests/test_session_model.js`：自动/已选/已下线三种选项形态、chip 的 `on`
  状态与说明文案、POST 请求体与本地状态回写、模型列表只拉一次、接口挂了降级
  成只剩「自动」。
- 全量：1178 项 unittest（失败仍是环境基线那 18+2、跳过 15），ruff 全绿，
  29 个 JS 测试全过。

## [0.33.0] - 2026-11-02

经验库新增二次提炼（极相似条目合并压缩），并把「删会话不删经验」钉成硬约定。

### 新增

- **二次提炼**：「经验」页的「二次提炼」面板列出**整组两两相似度都 ≥ 85%** 的条目
  （归一化后的编辑相似度，中文同义改写也认得出来），每组带合并预览，点一下才合并；
  也可以勾选任意几条强行合，服务端会复检并拒绝不够相似的组合（400 并说明最低相似度）。
  实现：`knowledge/merge.py`（`similarity` / `compose` / `build_groups`，完整连接聚类，
  链式 A≈B≈C 但 A≁C 时不成立）+ `knowledge/experience.py` 的
  `merge_candidates` / `merge_insights` / `restore_merge`，接口
  `GET /api/experience/merge/candidates`、`POST /api/experience/merge`、
  `POST /api/experience/merge/restore`。
- **合并是确定性的，不调模型**：取信息量最大的那条当底稿，其余条目里底稿没有的句子
  按「另：…」并入——压缩的是重复表述，不是事实，避免润色时丢掉差异细节。
- **原件不删、可还原**：被合并的条目只标记 `merged_into`（库结构新增
  `merged_into` / `merged_from` 两列，老库启动自动补列）。默认列表与开工召回不再
  展示已合并项，`include_merged=true` 或页面「显示已合并」可看到灰掉的原文并「还原」；
  删掉一条合并结果时，它的原件自动解封，不会永远挂在隐身上。

### 修复

- **删会话不再有丢经验的风险**：经验本来就在共享库里，`SessionManager.delete` 只删
  会话工作区；另外删目录前会先 `absorb_session_dbs` 把老版本落在会话目录里的
  `experience.db` 并回共享库，避免「会话一删，旧经验随目录消失」。来源会话不存在时，
  条目照常展示（只是不再提供跳回会话的链接）。

### 文档

- `README.md`：经验库字段表补两列溯源字段，新增「它不会因为删会话而变薄」「二次提炼」
  两节；界面表格注明可合并还原。
- `docs/10-代码地图与关键函数索引.md`：补二次提炼落点、四个经验接口、删会话的并库前置。

### 测试

- `tests/test_experience_merge.py`（23 项）：相似度口径（同文=1、同义改写达标、不相干
  远离）、`compose` 取最长底稿并补差异句且不重复、完整连接拒绝链式合并、阈值边界、
  合并标记原件且原件仍在、拒绝不相干/未知/已合并条目、还原、页面默认过滤与
  `merged_total`、老库缺列仍可读、删会话目录后经验仍在、并库幂等。
- `tests/test_experience_merge_api.py`（8 项）：候选只给极相似组、合并后原件默认隐藏但
  `include_merged` 可查、不相干 400、单条 422、还原恢复三条、未知合并 404、
  `manager.delete` 后经验仍在、删会话前先并回会话目录里的旧库。
- `tests/test_experience_merge.js`：面板阈值与「原件不会删除」文案、候选轮询地址、
  合并请求体、单条不发请求、服务端拒绝原样提示、已合并/二次提炼徽标与还原按钮、
  勾选模式与 `include_merged` 参数。

## [0.32.0] - 2026-11-02

会话状态新增两档：提炼中、询问中，与运行中/已完成/已中断同级显示。

### 新增

- **「提炼中」徽标**：会话收尾后自动提炼经验、或在会话页手动点提炼时，侧栏会话
  列表、会话标题栏、后台任务坞统一显示「提炼中」（虚线边框 + 慢闪点）。
  提炼发生在 `completed` 之后，所以这一档**优先于**持久化状态——否则用户会以为
  已经彻底收工。实现：`core/distill_state.py` 进程内登记表 + `runtime.
  _distill_experience` 入口登记（自动/手动两条路共用），`brief` 输出 `distilling`。
- **「询问中」徽标**：模型用 `ask_user` 挂起等作答时显示「询问中」（琥珀色 + 快闪
  点），只对未结束会话生效——终态会话残留的待答记录不会让它一直挂在询问中。
  `brief` 输出 `pending_questions`，与详情接口原有字段同源。
- 徽标口径集中在 `web/status.py::display_status`（后端）与 `core.js::statusInfo`
  （前端）各一处，优先级：提炼中 > 询问中 > 持久化 status。

### 文档

- `docs/10-代码地图与关键函数索引.md` 增补派生状态与登记表的落点。

### 测试

- 新增 `tests/test_status_badges.py`（12 项）：登记表进入/退出/嵌套计数/异常回收/
  多会话互不影响、`display_status` 的优先级与终态边界、真实提炼入口（自动与手动）
  在提炼期间确实登记。
- 新增 `tests/test_status_badges.js`：`statusInfo` 五条口径、三处渲染点都走同一
  函数、旧写法 `pill ${s.status}` 不再出现、两个新档位有独立样式。

## [0.31.0] - 2026-11-02

新增「用量」页按模型统计 token；修好手动提炼不进经验库。

### 新增

- **用量统计页**（侧栏「用量」）：把控制台账本与各会话账本（`usage.db`，兼容旧
  `usage.json`）合成一张按模型的表——调用次数、输入/输出 token、缓存读、合计与
  占比、费用、最近一次；顶部给合计卡片，支持近 1 小时 / 今天 / 近 7 天 / 近 30 天 /
  全部五个窗口。只读账本，不参与调度、不写任何账；没有定价信息的调用单独说明，
  不把「无价格」当成 0 元。实现：`web/usage_stats.py` + `GET /api/usage/stats`
  （`web/routes/usage.py`）+ `static/js/usage.js`。

### 修复

- **手动提炼的经验进不了经验库**：会话页的手动提炼按 `session.workspace` 算库路径，
  `experience.root` 为空时落成 `sessions/<id>/experience.db`；而「经验」页与开工
  召回读的是共享库 `experience.db`——提炼成功的条目在会话页看得见、在经验库里查
  不到。现在统一走 `experience_library(cfg)`（跟随基础工作区），并在控制台启动时
  用 `absorb_session_dbs` 把旧版本留在会话目录里的库并回共享库（按洞察文本去重，
  幂等）。

### 测试

- 新增 `tests/test_usage_stats.py`（7 项）：跨账本按模型聚合、时间窗过滤、无标注
  模型单独成桶、空工作区如实为空、日趋势每天一点、非法窗口回落 7 天、路由注册。
- 新增 `tests/test_usage_page.js`：模型行、占比、人民币区间、未定价说明、空态指引、
  接口失败原样显示原因。
- 新增 `tests/test_session_experience_shared.py`（3 项）：会话页读共享库、手动提炼
  落共享库且不在会话目录另起一本、旧会话库并回共享库且幂等。

## [0.30.0] - 2026-11-01

控制台登录改为可选（默认不登录），「关于」页新增一键清理无用缓存。

### 新增

- **登录默认关闭**：`web.auth_mode: none`（默认）时控制台直接进，不再被自己的
  密码挡住——`launch.cmd` 也不再在启动时逼你设管理员密码；就算工作区里留着
  `admin.db`，也不会把界面重新锁上。想开登录：先
  `python -m spiritscout --set-admin-password`，再 `launch.cmd --auth password`
  （或把 `web.auth_mode` 改成 `password`）；`--auth none|password` 只影响本次启动。
  彻底清掉凭据：`--clear-admin-password`。监听非回环地址时默认仍要求先启用登录
  （改 `web.remote_auth_required` 才能豁免）。新增 `GET /api/auth/status`
  供前端判断要不要登录（未登录也可访问）。
- **一键清理无用缓存**（「关于」页）：按「最近 N 天没用过」盘点并清理旧会话
  工作区（靶机产物、沙箱目录、浏览器输出）、暂存上传、`build/` 构建产物与
  `__pycache__`/ruff 缓存。先看账再动手：`GET /api/maintenance/cache` 返回逐项
  占用与是否可删，`POST /api/maintenance/cache/purge` 只删标记为可删的项并逐条
  回报，动作写进审计（`cache.purged`）。
  **绝不删**：`.tools` 等本地工具、虚拟环境、`configs`、源码与测试、密钥与
  密钥库（`vault.*`）、管理员库、经验库、资源目录；正在运行中的会话任何年龄都
  跳过。删除前再校验一次目标在工作区内、不是符号链接、不命中保护名单。
- 盘点/清理逻辑收口在 `spiritscout/maintenance.py`（白名单式目标 + 硬保护名单 +
  路径越界拒绝），前端 `static/js/maintenance.js`。

### 测试

- 新增 `tests/test_maintenance.py`（10 项）：旧会话可清、保留期内与运行中跳过、
  工具/密钥/经验库不进候选且手工指定也会被拒、build 与 `__pycache__` 可清、
  天数钳制、清理只删可删项、幂等、按类别过滤、符号链接与越界路径拒绝、路由注册。
- 新增 `tests/test_auth_optional.py`（11 项）：默认不登录、残留账号不再上锁、
  `/login` 弹回主页、password 模式仍拦匿名、无账号时本机按开放模式跑、远程绑定
  仍要求登录（可显式豁免）、`AdminStore.clear()` 幂等、CLI 清理退出码、启动器
  不再含设密步骤。

## [0.29.2] - 2026-11-01

修 `Missing credentials`：模型选得中、却打不出去。

### 修复

- **启动清单没注入密钥**：`python -m spiritscout` 只用 `load_model_config()` 读了
  `models.yaml`，密钥库里的 key 一条都没进运行期清单，整条链路拿到的都是
  `api_key=''` 的条目——换成新加的渠道立刻变成 litellm 的
  `Missing credentials. Please pass an api_key`。现在启动时统一
  `vault.apply_keys()`，`SessionManager` 构造时再兜一次，任何一条拿到清单的路径
  都能直接调用。
- **本机端点补占位密钥**：LM Studio / Ollama 这类 `127.0.0.1` 端点本不校验密钥，
  但 litellm 见到 `openai/` 前缀就要求非空 `api_key`，同样报 `Missing credentials`。
  `gateway/credentials.py` 现在给本机端点（`localhost`/`127.0.0.0/8`/`*.local`）
  自动填 `sk-local`；远端端点仍必须自带密钥。
- **没密钥的渠道不再挡在链首**：路由排序把「远端且无密钥」的条目挪到最后，只有
  全都不可用时才按原顺序给出目标，让报错里带着可查的模型名。
- **报错说人话**：全链失败且底层是 `Missing credentials` 时追加一句「这条渠道没有
  可用密钥：去「模型」页给对应供应商填 API Key，或把它从优先级链里移掉（本机端点
  会自动用占位密钥）」，不再只把 litellm 原文甩出来。

### 测试

- `tests/test_model_priority.py` 增 5 项：本机端点拿占位密钥、远端无密钥判为不可用、
  无密钥渠道被挪到可用渠道之后、全都不可用时仍按优先级给目标、全链失败信息包含
  「没有可用密钥」。

## [0.29.1] - 2026-11-01

修「改了模型优先级照样用旧模型」和「子 Agent 看不到当前模型」。

### 修复

- **优先级真的参与路由**：`ModelRegistry` 新增 `priority`，路由/投票/级联首棒
  都按编队表的 `naming` 链排序（第一条首选），链外模型排最后。此前 `route()`
  只看 `models.yaml` 的行顺序，界面上改的优先级只影响会话命名，解题一路用
  文件里排在前面的那个模型——实测某会话 351 次调用全是 `cn:deepseek-v4.1-flash`，
  即便该条目已停用、链上第一条早就是 `cn:glm-5.3-flash`。
- **改完不用重启**：`SessionManager.models` 变成按需热重载（`models.yaml` 或
  编队表 mtime 变了就重读并重新注入密钥），入队时也用最新清单；文件写坏或全
  停用时保留上一份可用清单，不会把链路搞哑。此前清单在进程启动时快照一次，
  跑起来的会话一律沿用旧清单。
- **子 Agent 面板显示模型与渠道**：新增 `GET /api/sessions/{id}/agents/models`
  （`web/events.py::agent_models` 读审计尾部，按实例汇总最近一次调用的模型、
  供应商与 base_url），面板打开时补种一次——旧会话、晚打开、实时流已过都能
  看到，不再只依赖到点到达的 `model.started`。主链路（master/gateway/runtime）
  不算子 Agent 实例，不单列。
- 编队表解析抽到 `config/agent_models.py`，`web/agentcfg.py` 委托同一份实现，
  运行链与 Web 页读的是同一套「优先级」语义。

### 测试

- 新增 `tests/test_model_priority.py`：优先级链压过文件顺序、链上已删条目忽略、
  显式指派仍最高、能力过滤在优先级内进行、坏配置退回文件顺序；热重载换清单、
  坏文件与全停用都保留旧清单；面板按实例取最近模型（主链路不计）、审计缺失/
  半行不炸；路由已注册。

## [0.29.0] - 2026-11-01

解出 Flag 就提炼：不再等会话收尾，每道题第一次拿到判定正确的 Flag 时立刻沉淀经验。

### 新增

- **解出即提炼**：`FlagManager` 新增 `on_solved` 回调——平台/接口判定 `accepted`、
  或没有提交接口时模型判定并登记（`submit_flag`）即触发；正则扫出来的候选不算，
  避免把「疑似」当解出。回调只排后台任务，不挡继续解题，也不改变提交结果。
- **材料只围绕这道题**：`_flag_digest` 收题面（标题/方向/URL/描述）、这道题的
  路线与最后一条判断、Flag 形态（格式是否匹配、谁找到、长度、前 6 位预览）——
  Flag 原文不进提炼材料，经验库不会被当成答案抄走。
- **每题一次**：同一挑战的多枚 Flag 只排一次提炼（`infra.flag_distilled`），
  收尾批量提交阶段（`flag_distill_closed`）不再逐题排，交给整场提炼。
- **提炼来源可区分**：`experience.distill` 审计与快照新增 `trigger`
  （`flag`／`end`／`resume`）与 `challenge`；重启补跑的快照现在也留审计
  （`recovered: true`），此前 `resume_pending_distills` 只在快照里改状态。
- **中途提炼不关经验库**：`_background_distill` 新增 `close_store`，解出即提炼
  走 `False`——会话还在跑，经验库要继续被主 Agent 召回；收尾提炼仍负责关闭。

### 测试

- 新增 `tests/test_flag_solved_distill.py`：判定正确只回调一次、判定错误/未决不回调、
  无提交接口时登记即回调而正则候选不触发、回调异常不影响提交、单题只排一次、
  收尾阶段与未启用时不排、材料不含 Flag 原文、重启补跑记 `trigger=flag`。

## [0.28.1] - 2026-11-01

启动控制台改回 cmd：`launch.cmd` 取代 `launch.ps1`，文档与提示里不再要求装 PowerShell。

### 变更

- **Windows 启动器换成 `launch.cmd`**：`launch.ps1` 已删除。批处理做同样两件事——
  `--set-admin-password --if-missing` 先设管理员密码，再带参数起 `-m spiritscout`；
  路径按脚本自身位置解析，任意目录下双击/调用都行，退出码原样透传。
- 文档同步：README（中/英）、CONTRIBUTING、`docs/部署与配置.md`、
  `docs/打包与产物说明.md`、`docs/08`、`docs/09` 的启动与校验命令改写成 cmd
  （`certutil -hashfile`、`dir /s /b /a-d`、`for %f in (...)` 等），
  「本机启动器」段落不再提 `start-local.ps1`。
- 缺运行依赖时的提示改为「改用 `.venv\Scripts\python.exe -m spiritscout` 或
  `launch.cmd` 启动」。

## [0.28.0] - 2026-11-01

WP 现在交的是**解题思路**：题目怎么读、看到什么、怎么判断、打了什么、怎么拿到 flag，
中文成文，每题把实际用过的工具与关键命令写清楚。不再写「谁派了任务、几个子 Agent、
跑了几回合」这类内部编排——那不是解题思路。

### 新增

- **写手口径改成解题思路**：`ctf/writeup.py` 的赛方模板提示词重写。每题骨架加了
  「信息收集与判断」与「工具与关键命令」，明确要求全文中文（命令、载荷、路径、
  工具名保留原文），步骤要能照着复现，并禁止出现主 Agent / 子 Agent / 派发 / 编排 /
  回合 / 路线 / 工作台 / 模型调用等内部过程词。
- **材料里带上工具清单**：新增 `tool_inventory(audit)`，从审计的工具调用事件统计
  「本次真正用了哪些工具、各多少次」，随材料一起交给写手；`wp_fallback` 的兜底
  骨架同样列出这份清单。材料里 `rounds`（编排回合数）已移除。

### 修复

- **手动提炼报 `Missing credentials`**：没配 API Key 的渠道不再被塞进调用链——
  提炼与 WP 都先用有凭据的渠道；一个都没有时直接说明「没有配了 API Key 的渠道：…」，
  不发这次请求。失败时也交代本轮跳过了哪些没 Key 的渠道。

### 文档

- README 的解题思路一栏补「每题列出实际用过的工具与关键命令」；代码地图补
  `tool_inventory` 与写手提示词位置。

### 测试

- `tests/test_writeup_doc.py`：提示词必须是解题思路口径（中文、工具、禁编排词）、
  材料带工具清单且不含回合数、兜底骨架列出工具、工具统计按审计口径合算。
- `tests/test_session_experience.py`：没 Key 的渠道被剔掉、全无 Key 时不发请求。

## [0.27.0] - 2026-11-01

子 Agent 工作台开始交代「这活儿是谁在干」：每个实例显示它当前用的模型与渠道。
顺手修掉手动提炼的 500——根子是服务端跑在没装运行依赖的解释器上。

### 新增

- **子 Agent 工作台显示模型与渠道**：导航里每个实例多一行 `模型 · 渠道`
  （渠道 = 「模型」页里的供应商名），选中后在工具条上同样标出，鼠标悬停能看到
  完整 `base_url`。数据来自 `model.started` 事件——`gateway._invoke` 的调用记录
  现在带 `provider_ref` 与 `base_url`，审计里也能直接看出每次调用打到了哪个端点。
  还没发起调用的实例照实显示「尚未调用模型」，不猜。

### 修复

- **手动提炼报 500**：`POST /api/sessions/{id}/experience/distill` 在服务端缺少
  运行依赖（如用系统 Python 启动、没有 `langgraph`）时会在请求里抛
  `ModuleNotFoundError`，前端只看到 `Internal Server Error`。现在导入失败会被翻译
  成一句能照做的话：缺哪个包、当前解释器是哪个、改用
  `.venv\Scripts\python.exe -m spiritscout` 或 `launch.cmd` 启动，并照样记进提炼
  记录。
- **提炼失败点名没配 Key 的渠道**：全链失败时把「以下渠道没有 API Key：…」补进
  报错与提炼记录——这是最常见的失败原因，不该让人自己翻配置。
- 失败路径与成功路径返回同样的结构（`items`/`total`/`history`），页签失败后也能
  正常刷新，不再出现按钮转圈但列表不动。

### 文档

- 代码地图补网关调用记录的 `provider_ref` / `base_url` 字段与工作台的模型展示；
  README 子 Agent 工作台说明补一句。

### 测试

- `tests/test_gateway_resilience.py`：`model.started` 必须带模型 ID、渠道名与端点。
- `tests/test_session_experience.py`：缺运行依赖被翻译成人话、报错点名无 Key 渠道、
  失败结构可直接喂页面。
- `tests/test_agent_workbench.js`：模型/渠道采集与显示（含渠道名缺失时退回端点主机）。

## [0.26.0] - 2026-11-01

会话页多了「经验」页签：这次会话学到了什么就在它自己的页面上，自动提炼没产出时
可以手动补一次。

### 新增

- **会话页「经验」页签**：列出本会话产出的经验（标签、适用场景、来源模型与时间），
  右侧是本会话的提炼记录——自动/手动、成功/空/失败/跳过都留痕，跑偏的条目可以
  就地删除（删除仍走系统审计）。
- **手动提炼**：`POST /api/sessions/{id}/experience/distill`。自动提炼因为模型
  不可用、会话被中断或判定「没有活动」而跳过时，用户可以在页面上补一次；与收尾
  提炼共用同一段提示词与落库逻辑（`runtime._distill_experience`），审计里多记一个
  `trigger: manual`，自动与手动分得清。结果照实返回（`ok`/`empty`/`unparsed`/
  `error`），失败原因写进提炼记录，不当成功。
- **战报从落盘状态重建**（`web/session_experience.py`）：任务原文、目标、结局、
  Flag 统计、发现与失败路线分别取自会话对象、`flags.json` 与黑板的只读查询，
  所以已停止、已中断的会话也能提炼，不依赖运行中的 runtime。
- **并发与成本兜底**：同一会话同时只跑一次提炼（第二次返回 `busy`）；会话还在跑、
  或确实没有任何活动时直接给出原因，不白烧一次模型调用。

### 文档

- README 会话页说明补上「经验」页签；代码地图补 `web/session_experience.py` 与
  两条会话级路由。

### 测试

- `tests/test_session_experience.py`（新增 20 项）：本会话过滤与倒序、坏库空态、
  战报口径（Flag/发现/失败路线/任务原文回退）、阻断原因、手动提炼落库与审计、
  模型失败如实回报、并发 `busy`、无模型退化、路由 GET/POST（409/200）与前端接线。
- `tests/test_experience_page.js`：新增页签场景——有经验、空态、运行中禁用、
  手动提炼成功、被拒后提示与按钮还原。

## [0.25.1] - 2026-11-01

提醒与持久化的打磨：一轮积压不再糊一屏通知，`flags.json` 缓存按 `(mtime, 大小)`
判定，`meta.json` 的原子替换在 Windows 上被占用时会重试。

### 修复

- **会话 meta 落盘重试**：新增 `web/sessions.py::replace_with_retry`。杀毒/索引
  服务正在读 `meta.json` 时，`os.replace` 会短暂抛 `PermissionError: [WinError 5]`；
  会话每收一条消息都要落一次盘，一次抖动就把用户的一条消息变成 500。现在最多重试
  5 次（20/40/60/80 ms 递增），仍失败才抛原异常。
- `tests/test_user_context_ingress.py` 的临时目录补
  `ignore_cleanup_errors=True`：与前几次修过的临时目录问题同源——Windows 上句柄
  没释放时清理会抛 WinError 5，红的是环境而不是代码。

### 优化

- **`/api/notifications`**：
  - `flags.json` 的解析缓存键改成 `(mtime, 字节数)`——只比 mtime 会漏掉同一时钟
    刻度内的第二次写入；
  - 缓存满了丢最早的一条（并按最近使用重排），不再整表清空；
  - 会话没有解出的题时不再多 stat 一次、也不去算标题；
  - 响应新增 `truncated`：`items` 只给最近 60 条，计数是全部条目的实数，客户端
    据此知道「还有没列出来的」。
- **前端提醒**：一轮最多弹 3 条系统通知，其余折成一条「另有 N 条提醒」汇总（条目
  照样记已读，下一轮不会再响）；设置页多一行「最近提醒」，把最新三条压成一句话，
  不用等通知弹出来才知道有什么。

### 测试

- `tests/test_web_notify.py` +3：同一 mtime 下大小变化要重读、缓存有界且淘汰最早、
  `truncated` 口径。
- `tests/test_notify.js` +2：一轮 5 条只弹 3 条加 1 条汇总且已读记全、`brief()`
  的类别/正文/会话名拼装与兜底文案。
- `tests/test_session_archive.py` +2：`replace_with_retry` 短暂占用后成功、
  重试有上限且最终抛出。

## [0.25.0] - 2026-11-01

- **解出题、或灵枢卡在需要你拍板的问题上时弹系统通知**：新增
  `GET /api/notifications`（`web/notify.py` + `web/routes/notify.py`），把
  「此刻值得叫醒用户」算成条目推给前端——`solved` 取自会话目录 `flags.json`
  里 `accepted is True` 的 Flag（落盘数据，控制台重启后依然成立），
  `question` 取自会话内待答队列（与界面上的提问卡同源，进程内状态，重启即
  清空，不假装还在）。未判定与判错一律不算解出。读盘容错：文件缺失、半截
  JSON、字段类型不对都当作没有这条，一条坏记录不会把整轮提醒打断；
  `flags.json` 按 mtime 缓存解析结果，几十个会话不必每轮重读磁盘。
- **前端 `notify.js` 只管弹、不管记**：浏览器给了通知权限就走系统通知（点
  一下回前台并跳回那个会话），没授权或浏览器不支持就退化成页面内提示加
  标签页标题计数，不静默；已读留在 `localStorage` 里按条目 id 去重并封顶
  400 条——多开几个标签页，各看各的屏，服务端不替谁记「已读」。正看着那个
  会话、屏幕上已经有提问卡时不重复弹。拉取挂进原有单一调度器（可见 15 秒、
  隐藏 30 秒），不另开定时器；启动时先查一次，重开控制台不必干等一轮。
- **设置里多一页「通知」**：权限状态、提醒开关、待提醒计数、发一条测试通知、
  清空已读。通知权限只在点按钮这个用户动作里申请，不在页面加载时弹框。
- **验包加三件套探针**：`_work/validate_release.py` 起控制台后除了 `GET /`，
  再验 `/api/notifications`、首页的通知分类与 `/static/js/notify.js`——出厂
  包少一件就等于没这功能。
- **测试**：新增 `tests/test_web_notify.py`（21 条：只有 `accepted is True`
  算解出、id 跨轮稳定、mtime 变了缓存失效、坏 JSON／坏队列／坏字段容错、
  排序与封顶、`revision` 只在 id 变化时变、路由契约，以及真实 `create_app`
  下接口／首页／静态资源三件套和前端接线结构）；新增 `tests/test_notify.js`
  （9 组：系统通知、重复拉取不重响、点通知跳会话、无权限退化、正看着不打扰、
  开关关着不攒、拉取失败静默、坏存储、已读封顶、测试通知按权限如实返回）；
  `tests/test_polling.js` 补提醒档位与停表，`tests/test_settings_layout.py`
  的设置分类与面板清单加上通知页。顺手把 `test_usage_storage`、
  `test_web_auth`、`test_web_search` 里 4 处 `with sqlite3.connect(...)`
  改成 `closing(...)`：那个写法只提交不关句柄，Windows 上临时目录因此删不掉，
  机器 `%TEMP%` 不可用时（本机就这样）会一路留在仓库里。
- **源码分发包补上前端测试**：新增 `MANIFEST.in` 的
  `recursive-include tests *.js`。setuptools 默认只收 `tests/` 下的 `*.py`，
  0.24.3 及更早的 sdist 里只有前端源码、没有前端测试，从源码包构建的人跑不了
  `node tests/test_*.js`（本次 sdist 里 25 个 JS 测试文件已齐全）。
- **文档修订**：`README.md` / `README_EN.md` 的设置分类表加「通知」并说明
  提醒口径、退化行为与多标签页取舍；`docs/02-架构总览与项目结构.md`、
  `docs/10-代码地图与关键函数索引.md` 补新模块与前端文件条目。

## [0.24.3] - 2026-11-01

- **管理员密码改成首次启动由使用者自己设**：新增
  `python -m spiritscout --set-admin-password`（`--admin-username` /
  `--if-missing` / `--password-stdin`），启动脚本在还没有管理员时先跑它，
  交互式输两遍、回显关闭、只把 scrypt 加盐哈希写进工作区 `admin.db`。
  明文不进命令行、不进日志、不落盘；非交互环境（脚本/CI、管道里起服务）
  自动跳过，绝不卡住启动；回车两次即「不设密码，只绑回环地址」。便携包的
  `1-启动服务.bat` 与仓库的 `start-local.ps1` 都走同一条命令，不再依赖
  文档里那句「自己 set 一个环境变量」。
- **打包加凭据闸**：`_work/build_release.py` 组装时清掉
  `admin.db` / `auth.key` / `vault.db` / `vault.key`，`make_zip()` 前再断言
  一次 `data\` 里没有它们，发现就拒绝出包。用户设的密码属于他本机，不可能
  也不该随包分发。
- **验包不再把自己的字节码打进包**：`validate_release.py` 起控制台时带
  `PYTHONDONTWRITEBYTECODE=1`，并在清场阶段删掉 `app\**\__pycache__`；
  `make_zip()` 出包前再剪一遍。此前验包会在 `app\src\` 旁边写回 112 个
  `.pyc`，然后被 `--zip-only` 一起打进发布包——自己代码的陈旧字节码。
- **管理员库的只读检查不再建库**：`AdminStore.has_admins()` / `_hash_for()`
  改成库不存在时直接返回、存在时用 `mode=ro` 连接。以前一个陌生请求戳一下
  登录接口、启动脚本探一次，就会在「还没设密码」的机器上留一个空
  `admin.db`，让首次启动的判断失真。`upsert()` 现在内置
  `validate_credentials()`，格式校验收口到唯一写入口。
- **`.env` 盖掉本地密码会留一行告警**：环境变量凭据优先是部署约定（Docker
  一键脚本写 `.env` 就靠它），但它会悄悄替换使用者首次启动设的那份密码；
  现在同步覆盖时打一条 `WARNING`，并提示 `SPIRITSCOUT_ADMIN_SYNC=0` 可关闭。
- **文档修订**：根 `README.md` 的版本与产物清单回到实际（此前还停在 0.23.1
  与 0.23.1 的三个资产名），补首次设密说明；便携包 `使用说明.txt` 重写
  「三步开始」并新增「管理员密码」章（存哪、明文为什么不落盘、忘了怎么重设、
  包里为什么不带）；`docs/部署与配置.md`、`docs/打包与产物说明.md`
  （文件数/目录数/zip 条目数改成重打后的实测值）同步；`_work/publish_release.py`
  的 tag、notes 文件名与资产名全部从 `__version__` 推导，发新版本不用改脚本。
- **测试**：新增 `tests/test_admin_password_cli.py`（9 条，覆盖 stdin/交互/
  跳过/被拒/哈希不含明文/懒加载密钥），`test_admin_auth_store.py` 补只读检查
  不建库、空库等价无管理员、`upsert` 拒绝非法凭据、环境变量覆盖有告警；
  `test_host_guard.test_hardening_drops_inherited_aces` 修掉一条一直红着的
  断言——`Mandatory Label\Low Mandatory Level:(I)(NW)` 是系统完整性标签，
  `icacls /inheritance:r` 不动它，而且它必须留着才撑得住「证据目录只读」。

## [0.24.2] - 2026-10-31

- **新增《打包与产物说明》**（`docs/打包与产物说明.md`），把「打出来的包是什么」
  写成一份能独立看懂的文档：三种产物各给谁（便携包给最终用户、wheel 给开发者、
  sdist 给审源码的人）；便携包四个顶层目录的分工与逐层内容；`runtime\` 为什么占
  650 MB、`python.exe` 为什么必须放在该层根上；构建时剥掉 `tests/` 与
  `__editable__*.pth` 各自防的是什么；`configs\system.yaml` 里五个路径键被改写
  成 `data/workspace/...` 的原因；`data\` 出厂状态与运行后长出来的完整结构；
  启动脚本每个环境变量的用途（尤其 `PYTHONNOUSERSITE` 与
  `LITELLM_LOCAL_MODEL_COST_MAP`）；三步构建为什么 zip 必须排最后；以及拿到包
  后的自检顺序和四种起不来现象的归因。文档里的体积与文件数都是实测值
  （28564 个文件 / 3870 个目录 / zip 28562 条目），不是估算。
- **提交前自动同步运行期经验快照**：新增 `experience-export/export_experience.py`
  与 `git-hooks/pre-commit`，每次 `git commit` 从 `.spiritscout/experience.db` 读
  会话收尾提炼的洞察，与已提交的 `experience-export/experience-insights.json`
  合并后一并提交。合并只增不减——库里有的按库里字段覆盖，库里没有的历史世代原样
  保留，不因本机重建工作区而丢失沉淀；内容没变化时不改写文件（`generated_at`
  也不动），因此不会每次提交都刷一条空 diff。导出沿用既有脱敏口径（链接 / IPv4 /
  flag 字面量 / `sk-`、`ghp_`、`xox` 形态密钥 / 回环地址归一），写盘前再对产物做
  一次反向校验，命中即失败。本次快照 113 → 163 条（113 条历史世代 + 50 条当前
  运行库）。钩子属于本机状态、不进版本库：克隆后执行
  `python experience-export/install_hook.py` 装一次（`--check` 查、`--uninstall`
  卸），`git commit --no-verify` 可临时跳过；运行库缺失或被控制台占用时钩子只
  提示并放行提交。钩子与脚本在 `.gitattributes` 里固定为 LF，避免
  `core.autocrlf=true` 的机器把 `#!/bin/sh` 转成 CRLF 后 bad interpreter。

## [0.24.1] - 2026-10-31

- **修：提交任务后附件没真正清掉，下次选文件会复活**。`bindAttach` 在模块加载
  时就捕获了 `S.homeFiles` 的数组引用，而提交成功后原先写的是 `S.homeFiles = []`
  ——换了个新数组。闭包从此攥着一个孤儿数组，后果连着三条：下次选文件时 `push`
  进的是旧数组，`renderFileChips` 把上一轮已经提交过的附件又画回来；登记状态永远
  是空的，发送键恒灰；提交时 `[...S.homeFiles]` 取到空快照，附件静默丢失。现在
  统一走新增的 `clearFileChips()` 就地清空（`files.length = 0`），闭包与状态始终
  指向同一个数组。会话输入坞的 `S.compFiles` 是同一个写法，一并修掉。
  新增 `tests/test_attach_clear.js` 锁住这个契约：清空后引用不变、DOM 同步清空、
  清空后再选文件不会带出旧附件、提交快照读得到当前真实状态。

## [0.24.0] - 2026-10-31

- **CTF 不再校验输入完备性，点了执行就开工**。以前选 CTF 模式却没给赛题清单、
  没写 URL、没传附件、也没平台档案，创建会话时会被直接拒掉，让人对着表单反复
  猜「到底缺哪一项」。现在一律放行：有清单用清单，有 URL 按 URL 合成题，有附件
  按离线题合成，什么都没有就拿任务原文当题面（行首一句作标题，全空时给中性壳）。
  缺的信息由灵枢在运行期自己开口问——它比表单更清楚该问什么。SRC 模式的目标
  校验保持不变：没目标真的无处安放，模型再问也变不出来。
- **便携包预置做题经验**。`.spiritscout/experience.db` 里积累的实战洞察现在随包
  发出，收包的人开箱就带着这批判读经验，不用从零攒。新增内容都是「怎么判读」
  而非「打什么」：云靶场实例回收后坐标失效、连接超时在按需实例上应先当成实例
  生命周期信号、零轮次战报不能当作难度或防护证据、赛事入口令牌过期与靶场下线
  难以区分、赛事接入层与题目实例层可达性互不蕴含。README 与包内使用说明都新增
  了「做题经验包含什么」一节，讲清知识库（`security_skills.json` + `seed.py`，
  随 `app/` 分发）与经验库（`experience.db`，预置 + 收尾自增长）两层结构、
  字段含义，以及归零与迁移办法。

## [0.23.1] - 2026-10-31

- **启动器自己把环境装上**。本机启动器原来缺依赖只会打印安装命令就退出，要人再
  复制粘贴跑一遍；现在缺运行依赖、或本体压根没 `pip install -e` 进这个 venv
  （这时 `python -m spiritscout` 连模块都找不到，却不体现为「缺某个包」），启动器
  直接在仓库根 `pip install`，**装完重新探一遍确认真能用才放行**，只有 `-NoInstall`
  才退回纯提示。可选工具包同样尽力补装，但装不上只降级 CTF 工具链、不拦启动。
- **缺环境仍然只报命令，不动手**。没有 venv、venv 里的解释器跑不起来、版本低于
  3.11、或 venv 里没有 pip，这几种都不是「补个包」能解决的——重建 venv 的影响面
  比装几个包大得多，所以只给精确命令。没有 venv 时会先读本机 `py -0p`：有 3.11+
  就给出对应的 `py -<版本> -m venv`（取版本最低的那个，新版 Python 上 gmpy2、
  z3-solver 常还没有预编译轮子，跟着最新版走容易卡在源码编译），一个都没有才提示
  装 Python。
- **依赖探针补了两项盲区**。`pip` 表示这个环境还有没有 pip（缺了自动补装无从谈起），
  `self_version` 表示本体装没装。另外单独给 `source_version`：editable 安装的
  `.dist-info` 是当初 `pip install -e` 打的快照，源码一路往前它不动，本仓库的 venv
  里就同时存在「元数据 0.12.9 / 实际跑的是 0.23.0」——两者分开报，启动器只提示不拦，
  免得横幅照元数据念出一个没人用的版本号。
- 自动安装失败给换镜像的现成命令；pip 加了 `--retries/--timeout` 上界，断网时几十秒
  就报错退出，不再无限等。安装输出逐行走信息流而不是 `Out-Host`：重定向到日志文件
  时 `Out-Host` 没有宿主可写，实测会让双击的窗口变成静默挂死。

## [0.23.0] - 2026-10-30

- **CTF 会话解出 Flag 就停，没解出就一直解**。收手快路原来要求「Flag 已收 **且**
  全部节点跑完」，于是一道题已经解出来了，还在继续侦察、补测、铺新节点——纯烧
  token。现在普通 CTF 拿到 Flag 立即收手，不再等剩余节点。
- **反方向同样堵住**：以前「无就绪任务 + 无未完成节点」时，哪怕一个 Flag 候选都
  没提取到也会走「无新发现」收场。普通 CTF 未解出现在会回元规划接着试，不空手
  收兵。这里只管「什么时候该停」，没有加任何回合上限——没解就一直解。
- 判定分两种：有提交接口时认平台裁决，提取到但没被接受仍算没解出；离线题没有
  裁决方，`accepted` 永远是 0，以是否提取到候选为准。
- 边界没变：平台托管多题按平台完成态判（一题得分不等于整体完成）；SRC 模式不走
  这条快路，漏洞挖掘没有「一盘到底」的完成信号。

## [0.22.0] - 2026-10-30

- **派工改成并行优先，同一道题也能一次铺开多个方向**。并行执行的机制一直在
  （就绪节点全部 `create_task` 派出去），缺的是规划器从没被要求过这么做——它默认
  一题一节点、串行试完再派下一个，单题任务因此几乎没有加速。规划约束里现在明确
  要求：彼此没有依赖的方向（多道题、一道题的多条独立线索）一次铺开成多个节点同时
  开工，按 `available_tactics` 的专长落在不同子 Agent 上；只有后一步真要吃前一步的
  结果时才写 `depends_on`，猜测性的先后顺序不算依赖。同题并行的节点用「战术@序号」
  区分，否则会被当成重复节点丢弃。
- 并行度仍由模型按实际可推进的方向决定，没有在后端写死节点数或拆分数：凑数的、
  彼此重复的节点不该出现。

## [0.21.0] - 2026-10-30

- **附件可以直接拖进输入区**。新建任务和会话输入坞都支持把文件拖进来，松手就进
  附件列表；点击选取照旧保留，两条路走同一段逻辑。拖拽高亮用进出计数判断是否真
  离开区域（子元素之间移动不会闪），只接带 Files 的拖拽——拖一段选中的文字仍交给
  浏览器原生处理。
- **发送键改成「有文字或有附件」就能按**。以前只认文本，只拖了附件、没写字时按钮
  是灰的，虽然点下去能发。
- **侧栏宽度跟着窗口伸缩**。原来固定 236px：宽屏上项目名和会话标题被截得太狠，
  中等宽度又占掉太多比例。改成 `clamp(212px, 17vw, 300px)`，中等宽度再收一档；
  单列布局时会话列表高度按视口比例取，不再写死 180px；层级缩进也收窄，长名字
  一律行内省略，不许撑宽侧栏。
- **CTF 模式不再因为附件「类型不对」被拦**。校验里从来没有后缀白名单，问题出在
  「暂存解析不出文件」时 `has_uploads` 会退回 False，于是明明拖着 r.rar 却收到
  「CTF 模式需要赛题清单」。现在只要请求里带了 `upload_ids` 就认账——赛题附件本来
  多是 zip/rar/7z 压缩包，材料化那步若真失效会单独报「附件过期」。留下的拦截只剩
  一种：纯文本、没有链接、也没有任何附件。
- **修复「开始执行」后误报「会话已不存在」**。上一版给 `openSession()` 加的守卫
  会拿本地会话列表判断存在性，但刚创建完的会话要等下一次列表刷新才出现，于是新
  会话一进去就被挡下并报错（从仪表盘、项目页、经验页打开已归档会话同样被误伤）。
  守卫已去掉，真被删掉的会话仍由 `refreshState()` 的 404 收口。

## [0.20.3] - 2026-10-30

- **提炼记录不再随会话删除一起消失**。原来 `_distill_history()` 只扫
  `sessions/<id>/audit.jsonl` 的尾段，会话一被清理，那次提炼就永远查不到了——
  经验库里明明还留着它产出的条目、`source_session` 也指得清清楚楚，页面上却是
  「暂无提炼记录」。现在两个来源合并：
  - 经验库按 `source_session` 聚合，给每个产出过经验的会话补一条成功记录；
  - 现存会话的审计尾段仍然首选，失败、跳过、无新增这些没产出经验的结论只在日志里；
  - 同一会话以日志为准（字段更全），日志里没出现过的才用库里的补。
  经验库里的时间戳是 Unix 秒，统一转成 ISO 再给前端（前端按它截前 19 位显示）。

## [0.20.2] - 2026-10-30

- **会话在别处被删掉后，前端不会一直卡在它上面**。以前停在某个会话页时，如果这条
  会话在另一个标签页被删、或后端把它清理掉，页面会留在原地并每轮询一次弹一次
  「会话不存在: sess-xxxx」，侧栏那一行也还挂着，点了又跳回同一个死页面。现在：
  - `api()` 把 HTTP 状态码挂到异常上，调用方能区分「会话没了（404）」和别的问题；
  - 拉到 404 就地收口——摘掉本地记录、停流、清快照、退回首页，只提示一次；
  - 侧栏点到本地列表里已经没有的会话时不再切页，直接摘掉那一行并提示；
  - 列表接口连两轮都缺当前会话才认定被删，避免把刚建好、还没进列表的会话误踢。

## [0.20.1] - 2026-10-30

- **任务坞只在会话页出现**。它挂在 `body` 下，是整个界面里唯一能盖在所有页面上的
  浮层；以前切到仪表盘、资源、设置页之后它还留在原地，有会话正在等你回答时更像是
  一个甩不掉的弹窗。现在切到别的页面就收起，切回会话页再出现——「暂时」隐藏，
  不丢任何状态，也不影响点开列表跳转到对应会话。

## [0.20.0] - 2026-10-30

- **技能库从「盲取三个」变成「按相关度挑」**。灵枢一直挂着 206 条安全技能卡
  （NoorQureshi/security-skills，MIT），子智能体决策时也确实会把 `reference_skills`
  带进输入——但这条链路三处都不通，实际效果接近随机取三条：

  1. **检索词漏了任务原文**：`base.py` 只拿 `node_title` + 角色名去匹配。一道
     「PHP 反序列化拿 flag」的题，`node_title` 往往是「分析目标」这类无信息量的
     阶段名，而 `payload["mission"]`（完整题目描述）就在旁边没人用。
  2. **匹配是「任意词子串命中」**：不分字段、不排先后、不限条数。描述里一出现
     "web" 就把所有带 web 的技能一起返回，调用方只能盲取前三个。
  3. **中英没搭桥**：206 条正文全是英文，任务描述是中文。用户说「逆向」「固件」
     「域控」，正文写的是 reverse / firmware / domain controller——不搭桥就是零命中。

  现在中文术语按别名表展开成技能库里的英文说法（「委派提权到域控」一次展开出
  delegation / privilege escalation / domain controller），按字段权重打分
  （`skill_id` > `domain` > `tools` > `body` > `description`），再用 IDF 压掉
  「injection」「bypass」这类满地都是的词，最后按分数取前 4 条。`kb_search` 复用
  同一套算法，不再自己维护一份更粗的匹配。

  实测 8 条真实中文描述，第一名全部对症：

  | 任务描述 | 命中 |
  | --- | --- |
  | 帮我解这道 PHP 反序列化，拿到 flag | `web-deserialization` |
  | 逆向一个 ARM 固件，找出后门 | `reverse-eng-firmware` |
  | 这个网站有 SSRF，读一下云元数据 | `cloud-imds-ssrf` |
  | Kerberos 委派提权到域控 | `ad-delegation-abuse` |
  | JWT alg 混淆，把 role 改成 admin | `web-auth-jwt` |
  | 安卓 APK 抓包看签名算法 | `mobile-apk-reverse` |
  | 内存取证看看有没有被注入 | `ctf-forensics` / `defense-forensics` |
  | SQL 注入绕过 WAF 拿数据 | `payloads-waf-bypass` |

- **技能卡注入了，还得交代它是干什么的**。以前只塞 `reference_skills` 数组，提示词
  里一个字都没解释，模型只能猜这几段英文 markdown 的用途。现在同时给一句
  `reference_skills_hint`：这些是参考事实（适用条件/工具/常见坑），不是步骤序列，
  现场证据优先——照着技能卡一步步做，正好会变成 `AGENTS.md` 明确禁止的「写死的
  解题模板」。一条都没匹配上时不注入空数组，省下位置。

- `skills()` 新增 `limit` 参数：按相关度取前 N 条，而不是按字母序取前 N 条。
  UI 的资源搜索也跟着变准（同一个函数）。

- 新增 `_skill_terms` / `_skill_idf` / `_skill_score` / `_rank_skills` 与
  `reference_skills_for`，检索逻辑集中一处，三个调用点共用。

## [0.19.0] - 2026-10-30

- **Flag 页可以一键复制了**。以前拿到 flag 只能手动选中那串等宽字符，鼠标一抖就
  少一位——提交判错还以为是 flag 本身的问题。现在每张卡右下角有颗「复制」按钮，
  点一下值进剪贴板，按钮当场变绿显示「已复制」，1.4 秒后自己复原。

  两条路都留着：`navigator.clipboard` 只在安全上下文（HTTPS 或 localhost）可用，
  从局域网 IP 打开控制台时是 `undefined`，这时退回隐藏 textarea + `execCommand`。
  两条都不通就如实显示「复制失败」，不假装成功。

  复制是异步的，等待期间列表可能被 SSE 重渲染；改的是那颗旧按钮，不会串到别的
  卡片上（旧节点已脱离文档，改它无害）。

- 值和按钮分两行：值那行是等宽长串，按钮压上去会挡字，挪到下面的 footer 靠右收边。

## [0.18.1] - 2026-10-30

- **终端窗口不再只说第一句话**。原来 `python -m spiritscout` 打出「灵枢 Web 控制台:
  http://…」就进 `uvicorn.run()` 阻塞，此后窗口一言不发。可那行提示打出时监听还没
  建起来——照着点过去可能连不上；跑起来之后跑了多久、手上几个会话、吃了多少内存，
  也全得另开任务管理器看。

  现在换成可控的 `uvicorn.Server`，另起一条守护线程：等端口**真能收下 TCP 连接**
  再喊一次就绪，之后按间隔报状态。

  ```
  灵枢 Web 控制台: http://127.0.0.1:8010  (管理员登录已启用，并发上限 4，Ctrl+C 停止)

  [就绪] 浏览器可以打开了: http://127.0.0.1:8010
         每 60 秒报一次状态；Ctrl+C 停止

  [状态] 已运行 01:00 · 会话 2（运行中 0） · 内存 244 MB
  ```

  几个取舍：

  - 探活用真实 TCP 连接，不猜固定秒数——首次启动要建库、预热模型，多久说不准，
    猜短了提示是假的，猜长了白等。
  - 守护线程里取数失败只丢那一项，不把服务带崩；`psutil` 不是核心依赖，没装就
    少报内存，其余照打。
  - 90 秒还连不上会打一行提示，不让窗口哑着。
  - 主线程仍归 `server.run()`——信号处理只能在主线程装，挪进守护线程会直接抛
    `signal only works in main thread`，Ctrl+C 就废了。

## [0.18.0] - 2026-10-30

- **后台跑的任务不再失联**。以前任务一开、你切去设置或去看别的，界面上就一声不吭
  了——想回去只能凭记忆翻侧栏。现在左下角浮一条「N 个任务在后台运行」，点开列出
  每条的状态（排队中 / 运行中）和标题，点一行直接切过去；全部收尾后自己消失。

  只报状态不报进度：别的会话跑到第几步前端并不知道（`S.state` 只装当前会话），
  与其画一条假的进度条，不如让人点进去看真的。

  「后台」定义为「未终结 且 不是当前视图正在看的那个」——正在看的那条不算后台，
  否则坞会一直杵在眼前。这条判断收在 `backgroundTasks()` 里，渲染和轮询共用一份。

- 轮询条件一并修了。原来 `isRunning` 只看 `S.state`，没开会话时
  `TERMINAL.has(undefined)` 为 `false`、取反成 `true`，于是一直按 3 秒一轮空拉；
  现在「当前会话在跑」或「别处还有任务在跑」才算有活。

- 启动时自动打开哪个会话也改用同一份判断（优先后台在跑的那个），不再自己重算。

## [0.17.2] - 2026-10-30

- **修两个会误导人的错**。`local-llm` 的错误提示里，`_fail` 先判了 `URLError` 才判
  `HTTPError`——可后者是前者的子类，于是端点明明回了 400（说「不认识这个字段」），
  用户看到的却是「连不上，后端起没起」。判断顺序调过来，400 就说 400。

  另一处：`local_llm_chat` 的参数直接用 `int()` 转，模型把 `max_tokens` 写成
  `"abc"` 时抛 `ValueError`，被当成「未知工具」报回去——工具名没错，错的是参数。
  现在数字转不动退回默认值，布尔按字面意思读（`bool("false")` 是 `True`，这个坑不小）。

- **`local_llm_mcp` 拆开写**。补全那段从 78 行压到 33 行：挑模型、拼消息、发请求
  （含"端点不认 `chat_template_kwargs` 就摘掉重发"）、从响应里取字段，各归各的函数。
  无参工具的 `inputSchema` 和默认采样参数原来各写两三遍，提成 `NO_ARGS` 与
  `DEFAULT_MAX_TOKENS` / `DEFAULT_TEMPERATURE`。

- `core.js` 的 `show()` 里 `ProjectsPage` 那对 `typeof` 检查收敛成一次。

## [0.17.1] - 2026-10-30

- **经验提炼从设置里搬回主侧栏了**。上一版把模型、MCP、Skill、经验提炼一起收进了设置，
  但经验是天天要看的东西——翻自己攒下的判断和踩坑记录，不该先点齿轮再点分类。现在它
  和任务 / 仪表盘 / 编队 / 项目并排，一点就到。

  设置里保留模型、MCP 接入、Skill 知识、关于四项。`#view-exp` 回到 `<main>` 下当顶层
  视图，`ExperiencePage.open()` 的触发条件一处没改——`show()` 里那句 `view === "exp"`
  照样成立，它只是不再被当成设置分类。

## [0.17.0] - 2026-10-30

- **本机也能当模型用了**。新增 `local-llm` MCP 服务器（`spiritscout.tools.local_llm_mcp`），
  把本机推理端点接成三个工具交给 agent：`local_llm_status` 看后端在不在、有哪些模型、
  延迟多少；`local_llm_models` 列模型名；`local_llm_chat` 单轮提问拿纯文本。模型跑在
  自己机器上，提问不出网、不计费，适合摘要、改写、批量分类这类廉价活——把贵的云端
  模型留给真正需要判断的环节。

  后端走 OpenAI 兼容协议，LM Studio 和 Ollama 都能直接对上：默认
  `http://127.0.0.1:1234/v1`（LM Studio），换 Ollama 就改
  `SPIRITSCOUT_LOCAL_LLM_URL=http://127.0.0.1:11434/v1`。另有
  `SPIRITSCOUT_LOCAL_LLM_MODEL`（默认模型）、`SPIRITSCOUT_LOCAL_LLM_TIMEOUT`（默认 120 秒）、
  `SPIRITSCOUT_LOCAL_LLM_KEY`（端点要令牌时用）。

  **开关在「设置 → MCP 接入 → local-llm」**：配置里默认 `enabled: false`，起来后端再打开；
  关掉就整条从 agent 的工具目录里消失，配置原样留着。它标 `default_risk: readonly`、
  `scope_enforcement: none`——只问本机模型，不碰目标系统，也不触网。

  连不上时不当哑巴：错误里直接说清是「后端没起」（附 `lms server start` / `ollama serve`）
  还是「地址配错」（附 `SPIRITSCOUT_LOCAL_LLM_URL`），使用者照着做就行。

- stdio 这条路上，stdout 只写 JSON-RPC，日志一律走 stderr——混进一行日志客户端就解析崩。

## [0.16.7] - 2026-10-30

- **主界面收成四项了**。侧栏原来挂着八项——任务、仪表盘、编队、模型、MCP 管理、
  Skill 管理、项目、经验提炼；平时真正常用的就前几项，其余的一直占着位置。现在
  只留「任务 / 仪表盘 / 编队 / 项目」，模型、MCP 接入、Skill 知识、经验提炼全部
  收进「设置」。

  **设置是独立界面，不是弹窗**：点侧栏底部的「设置」，主区整块换成设置页——左边
  一列分类（模型 / MCP 接入 / Skill 知识 / 经验提炼 / 关于），右边是对应内容，和
  主界面来回切不丢状态。入口记着上次看的那一页，切去别处再点回来还是它高亮。

  各页原有的渲染逻辑一处没动：`show()` 依旧把分类名记进 `S.view`，所以
  `S.view === "mcp"`、`S.view === kind` 这类判断照旧成立，只是把它们点亮成
  `#view-settings` 里的一个面板而不是顶层视图。`loadModels()`、
  `ResourceConsole.open()`、`ExperiencePage.open()` 的调用时机也原样保留。

- 首页那两个「MCP 管理 / Skill 管理」快捷入口自动跟着走，点了直接落在设置的对应分类。
- 新增「关于」页：版本号（复用侧栏底部那一份，前端不再写第二处版本字面量）、
  主题切换、退出登录，并说明改完即生效、不用重启。

## [0.16.6] - 2026-10-30

- **模型可以停用了，不用删掉重配**。「模型」页每张卡片多了一个「停用」：点一下，
  这个模型立刻退出所有选用环节——编队候选里不出现、命名链不许加进去、会话启动和
  路由挑选也挑不中它；配置、能力标签、上下文窗口、供应商绑定原样留着。想换回别家
  额度、临时避峰、或者先放着以后再看，都不必把整段画像删了重配一遍。停用的卡片
  压暗并挂「已停用」角标，按钮变成「启用」，点回去就恢复。

  过滤做在 `load_model_config()` 里，而不是每个调用点各写一遍：`enabled: false`
  的条目默认不返回，九个消费方（灵枢选模型、建会话、恢复会话、编队校验、命名链
  校验、会话运行时清单、启动注册表）一次性全部生效。只有两处要看到全部——「模型」
  页展示（否则没法再启用回来）与连通性测试（先测通再决定要不要启用，这是正常
  操作顺序），走 `include_disabled=True`。

  翻转状态位走 `modelcfg.set_enabled()`，刻意绕开 `canonical_entry()`：那里按
  `ModelEntry` 全量重新序列化，会把条目里没声明的键抹掉。停用只是改一个布尔，
  不该顺手替用户重写整份画像。对应 API 是 `PATCH /api/models/{model}`，只认
  `enabled` 一个字段，改画像仍走 `PUT`。YAML 里只在停用时留一行 `enabled: false`；
  启用是默认状态，不留冗余行。

  指派与命名链校验共用同一份过滤结果，所以「指派了已停用的模型」会像「指派了已
  删除的模型」一样被拒，不会静默绑定到一个不参与选用的模型上。

## [0.16.5] - 2026-10-30

- **删除确认换成模态弹窗，只换按钮文字不够显眼**。上一版让「删除」变成「删除?」、
  3 秒内再点一次才生效。实际用起来还是太轻：按钮在模型卡片角落，文字一变更像
  加载态，反而招来连点。现在模型与供应商删除都弹居中对话框——遮罩压暗背景、
  确认键标红、焦点默认落在确认键上，Esc / 取消 / 点遮罩都能退。

  弹窗不是只问一句「确定吗」，而是把该说清的事摆出来：删的是哪个模型（等宽字体
  单独占一行，模型 ID 常常是手抄的长串）、挂在哪个供应商、删掉之后编队页指派给
  它的 Agent 会一起失效；删供应商时先数清底下挂了几个模型一并告知。
- **新增 `confirmDialog()` 供复用**（`core.js`）。`armConfirm` 的两段式保留给
  会话、经验这类轻量删除——那些对象重建成本低，弹窗反而打断节奏。配套样式
  `.confirm-dlg` 与 `tests/test_delete_confirm.js` 的模态用例（确认 / 取消 / Esc /
  点遮罩四种出口都验）一并落地。

## [0.16.4] - 2026-10-30

- **删模型不再一点就没**。模型页的「删除」和供应商那排垃圾桶图标原来是点一下
  立刻发请求——模型 ID 往往是手抄的推理接入点，误触一次就得重新配上下文窗口、
  能力画像和思考档位；供应商更狠，删掉它，挂在下面的模型一起失去接入信息。
  两处现在都走会话删除那套两段确认：首击变「删除?」，3 秒内再点一次才真删，
  不动就自己撤销。
- **`armConfirm` 改为按 `innerHTML` 存档**。原来存 `textContent`，图标按钮
  （供应商的垃圾桶）取到的文字是空的，撤销后会把图标抹成一片空白。改存
  `innerHTML` 后纯文字按钮行为不变，图标按钮能完整恢复；新增
  `tests/test_delete_confirm.js` 把「首击不上膛执行 / 第二击才执行 / 超时撤销 /
  图标恢复」四件事都钉住。

## [0.16.3] - 2026-10-30

- **启动前先知道自己缺什么**。新增 `scripts/probe_deps.py`：按 `pyproject.toml`
  里声明的分发名查 `importlib.metadata`，列出缺哪些运行依赖、可选工具包缺几项，
  `--json` 输出可直接喂给启动脚本。只读元数据、不导入模块——光导入 litellm
  一个包就要好几秒，启动自检不该为此卡住。

  配套的本地启动器现在会在起服务前调它：Python 版本不够（要 3.11+）、运行依赖
  缺失、`configs/system.yaml` 不存在、端口已被占用，都在启动前报出来并给出对应
  修法，`-Fix` 可直接装依赖。省掉「进去跑了半分钟才抛 ImportError」和
  「uvicorn 抛 WinError 10048 才发现上一次的控制台没退干净」这两种返工。
- **本地 LLM 接错地方会立刻暴露**。新增 `scripts/check_local_llm.py`：从配置里
  挑出指向本机的供应商，探测它的 `/v1/models`，把实际返回的模型 id 与配置里写的
  逐个比对，对不上时给出最接近的候选。本地模型最常见的两个坑——服务没启动、
  模型名和端点返回的对不上（LM Studio 会把目录名的 `-GGUF` 去掉并转小写）——
  一条命令问清，不用等调用失败再猜。

## [0.16.2] - 2026-10-29

- **浏览器临时档案不再无限堆积**。Playwright 每起一次浏览器，就在会话的
  `browser-output/tmp` 下落一份 Chromium 档案（`GrShaderCache`、
  `BrowserMetrics-spare.pma` 这些），单份 10–20 MB，会话结束也不会自己走；
  实测五个会话攒了 35 MB，全在这一层。

  现在会话收尾时看一眼这一层：**累计超过 64 MB 才清**。宁可攒一攒再动手，
  是因为单份留着不碍事，而每次退出都去遍历几千个小文件并不划算。清理只动
  `tmp`——同级的截图、console 日志与下载文件一律不碰。阈值可用
  `SPIRITSCOUT_BROWSER_TMP_PRUNE_MB` 调整，写 `0` 表示每次都清。
- **进程树用例的观察窗口不再贴边**。那几个「后代被收口了所以不该有写入」的用例，
  原来是 `sleep(.6)` 对上后代的 `time.sleep(.5)`——只留 0.1 秒。机器一忙，后代还没
  轮到写，测试就绿了，等于什么都没验证到。新增 `test_process_budget.reap_window()`：
  窗口按「后代自己的 sleep + 一次启动耗时 + 余量」算，收口真的失效时一定抓得到。

## [0.16.1] - 2026-10-29

- **一轮代码质量修复**，都是能挡住真问题的项，行为对外不变：

  - `zip()` 显式声明 `strict`——同源构造的十处改为 `strict=True`（长度不齐说明上游
    出错，现在会立刻暴露而不是静默取短的那截）；网关里比"上一轮公共前缀"的那处按
    语义写 `strict=False` 并注明原因。
  - 仪表盘生成告警的闭包不再捕获循环变量：`attention` 由 `attention_for(sid, title)`
    工厂产出，会话 id 与标题显式绑定。
  - 五处 `try/except: pass` 收成 `contextlib.suppress(...)`，注释跟着搬到 `with` 上，
    吞异常这件事变得显眼。
  - Windows 环境变量改用标准大写（`PROGRAMFILES` / `PROGRAMW6432` / `SYSTEMROOT`），
    避免非 Windows 环境下大小写敏感导致取不到。
  - 两处嵌套 `if` 合并、能返回值的函数显式 `return None`、`datetime.timezone.utc`
    改 `datetime.UTC`、去掉多余引号注解。
- **ruff 规则集收紧**：在原有 E/F/I/RUF012 之外启用 `B`（bugbear，zip 与闭包这类真坑）、
  `PIE`、`SIM102/105/112`、`UP017/UP037`、`RET502`。中文全角标点、行长与 pydocstyle
  仍然刻意不开——中文注释必然触发，开了只会被大面积 `noqa` 淹没。
- **修打包遗漏**：`pyproject.toml` 的 `package-data` 只列了 html/js/css，上一版新增的
  `favicon.svg` 没进包，`pip install` 之后图标 404。
- **README 重写**（中英双语）：补上"它是什么"、"三种模式的差别"、"界面九块视图"、
  "跑通第一个任务"、"工作原理"、配置文件/环境变量/数据目录三张表、以及七条常见问题；
  顶部导航与锚点同步，Docker 命令补上 `doctor` 与 `migrate`。
- **进程树类用例不再因为机器忙而误报**：新增 `tests/process_budget.py`，先量一次
  裸启动耗时再按倍数放大超时预算。`0.7` / `2` / `3` 秒这些数字表达的是「超时该有
  多短」，不是「启动该有多快」——机器被别的进程占满时裸启动能从 0.05 秒涨到 4 秒，
  写死就会把「还没起来」判成「挂死」（表现为 `执行超时`、`'started' not found in ''`）。
  `test_close_reaps_grandchild_after_parent_exit` 另加了 ready 握手：父进程等孙进程
  真被拉起再退出，测的才是收口而不是启动速度。机器正常时预算一字不变，测试强度不变。

## [0.16.0] - 2026-10-29

- **写 WP 之前先确认一遍信息**。以前点「生成 WP」就直接开写，团队名称只能拿会话
  标题凑、方向全凭题面标签猜；现在先出一页信息表，填过的记住，下次带出来：

  - 团队名称、队员组成、所属单位、参赛赛事、补充说明——**全部可以留空**，留空的
    在模板里写「（待填写）」，不影响生成；
  - 每道题一个方向下拉（WEB/PWN/REVERSE/MISC/CRYPTO/DS/IOT），默认填好自动判定
    的结果，认不出的题会明说「按题面认不出方向，默认归到 MISC」；改过的方向直接
    决定正文分章，写手不再自作主张归类；
  - 填过的信息落 `工作区/wp-profile.json`（原子写、读到坏档回落空），下一份 WP
    直接带出来；清空即忘掉，标题回到会话名；
  - 「取消」回到原来的预览或空态，不发请求、不动已存信息。
- 配套接口：`GET /api/sessions/{id}/writeup/options`（上次的信息 + 每题自动方向）、
  `POST /api/sessions/{id}/writeup` 增加可选请求体 `{team, directions}`——不带就
  沿用上次那套，与老调用完全兼容。
- 新增测试 19 例：`test_web_writeup_profile.py` 14 例（空默认、往返、坏数据收拢、
  损坏文件回空、信息页内容与模式闸门、记住/沿用/清空、方向覆盖、非法方向回落、
  超长与未知字段 422）、`test_writeup_doc.py` 补 5 例（扩展字段进材料、手改分章
  优先、兜底渲染填过的字段与全空两种）。`test_writeup_tab.js` 扩到覆盖信息页：
  带出上次信息、取消、提交体里的队员拆分与分章映射。

## [0.15.1] - 2026-10-29

- **控制台有了自己的图标**。浏览器标签页、书签栏和移动端工具栏不再是空白页图标：

  - `static/favicon.svg` 是自包含的矢量图标——琥珀底 + 「枢纽与三向协作」的米白
    图形（中心节点向三个卫星节点分岔，多智能体围绕主脑编队，也是「灵枢」指北的
    意象），任意尺寸都清晰，不依赖字体、不请求任何外部资源；
  - 控制台侧栏与登录页的品牌文字前各加一枚同构的内联 SVG（`currentColor`，跟随
    主题的 `--accent`），与导航图标共用同一条 2px 圆头线性语言；
  - 两个页面都声明了浅/深色 `theme-color`，移动端浏览器工具栏与页面同色；
  - 内联图标带 `aria-hidden="true"` 与 `focusable="false"`：不被读屏念出，也不进
    Tab 序；
  - `base.css` / `login.css` 与两页的 `?v=` 同步更新，避免浏览器命中旧样式缓存。
- 新增 `tests/test_brand_icon.py` 9 例：SVG 可解析且无脚本与外链、`/static/favicon.svg`
  与 `/login` 在未登录时也能取到、两页都引用图标与 `theme-color`、内联图标可解析且
  对读屏隐藏、样式确实用 `var(--accent)`、样式版本串随改动更新（漏改会拿到旧样式）。

## [0.15.0] - 2026-10-29

- **新建任务默认就是 CTF 解题，且记住上次的选择**。以前首页的任务模式是一个
  「请选择任务类型」的空选项，每次都要手动点；现在默认选中 CTF，并且把选择
  记在服务端——

  - `GET/PUT /api/preferences`，落在工作区根目录 `preferences.json`；
  - 重开控制台、换浏览器、清缓存都沿用同一个选择（浏览器缓存不影响它）；
  - 文件缺失、内容损坏、值不认识一律回落 CTF，控制台不会因为偏好文件打不开；
  - 非法模式 `422` 直接拒，不静默改写；写盘用临时文件替换，半个文件不会被读到。
- **CTF 解题模式新增「WP」页签**（在「记录与文件」与「报告」之间，只有 CTF 会话
  出现）。点「生成 WP」，灵枢按赛方解题思路模板撰写本次解答的题目：

  - 模板结构对齐赛方 docx：`团队信息 / 解题情况 / 具体WP`，具体 WP 按
    WEB、PWN、REVERSE、MISC、CRYPTO、DS、IOT 分章，每题给题面要点、分步过程、
    获取 Flag 与截图占位；
  - 材料取自本会话已有的事实：题目清单、过程笔记（黑板任务态）、Flag 与判定；
    `unsolved_ids` 里的题一律写成「未完成」，材料里没有的步骤不许编造；
  - 模型不可用或产出为空时回落到结构化提纲（`wp_fallback`），点生成不会空手而归；
  - 落 `workspace/writeup/wp-<时间戳>.md`（独立目录，不落 `reports/`——那里
    「报告」页签取最新一份，混放会串），支持页内预览与 Markdown 下载；
  - 控制台重启后 `plan` 为空时，逐级回退拿题目：计划 → 落盘题面 YAML →
    从 `flags.json` 的题目 id 与任务原文合成，单题会话照样能写 WP；
  - 写手用的模型清单是**现读**配置并解出密钥的（与跑任务同一路径），
    不会因为控制台启动快照里没带 key 就静默退化成提纲。
- 新增测试 36 例：`test_web_preferences.py` 10 例（默认值、读回、重开服务器延用、
  损坏回落、非法值 422）、`test_writeup_doc.py` 16 例（方向归一、分章顺序、Flag
  归属、错 flag 不算解出、兜底骨架、模型空产出与异常）、`test_web_writeup_api.py`
  9 例（模式闸门、无题闸门、落盘位置、读回与下载、重启后恢复题目、无题面时按
  Flag 合成）、`test_writeup_tab.js` 1 例（空态、生成、渲染、重置与接线）。

## [0.14.1] - 2026-10-29

- **修：删除确认按钮悬停时字消失**。两段式确认（`armConfirm`）给按钮加 `.armed`
  变成红底白字，但 `.armed` 只有两个类，权重低于 `… button.danger:hover` 这类危险
  态悬停规则，悬停一碰就被改回去：

  - 项目/会话页的「删除」：`.btn.danger:hover` 把底色换回 `--bad-soft`（9% 透明），
    字仍是白的——按钮看起来是一块红，字没了。
  - 会话列表的 ✕：`button.danger:hover` 把字改成红色，底色本来就是红，红底红字。
  - 经验条目的「删除」：`.exp-del:hover` 把字改成 `--ink`，红底深灰字。

  现在 `.armed` 的 `:hover` / `:active` / `:focus-visible` 与 `.armed.danger:hover`
  一起写死成实心红底白字，权重压过所有危险态悬停；`.exp-del.armed` 同样处理。
- 新增 `tests/test_css_armed_contrast.py`：解析真实 CSS，按（权重，出现顺序）算出
  按钮在确认态/悬停态下的最终字色与底色，再用 WCAG 对比度判"字还看得见吗"。它同时
  盯住四条真实按钮路径，并带一条自检——把修复前的写法放回去，这套计算必须判它不合格。

## [0.14.0] - 2026-10-29

- **新：题目身份比对——换题时切断上一题的关联**。会话可以续聊、可以重开，
  但"上一道题"的事实不该成为"这一道题"的既有条件。`_run` 在派发前调用
  `_prepare_task_identity`，用 `taskid.identity_of` 给这一轮要做的题算指纹：

  - 指纹取结构化标识（题目 `id`/`title`/`category`/`url` 排序后 SHA-256 前 16 位）；
    没有题目清单时退到授权范围 + 目标 + 平台标识。**任务原文不参与**——它随续聊
    追加消息而变，拿它做指纹会把"接着聊"误判成换题。
  - 指纹相同：什么都不动，续传照旧把上一轮成果当起点（已破的题不重解）。
  - 指纹不同：清空只对上一题成立的六层（资产 / 线索 / 漏洞 / 凭据 / 拓扑 / 任务
    状态），并把 `flags.json`、`competition_progress.json` 改名归档成
    `*.prev-<旧指纹>`——留着会让新题的 Flag 因为"已经提交过"而被去重丢掉。用户
    原话（`user-context`）与身份记录本身保留。
  - 落 `task_switched` 审计 + 一条 `task_switch_notice` 说明，会话摘要留
    `summary.task_switch`；比对失败只记审计、不阻断开工。
- **修：续聊换题时旧题面会盖住新题**。`_rebuild_plan` 无条件沿用
  `launch_request.challenges_yaml`，用户给出新目标也仍按旧题派发——新题根本跑不
  起来，身份也比对不出变化。现在新目标与旧题面不同站时丢弃旧题面；同站子路径
  （"接着看 /admin"）仍视为同一道题的继续。
- 黑板新增 `purge(layer, keep=...)`：按层清理且保留指定记录，历史版本一并删除。
- 新增 `tests/test_task_switch.py`（18 例）：指纹稳定性、续聊不误判、第一次开工
  不清、同题重开保留、换题清六层、`user-context` 与身份记录保留、flag 库归档、
  审计落点、换题判定的跨站/同站边界。

## [0.13.7] - 2026-10-28

- **修：前台窗口把模型 key 打到屏幕上**。`启动服务.cmd` 存成了 UTF-8 **带 BOM**，
  cmd 认不出首行 `@echo off`，于是回显每条命令；`if "%SPIRITSCOUT_REMOTE_LLM_KEY%"==""`
  又把变量展开进命令行，密钥就此留在窗口里。改为：文件无 BOM、判空用 `if not defined`
  （不展开值）、rem 注释一律 ASCII（cmd 按字节读批处理，rem 里的多字节会把行边界搞乱，
  实测会报 `is not recognized`）。现在无论有没有 key，窗口都不出现密钥。
- **修：`start-local.ps1` 一度被存成无 BOM**，`powershell.exe` 按系统 ANSI 代码页解析，
  中文注释乱码、字符串终止符错位，脚本直接语法错停摆。恢复 UTF-8 with BOM。
- **改：没有模型 key 也能进控制台**。原先 `configs/models.yaml` 写
  `api_key: ${SPIRITSCOUT_REMOTE_LLM_KEY}`，配置展开时变量缺失即抛
  `配置引用的环境变量未设置`，控制台根本起不来。密钥本就不该走占位符
  （加密密钥库是落盘密钥的唯一来源），现在 YAML 里 `api_key: ""`，密钥在控制台
  「模型」页填；缺 key 只影响发任务，不影响启动。
- **改：密钥来源优先级明确为 密钥库 > YAML > 环境变量**。`vault.apply_keys` 新增环境变量
  兜底（`SPIRITSCOUT_LLM_KEY_<供应商>`，再退到 `SPIRITSCOUT_REMOTE_LLM_KEY`），值不落盘、
  不进审计；库里有记录时一律覆盖，方便随时在界面上换 key。新增
  `tests/test_vault_key_priority.py` 覆盖四种组合。
- `docs/部署与配置.md` 的自定义渠道一节按新方式重写（含三处来源的优先级与"没 key 也能启动"）。
- 实测：带 key 启动窗口输出无 `sk-`；无 key 启动控制台照常 200；用控制台写一次性假 key
  后连通性测试如期失败、清除后恢复，证明密钥库优先于环境变量。

## [0.13.6] - 2026-10-28

- `_build_infra` 408 行 → **151 行**。基建装配按"开什么"分成四个可单独读的步骤，
  而不是一段从总线一路建到工具目录的长流水：

  - `_open_workspace`（51 行）：工作区、执行台账、工具注册表、用量计费、经验库、
    产物目录与 HAR 导入，返回七个句柄由调用方解包。
  - `_build_builtin_context`（46 行）：内置工具共享上下文（守卫、限速、允许目录、
    按模式装配的搜索服务）。
  - `_open_blackboard`（76 行）：总线、限速器、黑板，以及"历史参考"和"项目记忆"
    两类**非授权**线索的挂载。
  - `_mount_mcp_tools`（168 行）：外部 MCP 握手（上一版已抽出）。

  回收路径不变：`mcp_clients`/`blackboard`/`bus`/`knowledge` 仍由 `_build_infra`
  的 `finally` 统一收口，异常时按原顺序关闭。拆完跑了真实打靶验证（judge 3/3、
  flags 3/3/3、两轮、writeup 正常）。
- 至此三个点名的大函数都到位：`create_app` 991→155、`_run` 447→151、
  `_build_infra` 408→151。

## [0.13.5] - 2026-10-28

- 会话执行体与基建装配各自拆开，剩下两个点名的大函数不再是单块巨物：

  - `SessionManager._run` 447 行 → **151 行**，按关注点抽出 5 个方法：
    `_route_turn`（判这一轮要干什么，108 行）、`_gate_scope`（开工前的范围门，
    113 行）、`_reconcile_plan`（按裁决对齐启动计划，101 行）、`_run_side_agent`
    （旁路子 Agent 会话体，37 行）、`_ensure_platform_profile`（平台档案抽取，
    27 行）。裁决结果用 `_TurnRoute` 传递，`handled=True` 表示"已答复用户并
    收尾"，`_run` 主干的控制流从四层嵌套的 if/return 变成四次
    `await ...; if handled: return`。
  - `_build_infra` 408 行 → **262 行**，外部 MCP 握手整段（149 行）抽成
    `_mount_mcp_tools`，返回并入后的工具目录。宽限期、后台续握、单台失败
    不拖累其余这些时序语义原样保留。

  两处拆分都是纯搬迁：函数签名、调用顺序、异常与回收路径未变。`_run` 拆完
  跑了真实打靶验证（judge 3/3、flags 3/3/3、两轮、writeup 正常）。
- 顺带清掉搬移后不再使用的局部变量（`routed`/`routed_contest`/`resume_turn`/
  `auto_mode`/`route_mission`/`prev_intent` 在 `_run` 中已由结构体承载）。

## [0.13.4] - 2026-10-28

- 控制台路由继续成组搬出，`create_app` 从 991 行降到 155 行（`web/app.py` 从 1338 行
  降到 203 行），内嵌函数从 69 个降到 7 个。新增两个模块：

  - `web/routes/session_detail.py`：`/api/sessions/{id}` 下面那一整套——详情、对话、
    补丁、黑板状态、成果、漏洞、轨迹、执行台账、审计页与事件流、停止/暂停/续传、
    审批与提问、消息、附件、报告与审计下载，连同只读快照器 `_read_state`/`_read_challenge_progress`
    和三个请求模型（`ApprovalDecision`/`QuestionAnswerPayload`/`SessionPatchPayload`）。
  - `web/routes/models.py`：供应商与模型的全部增删改查、密钥入库、拉取模型列表、
    命名降级链、连通性测试，以及"读接口只回公开字段"的两张字段表。

  连同上一版的 `routes/auth.py`、`routes/sessions.py`，`create_app` 现在只剩装配：
  lifespan、首页与静态、dashboard、experience 四块。路由路径、请求模型、响应与
  注册顺序全部不变（`/api/models/naming` 仍先于 `/api/models/{model:path}`）。
- 顺带清掉搬移带出的未用导入（`copy`/`shutil`/`time`/`uuid`/`Iterator`/`quote`/
  `Request`/`FileResponse`/`JSONResponse`/`StreamingResponse`），`app.py` 的模块级
  常量与三个请求模型一并移交新模块。
- 测试跟着改导入源：`test_launch_sessions`/`test_competition_continuous` 的
  `_read_state` 改从 `web.routes.session_detail` 取（函数只是换了文件，行为不变）。

## [0.13.3] - 2026-10-28

- 续聊意图路由不再追问第二次。上一版加的「压成一个单词再问一次」实测在这个渠道
  **0/9 成功**（模型照样回散文，另一次探针也 0/4），每次都白烧 2.5–10 秒的
  一次调用。现在解析不出就直接按措辞兜底，如实标 `source: heuristic`：宁可少花
  一次调用承认是猜的，也不拿无效调用换心理安慰。
- 摘要里的 flag 计数改按提交后的实况覆盖。真机现场：三题全过（`flags.json` 三条
  `accepted`、判题器 3/3），e2e 摘要却写 `extracted: 2 / submitted: 2 / accepted: 2`
  —— 最后一枚 flag 落在 master 汇总与 `submit_all()` 之间的收尾里，沿用旧快照就
  少算一条。现在 CTF 与渗透赛两条收尾路径都调 `_apply_flag_stats` 回写，
  摘要、报告与判题器不再各说各话。
- 控制台路由从 `create_app` 里成组搬出：新增 `web/routes/` 包，
  `routes/auth.py`（登录页、登录/登出、统一安全边界中间件）与
  `routes/sessions.py`（会话创建、旁路会话、Agent 编队与指派、暂存附件收窄）各自
  用 `mount_*` 挂载，`create_app` 只负责装配。函数从 991 行降到 757 行、
  内嵌函数从 69 个降到 56 个，安全边界与登录逻辑不再埋在两千行模块的中间。
  纯搬迁：路由路径、请求模型与响应完全不变，`web/app.py` 的 `LoginPayload`
  改由 `routes/auth.py` 提供。
- 按 ruff 严格规则做了一批机械清理：18 处 `try/except/pass` 换成
  `contextlib.suppress`、两处可合并的 `if`、一处冗余布尔、一处合并 `with`，
  并统一了 import 排序。语义等价，只把缩进层级压平。
- 启动器改前台后的行为在真机复验：关窗口时控制台与判题器一起停，无残留 python
  进程；`8899`/`8010` 同时释放。

## [0.13.2] - 2026-10-28

- 修续聊被一句格式跑偏挡住：`_llm_route_intent` 原先解析不出意图就
  `raise SpiritScoutError("续聊意图应答无效，本轮未派工，请重试")`，用户在续聊框发什么都进不去。
  实测自定义渠道的 `cn:deepseek-v4.1-flash` 完全无视 `response_format=json` 与「只输出 JSON」
  的指令，四次调用四次都回散文（"好的，继续第三题。不过…请把题目发我"），于是这条路径必挂。
  现在按「解析 JSON（含嵌套 `answer`）→ 正则抠 `intent` → 整词匹配 → 把输出压成一个单词
  再问一次 → 措辞启发式」逐级降级，只有模型本身不可用才上抛。降级来源（`model`/`heuristic`）
  与原始输出头写入 `decision.change` 审计，事后能看出这条意图是模型判的还是兜底判的。
- 顺带补了意图同义词收敛（`execute`/`continue`/`chat`/`question` 等映射到四个合法值），
  免得模型换个词就被当成非法应答。
- 同一条根因在决策通道上还有一处更靠内的引信：`chat_decision` 用
  `extract_json(resp.content)` 直接判断「能不能写回决策记忆」，正文不是 JSON 就抛
  `ValueError` 冒到上层——蒸馏、秘书、意图路由这些本来各自能降级的地方一起拿不到响应。
  现在解析失败只表示「这条不进决策记忆」，调用照常返回。
- 经验蒸馏（`experience.distill`）对散文应答改为如实记 `result: "unparsed"` 并带原文头，
  不再伪装成 `ValueError` 堆栈；弱模型下本轮就是没沉淀经验，别让它看起来像系统崩了。
- 本机启动器改为前台：`start-local.ps1` 的判题器不再用 `Start-Process -WindowStyle Hidden`
  起独立进程（关窗口会留下孤儿判题器），改用 `-NoNewWindow` 挂到同一个控制台，控制台本体
  在前台阻塞运行。关窗口或 Ctrl+C 时 CTRL_CLOSE 送到该控制台上的每个进程，两服务一起停。
  根目录新增 `启动服务.cmd` 双击入口（键未设置时给出 `setx` 提示）。实测：关窗口后 8899 与
  8010 同时释放，无残留 python 进程。

## [0.13.1] - 2026-10-28

- 精简进程收口：`TreeGuard` 不再由调用方各自管理采样任务，改为 `async with guard.tracking()`
  统一生命周期；`close()` 一次性收口（原先后加两轮 30ms 等宽复核，现在幂等且已收口即返回）。
  Windows 的 ctypes 句柄、结构与常量合并进单个惰性 `_win_api()`，重复的 `WinDLL` 与
  `argtypes` 声明消失。执行器与 host 沙箱的取消/超时分支因此各少一段样板，顺序约束
  （先收口后代再杀父进程）由上下文管理器保证。
- 统一 UTF-8 输出：新增 `platform_support.force_utf8_streams()`，`spiritscout.__main__`
  与 `scripts/live_cache_benchmark.py` 共用。中文 Windows 控制台默认 cp936，中文提示写进
  管道后父进程按 UTF-8 解码失败，`subprocess` 的读线程会崩掉并把 `stderr` 变成 `None`
  ——此前 `--run-live` 相关用例与真实 CLI 输出读取都因此失败。
- 修复 Windows 打开会话产物崩溃：`web/deliverables.open_artifact()` 原硬用
  `os.O_DIRECTORY`/`os.O_NOFOLLOW`/`dir_fd`（POSIX 专有），Windows 上下载附件抛
  `AttributeError`。现按平台分支：Windows 逐段 `lstat` 拒绝符号链接与重解析点、校验解析
  结果仍在工作区内，再用 `O_BINARY` 打开；POSIX 保留原描述符逐层打开。Windows 分支是
  「先检查后打开」，存在极短替换窗口，已在 `docs/08-当前阶段、边界与不足.md` 注明。
- 本地靶场可反复跑批：`local-range/judge.py` 新增 `POST /api/reset` 清通关记录与实例，
  `run_ctf_e2e.py` 开跑前自动调用——否则上一轮已解会让新回合直接收到「赛题完成」而空转。
- 测试跨平台化：`/bin/echo` 换成 `sys.executable` 内联打印并改用二进制写出（避开 Windows
  CRT 把换行翻成 CRLF）；符号链接用例在无建链接特权时退化为硬链接或只跳过该子项；
  进程被杀后锁句柄回收改为有界轮询；POSIX mode 位断言在 Windows 上跳过并注明原因。
- 模型调用加硬墙与瞬时重试：`_invoke` 用 `asyncio.timeout` 兜住整次调用——SDK 的 `timeout`
  只管单次读写，流式响应可以长时间不吐字也不报错（实测远端渠道一条死流挂了 17 分钟才回
  `Connection error`）。现在到点必断并记 `model.timeout`；连接中断/读超时这类瞬时错误就地
  重发一次（记 `model.retry`），鉴权与额度错误仍立即上抛。本地靶场同一套题的端到端耗时从
  36 分钟降到 66 秒，三题全部 `accepted`。
- host 后端补宿主侧 ACL 收口（Windows）：新增 `tools/host_guard.py`——会话目录 `/inheritance:r`
  去继承、只授权当前用户 SID/SYSTEM/Administrators（别的本地账户读不到本次会话文件）；
  对 `attachments/` 中已存在的证据文件逐个 deny 写（Agent 改不动题面与判定依据，目录不锁，
  平台补投附件仍写得进）。只 deny 写、不 deny 读与 `WRITE_DAC`，`icacls /remove:d` 随时能撤；
  失败不阻断执行，状态记在工具结果 `parsed.hardening`。**仍无读隔离**，边界见 `docs/08` 8.3.4。
- WriteUp 事实性：写手提示词明确「材料没写的原因不要替它下结论」——同一节点多次运行按
  「同一攻击面重复验证」如实陈述，材料没给失败原因时不得写成「LLM 调用失败」。上一版
  报告把重复分支写成「调用失败」，而那一轮失败计数其实是 0。
- 修掉本地靶场串轮：`run_ctf_e2e.py` 原先只覆盖 `knowledge`/`audit`/`report` 路径，
  黑板仍用默认的 `.spiritscout/blackboard.db`（全项目共用）。于是上一轮的 findings 与
  notes 会被下一轮读到——规划据此少派题（"这题已经解过"），写手据此写出上一轮的 flag、
  失败记录和「20+ 分支」。实测连续三轮只解 2/3，改用按轮独立的 `blackboard.db` 后
  立刻回到 3/3。这个缺陷也让此前几轮 WriteUp 里的「LLM 调用失败」有了出处：那是更早
  一轮 401 的真实记录，被共享黑板带了过来。
- 写手产出加结构兜底：`writeup_body` 会识别「日志审查 / 质量问题 / 改进建议 / 记录内部
  矛盾」这类把材料当审查对象的章节，命中就重试一次（附更强指令），仍跑偏返回 `None`
  让调用方回退模板；`digest` 新增 `unsolved_ids` 与 `run_facts`，把「哪些题没解」「失败
  与重试的真实条数」直接交给写手，不用它猜。
- 全量回归 724 项通过、14 项按后端或平台跳过（bwrap 专有 / POSIX 分支），Windows 上零失败。
- 文档：`docs/部署与配置.md` 增加自定义 OpenAI 兼容渠道与 `${SPIRITSCOUT_REMOTE_LLM_KEY}`
  的配置说明；模型密钥只经环境变量注入，YAML 不落明文。

## [0.13.0] - 2026-10-27

- 新增跨平台执行后端：`executor.sandbox_backend`（`auto`/`bwrap`/`host`）。Windows/macOS
  没有命名空间能力时走 `host`——工作目录锁在会话 `sandbox/`、环境变量按白名单重建
  （`HOME`/`TEMP` 指向会话目录，模型密钥等宿主变量不继承）、超时杀整个进程树、
  输出限幅并按调用落盘；工具结果 `parsed.sandbox` 标明实际后端。**host 后端没有文件
  系统隔离**，只适合本机自用、比赛机与研发验证；Linux 缺 bwrap 仍明确报错，不静默降级。
- shell 工具在 Windows 上优先用 Git Bash（从 `git.exe` 反推安装位置，实测排除不可用的
  WSL 启动器 `System32\bash.exe`），可用 `SPIRITSCOUT_HOST_BASH` 指定；`python` 工具用
  项目 `.venv\Scripts\python.exe`，`PYTHONPATH` 指向 venv，工具库与 Linux 部署一致。
- 修复 Windows 超时收口：`taskkill /F /T` 杀掉进程树后 MSYS 管道不发 EOF，`wait()` 与读取
  任务会挂住整条回合；改为杀树后主动关闭传输层、只等已读部分，超时用例由 ~16s 降到 ~6s。
- 新增 `platform_support.TreeGuard`：一次工具调用的进程树收口器。POSIX 靠独立进程组；
  Windows 没有这套语义——父进程一退出 `taskkill /T` 就找不到树，`cmd &` 拉起的后台子进程
  会在工具返回后继续写文件。现在 Windows 侧叠三层：作业对象（`KILL_ON_JOB_CLOSE`）、
  运行期周期采样（venv 的 `python.exe` 是转发器，中间进程先退就再连不回后代）、
  退出时按记录与快照收口；取消/异常路径先收口后代再杀父进程。执行器与 host 沙箱共用，
  `tests/test_audit_repairs.py` 的「工具返回后不得继续产生副作用」在 Windows 上转绿，
  新增 `tests/test_tree_guard.py` 覆盖后端选择、幂等收口与「父退出后孙进程被带走」。
- 沙箱测试按后端分级：bwrap 命名空间遮蔽用例改以 `sandbox_backend() == "bwrap"` 为条件
  （host 后端无文件系统隔离，跳过而非假装通过），新增 `tests/test_sandbox_host_backend.py`
  覆盖 host 后端的执行、作用域、超时、限幅、日志落盘与环境白名单。
- 文档同步 `docs/部署与配置.md`（原生平台范围表 + host 后端配置与工具库装法）、
  `docs/04`、`docs/08`、`configs/system.yaml` 默认注释与工具描述文案。

## [0.12.9] - 2026-10-27

- 将本地竞赛策略优化方案移出 Git 跟踪并加入忽略规则，保留本机文件，避免过程材料继续出现在仓库当前版本。

## [0.12.8] - 2026-10-27

- 新增完整英文 README（`README_EN.md`），覆盖模式、部署、模型配置、架构、数据与审批边界、使用约定及来源致谢；注明专题文档和架构图仍为中文。
- 仓库首页中英文 README 顶部增加双向语言切换，文档索引补充英文入口，贡献指南明确双语同步维护要求。

## [0.12.7] - 2026-10-27

- 固定 LiteLLM 1.102.0 并将 MCP 1.x 最低版本与其要求对齐，修复实际任务的流式调用因导入 MCP 2.x 的 `CacheableResult` 失败、被包装成 APIConnectionError 的问题。普通连通性测试不触发该路径，不能替代流式与工具调用验证。
- 增加真实 SDK 连接本机 HTTP/SSE 服务的流式工具请求回归测试，不访问付费模型；模型配置与任务策略不变。
- 重排 README 的版本徽标、模式对照、快速开始、入口和文档导航；折叠历史跑分与长篇使用约定，保留架构图、来源说明和贡献者致谢。
- 同步贡献、安全报告、Agent 工作约定、部署说明与文档索引，明确依赖联动验证、按模式审批、验证范围和版本展示的一致性。

## [0.12.6] - 2026-10-26

- 会话页在真实任务下按路线与推进步骤拆分独立折叠块；各步骤保留公开进展和所属工具，迟到结果归原调用，历史补载保持已展开步骤。外层调度回执不再与实际执行混成一层，步骤不冒充独立并行 Agent。
- 拓扑增加执行过程投影：步骤、工具观察、Agent 发现记录与有结构化出处的输出产物分别成节点，产出节点再连接后续上下文。实线表示产出，虚线区分上下文延续／执行先后，不把观察或时间顺序冒充已验证因果。
- 过程读取限定最近 320 个完整活动，按日志版本缓存且仅保留 16 个会话；超出范围明确提示，更早记录仍可从会话历史查看。旧记录仅在任务／路线归属唯一时补关联，不补造产物。
- 审计补齐 CTF 工具返回、共享笔记的回合／任务／路线标识及沙箱日志产物路径。投影不增加模型请求，不改模型提示、工具契约、缓存前缀或解题调度；长图初始聚焦末端，手机旋转／缩放布局保留画布中心。

## [0.12.5] - 2026-10-26

- 修复普通 CTF 过度督导：不再按路线笔记变化自动下发换向指令，子 Agent 自主探索至收尾后由主 Agent 统一复盘；用户主动指导、同伴共享、分支派生、暂停与停止保留。SRC 与智能体模式继续实时督导，不改变模式选择或解题策略。
- 无提交接口的 Flag 工具回执明确区分“已登记、等待人工提交”和“平台判定未决”，首次与重复登记均不再要求等待不存在的回执。由模型依据来源、验证与任务目标判断收尾，不自动认定正确或截断未完成目标。
- 普通 CTF 完整 WriteUp 保留前台生成，经验提炼复用持久后台队列，不再阻塞会话完成或与报告争抢前台槽位。现有系统提示、工具 schema、历史上下文与推理强度保持原样，不新增生产回合顶或 token 预算。

## [0.12.4] - 2026-10-26

- 修复首页光晕受内容容器限制、在宽屏右侧出现色块断层的问题，背景改为覆盖整个主区域。
- 标题始终保留在任务区上方，1600px 及以上适当加宽内容，普通屏幕与手机保持原有单列布局。

## [0.12.3] - 2026-10-26

- 重做首页任务发布区：三种模式直接选择，增加任务输入空间和带文字的执行按钮，保留金色灵枢标题；调整面板层次、侧栏底色和窄屏布局，支持键盘选择模式与深色主题。
- 示例入口同步更新模式和任务描述，项目、附件与原有任务提交接口保持兼容。

## [0.12.2] - 2026-10-26

- 新建决策段保留稳定事实的字段顺序，修复初始化快照重新按字母排序、打散事实前缀的问题。历史消息、检查点、思考和增量格式不重写，可通过 `gateway.stable_snapshot_prefix` 关闭。
- 增加新对话共享契约和基础工具前缀的实验布局，完整保留角色职责及全部工具。真实复杂测试未证明整体命中率不退化，因此 `gateway.shared_ctf_prefix` 默认关闭；布局固定在对话状态内，旧检查点继续采用旧提示和工具顺序。短补丁保持关闭，不增加生产上下文/输出预算或降低思考强度。
- 新建对话的产物指令改用实际 `world_state.environment.artifacts`，避免题级沙箱中相对 `../artifacts` 指向错误目录。沙箱输出日志按调用分配唯一文件名，同题并行与后续调用不再覆盖先前日志；单次日志继续按大小轮转两代，脚本和工作目录保持原策略。
- 增加显式启用的真实缓存测试脚本及持久费用预留：并发在途请求先等待用量回传，JSON/SSE 与 SDK 尝试审计共同采集，未知用量不当零；已停止进程的预留按未知恢复。支持仅空闲时段测试并拒绝临近高峰启动，提交回调真实接入。费用保护只在独立测试脚本，不进入生产。
- 只读 token 报告增加审计尝试统计，取消/失败及其已知用量与成功响应分列，不重复相加。新增共享契约完整性、工具顺序固定、旧历史兼容、真实并行日志、流式用量和费用预留等待回归。

- 真实综合题两组均通过提交与七项证据检查，换密钥/明文后四次沙箱独立复跑通过。共享布局总体命中率未证明不退化，保留关闭；稳定快照单因素配对未命中输入 1663→257，实际输入 1791→1793，输出存在波动，不宣称总消费必定降低。测试费用含历史与未知预留的上界为 0.95811286 元。

## [0.12.1] - 2026-10-26

- 增加无损 JSON Patch 短编码：只改变后续增量的表达方式，小补丁保持原格式，密集变更仅在编码字节至少减少 20% 且离线 token 估值不增加时选择子树替换；历史前缀、原文、推理和检查点不改写。为保护真实解题体验，`gateway.compact_decision_patches` 默认关闭，待真实模型对照后再启用。
- 修复增量比较把 `true/1`、`false/0` 等 Python 相等值当作同一 JSON 事实的问题，保留类型变化。
- 网关短期记忆已验证成功的可选参数兼容回退，按供应商、端点、模型、协议和凭据隔离；仅记忆明确的 400/422 不支持错误且降级后成功的情况，10 分钟到期、最多 128 项，可通过 `gateway.remember_endpoint_capabilities` 关闭。超时、限流、模糊错误和失败回退不记忆。
- 用量账本增加代码版本、短补丁配置状态和 SDK 请求尝试统计；未知用量仍为未知，不混入已成功响应的计费账本。新增 `scripts/token_report.py` 只读基线报告，默认只看当前版本，旧记录明确标为 legacy；不读取密钥、提示词或调用模型。
- 增加现场完整还原、类型变化、前缀保护、兼容回退隔离/过期、账本版本分组与本机真实 HTTP/SDK 回归；生产上下文窗口、输出上限、思考强度和业务决策保持原策略。
- 经用户授权，使用现有 `deepseek-flash` 完成三组、共 6 次真实同前缀对照，30 项字段检查全部通过。密集更新输入 1880→1336 tokens，服务端缓存命中输入均为 896 tokens，未命中输入 984→440；稀疏更新编码与输入不变。按官方最高时段单价保守估算合计 0.06516976 元。首次重复请求受预热影响、输出存在随机波动，不将其计作优化收益；短补丁仍默认关闭，窄范围回放不代表复杂解题的长期质量验证，方法和限制见核心算法文档。

## [0.12.0] - 2026-10-26

- 启用三级版本号，以本文件回溯整理早期功能阶段；包元数据、CLI、控制台与 MCP 握手统一读取版本唯一来源，后续独立交付按版本规则递增。

- 主 Agent 按共享契约、规划复盘、调度协调和用户交互拆分模块，旧导入入口兼容；方法体、提示词、消息顺序、模型参数与 token 窗口策略保持不变，增加拆分前完整请求的快照与稳定前缀回归。
- 会话历史改为连续滚动加载：向上自动读取更早记录、向下重读已释放的较新内容，主时间线最多保留三段历史的原始事件和渲染状态。补载保留阅读锚点与展开状态，历史阅读不抢占视口；实时流沿用字节游标，提供回到最新和读取失败重试。参数缓存有界回收，任务卡先完成聚合再测量锚点。

- 修复 Windows CI 的 Chrome MCP 测试：按文件身份比较长短路径别名，显式以 UTF-8 读取中文审计日志，避免依赖本机默认编码。
- 命令行帮助与错误输出统一使用 UTF-8，修复英文 Windows 将中文重定向到日志时的编码异常；增加 cp1252 环境回归测试。
- 完成 Windows/Linux/macOS 部署兼容优化：新增通用 `deploy.py` 与 Windows PowerShell 启动器，macOS 停止/重启兼容 lsof；Windows 使用不干扰 SQLite 的原生运行锁，适配虚拟环境工具路径、npm/npx JS 入口、Chrome 标准安装目录及平台进程清理。
- Docker 默认采用镜像源码与独立配置/数据卷，显式开发覆盖保留源码挂载；新增首次随机凭据、环境检查、健康等待、旧数据停服迁移、可配置宿主端口与 Linux host-gateway，移除固定公共 DNS。镜像统一 Debian Bookworm，修复沙箱无法使用 venv 及镜像工具库的问题；增加 Windows 兼容 CI 与 amd64 镜像构建检查。本次以 Windows/Linux 为交付范围，macOS/ARM64 未实测。
- 修正 IPv4 映射 IPv6 回归用例对文本格式的依赖，按地址语义验证，兼容不同 Python/httpx 版本。

- README 增加 SVG 架构图与说明，按接入、任务执行和共用模块分层展示，减少交叉连线。

- 整理 README 的安装、使用和开发说明，将浏览器与高级配置移到独立文档；保留跑分截图说明和法律免责声明，补充 GitHub 用户致谢模板。

- 清理首页、资源管理、经验和会话档案的口号与重复说明；简化装饰、导航图标和统计布局，角色详情默认折叠。精简后端模块注释及旧故障叙述，更新 README、贡献指南和配置示例中的过时描述。

- 仪表盘柱体增加即时悬浮提示，在柱顶上方展示北京时间、费用估算、完整 Token 数、缓存命中率与调用次数，支持键盘聚焦，移出或滚动时隐藏。

- 仪表盘费用与 Token 视图只绘制柱状图，缓存曲线移至独立「缓存命中率」视图；修复零值伪柱、小额费用缩放、单点不可见和时间标签边距。

- 重做仪表盘：展示运行阶段、模型进展、任务名额、确认成果与只读异常提醒；新增费用/Token/输入缓存趋势、5/30/60 分钟缓存窗口、模型/角色/会话明细及可筛选会话表，最近发现改为跨会话汇总。时间展示与日桶统一为北京时间；未知计价、缺失缓存用量和无逐笔时间的历史记录明确标注，金额不混加币种。长审计日志采用有界尾读和增量刷新，黑板快照按文件版本复用。

## [0.11.1] - 2026-10-24（回溯整理）

- AGENTS.md 增加任务完成标准：每次任务收尾都要评估并同步 `docs/`、`README.md`、`CHANGELOG.md` 与过时注释；新增功能或模块必须先写测试并通过最小可用性测试，任务结束前跑全量测试（unittest、ruff、前端 `node --check` 与 JS 测试），全部通过才结束。
- 用量缓存测试不再依赖文件系统时间戳粒度：改用长度变化的载荷验证“只保留最新快照”，继续覆盖缓存身份与最新值；同尺寸原位重写在粗粒度时间戳文件系统上的产品限制仍记录在 `docs/08`。

## [0.11.0] - 2026-10-23（回溯整理）

- 全局消费优化：窗口压力触发后整理到低水位，避免连续回合重复改写历史；相同现场的有效补位规划去重，新事实立即唤醒，定时复查由模型通过 `recheck_after_seconds` 指定，失败调用保留重试。
- 任务接力由模型显式选择 `continue_from`，核对同题、同模型协议、实例回执及完整工具往返后分叉历史，当前派工与授权仍完整追加；不继承已收尾标志、不重放历史工具。决策记忆接入加密持久化，可恢复的记忆按最近使用顺序回收。
- 对话检查点采用加密增量链与周期快照，历史改写时自动建立新基线，旧格式仍可读；SDK 请求尝试单独审计，关联内部重试、失败和取消，未报告用量标为未知，不冒充零费用。
- 长对话缓存：声明模型容量时，主 Agent 决策、解题执行环和网关统一按输入 token 估值与输出预留判断窗口压力，避免固定字符阈值提前改写历史。估算包含思考、工具参数和工具声明，不充当服务端计费或缓存命中统计；未声明容量的端点保留兼容路径。
- 原生回放保留工具调用的空正文、思考字段和参数，发送视图深复制以隔离适配器修改；同一任务、同一路线的内存对话丢失后可从加密检查点恢复完整工具往返，不跨任务复用、不自动重放工具。

## [0.10.0] - 2026-10-22（回溯整理）

- 整合可选的 SRC 浏览器容器：Chromium、虚拟桌面与 noVNC 通过 `src-browser` Compose profile 按需启动，操作页使用控制台同一认证，配置档案持久化到独立卷。主服务不强制依赖该浏览器；智能体/CTF 继续使用会话独立无头浏览器，SRC 可连接内置浏览器或通过环境变量指定外部 CDP。
- Fedora SELinux 兼容：浏览器 Nginx 使用原生 stderr 日志输出，避免访问 proc 文件描述符路径产生 associate 告警；项目 bind mount 使用共享容器标签，不修改主机 SELinux 模式或策略。

- 长会话加载改为最近历史分页，打开时只读最近 160 条审计事件，支持更早/较新/最近记录切换；分页与实时流共用字节游标，重连直接定位，不从头扫描。事件分帧绘制、滚动读写按帧合并、当前回合直接索引，隐藏页面延迟渲染，完整历史仍保留在审计文件与导出中。

- 智能体模式开放赛制：移除前端赛制下拉框，后端接受自由赛制标签，不再从关键词推断固定类别，也不再按标签裁剪编队或套用排题公式。各类赛制统一由模型根据完整规则和真实题目规划；旧标签仅作为参考。

- 新任务改为用户选择任务需求：前端必选 SRC/CTF/智能渗透赛；显式选择后直接装配，不再调用模式分类模型。智能体赛制不设下拉分类，规则由用户描述。续聊仅判意图、不接受模式改判，刷新和历史续传保留用户选择；旧自动会话仍兼容。

- 智能渗透赛改为滚动补位：提交确认整题通关后立即关闭容器并通知主调度启动已规划的下一题，不再等同批任务或同题其他路线全部结束。会话顶部实时显示已解出/总题数，拓扑旁新增「题目列表」页签，按题目 ID 展示已解出与未完成；SSE 推动刷新，进度快照支持刷新页面与重开历史会话。

- 控制台登录改为与主界面同主题的自定义登录面板：管理员用户名/密码保存到工作区 `admin.db`，密码使用 scrypt 加盐哈希；登录后签发 HttpOnly 签名 Cookie（7 天，密码变更即失效），Basic Auth 保留给 API/脚本客户端但不再触发浏览器原生弹窗。未认证页面跳转 `/login`、API 返回 401，保留 DNS 重绑定与跨站写防护，登录失败按 IP 限速。
- 管理员凭据支持 `.env` 恢复：启动时读取 `SPIRITSCOUT_ADMIN_USERNAME` / `SPIRITSCOUT_ADMIN_PASSWORD`（旧版 `SPIRITSCOUT_SERVER_PASSWORD` 兼容）并导入数据库；忘记凭据时改 `.env` 重启即可覆盖，移除变量后数据库凭据继续有效。
- 接入已有 chrome-mcp-kit：通过 stdio Playwright MCP 连接 Windows 可见浏览器的 CDP 链路，复用浏览器配置档案和登录态。默认向业务体验与 CTF Web Agent 开放，保留危险操作逐次审批。
- 支持人工处理登录、验证码与滑块：Agent 通过 `ask_user` 等待用户在浏览器窗口操作，收到回复后重新检查页面与 Cookie；启用 storage 工具，可按需读取含 HttpOnly 在内的最新 Cookie。
- Docker 镜像内置 Node.js 22 与固定版本 `@playwright/mcp@0.0.83`；Docker/WSL 分别解析 Windows 网关，支持 `SPIRITSCOUT_CHROME_CDP_URL` 覆盖地址，浏览器产物保存到当前会话目录。
- README 补充接入条件、启动步骤、人工接管流程、连接排查和升级说明。该功能共享现有浏览器配置档案，不自动隔离不同会话；指纹和代理仍由原浏览器管理。
- 智能渗透赛/智能体靶场改为得分效率优先：主 Agent 与子 Agent 共用一套竞赛策略提示，优先易题、模型判定卡题后可暂缓并关闭容器，后续规划默认不自动重攻；Flag 平台确认后停止同题工作，赛末只出轻量结果摘要，不再写 WP。赛后经验提炼改为持久化低优先后台任务：前台会话活跃时不启动，进程重启后由会话管理器恢复，主任务不再等待总结。
- 修复智能渗透赛被前端显示成 CTF：根因在后端语义路由，不是前端映射。`智能体靶场`/`靶场测试` 纳入竞赛声明的确定性兜底，语义路由同时收到用户原话中的 `declared_branch` 强提示，避免含 Flag 的多题竞赛被模型降判为普通 CTF；前端竞赛标签同步改为「智能渗透赛」。
- 修复模型已判竞赛却仍落回 CTF：竞赛改判此前因任务没有手填 `rules_yaml` 被装配层拒绝（`sess-289f9346` 的 TSec Benchmark 即此路径）。路由现同时裁决 `contest_type`，模型判定 `competition/jeopardy` 后可自动生成最小赛制规则重建计划；项目名称与项目说明也进入路由上下文，平台能力仍由平台档案抽取补齐。
- 竞赛调度改为连续推进：本轮有派发且平台列表仍有未完成题、DAG 有就绪节点时，跳过“要不要继续”的复盘模型调用，直接推进下一题；整轮无法派发或依赖阻塞时仍交给模型处置。平台适配器提交确认后立即刷新题目列表并落盘 `competition_progress.json`，保存总题数、已完成 id 和未完成 id，多 Flag 题部分得分不算通关。VPN/平台健康检查限定为会话级一次，子 Agent 提示词不再逐题重测。整题通关后直接生成一行得分回执，同题并行路线在下一轮模型调用前同步收尾；快速收尾仅用于竞赛，普通 CTF 保留原有结论流程。

## [0.9.0] - 2026-10-21（回溯整理）

- 测试边界改由模型上下文维护：取消工具、DNS/HTTP 传输、MCP 与历史资产查询的后端禁打匹配；旧 denied 配置仅作为用户排除声明兼容传入。用户原始规则、项目说明与后续消息/答复完整共享，派单和压缩不再截断边界事实；原话接收即落盘、按消息 ID 幂等恢复，停止/预检/重启与对话史滚动裁剪不再漏收，跨连接并发更新不覆盖答复。危险动作逐次审批、工具权限、沙箱隔离、限速与审计保留。

- 修复新会话记不住同项目资产：项目记忆此前只在 runtime 装配时注入，用户在项目内新开会话说「继续测试」却没写目标时，开工前装配得到空授权范围，灵枢直接回复「任务里没有任何可用的目标信息」，从未读取项目记忆。现在开工前也会读取同项目记忆：对话/规则回复能看到项目里有哪些资产；SRC 真任务范围为空时，灵枢按记忆撰写范围确认问句（候选资产来自项目记忆、渲染成勾选项，也可直接输入新目标），用户勾选或输入后才重建本次授权范围并开工——记忆本身不构成授权，测试边界由模型上下文维护；确认过的目标随启动参数持久化，重启续传不退回空范围。只勾选目标、不选候选答复也能提交（视为「这些目标本次要测」）。
- 中途提问支持多选：模型可在 `ask_user` / 复盘 `questions` 里设 `multiple`，前端把候选答复渲染为可逐项点亮的行（序号徽标点亮、右侧打勾、顶部「可多选」小签），选完点「提交所选（N）」统一提交，也可只发补充文字；所选选项按「、」拼接、补充说明以「；」附后回灌模型。提示词明确何时用多选——选项彼此不互斥、用户可能同时选多项（优先推进哪些独立方向、需要开通哪些账号/环境）才设 true，「允许/拒绝」这类互斥裁定保持单选点选即提交；多选选项要求写成可独立成立的动作或结论。单选问题收到多个下标会被拒绝，不会隐式取其一。答复输入与发送改为同排、面板高度上限放宽，问询卡再长也不会把发送按钮挤到面板折叠线以下。
- 会话中途提问与审批移到聊天框上方（内容区与输入坞之间），不再随选项卡内容滚动；候选答复由横向小按钮改为纵向整行圆角选项（带序号徽标），自由答复与授权扩围勾选收进同一张问询卡——扩围目标此前是独立的复选框块，和回答按钮长得不一样，用户容易误以为是另一个问题；现在同卡分组、统一样式，勾选语义写清「随本次答复一并授权、不勾选不影响答复」。
- 修知行走访「答复了却接不上实际动作」：走访工具环此前没有 `ask_user`，模型只能在终局建模的 JSON 里提问——答复被回灌到同一次建模重裁，只影响结论文本，不会触发任何走访动作（会话中用户同意自行注册测试账号后，Agent 没有继续索要手机号/验证码就收尾）。现在走访环提供 `ask_user` 工具，答复与用户勾选的扩围目标原样回灌并继续浏览器动作；终局建模不再开放提问，需要用户输入的点写进 unknowns，由灵枢据此再派任务（该会话随后补派的注册任务是被上条 SRC 目标占位符缺陷拖垮的）。
- 修复 SRC 工作目标落成 CTF 占位符：续传/对话转任务时新消息里没有目标，而授权范围由既有范围并入（如「测试 web 资产」承接上一条规则里的域名清单），`prepare_launch` 仍把 `plan.target` 落到 `ctf://challenges`——侦察把 `challenges` 当主机名解析、端口测绘直接 DNS 失败后整条路线被健康度剪枝。现在 SRC 无显式目标时取装配后授权范围的第一个 URL/域名；规划节点可各带 `target`（多域按「战术@序号」拆节点），派发按「赛题 URL > 节点 target > 会话目标」选择，裸主机自动补 `https://`。
- 修复 SRC 子 Agent 写交付文件必被工具门拒绝：系统提示对所有角色都写「保存到沙箱工作目录的 ../artifacts/」，但 SRC 子 Agent 没有沙箱工作目录，Playwright MCP 按脚本进程的 cwd 解析成允许根之外的路径（`File access denied`）。改为以 `world_state.environment.artifacts` 的绝对路径为准（没有该字段就把结论写正文、不自行选路径），知行 Agent 的走访任务书补上真实的会话产物目录。
- 项目说明改为「项目测试规则」：新建项目不再限制说明长度，用户可把完整测试规则直接写进项目说明，同项目后续会话开工即完整下发（CTF 首条消息与灵枢规划/复盘/派单均可见）；说明是受保护块，不参与正文截断，历史资产与发现抽样先让位；说明不扩大本次授权——测试边界由模型结合用户原话与项目规则维护，冲突先询问用户。项目详情页新增「编辑说明」入口，规则变动随时改，无需重建项目。
- 会话侧栏改为项目文件夹分组：每个项目一个可折叠文件夹，「未分类」恒在末位（指向已删项目的会话也归入未分类）；文件夹头显示会话数与运行中点，折叠状态记在浏览器本地，只列出有会话的项目。
- 系统提示改为稳定缓存前缀，运行时事实走 Codex 式世界状态片段：授权范围、用户经提问批准的目标、禁打边界与 CTF 沙箱环境放进 `<world_state>` user 片段，首次完整发送、变化只追加整字段的自包含片段（旧片段被折叠也不丢事实）；`agent_system_prompt` 不再插值授权列表，子 Agent 的决策记忆段不再因扩围重置，CTF 解题中用户批准的新目标即时出现在模型现场。
- 知识库不再内置「运行环境能力」固定清单：环境里有哪些命令、解释器与库，由 Agent 在沙箱内用 `command -v`、`--version`、`python -c 'import ...'`、`pip list` 等命令自行探测；系统提示只对具备沙箱执行能力的 Agent 给出探测方法，不再枚举具体工具名。`base_env_capabilities` 种子表、检索投影与摘要分支一并移除。

## [0.8.0] - 2026-10-20（回溯整理）

- 会话项目分区：用户自建项目（如「bilibili SRC」），创建或移动会话即归类，未加入自动归入未分类；同项目会话共享项目说明、最近资产与已收录发现的历史记忆，会话观测自动归入当前项目；项目只是记忆分区、不改变授权。原「资产收集」页改为项目页，模型自动归类与后台补名链路移除；旧 campaign 数据一次性迁移且不因重启/移动复活，删除项目只解绑、资产与发现保留。

## [0.7.0] - 2026-10-19（回溯整理）

- 安全审计实修（web/基础设施）：① 本机控制台（未设密码）接受任意 Host——恶意网页把自有域名解析到 127.0.0.1 即可完全操控控制台（同源自洽检查的 Origin 由 Host 派生，重绑定天然自洽），现在无密码时只认回环 Host，远程访问按管理密码鉴权不受此限；② 沙箱只遮蔽会话自身目录，vault 密钥库（密钥与密文同处可读＝供应商 Key 全量可解密）、兄弟会话文件与审计在沙箱内照样可读，现在控制面根目录整层遮蔽后再回挂本会话产物（实测 vault/兄弟会话读不到、本会话产物照常）；③ 竞赛规则「禁打列表」解析后没并入授权 Scope——唯一硬边界形同虚设，现在真正生效；④ 平台适配器跟随重定向会把 API Key 带去外域（改同主机手动跟随）；开容器返回 2xx 但缺地址照记「已就绪」白占活跃名额（其他题被名额挡在门外，改按未就绪退避重试）
- CTF 解题环与子 Agent 三处：① 同伴夺旗阀按路线名区分，而各方向路线默认全叫 solve——同伴战果被一滤到底（通报成死代码）、自己刚提交的反被当「同伴夺旗」收尾；改按提交者方向识别；② 共享回放键补方法与请求头指纹、只有裸 GET 进池——POST/登录跳转的应答此前会被同伴的 GET 回放成语义错位的「现场」，Range 等头不同的分段读取也各有各的记录；③ 同伴笔记/结论按长度记账，共享缓冲写满后长度不再增长、新条目永久静默（接力信息断流），改按内容水位去重；用户答复后的重裁调用未关询问通道（模型可再问成环），现在一轮决策至多一问
- 会话与经验库可靠性：① 建会话登记后中途失败停在 created——resume/delete 双双拒绝，删不掉也开不了（改落 failed 终态并留错因）；② 续传换新暂停门丢暂停态与已扣账时长（任务没等用户点继续就自动跑、用时展示重复计入暂停段）；③ 经验删除遇库故障（锁/损坏）谎报「未命中」，用户以为条目已删（改显式报错、接口 500）；④ 会话列表同步端点并发创建/删除时撞「dictionary changed size」（先复制再遍历）；审批/提问/台账视图外泄内部可变引用（改发快照副本）
- 停止不再干等 + 竞赛接平台 + 松绑收敛阀：① 点停止/任务失败时，经验提炼从终止路径（单次 45 秒、外层再留余量，最坏约一分钟）改为后台任务——战报在资源回收前同步取好、经验库托付后台任务收尾（infra 回收跳过它），其余资源照常即刻回收；没人等了，提炼也不再被砍到 20 秒；② 渗透赛与 CTF 同权抽取平台档案：列题即题源、调度期开容器/完成回收/提交全部经适配器，Jeopardy 装配按平台完成态跳过已解赛题（主 Agent 调度环与 CTF 同源）；③ 同伴夺旗不再由后端直接下令收工——改为把「本轮同伴 Flag 已获平台判定正确」的事实通报给模型（每枚只报一次；候选/判错不算），继续深挖（多 Flag 题）还是收尾由模型依现场决定
- 按「后端不替模型定生死」原则清死规则、删死代码：汇聚引擎不再按状态名字母序挑赢家（'candidate' 字母序大于 'accepted'、'screened' 大于 'reproduced'，已收录/已验证的结论可能被更弱一条顶掉）——冲突只合并证据、保留事实载体，结论交回独立复核（鉴真）重判（有新实证自动重开核验，无新证据不翻案）；竞赛规则里"禁止行为核对"空转循环删除；整块未接线的确定性核验流水线（verify/，近千行规则状态机＋交叉复现＋PoC 实测＋CVSS）连同只测它的死测试一并删除——实际核验一直由鉴真承担，知识库出处说明、注释与 README 目录树同步修正；总线事件去重窗口统一设上限 4096（inprocess/nats/redis 三后端同口径），长会话内存不再随事件数无界增长
- 修掉一批潜伏缺陷（三路并行审计 + 逐条代码复核后实修）：`hostops` 路线线索落板权限补齐——端口测绘/主机审计写 `RECON_CLUE`（服务指纹/技术栈线索）撞权限表，工具一调用就抛「无黑板层 recon_clue 写入权限」，整条测绘路线当场空转（同类错误曾在 ctf_web/post_exploit 出过一次，当时只补了那两处）；MCP 常驻会话不再被一次取消拆掉——等待方在调用途中取消/超时放弃时，回填 Future 前先查 `done()`，此前 `InvalidStateError` 从调用泵逃出去被当会话故障、整台 MCP 服务器连坐掉线；MCP 握手任务登记提前到宽限等待之前，宽限期内中断/异常收口时不再漏取消在握任务
- 禁打门收口三处：① `scope_enforcement=required` 的服务器上，报文类工具（HTTP 报文/actualAddr/batchTarget 组合入参）一个可校验目标都提不出时按声明拒绝（此前静默放行＝硬边界可被绕；只对有复合提取器的工具生效，浏览器 tabs/click 这类可选目标参数与无目标参数工具不误杀）；② 提取器对含 `/` 的裸值（host/path 写法）此前直接丢弃、等于少一道校验，现在补 scheme 照常查（含 Host 报文与 actualAddr 双查）；③ `dns_resolve` 解析出的地址逐个过禁打门（与 `tcp_scan` 同口径返回 -3）——`localhost` 这类 /etc/hosts 指向禁打地址的名字此前只查字面主机名
- spawn 分支修复 + 并行收敛阀只看同伴战果：spawn 派生子路线缺 `route_id`（伪造路线只给了名字），`_solve_turn` 构造执行作用域即摔 `AttributeError`——spawn 能力从上线起 100% 不可用且只在工具错误文本里留痕，补真实路线身份；收敛阀此前把本路线自己提交成功的 Flag 也当「同伴夺旗」收尾（结论文本谎报出处、多 Flag 题提前失去再挖机会），Flag 记录补 `route` 字段、阀按提交者过滤
- 一致性小修：发现去重键用内建 `hash()`（带进程随机盐，重启后同一发现重复落板）改 `crc32` 稳定摘要；黑板写入重定向与读取同口径（同 `dedup_key` 都取最近更新），历史重复记录下收敛写回不再撞 `VersionConflict`（回归测试用旧库残留构造）；平台实例关闭失败不再本地丢账（成功才销账、`close_all` 兜底重试，此前失败后收尾不再重试、容器继续占名额）；产出下载 NUL 字符路径按 404（此前 `ValueError` 炸 500）；控制台阶段文案补「灵枢回复中/解析平台档案」（此前直接显示英文阶段名）
- 根治新会话「发送消息后卡 20 多秒才进会话页」：litellm 导入期同步联网抓模型价格表（raw.githubusercontent.com，3 次重试+退避），首次调模型的惰性导入把整个事件循环冻 22s+，期间 /api/sessions、SSE、进页请求全部排队；官方开关 `LITELLM_LOCAL_MODEL_COST_MAP=True` 改用内置表（本网络远端表本就永远拉不到、每次回退同一份内置表，开关只是省掉注定失败的网络往返，取值必须 True、"1" 不生效），启动时预热导入把剩余 ~2s 库成本从首请求途中挪到启动；前端 launchMission 先进会话页再后台刷列表（await 列表曾把进页一起压在冻结下面）。实测控制台 2.1s 就绪、首请求 28ms
- 提速对齐纯客户端基线（同题同模型 5 分钟 vs 2¾ 分钟的差距拆解）：MCP 握手不再门控开工——并发握手只等 10s 宽限，快服务器照常开工前并入，慢/卡死的转入后台续握、就绪一台中途注册一台（工具目录改活视图，运行中的解题 Agent 下回合对账即可见，调用分发同步放行），收口取消在握任务不再等超时；playwright MCP 钉版本 0.0.83（@latest 迫使 npx 每次联网解析，网络抖动可挂满 60s 握手超时连累整场）；经验提炼与报告生成并行化（两笔模型调用互不依赖，串行磨曾让 flag 后白等三分半钟）；提炼首调额度 1024→2048（思考型模型思考吃满 1024 首调常作废，加大起步额度省一轮重试）；WriteUp 写手限定低思考强度（战报综合是散文不是规划，不限时单次可磨 100s+）
- 修复拓扑页 `ring is not defined`：昨日删环形台账徽标时误删了 `ring` 局部声明，任务卡的灵枢督导芯片（实时方向建议）仍依赖它——后端 `ring.snapshot()` 照常下发、督导机制未动，恢复声明即愈

## [0.6.0] - 2026-10-18（回溯整理）

- 控制台终端刷屏根治：litellm 认不出供应商时打红色 Provider List 横幅（官方开关 `suppress_debug_info` 关掉，真实错误照常抛）；裸模型名漏洞收口——发给 litellm 的名字统一走 `_routed_model_name`，凡指向自定义 base_url 的非 Anthropic 端点一律带 openai/ 前缀（此前只认 openai_compatible 字面值，手写 YAML 带其它 provider 值即裸名必败）；「模型 tier 已废弃」警告改每进程一次（热路径每次请求重载 models.yaml，逐次警告刷屏；pydantic 捕获警告的线程交错还可能把进程过滤器泄成 always 放大刷屏），models.yaml 里 4 个死 tier 字段同步清除
- 知识库新增「运行环境能力」表（拉式地图）：只陈述存在什么、不写何时使用——模型想到某类能力却没想起具体工具名时（如想到数据外带却不知道手上有 DNSLog 工具），kb_search 按词命中（外带/带外/OOB/DNSLog 均可检中）；首批四条：DNSLog 带外接收、yakit 套件能力、IDA 无头逆向、浏览器自动化。system.yaml 的 yakit 能力行同步补上 DNSLog（此前漏列）
- kb_search 接入活 MCP 工具目录：第三路检索直接匹配当前会话真实注册的 mcp__ 工具（名称+描述）——用户经网页端自然语言安装的 MCP 服务器新会话即可被检索到、移除即消失，无需入库；Skill 本就检索活资源库（内置+自装合并）无需改动
- 拓扑页删除「环形台账：N 条登记」徽标（纯计数无信息量），连带清掉死定位逻辑与 .rnode 样式
- 主页侧栏图标对齐修正：MCP/Skill/资产/经验四个文本字形（⌘◇▤◆）换成与既有图标同规格的 15×15 内联 SVG，文字列不再随字体浮动

## [0.5.0] - 2026-10-17（回溯整理）

- CTF 解题环拆掉 4096 输出铰刀：`_SOLVER_MAX_TOKENS=4096` 硬编码移除，解题调用不再传 max_tokens、由网关按模型档案真实上限执行——此前思考型模型把额度耗在思考段正文为空（五轮任务三轮「无结论文本」收尾，积累全部蒸发），长 python 脚本参数中途截断引发协议层报错、重试带同一顶再截断、连坐成「全链失败」停摆
- 空正文回合不再误判为收尾：既无工具调用也无正文时注入提示请模型继续或写出明确结论，连续两次仍空才按无结论收尾（与决策通道 output_lost 重试同一哲学：协议异常不当决策缺席）
- 跨分支回放必须自我披露：回灌文本此前不带任何标记，模型把旧录像当新鲜响应（登录后再访问仍见登录前快照 → 误判未登录 → 注册登录死循环，环形督导也被骗去「分析跨分支回放机制」）；现在回放带「同伴已读取、加 refresh: true 重取」前缀，且带参数的 GET 不再跨分支回放（缓存键不含参数，回放会答非所问）
- note 笔记落黑板：共享笔记同时写入拓扑层发现组（跨轮持久，拓扑/复盘/报告可见），不再随会话消亡；黑板 write 落实同层同 dedup_key 只存一条（升级既有记录而非追加新条）——此前「首页 200」同文本连存三条
- 多角度并发提案喂运行时现场：角度提案器此前只拿到冷题面（必回 1 条，主 Agent 的 4 路并发预算名存实亡），现在携带已探入口/共享笔记/已有结论并告知并发预算，重攻轮据此才能真正提出互不重叠的并行调查角度
- 拓扑图落实「黑板架构的直观体现」：发现不再是一列定容摘要——asset/note/flag 各自成为节点（12/10/4 条上限、时间序、超出折叠计数），带真实溯源边（哪条路线·哪一轮产出就连到哪，溯源不到才落锚点边），同源发现之间点状积累链竖向衔接示「在新节点上继续探索」；详情面板展示出处（智能体·路线·轮次）、URL 与全文；后端发现写入补全 agent/route 溯源字段（入口/笔记/Flag 四路全通）
- 删除拓扑页「环形台账：N 条登记」徽标：避让/督导机制仍在后端运转，但纯计数展示对用户无信息量，连带清掉死定位逻辑与 .rnode 样式
- 审计全线原文化（用户要求实时监控 agent 数据）：工具参数/脚本/请求正文原文落盘、SSE 原文转播、参数点开原文显示，不再有 ***REDACTED***；信任边界=本机文件系统。保留三处独立卫生：平台档案凭据（profile.redacted，用户自己的平台 key）、资源页配置凭据回显打码（redact_credentials，资源域）、交付报告个人信息脱敏。脱敏时代落盘的旧记录读出仍是当时写下的 REDACTED 形态（有损不可逆）
- 输出上限改为「模型真实天花板」：glm-5.3/glm-5.3-flash 档案补 max_output_tokens=128K（真实上限）、context_window 修正为 1M——Anthropic 协议完全不带 max_tokens 会被 litellm 兜底成 4096 小顶（实测源码确认），带真实上限在体验上等价于不设限；配套防御：档案输出上限大于窗口时历史压缩预算按窗口减半给，不再被钳到 1024 字符压死现场
- 修复工具参数超长导致整链失败：模型单次工具调用（如长 python 脚本）生成中途被截断时，litellm 在协议层直接抛错、工具环无从回灌——现在把「截断、未执行」作为事实回灌重发一次，缩短参数由模型自行决定（此前 glm-5.3-flash 写长脚本必触发全链失败）
- CTF 页面观察保住题面文案：HTML 摘要段序改为文案优先（可见文本前移到链接清单之前、超长保头保尾），观察帽 3000→4000、回放帽同步放宽——此前接口清单挤占预算，页面提示最先被截掉，模型看到的"页面"只剩接口直接暴力打；解题提示词补「先读懂页面再动手」通用认知
- 新增「经验提炼」页（资产收集下方）：经验全量可检索/按标签过滤、来源会话回链、右侧提炼记录逐场留痕（成功/落空/失败原因原样可见）
- 修复经验提炼对思考型模型静默失败：正文为空/被额度掐断时加大余量重试一次（此前所有会话提炼俱败，经验库长期为空）；经验来源改记真实会话 ID 供回链
- 经验库落实跨会话自进化：全局共享单库（experience.root）、收尾/中止/失败全路径提炼、experience.distill 审计留痕
- 经验召回改为「[标签] 洞察（适用：场景；来源：目标）」注入灵枢与子 Agent，便于判断同场景参考
- 新增仪表盘「经验沉淀」面板；会话列表与仪表盘 Flag 统计口径修复
- 会话页流式正文于模型调用收尾（已返回/失败/取消）即定格 Markdown 渲染，不再等下一次回合边界
- 修复 CTF 收尾结论重复上两遍时间线：路线级 agent.conclude 已发的结论，任务级收尾不再重拼（RouteState.conclusion_published）
- 修复会话自动命名对思考型模型静默失败：命名额度 200→1024，正文为空/被掐断时加大余量重试一次，不再误判为「应答不成 JSON」
- 命名旁路改走全局台账：不再计入会话模型消耗、不再混进会话时间线；非测试任务（问候/闲聊）命名如实概括对话主题，不编造测试对象
- 终场用量汇总以台账为准：收尾的经验提炼与报告生成调用不再漏记（快照口径偏小）

## [0.4.0] - 2026-10-13（回溯整理）

- 意图路由四分类：对话/规则/任务/带规则的任务，LLM 判读
- spawn 动态分支：智能体自行派生子执行者，结论回传
- 经验库：灵枢收尾提炼解题思维，跨会话持久
- 知识库：接入 PayloadsAllTheThings(MIT) 真实方法论 + 206 条安全技能
- 流式 token 计数修复（Anthropic 兼容端点）
- 前端拆分多文件 + 主页氛围重做 + 拓扑详情面板
- playwright MCP 接入（浏览器自动化）

## [0.3.0] - 2026-10-12（回溯整理）

- 执行环重构：回合顶拆除、路线预算解钉、并行分支收敛
- 授权边界软化：禁打硬边界 + 白名单动态扩围（用户确认）
- ask_user / submit_flag 工具
- 用户直达灵枢通道
- 沙箱工作目录持久化 + 输出落盘
- 前端拆分 + 仪表盘 + 拓扑全景

## [0.2.0] - 2026-10-12 · 早期（回溯整理）

- 上下文首轮剥离 + 记录回放
- SRC 三角色实装（听风/贯甲/深耕）
- README 重写

## [0.1.0] - 2026-10-11（早期代码版本）

- 首个仓库提交 `cbc4cce` 建立多 Agent 安全测试系统；随后逐步接入原生工具调用、
  CTF 并行协作、模型配置、附件与会话界面。这一阶段仍统一标为 0.1.0，
  细节以该日 Git 提交记录为准。
