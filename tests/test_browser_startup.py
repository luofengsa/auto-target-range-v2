# SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

"""浏览器显示服务启动的残留锁与就绪契约（跨平台静态校验）。

Docker Desktop 异常重启会留下 /tmp/.X99-lock 与 socket，但 Xvfb 并未存活。
入口必须先清残留锁，再用 xdpyinfo 真正探测显示服务就绪，不能只看 socket 存在。
"""

from __future__ import annotations

import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class BrowserStartupContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.entrypoint = (ROOT / "deploy/browser/entrypoint.sh").read_text(encoding="utf-8")
        cls.dockerfile = (ROOT / "deploy/browser/Dockerfile").read_text(encoding="utf-8")

    def test_entrypoint_removes_stale_x99_lock_and_socket(self) -> None:
        self.assertIn("rm -f /tmp/.X99-lock /tmp/.X11-unix/X99", self.entrypoint)

    def test_entrypoint_readiness_uses_xdpyinfo_not_socket_existence(self) -> None:
        self.assertIn("xdpyinfo -display :99", self.entrypoint)
        self.assertNotIn("[ -S /tmp/.X11-unix/X99 ]", self.entrypoint)

    def test_entrypoint_detects_xvfb_early_exit(self) -> None:
        self.assertIn("xvfb_pid=$!", self.entrypoint)
        self.assertIn("kill -0 \"$xvfb_pid\"", self.entrypoint)

    def test_entrypoint_does_not_drop_browser_profile_on_stale_lock(self) -> None:
        # 修锁不能连带清空 browser-profile 持久化登录态。
        self.assertIn("--user-data-dir=/profile", self.entrypoint)
        self.assertNotIn("rm -rf /profile", self.entrypoint)

    def test_dockerfile_installs_x11_utils_and_normalizes_line_endings(self) -> None:
        self.assertIn("x11-utils", self.dockerfile)
        self.assertIn("sed -i 's/\\r$//'", self.dockerfile)


if __name__ == "__main__":
    unittest.main()
