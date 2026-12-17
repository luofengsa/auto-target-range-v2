// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import com.spiritscout.desktop.model.TimelineItem
import com.spiritscout.desktop.model.TimelineKind
import com.spiritscout.desktop.ui.DesktopI18n
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ReplyStreamTrackerTest {
    private val label = "正在拟定转达"

    private fun detail(
        streamId: String? = "reply-1",
        status: String? = "generating",
        reply: String? = null,
        steering: Map<String, String> = emptyMap()
    ): JsonObject = buildJsonObject {
        if (streamId != null) put("stream_id", streamId)
        if (status != null) put("status", status)
        put(
            "fields",
            buildJsonObject {
                if (reply != null) put("reply", reply)
                steering.forEach { (key, value) -> put(key, value) }
            }
        )
    }

    private fun event(
        streamId: String = "reply-1",
        status: String = "generating",
        reply: String? = null,
        steering: Map<String, String> = emptyMap(),
        displayLabel: String = label
    ): ReplyStreamEvent = requireNotNull(parseReplyStreamEvent(detail(streamId, status, reply, steering), displayLabel))

    @Test
    fun `parses reply and numbers steering entries without showing unpaired agents`() {
        val parsed = requireNotNull(
            parseReplyStreamEvent(
                detail(
                    reply = "先答复",
                    steering = mapOf(
                        "steering/10/agent" to "web-agent",
                        "steering/10/hint" to "检查登录",
                        "steering/2/agent" to "recon",
                        "steering/2/hint" to "补充资产",
                        "steering/1/agent" to "orphan",
                        "steering/3/hint" to "仅提示无agent",
                        "steering/x/hint" to "忽略",
                        "steering/4/agent" to "没有提示"
                    )
                ),
                label
            )
        )
        assertEquals("reply-1", parsed.streamId)
        assertEquals("generating", parsed.status)
        assertEquals("先答复", parsed.reply)
        val expectedBody = listOf(
            "先答复",
            "$label → recon\n\n补充资产",
            "$label\n\n仅提示无agent",
            "$label → web-agent\n\n检查登录"
        ).joinToString("\n\n")
        assertEquals(expectedBody, parsed.body)
    }

    @Test
    fun `keeps reply text unchanged when there is no steering context`() {
        val reply = "第一段\n\n  第二段保留缩进  "
        val parsed = event(status = "GENERATING", reply = reply)
        assertEquals("generating", parsed.status)
        assertEquals(reply, parsed.reply)
        assertEquals(reply, parsed.body)
    }

    @Test
    fun `ignores malformed stream events and blank previews`() {
        assertNull(parseReplyStreamEvent(detail(streamId = null), label))
        assertNull(parseReplyStreamEvent(detail(streamId = "   "), label))
        val noFields = parseReplyStreamEvent(
            buildJsonObject {
                put("stream_id", "reply-2")
                put("status", "generating")
            },
            label
        )
        assertEquals("", noFields?.body)
        val structuredFields = parseReplyStreamEvent(
            buildJsonObject {
                put("stream_id", "reply-3")
                put("status", "generating")
                put("fields", "not-an-object")
            },
            label
        )
        assertEquals("", structuredFields?.body)
        val tracker = ReplyStreamTracker()
        assertFalse(tracker.apply(event(reply = "   \n")))
        assertFalse(tracker.apply(event(steering = mapOf("steering/0/agent" to "recon"))))
        assertTrue(tracker.transientItems().isEmpty())
    }

    @Test
    fun `same stream updates one row and remains in insertion order`() {
        val tracker = ReplyStreamTracker()
        assertTrue(tracker.apply(event("s1", reply = "第一")))
        assertTrue(tracker.apply(event("s2", reply = "另一条")))
        assertEquals(listOf("第一", "另一条"), tracker.transientItems().map { it.body })

        assertTrue(tracker.apply(event("s1", reply = "第一段完整", steering = mapOf("steering/0/agent" to "recon", "steering/0/hint" to "继续"))))
        assertFalse(tracker.apply(event("s1", reply = "第一段完整", steering = mapOf("steering/0/agent" to "recon", "steering/0/hint" to "继续"))))
        val rows = tracker.transientItems()
        assertEquals(2, rows.size)
        assertEquals("$label → recon\n\n继续".let { "第一段完整\n\n$it" }, rows[0].body)
        assertEquals(TimelineItem("灵枢", rows[0].body, TimelineKind.MASTER), rows[0])
        assertEquals("另一条", rows[1].body)
    }

    @Test
    fun `complete and failed close a stream so late events cannot resurrect it`() {
        val tracker = ReplyStreamTracker()
        tracker.apply(event("s1", reply = "半截"))
        assertTrue(tracker.apply(event("s1", status = "complete", reply = "最终")))
        assertTrue(tracker.transientItems().isEmpty())
        assertFalse(tracker.apply(event("s1", reply = "迟到的增量")))
        assertFalse(tracker.apply(event("s1", status = "complete", reply = "最终")))

        tracker.apply(event("s2", reply = "将失败"))
        assertTrue(tracker.apply(event("s2", status = "failed")))
        assertFalse(tracker.apply(event("s2", reply = "失败后的增量")))
        assertTrue(tracker.transientItems().isEmpty())
    }

    @Test
    fun `reset removes only the preview and allows the next generation`() {
        val tracker = ReplyStreamTracker()
        tracker.apply(event("s1", reply = "旧预览"))
        tracker.apply(event("s2", reply = "保留"))
        assertTrue(tracker.apply(event("s1", status = "reset")))
        assertEquals(listOf("保留"), tracker.transientItems().map { it.body })
        assertTrue(tracker.apply(event("s1", reply = "新预览")))
        assertEquals(listOf("保留", "新预览"), tracker.transientItems().map { it.body })
        assertTrue(tracker.apply(event("s1", status = "complete", reply = "新预览")))
        assertEquals(listOf("保留"), tracker.transientItems().map { it.body })
    }

    @Test
    fun `persisted duplicate text does not hide an in-flight stream until a new copy arrives`() {
        val tracker = ReplyStreamTracker()
        assertFalse(tracker.reconcile(listOf("好的")))
        assertTrue(tracker.apply(event("s1", reply = "好的")))
        assertFalse(tracker.reconcile(listOf("好的")))
        assertEquals(listOf("好的"), tracker.transientItems().map { it.body })

        // 完成事件丢失时，下一次轮询看到新增的持久回复，也能清掉临时气泡并结束该流。
        assertTrue(tracker.reconcile(listOf("好的", "好的")))
        assertTrue(tracker.transientItems().isEmpty())
        assertFalse(tracker.apply(event("s1", reply = "迟到的增量")))
    }

    @Test
    fun `stream started before first state snapshot is reconciled on later polls`() {
        val tracker = ReplyStreamTracker()
        assertTrue(tracker.apply(event("s1", reply = "最终答复")))
        assertFalse(tracker.reconcile(listOf("旧回复", "好的")))
        assertEquals(1, tracker.transientItems().size)
        assertFalse(tracker.reconcile(listOf("旧回复", "好的")))
        assertEquals(1, tracker.transientItems().size)

        assertTrue(tracker.reconcile(listOf("旧回复", "好的", "最终答复")))
        assertTrue(tracker.transientItems().isEmpty())
    }

    @Test
    fun `terminal stream finish clears stale previews and clear resets session state`() {
        val tracker = ReplyStreamTracker()
        tracker.reconcile(listOf("旧回复"))
        tracker.apply(event("s1", reply = "没有收到完成事件"))
        assertTrue(tracker.finishAll())
        assertTrue(tracker.transientItems().isEmpty())
        assertFalse(tracker.finishAll())
        assertFalse(tracker.apply(event("s1", reply = "终态后的迟到增量")))

        tracker.clear()
        assertTrue(tracker.apply(event("s1", reply = "新会话可复用同 id")))
        assertEquals(listOf("新会话可复用同 id"), tracker.transientItems().map { it.body })
    }

    @Test
    fun `merged timeline appends active stream rows after persisted history within the cap`() {
        val base = (1..199).map { TimelineItem("你", "消息$it", TimelineKind.USER) }
        val transient = listOf(
            TimelineItem("灵枢", "正在流式输出", TimelineKind.MASTER),
            TimelineItem("发现", "新发现", TimelineKind.FINDING)
        )
        val merged = mergeReplyStreamTimeline(base, transient)
        assertEquals(200, merged.size)
        assertEquals(base.drop(1), merged.take(198))
        assertEquals(transient, merged.takeLast(2))
        assertEquals(base, mergeReplyStreamTimeline(base, emptyList()))
    }

    @Test
    fun `steering label has an English desktop override`() {
        try {
            DesktopI18n.applyLanguage("en-US")
            assertEquals("Drafting guidance", DesktopI18n.translate("正在拟定转达"))
            val english = event(
                reply = "Answer",
                steering = mapOf("steering/0/agent" to "recon", "steering/0/hint" to "Check login"),
                displayLabel = DesktopI18n.translate("正在拟定转达")
            )
            assertEquals("Answer\n\nDrafting guidance → recon\n\nCheck login", english.body)
        } finally {
            DesktopI18n.applyLanguage("zh-CN")
        }
    }
}
