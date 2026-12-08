//! Native macOS menus and a crisp, theme-aware status-bar mark.
use crate::{i18n, App};
use tray_icon::{
    menu::{
        accelerator::{Accelerator, Code, Modifiers},
        Menu, MenuItem, PredefinedMenuItem, Submenu,
    },
    Icon,
};

pub fn is_active() -> bool {
    objc2::MainThreadMarker::new()
        .is_some_and(|mtm| objc2_app_kit::NSApplication::sharedApplication(mtm).isActive())
}

pub fn hide() {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(mtm).hide(None);
    }
}

fn login_agent_path() -> std::io::Result<std::path::PathBuf> {
    let home = std::env::var_os("HOME")
        .ok_or_else(|| std::io::Error::other("Не найдена домашняя папка"))?;
    Ok(std::path::PathBuf::from(home).join("Library/LaunchAgents/ru.everty.multilink.plist"))
}

fn login_agent() -> std::io::Result<String> {
    let executable = std::env::current_exe()?.to_string_lossy().into_owned();
    let executable = executable
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;");
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>ru.everty.multilink</string>
<key>ProgramArguments</key><array><string>{executable}</string><string>--start-hidden</string></array>
<key>RunAtLoad</key><true/>
<key>LimitLoadToSessionType</key><string>Aqua</string>
</dict></plist>
"#
    ))
}

pub fn autostart_enabled() -> std::io::Result<bool> {
    match std::fs::read_to_string(login_agent_path()?) {
        Ok(contents) => Ok(contents == login_agent()?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn set_autostart(enabled: bool) -> std::io::Result<()> {
    let path = login_agent_path()?;
    if enabled {
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, login_agent()?)
    } else if path.exists() {
        std::fs::remove_file(path)
    } else {
        Ok(())
    }
}

pub fn status_icon(connected: bool) -> Result<Icon, tray_icon::BadIcon> {
    // Render at 4x, downsample to a Retina bitmap. macOS uses the alpha channel
    // as a template, choosing the appropriate colour for the menu bar itself.
    let mut image = image::RgbaImage::new(88, 88);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let x = (x as f32 + 0.5) / 4.0;
        let y = (y as f32 + 0.5) / 4.0;
        let rounded = |inset: f32, radius: f32| {
            let qx = (x - 10.5).abs() - (8.0 - inset - radius);
            let qy = (y - 10.5).abs() - (8.0 - inset - radius);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) <= radius
        };
        let border = rounded(0.0, 4.5) && !rounded(1.5, 3.0);
        let ex = x + (y - 10.5) * 0.16;
        let stem = (6.5..8.1).contains(&ex) && (6.5..14.5).contains(&y);
        let bars = (6.5..14.5).contains(&ex)
            && ((6.5..8.0).contains(&y) || (9.75..11.25).contains(&y) || (13.0..14.5).contains(&y));
        let dot = (x - 17.2).hypot(y - 17.2);
        let filled = if dot < 3.5 {
            if connected {
                dot < 2.1
            } else {
                (1.25..2.1).contains(&dot)
            }
        } else {
            border || stem || bars
        };
        *pixel = image::Rgba([0, 0, 0, if filled { 255 } else { 0 }]);
    }
    let image = image::imageops::resize(&image, 44, 44, image::imageops::FilterType::Lanczos3);
    Icon::from_rgba(image.into_raw(), 44, 44)
}

pub fn install_menu(app: &App) -> tray_icon::menu::Result<Menu> {
    let root = Menu::new();
    let language = app.language();
    let text = |s: &str| i18n::tr(language, s).into_owned();
    let application = Submenu::new("Everty MultiLink", true);
    let item = |id: &str, label: &'static str, key: Option<Code>| {
        let accelerator = key.map(|key| Accelerator::new(Some(Modifiers::SUPER), key));
        let item = MenuItem::with_id(id, text(label), true, accelerator);
        item
    };
    application.append_items(&[
        &item("about", "О программе", None),
        &PredefinedMenuItem::separator(),
        &item("settings", "Настройки…", Some(Code::Comma)),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::services(Some(&text("Службы"))),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::hide(Some(&text("Скрыть MultiLink"))),
        &PredefinedMenuItem::hide_others(Some(&text("Скрыть остальные"))),
        &PredefinedMenuItem::show_all(Some(&text("Показать все"))),
        &PredefinedMenuItem::separator(),
        &item("exit", "Завершить MultiLink", Some(Code::KeyQ)),
    ])?;
    let window = Submenu::new(text("Окно"), true);
    window.append_items(&[
        &item("open", "Открыть MultiLink", Some(Code::KeyO)),
        &item("hide-window", "Закрыть окно", Some(Code::KeyW)),
        &PredefinedMenuItem::minimize(Some(&text("Свернуть"))),
        &PredefinedMenuItem::separator(),
        &item("compact", "Компактное окно", None),
        &item("advanced", "Расширенное окно", None),
    ])?;
    root.append_items(&[&application, &window])?;
    window.set_as_windows_menu_for_nsapp();
    root.init_for_nsapp();
    Ok(root)
}

#[derive(Clone)]
pub struct ApplicationBadge {
    pub name: String,
    pub icon: Option<std::sync::Arc<[u8]>>,
}

/// A bundle rule covers Contents/*; do not disguise an exact executable rule as
/// a whole-application rule. Both manual executable paths and process names stay text.
pub fn rule_bundle(value: &str) -> Option<std::path::PathBuf> {
    let value = value.trim().trim_end_matches('/');
    let value = value.strip_suffix("/Contents/*").unwrap_or(value);
    let path = std::path::Path::new(value);
    (path.is_absolute() && path.extension().is_some_and(|ext| ext == "app"))
        .then(|| path.to_path_buf())
}

pub fn badge_for_rule(
    value: &str,
    cache: &mut std::collections::HashMap<std::path::PathBuf, Option<ApplicationBadge>>,
) -> Option<ApplicationBadge> {
    let path = rule_bundle(value)?;
    if let Some(badge) = cache.get(&path) {
        return badge.clone();
    }
    let badge = if path.is_dir() {
        let fallback = path.file_stem()?.to_string_lossy().into_owned();
        Some(objc2::rc::autoreleasepool(|_| unsafe {
            use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
            // AppKit runs only on the main UI thread, and the cache stores pixels,
            // never Objective-C objects. Missing icons fall back to the generic badge.
            let load = || -> Option<(String, std::sync::Arc<[u8]>)> {
                objc2::MainThreadMarker::new()?;
                let cpath = std::ffi::CString::new(path.to_string_lossy().as_bytes()).ok()?;
                let native_path: Retained<AnyObject> =
                    msg_send![class!(NSString), stringWithUTF8String: cpath.as_ptr()];
                let mut name = fallback.clone();
                let bundle: Option<Retained<AnyObject>> =
                    msg_send![class!(NSBundle), bundleWithPath: &*native_path];
                if let Some(bundle) = bundle {
                    for key in [c"CFBundleDisplayName", c"CFBundleName"] {
                        let native_key: Retained<AnyObject> =
                            msg_send![class!(NSString), stringWithUTF8String: key.as_ptr()];
                        let value: Option<Retained<AnyObject>> =
                            msg_send![&*bundle, objectForInfoDictionaryKey: &*native_key];
                        if let Some(value) = value {
                            let string: bool = msg_send![&*value, isKindOfClass: class!(NSString)];
                            if string {
                                let utf8: *const std::ffi::c_char = msg_send![&*value, UTF8String];
                                if !utf8.is_null() {
                                    let label = std::ffi::CStr::from_ptr(utf8).to_string_lossy();
                                    if !label.is_empty() {
                                        name = label.into_owned();
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                let workspace: Retained<AnyObject> =
                    msg_send![class!(NSWorkspace), sharedWorkspace];
                let image: Retained<AnyObject> = msg_send![&*workspace, iconForFile: &*native_path];
                let tiff: Option<Retained<AnyObject>> = msg_send![&*image, TIFFRepresentation];
                let rep: Option<Retained<AnyObject>> =
                    msg_send![class!(NSBitmapImageRep), imageRepWithData: &*tiff?];
                let properties: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionary];
                let png: Option<Retained<AnyObject>> =
                    msg_send![&*rep?, representationUsingType: 4usize, properties: &*properties];
                let png = png?;
                let length: usize = msg_send![&*png, length];
                let bytes: *const u8 = msg_send![&*png, bytes];
                if bytes.is_null() || length == 0 || length > 16 * 1024 * 1024 {
                    return None;
                }
                let decoded = image::load_from_memory(std::slice::from_raw_parts(bytes, length))
                    .ok()?
                    .to_rgba8();
                if !decoded.pixels().any(|pixel| pixel[3] > 0) {
                    return None;
                }
                let icon = image::imageops::resize(
                    &decoded,
                    64,
                    64,
                    image::imageops::FilterType::Lanczos3,
                );
                Some((name, std::sync::Arc::from(icon.into_raw())))
            };
            match load() {
                Some((name, icon)) => ApplicationBadge {
                    name,
                    icon: Some(icon),
                },
                None => ApplicationBadge {
                    name: fallback,
                    icon: None,
                },
            }
        }))
    } else {
        None
    };
    if cache.len() >= 128 {
        cache.clear();
    }
    cache.insert(path, badge.clone());
    badge
}

#[cfg(test)]
mod application_badge_tests {
    use super::*;
    #[test]
    fn bundle_badges_preserve_the_difference_from_exact_process_paths() {
        let bundle = std::path::PathBuf::from("/Applications/Example.app");
        assert_eq!(
            rule_bundle("/Applications/Example.app"),
            Some(bundle.clone())
        );
        assert_eq!(
            rule_bundle("/Applications/Example.app/Contents/*"),
            Some(bundle)
        );
        assert!(rule_bundle("Example").is_none());
        assert!(rule_bundle("relative/Example.app").is_none());
        assert!(rule_bundle("/Applications/Example.app/Contents/MacOS/Example").is_none());
    }
}
