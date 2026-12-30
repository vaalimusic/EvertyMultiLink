package ru.everty.multilink.core

import ru.everty.multilink.model.CustomRule

object YoutubeRoutes {
    const val HEALTH_URL = "https://www.youtube.com/generate_204"
    fun parseDomains(text: String): Set<String> = text.lineSequence()
        .map { it.trim() }.filter { it.isNotEmpty() && !it.startsWith("#") }.toSet()

    fun matches(rule: CustomRule, domains: Set<String>): Boolean =
        rule.type in setOf("DOMAIN", "DOMAIN-SUFFIX") &&
            domains.any { rule.pattern == it || rule.pattern.endsWith(".$it") }

    fun addTemplate(rules: List<CustomRule>, action: String, domains: Set<String>): List<CustomRule> {
        val additions = domains.map { CustomRule(pattern = it, type = "DOMAIN-SUFFIX", action = action) }
        return additions + rules.filterNot { rule ->
            rule.type == "DOMAIN-SUFFIX" && rule.pattern in domains
        }
    }
}
