import { mkdir, readFile, writeFile } from "node:fs/promises";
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


const namespaceMatch = gradle.match(/namespace\s*=\s*"([^"]+)"/);
if (!namespaceMatch) {
  throw new Error("Could not determine Android namespace from generated Gradle project.");
}
const namespace = namespaceMatch[1];
const packagePath = namespace.split(".").join("/");
const nativeDir = resolve("src-tauri/gen/android/app/src/main/java", packagePath);
await mkdir(nativeDir, { recursive: true });
const controllerPath = resolve(nativeDir, "MuseWireGuardRuntime.kt");
const controller = `package ${namespace}

import android.content.Context
import android.content.Intent
import android.net.VpnService
import android.os.Looper
import com.wireguard.android.backend.GoBackend
import com.wireguard.android.backend.Tunnel
import com.wireguard.config.Config
import java.io.ByteArrayInputStream

/**
 * Minimal native runtime adapter. Call connect/disconnect off the main thread.
 * Permission UI must be launched by the Activity using permissionIntent().
 */
class MuseWireGuardRuntime(context: Context) {
    private val appContext = context.applicationContext
    private val backend = GoBackend(appContext)
    @Volatile private var lastState: Tunnel.State = Tunnel.State.DOWN

    private val tunnel = object : Tunnel {
        override fun getName(): String = "muse-deck"

        override fun onStateChange(newState: Tunnel.State) {
            lastState = newState
        }
    }

    fun permissionIntent(): Intent? = VpnService.prepare(appContext)

    @Synchronized
    fun connect(wireGuardConfig: String): String {
        requireWorkerThread()
        check(VpnService.prepare(appContext) == null) {
            "VPN_PERMISSION_REQUIRED"
        }
        require(wireGuardConfig.isNotBlank()) { "WIREGUARD_CONFIG_EMPTY" }
        val config = Config.parse(
            ByteArrayInputStream(wireGuardConfig.toByteArray(Charsets.UTF_8))
        )
        val state = backend.setState(tunnel, Tunnel.State.UP, config)
        check(state == Tunnel.State.UP) { "VPN_DID_NOT_REACH_UP_STATE" }
        lastState = state
        return status()
    }

    @Synchronized
    fun disconnect(): String {
        requireWorkerThread()
        backend.setState(tunnel, Tunnel.State.DOWN, null)
        lastState = Tunnel.State.DOWN
        return status()
    }

    fun status(): String = lastState.name.lowercase()

    private fun requireWorkerThread() {
        check(Looper.myLooper() != Looper.getMainLooper()) {
            "WIREGUARD_OPERATION_MUST_RUN_OFF_MAIN_THREAD"
        }
    }
}
`;
await writeFile(controllerPath, controller);
console.log(`Generated native WireGuard runtime adapter at ${controllerPath}`);


const pluginPath = resolve(nativeDir, "MuseWireGuardPlugin.kt");
const pluginSource = "package __NAMESPACE__\n\nimport android.app.Activity\nimport android.net.VpnService\nimport androidx.activity.result.ActivityResult\nimport app.tauri.annotation.ActivityCallback\nimport app.tauri.annotation.Command\nimport app.tauri.annotation.InvokeArg\nimport app.tauri.annotation.TauriPlugin\nimport app.tauri.plugin.Invoke\nimport app.tauri.plugin.JSObject\nimport app.tauri.plugin.Plugin\nimport com.wireguard.android.backend.GoBackend\nimport com.wireguard.android.backend.Tunnel\nimport com.wireguard.config.Config\nimport java.io.ByteArrayInputStream\nimport kotlinx.coroutines.CoroutineScope\nimport kotlinx.coroutines.Dispatchers\nimport kotlinx.coroutines.SupervisorJob\nimport kotlinx.coroutines.launch\n\n@InvokeArg\ninternal class WireGuardConnectArgs {\n    lateinit var config: String\n}\n\n@TauriPlugin\nclass MuseWireGuardPlugin(private val activity: Activity) : Plugin(activity) {\n    private val backend = GoBackend(activity.applicationContext)\n    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)\n    @Volatile private var currentState: Tunnel.State = Tunnel.State.DOWN\n    private val tunnel = object : Tunnel {\n        override fun getName(): String = \"muse-deck\"\n        override fun onStateChange(newState: Tunnel.State) {\n            currentState = newState\n        }\n    }\n\n    @Command\n    fun requestPermission(invoke: Invoke) {\n        val intent = VpnService.prepare(activity)\n        if (intent == null) {\n            invoke.resolve(JSObject().put(\"granted\", true))\n            return\n        }\n        startActivityForResult(invoke, intent, \"onVpnPermissionResult\")\n    }\n\n    @ActivityCallback\n    fun onVpnPermissionResult(invoke: Invoke, result: ActivityResult) {\n        if (result.resultCode == Activity.RESULT_OK && VpnService.prepare(activity) == null) {\n            invoke.resolve(JSObject().put(\"granted\", true))\n        } else {\n            invoke.reject(\"VPN_PERMISSION_DENIED\", \"VPN_PERMISSION_DENIED\")\n        }\n    }\n\n    @Command\n    fun connect(invoke: Invoke) {\n        val args = invoke.parseArgs(WireGuardConnectArgs::class.java)\n        scope.launch {\n            try {\n                check(VpnService.prepare(activity) == null) { \"VPN_PERMISSION_REQUIRED\" }\n                require(args.config.isNotBlank()) { \"WIREGUARD_CONFIG_EMPTY\" }\n                val parsed = Config.parse(\n                    ByteArrayInputStream(args.config.toByteArray(Charsets.UTF_8))\n                )\n                val state = backend.setState(tunnel, Tunnel.State.UP, parsed)\n                check(state == Tunnel.State.UP) { \"VPN_DID_NOT_REACH_UP_STATE\" }\n                currentState = state\n                invoke.resolve(JSObject().put(\"phase\", \"connected\"))\n            } catch (error: Exception) {\n                invoke.reject(error.message ?: \"WIREGUARD_CONNECT_FAILED\")\n            }\n        }\n    }\n\n    @Command\n    fun disconnect(invoke: Invoke) {\n        scope.launch {\n            try {\n                backend.setState(tunnel, Tunnel.State.DOWN, null)\n                currentState = Tunnel.State.DOWN\n                invoke.resolve(JSObject().put(\"phase\", \"direct\"))\n            } catch (error: Exception) {\n                invoke.reject(error.message ?: \"WIREGUARD_DISCONNECT_FAILED\")\n            }\n        }\n    }\n\n    @Command\n    fun status(invoke: Invoke) {\n        invoke.resolve(JSObject().put(\"phase\", currentState.name.lowercase()))\n    }\n}\n".replace("__NAMESPACE__", namespace);
await writeFile(pluginPath, pluginSource);
console.log(`Generated Tauri WireGuard plugin at ${pluginPath}`);

console.log("Prepared generated Android project with the pinned WireGuard tunnel library.");
