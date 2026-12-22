# Roadmap

## Completed implementation foundations

- [x] Phase 1 — workspace shell, account metadata, search, filters, pinning, and workspace controls.
- [x] Phase 2 desktop foundation — native account windows with persistent per-account WebView profiles on Windows and Linux.
- [x] Phase 2 desktop security baseline — shell-only Tauri capability and explicit application command ACL.
- [x] Phase 3 desktop parser — strict WireGuard .conf validation, key-format checks, CIDR/endpoint validation, dangerous directive rejection, and unit tests.
- [x] Phase 3 desktop vault foundation — AES-256-GCM encrypted profile files, random nonce per save, OS keychain master key, secure Unix file permissions, and no plaintext fallback.
- [x] Phase 4 desktop routing foundation — pinned wireproxy sidecar downloader, local HTTP CONNECT forwarder with blocked/direct/tunnel modes, exit-IP verification, and process/health fail-closed handling.
- [x] Android preview scaffold — Tauri Android entry point, native WireGuard GoBackend plugin, VPN consent callback, encrypted profile vault using Android Keystore AES-GCM, profile save/list/delete/connect commands, and generated-project/merged-manifest CI assertions.
- [x] Android preview UI honesty — distinguishes native VPN service UP from verified connectivity and discloses that Android account-session isolation is not implemented.

## Verification and hardening still required

- [ ] Windows/Linux CI on the current PR head and supported-platform build validation.
- [ ] Windows/Linux runtime tests — Muse login, OAuth popup behavior, account profile persistence/isolation, keychain runtime behavior, and native window lifecycle.
- [ ] Windows VPN tests — real WireGuard connection, active-route switching, DNS leak testing, sidecar crash recovery, and OS-specific proxy behavior.
- [ ] Linux VPN implementation — implement a supported per-WebView proxy/routing path, then validate real WireGuard traffic, DNS leaks, route switching, and failure recovery before enabling Connect.
- [ ] Desktop security hardening — OS firewall/kill switch, packet-capture DNS leak harness, stale tunnel cleanup, and signed release artifacts.
- [ ] Android generated-project compilation and merged-manifest verification on the current PR head.
- [ ] Android physical-device validation — VPN consent, service lifecycle, process death/reboot recovery, network changes, peer handshake, traffic routing, DNS, IPv4/IPv6, and Keystore key invalidation/recovery.
- [ ] Android account-session isolation and secure workspace lifecycle; the current Android workspace list is labels only and does not provide isolated browser sessions.
- [ ] Android production packaging — release signing, backup/restore policy, crash/log secret review, and supported-device matrix.
- [ ] End-to-end tests, independent security/privacy review, and production release approval.

## Release rule

Windows and Linux are the intended desktop targets. Windows VPN routing is implemented but still needs runtime/security validation; Linux VPN connect is disabled pending a supported WebKitGTK routing implementation. Android remains preview-only until its native VPN and account-isolation requirements pass on physical devices. macOS is not a release target. A source change, a generated-project assertion, or a successful debug APK build is not a verified release. Mark a milestone production-ready only after supported-platform builds and behavior tests pass.
