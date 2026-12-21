# Roadmap

- [x] Phase 1 — workspace shell, account metadata, search, filters, pinning, and workspace controls.
- [x] Phase 2 foundation — native account windows with persistent per-account WebView profiles.
- [x] Phase 2 security baseline — shell-only Tauri capability and explicit application command ACL.
- [x] Phase 3 parser — strict WireGuard .conf validation, key-format checks, CIDR/endpoint validation, dangerous directive rejection, and unit tests.
- [x] Phase 3 vault implementation — AES-256-GCM encrypted profile files, random nonce per save, OS keychain master key, secure Unix file permissions, and no plaintext fallback.
- [x] Phase 4 implementation baseline — pinned wireproxy sidecar downloader, local HTTP CONNECT forwarder with blocked/direct/tunnel modes, exit-IP verification, and process/health fail-closed handling.
- [ ] Phase 2–4 verification — Windows/Linux builds, real Muse login/OAuth popup tests, keychain runtime tests, tunnel connection tests, DNS leak tests, and active-route switch tests.
- [ ] Phase 4 hardening — OS firewall/kill switch, DNS leak test harness, stale tunnel cleanup, and signed release artifacts.
- [ ] Phase 5 — Android Tauri project, Android Keystore-backed profile vault, native Android VPN service integration, and timezone/language synchronization.
- [ ] Phase 6 — end-to-end tests, security review, privacy review, and production release.

A source change is not a verified release. Mark a milestone production-ready only after supported-platform builds and behavior tests pass.
