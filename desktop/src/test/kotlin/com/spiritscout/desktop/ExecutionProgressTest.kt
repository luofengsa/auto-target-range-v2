// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import com.spiritscout.desktop.model.ExecutionProgress
import com.spiritscout.desktop.model.SessionItem
import com.spiritscout.desktop.model.WorkTask
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class ExecutionProgressTest {
    private fun task(status: String) = WorkTask(
        id = "task-$status",
        title = "任务",
        agent = "worker",
        status = status,
        summary = "",
        routesDone = 0,
        routesTotal = 0
    )

    @Test
    fun `execution_style is parsed lowercase with a safe default`() {
        val continuous = SessionItem.fromJson(
            Json.parseToJsonElement(
                """{"session_id":"s1","mode":"src","execution_style":" Continuous "}"""
            )
        )
        assertEquals("continuous", continuous.executionStyle)
        assertTrue(continuous.isContinuous)

        val missing = SessionItem.fromJson(
            Json.parseToJsonElement("""{"session_id":"s2","mode":"src"}""")
        )
        assertEquals("", missing.executionStyle)
        assertFalse(missing.isContinuous)

        val nullValue = SessionItem.fromJson(
            Json.parseToJsonElement("""{"session_id":"s3","mode":"src","execution_style":null}""")
        )
        assertEquals("", nullValue.executionStyle)
        assertFalse(nullValue.isContinuous)

        val nonString = SessionItem.fromJson(
            Json.parseToJsonElement("""{"session_id":"s4","mode":"src","execution_style":123}""")
        )
        assertEquals("123", nonString.executionStyle)
        assertFalse(nonString.isContinuous)
    }

    @Test
    fun `mode is normalized before classification`() {
        val ctf = SessionItem.fromJson(
            Json.parseToJsonElement("""{"session_id":"c1","mode":" ctf ","rounds":0}""")
        )
        assertEquals("CTF", ctf.mode)
        assertTrue(ctf.isContinuous)

        val competition = SessionItem.fromJson(
            Json.parseToJsonElement("""{"session_id":"c2","mode":"competition","rounds":0}""")
        )
        assertEquals("COMPETITION", competition.mode)
        assertTrue(competition.isContinuous)

        val src = SessionItem.fromJson(
            Json.parseToJsonElement("""{"session_id":"c3","mode":"src","rounds":2}""")
        )
        assertEquals("SRC", src.mode)
        assertFalse(src.isContinuous)
        assertEquals(2L, src.rounds)
    }

    @Test
    fun `continuous classification matches the web rules`() {
        assertTrue(ExecutionProgress.isContinuous("continuous", "src"))
        assertTrue(ExecutionProgress.isContinuous(" CONTINUOUS ", "SRC"))
        assertTrue(ExecutionProgress.isContinuous("rounds", "ctf"))
        assertTrue(ExecutionProgress.isContinuous("", "Competition"))
        assertTrue(ExecutionProgress.isContinuous("rounds", " competition "))

        assertFalse(ExecutionProgress.isContinuous("", "src"))
        assertFalse(ExecutionProgress.isContinuous("rounds", "src"))
        assertFalse(ExecutionProgress.isContinuous("", ""))
        assertFalse(ExecutionProgress.isContinuous("continuous-ish", "src"))
    }

    @Test
    fun `side sessions never count as continuous execution`() {
        val side = SessionItem.fromJson(
            Json.parseToJsonElement(
                """
                {
                  "session_id": "side-1",
                  "mode": "ctf",
                  "execution_style": "continuous",
                  "side_session": {"parent_session_id": "parent-1", "agent": "web-pentester"}
                }
                """.trimIndent()
            )
        )
        assertTrue(side.isSideSession)
        assertFalse(side.isContinuous)
        assertFalse(ExecutionProgress.isContinuous("continuous", "ctf", isSideSession = true))
        assertFalse(ExecutionProgress.isContinuous("rounds", "competition", isSideSession = true))
    }

    @Test
    fun `in-flight counts cover pending dispatched and running only`() {
        val statuses = listOf(
            "pending", "dispatched", "running",
            "done", "completed", "failed", "cancelled", "blocked", "",
            "PENDING", " Running ", "Dispatched"
        )
        assertEquals(6, ExecutionProgress.inFlightStatusCount(statuses))
        assertEquals(0, ExecutionProgress.inFlightStatusCount(emptyList()))

        val tasks = listOf(
            task("pending"), task("dispatched"), task("running"),
            task("done"), task("completed"), task("failed"), task("cancelled"), task("")
        )
        assertEquals(3, ExecutionProgress.inFlightTaskCount(tasks))
        assertEquals(0, ExecutionProgress.inFlightTaskCount(emptyList()))

        assertTrue(ExecutionProgress.isInFlight("pending"))
        assertTrue(ExecutionProgress.isInFlight(" RUNNING "))
        assertFalse(ExecutionProgress.isInFlight("done"))
        assertFalse(ExecutionProgress.isInFlight(""))
    }
}
