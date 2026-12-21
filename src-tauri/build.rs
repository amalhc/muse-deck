fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new()
                .commands(&["open_account_workspace", "hide_account_workspace", "forget_account_profile", "save_wireguard_profile", "list_wireguard_profiles", "remove_wireguard_profile", "get_route_status", "connect_wireguard_profile", "disconnect_wireguard"]),
        ),
    )
    .expect("failed to build Tauri application manifest");
}
