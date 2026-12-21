# Roadmap

- [x] Phase 1 — workspace shell, account metadata, search, filters, pinning, and workspace controls.
- [x] Phase 2 foundation — native account windows with persistent per-account WebView profiles.
- [x] Phase 2 security baseline — shell-only Tauri capability and explicit application command ACL.
- [x] Phase 3 parser — strict WireGuard .conf validation, key-format checks, CIDR/endpoint validation, dangerous directive rejection, and unit tests.
- [x] Phase 3 vault implementation — AES-256-GCM encrypted profile files, random nonce per save, OS keychain master key, secure file permissions on Unix, and no plaintext fallback.
- [ ] Phase 2/3 verification — cross-platform builds, real Muse login/OAuth popup tests, account profile deletion tests, and OS keychain runtime tests.
- [ ] Phase 4 — pinned WireGuard sidecar, local SOCKS5 forwarder, route state machine, DNS handling, firewall kill switch, reconnect handling, and exit-IP verification.
- [ ] Phase 5 — timezone/language synchronization and Android VpnService implementation.
- [ ] Phase 6 — signed installers, release automation, end-to-end tests, and security review.

A source change is not a verified release. Mark a milestone production-ready only after supported-platform builds and behavior tests pass.
