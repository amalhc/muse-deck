//! Android preview shell. No desktop proxy, sidecar, vault, or VPN commands are
//! registered here. Native account isolation and VpnService are separate release gates.

#[tauri::mobile_entry_point]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let window_config = app
                .config()
                .app
                .windows
                .first()
                .ok_or_else(|| std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "missing main window configuration",
                ))?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), window_config)?.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run Muse Deck Android preview shell");
}
