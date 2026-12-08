//! Linux desktop integration. The UI remains unprivileged; only the packaged
//! root-owned Mihomo executable receives network capabilities from the installer.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/nonexistent"))
}
fn xdg(variable: &str, fallback: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}
pub fn data_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("everty-multilink")
}
fn private_dir() -> io::Result<PathBuf> {
    let path = data_dir();
    fs::create_dir_all(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    Ok(path)
}
pub fn instance_lock() -> io::Result<fs::File> {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(private_dir()?.join("instance.lock"))?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(io::Error::other("Приложение уже запущено"));
    }
    Ok(file)
}
pub fn open_url(url: &str) -> io::Result<()> {
    if Command::new("xdg-open").arg(url).status()?.success() {
        Ok(())
    } else {
        Err(io::Error::other("Не удалось открыть браузер"))
    }
}
pub fn file_dialog(save: bool, filename: &str) -> io::Result<Option<PathBuf>> {
    let mut command = Command::new("zenity");
    command.args(["--file-selection", "--title=Everty MultiLink"]);
    if save {
        command
            .args(["--save", "--confirm-overwrite"])
            .arg(format!("--filename={filename}"));
    }
    let output = match command.output() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let mut command = Command::new("kdialog");
            command
                .arg(if save {
                    "--getsavefilename"
                } else {
                    "--getopenfilename"
                })
                .arg(if save { filename } else { "." });
            command
                .output()
                .map_err(|_| io::Error::other("Для выбора файла установите zenity или kdialog"))?
        }
        other => other?,
    };
    if output.status.code() == Some(1) {
        return Ok(None);
    }
    if !output.status.success() {
        return Err(io::Error::other("Не удалось открыть диалог файлов"));
    }
    let path = String::from_utf8(output.stdout).map_err(io::Error::other)?;
    let path = path.trim_end_matches(['\r', '\n']);
    Ok((!path.is_empty()).then(|| PathBuf::from(path)))
}

static STORAGE_BLOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Do not overwrite an existing keyring item with empty defaults after a failed
/// startup read. Unlock the keyring and restart the app to load the real state.
pub fn protect_unread_settings() {
    STORAGE_BLOCKED.store(true, std::sync::atomic::Ordering::SeqCst);
}

// Secret Service stores the entire serialized settings in the user's keyring.
// No credentials on argv and no fallback to plaintext files.
pub fn save(bytes: &[u8]) -> io::Result<()> {
    if STORAGE_BLOCKED.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(io::Error::other("Сохранение заблокировано после ошибки чтения. Разблокируйте связку ключей и перезапустите приложение, чтобы сохранить прежние конфиги"));
    }
    let mut child = Command::new("secret-tool")
        .args([
            "store",
            "--label=Everty MultiLink",
            "application",
            "ru.everty.multilink",
            "account",
            "settings",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(keyring_error)?;
    let write = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("Secret Service stdin"))?
        .write_all(bytes);
    if let Err(e) = write {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e);
    }
    let output = child.wait_with_output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(keyring_error("Хранилище заблокировано или недоступно"))
    }
}
pub fn load() -> io::Result<Option<Vec<u8>>> {
    let output = Command::new("secret-tool")
        .args([
            "lookup",
            "application",
            "ru.everty.multilink",
            "account",
            "settings",
        ])
        .output()
        .map_err(keyring_error)?;
    if output.status.success() {
        let mut bytes = output.stdout;
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        Ok(Some(bytes))
    } else if output.status.code() == Some(1) && output.stderr.is_empty() {
        Ok(None)
    } else {
        Err(keyring_error("Хранилище заблокировано или недоступно"))
    }
}
fn keyring_error(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("Не удалось открыть Secret Service: {error}. Нужны secret-tool и разблокированное хранилище ключей"))
}
pub fn check_tun_permissions(binary: &Path) -> io::Result<()> {
    if !Path::new("/dev/net/tun").exists() {
        return Err(io::Error::other("В системе недоступен /dev/net/tun"));
    }
    let output = Command::new("getcap").arg(binary).output()?;
    let caps = String::from_utf8_lossy(&output.stdout);
    if output.status.success()
        && caps.contains("cap_net_admin")
        && caps.contains("cap_net_raw")
        && caps.contains("ep")
    {
        Ok(())
    } else {
        Err(io::Error::other("Ядру Mihomo не назначены сетевые права. Переустановите пакет DEB/RPM; окно приложения запускайте без sudo"))
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct ProxyEntry {
    schema: String,
    key: String,
    before: String,
    applied: String,
}
#[derive(Serialize, Deserialize)]
struct ProxyJournal {
    entries: Vec<ProxyEntry>,
}
fn journal_path() -> PathBuf {
    data_dir().join("gnome-proxy.json")
}
fn setting(schema: &str, key: &str) -> io::Result<String> {
    let output = Command::new("gsettings")
        .args(["get", schema, key])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            "Не удалось прочитать настройки прокси GNOME",
        ));
    }
    Ok(String::from_utf8(output.stdout)
        .map_err(io::Error::other)?
        .trim()
        .to_owned())
}
fn set_setting(schema: &str, key: &str, value: &str) -> io::Result<()> {
    if !Command::new("gsettings")
        .args(["set", schema, key, value])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?
        .success()
        || setting(schema, key)? != value
    {
        return Err(io::Error::other(
            "Не удалось изменить настройки прокси GNOME",
        ));
    }
    Ok(())
}
fn restore_proxy(journal: &ProxyJournal) -> io::Result<()> {
    // Mode first: avoid leaving a manual proxy pointing at a stopped core.
    let mut error = None;
    for entry in journal.entries.iter().rev() {
        let result = (|| {
            let current = setting(&entry.schema, &entry.key)?;
            if current == entry.applied {
                set_setting(&entry.schema, &entry.key, &entry.before)?;
            }
            Ok::<_, io::Error>(())
        })();
        if let Err(e) = result {
            error = Some(e);
        }
    }
    if let Some(e) = error {
        return Err(e);
    }
    match fs::remove_file(journal_path()) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
pub struct SystemProxyGuard {
    journal: Option<ProxyJournal>,
}
impl SystemProxyGuard {
    pub fn enable(port: u16) -> io::Result<Self> {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !desktop.split(':').any(|d| d == "gnome" || d == "unity") {
            return Err(io::Error::other("Автоматический системный прокси поддерживается в GNOME. Используйте TUN или задайте прокси 127.0.0.1:17890 в настройках рабочего стола"));
        }
        recover_system_proxy()?;
        let mut entries = Vec::new();
        for protocol in ["http", "https", "socks"] {
            let schema = format!("org.gnome.system.proxy.{protocol}");
            for (key, applied) in [
                ("host", "'127.0.0.1'".to_owned()),
                ("port", port.to_string()),
            ] {
                entries.push(ProxyEntry {
                    before: setting(&schema, key)?,
                    schema: schema.clone(),
                    key: key.into(),
                    applied,
                });
            }
        }
        // Disable GNOME's same-proxy mode to make the individual values authoritative.
        for (key, applied) in [("use-same-proxy", "false"), ("mode", "'manual'")] {
            let schema = "org.gnome.system.proxy";
            entries.push(ProxyEntry {
                schema: schema.into(),
                key: key.into(),
                before: setting(schema, key)?,
                applied: applied.into(),
            });
        }
        let journal = ProxyJournal { entries };
        let dir = private_dir()?;
        let tmp = dir.join("gnome-proxy.next");
        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp)?;
        file.write_all(&serde_json::to_vec(&journal)?)?;
        file.sync_all()?;
        fs::rename(tmp, journal_path())?;
        let mut guard = Self {
            journal: Some(journal),
        };
        for entry in &guard.journal.as_ref().unwrap().entries {
            if let Err(e) = set_setting(&entry.schema, &entry.key, &entry.applied) {
                let _ = guard.restore();
                return Err(e);
            }
        }
        Ok(guard)
    }
    pub fn restore(&mut self) -> io::Result<()> {
        if let Some(journal) = &self.journal {
            restore_proxy(journal)?;
            self.journal = None;
        }
        Ok(())
    }
}
impl Drop for SystemProxyGuard {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}
pub fn recover_system_proxy() -> io::Result<bool> {
    let data = match fs::read(journal_path()) {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let journal: ProxyJournal = serde_json::from_slice(&data)?;
    restore_proxy(&journal)?;
    Ok(true)
}

// Parent-death signals alone are insufficient for an executable with file
// capabilities. A separate unprivileged watcher holds a pipe and checks PID
// start time before sending any signals. /proc/PID/exe is deliberately not
// used: file capabilities make the core non-dumpable to an unprivileged watcher.
fn identity(pid: u32) -> io::Result<String> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let (_, rest) = stat
        .rsplit_once(')')
        .ok_or_else(|| io::Error::other("Invalid process stat"))?;
    let start = rest
        .split_whitespace()
        .nth(19)
        .ok_or_else(|| io::Error::other("Missing process start time"))?;
    Ok(start.to_owned())
}
pub struct ChildJob {
    _watchdog: Child,
}
impl ChildJob {
    pub fn attach(child: &Child) -> io::Result<Self> {
        let watchdog = Command::new(std::env::current_exe()?)
            .arg("--linux-child-watchdog")
            .arg(child.id().to_string())
            .arg(identity(child.id())?)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            _watchdog: watchdog,
        })
    }
}
pub fn handle_watchdog_args() -> bool {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("--linux-child-watchdog") {
        return false;
    }
    let Some(pid) = args
        .get(2)
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|p| *p > 1 && *p <= i32::MAX as u32)
    else {
        return true;
    };
    let Some(expected) = args.get(3) else {
        return true;
    };
    let mut byte = [0];
    while io::stdin().read(&mut byte).is_ok_and(|n| n != 0) {}
    if identity(pid).as_ref().ok() == Some(expected) {
        unsafe {
            libc::kill(pid as i32, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && identity(pid).as_ref().ok() == Some(expected) {
            std::thread::sleep(Duration::from_millis(100));
        }
        if identity(pid).as_ref().ok() == Some(expected) {
            unsafe {
                libc::kill(pid as i32, libc::SIGKILL);
            }
        }
    }
    // A surviving/new GUI owns the lock and handles its own proxy transaction.
    if let Ok(_lock) = instance_lock() {
        let _ = recover_system_proxy();
    }
    true
}
fn autostart_path() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("autostart/ru.everty.multilink.desktop")
}
fn autostart_content() -> io::Result<String> {
    let executable = std::env::current_exe()?;
    let path = executable
        .to_str()
        .ok_or_else(|| io::Error::other("Некорректный путь приложения"))?;
    let escaped = path
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
        .replace('%', "%%");
    Ok(format!("[Desktop Entry]\nType=Application\nName=Everty MultiLink\nExec=\"{escaped}\"\nIcon=ru.everty.multilink\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"))
}
pub fn autostart_enabled() -> io::Result<bool> {
    match fs::read_to_string(autostart_path()) {
        Ok(data) => Ok(data == autostart_content()?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
pub fn set_autostart(enabled: bool) -> io::Result<()> {
    let path = autostart_path();
    if enabled {
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, autostart_content()?)
    } else if autostart_enabled()? {
        fs::remove_file(path)
    } else if path.exists() {
        Err(io::Error::other("Запись автозапуска изменилась"))
    } else {
        Ok(())
    }
}

/// Give Mihomo time to remove its routes and nftables rules before forcing exit.
pub fn stop_child(child: &mut Child) -> io::Result<()> {
    if child.try_wait()?.is_some() {
        return Ok(());
    }
    if unsafe { libc::kill(child.id() as i32, libc::SIGTERM) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_tracks_process_lifetime() {
        let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let before = identity(child.id()).unwrap();
        assert_eq!(identity(child.id()).unwrap(), before);
        stop_child(&mut child).unwrap();
        child.wait().unwrap();
        assert!(identity(child.id()).is_err());
    }
}
