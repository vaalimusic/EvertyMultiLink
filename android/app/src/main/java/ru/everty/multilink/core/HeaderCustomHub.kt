package ru.everty.multilink.core

import org.json.JSONObject
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.SecureRandom
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Local loopback TCP preamble adapter for Xray `fm` (`finalmask` -> `header-custom`) nodes on Android.
 *
 * Because EvertyVpnService excludes its own package from the Android TUN interface
 * (`addDisallowedApplication(packageName)`), outbound sockets created here bypass the VPN
 * without looping or requiring an extra SOCKS5 hop.
 */
object HeaderCustomHub {
    sealed class Part {
        data class Hex(val bytes: ByteArray, val delayMs: Long) : Part()
        data class Rand(val len: Int, val min: Int, val max: Int, val delayMs: Long) : Part()
    }

    data class Mask(
        val clientParts: List<Part>,
        val expectedServer: ByteArray
    )

    private data class Relay(
        val server: ServerSocket,
        val stop: AtomicBoolean
    )

    private val relays = CopyOnWriteArrayList<Relay>()
    private val rng = SecureRandom()

    fun parse(raw: String?): Mask? {
        val trimmed = raw?.trim().orEmpty()
        if (trimmed.isEmpty() || trimmed == "{}") return null
        val obj = JSONObject(trimmed)
        if (obj.length() == 0) return null
        val keys = obj.keys()
        while (keys.hasNext()) {
            if (keys.next() != "tcp") return null
        }
        val tcp = obj.optJSONArray("tcp") ?: return null
        if (tcp.length() == 0) return null
        if (tcp.length() != 1) return null
        val layer = tcp.optJSONObject(0) ?: return null
        if (layer.optString("type") != "header-custom") return null
        val settings = layer.optJSONObject("settings") ?: return null
        val clients = settings.optJSONArray("clients") ?: return null
        val clientSeq = clients.optJSONArray(0) ?: return null

        val parts = ArrayList<Part>(clientSeq.length())
        for (i in 0 until clientSeq.length()) {
            val item = clientSeq.optJSONObject(i) ?: return null
            val delayMs = item.optLong("delay", 0L).coerceAtLeast(0L)
            when (item.optString("type")) {
                "hex" -> {
                    val hex = item.optString("packet", "")
                    val bytes = decodeHex(hex) ?: return null
                    parts.add(Part.Hex(bytes, delayMs))
                }
                "array" -> {
                    val len = item.optInt("rand", 0).coerceIn(0, 4096)
                    val range = item.optString("randRange", "0-255")
                    val dash = range.indexOf('-')
                    if (dash <= 0) return null
                    val min = range.substring(0, dash).trim().toIntOrNull()?.coerceIn(0, 255) ?: return null
                    val max = range.substring(dash + 1).trim().toIntOrNull()?.coerceIn(0, 255) ?: return null
                    if (min > max) return null
                    parts.add(Part.Rand(len, min, max, delayMs))
                }
                else -> return null
            }
        }

        val expected = ArrayList<Byte>()
        val servers = settings.optJSONArray("servers")
        val serverSeq = servers?.optJSONArray(0)
        if (serverSeq != null) {
            for (i in 0 until serverSeq.length()) {
                val item = serverSeq.optJSONObject(i) ?: continue
                if (item.optString("type") == "hex") {
                    val bytes = decodeHex(item.optString("packet", "")) ?: return null
                    for (b in bytes) expected.add(b)
                }
            }
        }
        return Mask(parts, expected.toByteArray())
    }

    fun startRelay(targetHost: String, targetPort: Int, mask: Mask): Int {
        val server = ServerSocket(0, 32, InetAddress.getByName("127.0.0.1"))
        val localPort = server.localPort
        val stop = AtomicBoolean(false)
        relays.add(Relay(server, stop))

        Thread({
            while (!stop.get()) {
                val client = try {
                    server.accept()
                } catch (_: Throwable) {
                    break
                }
                Thread({
                    handleConnection(client, targetHost, targetPort, mask)
                }, "everty-hc-conn").apply {
                    isDaemon = true
                    start()
                }
            }
        }, "everty-hc-$localPort").apply {
            isDaemon = true
            start()
        }
        return localPort
    }

    fun stopAll() {
        for (relay in relays) {
            relay.stop.set(true)
            runCatching { relay.server.close() }
        }
        relays.clear()
    }

    private fun handleConnection(client: Socket, targetHost: String, targetPort: Int, mask: Mask) {
        var remote: Socket? = null
        try {
            client.tcpNoDelay = true
            client.soTimeout = 0
            remote = Socket()
            remote.tcpNoDelay = true
            remote.connect(InetSocketAddress(targetHost, targetPort), 8000)
            remote.soTimeout = 8000

            val rOut = remote.getOutputStream()
            val rIn = remote.getInputStream()
            sendPreambleAndVerify(rOut, rIn, mask)
            remote.soTimeout = 0

            val cIn = client.getInputStream()
            val cOut = client.getOutputStream()
            val t = Thread({
                copyQuietly(cIn, rOut)
                runCatching { remote.shutdownOutput() }
            }, "everty-hc-up").apply {
                isDaemon = true
                start()
            }
            copyQuietly(rIn, cOut)
            runCatching { client.shutdownOutput() }
            runCatching { t.join(500) }
        } catch (_: Throwable) {
            // Connection failed or peer closed during handshake
        } finally {
            runCatching { client.close() }
            runCatching { remote?.close() }
        }
    }

    private fun sendPreambleAndVerify(out: OutputStream, input: InputStream, mask: Mask) {
        val buf = ArrayList<Byte>()
        for (part in mask.clientParts) {
            when (part) {
                is Part.Hex -> {
                    if (part.delayMs > 0 && buf.isNotEmpty()) {
                        out.write(buf.toByteArray())
                        out.flush()
                        buf.clear()
                        Thread.sleep(part.delayMs)
                    } else if (part.delayMs > 0) {
                        Thread.sleep(part.delayMs)
                    }
                    for (b in part.bytes) buf.add(b)
                }
                is Part.Rand -> {
                    if (part.delayMs > 0 && buf.isNotEmpty()) {
                        out.write(buf.toByteArray())
                        out.flush()
                        buf.clear()
                        Thread.sleep(part.delayMs)
                    } else if (part.delayMs > 0) {
                        Thread.sleep(part.delayMs)
                    }
                    val span = (part.max - part.min) + 1
                    repeat(part.len) {
                        buf.add((part.min + rng.nextInt(span)).toByte())
                    }
                }
            }
        }
        if (buf.isNotEmpty()) {
            out.write(buf.toByteArray())
            out.flush()
        }
        if (mask.expectedServer.isNotEmpty()) {
            val ack = ByteArray(mask.expectedServer.size)
            var offset = 0
            while (offset < ack.size) {
                val read = input.read(ack, offset, ack.size - offset)
                if (read <= 0) throw IllegalStateException("Unexpected EOF during header-custom ack")
                offset += read
            }
            if (!ack.contentEquals(mask.expectedServer)) {
                throw IllegalStateException("header-custom server ack mismatch")
            }
        }
    }

    private fun copyQuietly(input: InputStream, output: OutputStream) {
        val buf = ByteArray(16384)
        try {
            while (true) {
                val n = input.read(buf)
                if (n <= 0) break
                output.write(buf, 0, n)
                output.flush()
            }
        } catch (_: Throwable) {
        }
    }

    private fun decodeHex(raw: String): ByteArray? {
        val clean = raw.filter { !it.isWhitespace() }
        if (clean.length % 2 != 0) return null
        return try {
            ByteArray(clean.length / 2) { i ->
                clean.substring(i * 2, i * 2 + 2).toInt(16).toByte()
            }
        } catch (_: NumberFormatException) {
            null
        }
    }
}
