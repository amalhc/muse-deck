use std::{fs, path::Path};

fn main() {
    ensure_platform_icons();

    // Generate permission identifiers for every command referenced by the shared
    // capability file. Android does not register the desktop handlers, but the
    // generated ACL manifest must still know these identifiers while compiling
    // the Android shell. The Android runtime exposes only its native plugin.
    let commands: &[&str] = &[
        "open_account_workspace",
        "hide_account_workspace",
        "forget_account_profile",
        "save_wireguard_profile",
        "list_wireguard_profiles",
        "remove_wireguard_profile",
        "get_route_status",
        "connect_wireguard_profile",
        "disconnect_wireguard",
    ];

    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(commands),
        ),
    )
    .expect("failed to build Tauri application manifest");
}

fn ensure_platform_icons() {
    // A valid tiny PNG is embedded so clean checkouts can build without generated assets.
    const PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNwaDjwHwAFBAKAPJ4DgAAAAABJRU5ErkJggg==";
    let png = base64::decode(PNG_B64).expect("embedded PNG icon must decode");
    let icons = Path::new("icons");
    fs::create_dir_all(icons).expect("create Tauri icon directory");
    fs::write(icons.join("icon.png"), &png).expect("write Tauri PNG icon");

    // ICO header + one 1x1 PNG-backed image entry.
    let mut ico = Vec::with_capacity(22 + png.len());
    ico.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    ico.extend_from_slice(&[1, 1, 0, 0, 1, 0, 32, 0]);
    ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&png);
    fs::write(icons.join("icon.ico"), ico).expect("write Tauri Windows icon");
}
