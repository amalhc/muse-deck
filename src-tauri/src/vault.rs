//! Encrypted WireGuard profile storage.
//! The vault key exists only in the platform credential store; no plaintext fallback.
use crate::wgconf::{parse_wireguard_config, WireGuardSummary};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use tauri::{AppHandle, Manager};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

const KEYRING_SERVICE: &str = "app.amalhc.musedeck";
const KEYRING_USER: &str = "wireguard-vault-master-key-v1";
const MAGIC: &[u8; 8] = b"MUSEVPN1";
const NONCE_LEN: usize = 12;
static KEYRING_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static INDEX_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredProfile {
    pub id: String,
    pub name: String,
    pub endpoint_host: String,
    pub endpoint_port: u16,
    pub address_count: usize,
    pub dns_servers: Vec<String>,
    pub has_preshared_key: bool,
    pub full_tunnel: bool,
    pub mtu: Option<u16>,
    pub persistent_keepalive: u16,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct VaultIndex {
    profiles: Vec<StoredProfile>,
}

fn vault_dir<R: tauri::Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let path = app.path().app_data_dir().map_err(|e| format!("Cannot locate app data directory: {e}"))?;
    fs::create_dir_all(&path).map_err(|e| format!("Cannot create app data directory: {e}"))?;
    set_dir_permissions(&path)?;
    let vault = path.join("vpn-vault");
    fs::create_dir_all(&vault).map_err(|e| format!("Cannot create VPN vault: {e}"))?;
    set_dir_permissions(&vault)?;
    Ok(vault)
}

#[cfg(unix)]
fn set_dir_permissions(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("Cannot secure vault directory: {e}"))
}

#[cfg(not(unix))]
fn set_dir_permissions(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn set_file_permissions(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|e| format!("Cannot secure encrypted profile file: {e}"))
}

#[cfg(not(unix))]
fn set_file_permissions(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn index_path(dir: &Path) -> PathBuf {
    dir.join("profiles.json")
}

fn read_index(dir: &Path) -> Result<VaultIndex, String> {
    let path = index_path(dir);
    if !path.exists() {
        return Ok(VaultIndex::default());
    }
    let bytes = fs::read(path).map_err(|e| format!("Cannot read VPN profile index: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|_| "VPN profile index is damaged; refusing to overwrite it.".to_string())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temp = path.with_extension(format!("tmp-{}", Uuid::new_v4()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| format!("Cannot create temporary vault file: {e}"))?;
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        let _ = fs::remove_file(&temp);
        return Err(format!("Cannot write vault file: {error}"));
    }
    drop(file);
    set_file_permissions(&temp)?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let source: Vec<u16> = temp.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let destination: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        // Same-directory replacement avoids deleting the previous index before the new
        // complete file is committed. A crash cannot leave the vault index missing.
        let result = unsafe {
            MoveFileExW(
                source.as_ptr(),
                destination.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if result == 0 {
            let error = std::io::Error::last_os_error();
            let _ = fs::remove_file(&temp);
            return Err(format!("Cannot atomically commit vault file: {error}"));
        }
    }
    #[cfg(not(windows))]
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("Cannot commit vault file: {error}"));
    }
    Ok(())
}

fn write_index(dir: &Path, index: &VaultIndex) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(index).map_err(|e| format!("Cannot encode profile index: {e}"))?;
    write_atomic(&index_path(dir), &bytes)
}

fn keyring_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .map_err(|e| format!("OS credential store is unavailable: {e}"))
}

fn get_or_create_master_key(allow_create: bool) -> Result<Zeroizing<Vec<u8>>, String> {
    let _guard = KEYRING_LOCK.get_or_init(|| Mutex::new(())).lock()
        .map_err(|_| "VPN vault lock is unavailable.".to_string())?;
    let entry = keyring_entry()?;
    match entry.get_secret() {
        Ok(key) if key.len() == 32 => Ok(Zeroizing::new(key)),
        Ok(mut key) => {
            key.zeroize();
            Err("Stored VPN vault key has an invalid length; refusing to replace it.".into())
        }
        Err(keyring::Error::NoEntry) if allow_create => {
            let mut key = Zeroizing::new(vec![0u8; 32]);
            getrandom::fill(&mut key).map_err(|e| format!("Secure random generator unavailable: {e}"))?;
            entry.set_secret(&key).map_err(|e| format!("Cannot save VPN vault key in the OS credential store: {e}"))?;
            Ok(key)
        }
        Err(keyring::Error::NoEntry) => Err("VPN vault key is missing; refusing to replace it while encrypted profiles exist.".into()),
        Err(error) => Err(format!("Cannot access the OS credential store: {error}")),
    }
}

fn read_existing_master_key() -> Result<Zeroizing<Vec<u8>>, String> {
    let _guard = KEYRING_LOCK.get_or_init(|| Mutex::new(())).lock()
        .map_err(|_| "VPN vault lock is unavailable.".to_string())?;
    let entry = keyring_entry()?;
    let mut key = entry.get_secret().map_err(|error| match error {
        keyring::Error::NoEntry => "VPN vault key is missing from the OS credential store. Re-import your VPN profiles.".to_string(),
        other => format!("Cannot access the OS credential store: {other}"),
    })?;
    if key.len() != 32 {
        key.zeroize();
        return Err("Stored VPN vault key has an invalid length.".into());
    }
    Ok(Zeroizing::new(key))
}

fn encrypt_config(plaintext: &str, allow_key_creation: bool) -> Result<Vec<u8>, String> {
    let key = get_or_create_master_key(allow_key_creation)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| "VPN vault encryption key is invalid.".to_string())?;
    let mut nonce = [0u8; NONCE_LEN];
    getrandom::fill(&mut nonce).map_err(|e| format!("Secure random generator unavailable: {e}"))?;
    let encrypted = cipher
        .encrypt(Nonce::from_slice(&nonce), plaintext.as_bytes())
        .map_err(|_| "Could not encrypt the VPN configuration.".to_string())?;
    let mut output = Vec::with_capacity(MAGIC.len() + NONCE_LEN + encrypted.len());
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&nonce);
    output.extend_from_slice(&encrypted);
    Ok(output)
}

fn decrypt_config(payload: &[u8]) -> Result<Zeroizing<String>, String> {
    if payload.len() <= MAGIC.len() + NONCE_LEN || &payload[..MAGIC.len()] != MAGIC {
        return Err("Encrypted VPN profile has an unsupported or damaged format.".into());
    }
    let key = read_existing_master_key()?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| "VPN vault encryption key is invalid.".to_string())?;
    let nonce = Nonce::from_slice(&payload[MAGIC.len()..MAGIC.len() + NONCE_LEN]);
    let plaintext = cipher
        .decrypt(nonce, &payload[MAGIC.len() + NONCE_LEN..])
        .map_err(|_| "Could not decrypt this VPN profile. The OS keychain key may have changed.".to_string())?;
    let plaintext = Zeroizing::new(plaintext);
    match String::from_utf8(plaintext.to_vec()) {
        Ok(text) => Ok(Zeroizing::new(text)),
        Err(error) => {
            let mut bytes = error.into_bytes();
            bytes.zeroize();
            Err("Decrypted VPN profile is not valid UTF-8.".into())
        }
    }
}

pub fn save_profile<R: tauri::Runtime>(
    app: &AppHandle<R>,
    name: &str,
    config_text: &str,
) -> Result<StoredProfile, String> {
    let _guard = INDEX_LOCK.get_or_init(|| Mutex::new(())).lock()
        .map_err(|_| "VPN vault lock is unavailable.".to_string())?;
    if config_text.len() > 64 * 1024 {
        return Err("WireGuard configuration exceeds the 64 KiB import limit.".into());
    }
    let parsed = parse_wireguard_config(config_text)?;
    let summary = parsed.summary();
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err("Profile name must contain 1 to 60 characters.".into());
    }
    let dir = vault_dir(app)?;
    let mut index = read_index(&dir)?;
    if index.profiles.len() >= 100 {
        return Err("The VPN profile limit (100) has been reached.".into());
    }

    let id = Uuid::new_v4().to_string();
    let filename = format!("{id}.bin");
    let encrypted = encrypt_config(config_text, index.profiles.is_empty())?;
    let profile_path = dir.join(&filename);
    write_atomic(&profile_path, &encrypted)?;

    let profile = StoredProfile {
        id,
        name: name.to_string(),
        endpoint_host: summary.endpoint_host,
        endpoint_port: summary.endpoint_port,
        address_count: summary.address_count,
        dns_servers: summary.dns_servers,
        has_preshared_key: summary.has_preshared_key,
        full_tunnel: summary.full_tunnel,
        mtu: summary.mtu,
        persistent_keepalive: summary.persistent_keepalive,
    };
    index.profiles.push(profile.clone());
    if let Err(error) = write_index(&dir, &index) {
        let _ = fs::remove_file(profile_path);
        return Err(error);
    }
    Ok(profile)
}

pub fn list_profiles<R: tauri::Runtime>(app: &AppHandle<R>) -> Result<Vec<StoredProfile>, String> {
    let dir = vault_dir(app)?;
    Ok(read_index(&dir)?.profiles)
}

pub fn load_profile_config<R: tauri::Runtime>(
    app: &AppHandle<R>,
    profile_id: &str,
) -> Result<Zeroizing<String>, String> {
    let id = Uuid::parse_str(profile_id).map_err(|_| "VPN profile ID is invalid.".to_string())?;
    let dir = vault_dir(app)?;
    let index = read_index(&dir)?;
    if !index.profiles.iter().any(|profile| profile.id == id.to_string()) {
        return Err("VPN profile does not exist.".into());
    }
    let payload = fs::read(dir.join(format!("{id}.bin")))
        .map_err(|e| format!("Cannot read encrypted VPN profile: {e}"))?;
    decrypt_config(&payload)
}

pub fn remove_profile<R: tauri::Runtime>(app: &AppHandle<R>, profile_id: &str) -> Result<(), String> {
    let _guard = INDEX_LOCK.get_or_init(|| Mutex::new(())).lock()
        .map_err(|_| "VPN vault lock is unavailable.".to_string())?;
    let id = Uuid::parse_str(profile_id).map_err(|_| "VPN profile ID is invalid.".to_string())?;
    let dir = vault_dir(app)?;
    let mut index = read_index(&dir)?;
    let before = index.profiles.len();
    index.profiles.retain(|profile| profile.id != id.to_string());
    if index.profiles.len() == before {
        return Err("VPN profile does not exist.".into());
    }
    write_index(&dir, &index)?;
    let _ = fs::remove_file(dir.join(format!("{id}.bin")));

    if index.profiles.is_empty() {
        let entry = keyring_entry()?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(error) => return Err(format!("Profile removed, but the OS vault key could not be deleted: {error}")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_an_existing_vault_file() {
        let directory = std::env::temp_dir().join(format!("muse-deck-vault-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("profiles.json");

        write_atomic(&path, br#"{"profiles":[]}"#).unwrap();
        assert_eq!(fs::read(&path).unwrap(), br#"{"profiles":[]}"#);

        write_atomic(&path, br#"{"profiles":[{"id":"updated"}]}"#).unwrap();
        assert_eq!(fs::read(&path).unwrap(), br#"{"profiles":[{"id":"updated"}]}"#);

        fs::remove_dir_all(directory).unwrap();
    }
}
