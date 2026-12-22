# Muse Deck — independent rebuild

An independent implementation inspired by the public project concept in [moccalatte/muse-deck](https://github.com/moccalatte/muse-deck). This repository is a clean-room implementation and does not copy upstream source files or assets.

## Current implementation

- Responsive account workspace dashboard with account labels, search, filters, pinning, and local UI state.
- Native Tauri windows for Muse accounts on supported desktop targets.
- Persistent, isolated WebView profile per desktop account:
  - Windows: WebView2 profile identifier (WebView2 Runtime 101+).
  - Linux: separate WebView data directory per account.
- Account windows open only to the fixed initial URL https://muse.ai.
- Tauri custom commands are enrolled in the ACL manifest and granted only to the trusted local shell capability. Account webviews receive no capability.
- Hide/wake controls for native account windows.
- Desktop WireGuard profile import and AES-256-GCM encrypted vault backed by the OS credential store.
- Windows app-scoped routing through a pinned `wireproxy` sidecar, with exit-IP verification and blocked routing on failure. Linux can store encrypted profiles, but VPN connection is deliberately disabled because Wry/WebKitGTK does not apply the required per-WebView proxy configuration.
- Android preview scaffold: native WireGuard GoBackend plugin, VPN consent callback, encrypted profile vault using Android Keystore AES-GCM, and CI checks for the generated project and merged VPN service manifest.

## Platform and release status

**Windows and Linux are the desktop targets. Android is preview-only, not a supported production runtime. macOS is not a release target.**

Android's generated native plugin and debug APK are still an integration scaffold. CI compilation and manifest checks do not prove a working peer handshake, correct route/DNS behavior, process-death recovery, or leak prevention on a physical device. Android account-session isolation and production signing/release validation are also incomplete. Do not rely on the Android preview as a production VPN.

The Windows WireGuard route is app-scoped: it routes Muse Deck account WebViews (and the shell), not all device traffic. Linux VPN connection is disabled until a supported per-WebView proxy or equivalent routing implementation is available. System-wide firewall/kill-switch enforcement and packet-level DNS leak testing are not implemented. The desktop HTTP CONNECT route is designed to keep target DNS resolution inside the WireGuard sidecar, but this requires platform-specific leak testing.

## Development

```sh
npm install
npm run dev
npm run typecheck
npm run build
```

Desktop app (requires Rust, Tauri platform prerequisites, and a supported system WebView):

```sh
npm run fetch:wireproxy
npm run tauri -- dev
npm run tauri -- build
```

## Security notes

- Never commit passwords, session cookies, VPN configs, private keys, or tokens.
- Desktop WireGuard profile files are encrypted at rest; the vault key is stored in Windows Credential Manager or Linux Secret Service. Linux profile storage works, but Linux VPN connection is disabled. There is no plaintext fallback.
- Android preview profile material is encrypted with AES-GCM using a non-exportable Android Keystore key; physical-device recovery and lifecycle tests remain outstanding.
- The shell stores only account labels and UI state in browser local storage. VPN profile metadata is stored separately; profile contents are encrypted in the native vault.
- Muse login and cookies stay inside the platform's isolated desktop WebView profile.
- Account windows have no Tauri capability; only the trusted shell is allowed to invoke account-management commands.
- Do not rely on this build as a production privacy/security tool until DNS leak tests and OS firewall enforcement pass on the target platform. The desktop tunnel is app-scoped, not device-wide.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/ROADMAP.md](docs/ROADMAP.md), and [docs/ANDROID.md](docs/ANDROID.md). MIT licensed.
