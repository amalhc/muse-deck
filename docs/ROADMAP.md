# Roadmap

## Phase 1 — Workspace prototype (current)
- [x] Responsive TypeScript/Vite shell
- [x] Non-secret local account labels, search, filters, pinning, sleep/wake
- [ ] Browser automation and accessibility tests

## Phase 2 — Native desktop
- [ ] Tauri 2 shell and platform build pipeline
- [ ] One isolated native webview profile per account
- [ ] Shell-only IPC; account webviews have no app command access
- [ ] Navigation allowlist, popup policy, downloads and permissions

## Phase 3 — Secure persistence
- [ ] Atomic metadata store and migrations
- [ ] OS keychain-backed secret vault
- [ ] Encrypted backup and restart persistence tests

## Phase 4 — Network routes
- [ ] Strict WireGuard config parser and pinned sidecar
- [ ] Local forwarder with Blocked / Direct / tunnel upstream states
- [ ] Verify tunnel health and changed exit IP before unblocking
- [ ] Fail-closed reconnect and sleep/resume tests

## Phase 5 — Privacy and release
- [ ] Per-profile privacy and permission controls
- [ ] Leak and route regression tests
- [ ] Windows, macOS, Linux CI builds
- [ ] Android platform implementation and VPN review
- [ ] Signing, checksums, upgrade and release tests

## Security invariants
- Never store credentials in browser local storage.
- Never expose private keys or proxy passwords to the frontend or logs.
- Never claim VPN connected until tunnel health and exit-IP proof pass.
- On route failure, block account traffic instead of silently falling back to direct networking.
- Never claim platform support before a real build and smoke test.
