# SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

"""PyInstaller 打包入口：让 spiritscout 作为普通包被收集，再交给正式 CLI。"""

from spiritscout.__main__ import main

if __name__ == "__main__":
    raise SystemExit(main())
