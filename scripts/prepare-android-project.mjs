import { readFile, writeFile } from "node:fs/promises";
import { resolve } from "node:path";

const gradlePath = resolve("src-tauri/gen/android/app/build.gradle.kts");
let gradle = await readFile(gradlePath, "utf8");

const required = [
  'compileOptions {',
  'kotlin {',
  'dependencies {',
  'implementation("androidx.webkit:webkit:1.14.0")',
  'jvmTarget = JvmTarget.JVM_1_8',
];
for (const marker of required) {
  if (!gradle.includes(marker)) {
    throw new Error(`Generated Android Gradle file is missing expected marker: ${marker}`);
  }
}

gradle = gradle.replace(
  /compileOptions \{\s*sourceCompatibility = JavaVersion\.VERSION_1_8\s*targetCompatibility = JavaVersion\.VERSION_1_8\s*\}/,
  'compileOptions {\n        isCoreLibraryDesugaringEnabled = true\n        sourceCompatibility = JavaVersion.VERSION_17\n        targetCompatibility = JavaVersion.VERSION_17\n    }',
);
gradle = gradle.replace(
  'jvmTarget = JvmTarget.JVM_1_8',
  'jvmTarget = JvmTarget.JVM_17',
);
if (!gradle.includes('coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.5")')) {
  gradle = gradle.replace(
    'dependencies {',
    'dependencies {\n    implementation("com.wireguard.android:tunnel:1.0.20260102")\n    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.5")',
  );
}
if (!gradle.includes("VERSION_17") || !gradle.includes('com.wireguard.android:tunnel:1.0.20260102')) {
  throw new Error("Android Gradle preparation did not apply the WireGuard dependency and Java 17 settings.");
}

await writeFile(gradlePath, gradle);
console.log("Prepared generated Android project with the pinned WireGuard tunnel library.");
