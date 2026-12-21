# Muse Deck — independent rebuild

An independent implementation inspired by the public project concept in [moccalatte/muse-deck](https://github.com/moccalatte/muse-deck). This repository is a clean-room implementation and does not copy upstream source files or assets.

## Current implementation

- Responsive account workspace dashboard with account labels, search, filters, pinning, and local UI state.
- Native Tauri windows for Muse accounts on the supported desktop targets.
- Persistent, isolated WebView profile per account:
  - Windows: WebView2 profile identifier (WebView2 Runtime 101+).
  - Linux: separate WebView data directory per account.
- Account windows open only to the fixed initial URL https://muse.ai.
- Tauri custom commands are enrolled in the ACL manifest and granted only to the trusted local shell capability. Account webviews receive no capability.
- Hide/wake controls for native account windows.

## Not yet complete

This is not yet a full replacement for Muse Deck. It can validate and save standard WireGuard .conf profiles encrypted with AES-256-GCM; the vault key is held by the platform credential store. It can start a WireGuard userspace sidecar through a local HTTP CONNECT forwarder with per-session proxy authentication, checks that the exit IP differs from the direct IP before enabling account windows, and blocks traffic if the sidecar exits or repeated exit-IP checks fail. This routes Muse Deck account windows (and the shell on Windows), not all device traffic. System-wide firewall/kill-switch enforcement, packet-level DNS leak testing, automatic timezone/language matching, Android native VPN integration, and signed production installers are not implemented. The supported desktop build matrix is Windows and Linux; macOS is not a release target. Android is a planned target; the desktop WireGuard sidecar and desktop credential-store backend are not treated as Android-compatible. The HTTP CONNECT route is designed to keep target DNS resolution inside the WireGuard sidecar; it still requires DNS leak testing on each supported WebView platform. The route panel reports app-scoped tunnel status; it is not a device-wide VPN.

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
- WireGuard profile files are encrypted at rest; the vault key is stored in the OS credential store (Windows Credential Manager or Linux Secret Service). There is no plaintext fallback.
- The shell stores only account labels and UI state in browser local storage. VPN profile metadata is stored separately; profile contents are encrypted in the native vault.
- Muse login and cookies stay inside the platform's isolated WebView profile.
- Account windows have no Tauri capability; only the trusted shell is allowed to invoke account-management commands.
- Do not rely on this build as a production privacy/security tool until DNS leak tests and OS firewall enforcement pass on the target platform. The current tunnel routes only Muse Deck WebViews, not all device traffic.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/ROADMAP.md](docs/ROADMAP.md), and [docs/ANDROID.md](docs/ANDROID.md). MIT licensed.
