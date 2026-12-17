// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ChevronRight
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.moriafly.salt.ui.Icon
import com.moriafly.salt.ui.SaltTheme
import com.moriafly.salt.ui.UnstableSaltUiApi
import com.spiritscout.desktop.model.ResearchPlan
import com.spiritscout.desktop.model.ResearchPlanHistoryEntry
import com.spiritscout.desktop.model.ResearchPlanItem
import com.spiritscout.desktop.model.ResearchPlanStatus

/** 计划明细中的一行：label 为静态 i18n 键，value 为原始内容。 */
data class ResearchPlanDetail(
    val label: String,
    val value: String
)

/** 计划头部计数文案，与上游 `research-plan.js` 的 `data-plan-count` 一致。 */
fun researchPlanCountText(plan: ResearchPlan): String =
    if (plan.total > 0) {
        "${plan.completed}/${plan.total} ${DesktopI18n.translate("事项完成")}"
    } else {
        DesktopI18n.translate("无进行中的阶段")
    }

/** 状态标签（返回 i18n 键，由界面翻译；未知状态回退到“待执行”）。 */
fun researchPlanStatusLabel(status: ResearchPlanStatus): String = when (status) {
    ResearchPlanStatus.PENDING -> "待执行"
    ResearchPlanStatus.RUNNING -> "进行中"
    ResearchPlanStatus.DONE -> "已完成"
    ResearchPlanStatus.BLOCKED -> "受阻"
    ResearchPlanStatus.WITHDRAWN -> "已撤回"
    ResearchPlanStatus.NEEDS_REVIEW -> "待复核"
    ResearchPlanStatus.UNKNOWN -> "待执行"
}

/** 状态符号，与上游 `research-plan.js` 的 `symbols` 一致；未知状态回退到空心圆。 */
fun researchPlanStatusSymbol(status: ResearchPlanStatus): String = when (status) {
    ResearchPlanStatus.PENDING -> "○"
    ResearchPlanStatus.RUNNING -> "→"
    ResearchPlanStatus.DONE -> "✓"
    ResearchPlanStatus.BLOCKED -> "!"
    ResearchPlanStatus.WITHDRAWN -> "−"
    ResearchPlanStatus.NEEDS_REVIEW -> "?"
    ResearchPlanStatus.UNKNOWN -> "○"
}

/**
 * 单个事项展开后的明细，按上游渲染顺序排列：
 * 完成判据、所需能力、能力依据、完成依据、待解决问题、当前验证、适用条件、影响的决策、
 * 依赖阶段（解析为标题，未解析时回退 id）、调整原因。空值不生成条目。
 */
fun researchPlanItemDetails(
    item: ResearchPlanItem,
    allItems: List<ResearchPlanItem>
): List<ResearchPlanDetail> {
    val titleById = allItems.associate { it.id to it.title }
    return buildList {
        fun add(label: String, value: String) {
            if (value.isNotBlank()) add(ResearchPlanDetail(label, value))
        }
        add("完成判据", item.successCriteria)
        add("所需能力", item.requiredCapabilities.joinToString("\n"))
        add("能力依据", item.capabilityRefs.joinToString("\n"))
        add("完成依据", item.evidenceRefs.joinToString("\n"))
        add("待解决问题", item.remainingUnknowns.joinToString("\n"))
        add("当前验证", item.nextMinimalExperiment)
        add("适用条件", item.conditions)
        add("影响的决策", item.decisionImpact)
        if (item.dependsOn.isNotEmpty()) {
            add(
                "依赖阶段",
                item.dependsOn.joinToString("\n") { dependencyId ->
                    titleById[dependencyId]?.takeIf { it.isNotBlank() } ?: dependencyId
                }
            )
        }
        add("调整原因", item.reason)
    }
}

/**
 * 当前生效阶段的展示文本：每个阶段为 goal，若带 review 则追加换行后的复核原因与
 * 以全角分号连接的待解决问题；多个阶段之间以 " · " 连接（与上游一致）。
 */
fun researchPlanStageText(plan: ResearchPlan): String =
    plan.stages.joinToString(" · ") { stage ->
        val review = stage.review
        if (review == null) {
            stage.goal
        } else {
            "${stage.goal}\n${review.reason}\n${review.remainingUnknowns.joinToString("；")}"
        }
    }

/** 历史阶段折叠行标题：`目标 · 状态`（状态文案与上游映射一致）。 */
fun researchPlanHistoryTitle(entry: ResearchPlanHistoryEntry): String {
    val statusLabel = when (entry.stage.status) {
        "completed" -> "已完成"
        "blocked" -> "受阻"
        "paused" -> "计划已暂停"
        else -> "已撤回"
    }
    return "${entry.stage.goal} · ${DesktopI18n.translate(statusLabel)}"
}

/** 历史阶段结论摘要：阶段结论、已证实条件、待解决问题、完成依据（空值不生成条目）。 */
fun researchPlanHistoryDetails(entry: ResearchPlanHistoryEntry): List<ResearchPlanDetail> {
    val summary = entry.summary
    return buildList {
        if (summary.reason.isNotBlank()) add(ResearchPlanDetail("阶段结论", summary.reason))
        if (summary.proven.isNotEmpty()) {
            add(ResearchPlanDetail("已证实条件", summary.proven.joinToString("\n")))
        }
        if (summary.unknowns.isNotEmpty()) {
            add(ResearchPlanDetail("待解决问题", summary.unknowns.joinToString("\n")))
        }
        if (summary.evidenceRefs.isNotEmpty()) {
            add(ResearchPlanDetail("完成依据", summary.evidenceRefs.joinToString("\n")))
        }
    }
}

/**
 * 工作区对话流上方的原生“当前计划”折叠区。
 *
 * 每个会话首次收到 `source == "executor"` 的非空计划时自动展开一次；用户手动折叠后，
 * 后续轮询刷新（同一会话）不会再次强制展开，与上游脚本的 `opened` 语义一致。
 */
@OptIn(UnstableSaltUiApi::class)
@Composable
fun ResearchPlanSection(
    plan: ResearchPlan,
    sessionId: String,
    modifier: Modifier = Modifier
) {
    if (!plan.hasContent) return
    var expanded by remember(sessionId) { mutableStateOf(false) }
    var autoExpanded by remember(sessionId) { mutableStateOf(false) }
    var historyExpanded by remember(sessionId) { mutableStateOf(false) }
    val bodyScroll = key(sessionId) { rememberScrollState() }
    LaunchedEffect(sessionId, plan.source, plan.hasContent) {
        if (plan.hasContent && plan.source == "executor" && !autoExpanded) {
            autoExpanded = true
            expanded = true
        }
    }
    val shape = RoundedCornerShape(10.dp)
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(SaltTheme.colors.background.copy(alpha = 0.6f))
            .border(1.dp, SaltTheme.colors.stroke, shape)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable { expanded = !expanded }
                .padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Icon(
                Icons.Outlined.ChevronRight,
                contentDescription = null,
                modifier = Modifier.size(16.dp).rotate(if (expanded) 90f else 0f),
                tint = SaltTheme.colors.subText
            )
            LocalizedText("当前计划", fontWeight = FontWeight.SemiBold, fontSize = 13.sp)
            LocalizedText(
                plan.runningItem?.title.orEmpty(),
                modifier = Modifier.weight(1f),
                style = SaltTheme.textStyles.sub,
                color = SaltTheme.colors.subText,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            LocalizedText(
                researchPlanCountText(plan),
                style = SaltTheme.textStyles.sub,
                color = SaltTheme.colors.subText,
                maxLines = 1
            )
        }
        if (expanded) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 360.dp)
                    .verticalScroll(bodyScroll)
                    .padding(start = 12.dp, end = 12.dp, bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                val stageText = researchPlanStageText(plan)
                if (stageText.isNotBlank()) {
                    LocalizedText(
                        stageText,
                        style = SaltTheme.textStyles.sub,
                        color = SaltTheme.colors.subText,
                        fontSize = 12.sp,
                        lineHeight = 18.sp
                    )
                }
                plan.items.forEach { item ->
                    ResearchPlanItemRow(item, plan.items, sessionId)
                }
                if (plan.history.isNotEmpty()) {
                    PlanHistorySection(
                        history = plan.history,
                        expanded = historyExpanded,
                        onToggle = { historyExpanded = !historyExpanded },
                        sessionId = sessionId
                    )
                }
            }
        }
    }
}

@OptIn(UnstableSaltUiApi::class)
@Composable
private fun researchPlanStatusColor(status: ResearchPlanStatus): Color = when (status) {
    ResearchPlanStatus.RUNNING -> SaltTheme.colors.highlight
    ResearchPlanStatus.DONE -> SaltTheme.colors.success
    ResearchPlanStatus.BLOCKED, ResearchPlanStatus.NEEDS_REVIEW -> SaltTheme.colors.warning
    else -> SaltTheme.colors.subText
}

@OptIn(UnstableSaltUiApi::class)
@Composable
private fun ResearchPlanItemRow(
    item: ResearchPlanItem,
    allItems: List<ResearchPlanItem>,
    sessionId: String
) {
    var detailsExpanded by remember(sessionId, item.id) { mutableStateOf(false) }
    val withdrawn = item.status == ResearchPlanStatus.WITHDRAWN
    Column(Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(6.dp))
                .clickable { detailsExpanded = !detailsExpanded }
                .padding(horizontal = 2.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            LocalizedText(
                researchPlanStatusSymbol(item.status),
                modifier = Modifier.width(14.dp),
                color = researchPlanStatusColor(item.status),
                fontWeight = FontWeight.SemiBold,
                fontSize = 13.sp
            )
            LocalizedText(
                item.title,
                modifier = Modifier.weight(1f),
                style = SaltTheme.textStyles.sub,
                color = if (withdrawn) SaltTheme.colors.subText else SaltTheme.colors.text,
                fontWeight = FontWeight.Medium,
                fontSize = 13.sp,
                lineHeight = 19.sp
            )
            LocalizedText(
                researchPlanStatusLabel(item.status),
                style = SaltTheme.textStyles.sub,
                color = SaltTheme.colors.subText,
                fontSize = 11.sp
            )
        }
        if (detailsExpanded) {
            val details = researchPlanItemDetails(item, allItems)
            val needsReview = item.status == ResearchPlanStatus.NEEDS_REVIEW
            if (details.isNotEmpty() || needsReview) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 22.dp, end = 2.dp, top = 2.dp, bottom = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(7.dp)
                ) {
                    details.forEach { detail -> ResearchPlanDetailBlock(detail) }
                    if (needsReview) {
                        LocalizedText(
                            "依据或上游条件发生变化，等待复核；不代表原结论已被推翻。",
                            fontSize = 12.sp,
                            lineHeight = 18.sp,
                            color = SaltTheme.colors.warning
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ResearchPlanDetailBlock(detail: ResearchPlanDetail) {
    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(2.dp)
    ) {
        LocalizedText(
            detail.label,
            style = SaltTheme.textStyles.sub,
            color = SaltTheme.colors.subText,
            fontWeight = FontWeight.Medium,
            fontSize = 11.sp
        )
        LocalizedText(
            detail.value,
            style = SaltTheme.textStyles.sub,
            color = SaltTheme.colors.text,
            fontSize = 12.sp,
            lineHeight = 18.sp
        )
    }
}

@OptIn(UnstableSaltUiApi::class)
@Composable
private fun PlanHistorySection(
    history: List<ResearchPlanHistoryEntry>,
    expanded: Boolean,
    onToggle: () -> Unit,
    sessionId: String
) {
    Column(Modifier.fillMaxWidth().padding(top = 4.dp)) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(6.dp))
                .clickable(onClick = onToggle)
                .padding(horizontal = 2.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Icon(
                Icons.Outlined.ChevronRight,
                contentDescription = null,
                modifier = Modifier.size(14.dp).rotate(if (expanded) 90f else 0f),
                tint = SaltTheme.colors.subText
            )
            LocalizedText(
                "历史阶段",
                style = SaltTheme.textStyles.sub,
                color = SaltTheme.colors.subText,
                fontWeight = FontWeight.Medium,
                fontSize = 12.sp
            )
        }
        if (expanded) {
            Column(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                history.forEach { entry -> PlanHistoryEntryRow(entry, sessionId) }
            }
        }
    }
}

@OptIn(UnstableSaltUiApi::class)
@Composable
private fun PlanHistoryEntryRow(entry: ResearchPlanHistoryEntry, sessionId: String) {
    var expanded by remember(sessionId, entry.id) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(6.dp))
                .clickable { expanded = !expanded }
                .padding(horizontal = 2.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Icon(
                Icons.Outlined.ChevronRight,
                contentDescription = null,
                modifier = Modifier.size(13.dp).rotate(if (expanded) 90f else 0f),
                tint = SaltTheme.colors.subText
            )
            LocalizedText(
                researchPlanHistoryTitle(entry),
                style = SaltTheme.textStyles.sub,
                color = SaltTheme.colors.subText,
                fontSize = 12.sp,
                lineHeight = 18.sp
            )
        }
        if (expanded) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 19.dp, end = 2.dp, bottom = 8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                entry.items.forEach { item ->
                    Column(
                        modifier = Modifier.fillMaxWidth(),
                        verticalArrangement = Arrangement.spacedBy(1.dp)
                    ) {
                        LocalizedText(
                            "${researchPlanStatusSymbol(item.status)} ${item.title}",
                            style = SaltTheme.textStyles.sub,
                            color = SaltTheme.colors.text,
                            fontSize = 12.sp,
                            lineHeight = 18.sp
                        )
                        if (item.successCriteria.isNotBlank()) {
                            LocalizedText(
                                item.successCriteria,
                                style = SaltTheme.textStyles.sub,
                                color = SaltTheme.colors.subText,
                                fontSize = 12.sp,
                                lineHeight = 18.sp
                            )
                        }
                        if (item.reason.isNotBlank()) {
                            LocalizedText(
                                item.reason,
                                style = SaltTheme.textStyles.sub,
                                color = SaltTheme.colors.subText,
                                fontSize = 12.sp,
                                lineHeight = 18.sp
                            )
                        }
                    }
                }
                researchPlanHistoryDetails(entry).forEach { detail ->
                    ResearchPlanDetailBlock(detail)
                }
            }
        }
    }
}
