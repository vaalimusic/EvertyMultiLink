package ru.everty.multilink.ui

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.ColorStateList
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import androidx.core.content.ContextCompat
import androidx.fragment.app.Fragment
import ru.everty.multilink.R
import ru.everty.multilink.databinding.FragmentHomeBinding
import ru.everty.multilink.model.AppSettings
import ru.everty.multilink.model.Policy
import ru.everty.multilink.service.EvertyVpnService

class HomeFragment : Fragment() {

    private var _binding: FragmentHomeBinding? = null
    private val binding get() = _binding!!

    private lateinit var settings: AppSettings
    private val timerHandler = Handler(Looper.getMainLooper())
    private var connectedStartTime: Long = 0L

    private val timerRunnable = object : Runnable {
        override fun run() {
            if (EvertyVpnService.currentState == EvertyVpnService.STATE_CONNECTED) {
                val elapsed = (System.currentTimeMillis() - connectedStartTime) / 1000
                val hours = elapsed / 3600
                val minutes = (elapsed % 3600) / 60
                val seconds = elapsed % 60
                binding.tvConnectionTimer.text = String.format("%02d:%02d:%02d", hours, minutes, seconds)
                timerHandler.postDelayed(this, 1000)
            }
        }
    }

    private val vpnReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val state = intent?.getIntExtra(EvertyVpnService.EXTRA_STATE, EvertyVpnService.STATE_DISCONNECTED)
                ?: EvertyVpnService.STATE_DISCONNECTED
            updateVpnState(state)
        }
    }

    override fun onCreateView(
        inflater: LayoutInflater, container: ViewGroup?,
        savedInstanceState: Bundle?
    ): View {
        _binding = FragmentHomeBinding.inflate(inflater, container, false)
        return binding.root
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        settings = AppSettings(requireContext())

        val isTv = (activity as? MainActivity)?.isTv ?: false
        if (isTv) {
            binding.badgeDeviceMode.text = "📺 Android TV"
            binding.btnHomeScanQr.visibility = View.GONE
        }

        setupListeners()
        updateModeDisplay()
        updateVpnState(EvertyVpnService.currentState)
        checkUpdate()
    }

    private fun checkUpdate() {
        val currentVersion = ru.everty.multilink.update.UpdateChecker.getAppVersion(requireContext())
        Thread {
            val res = ru.everty.multilink.update.UpdateChecker.checkLatestReleaseSync(currentVersion)
            val release = res.getOrNull()
            if (release != null) {
                activity?.runOnUiThread {
                    if (_binding == null || !isAdded) return@runOnUiThread
                    binding.bannerUpdate.visibility = View.VISIBLE
                    binding.tvUpdateBannerText.text = getString(R.string.update_available, release.tagName)
                    val targetUrl = release.htmlUrl.ifEmpty { "https://github.com/vaalimusic/EvertyMultiLink/releases/latest" }
                    binding.bannerUpdate.setOnClickListener {
                        openUrl(targetUrl)
                    }
                    binding.btnUpdateBannerAction.setOnClickListener {
                        openUrl(targetUrl)
                    }
                }
            }
        }.start()
    }

    private fun openUrl(url: String) {
        try {
            val browserIntent = android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url))
            startActivity(browserIntent)
        } catch (_: Exception) {
            android.widget.Toast.makeText(requireContext(), "Не удалось открыть ссылку", android.widget.Toast.LENGTH_SHORT).show()
        }
    }

    private fun setupListeners() {
        binding.frameConnectCircle.setOnClickListener {
            val currentState = EvertyVpnService.currentState
            if (currentState == EvertyVpnService.STATE_CONNECTED || currentState == EvertyVpnService.STATE_CONNECTING) {
                updateVpnState(EvertyVpnService.STATE_DISCONNECTED)
                (activity as? MainActivity)?.toggleVpn()
            } else {
                val audit = ru.everty.multilink.core.RuleValidator.auditRules(settings.getCustomRules())
                if (audit.brokenRules.isNotEmpty()) {
                    val details = buildString {
                        append("Найдено проблемных или несовместимых правил: ${audit.brokenRules.size}.\n\n")
                        audit.brokenRules.take(4).forEach { b ->
                            append("• ${b.rule.type}: ${b.rule.pattern}\n  ${b.reason}\n")
                        }
                        if (audit.brokenRules.size > 4) {
                            append("… и ещё ${audit.brokenRules.size - 4}\n")
                        }
                        append("\nОтключить проблемные правила и подключиться?")
                    }
                    com.google.android.material.dialog.MaterialAlertDialogBuilder(requireContext())
                        .setTitle("⚠️ Проблемные правила")
                        .setMessage(details)
                        .setPositiveButton("Отключить и подключиться") { _, _ ->
                            val brokenIds = audit.brokenRules.map { it.rule.id }.toSet()
                            val updated = settings.getCustomRules().map { r ->
                                if (r.id in brokenIds) r.copy(isEnabled = false) else r
                            }
                            settings.saveCustomRules(updated)
                            updateVpnState(EvertyVpnService.STATE_CONNECTING)
                            (activity as? MainActivity)?.toggleVpn()
                        }
                        .setNegativeButton("Отмена", null)
                        .show()
                } else {
                    updateVpnState(EvertyVpnService.STATE_CONNECTING)
                    (activity as? MainActivity)?.toggleVpn()
                }
            }
        }

        binding.frameConnectCircle.setOnFocusChangeListener { _, hasFocus ->
            val scale = if (hasFocus) 1.08f else 1.0f
            binding.frameConnectCircle.animate()
                .scaleX(scale)
                .scaleY(scale)
                .setDuration(180)
                .start()
        }

        val chipFocusListener = View.OnFocusChangeListener { v, hasFocus ->
            val scale = if (hasFocus) 1.06f else 1.0f
            v.animate().scaleX(scale).scaleY(scale).setDuration(140).start()
        }
        binding.btnModeSmart.onFocusChangeListener = chipFocusListener
        binding.btnModeFastest.onFocusChangeListener = chipFocusListener
        binding.btnModeBalance.onFocusChangeListener = chipFocusListener
        binding.btnHomeLanSync.onFocusChangeListener = chipFocusListener
        binding.btnHomeShareQr.onFocusChangeListener = chipFocusListener

        binding.btnHomeLanSync.setOnClickListener {
            (activity as? MainActivity)?.showLanMenu()
        }

        binding.btnHomeShareQr.setOnClickListener {
            (activity as? MainActivity)?.showShareQrDialog()
        }

        binding.btnHomeScanQr.setOnClickListener {
            (activity as? MainActivity)?.startQrScan()
        }

        binding.btnModeSmart.setOnClickListener {
            settings.policy = Policy.SMART
            updateModeDisplay()
        }

        binding.btnModeFastest.setOnClickListener {
            settings.policy = Policy.LATENCY
            updateModeDisplay()
        }

        binding.btnModeBalance.setOnClickListener {
            settings.policy = Policy.BALANCE
            updateModeDisplay()
        }

        binding.btnResetPin.setOnClickListener {
            settings.forcedNodeId = null
            updateModeDisplay()
            (activity as? MainActivity)?.notifyNodesChanged()
        }
    }

    fun updateModeDisplay() {
        if (_binding == null || !::settings.isInitialized) return

        val forcedNode = settings.getForcedNode()
        val allNodes = settings.getNodes()
        val enabledNodes = allNodes.filter { it.isEnabled }
        binding.badgeActiveNodes.text = "${enabledNodes.size} / ${allNodes.size} узлов"

        if (forcedNode != null && forcedNode.isEnabled) {
            binding.layoutPinnedServer.visibility = View.VISIBLE
            binding.tvPinnedServerName.text = "📌 Зафиксирован: ${forcedNode.name}"
            binding.tvModeTitle.text = "📌 Одиночный режим (Сервер зафиксирован)"
            binding.tvModeDescription.text = "Весь защищённый трафик принудительно направляется только через этот сервер."
        } else {
            binding.layoutPinnedServer.visibility = View.GONE
            binding.tvModeTitle.text = "⚡ Режим: Multi-Link (${settings.policy.label})"
            binding.tvModeDescription.text = "Автоматическая балансировка и выбор наилучшего маршрута без привязки к одному серверу."
        }

        val primaryBg = ContextCompat.getDrawable(requireContext(), R.drawable.btn_primary_selector)
        val secondaryBg = ContextCompat.getDrawable(requireContext(), R.drawable.btn_secondary_selector)

        binding.btnModeSmart.background = if (settings.policy == Policy.SMART) primaryBg else secondaryBg
        binding.btnModeFastest.background = if (settings.policy == Policy.LATENCY) primaryBg else secondaryBg
        binding.btnModeBalance.background = if (settings.policy == Policy.BALANCE) primaryBg else secondaryBg
    }

    fun updateVpnState(state: Int) {
        if (_binding == null) return

        when (state) {
            EvertyVpnService.STATE_CONNECTED -> {
                binding.frameConnectCircle.setBackgroundResource(R.drawable.btn_connect_circle_on)
                binding.ivPowerIcon.imageTintList = ColorStateList.valueOf(ContextCompat.getColor(requireContext(), R.color.accent_green))
                binding.tvConnectAction.text = "ОТКЛЮЧИТЬ"
                binding.tvConnectHint.text = "Нажмите для разъединения"
                binding.tvConnectionStatus.text = "● ЗАЩИЩЕНО"
                binding.tvConnectionStatus.setTextColor(ContextCompat.getColor(requireContext(), R.color.accent_green))
                binding.tvConnectionTimer.visibility = View.VISIBLE
                binding.tvCurrentIp.text = "Трафик защищен • Multi-Link активен"

                if (connectedStartTime == 0L) {
                    connectedStartTime = System.currentTimeMillis()
                    timerHandler.post(timerRunnable)
                }
            }
            EvertyVpnService.STATE_CONNECTING -> {
                binding.frameConnectCircle.setBackgroundResource(R.drawable.btn_connect_circle_connecting)
                binding.ivPowerIcon.imageTintList = ColorStateList.valueOf(ContextCompat.getColor(requireContext(), R.color.accent_orange))
                binding.tvConnectAction.text = "ПОДКЛЮЧЕНИЕ…"
                binding.tvConnectHint.text = "Установка соединения"
                binding.tvConnectionStatus.text = "● ПОДКЛЮЧЕНИЕ…"
                binding.tvConnectionStatus.setTextColor(ContextCompat.getColor(requireContext(), R.color.accent_orange))
            }
            else -> {
                binding.frameConnectCircle.setBackgroundResource(R.drawable.btn_connect_circle_off)
                binding.ivPowerIcon.imageTintList = ColorStateList.valueOf(ContextCompat.getColor(requireContext(), R.color.accent_cyan))
                binding.tvConnectAction.text = "ПОДКЛЮЧИТЬ"
                binding.tvConnectHint.text = "Нажмите для старта"
                binding.tvConnectionStatus.text = "● ОТКЛЮЧЕНО"
                binding.tvConnectionStatus.setTextColor(ContextCompat.getColor(requireContext(), R.color.text_muted))
                binding.tvConnectionTimer.visibility = View.GONE
                binding.tvCurrentIp.text = "Прямой интернет"

                connectedStartTime = 0L
                timerHandler.removeCallbacks(timerRunnable)
            }
        }
    }

    override fun onStart() {
        super.onStart()
        val filter = IntentFilter(EvertyVpnService.ACTION_STATE_CHANGED)
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                requireContext().registerReceiver(vpnReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
            } else {
                requireContext().registerReceiver(vpnReceiver, filter)
            }
        } catch (_: Exception) {}
        updateVpnState(EvertyVpnService.currentState)
    }

    override fun onResume() {
        super.onResume()
        updateModeDisplay()
        updateVpnState(EvertyVpnService.currentState)
        if (EvertyVpnService.currentState == EvertyVpnService.STATE_CONNECTED) {
            timerHandler.removeCallbacks(timerRunnable)
            timerHandler.post(timerRunnable)
        }
    }

    override fun onStop() {
        super.onStop()
        try {
            requireContext().unregisterReceiver(vpnReceiver)
        } catch (_: Exception) {}
        timerHandler.removeCallbacks(timerRunnable)
    }

    override fun onDestroyView() {
        timerHandler.removeCallbacks(timerRunnable)
        super.onDestroyView()
        _binding = null
    }
}
