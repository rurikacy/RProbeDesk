#![windows_subsystem = "windows"]

mod device;
mod prefs;
mod update;
mod workspaces;

use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

fn tool(name: &str, custom: &str) -> Result<PathBuf, String> {
    let exe = format!("{name}.exe");
    let path = if custom.is_empty() {
        std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("tools")
            .join("scrcpy")
            .join(&exe)
    } else {
        PathBuf::from(custom)
    };
    if !path.is_absolute()
        || !path.is_file()
        || !path
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case(&exe))
    {
        return Err(format!("未找到 {exe}，请在设置中选择官方工具。"));
    }
    Ok(path)
}

fn dispatch(op: &str, mut data: Value) -> Result<Value, String> {
    match op {
        "version" => Ok(json!(env!("CARGO_PKG_VERSION"))),
        "chooseTool" => {
            let name = match data["name"].as_str() {
                Some(name @ ("adb" | "scrcpy")) => name,
                _ => return Err("工具无效".into()),
            };
            let Some(path) = rfd::FileDialog::new()
                .set_title(format!("选择 {name}.exe"))
                .add_filter("Windows", &["exe"])
                .pick_file()
            else {
                return Ok(Value::Null);
            };
            tool(name, &path.to_string_lossy())?;
            Ok(json!(path))
        }
        "checkUpdate" => update::check(),
        "downloadUpdate" => update::download(data["version"].as_str().unwrap_or_default()),
        "load" | "saveDevice" | "removeDevice" | "select" | "markConnected" | "saveCommand"
        | "removeCommand" | "reorderDevices" | "reorderCommands" | "settings" | "syncImport"
        | "syncExport" | "davTest" | "davDownload" | "davUpload" | "syncApply" => {
            prefs::handle(op, &data)
        }
        op if op.starts_with("apps.") || op.starts_with("files.") => workspaces::handle(op, &data),
        _ => {
            if matches!(op, "connect" | "pair" | "mirror" | "discover") {
                let p = prefs::load()?;
                for name in ["adb", "scrcpy"] {
                    data[name] = p[name].clone();
                }
            }
            device::handle(op, &data)
        }
    }
}

fn title_theme(mode: &Value) -> Option<tauri::Theme> {
    match mode.as_str() {
        Some("light") => Some(tauri::Theme::Light),
        Some("dark") => Some(tauri::Theme::Dark),
        _ => None,
    }
}

#[tauri::command]
async fn run(window: tauri::WebviewWindow, op: String, data: Value) -> Result<Value, String> {
    let change_theme = op == "settings" && data.get("colorMode").is_some();
    let update_install = op == "downloadUpdate";
    let result = tauri::async_runtime::spawn_blocking(move || dispatch(&op, data))
        .await
        .map_err(|e| e.to_string())??;
    if update_install && result.as_bool() == Some(true) {
        window.app_handle().exit(0);
    }
    if change_theme {
        let _ = window.set_theme(title_theme(&result["colorMode"]));
    }
    Ok(result)
}

fn restore(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| restore(app)))
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("navigation")
                .on_navigation(|_, url| url.host_str() == Some("tauri.localhost"))
                .build(),
        )
        .invoke_handler(tauri::generate_handler![run])
        .setup(|app| {
            let prefs = prefs::load().unwrap_or_default();
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_theme(title_theme(&prefs["colorMode"]));
            }
            let en = prefs["language"] == "en";
            let open = MenuItem::with_id(
                app,
                "open",
                if en { "Open" } else { "打开" },
                true,
                None::<&str>,
            )?;
            let quit = MenuItem::with_id(
                app,
                "quit",
                if en { "Quit" } else { "退出" },
                true,
                None::<&str>,
            )?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip(concat!("RProbeDesk ", env!("CARGO_PKG_VERSION")))
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => restore(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        restore(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if prefs::load().is_ok_and(|p| p["closeToTray"] == true) && window.hide().is_ok() {
                    api.prevent_close();
                }
            }
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|_, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                device::shutdown();
            }
        }),
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title("RProbeDesk")
                .set_level(rfd::MessageLevel::Error)
                .set_description(e.to_string())
                .show();
        }
    }
}
