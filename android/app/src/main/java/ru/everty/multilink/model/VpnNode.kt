package ru.everty.multilink.model

data class VpnNode(
    val id: String,
    var name: String,
    val server: String,
    val port: Int,
    val uuid: String,
    val security: String = "reality",
    val sni: String = "",
    val pbk: String = "",
    val sid: String = "",
    val spx: String = "",
    val flow: String = "",
    val type: String = "tcp",
    val path: String = "",
    var pingMs: Long = -1,
    var isEnabled: Boolean = true,
    var isSelected: Boolean = false,
    val rawUri: String = "",
    var subscriptionId: String? = null,
    val outbound: Map<String, Any>? = null,
    val finalMask: String? = null
) {
    fun toShareUri(): String {
        val trimmedRaw = rawUri.trim()
        if (trimmedRaw.isNotEmpty() && (
                trimmedRaw.startsWith("vless://", true) ||
                trimmedRaw.startsWith("hysteria2://", true) ||
                trimmedRaw.startsWith("hy2://", true) ||
                trimmedRaw.startsWith("trojan://", true) ||
                trimmedRaw.startsWith("ss://", true) ||
                trimmedRaw.startsWith("vmess://", true) ||
                trimmedRaw.startsWith("everty-lan://", true)
            )
        ) {
            return trimmedRaw
        }
        fun enc(s: String): String = java.net.URLEncoder.encode(s, "UTF-8").replace("+", "%20")
        val hostPart = if (server.contains(":") && !server.startsWith("[")) "[$server]" else server
        val proto = outbound?.get("type")?.toString()?.lowercase()
            ?: if (type in setOf("hysteria2", "trojan", "ss", "vmess")) type else "vless"

        return when (proto) {
            "hysteria2" -> {
                val pass = outbound?.get("password")?.toString() ?: uuid
                val params = mutableListOf<String>()
                val effectiveSni = outbound?.get("sni")?.toString()?.ifEmpty { sni } ?: sni
                if (effectiveSni.isNotEmpty()) params += "sni=${enc(effectiveSni)}"
                val obfs = outbound?.get("obfs")?.toString().orEmpty()
                if (obfs.isNotEmpty()) params += "obfs=${enc(obfs)}"
                val obfsPass = outbound?.get("obfs-password")?.toString().orEmpty()
                if (obfsPass.isNotEmpty()) params += "obfs-password=${enc(obfsPass)}"
                val alpnList = (outbound?.get("alpn") as? List<*>)?.mapNotNull { it?.toString() }
                if (!alpnList.isNullOrEmpty()) params += "alpn=${enc(alpnList.joinToString(","))}"
                if (outbound?.get("skip-cert-verify") == true) params += "insecure=1"
                val q = if (params.isNotEmpty()) "?${params.joinToString("&")}" else ""
                "hysteria2://${enc(pass)}@$hostPart:$port$q#${enc(name)}"
            }
            "trojan" -> {
                val pass = outbound?.get("password")?.toString() ?: uuid
                val params = mutableListOf<String>()
                val effectiveSni = outbound?.get("sni")?.toString()?.ifEmpty { sni } ?: sni
                if (effectiveSni.isNotEmpty()) params += "sni=${enc(effectiveSni)}"
                val net = outbound?.get("network")?.toString() ?: type
                if (net.isNotEmpty() && net != "tcp" && net != "trojan") params += "type=${enc(net)}"
                val wsOpts = outbound?.get("ws-opts") as? Map<*, *>
                wsOpts?.get("path")?.toString()?.takeIf { it.isNotEmpty() }?.let { params += "path=${enc(it)}" }
                if (outbound?.get("skip-cert-verify") == true) params += "allowInsecure=1"
                val q = if (params.isNotEmpty()) "?${params.joinToString("&")}" else ""
                "trojan://${enc(pass)}@$hostPart:$port$q#${enc(name)}"
            }
            "ss" -> {
                val cipher = outbound?.get("cipher")?.toString()?.ifEmpty { security } ?: security
                val pass = outbound?.get("password")?.toString() ?: uuid
                val userInfo = base64Encode("$cipher:$pass".toByteArray(Charsets.UTF_8))
                "ss://$userInfo@$hostPart:$port#${enc(name)}"
            }
            "vmess" -> {
                val obj = org.json.JSONObject().apply {
                    put("v", "2")
                    put("ps", name)
                    put("add", server)
                    put("port", port)
                    put("id", outbound?.get("uuid")?.toString() ?: uuid)
                    put("aid", (outbound?.get("alterId") as? Number)?.toInt() ?: 0)
                    put("net", outbound?.get("network")?.toString() ?: type.ifEmpty { "tcp" })
                    val isTls = outbound?.get("tls") == true || security == "tls"
                    put("tls", if (isTls) "tls" else "")
                    val effectiveSni = outbound?.get("servername")?.toString()?.ifEmpty { sni } ?: sni
                    if (effectiveSni.isNotEmpty()) put("sni", effectiveSni)
                    val wsOpts = outbound?.get("ws-opts") as? Map<*, *>
                    wsOpts?.get("path")?.toString()?.let { put("path", it) }
                }
                val b64 = base64Encode(obj.toString().toByteArray(Charsets.UTF_8))
                "vmess://$b64"
            }
            else -> {
                val realityOpts = outbound?.get("reality-opts") as? Map<*, *>
                val effPbk = realityOpts?.get("public-key")?.toString()?.ifEmpty { pbk } ?: pbk
                val effSid = realityOpts?.get("short-id")?.toString()?.ifEmpty { sid } ?: sid
                val effNet = outbound?.get("network")?.toString()?.ifEmpty { type } ?: type.ifEmpty { "tcp" }
                val effSni = outbound?.get("servername")?.toString()?.ifEmpty { sni } ?: sni
                val effFlow = outbound?.get("flow")?.toString()?.ifEmpty { flow } ?: flow
                val effFp = outbound?.get("client-fingerprint")?.toString().orEmpty()
                val effSec = when {
                    effPbk.isNotEmpty() || security == "reality" -> "reality"
                    outbound?.get("tls") == true || security == "tls" -> "tls"
                    else -> "none"
                }
                val params = mutableListOf<String>()
                params += "type=${enc(effNet)}"
                params += "security=${enc(effSec)}"
                if (effSni.isNotEmpty()) params += "sni=${enc(effSni)}"
                if (effSec == "reality" && effPbk.isNotEmpty()) {
                    params += "pbk=${enc(effPbk)}"
                    if (effSid.isNotEmpty()) params += "sid=${enc(effSid)}"
                    if (spx.isNotEmpty()) params += "spx=${enc(spx)}"
                }
                if (effFlow.isNotEmpty()) params += "flow=${enc(effFlow)}"
                if (effFp.isNotEmpty()) params += "fp=${enc(effFp)}"
                when (effNet) {
                    "ws" -> {
                        val wsOpts = outbound?.get("ws-opts") as? Map<*, *>
                        val p = wsOpts?.get("path")?.toString()?.ifEmpty { path } ?: path
                        if (p.isNotEmpty()) params += "path=${enc(p)}"
                        val hdrs = wsOpts?.get("headers") as? Map<*, *>
                        hdrs?.get("Host")?.toString()?.takeIf { it.isNotEmpty() }?.let { params += "host=${enc(it)}" }
                    }
                    "grpc" -> {
                        val grpcOpts = outbound?.get("grpc-opts") as? Map<*, *>
                        val sn = grpcOpts?.get("grpc-service-name")?.toString()?.ifEmpty { path } ?: path
                        if (sn.isNotEmpty()) params += "serviceName=${enc(sn)}"
                    }
                    "xhttp" -> {
                        val xOpts = outbound?.get("xhttp-opts") as? Map<*, *>
                        val p = xOpts?.get("path")?.toString()?.ifEmpty { path } ?: path
                        if (p.isNotEmpty()) params += "path=${enc(p)}"
                        xOpts?.get("host")?.toString()?.takeIf { it.isNotEmpty() }?.let { params += "host=${enc(it)}" }
                        xOpts?.get("mode")?.toString()?.takeIf { it.isNotEmpty() }?.let { params += "mode=${enc(it)}" }
                    }
                }
                val effUuid = outbound?.get("uuid")?.toString()?.ifEmpty { uuid } ?: uuid
                "vless://${enc(effUuid)}@$hostPart:$port?${params.joinToString("&")}#${enc(name)}"
            }
        }
    }

    private fun base64Encode(data: ByteArray): String {
        val alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        val sb = StringBuilder((data.size + 2) / 3 * 4)
        var i = 0
        while (i < data.size) {
            val b0 = data[i].toInt() and 0xFF
            val b1 = if (i + 1 < data.size) data[i + 1].toInt() and 0xFF else 0
            val b2 = if (i + 2 < data.size) data[i + 2].toInt() and 0xFF else 0
            sb.append(alphabet[b0 shr 2])
            sb.append(alphabet[((b0 and 0x03) shl 4) or (b1 shr 4)])
            sb.append(if (i + 1 < data.size) alphabet[((b1 and 0x0F) shl 2) or (b2 shr 6)] else '=')
            sb.append(if (i + 2 < data.size) alphabet[b2 and 0x3F] else '=')
            i += 3
        }
        return sb.toString()
    }

    fun getDisplayDetails(): String {
        val proto = outbound?.get("type")?.toString()?.uppercase() ?: "VLESS"
        return if (proto != "VLESS") {
            "$proto • $server:$port"
        } else {
            "${security.uppercase()} • ${type.uppercase()} • $server:$port"
        }
    }

    fun isRussianNode(): Boolean {
        if (name.contains("🇷🇺")) return true
        val lower = name.lowercase()
        val words = lower.split(Regex("[^a-zA-Z0-9а-яА-ЯёЁ]+")).filter { it.isNotEmpty() }
        val ruKeywords = setOf(
            "russia", "россия", "российск", "moscow", "москва", "msk", "мск",
            "spb", "спб", "питер", "петербург", "petersburg", "novosibirsk",
            "новосибирск", "ekaterinburg", "екатеринбург", "kazan", "казань"
        )
        if (words.any { it in ruKeywords }) return true
        if (words.contains("ru") || words.contains("rus")) return true
        for (w in words) {
            val cl = w.trim('-')
            if (cl.startsWith("ru") && cl.length >= 3 && cl.substring(2).all { it.isDigit() }) return true
            if (cl.endsWith("ru") && cl.length >= 3 && cl.substring(0, cl.length - 2).all { it.isDigit() }) return true
        }
        val s = server.lowercase()
        if (s.endsWith(".ru") || s.endsWith(".рф") || s.endsWith(".su") || s.endsWith(".xn--p1ai")) return true
        return false
    }
}

enum class Policy(val label: String) {
    SMART("Умный выбор"),
    LATENCY("Быстрый (Мин. RTT)"),
    BALANCE("Сбалансированный"),
    STABLE("Резервный (Fallback)")
}

data class Subscription(
    val id: String,
    var name: String,
    var url: String,
    var updatedAt: Long = 0L,
    var nodesCount: Int = 0,
    var expireTimestamp: Long = 0L,
    var uploadBytes: Long = 0L,
    var downloadBytes: Long = 0L,
    var totalBytes: Long = 0L
) {
    fun getRemainingDaysText(): String? {
        if (expireTimestamp <= 0) return null
        val nowSec = System.currentTimeMillis() / 1000
        val diffSec = expireTimestamp - nowSec
        if (diffSec <= 0) return "⚠️ Истекла"
        val days = (diffSec / 86400).toInt()
        val suffix = when {
            days % 100 in 11..19 -> "дней"
            days % 10 == 1 -> "день"
            days % 10 in 2..4 -> "дня"
            else -> "дней"
        }
        return if (days == 0) "⏳ < 1 дня" else "⏳ $days $suffix"
    }

    fun getExpireFormattedDate(): String? {
        if (expireTimestamp <= 0) return null
        val sdf = java.text.SimpleDateFormat("dd.MM.yyyy", java.util.Locale.getDefault())
        return sdf.format(java.util.Date(expireTimestamp * 1000))
    }
}
