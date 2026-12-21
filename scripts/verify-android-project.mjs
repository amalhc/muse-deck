import { readFile } from "node:fs/promises";
import { resolve } from "node:path";

const gradlePath = resolve("src-tauri/gen/android/app/build.gradle.kts");
const gradle = await readFile(gradlePath, "utf8");

const checks = [
  ["official WireGuard tunnel dependency", /com\\.wireguard\\.android:tunnel:1\\.0\\.20260102/],
  ["Java 17 source compatibility", /sourceCompatibility\\s*=\\s*JavaVersion\\.VERSION_17/],
  ["Java 17 target compatibility", /targetCompatibility\\s*=\\s*JavaVersion\\.VERSION_17/],
  ["Kotlin JVM 17 target", /jvmTarget\\s*=\\s*JvmTarget\\.JVM_17/],
  ["core library desugaring enabled", /isCoreLibraryDesugaringEnabled\\s*=\\s*true/],
  ["desugar JDK libraries dependency", /com\\.android\\.tools:desugar_jdk_libs:2\\.1\\.5/],
];

const failures = checks.filter(([, pattern]) => !pattern.test(gradle));
for (const [label] of checks) {
  console.log(`${failures.some(([failed]) => failed === label) ? "FAIL" : "PASS"} ${label}`);
}
if (failures.length) {
  throw new Error(`Android project verification failed: ${failures.map(([label]) => label).join(", ")}`);
}
