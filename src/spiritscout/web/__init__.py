# SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

"""FastAPI 控制台与会话管理接口。"""

from spiritscout.web.app import create_app
from spiritscout.web.sessions import Session, SessionManager

__all__ = ["Session", "SessionManager", "create_app"]
