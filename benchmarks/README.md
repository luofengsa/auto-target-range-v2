# SpiritScout 离线评测基线（`benchmarks/`）

本目录提供纯离线、零真实付费端点、零外部靶场依赖的可量化回归基线，用于对比架构演进前后的真实性能与门禁行为指标。

## 核心指标

| 指标键 | 含义 | 来源 |
| :--- | :--- | :--- |
| `in_process_health_p50_us` / `p95_us` | `InProcessTransport` `GET /api/health` 100 次直调延迟（微秒） | `benchmark_baseline` |
| `in_process_resources_avg_ms` | `GET /api/system/resources` 20 次直调平均耗时（毫秒） | `benchmark_baseline` |
| `fts5_search_avg_ms` / `fts5_hit_rate` | 捆绑 `resources/knowledge.db`（副本）的 FTS5 + 中文回退检索耗时与命中率 | `benchmark_baseline` |
| `probe_startup_ms` | 桌面端 `probe` 零端口进程内启动端到端耗时（毫秒） | `run-baseline.ps1` |
| `src_approval_gate_verified` | SRC 审批门禁拦截与放行单测通过 | `spiritscout-server` 单测 |
| `ctf_preauth_verified` | CTF / 智能体竞赛预授权直通单测通过 | `spiritscout-server` 单测 |

## 一键运行（Windows PowerShell）

```powershell
.\benchmarks\run-baseline.ps1
```

结果输出到 `benchmarks/results/latest.json`（已被 `benchmarks/.gitignore` 忽略，不入库）。

## 单独运行离线基准集成测试

```powershell
cargo test -p spiritscout-server --test benchmark_baseline --locked -- --nocapture --test-threads=1
```
