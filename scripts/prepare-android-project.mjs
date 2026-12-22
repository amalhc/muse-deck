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
    [
      'dependencies {',
      '    implementation("com.wireguard.android:tunnel:1.0.20260102")',
      '    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")',
      '    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.5")',
    ].join("\n"),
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
const pluginSource = `package ${namespace}

import android.app.Activity
import android.net.VpnService
import androidx.activity.result.ActivityResult
import androidx.appcompat.app.AppCompatActivity
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.wireguard.android.backend.GoBackend
import com.wireguard.android.backend.Tunnel
import com.wireguard.config.Config
import java.io.ByteArrayInputStream
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONArray

@InvokeArg
internal class SaveProfileArgs {
    lateinit var profileId: String
    lateinit var name: String
    lateinit var config: String
}

@InvokeArg
internal class ProfileIdArgs {
    lateinit var profileId: String
}

@TauriPlugin
class MuseWireGuardPlugin(private val activity: Activity) : Plugin(activity) {
    private val backend = GoBackend(activity.applicationContext)
    private val vault = MuseProfileVault(activity.applicationContext)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val backendMutex = Mutex()

    override fun onDestroy(activity: AppCompatActivity) {
        scope.cancel()
        super.onDestroy(activity)
    }
    private val runtimePrefs = activity.applicationContext.getSharedPreferences("muse-vpn-runtime", Activity.MODE_PRIVATE)
    @Volatile private var currentState: Tunnel.State = Tunnel.State.DOWN
    @Volatile private var currentProfileId: String? = runtimePrefs.getString("active-profile-id", null)
    private val tunnel = object : Tunnel {
        override fun getName(): String = "muse-deck"
        override fun onStateChange(newState: Tunnel.State) {
            currentState = newState
            if (newState == Tunnel.State.DOWN) {
                currentProfileId = null
                runtimePrefs.edit().remove("active-profile-id").apply()
            }
        }
    }

    @Command
    fun requestPermission(invoke: Invoke) {
        val intent = VpnService.prepare(activity)
        if (intent == null) {
            invoke.resolve(JSObject().put("granted", true))
            return
        }
        startActivityForResult(invoke, intent, "onVpnPermissionResult")
    }

    @ActivityCallback
    fun onVpnPermissionResult(invoke: Invoke, result: ActivityResult) {
        if (result.resultCode == Activity.RESULT_OK && VpnService.prepare(activity) == null) {
            invoke.resolve(JSObject().put("granted", true))
        } else {
            invoke.reject("VPN_PERMISSION_DENIED", "VPN_PERMISSION_DENIED")
        }
    }

    @Command
    fun saveProfile(invoke: Invoke) {
        val args = invoke.parseArgs(SaveProfileArgs::class.java)
        scope.launch {
            try {
                require(args.name.isNotBlank()) { "PROFILE_NAME_EMPTY" }
                vault.save(args.profileId, args.name, args.config)
                invoke.resolve(JSObject().put("profileId", args.profileId).put("name", args.name))
            } catch (error: Exception) {
                invoke.reject(error.message ?: "PROFILE_SAVE_FAILED")
            }
        }
    }

    @Command
    fun listProfiles(invoke: Invoke) {
        scope.launch {
            try {
                val profiles = JSONArray()
                vault.list().forEach { (id, name) ->
                    profiles.put(JSObject().put("id", id).put("name", name))
                }
                invoke.resolve(JSObject().put("profiles", profiles))
            } catch (error: Exception) {
                invoke.reject(error.message ?: "PROFILE_LIST_FAILED")
            }
        }
    }

    @Command
    fun deleteProfile(invoke: Invoke) {
        val args = invoke.parseArgs(ProfileIdArgs::class.java)
        scope.launch {
            backendMutex.withLock {
                try {
                    check(backend.getState(tunnel) != Tunnel.State.UP) { "DISCONNECT_BEFORE_DELETE" }
                    vault.delete(args.profileId)
                    invoke.resolve(JSObject().put("deleted", true))
                } catch (error: Exception) {
                    invoke.reject(error.message ?: "PROFILE_DELETE_FAILED")
                }
            }
        }
    }

    @Command
    fun connect(invoke: Invoke) {
        val args = invoke.parseArgs(ProfileIdArgs::class.java)
        scope.launch {
            backendMutex.withLock {
                val previousProfileId = currentProfileId
                try {
                    check(VpnService.prepare(activity) == null) { "VPN_PERMISSION_REQUIRED" }
                    val configText = vault.load(args.profileId) ?: error("PROFILE_NOT_FOUND")
                    val parsed = Config.parse(ByteArrayInputStream(configText.toByteArray(Charsets.UTF_8)))
                    val state = backend.setState(tunnel, Tunnel.State.UP, parsed)
                    check(state == Tunnel.State.UP) { "VPN_DID_NOT_REACH_UP_STATE" }
                    currentState = state
                    if (!runtimePrefs.edit().putString("active-profile-id", args.profileId).commit()) {
                        // Do not leave a live tunnel whose active profile cannot be identified after restart.
                        backend.setState(tunnel, Tunnel.State.DOWN, null)
                        runtimePrefs.edit().remove("active-profile-id").commit()
                        error("ACTIVE_PROFILE_STATE_STORAGE_FAILED")
                    }
                    currentProfileId = args.profileId
                    invoke.resolve(JSObject().put("phase", "connected").put("profileId", args.profileId))
                } catch (error: Exception) {
                    currentState = backend.getState(tunnel)
                    currentProfileId = if (currentState == Tunnel.State.UP) previousProfileId else null
                    invoke.reject(error.message ?: "WIREGUARD_CONNECT_FAILED")
                }
            }
        }
    }

    @Command
    fun disconnect(invoke: Invoke) {
        scope.launch {
            backendMutex.withLock {
                try {
                    backend.setState(tunnel, Tunnel.State.DOWN, null)
                    currentState = backend.getState(tunnel)
                    currentProfileId = null
                    check(runtimePrefs.edit().remove("active-profile-id").commit()) {
                        "ACTIVE_PROFILE_STATE_CLEAR_FAILED"
                    }
                    invoke.resolve(JSObject().put("phase", "direct"))
                } catch (error: Exception) {
                    currentState = backend.getState(tunnel)
                    invoke.reject(error.message ?: "WIREGUARD_DISCONNECT_FAILED")
                }
            }
        }
    }

    @Command
    fun status(invoke: Invoke) {
        scope.launch {
            backendMutex.withLock {
                try {
                    currentState = backend.getState(tunnel)
                    currentProfileId = if (currentState == Tunnel.State.UP) {
                        runtimePrefs.getString("active-profile-id", currentProfileId)
                    } else {
                        runtimePrefs.edit().remove("active-profile-id").apply()
                        null
                    }
                    invoke.resolve(JSObject().put("phase", if (currentState == Tunnel.State.UP) "connected" else "direct").put("profileId", currentProfileId))
                } catch (error: Exception) {
                    invoke.reject(error.message ?: "VPN_STATUS_FAILED")
                }
            }
        }
    }
}
`;

await writeFile(pluginPath, pluginSource);
console.log(`Generated Tauri WireGuard plugin at ${pluginPath}`);


const vaultPath = resolve(nativeDir, "MuseProfileVault.kt");
const vaultSource = `package ${namespace}

import android.content.Context
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties

/**
 * Encrypts WireGuard profile text with a non-exportable Android Keystore AES key.
 * Only ciphertext and the GCM IV are persisted in app-private preferences.
 * No plaintext fallback is provided.
 */
internal class MuseProfileVault(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences("muse-vpn-vault", Context.MODE_PRIVATE)

    @Synchronized
    fun save(profileId: String, name: String, config: String) {
        validateId(profileId)
        require(name.isNotBlank() && name.length <= 60 && name.none { it.isISOControl() }) {
            "PROFILE_NAME_INVALID"
        }
        require(config.isNotBlank()) { "WIREGUARD_CONFIG_EMPTY" }
        require(config.toByteArray(Charsets.UTF_8).size <= 64 * 1024) { "CONFIG_TOO_LARGE" }
        check(prefs.contains(profileId) || list().size < 100) { "PROFILE_LIMIT_REACHED" }
        val ivAndCiphertext = encrypt(profileId, config)
        check(prefs.edit().putString(profileId, Base64.encodeToString(ivAndCiphertext, Base64.NO_WRAP)).putString("$profileId.name", name).commit()) {
            "PROFILE_STORAGE_FAILED"
        }
    }

    @Synchronized
    fun load(profileId: String): String? {
        validateId(profileId)
        val encoded = prefs.getString(profileId, null) ?: return null
        val packed = Base64.decode(encoded, Base64.NO_WRAP)
        require(packed.size > 12) { "PROFILE_CIPHERTEXT_INVALID" }
        val iv = packed.copyOfRange(0, 12)
        val ciphertext = packed.copyOfRange(12, packed.size)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, getOrCreateKey(), GCMParameterSpec(128, iv))
        cipher.updateAAD(profileId.toByteArray(Charsets.UTF_8))
        return String(cipher.doFinal(ciphertext), Charsets.UTF_8)
    }

    @Synchronized
    fun list(): List<Pair<String, String>> = prefs.all.keys.filter { !it.endsWith(".name") }.mapNotNull { id ->
        prefs.getString("$id.name", null)?.let { name -> id to name }
    }

    @Synchronized
    fun delete(profileId: String) {
        validateId(profileId)
        check(prefs.edit().remove(profileId).remove("$profileId.name").commit()) { "PROFILE_DELETE_FAILED" }
    }

    private fun encrypt(profileId: String, plaintext: String): ByteArray {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
        cipher.updateAAD(profileId.toByteArray(Charsets.UTF_8))
        val ciphertext = cipher.doFinal(plaintext.toByteArray(Charsets.UTF_8))
        return cipher.iv + ciphertext
    }

    private fun getOrCreateKey(): SecretKey {
        val keyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (keyStore.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        // Never silently replace a missing key while ciphertext still exists:
        // doing so would make every previously saved profile permanently unreadable.
        check(prefs.all.keys.none { !it.endsWith(".name") }) {
            "VAULT_KEY_MISSING_REIMPORT_REQUIRED"
        }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(
            KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setRandomizedEncryptionRequired(true)
                .build()
        )
        return generator.generateKey()
    }

    private fun validateId(profileId: String) {
        require(profileId.matches(Regex("[A-Za-z0-9_-]{1,80}"))) { "PROFILE_ID_INVALID" }
    }

    private companion object {
        const val KEY_ALIAS = "muse-deck-wireguard-profiles-v1"
    }
}
`;
await writeFile(vaultPath, vaultSource);
console.log(`Generated Android Keystore profile vault at ${vaultPath}`);

console.log("Prepared generated Android project with the pinned WireGuard tunnel library.");
