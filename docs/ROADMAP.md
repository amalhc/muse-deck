# Roadmap

- [x] Phase 1 — workspace shell, account metadata, search, filters, pinning, and workspace controls.
- [x] Phase 2 foundation — native account windows with persistent per-account WebView profiles.
- [x] Phase 2 security baseline — shell-only Tauri capability and explicit application command ACL.
- [x] Phase 3 parser foundation — strict WireGuard .conf validation, key-format checks, CIDR/endpoint validation, dangerous directive rejection, and tests. Config contents are not returned to the frontend or saved.
- [ ] Phase 2/3 hardening — verify builds and session isolation on Windows, macOS, and Linux; test Muse login and OAuth popup flows; safe profile deletion behavior.
- [ ] Phase 3 vault — encrypt imported VPN profiles with AES-GCM and keep the vault key in the operating system keychain.
- [ ] Phase 4 — pinned WireGuard sidecar, local SOCKS5 forwarder, route state machine, DNS handling, firewall kill switch, reconnect handling, and exit-IP verification.
- [ ] Phase 5 — timezone/language synchronization and Android VpnService implementation.
- [ ] Phase 6 — signed installers, release automation, end-to-end tests, and security review.

A source change is not a completed milestone. Mark a milestone complete only after supported-platform builds and behavior tests pass.
