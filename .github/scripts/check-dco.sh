#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 luofengsa and contributors
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail

RANGE="${1:-HEAD~1..HEAD}"
if ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  echo "错误：请在 Git 工作树内运行。" >&2
  exit 2
fi
if ! git rev-list --no-merges "${RANGE}" >/dev/null 2>&1; then
  echo "错误：提交范围无效：${RANGE}" >&2
  exit 2
fi

checked=0
failed=0
while IFS= read -r sha; do
  [ -n "${sha}" ] || continue
  checked=$((checked + 1))
  message=$(git log -1 --format=%B "${sha}")
  signoffs=$(printf '%s\n' "${message}" | tr -d '\r' | sed -n 's/^Signed-off-by: .*<\([^<>][^<>]*\)>[[:space:]]*$/\1/p' | tr '[:upper:]' '[:lower:]' | sort -u)
  emails=$(git log -1 --format='%ae%n%ce' "${sha}" | tr '[:upper:]' '[:lower:]' | sort -u)
  ok=0
  while IFS= read -r email; do
    [ -n "${email}" ] || continue
    if printf '%s\n' "${signoffs}" | grep -Fqx -- "${email}"; then ok=1; break; fi
  done <<< "${emails}"
  if [ "${ok}" -ne 1 ]; then
    echo "DCO 未通过：${sha} 缺少与提交作者或提交者邮箱匹配的 Signed-off-by。" >&2
    failed=$((failed + 1))
  fi
done < <(git rev-list --no-merges "${RANGE}")

if [ "${failed}" -gt 0 ]; then
  echo "DCO 检查失败：${failed}/${checked} 个提交需要补签（git commit --amend -s 或 git rebase --signoff）。" >&2
  exit 1
fi
echo "DCO 检查通过：${checked} 个提交均带有效 Signed-off-by。"
