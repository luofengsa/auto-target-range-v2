# SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

"""私有 Unix socket 到会话录制网关的桥接；不提供任意目标拨号能力。

Windows 的默认 asyncio 事件循环没有 ``start_unix_server``，因此改用仅绑定
回环地址的临时 TCP 监听器承载同一字节流协议。只供资料代理等当前进程主动
启动的桥接使用，不改变会话出口在 Windows 上不启用命名空间隔离的边界。
"""
from __future__ import annotations

import asyncio
import contextlib
import os
import sys
import tempfile
from pathlib import Path
from urllib.parse import urlsplit


def _unix_socket_available() -> bool:
    return sys.platform != "win32" and hasattr(asyncio, "start_unix_server")


class EgressBridge:
    def __init__(self, address):
        self.address = urlsplit(address)
        self.unix = _unix_socket_available()
        self.directory = tempfile.TemporaryDirectory(prefix='ss-egress-') if self.unix else None
        self.path = str(Path(self.directory.name) / 'gateway.sock') if self.directory else ''
        self.server = None
        self.tasks = set()

    async def start(self):
        if self.unix:
            self.server = await asyncio.start_unix_server(self.accept, path=self.path)
            os.chmod(self.path, 0o600)
        else:
            self.server = await asyncio.start_server(self.accept, '127.0.0.1', 0)
            host, port = self.server.sockets[0].getsockname()[:2]
            self.path = f'tcp://{host}:{port}'

    async def accept(self, reader, writer):
        task = asyncio.current_task()
        self.tasks.add(task)
        remote = None
        async def copy(source, destination):
            while chunk := await source.read(65536):
                destination.write(chunk)
                await destination.drain()
            if destination.can_write_eof():
                destination.write_eof()
        try:
            incoming, remote = await asyncio.open_connection(self.address.hostname, self.address.port)
            await asyncio.gather(copy(reader, remote), copy(incoming, writer))
        except (OSError, ConnectionError):
            pass
        finally:
            for stream in (writer, remote):
                if stream:
                    stream.close()
                    with contextlib.suppress(OSError):
                        await stream.wait_closed()
            self.tasks.discard(task)

    async def close(self):
        if self.server:
            self.server.close()
            await self.server.wait_closed()
        for task in list(self.tasks):
            task.cancel()
        await asyncio.gather(*list(self.tasks), return_exceptions=True)
        if self.directory is not None:
            self.directory.cleanup()
