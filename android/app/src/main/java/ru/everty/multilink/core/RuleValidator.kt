package ru.everty.multilink.core

import org.json.JSONArray
import org.json.JSONObject
import ru.everty.multilink.model.CustomRule

object RuleValidator {

    data class BrokenRule(
        val rule: CustomRule,
        val reason: String
    )

    data class AuditResult(
        val validRules: List<CustomRule>,
        val brokenRules: List<BrokenRule>
    )

    data class AdaptiveImportResult(
        val imported: List<CustomRule>,
        val skipped: List<Pair<String, String>>
    )

    private val allowedTypes = setOf(
        "DOMAIN",
        "DOMAIN-SUFFIX",
        "DOMAIN-KEYWORD",
        "IP-CIDR",
        "IP-CIDR6",
        "PROCESS-NAME"
    )

    private val allowedActions = setOf("DIRECT", "PROXY", "REJECT")

    fun sanitizeAndValidate(rule: CustomRule): Pair<CustomRule?, String?> {
        val kind = rule.type.trim().uppercase()
        if (kind.startsWith("PROCESS-") && kind != "PROCESS-NAME") {
            return Pair(null, "На Android поддерживается правило PROCESS-NAME для package name приложения")
        }
        if (kind == "RULE-SET") {
            return Pair(null, "Внешний RULE-SET не поддерживается в пользовательских правилах Android")
        }
        if (kind !in allowedTypes) {
            return Pair(null, "Неподдерживаемый тип правила: $kind")
        }

        val action = when (val a = rule.action.trim().uppercase()) {
            "MULTILINK", "PROXY" -> "PROXY"
            "DIRECT", "REJECT" -> a
            else -> return Pair(null, "Неподдерживаемое действие: $a")
        }

        var pattern = rule.pattern.trim()
        if (pattern.isEmpty()) {
            return Pair(null, "Пустой шаблон правила")
        }
        if (pattern.any { it.isISOControl() || it == ',' || it == '\n' || it == '\r' || it.isWhitespace() }) {
            return Pair(null, "Содержит пробелы, запятые или недопустимые символы")
        }

        if (kind == "PROCESS-NAME") {
            if (!pattern.matches(Regex("[A-Za-z0-9_]+(?:\\.[A-Za-z0-9_]+)+"))) {
                return Pair(null, "Выберите приложение Android с корректным package name")
            }
            return Pair(rule.copy(pattern = pattern, type = kind, action = action), null)
        }

        // Clean accidental URL scheme/path for domain rules
        if (kind != "IP-CIDR" && kind != "IP-CIDR6") {
            if (pattern.contains("://")) {
                pattern = pattern.substringAfter("://").substringBefore("/").substringBefore("?").substringBefore("#")
            } else if (pattern.contains("/")) {
                pattern = pattern.substringBefore("/")
            }
            pattern = pattern.removePrefix("*.").trimEnd('.').lowercase()
            if (pattern.isEmpty() || pattern.length > 253) {
                return Pair(null, "Некорректный домен или ключевое слово")
            }
            if ((kind == "DOMAIN" || kind == "DOMAIN-SUFFIX") && !pattern.contains('.') &&
                pattern !in setOf("localhost", "ru", "su", "xn--p1ai", "youtube")
            ) {
                return Pair(null, "Некорректное доменное имя: $pattern")
            }
        } else {
            // Basic CIDR / IP check
            val parts = pattern.split("/")
            if (parts.size > 2) {
                return Pair(null, "Некорректный CIDR: $pattern")
            }
            val addr = parts[0]
            val prefix = parts.getOrNull(1)?.toIntOrNull()
            if (kind == "IP-CIDR") {
                val octets = addr.split(".")
                if (octets.size != 4 || octets.any { (it.toIntOrNull() ?: -1) !in 0..255 }) {
                    return Pair(null, "Некорректный IPv4-адрес: $pattern")
                }
                val mask = prefix ?: 32
                if (mask !in 0..32) return Pair(null, "Некорректная маска IPv4: /$mask")
                pattern = "$addr/$mask"
            } else {
                if (!addr.contains(':')) {
                    return Pair(null, "Некорректный IPv6-адрес: $pattern")
                }
                val mask = prefix ?: 128
                if (mask !in 0..128) return Pair(null, "Некорректная маска IPv6: /$mask")
                pattern = "$addr/$mask"
            }
        }

        if (action !in allowedActions) {
            return Pair(null, "Неизвестное действие: $action")
        }

        return Pair(
            rule.copy(pattern = pattern, type = kind, action = action),
            null
        )
    }

    fun auditRules(rules: List<CustomRule>): AuditResult {
        val valid = mutableListOf<CustomRule>()
        val broken = mutableListOf<BrokenRule>()
        for (r in rules) {
            if (!r.isEnabled) continue
            val (sanitized, error) = sanitizeAndValidate(r)
            if (sanitized != null) {
                valid += sanitized
            } else {
                broken += BrokenRule(r, error ?: "Некорректное правило")
            }
        }
        return AuditResult(valid, broken)
    }

    /**
     * Adaptively parses desktop RoutingConfig JSON (`{"version":1,"rules":[...]}`)
     * or Android CustomRule JSON array, filtering out OS-incompatible/broken rules.
     */
    fun importAdaptiveRoutingJson(jsonText: String): AdaptiveImportResult? {
        val trimmed = jsonText.trim()
        if (!trimmed.startsWith("{") && !trimmed.startsWith("[")) return null
        val imported = mutableListOf<CustomRule>()
        val skipped = mutableListOf<Pair<String, String>>()

        fun handleRaw(rawRule: String, type: String, pattern: String, action: String, enabled: Boolean) {
            val candidate = CustomRule(
                pattern = pattern,
                type = type,
                action = action,
                isEnabled = enabled
            )
            val (sanitized, err) = sanitizeAndValidate(candidate)
            if (sanitized != null) {
                imported += sanitized
            } else {
                skipped += Pair(rawRule, err ?: "Несовместимое правило")
            }
        }

        return runCatching {
            if (trimmed.startsWith("{")) {
                val obj = JSONObject(trimmed)
                val rulesArr = obj.optJSONArray("rules") ?: return null
                for (i in 0 until rulesArr.length()) {
                    val raw = rulesArr.optString(i, "").trim()
                    if (raw.isEmpty()) continue
                    val parts = raw.split(",")
                    if (parts.size < 3) {
                        skipped += Pair(raw, "Некорректный формат правила")
                        continue
                    }
                    handleRaw(raw, parts[0], parts[1], parts[2], true)
                }
            } else {
                val arr = JSONArray(trimmed)
                if (arr.length() == 0 || arr.optJSONObject(0)?.has("pattern") != true) return null
                for (i in 0 until arr.length()) {
                    val item = arr.optJSONObject(i) ?: continue
                    val pattern = item.optString("pattern", "")
                    val type = item.optString("type", "DOMAIN-KEYWORD")
                    val action = item.optString("action", "DIRECT")
                    val enabled = item.optBoolean("isEnabled", true)
                    handleRaw("$type,$pattern,$action", type, pattern, action, enabled)
                }
            }
            AdaptiveImportResult(imported, skipped)
        }.getOrNull()
    }
}
