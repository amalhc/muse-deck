# Architecture and security boundaries

## Current native account implementation

- **Shell webview:** trusted local UI. The only capability is scoped to window label main.
- **Application command ACL:** Rust commands are explicitly enrolled through Tauri AppManifest in build.rs. The shell capability grants the allow-account-workspaces permission. The account webviews have no capability and no custom-command permission.
- **Account windows:** each account opens in a separate native WebView window at the fixed initial destination https://muse.ai.
- **Stable profiles:** a UUIDv5 derived from the account ID keeps a stable profile identity on Windows and macOS. Linux receives a distinct account-specific WebView data directory.
- **Frontend storage:** only account labels, pin state, selected account, and workspace state are stored. Passwords, cookies, and VPN material are not stored in shell state.

Tauri's profile identifier isolates cookies, local storage, IndexedDB, and cache. Windows requires WebView2 Runtime 101+; macOS profile identifiers require macOS 14+. Linux does not support profile_identifier and uses data_directory instead. See the official Tauri WebView API documentation.

- **WireGuard importer:** a strict parser accepts one [Interface] and one [Peer], validates 32-byte base64 keys, CIDRs, endpoint, DNS, MTU, and keepalive, and rejects script/routing directives such as PostUp, Table, and SaveConfig. Only a key-free summary reaches the UI.
- **Encrypted vault:** raw configuration text is encrypted with AES-256-GCM using a fresh random nonce. The 256-bit master key is stored in Windows Credential Manager, macOS Keychain, or Linux Secret Service through the OS keyring. If the credential store is unavailable, import fails; there is no plaintext fallback. Encrypted profile files use restrictive Unix permissions. A missing key is never silently regenerated when saved profiles already exist.

## Platform limits

- Windows: persistent profile isolation uses WebView2 profiles.
- macOS: persistent profile isolation uses WKWebsiteDataStore identifiers on macOS 14+.
- Linux: per-account WebView data directories are used.
- Android: no Android implementation is included yet.
- OAuth and identity-provider popup behavior has not yet been regression-tested. Embedded-browser authentication can be rejected by some identity providers.

## Not implemented

- Import/validation of WireGuard .conf profiles.
- WireGuard tunnel engine or platform VPN service.
- Route state machine, firewall/kill switch, DNS protection, or exit-IP verification.
- Automatic timezone/language selection from the VPN endpoint.
- Android VpnService implementation.
- OS keychain for app-managed secrets, signed installers, or release artifacts.

## VPN safety requirements for a future implementation

A route change must first block account traffic. A route may be marked connected only after tunnel health, DNS routing, and public exit-IP verification all pass. Any failed or superseded attempt must remain blocked. There must be no silent fallback to the direct connection.

The current route panel is a status placeholder. It does not provide VPN privacy or protect traffic.
