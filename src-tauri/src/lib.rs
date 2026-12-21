use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use uuid::Uuid;

mod wgconf;
mod vault;
mod forwarder;
use forwarder::Forwarder;
use std::sync::Arc;
use tauri::State;
use zeroize::Zeroizing;

#[derive(Clone)]
struct AppState {
    forwarder: Arc<Forwarder>,
}



#[tauri::command]
fn save_wireguard_profile(
    app: tauri::AppHandle,
    profile_name: String,
    config_text: String,
) -> Result<vault::StoredProfile, String> {
    let secret_text = Zeroizing::new(config_text);
    vault::save_profile(&app, &profile_name, &secret_text)
}

#[tauri::command]
fn list_wireguard_profiles(app: tauri::AppHandle) -> Result<Vec<vault::StoredProfile>, String> {
    vault::list_profiles(&app)
}

#[tauri::command]
fn remove_wireguard_profile(app: tauri::AppHandle, profile_id: String) -> Result<(), String> {
    vault::remove_profile(&app, &profile_id)
}

fn account_window_label(account_id: &str) -> Result<String, String> {
    if account_id.is_empty()
        || account_id.len() > 64
        || !account_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Invalid account identifier".into());
    }
    Ok(format!("account-{account_id}"))
}

#[tauri::command]
fn open_account_workspace(
    app: tauri::AppHandle,
    account_id: String,
    account_name: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let label = account_window_label(&account_id)?;
    if let Some(window) = app.get_webview_window(&label) {
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }

    // A deterministic profile ID makes the same account reuse its persistent browser data.
    let profile = Uuid::new_v5(&Uuid::NAMESPACE_OID, account_id.as_bytes());
    let url = WebviewUrl::External(
        "https://muse.ai".parse().map_err(|e: url::ParseError| e.to_string())?,
    );
    let builder = WebviewWindowBuilder::new(&app, &label, url)
        .title(format!("Muse — {}", account_name.chars().take(48).collect::<String>()))
        .inner_size(1100.0, 760.0)
        .resizable(true)
        .proxy_url(url::Url::parse(&state.forwarder.proxy_url()).map_err(|e| e.to_string())?);

    // profile_identifier is supported by Tauri 2.13+ on Windows and macOS.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let builder = builder.profile_identifier(*profile.as_bytes());

    // Linux does not support profile_identifier; isolate the WebView data directory instead.
    #[cfg(target_os = "linux")]
    let builder = builder.data_directory(
        app.path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?
            .join("account-profiles")
            .join(&account_id),
    );

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    return Err("Native account profiles are not supported on this platform yet".into());

    #[allow(unreachable_code)]
    builder.build().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn hide_account_workspace(app: tauri::AppHandle, account_id: String) -> Result<(), String> {
    let label = account_window_label(&account_id)?;
    if let Some(window) = app.get_webview_window(&label) {
        window.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}


#[tauri::command]
async fn forget_account_profile(app: tauri::AppHandle, account_id: String) -> Result<(), String> {
    let label = account_window_label(&account_id)?;
    if app.get_webview_window(&label).is_some() {
        return Err("Close this account window before removing its profile, then retry.".into());
    }

    let profile = Uuid::new_v5(&Uuid::NAMESPACE_OID, account_id.as_bytes());
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let profiles = app.fetch_profile_identifiers().await.map_err(|e| e.to_string())?;
        let id = *profile.as_bytes();
        if profiles.contains(&id) {
            app.remove_profile(id).await.map_err(|e| e.to_string())?;
        }
    }

    #[cfg(target_os = "linux")]
    {
        let profile_dir = app.path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?
            .join("account-profiles")
            .join(&account_id);
        if profile_dir.exists() {
            std::fs::remove_dir_all(profile_dir).map_err(|e| e.to_string())?;
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    return Err("Account profile removal is not supported on this platform yet".into());

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let forwarder = Forwarder::start().expect("failed to start local SOCKS5 forwarder");
    let state = AppState { forwarder: Arc::clone(&forwarder) };

    tauri::Builder::default()
        .manage(state)
        .setup(|app| {
            let window_config = app
                .config()
                .app
                .windows
                .first()
                .ok_or("missing main window configuration")?;
            let mut builder = WebviewWindowBuilder::from_config(app.handle(), window_config)?;
            #[cfg(target_os = "windows")]
            {
                let state = app.state::<AppState>();
                let proxy = url::Url::parse(&state.forwarder.proxy_url())?;
                builder = builder.proxy_url(proxy);
            }
            builder.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_account_workspace,
            hide_account_workspace,
            forget_account_profile,
            save_wireguard_profile,
            list_wireguard_profiles,
            remove_wireguard_profile
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Muse Deck");
}


#[cfg(test)]
mod tests {
    use super::account_window_label;

    #[test]
    fn account_labels_are_validated_and_stable() {
        assert_eq!(
            account_window_label("account_123").unwrap(),
            "account-account_123"
        );
        assert!(account_window_label("").is_err());
        assert!(account_window_label("../escape").is_err());
        assert!(account_window_label("contains spaces").is_err());
        assert!(account_window_label(&"x".repeat(65)).is_err());
    }
}
