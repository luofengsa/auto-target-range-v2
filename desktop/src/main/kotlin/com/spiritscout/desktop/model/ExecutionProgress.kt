// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop.model

import java.util.Locale

/**
 * 连续执行会话（CTF / COMPETITION）不推进主控轮次，进度应看“在途任务”数。
 *
 * 口径与 Web 端一致：execution_style 为 continuous，或 mode 为 CTF / COMPETITION，
 * 都视为连续执行；在途任务只统计 pending / dispatched / running。
 * 旁路对话（side session）继承父会话 mode，但不是连续执行，仍按普通会话展示。
 */
object ExecutionProgress {
    private val CONTINUOUS_MODES = setOf("CTF", "COMPETITION")
    private val IN_FLIGHT_STATUSES = setOf("PENDING", "DISPATCHED", "RUNNING")

    fun normalizeExecutionStyle(value: String): String =
        value.trim().lowercase(Locale.ROOT)

    fun normalizeMode(value: String): String =
        value.trim().uppercase(Locale.ROOT)

    fun isContinuous(
        executionStyle: String,
        mode: String,
        isSideSession: Boolean = false
    ): Boolean =
        !isSideSession && (
            normalizeExecutionStyle(executionStyle) == "continuous" ||
                normalizeMode(mode) in CONTINUOUS_MODES
            )

    fun isInFlight(status: String): Boolean =
        status.trim().uppercase(Locale.ROOT) in IN_FLIGHT_STATUSES

    fun inFlightStatusCount(statuses: Iterable<String>): Int =
        statuses.count { isInFlight(it) }

    fun inFlightTaskCount(tasks: Iterable<WorkTask>): Int =
        tasks.count { isInFlight(it.status) }
}
