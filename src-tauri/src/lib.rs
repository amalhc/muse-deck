use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use uuid::Uuid;

#[tauri::command]
fn open_account_workspace(
    app: tauri::AppHandle,
    account_id: String,
    account_name: String,
) -> Result<(), String> {
    if account_id.is_empty()
        || account_id.len() > 64
        || !account_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Invalid account identifier".into());
    }

    let label = format!("account-{account_id}");
    if let Some(window) = app.get_webview_window(&label) {
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }

    // Account sessions are isolated by a stable per-account browser profile.
    // The remote account webview receives no shell capability / Tauri IPC permissions.
    let profile = Uuid::new_v5(&Uuid::NAMESPACE_OID, account_id.as_bytes());
    let url = WebviewUrl::External(
        "https://muse.ai".parse().map_err(|e: url::ParseError| e.to_string())?,
    );
    let builder = WebviewWindowBuilder::new(&app, &label, url)
        .title(format!("Muse — {}", account_name.chars().take(48).collect::<String>()))
        .inner_size(1100.0, 760.0)
        .resizable(true);

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let builder = builder.profile_identifier(*profile.as_bytes());

    #[cfg(target_os = "linux")]
    let builder = builder.data_directory(
        app.path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?
            .join("account-profiles")
            .join(account_id),
    );

    let _ = profile; // Used by the platform-specific profile configuration above.
    builder.build().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![open_account_workspace])
        .run(tauri::generate_context!())
        .expect("failed to run Muse Deck");
}
