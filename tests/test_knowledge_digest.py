# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

"""独立生成经验摘要时，不依赖父进程或 Windows 控制台的默认编码。"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "src" / "spiritscout" / "knowledge" / "digest.py"


class KnowledgeDigestConsoleTests(unittest.TestCase):
    def run_digest(self, *args: Path | str) -> subprocess.CompletedProcess[str]:
        environment = os.environ.copy()
        # 模拟 Windows 发布 job 里裸 Python 的默认管道／控制台编码。
        environment.update(PYTHONIOENCODING="cp1252:strict", PYTHONUTF8="0")
        return subprocess.run(
            [sys.executable, str(SCRIPT), *(str(arg) for arg in args)],
            capture_output=True,
            encoding="utf-8",
            errors="replace",
            env=environment,
            timeout=30,
            check=False,
        )

    def test_digest_prints_chinese_paths_with_cp1252_stdout(self) -> None:
        with tempfile.TemporaryDirectory(prefix="灵枢-经验-") as temporary:
            root = Path(temporary)
            repo = root / "源码仓库"
            package = root / "发行包"
            repo.mkdir()
            package.mkdir()
            (package / "pyproject.toml").write_text("[project]\n", encoding="utf-8")
            snapshot = repo / "经验快照.json"
            snapshot.write_text(
                json.dumps(
                    {
                        "format": "spiritscout.experience/v1",
                        "count": 1,
                        "items": [{"insight": "中文经验必须完整写入摘要", "tags": ["中文标签"]}],
                    },
                    ensure_ascii=False,
                ),
                encoding="utf-8",
            )

            completed = self.run_digest(
                "--repo", repo, "--package", package, "--source", snapshot, "--limit", "1"
            )

            self.assertEqual(completed.returncode, 0, completed.stderr)
            self.assertIn("[经验摘要]", completed.stdout)
            self.assertIn(str(repo.resolve()), completed.stdout)
            self.assertIn("字节", completed.stdout)
            digest = repo / "docs" / "workspace" / "EXPERIENCE.md"
            self.assertIn("中文经验必须完整写入摘要", digest.read_text(encoding="utf-8"))
            self.assertIn(
                "中文标签",
                (package / "src/spiritscout/knowledge/data/experience.json").read_text(
                    encoding="utf-8"
                ),
            )

    def test_digest_reports_invalid_package_with_cp1252_stdout(self) -> None:
        with tempfile.TemporaryDirectory(prefix="灵枢-空包-") as temporary:
            package = Path(temporary) / "不存在的包"
            package.mkdir()

            completed = self.run_digest("--package", package)

            self.assertEqual(completed.returncode, 2, completed.stderr)
            self.assertIn("没有 pyproject.toml", completed.stdout)


if __name__ == "__main__":
    unittest.main()
