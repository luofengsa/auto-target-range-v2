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

    @Test
    fun `page header and status pills expose selectable text`() {
        val ui = source("ui/SpiritUi.kt")
        val header = ui.substringAfter("fun PageHeader(").substringBefore("fun SpiritIconButton(")
        val statusPill = ui.substringAfter("fun StatusPill(").substringBefore("fun MetricCard(")

        assertTrue(header.contains("SelectionContainer(modifier = Modifier.weight(1f))"))
        assertTrue(statusPill.contains("SelectionContainer"))
    }

    @Test
    fun `workspace header exposes selectable text while task rows keep navigating on click`() {
        val pages = source("ui/Pages.kt")
        val card = pages
            .substringAfter("private fun SessionCard(")
            .substringBefore("private fun WorkspacePage(")
        val workspaceHeader = pages
            .substringAfter("private fun WorkspacePage(")
            .substringBefore("WorkspaceTabBar(")

        assertTrue(card.contains(".clickable(onClick = onClick)"))
        assertTrue(workspaceHeader.contains("SelectionContainer(modifier = Modifier.weight(1f))"))
    }
}
