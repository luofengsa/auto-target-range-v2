# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

"""后端 unittest 的 CI 分片器测试。"""

from __future__ import annotations

import unittest

from run_ci_shard import (
    DEFAULT_WEIGHT,
    discovered_test_modules,
    load_weights,
    partition_modules,
)


class CiShardRunnerTests(unittest.TestCase):
    def test_current_suite_is_partitioned_without_gaps_or_duplicates(self) -> None:
        modules = discovered_test_modules()
        weights = load_weights()
        shards = [
            partition_modules(modules, weights, index, 6)
            for index in range(6)
        ]

        assigned = [module for shard in shards for module in shard]
        self.assertEqual(sorted(assigned), sorted(set(modules)))
        self.assertTrue(all(shards))

    def test_unknown_modules_use_default_weight_and_assignment_is_stable(self) -> None:
        modules = ["heavy", "new_one", "new_two", "light"]
        weights = {"heavy": 10.0, "light": 1.0}

        first = [
            partition_modules(modules, weights, index, 3)
            for index in range(3)
        ]
        second = [
            partition_modules(list(reversed(modules)), weights, index, 3)
            for index in range(3)
        ]

        self.assertEqual(first, second)
        self.assertEqual(sorted(sum(first, [])), sorted(modules))
        self.assertEqual(first[0], ["heavy"])
        self.assertEqual(DEFAULT_WEIGHT, 1.0)

    def test_rejects_invalid_shard_arguments(self) -> None:
        with self.assertRaises(ValueError):
            partition_modules(["one"], {}, 0, 0)
        with self.assertRaises(ValueError):
            partition_modules(["one"], {}, 1, 1)
        with self.assertRaises(ValueError):
            partition_modules(["one"], {}, -1, 1)


if __name__ == "__main__":
    unittest.main()
