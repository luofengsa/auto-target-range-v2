// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import java.io.File
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class DesktopWindowRegressionTest {
    private fun source(relativePath: String): String =
        File("src/main/kotlin/com/spiritscout/desktop/$relativePath").readText()

    @Test
    fun `window paints the theme backdrop so light caption controls stay visible`() {
        val main = source("Main.kt")

        assertTrue(main.contains("backgroundType = SaltWindowBackgroundType.None"))
        assertFalse(main.contains("SaltWindowBackgroundType.Mica.isSupported"))
        assertTrue(main.contains("captionButtonIsDarkTheme = controller.darkTheme"))
    }

    @Test
    fun `settings page makes the main column scrollable`() {
        val settings = source("ui/Pages.kt")
            .substringAfter("private fun SettingsPage(controller: AppController)")
            .substringBefore("private fun DetailLine")

        assertTrue(
            Regex(
                """Column\(\s*Modifier\.weight\(1f\)\.verticalScroll\(rememberScrollState\(\)\),"""
            ).containsMatchIn(settings)
        )
    }
}
