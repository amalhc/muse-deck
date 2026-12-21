# Roadmap

- [x] Phase 1 — workspace shell, account metadata, search, filters, pinning, sleep/wake UI.
- [x] Phase 2 foundation — native per-account WebView windows with isolated persistent profiles and shell/account capability separation.
- [ ] Phase 2 hardening — profile lifecycle management, close/reopen behavior tests, OS-specific runtime verification, and secure profile deletion.
- [ ] Phase 3 — OS keychain-backed secret storage for app-managed credentials, if required.
- [ ] Phase 4 — WireGuard userspace tunnel, local forwarder, route state machine, DNS handling, fail-closed kill switch, and exit-IP verification.
- [ ] Phase 5 — Android-specific architecture and VPN service.
- [ ] Phase 6 — signed installers, release automation, and end-to-end security testing.

Do not mark a milestone complete based on source changes alone. Require platform builds and behavior tests.
