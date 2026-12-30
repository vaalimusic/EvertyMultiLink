package ru.everty.multilink.model

import java.util.UUID

data class CustomRule(
    val id: String = UUID.randomUUID().toString(),
    val pattern: String,
    val type: String = "DOMAIN-KEYWORD", // DOMAIN-SUFFIX, DOMAIN-KEYWORD, DOMAIN, IP-CIDR
    val action: String = "DIRECT",       // DIRECT, PROXY
    val targetNodeId: String? = null,
    var isEnabled: Boolean = true
) {
    fun toMihomoRule(proxyGroupName: String = "MULTI_LINK"): String {
        val target = when (action) {
            "DIRECT", "REJECT" -> action
            else -> proxyGroupName
        }
        return "$type,$pattern,$target"
    }
}
