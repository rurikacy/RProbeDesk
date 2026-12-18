use serde_json::{json, Value};
use tauri::{plugin::PluginHandle, Manager, State, Webview, Wry};

#[tauri::command]
async fn run(
    webview: Webview,
    host: State<'_, PluginHandle<Wry>>,
    op: String,
    data: Value,
) -> Result<Value, String> {
    host.run_mobile_plugin_with_webview_async(
        &webview,
        "dispatch",
        json!({ "op": op, "data": data }),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::mobile_entry_point]
fn start() {
    tauri::Builder::default()
        .plugin(
            tauri::plugin::Builder::<Wry>::new("android-host")
                .setup(|app, api| {
                    app.manage(api.register_android_plugin("dev.rprobedesk", "AndroidPlugin")?);
                    Ok(())
                })
                .on_navigation(|_, url| url.host_str() == Some("tauri.localhost"))
                .build(),
        )
        .invoke_handler(tauri::generate_handler![run])
        .run(tauri::generate_context!())
        .expect("RProbeDesk Android runtime");
}
