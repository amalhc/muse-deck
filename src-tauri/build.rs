fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new()
                .commands(&["open_account_workspace", "hide_account_workspace", "forget_account_profile", "validate_wireguard_config"]),
        ),
    )
    .expect("failed to build Tauri application manifest");
}
