# SpiritScout 离线评测基线（`benchmarks/`）

本目录提供纯离线、零真实付费端点、零外部靶场依赖的可量化回归基线，用于持续对比架构改动前后的真实性能与门禁行为指标。

## 核心指标与 `v2.2.0` 参考基线

| 指标键 | 含义 | `v2.2.0` 参考值 | 来源 |
| :--- | :--- | :---: | :--- |
| `in_process_health_p50_us` / `p95_us` | `InProcessTransport` `GET /api/health` 100 次直调延迟（微秒） | `2 µs` / `2 µs` | `benchmark_baseline` |
| `in_process_resources_avg_ms` | `GET /api/system/resources` 20 次直调平均耗时（毫秒） | `1.98 ms` | `benchmark_baseline` |
| `fts5_search_avg_ms` / `fts5_hit_rate` | 捆绑 `resources/knowledge.db`（副本）的 FTS5 + 中文回退检索耗时与命中率 | `47.3 ms` / `6/6 (1.0)` | `benchmark_baseline` |
| `probe_startup_ms` | 桌面端 `probe` 零端口进程内启动端到端耗时（毫秒） | `~350 ms` | `run-baseline.ps1` |
| `mock_multi_turn_dag_ok` / `mock_multi_turn_tokens` | 纯离线 Mock LLM 多轮工具调用 DAG 编排与 Token 精确累加 | `true` / `95` | `benchmark_baseline` |
| `src_approval_gate_hit_rate` | SRC 高风险工具确定性审批拦截命中率 | `1.0` | `benchmark_baseline` |
| `cancel_latency_ms` | 阻塞中 LLM 收到取消信号后的实际中断耗时（毫秒） | `~70 ms` | `benchmark_baseline` |
| `report_export_ok` | 会话 Markdown 交付报告动态合成与导出校验 | `true` | `benchmark_baseline` |

## 一键运行（Windows PowerShell）

```powershell
.\benchmarks\run-baseline.ps1
```

结果输出到 `benchmarks/results/latest.json`（已被 `benchmarks/.gitignore` 忽略，不入库）。

## 单独运行离线基准集成测试

```powershell
cargo test -p spiritscout-server --test benchmark_baseline --locked -- --nocapture --test-threads=1
```
