import { readFile } from "node:fs/promises";
import { resolve } from "node:path";

const gradlePath = resolve("src-tauri/gen/android/app/build.gradle.kts");
const gradle = await readFile(gradlePath, "utf8");

const checks = [
  ["official WireGuard tunnel dependency", /com\.wireguard\.android:tunnel:1\.0\.20260102/],
  ["Java 17 source compatibility", /sourceCompatibility\s*=\s*JavaVersion\.VERSION_17/],
  ["Java 17 target compatibility", /targetCompatibility\s*=\s*JavaVersion\.VERSION_17/],
  ["Kotlin JVM 17 target", /jvmTarget\s*=\s*JvmTarget\.JVM_17/],
  ["core library desugaring enabled", /isCoreLibraryDesugaringEnabled\s*=\s*true/],
  ["desugar JDK libraries dependency", /com\.android\.tools:desugar_jdk_libs:2\.1\.5/],
];

const failures = checks.filter(([, pattern]) => !pattern.test(gradle));
for (const [label] of checks) {
  console.log((failures.some(([failed]) => failed === label) ? "FAIL " : "PASS ") + label);
}
if (failures.length) {
  throw new Error("Android Gradle verification failed: " + failures.map(([label]) => label).join(", "));
}

const namespaceMatch = gradle.match(/namespace\s*=\s*"([^"]+)"/);
if (!namespaceMatch) throw new Error("Android namespace is missing.");
const sourcePath = resolve(
  "src-tauri/gen/android/app/src/main/java",
  namespaceMatch[1].split(".").join("/"),
  "MuseWireGuardRuntime.kt",
);
const source = await readFile(sourcePath, "utf8");
const nativeChecks = [
  ["GoBackend integration", /GoBackend\(appContext\)/],
  ["Android VPN consent check", /VpnService\.prepare\(appContext\)/],
  ["WireGuard config parser", /Config\.parse\(/],
  ["connect state transition", /Tunnel\.State\.UP/],
  ["disconnect state transition", /Tunnel\.State\.DOWN/],
  ["main-thread guard", /WIREGUARD_OPERATION_MUST_RUN_OFF_MAIN_THREAD/],
];
const nativeFailures = nativeChecks.filter(([, pattern]) => !pattern.test(source));
for (const [label] of nativeChecks) {
  console.log((nativeFailures.some(([failed]) => failed === label) ? "FAIL " : "PASS ") + label);

const vaultPath = resolve(
  "src-tauri/gen/android/app/src/main/java",
  namespaceMatch[1].split(".").join("/"),
  "MuseProfileVault.kt",
);
const vault = await readFile(vaultPath, "utf8");
const vaultChecks = [
  ["Android Keystore provider", /KeyStore\\.getInstance\\("AndroidKeyStore"\\)/],
  ["non-exportable AES key generation", /KeyGenerator\\.getInstance\\(KeyProperties\\.KEY_ALGORITHM_AES, "AndroidKeyStore"\\)/],
  ["AES-GCM authenticated encryption", /AES\\/GCM\\/NoPadding/],
  ["profile ID authenticated as AAD", /cipher\\.updateAAD\\(profileId\\.toByteArray/],
  ["app-private ciphertext storage", /getSharedPreferences\\("muse-vpn-vault"/],
  ["no plaintext fallback", /setRandomizedEncryptionRequired\\(true\\)/],
];
const vaultFailures = vaultChecks.filter(([, pattern]) => !pattern.test(vault));
for (const [label] of vaultChecks) {
  console.log((vaultFailures.some(([failed]) => failed === label) ? "FAIL " : "PASS ") + label);
}
if (vaultFailures.length) {
  throw new Error("Android Keystore vault verification failed: " + vaultFailures.map(([label]) => label).join(", "));
}


}
if (nativeFailures.length) {
  throw new Error("Android native runtime verification failed: " + nativeFailures.map(([label]) => label).join(", "));
}

const pluginPath = resolve(
  "src-tauri/gen/android/app/src/main/java",
  namespaceMatch[1].split(".").join("/"),
  "MuseWireGuardPlugin.kt",
);
const plugin = await readFile(pluginPath, "utf8");
const pluginChecks = [
  ["Tauri native plugin registration class", /class MuseWireGuardPlugin/],
  ["VPN consent Activity result callback", /@ActivityCallback[\s\S]*onVpnPermissionResult/],
  ["WireGuard backend", /GoBackend\(activity\.applicationContext\)/],
  ["background tunnel execution", /Dispatchers\.IO/],
  ["connect and disconnect commands", /fun connect\(invoke: Invoke\)[\s\S]*fun disconnect\(invoke: Invoke\)/],
  ["normalized connection status", /currentState\.name\.lowercase\(\)/],
];
const pluginFailures = pluginChecks.filter(([, pattern]) => !pattern.test(plugin));
for (const [label] of pluginChecks) {
  console.log((pluginFailures.some(([failed]) => failed === label) ? "FAIL " : "PASS ") + label);
}
if (pluginFailures.length) {
  throw new Error("Android Tauri plugin verification failed: " + pluginFailures.map(([label]) => label).join(", "));
}
