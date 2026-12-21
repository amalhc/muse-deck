# Muse Deck — independent rebuild

An independent implementation inspired by the public project concept in [moccalatte/muse-deck](https://github.com/moccalatte/muse-deck). This repository is a clean-room implementation and does not copy upstream source files or assets.

## Current implementation

- Responsive account workspace dashboard with account labels, search, filters, pinning, and local UI state.
- Native Tauri windows for Muse accounts.
- Persistent, isolated WebView profile per account:
  - Windows: WebView2 profile identifier (WebView2 Runtime 101+).
  - macOS: WebKit profile identifier (macOS 14+).
  - Linux: separate WebView data directory per account.
- Account windows open only to the fixed initial URL https://muse.ai.
- Tauri custom commands are enrolled in the ACL manifest and granted only to the trusted local shell capability. Account webviews receive no capability.
- Hide/wake controls for native account windows.

## Not yet complete

This is not yet a full replacement for Muse Deck. It can validate a standard WireGuard .conf file (without returning or saving its keys), but does **not** yet encrypt and persist profiles or start a WireGuard tunnel. Kill-switch/firewall enforcement, DNS leak protection, exit-IP verification, automatic timezone/language matching, Android VPN support, and signed production installers are also not implemented. The route panel is intentionally marked as not connected and does not protect traffic.

## Development

```sh
npm install
npm run dev
npm run typecheck
npm run build
```

Desktop app (requires Rust, Tauri platform prerequisites, and a supported system WebView):

```sh
npm run tauri -- dev
npm run tauri -- build
```

## Security notes

- Never commit passwords, session cookies, VPN configs, private keys, or tokens.
- The WireGuard importer currently validates only; it clears the file input afterward and does not persist config material.
- The shell stores only account labels and UI state in browser local storage.
- Muse login and cookies stay inside the platform's isolated WebView profile.
- Account windows have no Tauri capability; only the trusted shell is allowed to invoke account-management commands.
- Do not use this build as a VPN or region-bypass tool. No traffic is routed through a tunnel.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/ROADMAP.md](docs/ROADMAP.md). MIT licensed.
