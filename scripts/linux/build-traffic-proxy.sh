#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail
task_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)
mkdir -p "$task_root/.tools"
cd "$task_root/traffic-proxy"
GOTOOLCHAIN=local go build -trimpath -o "$task_root/.tools/spiritscout-traffic-proxy" .
