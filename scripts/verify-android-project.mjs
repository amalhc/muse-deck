import { readFile } from "node:fs/promises";
import { resolve } from "node:path";

const gradlePath = resolve("src-tauri/gen/android/app/build.gradle.kts");
const gradle = await readFile(gradlePath, "utf8");
const namespaceMatch = gradle.match(/namespace\s*=\s*"([^"]+)"/);
if (!namespaceMatch) throw new Error("Android namespace is missing.");
const nativeDir = resolve("src-tauri/gen/android/app/src/main/java", namespaceMatch[1].split(".").join("/"));

function verify(label, source, checks, category) {
  const failures = checks.filter(([, pattern]) => !pattern.test(source));
  for (const [name] of checks) console.log((failures.some(([failed]) => failed === name) ? "FAIL " : "PASS ") + name);
  if (failures.length) throw new Error(category + " verification failed: " + failures.map(([name]) => name).join(", "));
}

verify("Gradle", gradle, [
  ["official WireGuard tunnel dependency", /com\.wireguard\.android:tunnel:1\.0\.20260102/],
  ["Android coroutine runtime dependency", /kotlinx-coroutines-android:1\.10\.2/],
  ["Java 17 source compatibility", /sourceCompatibility\s*=\s*JavaVersion\.VERSION_17/],
  ["Java 17 target compatibility", /targetCompatibility\s*=\s*JavaVersion\.VERSION_17/],
  ["Kotlin JVM 17 target", /jvmTarget\s*=\s*JvmTarget\.JVM_17/],
  ["core library desugaring enabled", /isCoreLibraryDesugaringEnabled\s*=\s*true/],
  ["desugar JDK libraries dependency", /com\.android\.tools:desugar_jdk_libs:2\.1\.5/],
], "Android Gradle");

const runtime = await readFile(resolve(nativeDir, "MuseWireGuardRuntime.kt"), "utf8");
verify("Native runtime", runtime, [
  ["GoBackend integration", /GoBackend\(appContext\)/],
  ["Android VPN consent check", /VpnService\.prepare\(appContext\)/],
  ["WireGuard config parser", /Config\.parse\(/],
  ["connect state transition", /Tunnel\.State\.UP/],
  ["disconnect state transition", /Tunnel\.State\.DOWN/],
  ["main-thread guard", /WIREGUARD_OPERATION_MUST_RUN_OFF_MAIN_THREAD/],
], "Android runtime");

const vault = await readFile(resolve(nativeDir, "MuseProfileVault.kt"), "utf8");
verify("Keystore vault", vault, [
  ["Android Keystore provider", /KeyStore\.getInstance\("AndroidKeyStore"\)/],
  ["non-exportable AES key generation", /KeyGenerator\.getInstance\(KeyProperties\.KEY_ALGORITHM_AES, "AndroidKeyStore"\)/],
  ["AES-GCM authenticated encryption", /AES\/GCM\/NoPadding/],
  ["profile ID authenticated as AAD", /cipher\.updateAAD\(profileId\.toByteArray/],
  ["app-private ciphertext storage", /getSharedPreferences\("muse-vpn-vault"/],
  ["randomized encryption required", /setRandomizedEncryptionRequired\(true\)/],
  ["missing Keystore key does not silently replace existing vault", /VAULT_KEY_MISSING_REIMPORT_REQUIRED/],
  ["profile name validation", /PROFILE_NAME_INVALID/],
  ["profile config size limit", /CONFIG_TOO_LARGE/],
  ["profile count limit", /PROFILE_LIMIT_REACHED/],
  ["encrypted profile listing", /fun list\(\): List<Pair<String, String>>/],
], "Android Keystore");

const plugin = await readFile(resolve(nativeDir, "MuseWireGuardPlugin.kt"), "utf8");
if (plugin.includes("\\n")) throw new Error("Generated Kotlin plugin contains a literal escaped newline token.");
verify("Tauri plugin", plugin, [
  ["Tauri native plugin class", /class MuseWireGuardPlugin/],
  ["tunnel state callback", /override fun onStateChange\(newState: Tunnel\.State\)/],
  ["VPN consent Activity callback", /@ActivityCallback[\s\S]*onVpnPermissionResult/],
  ["background tunnel execution", /Dispatchers\.IO/],
  ["plugin lifecycle destroy hook", /override fun onDestroy\(activity: AppCompatActivity\)/],
  ["plugin coroutine scope cancellation", /scope\.cancel\(\)/],
  ["profile save dispatched off main thread", /fun saveProfile\(invoke: Invoke\)\s*\{\s*val args = invoke\.parseArgs\(SaveProfileArgs::class\.java\)\s*scope\.launch/],
  ["profile listing dispatched off main thread", /fun listProfiles\(invoke: Invoke\)\s*\{\s*scope\.launch/],
  ["profile deletion dispatched off main thread", /fun deleteProfile\(invoke: Invoke\)[\s\S]{0,180}scope\.launch/],
  ["serialized tunnel state transitions", /backendMutex\.withLock/],
  ["status query serialized with tunnel transitions", /fun status\(invoke: Invoke\)[\s\S]{0,120}scope\.launch\s*\{\s*backendMutex\.withLock/],
  ["profile identity persistence failure disconnects tunnel", /backend\.setState\(tunnel, Tunnel\.State\.DOWN, null\)[\s\S]{0,400}ACTIVE_PROFILE_STATE_STORAGE_FAILED/],
  ["active profile identity persisted after connect", /putString\("active-profile-id", args\.profileId\)\.commit\(\)/],
  ["active profile identity restored after plugin recreation", /currentProfileId: String\? = runtimePrefs\.getString\("active-profile-id", null\)/],
  ["active profile identity reconciled against backend state", /runtimePrefs\.getString\("active-profile-id", currentProfileId\)/],
  ["active profile identity cleared after disconnect", /remove\("active-profile-id"\)\.commit\(\)/],
  ["backend state is queried for status and deletion", /backend\.getState\(tunnel\)/],
  ["Keystore vault is used", /MuseProfileVault\(activity\.applicationContext\)/],
  ["encrypted save command", /fun saveProfile\(invoke: Invoke\)/],
  ["profile listing command", /fun listProfiles\(invoke: Invoke\)/],
  ["profile deletion command", /fun deleteProfile\(invoke: Invoke\)/],
  ["connect loads encrypted profile", /vault\.load\(args\.profileId\)/],
  ["disconnect command", /fun disconnect\(invoke: Invoke\)/],
  ["status command", /fun status\(invoke: Invoke\)/],
], "Android Tauri plugin");

const accountActivity = await readFile(resolve(nativeDir, "MuseAccountActivity.kt"), "utf8");
verify("Android account WebView", accountActivity, [
  ["WebView multi-profile capability gate", /WebViewFeature\.isFeatureSupported\(WebViewFeature\.MULTI_PROFILE\)/],
  ["profile assigned before page navigation", /WebViewCompat\.setProfile\(webView, profileName\(id\)\)[\s\S]*webView\.loadUrl\("https:\/\/muse\.ai"\)/],
  ["remote content receives no JavaScript bridge", !/addJavascriptInterface\(/.test(accountActivity) ? /class MuseAccountActivity/ : /NEVER_MATCH/],
  ["HTTPS-only top-level navigation", /request\.url\.scheme != "https"/],
  ["profile IDs are one-way derived", /MessageDigest\.getInstance\("SHA-256"\)/],
], "Android account WebView");
const manifest = await readFile(resolve("src-tauri/gen/android/app/src/main/AndroidManifest.xml"), "utf8");
verify("Android account manifest", manifest, [
  ["account Activity is private", /android:name="\.MuseAccountActivity" android:exported="false"/],
], "Android account manifest");
verify("Android account plugin", plugin, [
  ["open isolated workspace command", /fun openWorkspace\(invoke: Invoke\)/],
  ["close isolated workspace command", /fun closeWorkspace\(invoke: Invoke\)/],
  ["delete isolated workspace command", /fun deleteWorkspace\(invoke: Invoke\)/],
  ["WebView profile deletion guarded by closed Activity", /check\(!MuseAccountActivity\.isOpen\(args\.accountId\)\)/],
], "Android account plugin");

console.log("Android native project verification passed.");
