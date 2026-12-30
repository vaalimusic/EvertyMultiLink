package ru.everty.multilink.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.Build
import android.os.Bundle
import android.text.Editable
import android.text.TextWatcher
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.CheckBox
import android.widget.EditText
import android.widget.ProgressBar
import android.widget.Spinner
import android.widget.Toast
import androidx.core.widget.doAfterTextChanged
import androidx.fragment.app.Fragment
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.button.MaterialButton
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import ru.everty.multilink.R
import ru.everty.multilink.databinding.FragmentRoutingBinding
import ru.everty.multilink.model.AppSettings
import ru.everty.multilink.model.CustomRule
import ru.everty.multilink.service.EvertyVpnService
import java.net.HttpURLConnection
import java.net.URL
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class RoutingFragment : Fragment() {

    private var _binding: FragmentRoutingBinding? = null
    private val binding get() = _binding!!

    private lateinit var settings: AppSettings
    private lateinit var rulesAdapter: CustomRulesAdapter

    override fun onCreateView(
        inflater: LayoutInflater, container: ViewGroup?,
        savedInstanceState: Bundle?
    ): View {
        _binding = FragmentRoutingBinding.inflate(inflater, container, false)
        return binding.root
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        settings = AppSettings(requireContext())

        setupSplitRu()
        setupCustomRules()
        setupPerAppVpn()
        setupProxyIsolation()
        setupAutoUpdateAndProjectLinks()
        setupDiagnostics()

        // TV focus scale animations for clear visibility
        val cardFocusListener = View.OnFocusChangeListener { v, hasFocus ->
            val scale = if (hasFocus) 1.02f else 1.0f
            v.animate().scaleX(scale).scaleY(scale).setDuration(150).start()
        }
        binding.cardSplitRu.onFocusChangeListener = cardFocusListener
        binding.cardPerApp.onFocusChangeListener = cardFocusListener
        binding.cardProxyIsolation.onFocusChangeListener = cardFocusListener
        binding.cardAutoUpdateSub.onFocusChangeListener = cardFocusListener
        binding.cardCloudTipsDonate.onFocusChangeListener = cardFocusListener
        binding.cardAppUpdate.onFocusChangeListener = cardFocusListener
        binding.cardOpenSourceLink.onFocusChangeListener = cardFocusListener
        binding.cardGithubLink.onFocusChangeListener = cardFocusListener
        binding.cardDiagnostics.onFocusChangeListener = cardFocusListener
    }

    private fun setupProxyIsolation() {
        binding.switchProxyIsolation.isChecked = settings.isLocalProxyIsolated
        updateProxyIsolationStatus()

        binding.cardProxyIsolation.setOnClickListener {
            binding.switchProxyIsolation.toggle()
        }

        binding.switchProxyIsolation.setOnCheckedChangeListener { _, isChecked ->
            settings.isLocalProxyIsolated = isChecked
            updateProxyIsolationStatus()
            if (ru.everty.multilink.service.EvertyVpnService.currentState == ru.everty.multilink.service.EvertyVpnService.STATE_CONNECTED) {
                android.widget.Toast.makeText(
                    requireContext(),
                    "Переподключитесь к VPN для применения настроек изоляции",
                    android.widget.Toast.LENGTH_SHORT
                ).show()
            }
        }

        binding.btnProxyIsolationDetails.setOnClickListener {
            showProxyIsolationDialog()
        }
    }

    private fun updateProxyIsolationStatus() {
        if (_binding == null) return
        if (settings.isLocalProxyIsolated) {
            binding.tvProxyIsolationStatus.text = getString(R.string.proxy_isolation_active)
            binding.tvProxyIsolationStatus.setTextColor(
                androidx.core.content.ContextCompat.getColor(requireContext(), R.color.accent_mint)
            )
        } else {
            binding.tvProxyIsolationStatus.text = getString(R.string.proxy_isolation_inactive)
            binding.tvProxyIsolationStatus.setTextColor(
                androidx.core.content.ContextCompat.getColor(requireContext(), R.color.text_muted)
            )
        }
    }

    private fun showProxyIsolationDialog() {
        androidx.appcompat.app.AlertDialog.Builder(requireContext())
            .setTitle(R.string.proxy_isolation_dialog_title)
            .setMessage(R.string.proxy_isolation_dialog_message)
            .setPositiveButton("Понятно", null)
            .show()
    }

    private fun setupAutoUpdateAndProjectLinks() {
        binding.switchAutoUpdateSub.isChecked = settings.isAutoUpdateOnStartEnabled
        binding.cardAutoUpdateSub.setOnClickListener {
            binding.switchAutoUpdateSub.toggle()
        }
        binding.switchAutoUpdateSub.setOnCheckedChangeListener { _, isChecked ->
            settings.isAutoUpdateOnStartEnabled = isChecked
        }

        // Cute pulsating heart animation for CloudTips
        val pulseAnim = android.view.animation.ScaleAnimation(
            1.0f, 1.22f, 1.0f, 1.22f,
            android.view.animation.Animation.RELATIVE_TO_SELF, 0.5f,
            android.view.animation.Animation.RELATIVE_TO_SELF, 0.5f
        ).apply {
            duration = 850
            repeatMode = android.view.animation.Animation.REVERSE
            repeatCount = android.view.animation.Animation.INFINITE
            interpolator = android.view.animation.AccelerateDecelerateInterpolator()
        }
        binding.ivCloudTipsHeart.startAnimation(pulseAnim)

        binding.cardCloudTipsDonate.setOnClickListener {
            openUrl("https://pay.cloudtips.ru/p/8f8f4a60")
        }

        binding.cardOpenSourceLink.setOnClickListener {
            openUrl("https://desk.everty.ru/opensource")
        }

        binding.cardGithubLink.setOnClickListener {
            openUrl("https://github.com/vaalimusic/EvertyMultiLink")
        }

        setupAppUpdates()
    }

    private fun setupAppUpdates() {
        val currentVersion = ru.everty.multilink.update.UpdateChecker.getAppVersion(requireContext())
        binding.tvAppUpdateDesc.text = getString(R.string.update_desc, currentVersion)

        var latestRelease: ru.everty.multilink.update.UpdateChecker.ReleaseInfo? = null

        fun doCheck(showFeedback: Boolean) {
            binding.tvAppUpdateDesc.text = getString(R.string.update_checking)
            binding.btnAppUpdateAction.text = "…"
            Thread {
                val res = ru.everty.multilink.update.UpdateChecker.checkLatestReleaseSync(currentVersion)
                activity?.runOnUiThread {
                    if (_binding == null || !isAdded) return@runOnUiThread
                    val release = res.getOrNull()
                    latestRelease = release
                    if (release != null) {
                        binding.tvAppUpdateDesc.text = getString(R.string.update_available, release.tagName)
                        binding.btnAppUpdateAction.text = getString(R.string.btn_update)
                        binding.btnAppUpdateAction.setTextColor(androidx.core.content.ContextCompat.getColor(requireContext(), R.color.accent_mint))
                        if (showFeedback) {
                            val targetUrl = release.htmlUrl.ifEmpty { "https://github.com/vaalimusic/EvertyMultiLink/releases/latest" }
                            openUrl(targetUrl)
                        }
                    } else {
                        binding.tvAppUpdateDesc.text = getString(R.string.update_latest)
                        binding.btnAppUpdateAction.text = getString(R.string.btn_check_update)
                        if (showFeedback) {
                            android.widget.Toast.makeText(requireContext(), R.string.update_latest, android.widget.Toast.LENGTH_SHORT).show()
                        }
                    }
                }
            }.start()
        }

        binding.cardAppUpdate.setOnClickListener {
            if (latestRelease != null) {
                val targetUrl = latestRelease!!.htmlUrl.ifEmpty { "https://github.com/vaalimusic/EvertyMultiLink/releases/latest" }
                openUrl(targetUrl)
            } else {
                doCheck(true)
            }
        }
        binding.btnAppUpdateAction.setOnClickListener {
            if (latestRelease != null) {
                val targetUrl = latestRelease!!.htmlUrl.ifEmpty { "https://github.com/vaalimusic/EvertyMultiLink/releases/latest" }
                openUrl(targetUrl)
            } else {
                doCheck(true)
            }
        }

        doCheck(false)
    }

    private fun openUrl(url: String) {
        try {
            val browserIntent = Intent(Intent.ACTION_VIEW, android.net.Uri.parse(url))
            startActivity(browserIntent)
        } catch (_: Exception) {
            Toast.makeText(requireContext(), "Не удалось открыть ссылку", Toast.LENGTH_SHORT).show()
        }
    }

    private fun setupSplitRu() {
        binding.switchSplitRu.isChecked = settings.isSplitRuEnabled
        binding.cardSplitRu.setOnClickListener {
            binding.switchSplitRu.toggle()
        }
        binding.switchSplitRu.setOnCheckedChangeListener { _, isChecked ->
            settings.isSplitRuEnabled = isChecked
            Toast.makeText(
                requireContext(),
                if (isChecked) "Прямой доступ для РФ включен" else "Прямой доступ для РФ выключен",
                Toast.LENGTH_SHORT
            ).show()
        }
    }

    private fun setupCustomRules() {
        val actions = listOf("DIRECT (Напрямую)", "PROXY (Через VPN)")
        val spinnerAdapter = ArrayAdapter(requireContext(), android.R.layout.simple_spinner_dropdown_item, actions)
        binding.spinnerRuleAction.adapter = spinnerAdapter

        rulesAdapter = CustomRulesAdapter(
            allRules = settings.getCustomRules(),
            onRuleClick = { rule -> showRuleEditor(existing = rule) },
            onDeleteClick = { rule ->
                settings.deleteCustomRule(rule.id)
                refreshRulesList()
            },
            nodeName = { id -> settings.getNodes().firstOrNull { it.id == id }?.name }
        )

        binding.rvCustomRules.layoutManager = LinearLayoutManager(requireContext())
        binding.rvCustomRules.adapter = rulesAdapter

        binding.etSearchRules.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {
                val query = s?.toString() ?: ""
                binding.btnClearRulesSearch.visibility = if (query.isNotEmpty()) View.VISIBLE else View.GONE
                rulesAdapter.filter(query)
            }
            override fun afterTextChanged(s: Editable?) {}
        })

        binding.btnClearRulesSearch.setOnClickListener {
            binding.etSearchRules.text.clear()
        }

        binding.btnAddRule.setOnClickListener {
            val text = binding.etNewRulePattern.text.toString().trim()
            val isDirect = binding.spinnerRuleAction.selectedItemPosition == 0
            showRuleEditor(initialPattern = text, initialAction = if (isDirect) "DIRECT" else "PROXY")
        }
        binding.btnYoutubeTemplate.setOnClickListener {
            MaterialAlertDialogBuilder(requireContext())
                .setTitle("Шаблон YouTube")
                .setMessage("Объединить страницы, видео, изображения и API YouTube в маршрут через VPN? Существующие правила этих доменов будут обновлены.")
                .setPositiveButton("Добавить") { _, _ ->
                    settings.saveCustomRules(ru.everty.multilink.core.YoutubeRoutes.addTemplate(
                        settings.getCustomRules(), "PROXY", settings.youtubeDomains))
                    refreshRulesList()
                    Toast.makeText(requireContext(), "Шаблон добавлен. Переподключите VPN для применения.", Toast.LENGTH_LONG).show()
                }
                .setNegativeButton("Отмена", null).show()
        }
        binding.switchRouteFailover.isChecked = settings.isRouteFailoverEnabled
        binding.switchRouteFailover.setOnCheckedChangeListener { _, enabled ->
            settings.isRouteFailoverEnabled = enabled
            Toast.makeText(requireContext(), "Переподключите VPN для применения.", Toast.LENGTH_SHORT).show()
        }
    }

    private fun showRuleEditor(
        existing: CustomRule? = null,
        initialPattern: String = "",
        initialAction: String = "DIRECT"
    ) {
        val context = requireContext()
        val root = android.widget.LinearLayout(context).apply {
            orientation = android.widget.LinearLayout.VERTICAL
            setPadding(24, 8, 24, 0)
        }
        val pattern = EditText(context).apply {
            hint = "Домен, IP или package name"
            setSingleLine(true)
            setText(existing?.pattern ?: initialPattern)
        }
        val typeLabels = listOf("Домен: поддомены тоже", "Точное доменное имя", "Ключевое слово домена", "IP-сеть CIDR", "Приложение Android")
        val types = listOf("DOMAIN-SUFFIX", "DOMAIN", "DOMAIN-KEYWORD", "IP-CIDR", "PROCESS-NAME")
        val typeSpinner = Spinner(context).apply {
            adapter = ArrayAdapter(context, android.R.layout.simple_spinner_dropdown_item, typeLabels)
            setSelection(types.indexOf(existing?.type).takeIf { it >= 0 } ?: 0)
        }
        val actionSpinner = Spinner(context).apply {
            adapter = ArrayAdapter(context, android.R.layout.simple_spinner_dropdown_item, listOf(
                "DIRECT · напрямую", "PROXY · через VPN", "REJECT · заблокировать"
            ))
            setSelection(when (existing?.action ?: initialAction) {
                "PROXY" -> 1
                "REJECT" -> 2
                else -> 0
            })
        }
        val enabledNodes = settings.getNodes().filter { it.isEnabled }
        val nodeLabels = listOf("Общий маршрут") + enabledNodes.map { it.name }
        val nodeSpinner = Spinner(context).apply {
            adapter = ArrayAdapter(context, android.R.layout.simple_spinner_dropdown_item, nodeLabels)
            val selectedIndex = enabledNodes.indexOfFirst { it.id == existing?.targetNodeId }
            setSelection(if (selectedIndex < 0) 0 else selectedIndex + 1)
        }
        val appPicker = MaterialButton(context).apply {
            text = "Выбрать установленное приложение"
            isAllCaps = false
        }
        val enabledSwitch = androidx.appcompat.widget.SwitchCompat(context).apply {
            text = "Правило включено"
            isChecked = existing?.isEnabled ?: true
        }
        root.addView(pattern)
        root.addView(typeSpinner)
        root.addView(actionSpinner)
        root.addView(nodeSpinner)
        root.addView(appPicker)
        root.addView(enabledSwitch)
        fun updateControls() {
            val isProxy = actionSpinner.selectedItemPosition == 1
            nodeSpinner.isEnabled = isProxy
            appPicker.visibility = if (typeSpinner.selectedItemPosition == types.lastIndex) View.VISIBLE else View.GONE
            pattern.hint = if (typeSpinner.selectedItemPosition == types.lastIndex) "Пакет Android" else "Домен или IP"
        }
        actionSpinner.onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
            override fun onNothingSelected(parent: android.widget.AdapterView<*>?) = Unit
            override fun onItemSelected(parent: android.widget.AdapterView<*>?, view: View?, position: Int, id: Long) = updateControls()
        }
        typeSpinner.onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
            override fun onNothingSelected(parent: android.widget.AdapterView<*>?) = Unit
            override fun onItemSelected(parent: android.widget.AdapterView<*>?, view: View?, position: Int, id: Long) = updateControls()
        }
        appPicker.setOnClickListener { chooseInstalledApp(pattern) }
        updateControls()

        val dialog = MaterialAlertDialogBuilder(context)
            .setTitle(if (existing == null) "Новое правило" else "Изменить правило")
            .setView(root)
            .setPositiveButton("Сохранить", null)
            .setNeutralButton(if (existing == null) "Закрыть" else "Удалить") { _, _ ->
                if (existing != null) {
                    settings.deleteCustomRule(existing.id)
                    refreshRulesList()
                }
            }
            .setNegativeButton("Отмена", null)
            .create()
        dialog.setOnShowListener {
            dialog.getButton(androidx.appcompat.app.AlertDialog.BUTTON_POSITIVE).setOnClickListener {
                val value = pattern.text.toString().trim()
                if (value.isEmpty()) {
                    pattern.error = "Укажите домен, IP или приложение"
                    return@setOnClickListener
                }
                val selectedType = types[typeSpinner.selectedItemPosition]
                val selectedAction = when (actionSpinner.selectedItemPosition) {
                    1 -> "PROXY"
                    2 -> "REJECT"
                    else -> "DIRECT"
                }
                val selectedNode = if (selectedAction == "PROXY" && nodeSpinner.selectedItemPosition > 0) {
                    enabledNodes.getOrNull(nodeSpinner.selectedItemPosition - 1)?.id
                } else null
                val updated = existing?.copy(
                    pattern = value,
                    type = selectedType,
                    action = selectedAction,
                    targetNodeId = selectedNode,
                    isEnabled = enabledSwitch.isChecked
                ) ?: CustomRule(
                    pattern = value,
                    type = selectedType,
                    action = selectedAction,
                    targetNodeId = selectedNode,
                    isEnabled = enabledSwitch.isChecked
                )
                val current = settings.getCustomRules().toMutableList()
                if (existing != null) current.removeAll { it.id == existing.id }
                current.add(0, updated)
                settings.saveCustomRules(current)
                refreshRulesList()
                binding.etNewRulePattern.text.clear()
                val restartMessage = "Правило сохранено. Переподключите VPN для применения."
                Toast.makeText(context, restartMessage, Toast.LENGTH_LONG).show()
                dialog.dismiss()
            }
        }
        dialog.show()
    }

    private fun chooseInstalledApp(target: EditText) {
        val pm = requireContext().packageManager
        val apps = try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.getInstalledApplications(PackageManager.ApplicationInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                pm.getInstalledApplications(0)
            }
        } catch (_: Exception) {
            emptyList()
        }.filter { pm.getLaunchIntentForPackage(it.packageName) != null }
            .map { info ->
                val label = runCatching { info.loadLabel(pm).toString() }.getOrDefault(info.packageName)
                label to info.packageName
            }.sortedBy { it.first.lowercase(Locale.ROOT) }
        MaterialAlertDialogBuilder(requireContext())
            .setTitle("Выберите приложение")
            .setItems(apps.map { "${it.first} · ${it.second}" }.toTypedArray()) { _, which ->
                target.setText(apps[which].second)
            }
            .setNegativeButton("Отмена", null)
            .show()
    }

    private fun refreshRulesList() {
        rulesAdapter.updateRules(settings.getCustomRules())
        val query = binding.etSearchRules.text?.toString() ?: ""
        if (query.isNotEmpty()) {
            rulesAdapter.filter(query)
        }
    }

    private fun setupPerAppVpn() {
        binding.switchPerAppVpn.isChecked = settings.isPerAppVpnEnabled
        binding.layoutPerAppSettings.visibility = if (settings.isPerAppVpnEnabled) View.VISIBLE else View.GONE

        binding.cardPerApp.setOnClickListener {
            binding.switchPerAppVpn.toggle()
        }

        binding.switchPerAppVpn.setOnCheckedChangeListener { _, isChecked ->
            settings.isPerAppVpnEnabled = isChecked
            binding.layoutPerAppSettings.visibility = if (isChecked) View.VISIBLE else View.GONE
        }

        if (settings.perAppVpnMode == "EXCLUDE") {
            binding.rbPerAppExclude.isChecked = true
        } else {
            binding.rbPerAppInclude.isChecked = true
        }

        binding.rgPerAppMode.setOnCheckedChangeListener { _, checkedId ->
            settings.perAppVpnMode = if (checkedId == R.id.rbPerAppExclude) "EXCLUDE" else "INCLUDE"
            updateSelectAppsButtonText()
        }

        binding.btnSelectApps.setOnClickListener {
            showSelectAppsDialog()
        }

        updateSelectAppsButtonText()
    }

    private fun updateSelectAppsButtonText() {
        val count = settings.perAppVpnPackages.size
        binding.btnSelectApps.text = "📱 Выбрать приложения ($count выбрано)"
    }

    private fun showSelectAppsDialog() {
        val dialogView = LayoutInflater.from(requireContext()).inflate(R.layout.dialog_select_apps, null)
        val etSearch = dialogView.findViewById<EditText>(R.id.etSearchApp)
        val rvApps = dialogView.findViewById<RecyclerView>(R.id.rvAppsList)
        val btnClose = dialogView.findViewById<MaterialButton>(R.id.btnCloseAppsDialog)
        val cbShowSystem = dialogView.findViewById<CheckBox>(R.id.cbShowSystemApps)
        val pbLoading = dialogView.findViewById<ProgressBar>(R.id.pbLoadingApps)

        val selectedSet = settings.perAppVpnPackages.toMutableSet()
        val appsAdapter = AppSelectAdapter(emptyList()) { item ->
            settings.toggleAppPackage(item.packageName)
            updateSelectAppsButtonText()
        }

        rvApps.layoutManager = LinearLayoutManager(requireContext())
        rvApps.adapter = appsAdapter

        etSearch.doAfterTextChanged { text ->
            appsAdapter.filter(text?.toString() ?: "")
        }

        cbShowSystem.setOnCheckedChangeListener { _, isChecked ->
            appsAdapter.setShowSystem(isChecked)
        }

        pbLoading.visibility = View.VISIBLE

        val dialog = MaterialAlertDialogBuilder(requireContext())
            .setView(dialogView)
            .create()

        btnClose.setOnClickListener {
            dialog.dismiss()
        }

        dialog.show()

        val appContext = requireContext().applicationContext
        Thread {
            val pm = appContext.packageManager
            val installedApps: List<ApplicationInfo> = try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    pm.getInstalledApplications(PackageManager.ApplicationInfoFlags.of(0))
                } else {
                    @Suppress("DEPRECATION")
                    pm.getInstalledApplications(0)
                }
            } catch (e: Exception) {
                emptyList()
            }

            val appItems = installedApps.mapNotNull { appInfo ->
                val pkg = appInfo.packageName
                if (pkg == appContext.packageName) return@mapNotNull null

                val launchIntent = pm.getLaunchIntentForPackage(pkg)
                    ?: pm.getLeanbackLaunchIntentForPackage(pkg)
                val isLaunchable = launchIntent != null
                val isSystem = (appInfo.flags and ApplicationInfo.FLAG_SYSTEM) != 0
                    && (appInfo.flags and ApplicationInfo.FLAG_UPDATED_SYSTEM_APP) == 0
                    && !isLaunchable

                val name = try {
                    appInfo.loadLabel(pm).toString()
                } catch (e: Exception) {
                    pkg
                }
                val icon = try {
                    appInfo.loadIcon(pm)
                } catch (e: Exception) {
                    null
                }

                AppInfoItem(
                    name = name,
                    packageName = pkg,
                    icon = icon,
                    isSelected = selectedSet.contains(pkg),
                    isSystem = isSystem
                )
            }.sortedWith(
                compareByDescending<AppInfoItem> { it.isSelected }
                    .thenBy { it.isSystem }
                    .thenBy { it.name.lowercase() }
            )

            activity?.runOnUiThread {
                if (_binding == null || !isAdded) return@runOnUiThread
                pbLoading.visibility = View.GONE
                appsAdapter.setApps(appItems, cbShowSystem.isChecked)
            }
        }.start()
    }

    private fun setupDiagnostics() {
        binding.btnRunDiagnostics.setOnClickListener {
            runDiagnostics()
        }
        binding.btnCopyDiagnostics.setOnClickListener {
            val text = binding.tvDiagnosticsLog.text.toString()
            if (text.isNotEmpty()) {
                val clipboard = requireContext().getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                clipboard?.setPrimaryClip(ClipData.newPlainText("Everty Diagnostics", text))
                Toast.makeText(requireContext(), "Отчет скопирован в буфер обмена", Toast.LENGTH_SHORT).show()
            }
        }
    }

    private fun runDiagnostics() {
        binding.layoutDiagnosticsResults.visibility = View.VISIBLE
        binding.pbDiagnostics.visibility = View.VISIBLE
        binding.btnRunDiagnostics.isEnabled = false
        binding.btnRunDiagnostics.text = "Проверка…"
        binding.tvDiagnosticsLog.text = "⏳ Запуск самодиагностики...\n"

        Thread {
            val sb = StringBuilder()
            val timeFmt = SimpleDateFormat("HH:mm:ss", Locale.getDefault()).format(Date())
            sb.appendLine("═════════════════════════════════")
            sb.appendLine("  Everty MultiLink Диагностика ($timeFmt)")
            sb.appendLine("═════════════════════════════════\n")

            // 1. VPN Service status
            val vpnState = EvertyVpnService.currentState
            val vpnStateStr = when (vpnState) {
                EvertyVpnService.STATE_CONNECTED -> "✅ Подключен (ACTIVE)"
                EvertyVpnService.STATE_CONNECTING -> "🔄 Подключение (CONNECTING)"
                else -> "⭕ Отключен (DISCONNECTED)"
            }
            sb.appendLine("1. СЛУЖБА VPN:")
            sb.appendLine("   • Статус: $vpnStateStr")
            val forcedNode = settings.getForcedNode()
            val selectedNode = settings.getSelectedNode()
            if (forcedNode != null && forcedNode.isEnabled) {
                sb.appendLine("   • Сервер (ФИКС): ${forcedNode.name} (${forcedNode.server}:${forcedNode.port})")
            } else if (selectedNode != null) {
                sb.appendLine("   • Режим: Multi-Link (${settings.policy.label})")
                sb.appendLine("   • Активный узел: ${selectedNode.name} (${selectedNode.server}:${selectedNode.port})")
            } else {
                sb.appendLine("   • Сервер: Не выбран")
            }
            sb.appendLine("   • Разделение РФ (Split-RU): ${if (settings.isSplitRuEnabled) "Включено (Direct)" else "Выключено"}")
            sb.appendLine("   • Изоляция прокси: ${if (settings.isLocalProxyIsolated) "🛡️ Включена (Защищен паролем)" else "Выключена"}")
            sb.appendLine()

            // 2. Local Mihomo Core and Ports
            sb.appendLine("2. ЛОКАЛЬНОЕ ЯДРО:")
            val coreResponsive = runCatching {
                val s = java.net.Socket()
                s.connect(java.net.InetSocketAddress("127.0.0.1", 9090), 400)
                s.close()
                true
            }.getOrDefault(false)
            sb.appendLine("   • API ядра (127.0.0.1:9090): ${if (coreResponsive) "✅ Доступно" else if (vpnState == EvertyVpnService.STATE_CONNECTED) "🔒 Защищено / Скрыто" else "⭕ Не запущено"}")
            sb.appendLine()

            // 3. Network & Internet Check
            sb.appendLine("3. СЕТЬ И ИНТЕРНЕТ:")
            val cm = requireContext().getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            val activeNet = cm?.activeNetwork
            val caps = cm?.getNetworkCapabilities(activeNet)
            val netType = when {
                caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true -> "Wi-Fi"
                caps?.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) == true -> "Мобильная сеть (LTE/5G)"
                caps?.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) == true -> "Ethernet"
                else -> "Не определено"
            }
            sb.appendLine("   • Тип соединения: $netType")

            // DNS Test
            val dnsStart = System.currentTimeMillis()
            val dnsOk = runCatching {
                java.net.InetAddress.getByName("cloudflare.com")
            }.isSuccess
            val dnsTime = System.currentTimeMillis() - dnsStart
            sb.appendLine("   • DNS-резолвинг: ${if (dnsOk) "✅ Успешно ($dnsTime мс)" else "❌ Ошибка"}")
            sb.appendLine()

            // 4. External IP & Location
            sb.appendLine("4. ВНЕШНИЙ IP-АДРЕС:")
            var detectedIp: String? = null
            var detectedCountry: String? = null
            var detectedOrg: String? = null

            // Try ipwho.is or ifconfig.me
            runCatching {
                val url = URL("https://ipwho.is/")
                val conn = url.openConnection() as HttpURLConnection
                conn.connectTimeout = 3000
                conn.readTimeout = 3000
                conn.setRequestProperty("User-Agent", "EvertyMultiLink-Diagnostics")
                if (conn.responseCode == 200) {
                    val body = conn.inputStream.bufferedReader().use { it.readText() }
                    val json = org.json.JSONObject(body)
                    detectedIp = json.optString("ip")
                    val country = json.optString("country")
                    val flag = json.optJSONObject("flag")?.optString("emoji") ?: ""
                    val city = json.optString("city")
                    detectedCountry = "$flag $country, $city".trim()
                    detectedOrg = json.optJSONObject("connection")?.optString("org")
                }
                conn.disconnect()
            }

            if (detectedIp == null) {
                // Fallback to ipify
                runCatching {
                    val url = URL("https://api.ipify.org")
                    val conn = url.openConnection() as HttpURLConnection
                    conn.connectTimeout = 2500
                    conn.readTimeout = 2500
                    if (conn.responseCode == 200) {
                        detectedIp = conn.inputStream.bufferedReader().use { it.readText() }.trim()
                    }
                    conn.disconnect()
                }
            }

            if (detectedIp != null) {
                sb.appendLine("   • IP: $detectedIp")
                if (detectedCountry != null) sb.appendLine("   • Страна/город: $detectedCountry")
                if (detectedOrg != null) sb.appendLine("   • Провайдер: $detectedOrg")
            } else {
                sb.appendLine("   • IP: ⚠️ Не удалось определить (проверьте соединение)")
            }
            sb.appendLine()

            // 5. Service Endpoint Tests
            sb.appendLine("5. ПРОВЕРКА ДОСТУПНОСТИ СЕРВИСОВ:")
            fun testEndpoint(label: String, urlStr: String, expectedCode: Int? = null) {
                val start = System.currentTimeMillis()
                val res = runCatching {
                    val url = URL(urlStr)
                    val conn = url.openConnection() as HttpURLConnection
                    conn.connectTimeout = 3500
                    conn.readTimeout = 3500
                    conn.instanceFollowRedirects = false
                    val code = conn.responseCode
                    conn.disconnect()
                    code
                }
                val elapsed = System.currentTimeMillis() - start
                if (res.isSuccess) {
                    val code = res.getOrNull() ?: 0
                    if (if (expectedCode != null) code == expectedCode else code in 200..399) {
                        sb.appendLine("   • $label: ✅ OK (${code}, ${elapsed} мс)")
                    } else {
                        sb.appendLine("   • $label: ⚠️ Код $code (${elapsed} мс)")
                    }
                } else {
                    sb.appendLine("   • $label: ❌ Недоступен (${elapsed} мс)")
                }
            }

            testEndpoint("Яндекс (ya.ru - RU Direct)", "https://ya.ru")
            testEndpoint("Госуслуги (gosuslugi.ru)", "https://www.gosuslugi.ru")
            testEndpoint("Google (generate_204)", "https://www.google.com/generate_204")
            testEndpoint("Telegram (telegram.org)", "https://telegram.org")
            testEndpoint("YouTube · проверка сервиса", ru.everty.multilink.core.YoutubeRoutes.HEALTH_URL, 204)
            testEndpoint("YouTube · страница (без проверки видео)", "https://www.youtube.com", 200)

            sb.appendLine("\n═════════════════════════════════")
            sb.appendLine("  Диагностика завершена")
            sb.appendLine("═════════════════════════════════")

            val fullReport = sb.toString()
            activity?.runOnUiThread {
                if (_binding != null) {
                    binding.pbDiagnostics.visibility = View.GONE
                    binding.btnRunDiagnostics.isEnabled = true
                    binding.btnRunDiagnostics.text = "Повторить ↻"
                    binding.tvDiagnosticsLog.text = fullReport
                }
            }
        }.start()
    }

    override fun onResume() {
        super.onResume()
        refreshRulesList()
        updateSelectAppsButtonText()
        updateProxyIsolationStatus()
    }

    override fun onDestroyView() {
        super.onDestroyView()
        _binding = null
    }
}
