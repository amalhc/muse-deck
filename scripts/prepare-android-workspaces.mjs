import { mkdir, readFile, writeFile } from "node:fs/promises";
import { resolve } from "node:path";

const gradlePath = resolve("src-tauri/gen/android/app/build.gradle.kts");
const gradle = await readFile(gradlePath, "utf8");
const namespace = gradle.match(/namespace\s*=\s*"([^"]+)"/)?.[1];
if (!namespace) throw new Error("Android namespace is missing.");
const packagePath = namespace.split(".").join("/");
const nativeDir = resolve("src-tauri/gen/android/app/src/main/java", packagePath);
await mkdir(nativeDir, { recursive: true });

const activitySource = `package ${namespace}

import android.app.Activity
import android.os.Bundle
import android.view.ViewGroup
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.TextView
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.lang.ref.WeakReference
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap

/**
 * Remote account content runs in a dedicated WebView with a named WebKit profile.
 * This Activity exposes no Tauri bridge or JavaScript interface to remote content.
 */
class MuseAccountActivity : Activity() {
    private var accountId: String? = null
    private var browser: WebView? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        accountId = intent.getStringExtra(EXTRA_ACCOUNT_ID)
        val name = intent.getStringExtra(EXTRA_ACCOUNT_NAME).orEmpty().take(48)
        val id = accountId
        if (id.isNullOrBlank() || !id.matches(Regex("[A-Za-z0-9_-]{1,64}"))) {
            showMessage("Invalid workspace identifier.")
            return
        }
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            showMessage("Separate browser profiles are not supported by this Android System WebView. Update Android System WebView and try again.")
            return
        }
        try {
            val webView = WebView(this)
            // Must be set before attaching the WebView or navigating it.
            WebViewCompat.setProfile(webView, profileName(id))
            webView.settings.javaScriptEnabled = true
            webView.settings.domStorageEnabled = true
            webView.settings.javaScriptCanOpenWindowsAutomatically = false
            webView.webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                    return request.url.scheme != "https"
                }
            }
            browser = webView
            active[id] = WeakReference(this)
            title = if (name.isBlank()) "Muse Workspace" else "Muse — $name"
            setContentView(webView, ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            ))
            webView.loadUrl("https://muse.ai")
        } catch (error: Exception) {
            showMessage("Could not open isolated workspace: \${error.message ?: "WebView error"}")
        }
    }

    private fun showMessage(message: String) {
        setContentView(TextView(this).apply {
            text = message
            textSize = 16f
            setPadding(32, 48, 32, 32)
        })
    }

    override fun onDestroy() {
        accountId?.let { id ->
            if (active[id]?.get() === this) active.remove(id)
        }
        browser?.apply {
            stopLoading()
            loadUrl("about:blank")
            clearHistory()
            removeAllViews()
            destroy()
        }
        browser = null
        super.onDestroy()
    }

    companion object {
        const val EXTRA_ACCOUNT_ID = "muse.account.id"
        const val EXTRA_ACCOUNT_NAME = "muse.account.name"
        private val active = ConcurrentHashMap<String, WeakReference<MuseAccountActivity>>()

        fun profileName(accountId: String): String {
            val digest = MessageDigest.getInstance("SHA-256")
                .digest(accountId.toByteArray(Charsets.UTF_8))
            return "muse_" + digest.take(20).joinToString("") { "%02x".format(it) }
        }

        fun close(accountId: String): Boolean {
            val instance = active[accountId]?.get() ?: return false
            instance.runOnUiThread { instance.finish() }
            return true
        }

        fun isOpen(accountId: String): Boolean = active[accountId]?.get() != null
    }
}
`;
await writeFile(resolve(nativeDir, "MuseAccountActivity.kt"), activitySource);

const manifestPath = resolve("src-tauri/gen/android/app/src/main/AndroidManifest.xml");
let manifest = await readFile(manifestPath, "utf8");
const activityTag = '<activity android:name=".MuseAccountActivity" android:exported="false" android:configChanges="orientation|screenSize|keyboardHidden" />';
if (!manifest.includes("MuseAccountActivity")) {
  manifest = manifest.replace("</application>", `        ${activityTag}\n    </application>`);
  if (!manifest.includes("MuseAccountActivity")) throw new Error("Could not register MuseAccountActivity in generated Android manifest.");
  await writeFile(manifestPath, manifest);
}

const pluginPath = resolve(nativeDir, "MuseWireGuardPlugin.kt");
let plugin = await readFile(pluginPath, "utf8");
if (!plugin.includes("fun openWorkspace(invoke: Invoke)")) {
  plugin = plugin.replace(
    "import android.app.Activity",
    "import android.app.Activity\nimport android.content.Intent\nimport androidx.webkit.ProfileStore\nimport androidx.webkit.WebViewFeature",
  );
  const methods = `
    @Command
    fun openWorkspace(invoke: Invoke) {
        val args = invoke.parseArgs(WorkspaceArgs::class.java)
        if (!args.accountId.matches(Regex("[A-Za-z0-9_-]{1,64}"))) {
            invoke.reject("WORKSPACE_ID_INVALID", "WORKSPACE_ID_INVALID")
            return
        }
        activity.runOnUiThread {
            try {
                check(WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
                    "WEBVIEW_MULTI_PROFILE_UNSUPPORTED"
                }
                val intent = Intent(activity, MuseAccountActivity::class.java)
                    .putExtra(MuseAccountActivity.EXTRA_ACCOUNT_ID, args.accountId)
                    .putExtra(MuseAccountActivity.EXTRA_ACCOUNT_NAME, args.accountName)
                activity.startActivity(intent)
                invoke.resolve(JSObject().put("opened", true))
            } catch (error: Exception) {
                invoke.reject(error.message ?: "WORKSPACE_OPEN_FAILED")
            }
        }
    }

    @Command
    fun closeWorkspace(invoke: Invoke) {
        val args = invoke.parseArgs(WorkspaceIdArgs::class.java)
        if (!args.accountId.matches(Regex("[A-Za-z0-9_-]{1,64}"))) {
            invoke.reject("WORKSPACE_ID_INVALID", "WORKSPACE_ID_INVALID")
            return
        }
        val closed = MuseAccountActivity.close(args.accountId)
        invoke.resolve(JSObject().put("closed", closed))
    }

    @Command
    fun deleteWorkspace(invoke: Invoke) {
        val args = invoke.parseArgs(WorkspaceIdArgs::class.java)
        if (!args.accountId.matches(Regex("[A-Za-z0-9_-]{1,64}"))) {
            invoke.reject("WORKSPACE_ID_INVALID", "WORKSPACE_ID_INVALID")
            return
        }
        activity.runOnUiThread {
            try {
                check(!MuseAccountActivity.isOpen(args.accountId)) { "CLOSE_WORKSPACE_BEFORE_DELETE" }
                check(WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
                    "WEBVIEW_MULTI_PROFILE_UNSUPPORTED"
                }
                val deleted = ProfileStore.getInstance().deleteProfile(
                    MuseAccountActivity.profileName(args.accountId)
                )
                invoke.resolve(JSObject().put("deleted", deleted))
            } catch (error: Exception) {
                invoke.reject(error.message ?: "WORKSPACE_DELETE_FAILED")
            }
        }
    }
`;
  plugin = plugin.replace(
    "@TauriPlugin\nclass MuseWireGuardPlugin",
    `@InvokeArg
internal class WorkspaceArgs {
    lateinit var accountId: String
    lateinit var accountName: String
}

@InvokeArg
internal class WorkspaceIdArgs {
    lateinit var accountId: String
}

@TauriPlugin
class MuseWireGuardPlugin`,
  );
  plugin = plugin.replace(/\n}\s*$/, `\n${methods}\n}\n`);
  await writeFile(pluginPath, plugin);
}

console.log("Prepared isolated Android account WebView profiles.");
