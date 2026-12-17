// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import com.spiritscout.desktop.model.TimelineItem
import com.spiritscout.desktop.model.TimelineKind
import com.spiritscout.desktop.model.array
import com.spiritscout.desktop.model.element
import com.spiritscout.desktop.model.objectOrEmpty
import com.spiritscout.desktop.model.string
import com.spiritscout.desktop.ui.DesktopI18n
import kotlinx.serialization.json.JsonObject

/** Pure translation of workspace audit frames into desktop timeline entries. */
internal object WorkspaceAuditPresentation {
    // Plain-text payload keys used by older audit events. New guidance and
    // investigation events add a few more conservative fallbacks here.
    private val BODY_KEYS = listOf(
        "content", "text", "message", "result", "result_summary", "summary",
        "question", "hint", "analysis", "reason", "command", "error", "detail"
    )

    private val REFRESH_PREFIXES = listOf(
        "task.", "agent.", "decision.", "vuln.", "flag.", "system."
    )

    fun requiresRefresh(type: String): Boolean = REFRESH_PREFIXES.any(type::startsWith)

    fun timelineItem(
        event: JsonObject,
        translate: (String) -> String = DesktopI18n::translate
    ): TimelineItem? {
        val type = event.string("type")
        val detail = event.element("detail")?.objectOrEmpty() ?: JsonObject(emptyMap())

        fun field(name: String): String =
            detail.string(name).ifBlank { event.string(name) }

        val fallback = BODY_KEYS.firstNotNullOfOrNull { key ->
            field(key).takeIf(String::isNotBlank)
        }.orEmpty()

        val action = detail.string("action")
        if (type == "decision.change" && action == "investigation_update") {
            val label = when (detail.string("status")) {
                "finish" -> translate("调查结束")
                "wait" -> translate("等待调查结果")
                else -> translate("调整调查方向")
            }
            val count = detail.array("new_nodes").size
            val title = buildString {
                append(translate("灵枢")).append(" · ").append(label)
                if (count > 0) {
                    append(" · ").append(count).append(' ').append(translate("个新增分支"))
                }
            }
            return TimelineItem(
                title = title,
                body = field("analysis").ifBlank { fallback }.ifBlank { type },
                kind = TimelineKind.MASTER
            )
        }

        if (type == "master.hint" || type == "master.guidance_answered") {
            val failed = type == "master.guidance_answered" && field("error").isNotBlank()
            val label = if (failed) translate("本次求助已结束") else translate("参考提示")
            val recipient = field("agent").trim()
            val title = buildString {
                append(translate("灵枢")).append(" · ").append(label)
                if (recipient.isNotEmpty()) {
                    append(" → ").append(recipient)
                }
            }
            val body = if (failed) {
                field("error")
            } else {
                field("hint").ifBlank { field("rationale") }
            }
            return TimelineItem(
                title = title,
                body = body.ifBlank { fallback }.ifBlank { type },
                kind = TimelineKind.MASTER
            )
        }

        if (type == "agent.guidance_requested") {
            // The backend records agent_key or "ring" as the envelope actor when
            // the request has no separate agent key, and web falls back to it too.
            val agent = field("agent").trim().ifBlank { event.string("actor").trim() }
            val title = buildString {
                append(translate("子 Agent"))
                if (agent.isNotEmpty()) {
                    append(' ').append(agent)
                }
                append(" · ").append(translate("向灵枢求助"))
            }
            return TimelineItem(
                title = title,
                body = field("question").ifBlank { fallback }.ifBlank { type },
                kind = TimelineKind.AGENT
            )
        }

        if (type.isBlank() && fallback.isBlank()) return null

        val kind = when {
            type.startsWith("user.") -> TimelineKind.USER
            type.startsWith("agent.") || type.startsWith("task.") -> TimelineKind.AGENT
            type.startsWith("vuln.") || type.startsWith("flag.") -> TimelineKind.FINDING
            type.startsWith("master.") -> TimelineKind.MASTER
            else -> TimelineKind.SYSTEM
        }
        val title = when {
            type.startsWith("user.") -> "你"
            type.startsWith("master.") -> "灵枢"
            type.startsWith("agent.") -> "子 Agent"
            type.startsWith("vuln.") -> "漏洞"
            type.startsWith("flag.") -> "Flag"
            type.startsWith("task.") -> "任务"
            type.isBlank() -> "轨迹"
            else -> type.substringBefore('.').replaceFirstChar { it.uppercase() }
        }
        return TimelineItem(
            title = title,
            body = fallback.ifBlank { type },
            kind = kind
        )
    }
}
