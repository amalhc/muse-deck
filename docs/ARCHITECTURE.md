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

- **WireGuard runtime:** a pinned wireproxy sidecar is downloaded at build time and SHA-256 verified. Its config file contains key placeholders only; private and preshared keys are passed through the child process environment. The sidecar exposes a loopback-only HTTP CONNECT proxy protected by per-session random Basic-auth credentials; the local forwarder holds and zeroizes the credentials, and the public-IP verifier uses the authenticated proxy URL.
- **Fixed local forwarder:** supported Windows account WebViews use one local HTTP proxy URL. The forwarder supports Direct, Blocked, and HTTP-CONNECT-upstream modes. Route transitions increment a generation, close active sockets, and reject requests that raced with a transition. Linux WebKitGTK does not support Wry per-WebView proxy configuration, so Linux VPN connect is disabled in both UI and native command until a verified routing implementation exists.
- **Connection verification:** connect starts in Blocked mode and hides account windows. The app captures the direct public IP, starts the sidecar, probes the public IP through the tunnel, and enables account windows only if the exit IP differs. If the sidecar exits or three consecutive exit-IP checks fail, the route is blocked and account windows are hidden.
- **DNS safety constraints:** a connectable profile must contain both IPv4 and IPv6 default routes and at least one literal DNS IP. The WebView uses an HTTP proxy and the sidecar's HTTP CONNECT proxy rather than its SOCKS5 proxy path. This is intended to keep target hostname resolution in the WireGuard resolver path; DNS leak testing is still required on every WebView platform.

## Platform limits

- Windows: persistent profile isolation uses WebView2 profiles.
- macOS: persistent profile isolation uses WKWebsiteDataStore identifiers on macOS 14+.
- Linux: per-account WebView data directories are used. Wry does not currently apply per-WebView proxy configuration on Linux, so WireGuard profile import/storage is available but connecting is disabled; do not claim Linux VPN routing.
- Android: preview-only native integration scaffold using the official WireGuard Android tunnel library, a Tauri plugin, VPN consent handling, and an Android Keystore-backed profile vault. It is not production-supported until physical-device routing, DNS, IPv4/IPv6, lifecycle, recovery, and account-isolation tests pass.
- OAuth and identity-provider popup behavior has not yet been regression-tested. Embedded-browser authentication can be rejected by some identity providers.

## Not implemented

- System-wide WireGuard tunnel or platform VPN service; current supported routing is limited to Windows Muse Deck WebViews (plus the shell). Linux per-WebView VPN routing is not implemented.
- OS firewall/kill-switch enforcement and packet-capture DNS leak tests.
- Automatic timezone/language selection from the VPN endpoint.
- Production-validated Android VpnService behavior, peer-handshake verification, and device-level DNS/IPv4/IPv6 leak tests.
- Signed installers and production release artifacts.

## Additional VPN safety requirements

A route change must first block account traffic. Windows account traffic may be marked connected only after tunnel health and public exit-IP verification pass; DNS leak testing remains outstanding. Linux VPN connection is disabled because the current WebKitGTK backend cannot apply the per-WebView proxy. Android's current preview reports the native backend UP state and does not yet verify peer handshake, exit IP, or DNS routing, so it must remain preview-only. Any failed or superseded attempt must remain blocked. There must be no silent fallback to the direct connection.

The current route is an app-scoped proxy tunnel, not a system-wide VPN. It must not be treated as production-grade privacy protection until the platform build, DNS leak, failure recovery, and OS firewall test suites pass.
