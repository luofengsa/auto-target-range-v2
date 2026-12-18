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

    @Test
    fun `conversation timeline bubbles expose selectable title and body`() {
        val pages = source("ui/Pages.kt")
        val bubble = pages
            .substringAfter("private fun TimelineBubble(")
            .substringBefore("private fun WorkspaceSidebar(")
        val selection = bubble.indexOf("SelectionContainer(")

        assertTrue(selection >= 0)
        assertTrue(selection < bubble.indexOf("LocalizedText(item.title"))
        assertTrue(selection < bubble.indexOf("LocalizedText(item.body"))
    }

    @Test
    fun `periodic workspace refresh does not toggle visible syncing labels`() {
        val pages = source("ui/Pages.kt")
        val controller = source("AppController.kt")
        val conversation = pages
            .substringAfter("private fun ConversationCard(")
            .substringBefore("private fun ColumnScope.SideChatBody(")
        val dataCard = pages
            .substringAfter("private fun WorkspaceDataCard(")
            .substringBefore("private fun WorkspaceReport(")

        assertFalse(conversation.contains("同步中…"))
        assertFalse(dataCard.contains("if (controller.workspaceTabLoading) {"))
        assertFalse(pages.contains("controller.workspaceLoading"))
        assertFalse(controller.contains("var workspaceLoading "))
    }
}
