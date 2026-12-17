package ru.everty.multilink.parser

import android.net.Uri
import android.util.Base64
import ru.everty.multilink.model.VpnNode
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject
import org.yaml.snakeyaml.LoaderOptions
import org.yaml.snakeyaml.Yaml
import org.yaml.snakeyaml.constructor.SafeConstructor

internal object ExtraNodes {
    const val LAN_PORT = 18992
    const val LAN_CIPHER = "chacha20-ietf-poly1305"

    fun privateIpv4(host: String): Boolean {
        val parts = host.split('.').map { it.toIntOrNull() ?: return false }
        if (parts.size != 4 || parts.any { it !in 0..255 }) return false
        return parts[0] == 10 || (parts[0] == 172 && parts[1] in 16..31) ||
            (parts[0] == 192 && parts[1] == 168)
    }

    fun lan(input: String): VpnNode {
        val uri = Uri.parse(input)
        val address = requireNotNull(uri.host)
        val key = requireNotNull(uri.encodedUserInfo)
        require(privateIpv4(address) && uri.port == LAN_PORT &&
            key.matches(Regex("[a-fA-F0-9]{32}")) && uri.path.isNullOrEmpty() &&
            uri.query == null && uri.fragment == null)
        return VpnNode(UUID.randomUUID().toString(), "LAN · $address", address, LAN_PORT, key,
            security = "lan", rawUri = input, outbound = mapOf("type" to "ss", "server" to address,
                "port" to LAN_PORT, "cipher" to LAN_CIPHER, "password" to key, "udp" to true))
    }

    fun clashYaml(input: String): List<VpnNode> {
        val options = LoaderOptions().apply {
            maxAliasesForCollections = 50
            isAllowDuplicateKeys = true
        }
        val root = Yaml(SafeConstructor(options)).load<Any>(input) as? Map<*, *> ?: return emptyList()
        val proxies = root["proxies"] as? List<*> ?: return emptyList()
        val supported = setOf("vless", "hysteria2", "trojan", "ss", "vmess")
        val result = mutableListOf<VpnNode>()

        fun sanitizeValue(v: Any?): Any? = when (v) {
            null -> null
            is Map<*, *> -> {
                val m = mutableMapOf<String, Any>()
                for ((k, mv) in v) {
                    val ks = k?.toString() ?: continue
                    sanitizeValue(mv)?.let { m[ks] = it }
                }
                m
            }
            is List<*> -> v.mapNotNull { sanitizeValue(it) }
            is Boolean, is Number, is String -> v
            else -> v.toString()
        }

        for (item in proxies) {
            val rawMap = item as? Map<*, *> ?: continue
            val proto = rawMap["type"]?.toString()?.lowercase() ?: continue
            if (proto !in supported) continue

            val name = rawMap["name"]?.toString()?.trim().orEmpty()
            val server = rawMap["server"]?.toString()?.trim().orEmpty()
            val port = when (val p = rawMap["port"]) {
                is Number -> p.toInt()
                is String -> p.toIntOrNull() ?: 0
                else -> 0
            }
            if (server.isEmpty() || port !in 1..65535) continue

            val config = mutableMapOf<String, Any>()
            for ((k, v) in rawMap) {
                val ks = k?.toString() ?: continue
                if (ks == "name") continue
                sanitizeValue(v)?.let { config[ks] = it }
            }
            config["type"] = proto
            config["server"] = server
            config["port"] = port

            val uuidOrPass = when (proto) {
                "vless", "vmess" -> config["uuid"]?.toString() ?: ""
                else -> config["password"]?.toString() ?: ""
            }
            if (proto in setOf("vless", "vmess")) {
                if (runCatching { UUID.fromString(uuidOrPass) }.isFailure) continue
            }

            val sni = config["servername"]?.toString()
                ?: config["sni"]?.toString()
                ?: ""
            val hasReality = config.containsKey("reality-opts")
            val isTls = (config["tls"] as? Boolean) == true
            val security = when {
                hasReality -> "reality"
                isTls || proto == "hysteria2" || proto == "trojan" -> "tls"
                proto == "ss" -> config["cipher"]?.toString() ?: "ss"
                else -> "none"
            }
            val network = config["network"]?.toString() ?: if (proto == "vless" || proto == "vmess") "tcp" else proto
            val realityOpts = config["reality-opts"] as? Map<*, *>
            val pbk = realityOpts?.get("public-key")?.toString() ?: ""
            val sid = realityOpts?.get("short-id")?.toString() ?: ""
            val flow = config["flow"]?.toString() ?: ""
            val displayName = name.ifBlank { "${proto.uppercase()} · $server:$port" }

            result += VpnNode(
                id = UUID.randomUUID().toString(),
                name = displayName,
                server = server,
                port = port,
                uuid = uuidOrPass,
                security = security,
                sni = sni,
                pbk = pbk,
                sid = sid,
                flow = flow,
                type = network,
                outbound = config
            )
            if (result.size >= 2000) break
        }
        return result
    }

    fun xrayArray(input: JSONArray): List<VpnNode> {
        val singleEntries = mutableListOf<JSONObject>()
        val multiEntries = mutableListOf<JSONObject>()
        for (i in 0 until input.length()) {
            val obj = input.optJSONObject(i) ?: continue
            val outbounds = obj.optJSONArray("outbounds") ?: continue
            var proxyCount = 0
            for (j in 0 until outbounds.length()) {
                val p = outbounds.optJSONObject(j)?.optString("protocol")?.lowercase()
                if (p in setOf("vless", "hysteria", "hysteria2", "shadowsocks", "trojan", "vmess")) {
                    proxyCount++
                }
            }
            if (proxyCount == 1) singleEntries += obj else if (proxyCount > 1) multiEntries += obj
        }

        val seen = HashSet<String>()
        val result = mutableListOf<VpnNode>()

        fun addUnique(nodes: List<VpnNode>) {
            for (node in nodes) {
                val sig = "${node.outbound?.get("type")}:${node.server}:${node.port}:${node.uuid}:${node.type}:${node.path}"
                if (seen.add(sig)) {
                    result += node
                    if (result.size >= 2000) return
                }
            }
        }

        for (entry in singleEntries) {
            runCatching { xray(entry, lenient = true) }.getOrNull()?.let { addUnique(it) }
            if (result.size >= 2000) break
        }
        for (entry in multiEntries) {
            runCatching { xray(entry, lenient = true) }.getOrNull()?.let { addUnique(it) }
            if (result.size >= 2000) break
        }
        return result
    }

    fun xray(input: JSONObject, lenient: Boolean = false): List<VpnNode> {
        val outbounds = input.optJSONArray("outbounds") ?: return emptyList()
        val remarks = input.optString("remarks", "").trim()
        val proxyEntries = mutableListOf<JSONObject>()
        for (i in 0 until outbounds.length()) {
            val entry = outbounds.optJSONObject(i) ?: continue
            val proto = entry.optString("protocol").lowercase()
            if (proto in setOf("vless", "hysteria", "hysteria2", "shadowsocks", "trojan", "vmess")) {
                proxyEntries += entry
            }
        }
        val singleProxy = proxyEntries.size == 1
        val result = mutableListOf<VpnNode>()

        fun pickName(tag: String, fallback: String): String {
            if (remarks.isNotEmpty()) {
                if (singleProxy || tag.isBlank() || tag.equals("proxy", ignoreCase = true)) {
                    return remarks
                }
                if (tag.contains("-wl-", ignoreCase = true)) {
                    return remarks
                }
                return "$remarks · $tag"
            }
            return tag.ifBlank { fallback }
        }

        for (entry in proxyEntries) {
            val proto = entry.optString("protocol").lowercase()
            val tag = entry.optString("tag", "")
            val parsed = runCatching {
                when (proto) {
                    "vless" -> parseXrayVless(entry, tag, ::pickName)
                    "hysteria", "hysteria2" -> parseXrayHysteria2(entry, tag, ::pickName)
                    "shadowsocks" -> parseXrayShadowsocks(entry, tag, ::pickName)
                    "trojan" -> parseXrayTrojan(entry, tag, ::pickName)
                    "vmess" -> parseXrayVmess(entry, tag, ::pickName)
                    else -> emptyList()
                }
            }
            if (parsed.isFailure && !lenient) {
                throw parsed.exceptionOrNull()!!
            }
            parsed.getOrNull()?.let { list ->
                for (n in list) {
                    result += n
                    if (result.size >= 2000) return result
                }
            }
        }
        return result
    }

    private fun parseXrayVless(
        entry: JSONObject,
        tag: String,
        pickName: (String, String) -> String
    ): List<VpnNode> {
        val result = mutableListOf<VpnNode>()
        val stream = entry.optJSONObject("streamSettings") ?: JSONObject()
        val network = when (val value = stream.optString("network", "tcp")) {
            "tcp", "raw" -> "tcp"
            "ws", "grpc", "xhttp" -> value
            else -> error("Unsupported transport: $value")
        }
        require(listOf("rawSettings", "tcpSettings").none {
            stream.optJSONObject(it)?.optJSONObject("header")?.optString("type", "none")
                ?.let { value -> value != "none" } == true
        })
        val security = stream.optString("security", "none")
        require(security in setOf("none", "tls", "reality"))
        val tls = stream.optJSONObject("${security}Settings") ?: JSONObject()
        require(!tls.optBoolean("allowInsecure") && tls.optString("mldsa65Verify").isEmpty())
        val peers = entry.getJSONObject("settings").getJSONArray("vnext")
        for (p in 0 until peers.length()) {
            val peer = peers.getJSONObject(p)
            val host = peer.getString("address")
            require(host.matches(Regex("[a-zA-Z0-9.:-]+")))
            val port = peer.getInt("port")
            require(port in 1..65535)
            val users = peer.getJSONArray("users")
            for (u in 0 until users.length()) {
                val user = users.getJSONObject(u)
                val id = UUID.fromString(user.getString("id")).toString()
                require(user.optString("encryption", "none") == "none")
                val name = pickName(tag, "VLESS · $host")
                val config = mutableMapOf<String, Any>(
                    "type" to "vless",
                    "server" to host,
                    "port" to port,
                    "uuid" to id,
                    "network" to network,
                    "udp" to true
                )
                val flow = user.optString("flow", "")
                if (flow.isNotEmpty()) config["flow"] = flow
                var sni = ""
                var pbk = ""
                var sid = ""
                if (security != "none") {
                    config["tls"] = true
                    sni = tls.optString("serverName", "")
                    if (sni.isNotEmpty()) config["servername"] = sni
                    tls.optString("fingerprint").takeIf(String::isNotEmpty)?.let { config["client-fingerprint"] = it }
                    tls.optJSONArray("alpn")?.let { arr ->
                        val list = (0 until arr.length()).mapNotNull { arr.optString(it).takeIf(String::isNotEmpty) }
                        if (list.isNotEmpty()) config["alpn"] = list
                    }
                }
                if (security == "reality") {
                    pbk = tls.optString("publicKey").ifBlank { tls.getString("password") }
                    require(pbk.isNotBlank())
                    sid = tls.optString("shortId", "")
                    config["reality-opts"] = mapOf("public-key" to pbk, "short-id" to sid)
                }
                var path = ""
                if (network == "ws") {
                    val ws = stream.optJSONObject("wsSettings") ?: JSONObject()
                    path = ws.optString("path", "/")
                    val options = mutableMapOf<String, Any>("path" to path)
                    val header = ws.optString("host").ifBlank { ws.optJSONObject("headers")?.optString("Host").orEmpty() }
                    if (header.isNotEmpty()) options["headers"] = mapOf("Host" to header)
                    config["ws-opts"] = options
                } else if (network == "grpc") {
                    val grpc = stream.optJSONObject("grpcSettings") ?: JSONObject()
                    require(!grpc.optBoolean("multiMode"))
                    path = grpc.optString("serviceName", "")
                    config["grpc-opts"] = mapOf("grpc-service-name" to path)
                } else if (network == "xhttp") {
                    val xhttp = stream.optJSONObject("xhttpSettings") ?: JSONObject()
                    path = xhttp.optString("path", "/").ifEmpty { "/" }
                    val options = mutableMapOf<String, Any>("path" to path)
                    xhttp.optString("host").takeIf(String::isNotEmpty)?.let { options["host"] = it }
                    xhttp.optString("mode").takeIf(String::isNotEmpty)?.let { options["mode"] = it }
                    config["xhttp-opts"] = options
                }
                result += VpnNode(
                    id = UUID.randomUUID().toString(),
                    name = name,
                    server = host,
                    port = port,
                    uuid = id,
                    security = security,
                    sni = sni,
                    pbk = pbk,
                    sid = sid,
                    flow = flow,
                    type = network,
                    path = path,
                    outbound = config
                )
            }
        }
        return result
    }

    private fun parseXrayHysteria2(
        entry: JSONObject,
        tag: String,
        pickName: (String, String) -> String
    ): List<VpnNode> {
        val settings = entry.optJSONObject("settings") ?: return emptyList()
        val stream = entry.optJSONObject("streamSettings") ?: JSONObject()
        val hy = stream.optJSONObject("hysteriaSettings") ?: JSONObject()
        val version = settings.optInt("version", hy.optInt("version", 2))
        if (version != 2) return emptyList()
        val host = settings.optString("address", "").trim()
        val port = settings.optInt("port", 0)
        if (host.isEmpty() || port !in 1..65535) return emptyList()
        val auth = hy.optString("auth", settings.optString("auth", ""))
        val tls = stream.optJSONObject("tlsSettings") ?: JSONObject()
        val sni = tls.optString("serverName", host)
        val insecure = tls.optBoolean("allowInsecure", false)
        val config = mutableMapOf<String, Any>(
            "type" to "hysteria2",
            "server" to host,
            "port" to port,
            "password" to auth,
            "sni" to sni,
            "skip-cert-verify" to insecure
        )
        tls.optJSONArray("alpn")?.let { arr ->
            val list = (0 until arr.length()).mapNotNull { arr.optString(it).takeIf(String::isNotEmpty) }
            if (list.isNotEmpty()) config["alpn"] = list
        }
        val name = pickName(tag, "HY2 · $host")
        return listOf(
            VpnNode(
                id = UUID.randomUUID().toString(),
                name = name,
                server = host,
                port = port,
                uuid = auth,
                security = "tls",
                sni = sni,
                type = "hysteria2",
                outbound = config
            )
        )
    }

    private fun parseXrayShadowsocks(
        entry: JSONObject,
        tag: String,
        pickName: (String, String) -> String
    ): List<VpnNode> {
        val servers = entry.optJSONObject("settings")?.optJSONArray("servers") ?: return emptyList()
        val result = mutableListOf<VpnNode>()
        for (i in 0 until servers.length()) {
            val srv = servers.optJSONObject(i) ?: continue
            val host = srv.optString("address", "").trim()
            val port = srv.optInt("port", 0)
            val method = srv.optString("method", "").trim()
            val password = srv.optString("password", "")
            if (host.isEmpty() || port !in 1..65535 || method.isEmpty()) continue
            val config = mapOf<String, Any>(
                "type" to "ss",
                "server" to host,
                "port" to port,
                "cipher" to method,
                "password" to password,
                "udp" to true
            )
            result += VpnNode(
                id = UUID.randomUUID().toString(),
                name = pickName(tag, "SS · $host"),
                server = host,
                port = port,
                uuid = password,
                security = method,
                type = "ss",
                outbound = config
            )
        }
        return result
    }

    private fun parseXrayTrojan(
        entry: JSONObject,
        tag: String,
        pickName: (String, String) -> String
    ): List<VpnNode> {
        val servers = entry.optJSONObject("settings")?.optJSONArray("servers") ?: return emptyList()
        val stream = entry.optJSONObject("streamSettings") ?: JSONObject()
        val tls = stream.optJSONObject("tlsSettings") ?: JSONObject()
        val result = mutableListOf<VpnNode>()
        for (i in 0 until servers.length()) {
            val srv = servers.optJSONObject(i) ?: continue
            val host = srv.optString("address", "").trim()
            val port = srv.optInt("port", 0)
            val password = srv.optString("password", "")
            if (host.isEmpty() || port !in 1..65535 || password.isEmpty()) continue
            val sni = tls.optString("serverName", host)
            val config = mutableMapOf<String, Any>(
                "type" to "trojan",
                "server" to host,
                "port" to port,
                "password" to password,
                "sni" to sni,
                "udp" to true
            )
            result += VpnNode(
                id = UUID.randomUUID().toString(),
                name = pickName(tag, "Trojan · $host"),
                server = host,
                port = port,
                uuid = password,
                security = "tls",
                sni = sni,
                type = "trojan",
                outbound = config
            )
        }
        return result
    }

    private fun parseXrayVmess(
        entry: JSONObject,
        tag: String,
        pickName: (String, String) -> String
    ): List<VpnNode> {
        val peers = entry.optJSONObject("settings")?.optJSONArray("vnext") ?: return emptyList()
        val stream = entry.optJSONObject("streamSettings") ?: JSONObject()
        val network = stream.optString("network", "tcp")
        val security = stream.optString("security", "none")
        val tls = stream.optJSONObject("tlsSettings") ?: JSONObject()
        val result = mutableListOf<VpnNode>()
        for (p in 0 until peers.length()) {
            val peer = peers.optJSONObject(p) ?: continue
            val host = peer.optString("address", "").trim()
            val port = peer.optInt("port", 0)
            if (host.isEmpty() || port !in 1..65535) continue
            val users = peer.optJSONArray("users") ?: continue
            for (u in 0 until users.length()) {
                val user = users.optJSONObject(u) ?: continue
                val id = runCatching { UUID.fromString(user.optString("id", "")).toString() }.getOrNull() ?: continue
                val alterId = user.optInt("alterId", 0)
                val cipher = user.optString("security", "auto")
                val config = mutableMapOf<String, Any>(
                    "type" to "vmess",
                    "server" to host,
                    "port" to port,
                    "uuid" to id,
                    "alterId" to alterId,
                    "cipher" to cipher,
                    "udp" to true
                )
                val sni = tls.optString("serverName", "")
                if (security == "tls") {
                    config["tls"] = true
                    if (sni.isNotEmpty()) config["servername"] = sni
                }
                var path = ""
                if (network == "ws") {
                    val ws = stream.optJSONObject("wsSettings") ?: JSONObject()
                    path = ws.optString("path", "/")
                    val wsOpts = mutableMapOf<String, Any>("path" to path)
                    val h = ws.optString("host").ifBlank { ws.optJSONObject("headers")?.optString("Host").orEmpty() }
                    if (h.isNotEmpty()) wsOpts["headers"] = mapOf("Host" to h)
                    config["network"] = "ws"
                    config["ws-opts"] = wsOpts
                }
                result += VpnNode(
                    id = UUID.randomUUID().toString(),
                    name = pickName(tag, "VMess · $host"),
                    server = host,
                    port = port,
                    uuid = id,
                    security = security,
                    sni = sni,
                    type = network,
                    path = path,
                    outbound = config
                )
            }
        }
        return result
    }

    fun wireguard(input: String): VpnNode {
        val sections = mutableMapOf<String, MutableMap<String, String>>()
        var current: MutableMap<String, String>? = null
        for (raw in input.lineSequence()) {
            val line = raw.substringBefore('#').substringBefore(';').trim()
            if (line.isEmpty()) continue
            if (line == "[Interface]" || line == "[Peer]") {
                val next = mutableMapOf<String, String>()
                require(sections.put(line, next) == null)
                current = next
            } else {
                val parts = line.split('=', limit = 2)
                require(parts.size == 2)
                require(requireNotNull(current).put(parts[0].trim().lowercase(), parts[1].trim()) == null)
            }
        }
        val local = sections.getValue("[Interface]")
        val peer = sections.getValue("[Peer]")
        fun key(value: String): String {
            require(Base64.decode(value, Base64.DEFAULT).size == 32)
            return value
        }
        val endpoint = peer.getValue("endpoint")
        val address = endpoint.substringBeforeLast(':').removeSurrounding("[", "]")
        require(address.matches(Regex("[a-zA-Z0-9.:-]+")))
        val port = endpoint.substringAfterLast(':').toInt()
        require(port in 1..65535)
        fun ip(value: String): Boolean = android.system.Os.inet_pton(
            if (':' in value) android.system.OsConstants.AF_INET6 else android.system.OsConstants.AF_INET,
            value
        ) != null
        fun cidr(value: String): Boolean {
            val host = value.substringBefore('/')
            val prefix = value.substringAfter('/', "").toIntOrNull() ?: return false
            return ip(host) && prefix in 0..(if (':' in host) 128 else 32)
        }
        val allowed = peer.getValue("allowedips").split(',').map(String::trim)
        require(allowed.all(::cidr))
        val privateKey = key(local.getValue("privatekey"))
        val proxy = mutableMapOf<String, Any>("type" to "wireguard", "server" to address,
            "port" to port, "udp" to true, "private-key" to privateKey, "allowed-ips" to allowed,
            "public-key" to key(peer.getValue("publickey")))
        local.getValue("address").split(',').map(String::trim).forEach { value ->
            require(cidr(value))
            val host = value.substringBefore('/')
            require(proxy.put(if (':' in host) "ipv6" else "ip", host) == null)
        }
        peer["presharedkey"]?.let { proxy["pre-shared-key"] = key(it) }
        local["mtu"]?.let { proxy["mtu"] = it.toInt().also { v -> require(v in 1..65535) } }
        local["dns"]?.let {
            val servers = it.split(',').map(String::trim)
            require(servers.all(::ip))
            proxy["dns"] = servers
            proxy["remote-dns-resolve"] = true
        }
        peer["persistentkeepalive"]?.takeUnless { it.equals("off", true) }?.let {
            val low = it.substringBefore('-').trim().toInt()
            val high = it.substringAfter('-', it).trim().toInt()
            require(low in 0..high && high <= 65535)
            proxy["persistent-keepalive"] = low + (high - low) / 2
        }
        val v3 = mapOf("headerprotectionkey" to "header-protection-key",
            "contentpaddingaddition" to "content-padding-addition", "rekeyaftertime" to "rekey-after-time",
            "rekeytimeout" to "rekey-timeout", "rejectaftertime" to "reject-after-time",
            "keepalivetimeout" to "keepalive-timeout", "maxhandshakeattempts" to "max-handshake-attempts",
            "randomtrailers" to "random-trailers", "disablecookies" to "disable-cookies")
        val options = mutableMapOf<String, Any>()
        for ((name, value) in local) {
            when (name) {
                "address", "dns", "privatekey", "mtu", "listenport" -> Unit
                "jc", "jmin", "jmax", "s1", "s2", "s3", "s4", "itime" ->
                    options[name] = value.toLong().also { require(it in 0..4294967295) }
                "h1", "h2", "h3", "h4", "i1", "i2", "i3", "i4", "i5", "j1", "j2", "j3" ->
                    options[name] = value
                "randomtrailers", "disablecookies" -> options[v3.getValue(name)] =
                    when (value) { "true", "1" -> true; "false", "0" -> false; else -> error("invalid flag") }
                else -> options[v3.getValue(name)] = value
            }
        }
        require(peer.keys.all { it in setOf("endpoint", "publickey", "presharedkey", "allowedips", "persistentkeepalive") })
        val format = if (options.isEmpty()) "wireguard" else "amneziawg"
        if (options.isNotEmpty()) {
            if (local.keys.any(v3::containsKey)) options["version"] = 3
            proxy["amnezia-wg-option"] = options
        }
        return VpnNode(UUID.randomUUID().toString(), "$format · $address", address, port, privateKey,
            security = format, outbound = proxy)
    }
}
