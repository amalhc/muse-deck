# Architecture and security boundaries

## Implemented in Phase 2

- **Shell webview:** trusted local UI. It alone receives the Tauri core:default capability.
- **Native account windows:** Rust creates one external Muse webview window per account. The account window label is derived from a validated account ID.
- **Profile isolation:** stable per-account UUIDv5 profile identifiers are used on Windows and macOS. Linux uses a distinct on-disk WebView data directory for each account.
- **No account IPC:** the capability is scoped to the shell window; external account windows are not granted Tauri commands.
- **URL restriction:** the native account window currently opens only https://muse.ai.

The account ID is metadata, not a credential. The shell stores only account labels and UI state in local storage. Muse credentials and cookies are entered and retained by the platform WebView profile, not copied into shell state.

## Platform caveats

- Windows profile isolation uses WebView2 profiles and requires a sufficiently recent WebView2 Runtime.
- macOS uses WebKit persistent profiles and requires macOS 14 or later for the profile identifier API.
- Linux uses a separate WebView data directory per account.
- The browser-only Vite preview cannot create native isolated windows; its open action is an ordinary external link.
- Android is not implemented in this milestone.

## Still not implemented

- OS keychain integration for any app-managed secrets.
- Account session export/import or profile deletion UI.
- Muse-specific authentication APIs.
- WireGuard tunnel, local proxy/forwarder, DNS protection, kill switch, and exit-IP verification.
- Android VPN integration and signed release packaging.

## Route safety requirements

A requested route change must first block account traffic. A route may be shown as connected only after tunnel health and a public exit-IP check confirm the expected egress. Any failed or superseded attempt remains blocked. There must be no silent fallback to a direct connection.

The current route panel is a status placeholder. It does not provide VPN privacy or protect traffic.
