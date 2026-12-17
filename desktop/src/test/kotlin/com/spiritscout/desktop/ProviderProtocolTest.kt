// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop

import com.spiritscout.desktop.state.ProviderProtocols
import com.spiritscout.desktop.state.providerSavePayload
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class ProviderProtocolTest {
    private fun JsonObject.text(key: String): String? =
        (this[key] as? JsonPrimitive)?.takeIf { it.isString }?.content

    @Test
    fun `dialog offers three web protocols without ollama`() {
        assertEquals(
            listOf("openai_compatible", "responses", "anthropic_compatible"),
            ProviderProtocols.options.map { it.value }
        )
        assertEquals(
            listOf("OpenAI Chat Completions", "OpenAI Responses", "Anthropic Messages"),
            ProviderProtocols.options.map { it.label }
        )
        assertTrue(ProviderProtocols.options.none { it.value == "ollama" || it.label.contains("Ollama") })
    }

    @Test
    fun `edit protocol follows stored api_format and falls back to legacy provider`() {
        assertEquals("responses", ProviderProtocols.forEdit("openai_compatible", "responses"))
        assertEquals("anthropic_compatible", ProviderProtocols.forEdit("openai_compatible", "anthropic_messages"))
        assertEquals("openai_compatible", ProviderProtocols.forEdit("anthropic_compatible", "chat_completions"))
        assertEquals("openai_compatible", ProviderProtocols.forEdit("openai_compatible", "chat_completions"))

        // auto / 缺省 / 未知格式按 provider 回退，与 Web providerProtocol 一致。
        assertEquals("openai_compatible", ProviderProtocols.forEdit("openai_compatible", "auto"))
        assertEquals("anthropic_compatible", ProviderProtocols.forEdit("anthropic_compatible", "auto"))
        assertEquals("anthropic_compatible", ProviderProtocols.forEdit("anthropic_compatible", ""))
        assertEquals("openai_compatible", ProviderProtocols.forEdit("openai_compatible", ""))
        assertEquals("openai_compatible", ProviderProtocols.forEdit("openai_compatible", "future_format"))
        assertEquals("openai_compatible", ProviderProtocols.forEdit("ollama", "auto"))
        assertEquals("openai_compatible", ProviderProtocols.forEdit("ollama", ""))
        assertEquals("openai_compatible", ProviderProtocols.forEdit("mock", "auto"))
    }

    @Test
    fun `protocol keys map to web provider and api_format pairs`() {
        assertEquals("openai_compatible", ProviderProtocols.providerFor("openai_compatible"))
        assertEquals("chat_completions", ProviderProtocols.apiFormatFor("openai_compatible"))

        assertEquals("openai_compatible", ProviderProtocols.providerFor("responses"))
        assertEquals("responses", ProviderProtocols.apiFormatFor("responses"))

        assertEquals("anthropic_compatible", ProviderProtocols.providerFor("anthropic_compatible"))
        assertEquals("anthropic_messages", ProviderProtocols.apiFormatFor("anthropic_compatible"))
    }

    @Test
    fun `displayed protocol reflects stored api_format`() {
        assertEquals("OpenAI Responses", ProviderProtocols.label("openai_compatible", "responses"))
        assertEquals("OpenAI Chat Completions", ProviderProtocols.label("openai_compatible", "chat_completions"))
        assertEquals("Anthropic Messages", ProviderProtocols.label("anthropic_compatible", "anthropic_messages"))
        // 显式 api_format 优先于 provider。
        assertEquals("Anthropic Messages", ProviderProtocols.label("openai_compatible", "anthropic_messages"))
        assertEquals("OpenAI Responses", ProviderProtocols.label("anthropic_compatible", "responses"))

        assertEquals("OpenAI Chat Completions", ProviderProtocols.label("openai_compatible", "auto"))
        assertEquals("Anthropic Messages", ProviderProtocols.label("anthropic_compatible", "auto"))
        assertEquals("OpenAI Chat Completions", ProviderProtocols.label("openai_compatible", ""))

        // 历史只读供应商保留原有标签。
        assertEquals("Ollama 原生", ProviderProtocols.label("ollama", "auto"))
        assertEquals("Ollama 原生", ProviderProtocols.label("ollama", ""))
        assertEquals("离线演练", ProviderProtocols.label("mock", "auto"))
        assertEquals("custom-provider", ProviderProtocols.label("custom-provider", "auto"))
        assertEquals("协议未记录", ProviderProtocols.label("", ""))
    }

    @Test
    fun `create payload maps protocol and includes key only when supplied`() {
        val expected = buildJsonObject {
            put("name", "work")
            put("provider", "openai_compatible")
            put("api_format", "responses")
            put("base_url", "https://api.example.com/v1")
            put("api_key", "")
            put("api_key_value", "sk-new")
        }
        val payload = providerSavePayload(
            name = " work ",
            protocol = "responses",
            baseUrl = " https://api.example.com/v1 ",
            apiKey = " sk-new "
        )
        assertEquals(expected, payload)
        assertFalse(payload.containsKey("billing_scheme"))
        assertFalse(payload.containsKey("auth_method"))
    }

    @Test
    fun `create payload for anthropic omits api_key_value when key is blank`() {
        val payload = providerSavePayload(
            name = "claude",
            protocol = "anthropic_compatible",
            baseUrl = "https://api.anthropic.com",
            apiKey = "   "
        )
        assertEquals("anthropic_compatible", payload.text("provider"))
        assertEquals("anthropic_messages", payload.text("api_format"))
        assertEquals("", payload.text("api_key"))
        assertFalse(payload.containsKey("api_key_value"))
    }

    @Test
    fun `edit payload preserves non-secret fields and never re-sends secrets`() {
        val existingRawJson = """
            {
              "name": "old-name",
              "provider": "openai_compatible",
              "base_url": "https://old.example/v1",
              "api_format": "auto",
              "billing_scheme": "glm_api",
              "billing_plan": "pro",
              "auth_method": "api_key",
              "quota_query": "glm_plan",
              "key_configured": true,
              "key_source": "vault",
              "quota_credentials_configured": true,
              "api_key": "leaked-old-key",
              "api_key_value": "leaked-old-key",
              "unknown_field": "ignored"
            }
        """.trimIndent()
        val payload = providerSavePayload(
            name = "new-name",
            protocol = "responses",
            baseUrl = "https://new.example/v1",
            apiKey = "",
            existingRawJson = existingRawJson
        )

        assertEquals("new-name", payload.text("name"))
        assertEquals("openai_compatible", payload.text("provider"))
        assertEquals("responses", payload.text("api_format"))
        assertEquals("https://new.example/v1", payload.text("base_url"))
        assertEquals("", payload.text("api_key"))
        // 留空密钥时不带 api_key_value，后端保留 Vault 里的既有密钥。
        assertFalse(payload.containsKey("api_key_value"))

        assertEquals("glm_api", payload.text("billing_scheme"))
        assertEquals("pro", payload.text("billing_plan"))
        assertEquals("api_key", payload.text("auth_method"))
        assertEquals("glm_plan", payload.text("quota_query"))

        // 私有/派生字段不随请求回传。
        assertFalse(payload.containsKey("key_configured"))
        assertFalse(payload.containsKey("key_source"))
        assertFalse(payload.containsKey("quota_credentials_configured"))
        assertFalse(payload.containsKey("unknown_field"))
        assertEquals(
            setOf(
                "name", "provider", "api_format", "base_url", "api_key",
                "billing_scheme", "billing_plan", "auth_method", "quota_query"
            ),
            payload.keys
        )
    }

    @Test
    fun `edit payload sends new key explicitly and keeps kimi oauth auth method`() {
        val existingRawJson = """
            {
              "name": "kimi",
              "provider": "openai_compatible",
              "base_url": "https://api.kimi.com/coding/v1",
              "api_format": "auto",
              "billing_scheme": "kimi_token_plan",
              "billing_plan": "",
              "auth_method": "kimi_oauth",
              "quota_query": "kimi_plan",
              "key_configured": true,
              "key_source": "vault"
            }
        """.trimIndent()
        val payload = providerSavePayload(
            name = "kimi",
            protocol = ProviderProtocols.forEdit("openai_compatible", "auto"),
            baseUrl = "https://api.kimi.com/coding/v1",
            apiKey = " sk-rotated ",
            existingRawJson = existingRawJson
        )

        assertEquals("openai_compatible", payload.text("provider"))
        // kimi_oauth 校验只接受 auto/chat_completions，编辑保存后仍合法。
        assertEquals("chat_completions", payload.text("api_format"))
        assertEquals("kimi_oauth", payload.text("auth_method"))
        assertEquals("kimi_token_plan", payload.text("billing_scheme"))
        assertEquals("kimi_plan", payload.text("quota_query"))
        assertEquals("", payload.text("billing_plan"))
        assertEquals("sk-rotated", payload.text("api_key_value"))
    }

    @Test
    fun `malformed or missing existing provider json falls back to plain payload`() {
        val expected = buildJsonObject {
            put("name", "work")
            put("provider", "openai_compatible")
            put("api_format", "chat_completions")
            put("base_url", "https://api.example.com/v1")
            put("api_key", "")
        }
        assertEquals(
            expected,
            providerSavePayload("work", "openai_compatible", "https://api.example.com/v1", "", null)
        )
        assertEquals(
            expected,
            providerSavePayload("work", "openai_compatible", "https://api.example.com/v1", "", "{not json")
        )
        assertEquals(
            expected,
            providerSavePayload("work", "openai_compatible", "https://api.example.com/v1", "", "[]")
        )
    }
}
