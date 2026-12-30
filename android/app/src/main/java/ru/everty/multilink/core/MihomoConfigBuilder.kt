package ru.everty.multilink.core

import ru.everty.multilink.model.AppSettings
import ru.everty.multilink.model.Policy
import ru.everty.multilink.model.VpnNode
import java.io.File
import com.google.gson.Gson
import ru.everty.multilink.parser.ExtraNodes

object MihomoConfigBuilder {
    const val VPN_DNS = "198.19.255.53"

    @Volatile
    var lastSkippedBrokenRules: List<RuleValidator.BrokenRule> = emptyList()
        private set

    fun generateConfig(
        outputDir: File,
        settings: AppSettings,
        upstreamDns: List<String>,
        controllerSecret: String,
        policy: Policy = settings.policy,
        diagnostic: Boolean = false,
        lanAddress: String? = null,
        proxyAuth: String? = null,
        mixedPort: Int = 7890
    ): File {
        outputDir.mkdirs()
        val configFile = File(outputDir, "config.yaml")

        val allNodes = settings.getNodes()
        val enabledNodes = allNodes.filter { it.isEnabled }
        val forcedNode = settings.getForcedNode()?.takeIf { it.isEnabled }
        val allowFailover = settings.isRouteFailoverEnabled && !diagnostic
        val audit = RuleValidator.auditRules(settings.getCustomRules())
        lastSkippedBrokenRules = audit.brokenRules
        val ruleTargetNodeIds = audit.validRules.asSequence()
            .filter { it.isEnabled && it.action == "PROXY" }
            .mapNotNull { it.targetNodeId }
            .toSet()
        val ruleNodes = enabledNodes.filter { it.id in ruleTargetNodeIds }
        val gateway = settings.lanGatewayKey

        val sb = StringBuilder()
        sb.appendLine("mixed-port: $mixedPort")
        sb.appendLine("allow-lan: false")
        sb.appendLine("bind-address: 127.0.0.1")
        if (!proxyAuth.isNullOrEmpty()) {
            sb.appendLine("authentication:")
            sb.appendLine("  - '$proxyAuth'")
        }
        sb.appendLine("mode: rule")
        if (audit.validRules.any { it.type == "PROCESS-NAME" }) {
            sb.appendLine("find-process-mode: always")
        }
        sb.appendLine("tcp-concurrent: true")
        sb.appendLine("unified-delay: true")
        sb.appendLine(if (diagnostic) "log-level: info" else "log-level: warning")
        sb.appendLine("ipv6: false")
        sb.appendLine("external-controller: 127.0.0.1:9090")
        sb.appendLine("secret: '$controllerSecret'")
        sb.appendLine("sniffer:")
        sb.appendLine("  enable: true")
        sb.appendLine("  override-destination: true")
        sb.appendLine("  sniff:")
        sb.appendLine("    HTTP: {ports: [80, 8080-8880], override-destination: true}")
        sb.appendLine("    TLS: {ports: [443, 8443]}")
        sb.appendLine("    QUIC: {ports: [443, 8443]}")
        sb.appendLine()

        sb.appendLine("dns:")
        sb.appendLine("  enable: true")
        sb.appendLine("  listen: 127.0.0.1:1053")
        sb.appendLine("  enhanced-mode: fake-ip")
        sb.appendLine("  fake-ip-filter:")
        sb.appendLine("    - 'localhost'")
        sb.appendLine("    - '+.local'")
        sb.appendLine("    - '+.lan'")
        sb.appendLine("    - '+.home.arpa'")
        sb.appendLine("    - '+.in-addr.arpa'")
        sb.appendLine("    - '+.ip6.arpa'")
        sb.appendLine("    - '+.ru'")
        sb.appendLine("    - '+.рф'")
        sb.appendLine("    - '+.xn--p1ai'")
        sb.appendLine("    - '+.su'")
        sb.appendLine("    - 'ya.ru'")
        sb.appendLine("    - '+.yandex.ru'")
        sb.appendLine("    - '+.yandex.net'")
        sb.appendLine("    - '+.gosuslugi.ru'")
        sb.appendLine("  proxy-server-nameserver:")
        sb.appendLine("    - 77.88.8.8")
        sb.appendLine("    - 8.8.8.8")
        sb.appendLine("    - 1.1.1.1")
        sb.appendLine("  nameserver:")
        sb.appendLine("    - https://dns.google/dns-query")
        sb.appendLine("    - https://cloudflare-dns.com/dns-query")
        sb.appendLine("    - 1.1.1.1")
        sb.appendLine("    - 8.8.8.8")
        sb.appendLine("  direct-nameserver:")
        sb.appendLine("    - 77.88.8.8")
        sb.appendLine("    - 77.88.8.1")
        upstreamDns.forEach { sb.appendLine("    - '$it'") }
        sb.appendLine("  nameserver-policy:")
        sb.appendLine("    '+.lan,+.home.arpa,+.in-addr.arpa,+.ip6.arpa':")
        if (upstreamDns.isNotEmpty()) {
            upstreamDns.forEach { sb.appendLine("      - '$it'") }
        } else {
            sb.appendLine("      - '77.88.8.8'")
        }
        sb.appendLine("    '+.ru,+.рф,+.xn--p1ai,+.su,ya.ru,+.yandex.ru,+.yandex.net,+.gosuslugi.ru,geosite:category-ru':")
        sb.appendLine("      - '77.88.8.8'")
        sb.appendLine("      - '77.88.8.1'")
        sb.appendLine()

        sb.appendLine("proxies:")
        sb.appendLine("  - {name: VPN_DNS, type: dns}")

        val baseNodes = if (forcedNode != null && !allowFailover) {
            listOf(forcedNode)
        } else if (enabledNodes.isNotEmpty()) {
            enabledNodes
        } else {
            allNodes.take(1)
        }
        val nodesToInclude = (baseNodes + ruleNodes).distinctBy { it.id }
        if (gateway != null) {
            require(lanAddress != null && ExtraNodes.privateIpv4(lanAddress) && gateway.matches(Regex("[0-9a-f]{32}"))) {
                "Для LAN-хоста нужна Wi-Fi или Ethernet сеть с частным IPv4"
            }
            require(nodesToInclude.none { it.security == "lan" }) {
                "Отключите LAN-серверы перед включением LAN-хоста"
            }
        }

        val proxyNames = mutableListOf<String>()
        HeaderCustomHub.stopAll()

        for ((index, node) in nodesToInclude.withIndex()) {
            val safeName = "NODE_$index"
            proxyNames.add(safeName)

            val mask = runCatching { HeaderCustomHub.parse(node.finalMask) }.getOrNull()
            val relayPort = if (mask != null) {
                runCatching { HeaderCustomHub.startRelay(node.server, node.port, mask) }.getOrNull()
            } else {
                null
            }

            node.outbound?.let { rawOut ->
                val adjusted = if (relayPort != null) {
                    rawOut + mapOf("server" to "127.0.0.1", "port" to relayPort, "udp" to false)
                } else {
                    rawOut
                }
                sb.appendLine("  - " + Gson().toJson(adjusted + ("name" to safeName)))
            }
            if (node.outbound != null) continue
            sb.appendLine("  - name: \"$safeName\"")
            sb.appendLine("    type: vless")
            sb.appendLine("    server: \"${if (relayPort != null) "127.0.0.1" else node.server}\"")
            sb.appendLine("    port: ${relayPort ?: node.port}")
            sb.appendLine("    uuid: \"${node.uuid}\"")
            sb.appendLine("    network: \"${if (node.type.isEmpty()) "tcp" else node.type}\"")
            sb.appendLine("    udp: ${relayPort == null}")
            sb.appendLine("    tls: ${node.security != "none"}")

            if (node.flow.isNotEmpty()) {
                sb.appendLine("    flow: \"${node.flow}\"")
            }
            if (node.sni.isNotEmpty()) {
                sb.appendLine("    servername: \"${node.sni}\"")
            }
            sb.appendLine("    client-fingerprint: chrome")

            if (node.security == "reality" && node.pbk.isNotEmpty()) {
                sb.appendLine("    reality-opts:")
                sb.appendLine("      public-key: \"${node.pbk}\"")
                if (node.sid.isNotEmpty()) {
                    sb.appendLine("      short-id: \"${node.sid}\"")
                }
            }

            if (node.path.isNotEmpty()) {
                sb.appendLine("    ws-opts:")
                sb.appendLine("      path: \"${node.path}\"")
            }
        }
        sb.appendLine()

        val pairs = nodesToInclude.mapIndexed { index, node -> proxyNames[index] to node }
        val foreign = pairs.filter { !it.second.isRussianNode() }
        val candidates = (if (foreign.isNotEmpty()) foreign else pairs)
            .let { list -> if (policy == Policy.SMART) list.sortedBy { (_, n) ->
                if (n.pingMs > 0) n.pingMs else 9999
            } else list }.map { it.first }
        val preferred = forcedNode?.let { node ->
            nodesToInclude.indexOfFirst { it.id == node.id }.takeIf { it >= 0 }?.let { proxyNames[it] }
        }
        val groups = mutableListOf<Map<String, Any>>()
        val mainProxyTarget = when {
            preferred != null && (!allowFailover || candidates.all { it == preferred }) -> preferred
            proxyNames.size > 1 -> {
                val group = mutableMapOf<String, Any>(
                    "name" to "MULTI_LINK",
                    "type" to if (preferred != null || policy == Policy.STABLE) "fallback"
                        else if (policy == Policy.BALANCE) "load-balance" else "url-test",
                    "proxies" to if (preferred != null) listOf(preferred) + candidates.filter { it != preferred } else candidates,
                    "url" to "https://www.gstatic.com/generate_204",
                    "expected-status" to "204", "interval" to 15,
                    "timeout" to 4500, "lazy" to false, "max-failed-times" to 1
                )
                if (group["type"] == "load-balance") group["strategy"] = "round-robin"
                if (group["type"] == "url-test") group["tolerance"] = 100
                groups += group
                "MULTI_LINK"
            }
            proxyNames.isNotEmpty() -> proxyNames[0]
            else -> "DIRECT"
        }
        val hasYoutube = audit.validRules.any { it.action == "PROXY" && YoutubeRoutes.matches(it, settings.youtubeDomains) }
        if (hasYoutube && mainProxyTarget != "DIRECT") {
            groups += mapOf(
                "name" to "YOUTUBE", "type" to if (preferred != null) "fallback" else "url-test",
                "proxies" to if (preferred != null) {
                    listOf(preferred) + if (allowFailover) candidates.filter { it != preferred } else emptyList()
                } else candidates,
                "url" to YoutubeRoutes.HEALTH_URL, "expected-status" to "204",
                "interval" to 15, "timeout" to 4500, "tolerance" to 100,
                "max-failed-times" to 1, "lazy" to false
            )
        }
        val ruleTargets = mutableMapOf<String, String>()
        val selectedRuleNodeIds = audit.validRules.asSequence()
            .filter { it.isEnabled && it.action == "PROXY" }
            .mapNotNull { it.targetNodeId }
            .distinct()
        for ((index, nodeId) in selectedRuleNodeIds.withIndex()) {
            val preferredIndex = nodesToInclude.indexOfFirst { it.id == nodeId }
            if (preferredIndex < 0) continue
            val preferredName = proxyNames[preferredIndex]
            val ruleNeedsYoutubeProbe = audit.validRules.any {
                it.isEnabled && it.action == "PROXY" && it.targetNodeId == nodeId &&
                    YoutubeRoutes.matches(it, settings.youtubeDomains)
            }
            val ruleCandidates = (listOf(preferredName) + candidates.filter { it != preferredName }).distinct()
            ruleTargets[nodeId] = if (allowFailover && ruleCandidates.size > 1) {
                val groupName = "RULE_SERVER_$index"
                groups += mapOf(
                    "name" to groupName,
                    "type" to "fallback",
                    "proxies" to ruleCandidates,
                    "url" to if (ruleNeedsYoutubeProbe) YoutubeRoutes.HEALTH_URL else "https://www.gstatic.com/generate_204",
                    "expected-status" to "204",
                    "interval" to 15,
                    "timeout" to 4500,
                    "max-failed-times" to 1,
                    "lazy" to false
                )
                groupName
            } else preferredName
        }
        if (groups.isNotEmpty()) {
            sb.appendLine("proxy-groups:")
            groups.forEach { sb.appendLine("  - " + Gson().toJson(it)) }
        }

        if (settings.isSplitRuEnabled) {
            sb.appendLine("rule-providers:")
            sb.appendLine("  RU-SITES: {type: file, behavior: domain, format: mrs, path: ./category-ru.mrs}")
        }
        if (gateway != null) {
            val listener = mapOf("name" to "everty-lan", "type" to "shadowsocks",
                "listen" to lanAddress, "port" to ExtraNodes.LAN_PORT, "cipher" to ExtraNodes.LAN_CIPHER,
                "password" to gateway, "udp" to true)
            sb.appendLine("listeners:")
            sb.appendLine("  - " + Gson().toJson(listener))
        }
        sb.appendLine("rules:")
        if (gateway != null) {
            for (cidr in listOf("127.0.0.0/8", "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16",
                    "169.254.0.0/16", "::1/128", "fc00::/7", "fe80::/10")) {
                sb.appendLine("  - AND,((IN-NAME,everty-lan),(IP-CIDR,$cidr)),REJECT")
            }
        }
        sb.appendLine("  - AND,((IP-CIDR,$VPN_DNS/32,no-resolve),(DST-PORT,53)),VPN_DNS")
        // User rules take precedence over the default country split.
        // Validate each active rule so malformed or PC-only rules never break VPN startup.
        for (rule in audit.validRules) {
            val youtubeTarget = hasYoutube && YoutubeRoutes.matches(rule, settings.youtubeDomains)
            val selectedTarget = rule.targetNodeId?.let(ruleTargets::get)
            val target = selectedTarget ?: if (youtubeTarget) "YOUTUBE" else mainProxyTarget
            sb.appendLine("  - ${rule.toMihomoRule(target)}")
        }
        if (settings.isSplitRuEnabled) {
            sb.appendLine("  - DOMAIN-SUFFIX,ru,DIRECT")
            sb.appendLine("  - DOMAIN-SUFFIX,xn--p1ai,DIRECT")
            sb.appendLine("  - DOMAIN-SUFFIX,su,DIRECT")
            sb.appendLine("  - DOMAIN,ya.ru,DIRECT")
            sb.appendLine("  - DOMAIN-SUFFIX,yandex.ru,DIRECT")
            sb.appendLine("  - DOMAIN-SUFFIX,gosuslugi.ru,DIRECT")
            sb.appendLine("  - RULE-SET,RU-SITES,DIRECT")
            sb.appendLine("  - GEOSITE,category-ru,DIRECT")
        }
        // Local network and loopback are always routed DIRECT without falling through to proxy
        sb.appendLine("  - IP-CIDR,127.0.0.0/8,DIRECT,no-resolve")
        sb.appendLine("  - IP-CIDR,10.0.0.0/8,DIRECT,no-resolve")
        sb.appendLine("  - IP-CIDR,172.16.0.0/12,DIRECT,no-resolve")
        sb.appendLine("  - IP-CIDR,192.168.0.0/16,DIRECT,no-resolve")
        sb.appendLine("  - IP-CIDR,169.254.0.0/16,DIRECT,no-resolve")
        sb.appendLine("  - IP-CIDR6,::1/128,DIRECT,no-resolve")
        sb.appendLine("  - IP-CIDR6,fc00::/7,DIRECT,no-resolve")
        sb.appendLine("  - IP-CIDR6,fe80::/10,DIRECT,no-resolve")
        sb.appendLine("  - MATCH,$mainProxyTarget")

        configFile.writeText(sb.toString())
        return configFile
    }
}
