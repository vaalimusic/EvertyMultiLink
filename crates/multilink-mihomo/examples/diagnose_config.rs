//! Validate saved settings using Mihomo without starting a VPN or changing settings.
//! Output redacts string values from settings, including credentials and server names.
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
struct PrivateDirectory(PathBuf);
impl Drop for PrivateDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn strings(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(s) if s.len() >= 4 => out.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
        serde_json::Value::Object(o) => {
            for (key, value) in o {
                if [
                    "password",
                    "secret",
                    "uuid",
                    "private-key",
                    "public-key",
                    "token",
                    "auth",
                    "pre-shared-key",
                ]
                .iter()
                .any(|name| key.contains(name))
                {
                    if let Some(secret) = value.as_str().filter(|s| !s.is_empty()) {
                        out.push(secret.into());
                    }
                }
                strings(value, out);
            }
        }
        _ => {}
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data = multilink_platform::load()?.ok_or("No saved settings")?;
    let settings: multilink_core::Settings = serde_json::from_slice(&data)?;
    let mut redactions = vec![];
    strings(&serde_json::from_slice(&data)?, &mut redactions);
    redactions.sort_by_key(|s| std::cmp::Reverse(s.len()));
    redactions.dedup();
    let dir = PrivateDirectory(
        std::env::temp_dir().join(format!("everty-config-check-{}", uuid::Uuid::new_v4())),
    );
    std::fs::create_dir(&dir.0)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o700))?;
    }
    std::fs::write(
        dir.0.join("category-ru.mrs"),
        include_bytes!("../../../assets/category-ru.mrs"),
    )?;
    println!(
        "Saved configuration: {} nodes ({} enabled), {} rules, TUN={}",
        settings.nodes.len(),
        settings.nodes.iter().filter(|n| n.enabled).count(),
        settings.rules.len(),
        settings.tun
    );
    let binary = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(multilink_mihomo::binary);
    let yaml = multilink_mihomo::config(&settings, "diagnostic-secret")?;
    let mut value: serde_json::Value = serde_yaml::from_str(&yaml)?;
    for variant in ["saved", "without-external-geosite"] {
        if variant != "saved" {
            if let Some(policy) = value["dns"]["nameserver-policy"].as_object_mut() {
                policy.remove("geosite:category-ru");
            }
        }
        let path = dir.0.join("config.yaml");
        let mut options = std::fs::OpenOptions::new();
        options.create(true).truncate(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options
            .open(&path)?
            .write_all(serde_yaml::to_string(&value)?.as_bytes())?;
        let mut child = Command::new(&binary)
            .arg("-t")
            .arg("-d")
            .arg(&dir.0)
            .arg("-f")
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut timed_out = false;
        while child.try_wait()?.is_none() {
            if Instant::now() >= deadline {
                timed_out = true;
                child.kill()?;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let output = child.wait_with_output()?;
        println!(
            "{variant}: success={}, timed_out={timed_out}, status={}",
            output.status.success(),
            output.status
        );
        let mut log = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        for secret in &redactions {
            log = log.replace(secret, "<redacted>");
        }
        for line in log
            .lines()
            .rev()
            .take(12)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            println!("{}", line.chars().take(500).collect::<String>());
        }
        if output.status.success() && !timed_out {
            break;
        }
    }
    Ok(())
}
