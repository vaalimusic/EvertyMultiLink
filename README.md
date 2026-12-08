# Everty MultiLink

<p align="center">
  <strong>Современный мультиплатформенный клиент умной VPN-маршрутизации для Windows, macOS, Linux, Android и Android TV на базе Mihomo Core.</strong><br>
  <em>Modern cross-platform smart proxy &amp; VPN routing client for Windows, macOS, Linux, Android, and Android TV powered by Mihomo Core.</em>
</p>

<p align="center">
  <a href="https://github.com/vaalimusic/EvertyMultiLink/releases/tag/v1.2.5"><img src="https://img.shields.io/badge/Release-v1.2.5-6FE6B4?style=flat-square" alt="Release v1.2.5" /></a>
  <img src="https://img.shields.io/badge/Language-Rust%20%7C%20Kotlin-DEA584?style=flat-square" alt="Rust &amp; Kotlin" />
  <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android%20%7C%20TV-0078D6?style=flat-square" alt="Platforms" />
  <img src="https://img.shields.io/badge/UI-EvertyUI%20(Zero%20WebView)%20%7C%20Material-2EA043?style=flat-square" alt="UI" />
  <img src="https://img.shields.io/badge/Core-Mihomo%201.19.33-3B82F6?style=flat-square" alt="Mihomo Core" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-F59E0B?style=flat-square" alt="MIT License" /></a>
</p>

<p align="center">
  <a href="#русский">🇷🇺 Русский</a> •
  <a href="#english">🇬🇧 English</a> •
  <a href="https://github.com/vaalimusic/EvertyMultiLink/releases/latest">Скачать / Download</a> •
  <a href="https://t.me/evertymultilink">Telegram сообщество</a> •
  <a href="https://pay.cloudtips.ru/p/8f8f4a60">Поддержать / Donate ❤️</a> •
  <a href="https://desk.everty.ru/opensource">Everty OpenSource</a>
</p>

<p align="center">
  <img src="assets/preview-showcase.png" alt="Everty MultiLink Ecosystem — Windows, macOS, Linux, Android" width="100%" />
</p>

---

<a id="русский"></a>
## 🇷🇺 Русский

### О проекте

**Everty MultiLink** — высокопроизводительный нативный клиент для **Windows, macOS, Linux, Android и Android TV**, реализующий интеллектуальную раздельную маршрутизацию (Split Tunneling), управление пулами серверов и мгновенную синхронизацию между устройствами через QR-коды и локальную сеть Wi-Fi без облачных посредников.

- **Автор проекта:** [Артур Валиев (Arthur Valiev)](https://desk.everty.ru/opensource)
- **Telegram сообщество:** [https://t.me/evertymultilink](https://t.me/evertymultilink)
- **Лицензия:** [MIT License](LICENSE)
- **Поддержать разработку:** [CloudTips Donate ❤️](https://pay.cloudtips.ru/p/8f8f4a60)
- **Экосистема проектов:** [https://desk.everty.ru/opensource](https://desk.everty.ru/opensource)

---

### Поддерживаемые платформы

| Платформа | Архитектура и пакеты | Сетевые режимы | Хранилище ключей | Особенности и документация |
| :--- | :--- | :--- | :--- | :--- |
| **Windows 10 / 11** | `x64` (`setup.exe`, `portable.zip`) | TUN (Wintun), System Proxy (WinINet) | Windows DPAPI | Трей, автозапуск, изоляция прокси, патчер Antigravity |
| **macOS** | `Apple Silicon (arm64)`, `Intel (amd64)` (`.zip` / `.app`) | TUN (`utun198`), System Proxy | Связка ключей macOS | Значок в строке меню, LaunchAgent, выбор `.app` с иконками, [подробнее](docs/macos.md) |
| **Linux** | `x86_64` (`.deb`, `.rpm`, glibc 2.39+) | TUN (`/dev/net/tun`), System Proxy (GNOME) | Secret Service (`secret-tool`) | XDG Autostart, `setcap` только на ядро, без трея в 1.2.5, [подробнее](docs/linux.md) |
| **Android / Android TV** | `arm64-v8a`, `armeabi-v7a`, `x86_64`, `universal` (подписанные `.apk`) | VpnService (TUN), Per-App VPN | Локальное хранилище Android | D-pad управление для TV, Quick Settings Tile, тёмная тема |

> [!NOTE]
> **Linux x86_64 (DEB/RPM)** — первый выпуск в рамках релиза `1.2.5` (Ubuntu 24.04+ и RPM-дистрибутивы с glibc 2.39+, например Fedora 41+). Сборка и установочные проверки выполняются в GitHub Actions; работу реального VPN-соединения, DNS и восстановление сети рекомендуется дополнительно проверять в целевой системе. Подробности и ограничения — в [docs/linux.md](docs/linux.md).

---

### Ключевые возможности

1. **⚡ Нативный интерфейс с нулевым оверхедом (Zero WebView):**
   - **Windows, macOS и Linux:** чистый Rust и собственная библиотека отрисовки **EvertyUI** (< 25 МБ ОЗУ, мгновенный старт, без Electron/Chromium).
   - **Android & Android TV:** нативный Kotlin + Material Design с полной поддержкой пульта Android TV (D-pad), тёмной темой и плиткой в шторке (Quick Settings Tile).
2. **🔄 Умная раздельная маршрутизация (Split Tunneling):**
   - Прямой доступ для российских сервисов (банки, Госуслуги, `.ru`, `.рф`, Кинопоиск, Яндекс) на максимальной скорости провайдера в обход VPN.
   - Пользовательские правила по доменам, IP-CIDR и приложениям/процессам (`DIRECT` или `PROXY`), включая нативный выбор `.app` с иконками на macOS и Per-App VPN на Android.
   - Поиск по серверам и правилам маршрутизации, а также **временное отключение и включение правил без удаления и перезапуска VPN**.
3. **🌐 Протоколы и импорт конфигураций:**
   - **VLESS** (Reality, Vision, XHTTP, постквантовое шифрование ML-KEM-768), **Hysteria 2** (`hysteria2://`, `hy2://`), **Trojan**, **Shadowsocks**, **VMess**.
   - Импорт из файла или текста клиентских **Xray JSON** (исходящий VLESS) и конфигураций **WireGuard / AmneziaWG** (`.conf`, с сохранением параметров AmneziaWG v3 и нормализацией диапазона `PersistentKeepalive`).
   - Автоматическое определение одиночных узлов и ссылок на подписки, отображение срока подписки (`subscription-userinfo`).
4. **📲 Синхронизация по QR / Wi-Fi и режим LAN-хоста:**
   - Передача подписок, отдельных серверов и состояния отключённых узлов между ПК, смартфоном и Android TV по QR-коду или через локальную сеть Wi-Fi без облачных серверов.
   - **LAN-хост** (выключен по умолчанию; на Windows/macOS в настройках подключения, на Android в меню «Локальная сеть»): раздаёт шифрованный VPN-трафик через правила хоста другим устройствам в домашней сети (TCP/UDP `18992`, обнаружение по UDP `18993`). При выключении и повторном включении ключ обновляется.
5. **🎯 Политики балансировки и диагностика:**
   - `Smart` (умный выбор маршрутов для ключевых сервисов), `Balance` (балансировка нагрузки), `Latency` (минимальный пинг / RTT), `Stable` (отказоустойчивый Fallback).
   - Доступные серверы автоматически показываются первыми при сортировке.
6. **🔒 Безопасность и изоляция:**
   - Изоляция локального прокси от исключённых приложений, отключение слушателя `127.0.0.1:17890` в режиме TUN и защита API управления одноразовым криптографическим токеном.
   - Пользовательский интерфейс всегда работает без повышенных прав; сетевые привилегии получает только ядро или сетевой помощник, а независимый механизм восстановления возвращает исходные настройки сети и DNS при сбое.
7. **🛠️ Патчер Antigravity (Windows и macOS):**
   - На macOS используется контекстный Mach-O патчер с полным бэкапом `.app`, переподписью всего пакета и атомарным откатом через `RENAME_SWAP`. Исключение Library Validation для Electron запрашивает явное согласие.
   - Подробнее: [docs/antigravity-macos.md](docs/antigravity-macos.md) · автономный CLI-скрипт: [`scripts/antigravity_patch.py`](scripts/antigravity_patch.py).

---

### Загрузка и релизы (v1.2.5)

Все готовые сборки и контрольные суммы `.sha256` доступны на странице [GitHub Releases](https://github.com/vaalimusic/EvertyMultiLink/releases/tag/v1.2.5):

| Платформа | Файл | Описание |
| :--- | :--- | :--- |
| **Windows x64** | `EvertyMultiLink-1.2.5-windows-x64-setup.exe` | Рекомендуемый установщик для Windows 10/11 |
| **Windows x64** | `EvertyMultiLink-1.2.5-windows-x64-portable.zip` | Портативная версия (без установки) |
| **macOS Apple Silicon** | `EvertyMultiLink-1.2.5-macos-arm64.zip` | Mac на чипах Apple (M1–M4) |
| **macOS Intel** | `EvertyMultiLink-1.2.5-macos-amd64.zip` | Mac на процессорах Intel |
| **Linux x86_64 (DEB)** | `EvertyMultiLink-1.2.5-linux-x86_64.deb` | Ubuntu 24.04+ / Debian с glibc 2.39+ |
| **Linux x86_64 (RPM)** | `EvertyMultiLink-1.2.5-linux-x86_64.rpm` | Fedora 41+ / RPM-дистрибутивы с glibc 2.39+ |
| **Android (arm64)** | `EvertyMultiLink-1.2.5-arm64-v8a-release.apk` | Современные смартфоны и 64-битные ТВ-приставки |
| **Android (armv7)** | `EvertyMultiLink-1.2.5-armeabi-v7a-release.apk` | 32-битные ТВ и старые смартфоны |
| **Android (x86_64)** | `EvertyMultiLink-1.2.5-x86_64-release.apk` | Эмуляторы Android и x86_64-устройства |
| **Android (Universal)** | `EvertyMultiLink-1.2.5-universal-release.apk` | Универсальный подписанный APK для всех архитектур |

Быстрая установка на Linux:
```bash
# Ubuntu / Debian
sudo apt install ./EvertyMultiLink-1.2.5-linux-x86_64.deb

# Fedora / RPM
sudo dnf install ./EvertyMultiLink-1.2.5-linux-x86_64.rpm
```

---

### Сборка из исходников

#### Windows
```powershell
# Запуск в режиме разработки
cargo run -p multilink-app

# Сборка установщика Inno Setup и portable ZIP
.\installer\build.ps1
```

#### macOS
```bash
# Сборка .app со встроенным Mihomo и ZIP в artifacts/macos
bash installer/build-macos.sh
```
Сборка выполняется под архитектуру текущего Mac. Подробнее: [docs/macos.md](docs/macos.md).

#### Linux (x86_64)
```bash
# На Ubuntu 24.04 x86_64 после установки зависимостей из .github/workflows/release.yml
cargo test --locked --workspace
bash installer/build-linux.sh
```
Пакеты `.deb`, `.rpm` и контрольные суммы появятся в `artifacts/linux`. Подробнее: [docs/linux.md](docs/linux.md).

#### Android / Android TV
```bash
cd android
./gradlew assembleRelease
```

---

<a id="english"></a>
## 🇬🇧 English

### About The Project

**Everty MultiLink** is a high-performance native smart VPN & proxy routing client for **Windows, macOS, Linux, Android, and Android TV**, featuring intelligent split tunneling, multi-protocol server management, and zero-cloud QR / Wi-Fi synchronization between devices.

- **Author:** [Arthur Valiev](https://desk.everty.ru/opensource)
- **Telegram Community:** [https://t.me/evertymultilink](https://t.me/evertymultilink)
- **License:** [MIT License](LICENSE)
- **Support Development:** [CloudTips Donate ❤️](https://pay.cloudtips.ru/p/8f8f4a60)
- **Open-Source Ecosystem:** [https://desk.everty.ru/opensource](https://desk.everty.ru/opensource)

---

### Supported Platforms

| Platform | Architectures & Packages | Network Modes | Secret Storage | Highlights & Docs |
| :--- | :--- | :--- | :--- | :--- |
| **Windows 10 / 11** | `x64` (`setup.exe`, `portable.zip`) | TUN (Wintun), System Proxy (WinINet) | Windows DPAPI | System tray, autostart, proxy isolation, Antigravity patcher |
| **macOS** | `Apple Silicon (arm64)`, `Intel (amd64)` (`.zip` / `.app`) | TUN (`utun198`), System Proxy | macOS Keychain | Menu bar icon, LaunchAgent, native `.app` picker, [docs/macos.md](docs/macos.md) |
| **Linux** | `x86_64` (`.deb`, `.rpm`, glibc 2.39+) | TUN (`/dev/net/tun`), System Proxy (GNOME) | Secret Service (`secret-tool`) | XDG Autostart, `setcap` on core only, no tray in 1.2.5, [docs/linux.md](docs/linux.md) |
| **Android / Android TV** | `arm64-v8a`, `armeabi-v7a`, `x86_64`, `universal` (signed `.apk`) | VpnService (TUN), Per-App VPN | Android local storage | Full TV D-pad support, Quick Settings Tile, dark theme |

> [!NOTE]
> **Linux x86_64 (DEB/RPM)** is introduced in release `1.2.5` (targeting Ubuntu 24.04+ and glibc 2.39+ RPM distros such as Fedora 41+). Packaging and desktop smoke checks run in GitHub Actions; live VPN connectivity, DNS, and crash recovery should be verified in your target Linux environment. See [docs/linux.md](docs/linux.md) for details and limitations.

---

### Key Features

1. **⚡ Zero WebView Native UI:**
   - **Windows, macOS & Linux:** Built in pure Rust with the custom **EvertyUI** canvas rasterizer (< 25 MB RAM, instant startup, zero Electron/Chromium overhead).
   - **Android & Android TV:** Native Kotlin + Material Design with full Android TV D-pad navigation, Quick Settings Tile, and Android 14/15 foreground service reliability.
2. **🔄 Smart Split Tunneling:**
   - Direct routing for local/national domains (`.ru`, `.рф`, banking, public services) bypassing VPN at full ISP throughput.
   - Custom domain, IP-CIDR, and application/process rules (`DIRECT` vs `PROXY`), including native `.app` selection with real icons on macOS and Per-App VPN on Android.
   - Instant search across servers and routing rules, plus **live rule enable/disable toggles without deleting rules or restarting the VPN**.
3. **🌐 Broad Protocol & Config Import Support:**
   - **VLESS** (Reality, Vision, XHTTP, ML-KEM-768 post-quantum encryption), **Hysteria 2** (`hysteria2://`, `hy2://`), **Trojan**, **Shadowsocks**, **VMess**.
   - File or text import for client **Xray JSON** (VLESS outbound) and **WireGuard / AmneziaWG** `.conf` profiles (preserving AmneziaWG v3 parameters).
   - Automatic detection of single node URIs vs subscription URLs, plus real-time `subscription-userinfo` expiry countdown badges.
4. **📲 Zero-Cloud QR / Wi-Fi Sync & LAN Host:**
   - Transfer subscriptions, individual nodes, and disabled server states across desktop, phone, and Android TV over QR or local Wi-Fi with no third-party servers.
   - **LAN Host** (disabled by default): share encrypted VPN routing with other devices on the same local network using the host's routing rules (TCP/UDP `18992`, LAN discovery on UDP `18993`).
5. **🎯 Adaptive Routing Policies:**
   - `Smart` (per-service route probing), `Balance` (load balancing), `Latency` (lowest RTT), and `Stable` (high-availability failover).
   - Reachable servers are automatically prioritized when sorting.
6. **🔒 Security & Local Proxy Isolation:**
   - Isolates local proxy listeners from excluded apps, disables port `17890` in TUN mode, and protects the Mihomo control API with one-time cryptographic tokens.
   - Desktop UI always runs unprivileged; elevated capabilities are scoped strictly to the core/helper with automatic network & DNS restoration on crash.
7. **🛠️ Antigravity Patcher (Windows & macOS):**
   - Context-aware macOS Mach-O patcher with full `.app` backup, deep re-signing, explicit consent for Electron library validation, and atomic `RENAME_SWAP` rollback.
   - See [docs/antigravity-macos.md](docs/antigravity-macos.md) and standalone CLI [`scripts/antigravity_patch.py`](scripts/antigravity_patch.py).

---

### Downloads & Releases (v1.2.5)

Pre-built installers, packages, APKs, and `.sha256` checksums are available on [GitHub Releases](https://github.com/vaalimusic/EvertyMultiLink/releases/tag/v1.2.5):

| Platform | Package | Description |
| :--- | :--- | :--- |
| **Windows x64** | `EvertyMultiLink-1.2.5-windows-x64-setup.exe` | Recommended installer for Windows 10/11 |
| **Windows x64** | `EvertyMultiLink-1.2.5-windows-x64-portable.zip` | Standalone portable archive |
| **macOS Apple Silicon** | `EvertyMultiLink-1.2.5-macos-arm64.zip` | Macs with Apple Silicon (M1–M4) |
| **macOS Intel** | `EvertyMultiLink-1.2.5-macos-amd64.zip` | Intel-based Macs |
| **Linux x86_64 (DEB)** | `EvertyMultiLink-1.2.5-linux-x86_64.deb` | Ubuntu 24.04+ / Debian (glibc 2.39+) |
| **Linux x86_64 (RPM)** | `EvertyMultiLink-1.2.5-linux-x86_64.rpm` | Fedora 41+ / glibc 2.39+ RPM distros |
| **Android (arm64)** | `EvertyMultiLink-1.2.5-arm64-v8a-release.apk` | Modern 64-bit phones and Android TV boxes |
| **Android (armv7)** | `EvertyMultiLink-1.2.5-armeabi-v7a-release.apk` | 32-bit legacy devices and smart TVs |
| **Android (x86_64)** | `EvertyMultiLink-1.2.5-x86_64-release.apk` | Android emulators and x86_64 hardware |
| **Android (Universal)** | `EvertyMultiLink-1.2.5-universal-release.apk` | Signed all-in-one APK for all architectures |

---

### Building from Source

#### Windows
```powershell
# Run desktop in development mode
cargo run -p multilink-app

# Build Inno Setup installer and portable ZIP
.\installer\build.ps1
```

#### macOS
```bash
# Build .app bundle with bundled Mihomo and ZIP into artifacts/macos
bash installer/build-macos.sh
```
Builds for the host Mac architecture. See [docs/macos.md](docs/macos.md).

#### Linux (x86_64)
```bash
# On Ubuntu 24.04 x86_64 after installing dependencies listed in .github/workflows/release.yml
cargo test --locked --workspace
bash installer/build-linux.sh
```
Outputs `.deb`, `.rpm`, and `.sha256` files into `artifacts/linux`. See [docs/linux.md](docs/linux.md).

#### Android / Android TV
```bash
cd android
./gradlew assembleRelease
```

---

## Documentation & Support

- **Release Notes:** [docs/releases/1.2.5.md](docs/releases/1.2.5.md)
- **Platform Guides:** [macOS](docs/macos.md) · [Linux](docs/linux.md) · [macOS Antigravity Patcher](docs/antigravity-macos.md)
- **Author:** [Arthur Valiev](https://desk.everty.ru/opensource)
- **Telegram Community:** [https://t.me/evertymultilink](https://t.me/evertymultilink)
- **License:** [MIT License](LICENSE) © 2026 Arthur Valiev
- **Donate:** Support development via [CloudTips](https://pay.cloudtips.ru/p/8f8f4a60) ❤️
