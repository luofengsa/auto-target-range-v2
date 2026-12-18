# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

"""按测试文件将后端 unittest 套件均衡分片，供 Windows CI matrix 使用。"""

from __future__ import annotations

import argparse
import json
import math
import sys
import unittest
from pathlib import Path

TESTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TESTS_DIR.parent
WEIGHTS_PATH = TESTS_DIR / "ci_shard_weights.json"
DEFAULT_WEIGHT = 1.0

# 直接以脚本路径启动时 Python 只把 tests/ 放进 sys.path；原 CI 使用
# ``python -m unittest``，仓库根目录可导入 tests.* 与 scripts.*，这里保持一致。
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))


def load_weights(path: Path = WEIGHTS_PATH) -> dict[str, float]:
    """读取历史耗时权重；它只影响负载均衡，不会排除任何测试。"""
    raw = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(raw, dict):
        raise ValueError("测试分片权重必须是 JSON 对象")
    weights: dict[str, float] = {}
    for name, value in raw.items():
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise ValueError(f"无效的测试分片权重：{name}={value!r}")
        weight = float(value)
        if not math.isfinite(weight) or weight < 0:
            raise ValueError(f"无效的测试分片权重：{name}={value!r}")
        weights[str(name)] = weight
    return weights


def discovered_test_modules() -> list[str]:
    """列出顶层测试模块，保持 unittest discover 的字典序。"""
    return sorted(
        path.stem
        for path in TESTS_DIR.glob("test*.py")
        if path.name != "__init__.py"
    )


def partition_modules(
    modules: list[str],
    weights: dict[str, float],
    shard_index: int,
    shard_count: int,
) -> list[str]:
    """按权重从大到小依次放入当前最轻的分片，返回指定分片的模块。"""
    if shard_count < 1:
        raise ValueError("分片总数必须大于 0")
    if not 0 <= shard_index < shard_count:
        raise ValueError("分片编号超出范围")

    ordered = sorted(set(modules))
    loads = [0.0] * shard_count
    assignments: list[list[str]] = [[] for _ in range(shard_count)]
    ranked = sorted(
        ordered,
        key=lambda name: (-weights.get(name, DEFAULT_WEIGHT), name),
    )
    for module in ranked:
        index = min(range(shard_count), key=lambda candidate: (loads[candidate], candidate))
        loads[index] += weights.get(module, DEFAULT_WEIGHT)
        assignments[index].append(module)

    selected = set(assignments[shard_index])
    # 保留 discovery 原顺序，与原 unittest discover 的执行顺序一致。
    return [module for module in ordered if module in selected]


def build_shard_suite(
    selected: set[str],
    modules: list[str],
) -> unittest.TestSuite:
    """执行完整 discovery 后仅保留本分片的顶层模块套件。"""
    loader = unittest.TestLoader()
    discovered = list(loader.discover(str(TESTS_DIR), top_level_dir=str(TESTS_DIR)))
    if len(discovered) != len(modules):
        raise RuntimeError(
            "unittest discovery 返回的模块套件数量与测试文件数量不一致："
            f"{len(discovered)} != {len(modules)}"
        )

    suite = unittest.TestSuite()
    for module, module_suite in zip(modules, discovered, strict=True):
        if module in selected:
            suite.addTest(module_suite)
    return suite


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--shard", type=int, required=True, help="当前分片编号（从 1 开始）")
    parser.add_argument("--shards", type=int, required=True, help="分片总数")
    args = parser.parse_args(argv)
    if args.shards < 1 or not 1 <= args.shard <= args.shards:
        parser.error("要求 --shards > 0 且 1 <= --shard <= --shards")

    modules = discovered_test_modules()
    weights = load_weights()
    selected = partition_modules(modules, weights, args.shard - 1, args.shards)
    suite = build_shard_suite(set(selected), modules)
    count = suite.countTestCases()
    if count == 0:
        print("当前分片没有可运行测试，拒绝空跑通过。", file=sys.stderr)
        return 1

    expected_seconds = sum(weights.get(name, DEFAULT_WEIGHT) for name in selected)
    print(
        f"后端测试分片 {args.shard}/{args.shards}："
        f"{len(selected)} 个模块、{count} 项测试，历史预计 {expected_seconds:.1f}s",
        flush=True,
    )
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    raise SystemExit(main())
