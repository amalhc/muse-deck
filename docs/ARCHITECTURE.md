# Architecture and security boundaries

The current app has a Vite-rendered shell and an optional Tauri 2 native entry point. Native account sessions and network routing are intentionally not implemented in this first scaffold.

## Planned process model

- **Shell webview:** trusted local UI; the only webview allowed to call Tauri commands.
- **Account webviews:** one persistent native webview profile per account, with no Tauri IPC capability.
- **Secret vault:** OS keychain-backed encryption; secret material never enters frontend state, logs, or repository files.
- **Route forwarder:** local SOCKS5 forwarder with explicit Blocked, Direct, and verified tunnel upstream modes.
- **Tunnel manager:** starts a pinned WireGuard userspace engine and verifies the exit IP before any account page is unblocked.

## Required route state transitions

A requested route change first blocks traffic and hides account pages. A route becomes connected only after tunnel health and a public exit-IP check confirm that the exit differs from the direct baseline. Any failed or superseded attempt remains blocked. There is no silent fallback to the direct connection.

## Current limitations

The web prototype stores only workspace labels and UI state in browser local storage. It does not authenticate with Muse, create isolated browser profiles, proxy traffic, or provide VPN privacy. The Tauri scaffold currently opens the shell only.
