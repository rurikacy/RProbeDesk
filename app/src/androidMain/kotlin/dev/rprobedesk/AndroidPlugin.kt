package dev.rprobedesk

import android.app.Activity
import androidx.lifecycle.lifecycleScope
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File
import kotlinx.coroutines.*
import org.json.JSONObject

@TauriPlugin
class AndroidPlugin(activity: Activity) : Plugin(activity) {
    @Command
    fun dispatch(invoke: Invoke) {
        val activity = invoke.activity as? MainActivity ?: return invoke.reject("工作区已关闭")
        activity.lifecycleScope.launch(Dispatchers.Main.immediate) {
            try {
                val args = invoke.getArgs()
                val result = activity.bridge.run(args.getString("op"), args.getJSONObject("data"))
                withContext(Dispatchers.Default) {
                    if (result == null) invoke.resolve() else invoke.resolveObject(result)
                }
            } catch (e: Exception) {
                invoke.reject(uiMessage(e.localizedMessage ?: "操作失败"))
            }
        }
    }
}

internal class MobileBridge(private val activity: MainActivity, private val host: AndroidHost) : AutoCloseable {
    private val prefs = DeskPreferences(host.settingsDir)
    private val settings = MobilePreferences(host, prefs)
    private val device = MobileDevice(host, prefs)
    val workspace = MobileWorkspace(host, device)

    init { UiLanguage.english = prefs.english }

    suspend fun run(op: String, data: JSONObject): Any? = when (op) {
        "version" -> host.appVersion
        "copy" -> host.copy(data.getString("text")).let { true }
        "theme" -> activity.applyTheme(data.getBoolean("dark")).let { true }
        "background" -> activity.moveTaskToBack(true)
        "checkUpdate" -> withContext(Dispatchers.IO) { checkRelease(host.appVersion) }
        "downloadUpdate" -> {
            val apk = withContext(Dispatchers.IO) {
                downloadRelease(data.getString("version"), false, File(host.cacheDir, "updates")) { _, _ -> }
            }
            host.installUpdate(apk)
            true
        }
        "discover", "pair", "connect", "confirm", "reconnect", "status", "disconnect",
        "keyboard", "mirror", "mirrorStop", "screenshot", "panel", "details" -> device.run(op, data)
        "load", "saveDevice", "removeDevice", "select", "markConnected", "saveCommand", "removeCommand",
        "reorderDevices", "reorderCommands", "settings", "syncImport", "syncExport", "syncApply",
        "davTest", "davDownload", "davUpload" -> settings.run(op, data)
        else -> workspace.run(op, data)
    }

    override fun close() {
        workspace.close()
        device.close()
    }
}
