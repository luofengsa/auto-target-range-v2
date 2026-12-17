// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import com.spiritscout.desktop.model.TimelineItem
import com.spiritscout.desktop.model.TimelineKind
import com.spiritscout.desktop.model.element
import com.spiritscout.desktop.model.objectOrEmpty
import com.spiritscout.desktop.model.string
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

internal const val MASTER_REPLY_STREAM_EVENT = "master.reply_stream"

internal data class ReplyStreamEvent(
    val streamId: String,
    val status: String,
    val reply: String,
    val body: String
)

private val STEERING_FIELD = Regex("^steering/(\\d+)/(agent|hint)$")

/**
 * 将 `master.reply_stream` 的 detail 转成桌面聊天气泡内容。
 * 回复正文保持后端预览原文；规划中的指导只作为附加上下文展示，且仅展示同时有 hint 的条目。
 */
internal fun parseReplyStreamEvent(detail: JsonObject, steeringLabel: String): ReplyStreamEvent? {
    val streamId = detail.string("stream_id").trim()
    if (streamId.isEmpty()) return null
    val status = detail.string("status").trim().lowercase()
    val fields = detail.element("fields")?.objectOrEmpty() ?: JsonObject(emptyMap())
    val reply = fields.string("reply")
    val steering = sortedMapOf<Int, Pair<String, String>>()
    fields.forEach { (key, value) ->
        val match = STEERING_FIELD.matchEntire(key) ?: return@forEach
        val index = match.groupValues[1].toIntOrNull() ?: return@forEach
        val text = (value as? JsonPrimitive)?.contentOrNull ?: return@forEach
        val current = steering[index] ?: ("" to "")
        steering[index] = when (match.groupValues[2]) {
            "agent" -> text.trim() to current.second
            else -> current.first to text
        }
    }
    val hints = steering.values.filter { it.second.isNotBlank() }.map { (agent, hint) ->
        val heading = listOf(steeringLabel, agent).filter(String::isNotBlank).joinToString(" → ")
        if (heading.isBlank()) hint else "$heading\n\n$hint"
    }
    val parts = buildList {
        if (reply.isNotBlank()) add(reply)
        if (hints.isNotEmpty()) add(hints.joinToString("\n\n"))
    }
    return ReplyStreamEvent(streamId, status, reply, parts.joinToString("\n\n"))
}

/**
 * 桌面实时回复流的纯状态机：
 * - 同一 `stream_id` 的 `generating` 事件只更新一个聊天气泡；
 * - `complete` / `failed` / 未知非 generating 状态结束该流，已结束的流不会被迟到事件重新点亮；
 * - `reset` 清掉当前预览，但同一流后续仍可重新开始生成；
 * - 轮询 `/state` 时用持久化回复计数核对，清理丢失完成事件后残留的临时气泡。
 */
internal class ReplyStreamTracker {
    private data class ActiveStream(
        val item: TimelineItem,
        val reply: String,
        val baselineCounts: Map<String, Int>?
    )

    private val active = LinkedHashMap<String, ActiveStream>()
    private val closed = LinkedHashSet<String>()
    private var persistedCounts: Map<String, Int> = emptyMap()
    private var hasPersistedSnapshot = false

    fun transientItems(): List<TimelineItem> = active.values.map { it.item }

    fun apply(event: ReplyStreamEvent): Boolean {
        val id = event.streamId
        if (id.isBlank()) return false
        return when (event.status) {
            "generating" -> {
                if (id in closed || event.body.isBlank()) return false
                val existing = active[id]
                val item = TimelineItem("灵枢", event.body, TimelineKind.MASTER)
                val baseline = existing?.baselineCounts ?: if (hasPersistedSnapshot) persistedCounts else null
                val changed = existing == null || existing.item != item || existing.reply != event.reply
                active[id] = ActiveStream(item, event.reply, baseline)
                changed
            }
            "reset" -> {
                if (id in closed) false else active.remove(id) != null
            }
            else -> {
                val removed = active.remove(id) != null
                rememberClosed(id)
                removed
            }
        }
    }

    /**
     * 在成功拉取 `/state` 后调用，传入当前持久化的灵枢回复正文（按时间顺序）。
     * 首次快照只记录各流开始时的基线；之后的快照若发现某流对应正文的持久化条数增加，
     * 就说明最终回复已进入常规时间线，可安全移除该流的临时气泡。
     */
    fun reconcile(persistedReplies: List<String>): Boolean {
        val counts = persistedReplies
            .map(::replyKey)
            .filter(String::isNotEmpty)
            .groupingBy { it }
            .eachCount()
        if (!hasPersistedSnapshot) {
            for ((id, stream) in active.entries.toList()) {
                if (stream.baselineCounts == null) {
                    active[id] = stream.copy(baselineCounts = counts)
                }
            }
            persistedCounts = counts
            hasPersistedSnapshot = true
            return false
        }
        var changed = false
        for ((id, stream) in active.entries.toList()) {
            val baseline = stream.baselineCounts
            if (baseline == null) {
                active[id] = stream.copy(baselineCounts = persistedCounts)
                continue
            }
            val key = replyKey(stream.reply)
            if (key.isEmpty()) continue
            if ((counts[key] ?: 0) > (baseline[key] ?: 0)) {
                active.remove(id)
                rememberClosed(id)
                changed = true
            }
        }
        persistedCounts = counts
        return changed
    }

    /** 会话审计流走到终态 `done` 时调用，清掉可能因丢失完成事件留下的占位气泡。 */
    fun finishAll(): Boolean {
        if (active.isEmpty()) return false
        active.keys.toList().forEach(::rememberClosed)
        active.clear()
        return true
    }

    fun clear() {
        active.clear()
        closed.clear()
        persistedCounts = emptyMap()
        hasPersistedSnapshot = false
    }

    private fun rememberClosed(id: String) {
        closed.remove(id)
        closed.add(id)
        while (closed.size > MAX_CLOSED_STREAMS) {
            closed.remove(closed.first())
        }
    }

    private companion object {
        const val MAX_CLOSED_STREAMS = 512
        fun replyKey(text: String): String = text.trim()
    }
}

internal fun mergeReplyStreamTimeline(
    base: List<TimelineItem>,
    transient: List<TimelineItem>,
    limit: Int = 200
): List<TimelineItem> = (base + transient).takeLast(limit)
