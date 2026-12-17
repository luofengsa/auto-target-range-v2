// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import com.spiritscout.desktop.model.ResearchPlan
import com.spiritscout.desktop.model.ResearchPlanHistoryEntry
import com.spiritscout.desktop.model.ResearchPlanHistorySummary
import com.spiritscout.desktop.model.ResearchPlanItem
import com.spiritscout.desktop.model.ResearchPlanStage
import com.spiritscout.desktop.model.ResearchPlanStageReview
import com.spiritscout.desktop.model.ResearchPlanStatus
import com.spiritscout.desktop.ui.DesktopI18n
import com.spiritscout.desktop.ui.researchPlanCountText
import com.spiritscout.desktop.ui.researchPlanHistoryDetails
import com.spiritscout.desktop.ui.researchPlanHistoryTitle
import com.spiritscout.desktop.ui.researchPlanItemDetails
import com.spiritscout.desktop.ui.researchPlanStageText
import com.spiritscout.desktop.ui.researchPlanStatusLabel
import com.spiritscout.desktop.ui.researchPlanStatusSymbol
import kotlinx.serialization.json.Json
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ResearchPlanTest {
    @AfterTest
    fun restoreChinese() {
        DesktopI18n.applyLanguage("zh-CN")
    }

    private fun parsePlan(json: String): ResearchPlan =
        ResearchPlan.fromJson(Json.parseToJsonElement(json))

    @Test
    fun `parses upstream plan shape into typed model`() {
        val plan = parsePlan(
            """
            {
              "source": "executor",
              "completed": 1,
              "total": 3,
              "items": [
                {
                  "id": "rec-1:stage-1:item-1",
                  "title": "确认入口可达性",
                  "status": "done",
                  "success_criteria": "目标端口返回预期指纹",
                  "evidence_refs": ["evidence-1", "evidence-2"],
                  "reason": "初始执行",
                  "contract": {
                    "success_criteria": "旧契约判据",
                    "evidence_refs": ["旧契约依据"],
                    "required_capabilities": ["http-probe", "fingerprint"],
                    "capability_refs": ["cap-1", "cap-2"],
                    "remaining_unknowns": ["WAF 类型", "后端框架"],
                    "next_minimal_experiment": ["只读 GET /login", "对比响应头"],
                    "conditions": "仅在授权网段内验证",
                    "decision_impact": ["决定是否进入注入验证", "决定后续路线"],
                    "depends_on": ["rec-1:stage-1:item-0"]
                  }
                },
                {
                  "id": "rec-1:stage-1:item-2",
                  "title": "复核认证流程",
                  "status": "running",
                  "contract": {
                    "required_capabilities": ["session-analysis"],
                    "remaining_unknowns": [],
                    "next_minimal_experiment": "重放登录请求"
                  },
                  "depends_on": ["rec-1:stage-1:item-1", "unknown-id"]
                },
                {
                  "id": "rec-1:stage-1:item-3",
                  "title": "扫描管理后台",
                  "status": "withdrawn",
                  "reason": "入口不存在"
                }
              ],
              "stages": [
                {
                  "id": "rec-1:stage-2",
                  "goal": "确认认证边界",
                  "status": "running",
                  "review": {
                    "reason": "登录流程存在两个分支",
                    "remaining_unknowns": ["会话是否绑定设备", "验证码是否可绕过"]
                  }
                }
              ],
              "history": [
                {
                  "id": "rec-1:stage-1",
                  "stage": {"id": "rec-1:stage-1", "goal": "枚举入口", "status": "completed"},
                  "items": [
                    {
                      "id": "rec-1:stage-1:old-1",
                      "title": "整理入口清单",
                      "status": "done",
                      "success_criteria": "入口去重完成",
                      "reason": ""
                    }
                  ],
                  "summary": {
                    "reason": "入口已确认",
                    "proven": ["443 端口开放", "首页可访问"],
                    "unknowns": ["管理后台路径"],
                    "evidence_refs": ["evidence-1"]
                  }
                }
              ]
            }
            """.trimIndent()
        )

        assertEquals("executor", plan.source)
        assertEquals(1, plan.completed)
        assertEquals(3, plan.total)
        assertTrue(plan.hasContent)
        assertEquals("rec-1:stage-1:item-2", plan.runningItem?.id)
        assertEquals(3, plan.items.size)

        val done = plan.items[0]
        assertEquals(ResearchPlanStatus.DONE, done.status)
        assertEquals("确认入口可达性", done.title)
        // 条目顶层字段覆盖嵌套 contract，与上游提升字段的行为一致。
        assertEquals("目标端口返回预期指纹", done.successCriteria)
        assertEquals(listOf("evidence-1", "evidence-2"), done.evidenceRefs)
        assertEquals(listOf("rec-1:stage-1:item-0"), done.dependsOn)
        assertEquals("初始执行", done.reason)
        assertEquals(listOf("http-probe", "fingerprint"), done.requiredCapabilities)
        assertEquals(listOf("cap-1", "cap-2"), done.capabilityRefs)
        assertEquals(listOf("WAF 类型", "后端框架"), done.remainingUnknowns)
        assertEquals("只读 GET /login\n对比响应头", done.nextMinimalExperiment)
        assertEquals("仅在授权网段内验证", done.conditions)
        assertEquals("决定是否进入注入验证\n决定后续路线", done.decisionImpact)

        val running = plan.runningItem!!
        assertEquals(ResearchPlanStatus.RUNNING, running.status)
        assertEquals(listOf("session-analysis"), running.requiredCapabilities)
        assertTrue(running.remainingUnknowns.isEmpty())
        assertEquals("重放登录请求", running.nextMinimalExperiment)
        assertEquals(listOf("rec-1:stage-1:item-1", "unknown-id"), running.dependsOn)

        val withdrawn = plan.items[2]
        assertEquals(ResearchPlanStatus.WITHDRAWN, withdrawn.status)
        assertEquals("入口不存在", withdrawn.reason)

        val stage = plan.stages.single()
        assertEquals("确认认证边界", stage.goal)
        assertEquals("running", stage.status)
        assertEquals("登录流程存在两个分支", stage.review?.reason)
        assertEquals(listOf("会话是否绑定设备", "验证码是否可绕过"), stage.review?.remainingUnknowns)

        val history = plan.history.single()
        assertEquals("rec-1:stage-1", history.id)
        assertEquals("枚举入口", history.stage.goal)
        assertEquals("completed", history.stage.status)
        val archivedItem = history.items.single()
        assertEquals("整理入口清单", archivedItem.title)
        assertEquals(ResearchPlanStatus.DONE, archivedItem.status)
        assertEquals("入口去重完成", archivedItem.successCriteria)
        assertEquals("", archivedItem.reason)
        assertEquals("入口已确认", history.summary.reason)
        assertEquals(listOf("443 端口开放", "首页可访问"), history.summary.proven)
        assertEquals(listOf("管理后台路径"), history.summary.unknowns)
        assertEquals(listOf("evidence-1"), history.summary.evidenceRefs)
    }

    @Test
    fun `missing empty or malformed plan degrades gracefully`() {
        assertFalse(ResearchPlan.fromJson(null).hasContent)
        assertFalse(ResearchPlan.fromJson(Json.parseToJsonElement("null")).hasContent)
        assertFalse(parsePlan("{}").hasContent)
        assertFalse(parsePlan("[]").hasContent)
        assertFalse(parsePlan("""{"research_plan": null}""").hasContent)
        assertFalse(parsePlan("""{"items": "oops", "stages": {}, "history": 5}""").hasContent)
        assertNull(ResearchPlan.fromJson(null).runningItem)

        val plan = parsePlan(
            """
            {
              "source": "executor",
              "total": 0,
              "items": [
                null,
                "bad",
                {},
                {"id": "x", "title": "未知状态", "status": "waiting"},
                {"title": "只有标题", "status": 3}
              ],
              "stages": [null, {"goal": "无状态阶段"}],
              "history": [42, {"id": "no-stage", "items": []}]
            }
            """.trimIndent()
        )

        assertEquals(2, plan.items.size)
        assertEquals("x", plan.items[0].id)
        assertEquals(ResearchPlanStatus.UNKNOWN, plan.items[0].status)
        assertEquals("只有标题", plan.items[1].title)
        assertEquals(ResearchPlanStatus.UNKNOWN, plan.items[1].status)
        assertEquals("无状态阶段", plan.stages.single().goal)
        assertEquals("", plan.stages.single().status)
        assertNull(plan.stages.single().review)
        assertTrue(plan.history.isEmpty())
        assertTrue(plan.hasContent)
        // 后端显式给出 total=0 时保留其“无进行中的阶段”语义。
        assertEquals("无进行中的阶段", researchPlanCountText(plan))
    }

    @Test
    fun `derives counts when counters are absent and trusts explicit counters`() {
        val derived = parsePlan(
            """
            {
              "items": [
                {"id": "a", "title": "done", "status": "done"},
                {"id": "b", "title": "running", "status": "running"},
                {"id": "c", "title": "withdrawn", "status": "withdrawn"},
                {"id": "d", "title": "blocked", "status": "blocked"},
                {"id": "e", "title": "review", "status": "needs_review"},
                {"id": "f", "title": "mystery", "status": "mystery"}
              ]
            }
            """.trimIndent()
        )
        assertEquals(1, derived.completed)
        // total 不计已撤回项，与 execution_plan.view 一致。
        assertEquals(5, derived.total)
        assertEquals("1/5 事项完成", researchPlanCountText(derived))

        val explicit = parsePlan(
            """{"items": [{"id": "a", "title": "done", "status": "done"}], "completed": 4, "total": 7}"""
        )
        assertEquals(4, explicit.completed)
        assertEquals(7, explicit.total)
        assertEquals("4/7 事项完成", researchPlanCountText(explicit))

        val explicitZeroTotal = parsePlan(
            """{"items": [{"id": "a", "title": "done", "status": "done"}], "completed": 1, "total": 0}"""
        )
        assertEquals(1, explicitZeroTotal.completed)
        assertEquals("无进行中的阶段", researchPlanCountText(explicitZeroTotal))

        val negative = parsePlan("""{"completed": -2, "total": -3}""")
        assertEquals(0, negative.completed)
        assertEquals(0, negative.total)
    }

    @Test
    fun `flat item fields work without nested contract`() {
        val plan = parsePlan(
            """
            {
              "items": [
                {
                  "id": "flat",
                  "title": "扁平契约",
                  "status": "blocked",
                  "success_criteria": "flat-criteria",
                  "evidence_refs": ["flat-evidence"],
                  "depends_on": ["upstream"],
                  "reason": "flat-reason",
                  "required_capabilities": ["flat-cap"],
                  "capability_refs": ["flat-ref"],
                  "remaining_unknowns": ["flat-unknown"],
                  "next_minimal_experiment": "flat-experiment",
                  "conditions": ["flat-condition"],
                  "decision_impact": "flat-impact"
                }
              ]
            }
            """.trimIndent()
        )
        val item = plan.items.single()
        assertEquals(ResearchPlanStatus.BLOCKED, item.status)
        assertEquals("flat-criteria", item.successCriteria)
        assertEquals(listOf("flat-evidence"), item.evidenceRefs)
        assertEquals(listOf("upstream"), item.dependsOn)
        assertEquals("flat-reason", item.reason)
        assertEquals(listOf("flat-cap"), item.requiredCapabilities)
        assertEquals(listOf("flat-ref"), item.capabilityRefs)
        assertEquals(listOf("flat-unknown"), item.remainingUnknowns)
        assertEquals("flat-experiment", item.nextMinimalExperiment)
        assertEquals("flat-condition", item.conditions)
        assertEquals("flat-impact", item.decisionImpact)
    }

    @Test
    fun `parses backend execution plan view payload`() {
        // 后端无计划时仍会下发完整骨架（items/stages/history 为空），此时不应显示面板。
        val skeleton = parsePlan(
            """{"source": "executor", "items": [], "stages": [], "history": [], "completed": 0, "total": 0}"""
        )
        assertFalse(skeleton.hasContent)
        assertNull(skeleton.runningItem)
        assertEquals("executor", skeleton.source)

        // 与 `execution_plan.view` 实际输出一致：扁平事项字段 + 附加的 task_id/route_id/revision 等被忽略。
        val plan = parsePlan(
            """
            {
              "source": "executor",
              "items": [
                {
                  "id": "executor-plan:abc:stage-1:item-1",
                  "title": "确认入口",
                  "success_criteria": "首页可访问",
                  "status": "done",
                  "reason": "已确认",
                  "evidence_refs": ["call-1"],
                  "task_id": "task-1",
                  "route_id": "route-a",
                  "revision": 3
                },
                {
                  "id": "executor-plan:abc:stage-1:item-2",
                  "title": "验证认证",
                  "success_criteria": "拿到有效会话",
                  "status": "running",
                  "task_id": "task-1",
                  "route_id": "route-a",
                  "revision": 3
                }
              ],
              "stages": [
                {
                  "id": "executor-plan:abc:stage-1",
                  "goal": "确认认证边界",
                  "status": "running",
                  "review": {"reason": "还差会话证据", "remaining_unknowns": ["验证码类型"]}
                }
              ],
              "history": [
                {
                  "id": "executor-plan:abc:stage-old",
                  "stage": {"id": "stage-old", "goal": "枚举入口", "status": "paused"},
                  "items": [
                    {
                      "id": "old-1",
                      "title": "端口扫描",
                      "success_criteria": "发现 Web 入口",
                      "status": "withdrawn",
                      "reason": "范围调整"
                    }
                  ],
                  "summary": {"reason": "计划已暂停", "proven": [], "unknowns": [], "evidence_refs": []},
                  "revision": 2
                }
              ],
              "completed": 1,
              "total": 2
            }
            """.trimIndent()
        )

        assertTrue(plan.hasContent)
        assertEquals("1/2 事项完成", researchPlanCountText(plan))
        assertEquals("executor-plan:abc:stage-1:item-2", plan.runningItem?.id)

        val done = plan.items[0]
        assertEquals(ResearchPlanStatus.DONE, done.status)
        assertEquals("首页可访问", done.successCriteria)
        assertEquals(listOf("call-1"), done.evidenceRefs)
        assertEquals("已确认", done.reason)
        assertTrue(done.requiredCapabilities.isEmpty())
        assertTrue(done.dependsOn.isEmpty())
        assertEquals(
            listOf("完成判据" to "首页可访问", "完成依据" to "call-1", "调整原因" to "已确认"),
            researchPlanItemDetails(done, plan.items).map { it.label to it.value }
        )

        val running = plan.runningItem!!
        assertEquals("拿到有效会话", running.successCriteria)
        assertEquals(
            listOf("完成判据" to "拿到有效会话"),
            researchPlanItemDetails(running, plan.items).map { it.label to it.value }
        )

        val stage = plan.stages.single()
        assertEquals("确认认证边界", stage.goal)
        assertEquals("还差会话证据", stage.review?.reason)
        assertEquals(listOf("验证码类型"), stage.review?.remainingUnknowns)
        assertEquals("确认认证边界\n还差会话证据\n验证码类型", researchPlanStageText(plan))

        val archived = plan.history.single()
        assertEquals("枚举入口 · 计划已暂停", researchPlanHistoryTitle(archived))
        val archivedItem = archived.items.single()
        assertEquals("端口扫描", archivedItem.title)
        assertEquals(ResearchPlanStatus.WITHDRAWN, archivedItem.status)
        assertEquals("范围调整", archivedItem.reason)
        assertEquals(
            listOf("阶段结论" to "计划已暂停"),
            researchPlanHistoryDetails(archived).map { it.label to it.value }
        )
    }

    @Test
    fun `status symbols and labels follow upstream fallbacks`() {
        assertEquals(ResearchPlanStatus.NEEDS_REVIEW, ResearchPlanStatus.fromWire("needs_review"))
        assertEquals(ResearchPlanStatus.UNKNOWN, ResearchPlanStatus.fromWire("mystery"))
        assertEquals(ResearchPlanStatus.UNKNOWN, ResearchPlanStatus.fromWire(""))

        val symbols = mapOf(
            ResearchPlanStatus.PENDING to "○",
            ResearchPlanStatus.RUNNING to "→",
            ResearchPlanStatus.DONE to "✓",
            ResearchPlanStatus.BLOCKED to "!",
            ResearchPlanStatus.WITHDRAWN to "−",
            ResearchPlanStatus.NEEDS_REVIEW to "?",
            ResearchPlanStatus.UNKNOWN to "○"
        )
        symbols.forEach { (status, symbol) ->
            assertEquals(symbol, researchPlanStatusSymbol(status), "symbol for $status")
        }

        val chineseLabels = mapOf(
            ResearchPlanStatus.PENDING to "待执行",
            ResearchPlanStatus.RUNNING to "进行中",
            ResearchPlanStatus.DONE to "已完成",
            ResearchPlanStatus.BLOCKED to "受阻",
            ResearchPlanStatus.WITHDRAWN to "已撤回",
            ResearchPlanStatus.NEEDS_REVIEW to "待复核",
            ResearchPlanStatus.UNKNOWN to "待执行"
        )
        chineseLabels.forEach { (status, label) ->
            assertEquals(label, researchPlanStatusLabel(status), "label for $status")
        }

        DesktopI18n.applyLanguage("en-US")
        val englishLabels = mapOf(
            ResearchPlanStatus.PENDING to "Pending",
            ResearchPlanStatus.RUNNING to "In progress",
            ResearchPlanStatus.DONE to "Completed",
            ResearchPlanStatus.BLOCKED to "Blocked",
            ResearchPlanStatus.WITHDRAWN to "Withdrawn",
            ResearchPlanStatus.NEEDS_REVIEW to "Needs review",
            ResearchPlanStatus.UNKNOWN to "Pending"
        )
        englishLabels.forEach { (status, label) ->
            assertEquals(label, DesktopI18n.translate(researchPlanStatusLabel(status)), "English label for $status")
        }
    }

    @Test
    fun `item detail rows preserve upstream order and resolve dependency titles`() {
        val prerequisite = ResearchPlanItem(id = "dep-1", title = "确认入口")
        val target = ResearchPlanItem(
            id = "item-1",
            title = "验证认证",
            status = ResearchPlanStatus.NEEDS_REVIEW,
            successCriteria = "拿到有效会话",
            requiredCapabilities = listOf("session-replay"),
            capabilityRefs = listOf("cap-1", "cap-2"),
            evidenceRefs = listOf("evidence-1"),
            remainingUnknowns = listOf("验证码是否可绕过"),
            nextMinimalExperiment = "重放带 cookie 的请求",
            conditions = "仅在测试账号上执行",
            decisionImpact = "决定是否继续爆破",
            dependsOn = listOf("dep-1", "ghost-id"),
            reason = "上游契约更新"
        )
        val details = researchPlanItemDetails(target, listOf(prerequisite, target))

        assertEquals(
            listOf(
                "完成判据",
                "所需能力",
                "能力依据",
                "完成依据",
                "待解决问题",
                "当前验证",
                "适用条件",
                "影响的决策",
                "依赖阶段",
                "调整原因"
            ),
            details.map { it.label }
        )
        assertEquals("拿到有效会话", details[0].value)
        assertEquals("session-replay", details[1].value)
        assertEquals("cap-1\ncap-2", details[2].value)
        assertEquals("evidence-1", details[3].value)
        assertEquals("验证码是否可绕过", details[4].value)
        assertEquals("重放带 cookie 的请求", details[5].value)
        assertEquals("仅在测试账号上执行", details[6].value)
        assertEquals("决定是否继续爆破", details[7].value)
        // 已知依赖解析为标题，未知依赖保留 id。
        assertEquals("确认入口\nghost-id", details[8].value)
        assertEquals("上游契约更新", details[9].value)

        // 空明细不产生条目。
        assertTrue(researchPlanItemDetails(ResearchPlanItem(id = "x", title = "无明细"), emptyList()).isEmpty())

        // 标题为空时回退到依赖 id，与上游 `titles.get(id) || id` 一致。
        val blankTitle = ResearchPlanItem(id = "dep-2", title = "")
        val onlyDependency = ResearchPlanItem(id = "i", title = "t", dependsOn = listOf("dep-2"))
        assertEquals(
            "dep-2",
            researchPlanItemDetails(onlyDependency, listOf(blankTitle, onlyDependency)).single().value
        )

        DesktopI18n.applyLanguage("en-US")
        assertEquals(
            listOf(
                "Success criteria",
                "Required capabilities",
                "Capability evidence",
                "Completion evidence",
                "Open questions",
                "Current experiment",
                "Applicable conditions",
                "Decision impact",
                "Dependencies",
                "Reason for change"
            ),
            details.map { DesktopI18n.translate(it.label) }
        )
    }

    @Test
    fun `stage text joins stage goals reviews and remaining unknowns`() {
        val plan = ResearchPlan(
            stages = listOf(
                ResearchPlanStage(id = "s1", goal = "确认入口", status = "completed"),
                ResearchPlanStage(
                    id = "s2",
                    goal = "验证认证",
                    status = "running",
                    review = ResearchPlanStageReview(
                        reason = "需要补充证据",
                        remainingUnknowns = listOf("WAF 类型", "会话有效期")
                    )
                )
            )
        )
        assertEquals(
            "确认入口 · 验证认证\n需要补充证据\nWAF 类型；会话有效期",
            researchPlanStageText(plan)
        )
        assertEquals("", researchPlanStageText(ResearchPlan.EMPTY))
        assertEquals(
            "单独目标",
            researchPlanStageText(ResearchPlan(stages = listOf(ResearchPlanStage(goal = "单独目标"))))
        )
    }

    @Test
    fun `history titles and summaries mirror upstream labels`() {
        val completed = ResearchPlanHistoryEntry(
            id = "h1",
            stage = ResearchPlanStage(id = "h1", goal = "枚举入口", status = "completed"),
            items = listOf(
                ResearchPlanItem(
                    id = "i1",
                    title = "整理入口",
                    status = ResearchPlanStatus.DONE,
                    successCriteria = "入口去重完成"
                )
            ),
            summary = ResearchPlanHistorySummary(
                reason = "入口已确认",
                proven = listOf("443 端口开放", "首页可访问"),
                unknowns = listOf("管理后台路径"),
                evidenceRefs = listOf("evidence-1")
            )
        )
        val blocked = ResearchPlanHistoryEntry(
            id = "h2",
            stage = ResearchPlanStage(id = "h2", goal = "验证认证", status = "blocked"),
            summary = ResearchPlanHistorySummary(reason = "缺少测试账号")
        )
        val paused = ResearchPlanHistoryEntry(
            id = "h3",
            stage = ResearchPlanStage(id = "h3", goal = "验证绕过", status = "paused"),
            summary = ResearchPlanHistorySummary(reason = "等待新线索")
        )
        val withdrawn = ResearchPlanHistoryEntry(
            id = "h4",
            stage = ResearchPlanStage(id = "h4", goal = "旧目标", status = "withdrawn")
        )

        assertEquals("枚举入口 · 已完成", researchPlanHistoryTitle(completed))
        assertEquals("验证认证 · 受阻", researchPlanHistoryTitle(blocked))
        assertEquals("验证绕过 · 计划已暂停", researchPlanHistoryTitle(paused))
        assertEquals("旧目标 · 已撤回", researchPlanHistoryTitle(withdrawn))

        val details = researchPlanHistoryDetails(completed)
        assertEquals(
            listOf("阶段结论", "已证实条件", "待解决问题", "完成依据"),
            details.map { it.label }
        )
        assertEquals(
            listOf(
                "入口已确认",
                "443 端口开放\n首页可访问",
                "管理后台路径",
                "evidence-1"
            ),
            details.map { it.value }
        )
        assertEquals(
            listOf("阶段结论" to "等待新线索"),
            researchPlanHistoryDetails(paused).map { it.label to it.value }
        )
        assertTrue(researchPlanHistoryDetails(withdrawn).isEmpty())

        DesktopI18n.applyLanguage("en-US")
        assertEquals("枚举入口 · Completed", researchPlanHistoryTitle(completed))
        assertEquals("验证认证 · Blocked", researchPlanHistoryTitle(blocked))
        assertEquals("验证绕过 · Plan paused", researchPlanHistoryTitle(paused))
        assertEquals("旧目标 · Withdrawn", researchPlanHistoryTitle(withdrawn))
        assertEquals(
            listOf("Stage conclusion", "Established conditions", "Open questions", "Completion evidence"),
            details.map { DesktopI18n.translate(it.label) }
        )
    }

    @Test
    fun `count text translates with interface language`() {
        val plan = ResearchPlan(completed = 1, total = 3)
        assertEquals("1/3 事项完成", researchPlanCountText(plan))
        assertEquals("无进行中的阶段", researchPlanCountText(ResearchPlan.EMPTY))

        DesktopI18n.applyLanguage("en-US")
        assertEquals("1/3 Items complete", researchPlanCountText(plan))
        assertEquals("No active stage", researchPlanCountText(ResearchPlan.EMPTY))
        assertEquals("No active stage", researchPlanCountText(ResearchPlan(completed = 1, total = 0)))
    }
}
