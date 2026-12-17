// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

package com.spiritscout.desktop.state

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * 供应商协议映射：桌面编辑器与列表使用三种可编辑协议键，保存时拆成后端的
 * `provider` + `api_format` 两个字段。规则与上游 Web 的 `providerProtocol` /
 * 「保存供应商」保持一致：
 *
 * - OpenAI Chat Completions：provider=openai_compatible, api_format=chat_completions
 * - OpenAI Responses：provider=openai_compatible, api_format=responses
 * - Anthropic Messages：provider=anthropic_compatible, api_format=anthropic_messages
 *
 * 读取旧数据时先看显式 api_format，缺省或 auto 再按 provider 回退；Ollama 不再
 * 作为可编辑协议提供，但历史只读供应商仍显示原有标签。
 */
object ProviderProtocols {
    /** 编辑器中三个协议按钮的键（沿用 Web `#p-type` 的取值）。 */
    const val EDIT_OPENAI_CHAT = "openai_compatible"
    const val EDIT_OPENAI_RESPONSES = "responses"
    const val EDIT_ANTHROPIC_MESSAGES = "anthropic_compatible"

    /** 后端 ProviderEntry.api_format 的规范取值。 */
    const val FORMAT_CHAT_COMPLETIONS = "chat_completions"
    const val FORMAT_RESPONSES = "responses"
    const val FORMAT_ANTHROPIC_MESSAGES = "anthropic_messages"

    data class Option(val value: String, val label: String)

    /** 协议选择器顺序与上游 select 一致；不提供 Ollama 选项。 */
    val options: List<Option> = listOf(
        Option(EDIT_OPENAI_CHAT, "OpenAI Chat Completions"),
        Option(EDIT_OPENAI_RESPONSES, "OpenAI Responses"),
        Option(EDIT_ANTHROPIC_MESSAGES, "Anthropic Messages")
    )

    /**
     * 由已保存的 provider/api_format 推导编辑时应选中的协议。
     * 缺省、auto 或未知 api_format 均按 provider 回退，行为同 Web providerProtocol。
     */
    fun forEdit(provider: String, apiFormat: String): String = when (apiFormat) {
        FORMAT_RESPONSES -> EDIT_OPENAI_RESPONSES
        FORMAT_ANTHROPIC_MESSAGES -> EDIT_ANTHROPIC_MESSAGES
        FORMAT_CHAT_COMPLETIONS -> EDIT_OPENAI_CHAT
        else -> if (provider == EDIT_ANTHROPIC_MESSAGES) EDIT_ANTHROPIC_MESSAGES else EDIT_OPENAI_CHAT
    }

    /** 保存时提交的 provider；Responses 与 Chat Completions 共用 openai_compatible。 */
    fun providerFor(protocol: String): String = when (protocol) {
        EDIT_ANTHROPIC_MESSAGES -> EDIT_ANTHROPIC_MESSAGES
        else -> EDIT_OPENAI_CHAT
    }

    /** 保存时提交的 api_format；未知协议按 OpenAI Chat Completions 处理。 */
    fun apiFormatFor(protocol: String): String = when (protocol) {
        EDIT_OPENAI_RESPONSES -> FORMAT_RESPONSES
        EDIT_ANTHROPIC_MESSAGES -> FORMAT_ANTHROPIC_MESSAGES
        else -> FORMAT_CHAT_COMPLETIONS
    }

    /**
     * 供应商列表展示的协议名。显式 api_format（尤其 responses）必须反映到展示；
     * 历史 ollama/mock 与未知只读 provider 保留原有标签。
     */
    fun label(provider: String, apiFormat: String): String {
        if (apiFormat.isBlank() || apiFormat == "auto") {
            when (provider) {
                "ollama" -> return "Ollama 原生"
                "mock" -> return "离线演练"
                "openai_compatible", "anthropic_compatible" -> Unit
                else -> return provider.ifBlank { "协议未记录" }
            }
        }
        return when (forEdit(provider, apiFormat)) {
            EDIT_OPENAI_RESPONSES -> "OpenAI Responses"
            EDIT_ANTHROPIC_MESSAGES -> "Anthropic Messages"
            else -> "OpenAI Chat Completions"
        }
    }
}

/**
 * 供应商编辑表单不暴露、但必须在保存时原样带回后端的公开字段。
 * 后端 PUT 会按 ProviderEntry 默认值重写缺省字段，漏传会清掉 Web 端设置过的
 * 计费方案、认证方式、额度查询策略等；私有/派生字段（密钥、key_source 等）不在此列。
 */
private val PRESERVED_PROVIDER_FIELDS = listOf(
    "billing_scheme",
    "billing_plan",
    "auth_method",
    "quota_query"
)

/**
 * 构造 POST/PUT `/api/providers` 的请求体。
 *
 * - `protocol` 是编辑器的三个协议键之一，映射为后端 `provider` + `api_format`。
 * - `existingRawJson` 是编辑前 GET `/api/providers` 返回的原始条目；提供时保留
 *   [PRESERVED_PROVIDER_FIELDS] 中的非密字段，避免桌面编辑重置其他字段。
 * - 密钥行为保持不变：仅当本次输入了新密钥才带 `api_key_value`；留空则不带，
 *   后端按“未提供”处理并保留 Vault 中的既有密钥。请求体永不回传旧密钥。
 */
fun providerSavePayload(
    name: String,
    protocol: String,
    baseUrl: String,
    apiKey: String,
    existingRawJson: String? = null
): JsonObject = buildJsonObject {
    put("name", name.trim())
    put("provider", ProviderProtocols.providerFor(protocol))
    put("api_format", ProviderProtocols.apiFormatFor(protocol))
    put("base_url", baseUrl.trim())
    put("api_key", "")
    val existing: JsonObject? = existingRawJson?.let { raw ->
        runCatching { Json.parseToJsonElement(raw) }.getOrNull() as? JsonObject
    }
    if (existing != null) {
        for (field in PRESERVED_PROVIDER_FIELDS) {
            val value = existing[field] as? JsonPrimitive ?: continue
            if (value.isString) put(field, value.content)
        }
    }
    if (apiKey.isNotBlank()) put("api_key_value", apiKey.trim())
}
