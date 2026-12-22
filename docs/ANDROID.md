# Android implementation plan

## Current status (updated 2026-12-22)

Android remains **preview-only and is not a supported production runtime**. The branch now
contains an integration scaffold using the official WireGuard Android tunnel library
(`GoBackend`), a Tauri native plugin, VPN consent handling, profile persistence encrypted
with Android Keystore AES-GCM, and CI checks for the generated Android project and merged
VPN service manifest.

These additions do not yet establish production VPN protection. The generated plugin and
vault must compile in the current CI run, and the app still requires physical-device
validation of consent, service/process lifecycle, peer handshake, traffic routing, DNS,
IPv4/IPv6, network changes, and key-loss recovery. Do not advertise Android as a reliable
VPN client until those release gates pass.

Desktop continues to use the `wireproxy` sidecar and desktop credential-store backends.
Android uses the native WireGuard backend; the desktop sidecar is not the Android data plane.

## Required architecture

### 1. Android application shell

- Generate the Tauri 2 Android project for the existing application identifier. The initial CI job generates this scaffold in the runner; the native project is not yet committed to the repository.
- Build a debug APK in Android CI and retain it as a preview-only artifact. This validates the shell/toolchain only, not VPN support.
- Keep desktop-only commands and sidecar setup behind platform-specific compilation and
  runtime checks. Do not bundle a desktop `wireproxy` binary into an Android package.
- Replace the desktop multi-window account selector with an explicit Android navigation and
  account-session isolation design. Never load remote account pages in a WebView that has
  access to the privileged Tauri command bridge.

### 2. Credential vault

- Use Android Keystore-backed encrypted storage for the master key; do not use a plaintext
  fallback or the desktop Secret Service backend.
- Initialize the Android native keyring store with the Android application context before
  any Rust vault command can construct a credential entry.
- Preserve the existing encrypted profile-file format only after verifying that key
  provisioning, restore behavior, deletion, and migration work on real Android devices.
- Prefer linking the specific Android store and keyring core over enabling a broad CLI
  collection of credential-store backends in the application.

### 3. Native VPN data plane

- Implement an Android `VpnService` with the required foreground-service notification,
  user-consent flow, lifecycle handling, and TUN file-descriptor handoff.
- Integrate a WireGuard userspace engine that consumes the Android TUN descriptor. The
  current `wireproxy` HTTP/SOCKS proxy sidecar is not a replacement for this data plane.
- Implement route and DNS configuration, IPv4/IPv6 policy, reconnect handling, and
  fail-closed behavior. Do not show the VPN as connected until the native service and
  data plane confirm an active tunnel.
- Add instrumentation tests for consent denial, service stop/restart, process death,
  network changes, DNS routing, and leak prevention.

## Release gates

Android may be called supported only after all of the following are true:

1. Debug and release APKs build reproducibly in CI.
2. Android Keystore-backed vault operations pass on a real device.
3. VPN consent, service lifecycle, and TUN handoff work on supported Android versions.
4. WireGuard traffic, DNS, IPv4, and IPv6 behavior are tested on-device.
5. Account sessions remain isolated without exposing privileged Tauri commands to remote
   content.
6. A security review and a documented recovery path for lost or invalidated vault keys are
   complete.

Until these gates pass, Android builds (if produced) must be labeled preview-only and must
not advertise VPN protection.

## Repository audit (2026-12-22)

The current source confirms these are implementation blockers, not just future enhancements:

- `src-tauri/src/lib.rs` now gates `vault`, `forwarder`, `tunnel`, and `wgconf` behind
  `cfg(not(target_os = "android"))` and exports a separate Android entry point. The Android
  entry point is intentionally only a preview shell; it does not implement VPN behavior.
- `src-tauri/src/tunnel.rs` launches the bundled `wireproxy` executable with
  `Command::new`. That process model and its desktop sidecar are not an Android
  `VpnService` implementation.
- `src-tauri/src/vault.rs` calls `keyring::Entry` directly. The current
  `src-tauri/Cargo.toml` pins keyring 3 with Apple, Windows, and Linux Secret Service
  features; there is no Android credential-store backend configured.
- `src-tauri/build.rs` now emits an empty Tauri command permission list for Android and
  registers the desktop command set only for non-Android targets. Keep the runtime invoke
  handler and generated permissions aligned as native mobile features are introduced.
- The current account workspace uses native desktop webview windows. Android still needs a
  separately designed account container with a strict privilege boundary; reusing the
  privileged main webview for remote account content is not acceptable.

### Safe implementation order

1. Preserve the desktop-only runtime boundary and keep Android's preview entry point free
   of the forwarder, sidecar, and desktop tunnel monitor.
2. Keep Cargo dependencies and Tauri command registration target-gated. Android VPN
   commands must remain unavailable until the native service is actually implemented.
3. Generate the Tauri Android project and add an Android debug-build CI job. Treat compile
   success as a shell milestone only, not as VPN support.
4. Implement and test the Android credential-store adapter, then the native VPN service and
   account-session isolation independently.
5. Enable Android UI controls only after their corresponding native capabilities pass the
   release gates above.

## First implementation milestone (2026-12-22)

The native source has now been separated into platform-specific entry points:

- `src-tauri/src/desktop.rs` contains the existing Windows/Linux desktop runtime.
- `src-tauri/src/android.rs` is a restricted Android preview shell. It creates the local app
  window but registers no VPN, credential-vault, or remote-account commands.
- `src-tauri/src/lib.rs` compiles the desktop tunnel, forwarder, and vault modules only for
  non-Android targets.
- Desktop-only Rust dependencies are target-gated away from Android.
- `src-tauri/build.rs` omits desktop command permissions from the Android manifest.
- `src-tauri/tauri.android.conf.json` clears the desktop `wireproxy` external binary from
  Android bundle configuration.

This is a source-level isolation milestone, not an Android release. It deliberately leaves
Android VPN and account features unavailable. The desktop CI matrix must remain green after
this refactor before the Android project scaffold and Android-specific build job are added.


## Android preview CI milestone (2026-12-22)

- Workflow job: `android-preview` on Ubuntu.
- Toolchain: Java 21, Android SDK Platform/Build Tools 36, NDK 27.2, and Rust target `aarch64-linux-android`.
- The job runs `tauri android init --ci`, then builds a debug APK for the arm64 ABI and uploads it as `muse-deck-android-preview`.
- The generated Android project currently exists only in the CI runner and is prepared by `scripts/prepare-android-project.mjs` before compilation.
- The CI artifact is a debug preview. The official WireGuard dependency contributes a VPN service and the generated plugin contains a connect path, but neither build success nor manifest presence proves reliable on-device routing or production readiness.

## Native engine decision (2026-12-22)

The generated Android scaffold has been inspected from CI artifact `muse-deck-android-source-preview`:

- Package/namespace: `app.amalhc.musedeck`.
- Generated launcher is a minimal `TauriActivity`; it does not implement VPN lifecycle.
- The generated manifest currently declares Internet access and a FileProvider only. It does not declare a VPN service.
- The generated app module targets Java 8 bytecode and has no WireGuard tunnel dependency by default.

The Android data plane will use the official embeddable WireGuard Android tunnel library
(`com.wireguard.android:tunnel:1.0.20260102`) rather than porting the desktop `wireproxy`
process. Its `GoBackend` owns the Android `VpnService`, creates the TUN interface, and
hands its descriptor to the userspace WireGuard engine. The library's manifest contributes
the protected VPN service; Muse Deck must not create a competing service implementation.
See the [official embedding instructions](https://github.com/WireGuard/wireguard-android#embedding).

CI now runs `scripts/prepare-android-project.mjs` after Tauri generates the Android project.
That step pins the library version and enables Java 17 plus core-library desugaring as
required by the upstream embedding guidance. The generated project is archived after this
preparation and before the APK build so the effective Gradle configuration can be reviewed.

The generated plugin now instantiates `GoBackend`, parses saved profiles with `Config.parse`, requests Android VPN consent, and reports the backend's UP/DOWN state to the frontend. This is still an integration scaffold: it has not been validated on physical devices, does not verify a peer handshake or exit IP, and must not be marketed as production VPN protection.

### CI assertions added

The Android pipeline now performs two explicit checks in addition to compiling the preview APK:

- `scripts/verify-android-project.mjs` checks the pinned tunnel dependency, Java/Kotlin 17 targets, and core-library desugaring in the generated Gradle project.
- `scripts/verify-android-vpn-manifest.mjs` scans Gradle's merged manifests after the APK build and requires the official `GoBackend$VpnService`, `BIND_VPN_SERVICE` protection, and `android.net.VpnService` intent action.

These checks prove that the dependency is wired into the Android build and that its VPN service is present in the merged manifest. They do **not** prove that a tunnel can connect; runtime permission flow, native command bridge, secure profile storage, network routing, and real-device tests remain outstanding.

## Native WireGuard runtime adapter scaffold (2026-12-22)

The generated Android project preparation now writes `MuseWireGuardRuntime.kt` into the generated app namespace. The adapter:

- Constructs the official `GoBackend` with the application context.
- Exposes the Android VPN consent intent through `VpnService.prepare`; the Activity must launch that intent and wait for the user's decision.
- Parses the supplied WireGuard profile with the official `Config.parse` parser.
- Requests explicit `UP` and `DOWN` transitions from the backend and checks the returned state.
- Rejects connect/disconnect calls on Android's main thread so a future Tauri bridge must dispatch them to a worker thread.
- Does not log profile contents or private keys.

The adapter is generated during CI rather than committed under `src-tauri/gen`, because Tauri owns that generated project directory. CI's Android preparation verifier now checks for the adapter and its core safety guards; the Gradle build compiles the Kotlin source.

The separate runtime adapter is a reference scaffold; the generated `MuseWireGuardPlugin.kt` is the class registered by the Android entry point. It exposes the consent Activity callback and background connect/disconnect commands. These commands are wired to the Android UI, but device lifecycle, route/DNS correctness, peer handshake, and leak behavior remain unverified.


## Android Keystore vault scaffold (branch: android-keystore-profiles)

The generated Android project now includes a MuseProfileVault.kt helper with the following security properties:

- Creates or retrieves a non-exportable 256-bit AES key from the Android Keystore.
- Encrypts profile configuration text with AES/GCM/NoPadding and a fresh randomized IV.
- Authenticates the profile ID as GCM additional authenticated data.
- Persists only Base64-encoded IV+ciphertext in app-private SharedPreferences.
- Rejects invalid profile IDs and empty configurations; there is no plaintext fallback.

The Android project verifier checks the presence of the Keystore provider, AES-GCM, authenticated profile IDs, app-private storage, and randomized encryption.

The native Tauri plugin and Android frontend now call this helper for save/load/list/delete/connect. Profile names and IDs remain app-private metadata while configuration payloads are encrypted. Key invalidation recovery, migration, backup/restore policy, and physical-device tests remain outstanding; this is not a release-ready feature.


## Encrypted Android profile management

The generated Tauri Android plugin now exposes native `saveProfile`, `listProfiles`, `deleteProfile`, and profile-ID-based `connect` commands. The plugin delegates profile encryption/decryption to `MuseProfileVault`; raw WireGuard configuration is not written to preferences. The Android UI imports a `.conf` into the encrypted vault, lists saved profile names, requests VPN consent before connecting a selected saved profile, and deletes profiles through the native plugin.

The profile ID and display name are stored as app-private metadata; only the configuration payload is encrypted with the non-exportable Android Keystore AES-GCM key. A missing or invalidated key fails closed rather than falling back to plaintext. The latest CI run compiled the Android debug APK and passed merged-manifest checks for the official WireGuard VPN service and its protected binding. Physical-device VPN tests, process/service lifecycle checks, network changes, DNS/IPv4/IPv6 leak tests, and key invalidation/recovery review remain outstanding.

## Android runtime recovery update (2026-12-22)

The latest generated plugin revision persists the active profile ID separately from the encrypted
profile payload in app-private runtime preferences. On plugin recreation, the ID is restored as
a candidate only; the `status` command asks `GoBackend.getState` before reporting a connected
state and clears the saved ID whenever the backend reports DOWN. Successful connect writes the
active ID synchronously before resolving the command, and successful disconnect clears it.

This change improves UI identity recovery after the Tauri plugin is recreated, but it is not
proof that Android will keep a tunnel alive after process death. The backend's actual service
state remains authoritative. If the service is DOWN, Muse Deck reports direct mode and discards
the stale profile ID. If the service is UP but the saved ID is missing or stale, the UI must not
infer which profile is active from configuration contents.

### Required on-device validation before release

Run these checks on at least one supported physical Android device and record the Android
version, device model, test result, and logs with secrets removed:

1. Import a valid profile, force-stop and relaunch the app, and confirm the profile remains listed.
2. Connect, background the app, kill only the app process (not the VPN service), relaunch, and
   confirm status is obtained from the backend rather than a cached connected flag.
3. Reboot the device and verify the app does not claim connected unless the backend confirms UP.
4. Revoke VPN consent in Android settings, relaunch, and verify a new connection requests consent.
5. Disconnect from the app and from Android's VPN system UI; verify status and persisted profile
   identity reconcile to DOWN.
6. Change Wi-Fi to mobile data and back while connected; verify peer handshake and traffic recover.
7. Test DNS, IPv4, and IPv6 routing from the device, including a profile with IPv6 disabled.
8. Corrupt or invalidate the Keystore key in a test build; confirm profile decryption fails closed
   and the UI gives a clear re-import/recovery path without exposing configuration text.
9. Verify that no profile private key, full configuration, or decrypted secret appears in logs,
   crash reports, or analytics.

CI source checks and a successful debug APK build cannot substitute for these tests. Android
remains preview-only until the checks above, account-session isolation, release signing, and
security review are complete.
