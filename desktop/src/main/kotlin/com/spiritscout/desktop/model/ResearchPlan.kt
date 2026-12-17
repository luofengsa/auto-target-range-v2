// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop.model

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

/**
 * 上游“动态研究计划”的条目状态。
 *
 * [wire] 为后端下发的稳定字符串；未知状态保留为 [UNKNOWN]，界面按上游脚本的回退规则展示。
 */
enum class ResearchPlanStatus(val wire: String) {
    PENDING("pending"),
    RUNNING("running"),
    DONE("done"),
    BLOCKED("blocked"),
    WITHDRAWN("withdrawn"),
    NEEDS_REVIEW("needs_review"),
    UNKNOWN("");

    companion object {
        fun fromWire(value: String): ResearchPlanStatus =
            entries.firstOrNull { it.wire == value } ?: UNKNOWN
    }
}

/**
 * 当前计划中的一个事项。
 *
 * 上游执行者把契约字段放在 `item.contract` 中，同时把 `success_criteria` / `evidence_refs`
 * 冗余提升到条目顶层；这里两者都读取，顶层字段优先，缺失时回退到嵌套契约。
 */
data class ResearchPlanItem(
    val id: String = "",
    val title: String = "",
    val status: ResearchPlanStatus = ResearchPlanStatus.PENDING,
    val successCriteria: String = "",
    val evidenceRefs: List<String> = emptyList(),
    val dependsOn: List<String> = emptyList(),
    val reason: String = "",
    val requiredCapabilities: List<String> = emptyList(),
    val capabilityRefs: List<String> = emptyList(),
    val remainingUnknowns: List<String> = emptyList(),
    val nextMinimalExperiment: String = "",
    val conditions: String = "",
    val decisionImpact: String = ""
)

/** 阶段复核信息：阶段被暂停/阻断时由执行者附加。 */
data class ResearchPlanStageReview(
    val reason: String = "",
    val remainingUnknowns: List<String> = emptyList()
)

/** 当前仍生效的阶段目标（可来自多条路线的多个执行计划）。 */
data class ResearchPlanStage(
    val id: String = "",
    val goal: String = "",
    val status: String = "",
    val review: ResearchPlanStageReview? = null
)

/** 已归档阶段的结论摘要。 */
data class ResearchPlanHistorySummary(
    val reason: String = "",
    val proven: List<String> = emptyList(),
    val unknowns: List<String> = emptyList(),
    val evidenceRefs: List<String> = emptyList()
)

/** 已归档阶段：保留其阶段信息、事项与结论摘要。 */
data class ResearchPlanHistoryEntry(
    val id: String = "",
    val stage: ResearchPlanStage = ResearchPlanStage(),
    val items: List<ResearchPlanItem> = emptyList(),
    val summary: ResearchPlanHistorySummary = ResearchPlanHistorySummary()
)

/**
 * `/api/sessions/{id}/state` 中的 `research_plan`（上游 `execution_plan.view`）的强类型模型。
 */
data class ResearchPlan(
    val source: String = "",
    val items: List<ResearchPlanItem> = emptyList(),
    val stages: List<ResearchPlanStage> = emptyList(),
    val history: List<ResearchPlanHistoryEntry> = emptyList(),
    val completed: Int = 0,
    val total: Int = 0
) {
    /** 与上游显隐规则一致：有事项或历史阶段时才显示“当前计划”。 */
    val hasContent: Boolean
        get() = items.isNotEmpty() || history.isNotEmpty()

    /** 上游取第一个 running 事项作为头部当前项。 */
    val runningItem: ResearchPlanItem?
        get() = items.firstOrNull { it.status == ResearchPlanStatus.RUNNING }

    companion object {
        val EMPTY = ResearchPlan()

        /**
         * 容错解析：缺失、`null`、非对象或空对象都得到 [EMPTY]；畸形条目被跳过而不是抛异常。
         * 当 `total` / `completed` 未下发时按上游 `view` 的规则从 items 推导
         * （total 不计已撤回事项，completed 统计已完成事项）。
         */
        fun fromJson(element: JsonElement?): ResearchPlan {
            val obj = element as? JsonObject ?: return EMPTY
            if (obj.isEmpty()) return EMPTY
            val items = (obj["items"] as? JsonArray)?.mapNotNull(::parseItem).orEmpty()
            val stages = (obj["stages"] as? JsonArray)?.mapNotNull(::parseStage).orEmpty()
            val history = (obj["history"] as? JsonArray)?.mapNotNull(::parseHistory).orEmpty()
            val derivedTotal = items.count { it.status != ResearchPlanStatus.WITHDRAWN }
            val derivedCompleted = items.count { it.status == ResearchPlanStatus.DONE }
            return ResearchPlan(
                source = obj.string("source"),
                items = items,
                stages = stages,
                history = history,
                completed = obj["completed"]?.let(::intValue)?.coerceAtLeast(0) ?: derivedCompleted,
                total = obj["total"]?.let(::intValue)?.coerceAtLeast(0) ?: derivedTotal
            )
        }

        private fun parseItem(raw: JsonElement?): ResearchPlanItem? {
            val obj = raw as? JsonObject ?: return null
            if (obj.isEmpty()) return null
            val contract = obj["contract"] as? JsonObject ?: JsonObject(emptyMap())
            val id = obj.string("id")
            val title = obj.string("title")
            if (id.isBlank() && title.isBlank()) return null
            return ResearchPlanItem(
                id = id,
                title = title,
                status = ResearchPlanStatus.fromWire(obj.string("status")),
                successCriteria = pickText(obj["success_criteria"], contract["success_criteria"]),
                evidenceRefs = pickList(obj["evidence_refs"], contract["evidence_refs"]),
                dependsOn = pickList(obj["depends_on"], contract["depends_on"]),
                reason = pickText(obj["reason"], contract["reason"]),
                requiredCapabilities = pickList(
                    contract["required_capabilities"],
                    obj["required_capabilities"]
                ),
                capabilityRefs = pickList(contract["capability_refs"], obj["capability_refs"]),
                remainingUnknowns = pickList(contract["remaining_unknowns"], obj["remaining_unknowns"]),
                nextMinimalExperiment = pickText(
                    contract["next_minimal_experiment"],
                    obj["next_minimal_experiment"]
                ),
                conditions = pickText(contract["conditions"], obj["conditions"]),
                decisionImpact = pickText(contract["decision_impact"], obj["decision_impact"])
            )
        }

        private fun parseStage(raw: JsonElement?): ResearchPlanStage? {
            val obj = raw as? JsonObject ?: return null
            if (obj.isEmpty()) return null
            val reviewObj = (obj["review"] as? JsonObject)?.takeIf { it.isNotEmpty() }
            val review = reviewObj?.let {
                ResearchPlanStageReview(
                    reason = flexibleText(it["reason"]),
                    remainingUnknowns = stringList(it["remaining_unknowns"])
                )
            }
            return ResearchPlanStage(
                id = obj.string("id"),
                goal = flexibleText(obj["goal"]),
                status = obj.string("status"),
                review = review
            )
        }

        private fun parseHistory(raw: JsonElement?): ResearchPlanHistoryEntry? {
            val obj = raw as? JsonObject ?: return null
            if (obj.isEmpty()) return null
            val stage = parseStage(obj["stage"]) ?: return null
            val summaryObj = obj["summary"] as? JsonObject ?: JsonObject(emptyMap())
            val summary = ResearchPlanHistorySummary(
                reason = flexibleText(summaryObj["reason"]),
                proven = stringList(summaryObj["proven"]),
                unknowns = stringList(summaryObj["unknowns"]),
                evidenceRefs = stringList(summaryObj["evidence_refs"])
            )
            val items = (obj["items"] as? JsonArray)?.mapNotNull(::parseItem).orEmpty()
            return ResearchPlanHistoryEntry(
                id = obj.string("id").ifBlank { stage.id },
                stage = stage,
                items = items,
                summary = summary
            )
        }

        private fun pickText(primary: JsonElement?, fallback: JsonElement?): String {
            val primaryText = flexibleText(primary)
            return primaryText.ifBlank { flexibleText(fallback) }
        }

        private fun pickList(primary: JsonElement?, fallback: JsonElement?): List<String> {
            val primaryList = stringList(primary)
            return primaryList.ifEmpty { stringList(fallback) }
        }

        private fun flexibleText(element: JsonElement?): String = when (element) {
            null, is JsonNull -> ""
            is JsonArray -> stringList(element).joinToString("\n")
            is JsonPrimitive -> element.contentOrNull.orEmpty()
            else -> element.toString()
        }

        private fun stringList(element: JsonElement?): List<String> = when (element) {
            null, is JsonNull -> emptyList()
            is JsonArray -> element.mapNotNull { entry ->
                when (entry) {
                    is JsonNull -> null
                    is JsonPrimitive -> entry.contentOrNull?.takeIf { it.isNotBlank() }
                    else -> entry.toString().takeIf { it.isNotBlank() }
                }
            }
            is JsonPrimitive -> element.contentOrNull?.takeIf { it.isNotBlank() }?.let(::listOf).orEmpty()
            else -> emptyList()
        }

        private fun intValue(element: JsonElement): Int? =
            (element as? JsonPrimitive)?.contentOrNull?.toDoubleOrNull()?.toInt()
    }
}
