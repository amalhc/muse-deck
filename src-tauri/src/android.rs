//! Android app entry point and native WireGuard plugin registration.

#[tauri::mobile_entry_point]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("wireguard")
                .setup(|_app, api| {
                    api.register_android_plugin(
                        "app.amalhc.musedeck",
                        "MuseWireGuardPlugin",
                    )?;
                    Ok(())
                })
                .build(),
        )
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
        .expect("failed to run Muse Deck Android app");
}
