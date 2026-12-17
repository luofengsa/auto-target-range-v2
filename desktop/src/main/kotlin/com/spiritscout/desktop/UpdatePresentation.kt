// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import com.spiritscout.desktop.model.string
import com.spiritscout.desktop.ui.DesktopI18n
import kotlinx.serialization.json.JsonObject

/** Pure update-center text formatting, kept outside Compose for direct testing. */
internal object UpdatePresentation {
    /**
     * Mirrors the upstream release-notes header: tag, localized source and
     * localized warning are joined with " · "; absent parts are omitted. Without
     * a release object the section keeps its plain "更新日志" title.
     */
    fun changelogHeading(
        release: JsonObject?,
        translate: (String) -> String = DesktopI18n::translate
    ): String {
        if (release == null) return translate("更新日志")
        return listOf(
            release.string("tag").trim(),
            release.string("changelog_source").trim().let { if (it.isEmpty()) "" else translate(it) },
            release.string("changelog_warning").trim().let { if (it.isEmpty()) "" else translate(it) }
        ).filter(String::isNotBlank).joinToString(" · ")
    }
}
