// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import com.spiritscout.desktop.model.double
import com.spiritscout.desktop.model.string
import kotlinx.serialization.json.JsonObject

/** Pure notification decisions shared by the desktop polling loop and its tests. */
internal object NotificationPolicy {
    const val POLL_INTERVAL_MS = 5_000L
    const val MAX_TRAY_ALERTS = 3
    const val MAX_REMEMBERED = 400

    // Upstream console notifications always surface these outcomes, even for the
    // session currently visible in the foreground. Other new items stay quiet
    // while the user is already looking at their session.
    private val OUTCOME_TYPES = setOf("flag_found", "vulnerability_confirmed")

    fun timestamp(item: JsonObject): Double = item.double("ts")

    fun id(item: JsonObject): String = item.string("id")

    fun isOutcome(type: String): Boolean = type.trim() in OUTCOME_TYPES

    fun unreadCount(items: List<JsonObject>, readAt: Double): Int =
        items.count { timestamp(it) > readAt }

    /**
     * Notifications that arrived after the last read marker and have never been
     * remembered by the tray. Read state and the remembered-ID list are kept
     * separate, as in the existing desktop preferences.
     */
    fun unseenUnread(items: List<JsonObject>, readAt: Double, remembered: Set<String>): List<JsonObject> =
        items.filter { item ->
            val id = id(item)
            id.isNotBlank() && timestamp(item) > readAt && id !in remembered
        }

    fun shouldAlert(item: JsonObject, enabled: Boolean, visibleAndCurrent: Boolean): Boolean {
        if (!enabled) return false
        return isOutcome(item.string("type")) || !visibleAndCurrent
    }

    /**
     * Delivers at most three alerts per poll. The default predicate reflects the
     * desktop window: it has no per-session visibility gate, so every unread
     * item is alertable. Callers with such a gate can still rely on the outcome
     * exception implemented by [shouldAlert].
     */
    fun trayAlerts(
        unseen: List<JsonObject>,
        enabled: Boolean,
        visibleAndCurrent: (JsonObject) -> Boolean = { false }
    ): List<JsonObject> = unseen
        .filter { shouldAlert(it, enabled, visibleAndCurrent(it)) }
        .take(MAX_TRAY_ALERTS)

    /**
     * Fresh items are remembered even when a notification is suppressed by the
     * preference or by the foreground gate, mirroring upstream's seen set.
     */
    fun remember(
        remembered: Collection<String>,
        fresh: Collection<String>,
        limit: Int = MAX_REMEMBERED
    ): List<String> = (remembered.asSequence() + fresh.asSequence())
        .filter(String::isNotBlank)
        .distinct()
        .toList()
        .takeLast(limit.coerceAtLeast(0))
}
