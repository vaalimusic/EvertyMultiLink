package ru.everty.multilink.service

import android.app.Notification
import android.app.PendingIntent
import android.content.Intent
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.core.app.NotificationCompat
import ru.everty.multilink.EvertyApp
import ru.everty.multilink.BuildConfig
import ru.everty.multilink.R
import ru.everty.multilink.core.MihomoConfigBuilder
import ru.everty.multilink.core.LanRoutes
import ru.everty.multilink.core.LanGateway
import ru.everty.multilink.model.AppSettings
import ru.everty.multilink.model.Policy
import ru.everty.multilink.ui.MainActivity
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.net.HttpURLConnection
import java.net.Proxy
import java.net.URL
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean

class EvertyVpnService : VpnService() {

    companion object {
        private const val TAG = "EvertyVpnService"
        const val ACTION_CONNECT = "ru.everty.multilink.CONNECT"
        const val ACTION_DISCONNECT = "ru.everty.multilink.DISCONNECT"
        const val ACTION_STATE_CHANGED = "ru.everty.multilink.VPN_STATE_CHANGED"
        const val EXTRA_STATE = "vpn_state"
        const val STATE_DISCONNECTED = 0
        const val STATE_CONNECTING = 1
        const val STATE_CONNECTED = 2

        @Volatile var currentState = STATE_DISCONNECTED
            private set
    }

    private var vpnInterface: ParcelFileDescriptor? = null
    @Volatile private var lanDiscovery: java.net.DatagramSocket? = null
    private val isRunning = AtomicBoolean(false)
    private var workerThread: Thread? = null
    private var mihomoProcess: Process? = null
    private val isDisconnecting = AtomicBoolean(false)
    private var connectivityManager: android.net.ConnectivityManager? = null
    private var networkCallback: android.net.ConnectivityManager.NetworkCallback? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_DISCONNECT -> {
                disconnect()
                stopSelf()
            }
            ACTION_CONNECT -> {
                val policy = if (BuildConfig.DEBUG) intent.getStringExtra("testPolicy")
                    ?.let { value -> Policy.entries.firstOrNull { it.name == value } } else null
                connect(policy, BuildConfig.DEBUG && intent.getBooleanExtra("testDiagnostics", false))
            }
        }
        return START_NOT_STICKY
    }

    private fun connect(testPolicy: Policy?, diagnostic: Boolean) {
        isDisconnecting.set(false)
        val settings = AppSettings(this)
        val selectedNode = settings.getSelectedNode()

        // Always satisfy startForeground immediately to avoid ForegroundServiceDidNotStartInTimeException
        val initialText = if (selectedNode != null && selectedNode.isEnabled) "Подключение к ${selectedNode.name}…" else "Инициализация…"
        startForegroundCompat(1001, buildNotification(initialText, false))

        if (selectedNode == null || !selectedNode.isEnabled) {
            Log.w(TAG, "Cannot connect: no active node selected")
            broadcastState(STATE_DISCONNECTED)
            stopForeground(true)
            stopSelf()
            return
        }

        // Clean up any stale process or tun2socks session before connecting
        runCatching {
            mihomoProcess?.let {
                it.destroy()
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    it.destroyForcibly()
                }
            }
        }
        mihomoProcess = null
        runCatching { Tun2Socks.safeStop() }

        broadcastState(STATE_CONNECTING)
        startForegroundCompat(1001, buildNotification("Подключение к ${selectedNode.name}…", false))

        workerThread = Thread {
            try {
                // 1. Prepare Mihomo configuration
                val mihomoDir = File(filesDir, "mihomo").apply { mkdirs() }
                if (settings.isSplitRuEnabled) {
                    assets.open("category-ru.mrs").use { source ->
                        File(mihomoDir, "category-ru.mrs").outputStream().use { source.copyTo(it) }
                    }
                }
                val manager = getSystemService(android.net.ConnectivityManager::class.java)
                val upstreamDns = manager.activeNetwork?.let(manager::getLinkProperties)
                    ?.dnsServers.orEmpty().filterIsInstance<java.net.Inet4Address>()
                    .mapNotNull { it.hostAddress }.distinct()
                val controllerSecret = UUID.randomUUID().toString()
                val lanAddress = if (settings.lanGatewayKey == null) null else LanGateway.address(this)
                val proxyAuth = if (settings.isLocalProxyIsolated) "multilink:${UUID.randomUUID()}" else null
                val mixedPort = if (settings.isLocalProxyIsolated) {
                    runCatching {
                        java.net.ServerSocket(0).use { it.localPort }
                    }.getOrDefault(7890)
                } else {
                    7890
                }
                val configFile = MihomoConfigBuilder.generateConfig(
                    outputDir = mihomoDir,
                    settings = settings,
                    upstreamDns = upstreamDns,
                    controllerSecret = controllerSecret,
                    policy = testPolicy ?: settings.policy,
                    diagnostic = diagnostic,
                    lanAddress = lanAddress,
                    proxyAuth = proxyAuth,
                    mixedPort = mixedPort
                )
                Log.d(TAG, "Generated Mihomo config at ${configFile.absolutePath}")

                // 2. Locate native binaries
                val nativeLibDir = applicationInfo.nativeLibraryDir
                val mihomoBin = File(nativeLibDir, "libmihomo.so")
                val actualMihomo = if (mihomoBin.exists()) mihomoBin.absolutePath else "/data/local/tmp/mihomo"

                // 3. Start Mihomo Core
                Log.d(TAG, "Starting Mihomo process: $actualMihomo -d ${mihomoDir.absolutePath}")
                val mihomoPb = ProcessBuilder(actualMihomo, "-d", mihomoDir.absolutePath, "-f", configFile.absolutePath)
                    .redirectErrorStream(true)
                val proc = mihomoPb.start()
                mihomoProcess = proc

                // Pipe Mihomo logs to Android logcat
                Thread {
                    try {
                        BufferedReader(InputStreamReader(proc.inputStream)).use { reader ->
                            var line: String?
                            while (reader.readLine().also { line = it } != null) {
                                Log.d("MihomoCore", line ?: "")
                            }
                        }
                    } catch (_: Exception) {}
                }.start()

                awaitMihomo(proc, controllerSecret)

                // 4. Establish Android VPN TUN interface
                val sessionTitle = settings.getForcedNode()?.name ?: "MultiLink: ${settings.policy.label}"
                val builder = Builder()
                    .setSession("Everty: $sessionTitle")
                    .addAddress("198.19.255.1", 30)
                    .addDnsServer(MihomoConfigBuilder.VPN_DNS)
                    .setMtu(1400)

                // Safe IPv6 setup: some TV box kernels do not support IPv6 on TUN
                runCatching {
                    builder.addAddress("2001:db8:1234::1", 64)
                }.onFailure { e ->
                    Log.w(TAG, "IPv6 address skipped (unsupported by device kernel): ${e.message}")
                }

                // Safe route setup: fallback to 0.0.0.0/0 if custom route exclusion fails
                runCatching {
                    LanRoutes.addTo(builder)
                }.onFailure { e ->
                    Log.w(TAG, "LanRoutes.addTo failed, adding default route 0.0.0.0/0: ${e.message}")
                    runCatching { builder.addRoute("0.0.0.0", 0) }
                }

                // Per-App Split Tunneling or default self-exclusion
                if (settings.isPerAppVpnEnabled && settings.perAppVpnPackages.isNotEmpty()) {
                    if (settings.perAppVpnMode == "INCLUDE") {
                        for (pkg in settings.perAppVpnPackages) {
                            runCatching { builder.addAllowedApplication(pkg) }
                        }
                    } else {
                        for (pkg in settings.perAppVpnPackages) {
                            runCatching { builder.addDisallowedApplication(pkg) }
                        }
                        runCatching { builder.addDisallowedApplication(packageName) }
                    }
                } else {
                    runCatching { builder.addDisallowedApplication(packageName) }
                }

                vpnInterface = runCatching { builder.establish() }.getOrElse { err ->
                    Log.e(TAG, "builder.establish() threw an exception: ${err.message}", err)
                    null
                }

                if (vpnInterface != null) {
                    val pfd = vpnInterface!!
                    val fd = ParcelFileDescriptor.dup(pfd.fileDescriptor).detachFd()
                    pfd.close()
                    vpnInterface = null
                    isRunning.set(true)

                    Log.d(TAG, "VPN TUN established successfully (fd=$fd), starting Tun2Socks...")

                    // 5. Start Tun2Socks in-process via JNI (MTU 1400 avoids mobile carrier packet fragmentation)
                    val socksTarget = if (proxyAuth != null) {
                        "socks5://$proxyAuth@127.0.0.1:$mixedPort"
                    } else {
                        "socks5://127.0.0.1:$mixedPort"
                    }
                    Tun2Socks.safeStart(fd, socksTarget, 1400)

                    // 6. Monitor network changes (Wi-Fi <-> Mobile Data) for smooth handover
                    try {
                        connectivityManager = getSystemService(android.net.ConnectivityManager::class.java)
                        val cb = object : android.net.ConnectivityManager.NetworkCallback() {
                            override fun onAvailable(network: android.net.Network) {
                                setUnderlyingNetworks(null)
                            }
                            override fun onLost(network: android.net.Network) {
                                setUnderlyingNetworks(null)
                            }
                            override fun onCapabilitiesChanged(network: android.net.Network, networkCapabilities: android.net.NetworkCapabilities) {
                                setUnderlyingNetworks(null)
                            }
                        }
                        networkCallback = cb
                        connectivityManager?.registerDefaultNetworkCallback(cb)
                    } catch (e: Exception) {
                        Log.w(TAG, "Network callback registration skipped: ${e.message}")
                    }

                    if (lanAddress != null) {
                        java.net.Socket().use { socket ->
                            socket.connect(java.net.InetSocketAddress(lanAddress,
                                ru.everty.multilink.parser.ExtraNodes.LAN_PORT), 500)
                        }
                        lanDiscovery = runCatching { LanGateway.advertise(lanAddress) }.getOrNull()
                    }
                    broadcastState(STATE_CONNECTED)
                    startForegroundCompat(1001, buildNotification("Защищено через ${selectedNode.name}", true))
                    Log.d(TAG, "VPN Connected and Tun2Socks running.")

                    // Keep running while monitoring Mihomo process health
                    while (isRunning.get()) {
                        try {
                            Thread.sleep(1000)
                            val p = mihomoProcess
                            if (p != null && !p.isAlive) {
                                Log.e(TAG, "Mihomo process terminated unexpectedly (exit=${runCatching { p.exitValue() }.getOrNull()})")
                                if (isRunning.get()) {
                                    disconnect()
                                    stopForeground(true)
                                    stopSelf()
                                }
                                break
                            }
                        } catch (_: InterruptedException) {
                            break
                        }
                    }
                } else {
                    Log.e(TAG, "Failed to establish VPN interface (null)")
                    broadcastState(STATE_DISCONNECTED)
                    stopForeground(true)
                    stopSelf()
                }
            } catch (e: InterruptedException) {
                // Service intentionally stopped
            } catch (t: Throwable) {
                Log.e(TAG, "Error starting VPN: ${t.message}", t)
                broadcastState(STATE_DISCONNECTED)
                stopForeground(true)
                stopSelf()
            }
        }.apply { start() }
    }

    private fun awaitMihomo(process: Process, secret: String) {
        val deadline = android.os.SystemClock.elapsedRealtime() + 10_000
        while (process.isAlive && android.os.SystemClock.elapsedRealtime() < deadline) {
            val connection = URL("http://127.0.0.1:9090/version")
                .openConnection(Proxy.NO_PROXY) as HttpURLConnection
            try {
                connection.connectTimeout = 250
                connection.readTimeout = 250
                connection.setRequestProperty("Authorization", "Bearer $secret")
                if (connection.responseCode == 200) return
            } catch (_: java.io.IOException) {
                // Core is still starting.
            } finally {
                connection.disconnect()
            }
            Thread.sleep(100)
        }
        error("Mihomo did not start or rejected its configuration")
    }

    private fun disconnect() {
        if (isDisconnecting.getAndSet(true)) {
            Log.d(TAG, "Already disconnecting, ensuring broadcast is sent")
            broadcastState(STATE_DISCONNECTED)
            return
        }
        Log.d(TAG, "Disconnecting VPN...")
        isRunning.set(false)
        lanDiscovery?.close()
        lanDiscovery = null
        workerThread?.interrupt()
        workerThread = null

        networkCallback?.let {
            runCatching { connectivityManager?.unregisterNetworkCallback(it) }
        }
        networkCallback = null
        connectivityManager = null

        runCatching { Tun2Socks.stop() }.onFailure { Log.e(TAG, "Error stopping Tun2Socks: ${it.message}") }
        runCatching { ru.everty.multilink.core.HeaderCustomHub.stopAll() }
        runCatching {
            mihomoProcess?.let {
                it.destroy()
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    it.destroyForcibly()
                }
            }
        }
        mihomoProcess = null

        runCatching { vpnInterface?.close() }
        vpnInterface = null

        broadcastState(STATE_DISCONNECTED)
        runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
        val nm = getSystemService(android.app.NotificationManager::class.java)
        runCatching { nm?.cancel(1001) }
        isDisconnecting.set(false)
        Log.d(TAG, "VPN Disconnected cleanly.")
    }

    private fun startForegroundCompat(id: Int, notification: Notification) {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                androidx.core.app.ServiceCompat.startForeground(
                    this,
                    id,
                    notification,
                    android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
                )
            } else {
                startForeground(id, notification)
            }
        } catch (e: Throwable) {
            Log.e(TAG, "startForegroundCompat failed: ${e.message}", e)
            runCatching { startForeground(id, notification) }
        }
    }

    private fun broadcastState(state: Int) {
        currentState = state
        val intent = Intent(ACTION_STATE_CHANGED).apply {
            putExtra(EXTRA_STATE, state)
            setPackage(packageName)
        }
        sendBroadcast(intent)
    }

    private fun buildNotification(text: String, isConnected: Boolean): Notification {
        val launchIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val pendingIntent = PendingIntent.getActivity(
            this, 0, launchIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val disconnectIntent = Intent(this, EvertyVpnService::class.java).apply {
            action = ACTION_DISCONNECT
        }
        val disconnectPending = PendingIntent.getService(
            this, 1, disconnectIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val builder = NotificationCompat.Builder(this, EvertyApp.VPN_CHANNEL_ID)
            .setContentTitle("Everty MultiLink")
            .setContentText(text)
            .setSmallIcon(R.drawable.ic_qs_everty)
            .setContentIntent(pendingIntent)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)

        if (isConnected) {
            builder.addAction(android.R.drawable.ic_menu_close_clear_cancel, "Отключить", disconnectPending)
        }

        return builder.build()
    }

    override fun onRevoke() {
        Log.w(TAG, "VPN session revoked by system")
        disconnect()
        stopSelf()
        super.onRevoke()
    }

    override fun onDestroy() {
        disconnect()
        super.onDestroy()
    }
}
