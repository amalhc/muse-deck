use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use uuid::Uuid;

use crate::forwarder::{Forwarder, Upstream};
use crate::vault;
use crate::tunnel::{probe_public_ip, Tunnel};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::{thread, time::{Duration, Instant}};
use tauri::State;
use zeroize::Zeroizing;

#[derive(Clone)]
struct AppState {
    forwarder: Arc<Forwarder>,
    tunnel: Arc<Mutex<Option<Tunnel>>>,
    route: Arc<Mutex<RouteStatus>>,
    operation: Arc<Mutex<()>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RouteStatus {
    generation: u64,
    phase: String,
    profile_id: Option<String>,
    direct_ip: Option<String>,
    exit_ip: Option<String>,
    error: Option<String>,
}

impl RouteStatus {
    fn direct(generation: u64) -> Self {
        Self {
            generation,
            phase: "direct".into(),
            profile_id: None,
            direct_ip: None,
            exit_ip: None,
            error: None,
        }
    }
}




#[tauri::command]
fn get_route_status(state: State<'_, AppState>) -> RouteStatus {
    state.route.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
async fn connect_wireguard_profile(
    app: tauri::AppHandle,
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<RouteStatus, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        connect_wireguard_profile_inner(app, profile_id, state)
    })
    .await
    .map_err(|e| format!("VPN worker task failed: {e}"))?
}

fn connect_wireguard_profile_inner(
    app: tauri::AppHandle,
    profile_id: String,
    state: AppState,
) -> Result<RouteStatus, String> {
    // Wry/WebKitGTK does not apply per-WebView proxy configuration on Linux.
    // Refuse to claim VPN routing there until a supported Linux transport exists.
    #[cfg(target_os = "linux")]
    {
        let _ = (app, profile_id, state);
        return Err(
            "Per-account VPN routing is not supported on Linux yet. Profiles can be stored, but connecting is disabled to prevent direct-traffic leaks.".into(),
        );
    }

    #[cfg(not(target_os = "linux"))]
    let _operation = state.operation.lock().unwrap_or_else(|e| e.into_inner());
    state.forwarder.set_mode(Upstream::Blocked);
    hide_account_windows(&app);
    if let Some(mut previous) = state.tunnel.lock().unwrap_or_else(|e| e.into_inner()).take() {
        previous.stop();
    }
    let route_generation = {
        let mut route = state.route.lock().unwrap_or_else(|e| e.into_inner());
        let generation = route.generation.wrapping_add(1);
        *route = RouteStatus {
            generation,
            phase: "connecting".into(),
            profile_id: Some(profile_id.clone()),
            direct_ip: None,
            exit_ip: None,
            error: None,
        };
        generation
    };

    let result: Result<(Tunnel, String, String), String> = (|| {
        let config = vault::load_profile_config(&app, &profile_id)?;
        let direct_ip = probe_public_ip(None)?;
        let mut tunnel = Tunnel::start(&app, &config)?;
        if !tunnel.is_running()? {
            return Err("WireGuard sidecar stopped during startup.".into());
        }
        let proxy_url = tunnel.proxy_url();
        let exit_ip = verify_tunnel_exit_ip(&mut tunnel, proxy_url.as_str(), &direct_ip)?;
        Ok((tunnel, direct_ip, exit_ip))
    })();

    match result {
        Ok((tunnel, direct_ip, exit_ip)) => {
            let port = tunnel.http_port();
            let (username, password) = tunnel.http_credentials();
            *state.tunnel.lock().unwrap_or_else(|e| e.into_inner()) = Some(tunnel);
            state.forwarder.set_mode(Upstream::HttpConnect {
                host: "127.0.0.1".into(),
                port,
                username,
                password,
            });
            let status = RouteStatus {
                generation: route_generation,
                phase: "connected".into(),
                profile_id: Some(profile_id),
                direct_ip: Some(direct_ip),
                exit_ip: Some(exit_ip),
                error: None,
            };
            *state.route.lock().unwrap_or_else(|e| e.into_inner()) = status.clone();
            show_account_windows(&app);
            Ok(status)
        }
        Err(error) => {
            let status = RouteStatus {
                generation: route_generation,
                phase: "failed".into(),
                profile_id: Some(profile_id),
                direct_ip: None,
                exit_ip: None,
                error: Some(error.clone()),
            };
            *state.route.lock().unwrap_or_else(|e| e.into_inner()) = status;
            Err(error)
        }
    }
}

#[tauri::command]
async fn disconnect_wireguard(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<RouteStatus, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || disconnect_wireguard_inner(app, state))
        .await
        .map_err(|e| format!("VPN worker task failed: {e}"))?
}

fn disconnect_wireguard_inner(app: tauri::AppHandle, state: AppState) -> Result<RouteStatus, String> {
    let _operation = state.operation.lock().unwrap_or_else(|e| e.into_inner());
    let route_generation = {
        let mut route = state.route.lock().unwrap_or_else(|e| e.into_inner());
        route.generation = route.generation.wrapping_add(1);
        route.phase = "disconnecting".into();
        route.error = None;
        route.generation
    };
    state.forwarder.set_mode(Upstream::Blocked);
    hide_account_windows(&app);
    if let Some(mut tunnel) = state.tunnel.lock().unwrap_or_else(|e| e.into_inner()).take() {
        tunnel.stop();
    }
    state.forwarder.set_mode(Upstream::Direct);
    let status = RouteStatus::direct(route_generation);
    *state.route.lock().unwrap_or_else(|e| e.into_inner()) = status.clone();
    show_account_windows(&app);
    Ok(status)
}

fn hide_account_windows(app: &tauri::AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with("account-") {
            let _ = window.hide();
        }
    }
}

fn show_account_windows(app: &tauri::AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with("account-") {
            let _ = window.show();
        }
    }
}

fn verify_tunnel_exit_ip(tunnel: &mut Tunnel, proxy_url: &str, direct_ip: &str) -> Result<String, String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut last_error = "VPN exit IP still matches the direct IP.".to_string();
    loop {
        if !tunnel.is_running()? {
            return Err("WireGuard sidecar exited before the tunnel could be verified.".into());
        }
        match probe_public_ip(Some(proxy_url)) {
            Ok(exit_ip) if exit_ip != direct_ip => return Ok(exit_ip),
            Ok(_) => last_error = "VPN exit IP still matches the direct IP.".into(),
            Err(error) => last_error = error,
        }
        if Instant::now() >= deadline {
            return Err(format!("VPN tunnel could not be verified: {last_error}"));
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn route_is_active(state: &AppState, snapshot: &RouteStatus) -> bool {
    let current = state.route.lock().unwrap_or_else(|e| e.into_inner());
    current.phase == "connected"
        && current.profile_id == snapshot.profile_id
        && current.generation == snapshot.generation
}

fn start_tunnel_monitor(app: tauri::AppHandle, state: AppState) {
    let _ = thread::Builder::new()
        .name("muse-deck-tunnel-monitor".into())
        .spawn(move || {
            let mut consecutive_failures = 0u8;
            let mut next_probe = Instant::now();
            loop {
                thread::sleep(Duration::from_secs(3));
                let route_snapshot = state.route.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if route_snapshot.phase != "connected" {
                    consecutive_failures = 0;
                    next_probe = Instant::now() + Duration::from_secs(10);
                    continue;
                }

                let proxy_url = {
                    let mut tunnel_guard = state.tunnel.lock().unwrap_or_else(|e| e.into_inner());
                    match tunnel_guard.as_mut() {
                        Some(tunnel) => match tunnel.is_running() {
                            Ok(true) => Some(tunnel.proxy_url()),
                            _ => None,
                        },
                        None => None,
                    }
                };

                let Some(proxy_url) = proxy_url else {
                    let _operation = state.operation.lock().unwrap_or_else(|e| e.into_inner());
                    if !route_is_active(&state, &route_snapshot) { continue; }
                    state.forwarder.set_mode(Upstream::Blocked);
                    hide_account_windows(&app);
                    if let Some(mut tunnel) = state.tunnel.lock().unwrap_or_else(|e| e.into_inner()).take() {
                        tunnel.stop();
                    }
                    *state.route.lock().unwrap_or_else(|e| e.into_inner()) = RouteStatus {
                        generation: route_snapshot.generation,
                        phase: "failed".into(),
                        profile_id: route_snapshot.profile_id,
                        direct_ip: route_snapshot.direct_ip,
                        exit_ip: None,
                        error: Some("WireGuard sidecar exited unexpectedly. Traffic is blocked.".into()),
                    };
                    continue;
                };

                if Instant::now() < next_probe {
                    continue;
                }
                next_probe = Instant::now() + Duration::from_secs(10);
                let probe_result = probe_public_ip(Some(&proxy_url));
                if !route_is_active(&state, &route_snapshot) { continue; }
                match probe_result {
                    Ok(exit_ip) if Some(exit_ip.as_str()) != route_snapshot.direct_ip.as_deref() => {
                        consecutive_failures = 0;
                        let mut route = state.route.lock().unwrap_or_else(|e| e.into_inner());
                        if route.phase == "connected" && route.generation == route_snapshot.generation {
                            route.exit_ip = Some(exit_ip);
                        }
                    }
                    _ => {
                        consecutive_failures = consecutive_failures.saturating_add(1);
                        if consecutive_failures >= 3 {
                            let _operation = state.operation.lock().unwrap_or_else(|e| e.into_inner());
                            if !route_is_active(&state, &route_snapshot) { continue; }
                            state.forwarder.set_mode(Upstream::Blocked);
                            hide_account_windows(&app);
                            if let Some(mut tunnel) = state.tunnel.lock().unwrap_or_else(|e| e.into_inner()).take() {
                                tunnel.stop();
                            }
                            *state.route.lock().unwrap_or_else(|e| e.into_inner()) = RouteStatus {
                                generation: route_snapshot.generation,
                                phase: "failed".into(),
                                profile_id: route_snapshot.profile_id,
                                direct_ip: route_snapshot.direct_ip,
                                exit_ip: None,
                                error: Some("VPN health or exit-IP verification failed repeatedly. Traffic is blocked.".into()),
                            };
                        }
                    }
                }
            }
        });
}

#[tauri::command]
fn save_wireguard_profile(
    app: tauri::AppHandle,
    profile_name: String,
    config_text: String,
) -> Result<vault::StoredProfile, String> {
    let secret_text = Zeroizing::new(config_text);
    vault::save_profile(&app, &profile_name, secret_text.as_str())
}

#[tauri::command]
fn list_wireguard_profiles(app: tauri::AppHandle) -> Result<Vec<vault::StoredProfile>, String> {
    vault::list_profiles(&app)
}

#[tauri::command]
fn remove_wireguard_profile(
    app: tauri::AppHandle,
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let _operation = state.operation.lock().unwrap_or_else(|e| e.into_inner());
    let route = state.route.lock().unwrap_or_else(|e| e.into_inner());
    if route.profile_id.as_deref() == Some(profile_id.as_str())
        && (route.phase == "connected" || route.phase == "connecting")
    {
        return Err("Disconnect this VPN profile before deleting it.".into());
    }
    drop(route);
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
async fn open_account_workspace(
    app: tauri::AppHandle,
    account_id: String,
    account_name: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let _operation = state.operation.try_lock()
        .map_err(|_| "Route is changing; wait before opening an account window.".to_string())?;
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
    let forwarder = Forwarder::start().expect("failed to start local HTTP forwarder");
    let state = AppState {
        forwarder: Arc::clone(&forwarder),
        tunnel: Arc::new(Mutex::new(None)),
        route: Arc::new(Mutex::new(RouteStatus::direct(0))),
        operation: Arc::new(Mutex::new(())),
    };

    tauri::Builder::default()
        .manage(state)
        .setup(|app| {
            start_tunnel_monitor(app.handle().clone(), app.state::<AppState>().inner().clone());
            let window_config = app
                .config()
                .app
                .windows
                .first()
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "missing main window configuration"))?;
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
            remove_wireguard_profile,
            get_route_status,
            connect_wireguard_profile,
            disconnect_wireguard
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
