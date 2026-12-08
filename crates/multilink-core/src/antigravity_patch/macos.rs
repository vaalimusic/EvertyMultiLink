//! The macOS backend shares the standalone offline Python implementation.
use super::*;
use std::path::PathBuf;
const SCRIPT: &str = include_str!("../../../../scripts/antigravity_patch.py");
fn targets() -> Vec<(ComponentKind, PathBuf)> {
    let mut result = vec![(
        ComponentKind::Desktop,
        PathBuf::from("/Applications/Antigravity.app/Contents/Resources/bin/language_server"),
    )];
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        result.push((
            ComponentKind::Desktop,
            home.join("Applications/Antigravity.app/Contents/Resources/bin/language_server"),
        ));
        result.push((ComponentKind::Cli, home.join(".gemini/bin/agy")));
    }
    let mut seen = std::collections::HashSet::new();
    result.retain(|(_, path)| {
        path.is_file() && seen.insert(path.canonicalize().unwrap_or(path.clone()))
    });
    result
}
fn invoke(
    mode: &str,
    path: &std::path::Path,
    allow_local_libraries: bool,
) -> Result<serde_json::Value, String> {
    let mut command = std::process::Command::new("/usr/bin/python3");
    command.args(["-c", SCRIPT, mode]).arg(path);
    if mode == "patch" && allow_local_libraries {
        command.arg("--allow-local-libraries");
    }
    if mode == "patch" || mode == "restore" {
        command.args(["--stop-processes", "--yes"]);
    }
    let output = command
        .output()
        .map_err(|e| format!("Не удалось запустить Python 3: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
}
fn backup_path(path: &std::path::Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.everty-original",
        path.file_name().unwrap().to_string_lossy()
    ))
}
pub fn detect() -> AntigravityPatchReport {
    let all = targets();
    let components: Vec<_> = [ComponentKind::Desktop, ComponentKind::Cli]
        .into_iter()
        .map(|kind| {
            let paths: Vec<_> = all
                .iter()
                .filter(|(k, _)| *k == kind)
                .map(|(_, p)| p)
                .collect();
            let states: Vec<_> = paths
                .iter()
                .map(|p| {
                    invoke("status", p, false)
                        .ok()
                        .and_then(|v| v["state"].as_str().map(str::to_owned))
                })
                .collect();
            let state = if paths.is_empty() {
                PatchState::NotInstalled
            } else if states.iter().any(Option::is_none) {
                PatchState::Unknown
            } else if states.iter().all(|s| s.as_deref() == Some("patched")) {
                PatchState::Patched
            } else if states.iter().any(|s| s.as_deref() == Some("partial")) {
                PatchState::Partial
            } else {
                PatchState::NotPatched
            };
            let has_backup = paths.iter().any(|p| {
                backup_path(p).is_file()
                    || invoke("status", p, false)
                        .ok()
                        .is_some_and(|v| v["backup"].as_bool() == Some(true))
            });
            ComponentStatusReport {
                kind,
                name: kind.label().into(),
                files: paths.iter().map(|p| p.display().to_string()).collect(),
                has_backup,
                state,
            }
        })
        .collect();
    let has_backup = components.iter().any(|c| c.has_backup);
    AntigravityPatchReport {
        components,
        has_backup,
    }
}
pub fn apply(
    kinds: &[ComponentKind],
    allow_local_libraries: bool,
) -> Result<Vec<PatchOperationResult>, String> {
    let mut results = Vec::new();
    for (kind, path) in targets().into_iter().filter(|(k, _)| kinds.contains(k)) {
        let _ = kind;
        let result = invoke("patch", &path, allow_local_libraries);
        results.push(PatchOperationResult {
            success: result.is_ok(),
            target_path: path.display().to_string(),
            message: result
                .map(|_| {
                    "Патч применён; подпись пакета проверена, резервная копия сохранена".into()
                })
                .unwrap_or_else(|e| e),
            new_status: None,
        });
    }
    if results.is_empty() {
        return Err("Бинарники Antigravity для macOS не найдены".into());
    }
    Ok(results)
}
pub fn restore() -> Result<(), String> {
    let mut restored = false;
    for (_, path) in targets() {
        if backup_path(&path).is_file()
            || invoke("status", &path, false)
                .ok()
                .is_some_and(|v| v["backup"].as_bool() == Some(true))
        {
            invoke("restore", &path, false)?;
            restored = true;
        }
    }
    if !restored {
        return Err("Резервные копии macOS-патчера не найдены".into());
    }
    Ok(())
}
