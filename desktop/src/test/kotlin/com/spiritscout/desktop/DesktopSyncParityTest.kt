// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import com.spiritscout.desktop.model.TimelineKind
import com.spiritscout.desktop.model.double
import com.spiritscout.desktop.model.string
import com.spiritscout.desktop.ui.DesktopI18n
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class DesktopSyncParityTest {
    @AfterTest
    fun restoreLanguage() {
        DesktopI18n.applyLanguage("zh-CN")
    }

    private fun json(text: String): JsonObject = Json.parseToJsonElement(text).jsonObject

    private fun notification(
        id: String,
        type: String = "question_pending",
        ts: Double = 20.0
    ): JsonObject = json("""{"id":"$id","type":"$type","ts":$ts}""")

    @Test
    fun `notification polling uses the upstream five second cadence`() {
        assertEquals(5_000L, NotificationPolicy.POLL_INTERVAL_MS)
    }

    @Test
    fun `unread count keeps the existing read timestamp semantics`() {
        val items = listOf(
            notification("read", ts = 10.0),
            notification("old", ts = 5.0),
            notification("new", ts = 20.0),
            notification("equally-old", ts = 10.0)
        )

        assertEquals(1, NotificationPolicy.unreadCount(items, readAt = 10.0))
        assertEquals(0, NotificationPolicy.unreadCount(items, readAt = 20.0))
    }

    @Test
    fun `unseen unread skips remembered read and malformed notification ids`() {
        val items = listOf(
            notification("new", ts = 20.0),
            notification("read", ts = 10.0),
            notification("old", ts = 5.0),
            notification("remembered", ts = 30.0),
            notification("", type = "flag_found", ts = 40.0)
        )

        val pending = NotificationPolicy.unseenUnread(
            items,
            readAt = 10.0,
            remembered = setOf("remembered")
        )

        assertEquals(listOf("new"), pending.map(NotificationPolicy::id))
        assertEquals(20.0, pending.single().double("ts"))
        assertEquals("question_pending", pending.single().string("type"))
    }

    @Test
    fun `only outcome types bypass the visible current session gate`() {
        val question = notification("q", "question_pending")
        val flag = notification("f", "flag_found")
        val vulnerability = notification("v", "vulnerability_confirmed")

        assertFalse(NotificationPolicy.isOutcome("question_pending"))
        assertFalse(NotificationPolicy.isOutcome("flag_accepted"))
        assertTrue(NotificationPolicy.isOutcome("flag_found"))
        assertTrue(NotificationPolicy.isOutcome("vulnerability_confirmed"))

        assertFalse(NotificationPolicy.shouldAlert(question, enabled = true, visibleAndCurrent = true))
        assertTrue(NotificationPolicy.shouldAlert(question, enabled = true, visibleAndCurrent = false))
        assertTrue(NotificationPolicy.shouldAlert(flag, enabled = true, visibleAndCurrent = true))
        assertTrue(NotificationPolicy.shouldAlert(vulnerability, enabled = true, visibleAndCurrent = true))
        assertFalse(NotificationPolicy.shouldAlert(flag, enabled = false, visibleAndCurrent = false))
    }

    @Test
    fun `outcome alerts survive foreground suppression while ordinary reminders stay quiet`() {
        val unseen = listOf(
            notification("q", "question_pending"),
            notification("flag", "flag_found"),
            notification("accepted", "flag_accepted"),
            notification("vuln", "vulnerability_confirmed")
        )

        val alerts = NotificationPolicy.trayAlerts(unseen, enabled = true) { true }

        assertEquals(listOf("flag", "vuln"), alerts.map(NotificationPolicy::id))
        assertTrue(NotificationPolicy.trayAlerts(unseen, enabled = false) { true }.isEmpty())
    }

    @Test
    fun `tray delivery still raises at most three alerts and defaults to always alertable`() {
        val many = (1..5).map { index ->
            notification(
                "outcome-$index",
                if (index % 2 == 0) "vulnerability_confirmed" else "flag_found",
                ts = 20.0 + index
            )
        }

        assertEquals(
            listOf("outcome-1", "outcome-2", "outcome-3"),
            NotificationPolicy.trayAlerts(many, enabled = true).map(NotificationPolicy::id)
        )
        assertEquals(3, NotificationPolicy.MAX_TRAY_ALERTS)
    }

    @Test
    fun `remembered ids are deduplicated and capped while retaining the newest`() {
        val remembered = (1..3).map { "old-$it" }
        val fresh = listOf("old-2", "fresh-1", " ", "fresh-2", "", "fresh-1")

        assertEquals(
            listOf("old-2", "old-3", "fresh-1", "fresh-2"),
            NotificationPolicy.remember(remembered, fresh, limit = 4)
        )

        val kept = NotificationPolicy.remember((0 until 405).map { "old-$it" }, emptyList())
        assertEquals(NotificationPolicy.MAX_REMEMBERED, kept.size)
        assertEquals("old-5", kept.first())
        assertEquals("old-404", kept.last())
        assertEquals(400, NotificationPolicy.MAX_REMEMBERED)
    }

    @Test
    fun `changelog heading joins tag localized source and localized warning`() {
        val release = json(
            """
            {
              "tag": "v1.2.3",
              "changelog_source": "Release 发布说明",
              "changelog_warning": "CHANGELOG.md 暂时无法读取，当前显示 Release 发布说明"
            }
            """.trimIndent()
        )

        assertEquals(
            "v1.2.3 · Release 发布说明 · CHANGELOG.md 暂时无法读取，当前显示 Release 发布说明",
            UpdatePresentation.changelogHeading(release)
        )

        DesktopI18n.applyLanguage("en-US")
        assertEquals(
            "v1.2.3 · Release notes · CHANGELOG.md is temporarily unavailable; showing release notes",
            UpdatePresentation.changelogHeading(release)
        )
    }

    @Test
    fun `changelog heading omits absent warning and falls back only without release`() {
        val cleanSource = json("""{"tag":"v1.2.3","changelog_source":"CHANGELOG.md"}""")
        val releaseSource = json("""{"tag":"v1.2.3","changelog_source":"Release 发布说明"}""")
        val warningOnly = json(
            """{"changelog_warning":"CHANGELOG.md 暂时无法读取，当前显示 Release 发布说明"}"""
        )

        assertEquals("v1.2.3 · CHANGELOG.md", UpdatePresentation.changelogHeading(cleanSource))
        DesktopI18n.applyLanguage("en-US")
        assertEquals("v1.2.3 · Release notes", UpdatePresentation.changelogHeading(releaseSource))
        assertEquals(
            "CHANGELOG.md is temporarily unavailable; showing release notes",
            UpdatePresentation.changelogHeading(warningOnly)
        )
        assertEquals("Release notes", UpdatePresentation.changelogHeading(null))
        DesktopI18n.applyLanguage("zh-CN")
        assertEquals("更新日志", UpdatePresentation.changelogHeading(null))
    }

    @Test
    fun `master hint renders suggestion label with hint and rationale fallback`() {
        val hint = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {
                      "type": "master.hint",
                      "detail": {
                        "id": "hint-1",
                        "task_id": "task-1",
                        "hint": "先复现越界写入",
                        "rationale": "确认影响范围"
                      }
                    }
                    """.trimIndent()
                )
            )
        )
        assertEquals("灵枢 · 参考提示", hint.title)
        assertEquals("先复现越界写入", hint.body)
        assertEquals(TimelineKind.MASTER, hint.kind)

        val rationaleFallback = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json("""{"type":"master.hint","detail":{"hint":"","rationale":"确认影响范围"}}""")
            )
        )
        assertEquals("确认影响范围", rationaleFallback.body)
    }

    @Test
    fun `guidance answers distinguish errors from suggestions and keep recipient`() {
        val ended = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {
                      "type": "master.guidance_answered",
                      "detail": {
                        "agent": "web-pentester",
                        "hint": "不应显示的旧提示",
                        "error": "执行者已停止等待，求助取消"
                      }
                    }
                    """.trimIndent()
                )
            )
        )
        assertEquals("灵枢 · 本次求助已结束 → web-pentester", ended.title)
        assertEquals("执行者已停止等待，求助取消", ended.body)
        assertEquals(TimelineKind.MASTER, ended.kind)

        val answered = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {
                      "type": "master.guidance_answered",
                      "detail": {
                        "agent": "web-pentester",
                        "hint": "检查参数化查询",
                        "error": ""
                      }
                    }
                    """.trimIndent()
                )
            )
        )
        assertEquals("灵枢 · 参考提示 → web-pentester", answered.title)
        assertEquals("检查参数化查询", answered.body)
    }

    @Test
    fun `agent guidance request renders question and agent identity`() {
        val item = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {
                      "type": "agent.guidance_requested",
                      "detail": {
                        "id": "guidance-1",
                        "task_id": "task-1",
                        "route_id": "route-1",
                        "question": "是否允许测试非生产环境？",
                        "tried": "已检查登录流程",
                        "evidence_refs": ["ref-1"],
                        "status": "pending",
                        "agent": "web-pentester"
                      }
                    }
                    """.trimIndent()
                )
            )
        )

        assertEquals("子 Agent web-pentester · 向灵枢求助", item.title)
        assertEquals("是否允许测试非生产环境？", item.body)
        assertEquals(TimelineKind.AGENT, item.kind)

        val ringRequest = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json("""{"type":"agent.guidance_requested","actor":"ring","detail":{"question":"需要授权吗？"}}""")
            )
        )
        assertEquals("子 Agent ring · 向灵枢求助", ringRequest.title)
        assertEquals("需要授权吗？", ringRequest.body)
    }

    @Test
    fun `investigation update renders status analysis and positive branch count`() {
        val finished = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {
                      "type": "decision.change",
                      "detail": {
                        "action": "investigation_update",
                        "analysis": "路径已验证，可以收尾",
                        "new_nodes": ["node-1", "node-2"],
                        "status": "finish"
                      }
                    }
                    """.trimIndent()
                )
            )
        )
        assertEquals("灵枢 · 调查结束 · 2 个新增分支", finished.title)
        assertEquals("路径已验证，可以收尾", finished.body)
        assertEquals(TimelineKind.MASTER, finished.kind)

        val waiting = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {
                      "type": "decision.change",
                      "detail": {
                        "action": "investigation_update",
                        "analysis": "等待外部回连",
                        "new_nodes": [],
                        "status": "wait"
                      }
                    }
                    """.trimIndent()
                )
            )
        )
        assertEquals("灵枢 · 等待调查结果", waiting.title)
        assertEquals("等待外部回连", waiting.body)

        val adjusted = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {
                      "type": "decision.change",
                      "detail": {
                        "action": "investigation_update",
                        "analysis": "转向认证链路",
                        "new_nodes": ["node-3"],
                        "status": "continue"
                      }
                    }
                    """.trimIndent()
                )
            )
        )
        assertEquals("灵枢 · 调整调查方向 · 1 个新增分支", adjusted.title)
        assertEquals("转向认证链路", adjusted.body)
    }

    @Test
    fun `new payload fields remain available to the conservative generic fallback`() {
        val reason = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json("""{"type":"system.notice","detail":{"reason":"用户暂停了任务"}}""")
            )
        )
        assertEquals("System", reason.title)
        assertEquals("用户暂停了任务", reason.body)
        assertEquals(TimelineKind.SYSTEM, reason.kind)

        val question = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json("""{"type":"custom.event","question":"这个字段来自兜底提取"}""")
            )
        )
        assertEquals("Custom", question.title)
        assertEquals("这个字段来自兜底提取", question.body)

        val otherDecision = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {
                      "type": "decision.change",
                      "detail": {"action": "meta_plan", "analysis": "保留通用决策显示"}
                    }
                    """.trimIndent()
                )
            )
        )
        assertEquals("Decision", otherDecision.title)
        assertEquals("保留通用决策显示", otherDecision.body)
        assertEquals(TimelineKind.SYSTEM, otherDecision.kind)

        val detailFallback = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json("""{"type":"agent.plan_updated","detail":{"revision":2}}""")
            )
        )
        assertEquals("子 Agent", detailFallback.title)
        // 保留既有兜底：未知事件没有可读文本时回退到 detail 的原始 JSON。
        assertEquals("""{"revision":2}""", detailFallback.body)

        assertNull(WorkspaceAuditPresentation.timelineItem(json("""{"type":""}""")))
    }

    @Test
    fun `translated audit headings cover guidance and investigation outcomes`() {
        DesktopI18n.applyLanguage("en-US")

        val hint = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {"type":"master.guidance_answered",
                     "detail":{"agent":"web-pentester","hint":"Try one more payload"}}
                    """.trimIndent()
                )
            )
        )
        assertEquals("SpiritScout · Suggested hint → web-pentester", hint.title)

        val ended = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {"type":"master.guidance_answered",
                     "detail":{"agent":"web-pentester","error":"The request ended"}}
                    """.trimIndent()
                )
            )
        )
        assertEquals("SpiritScout · Help request ended → web-pentester", ended.title)

        val requested = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {"type":"agent.guidance_requested",
                     "detail":{"agent":"web-pentester","question":"May I test this route?"}}
                    """.trimIndent()
                )
            )
        )
        assertEquals("Sub-Agent web-pentester · Asking Lingshu for help", requested.title)

        val finished = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {"type":"decision.change",
                     "detail":{"action":"investigation_update","status":"finish",
                               "analysis":"Done","new_nodes":["a","b"]}}
                    """.trimIndent()
                )
            )
        )
        assertEquals("SpiritScout · Investigation finished · 2 new branches", finished.title)

        val waiting = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {"type":"decision.change",
                     "detail":{"action":"investigation_update","status":"wait","analysis":"Waiting"}}
                    """.trimIndent()
                )
            )
        )
        assertEquals("SpiritScout · Waiting for investigation results", waiting.title)

        val adjusted = assertNotNull(
            WorkspaceAuditPresentation.timelineItem(
                json(
                    """
                    {"type":"decision.change",
                     "detail":{"action":"investigation_update","status":"adjust","analysis":"Adjusting"}}
                    """.trimIndent()
                )
            )
        )
        assertEquals("SpiritScout · Adjusting the investigation", adjusted.title)
    }

    @Test
    fun `workspace refresh includes decision changes and agent plan updates`() {
        assertTrue(WorkspaceAuditPresentation.requiresRefresh("decision.change"))
        assertTrue(WorkspaceAuditPresentation.requiresRefresh("agent.plan_updated"))
        assertTrue(WorkspaceAuditPresentation.requiresRefresh("task.started"))
        assertTrue(WorkspaceAuditPresentation.requiresRefresh("flag.found"))
        assertTrue(WorkspaceAuditPresentation.requiresRefresh("vuln.found"))
        assertTrue(WorkspaceAuditPresentation.requiresRefresh("system.notice"))
        assertFalse(WorkspaceAuditPresentation.requiresRefresh("master.hint"))
        assertFalse(WorkspaceAuditPresentation.requiresRefresh("user.message"))
    }
}
