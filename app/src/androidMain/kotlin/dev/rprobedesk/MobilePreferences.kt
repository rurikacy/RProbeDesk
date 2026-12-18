package dev.rprobedesk

import java.io.File
import java.util.Properties
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okio.buffer
import okio.source
import org.json.JSONArray
import org.json.JSONObject

/** The WebView sees the same workspace as the desktop app, but never receives a saved secret. */
internal class MobilePreferences(private val host: AndroidHost, private val prefs: DeskPreferences) {
    private data class Import(val token: String, val profile: SyncProfile, val before: Properties)
    private var pending: Import? = null

    private fun snapshot(): JSONObject {
        val config = prefs.davConfig()
        UiLanguage.english = prefs.english
        return JSONObject()
            .put("language", if (prefs.english) "en" else "zh")
            .put("colorMode", prefs.colorMode.key)
            .put("selected", prefs.selectedId)
            .put("deviceGrouping", prefs.deviceGrouping.key)
            .put("groupCommandsByTag", prefs.groupCommandsByTag)
            .put("panelGroups", JSONObject(prefs.panelGroups))
            .put("devices", JSONArray(prefs.devices.map { d ->
                JSONObject().put("id", d.id).put("name", d.name).put("label", d.label)
                    .put("ip", d.ip).put("port", d.port).put("address", d.address)
                    .put("site", d.site).put("wifi", d.wifi).put("digest", d.deviceDigest)
                    .put("model", d.lastModel.orEmpty()).put("verifiedEndpoint", d.verifiedEndpoint)
            }))
            .put("commands", JSONArray(prefs.commands.map { c ->
                JSONObject().put("id", c.id).put("name", c.name).put("tag", c.tag).put("text", c.command)
            }))
            .put("dav", JSONObject().put("server", config.server).put("account", config.account)
                .put("root", config.root).put("profile", config.profile).put("hasPassword", prefs.hasDavPassword))
    }

    private fun config(d: JSONObject): DavConfig {
        val old = prefs.davConfig()
        val server = d.getString("server").trim()
        val account = d.getString("account").trim()
        val password = when {
            d.optBoolean("clearPassword") -> ""
            d.optString("password").isNotEmpty() -> d.getString("password")
            server == old.server && account == old.account -> prefs.davPassword()
            else -> ""
        }
        return DavConfig(server, account, password, d.getString("root").trim(), d.getString("profile").trim())
    }

    private fun settings(data: JSONObject) {
        when {
            data.has("colorMode") -> prefs.setColorMode(DeskColorMode.entries.first { it.key == data.getString("colorMode") })
            data.has("language") -> prefs.setEnglish(data.getString("language") == "en")
            data.has("deviceGrouping") -> prefs.setDeviceGrouping(DeviceGrouping.entries.first { it.key == data.getString("deviceGrouping") })
            data.has("groupCommandsByTag") -> prefs.setGroupCommandsByTag(data.getBoolean("groupCommandsByTag"))
            data.has("panelGroup") -> prefs.setPanelGroupExpanded(data.getString("panelGroup"), data.getBoolean("expanded"))
            data.has("dav") -> prefs.saveDav(config(data.getJSONObject("dav")))
        }
    }

    private suspend fun sync(op: String, data: JSONObject): Any? {
        val before = prefs.exportSync()
        if (op == "syncExport") {
            val doc = host.pickSave("RProbeDesk-sync.properties") ?: return null
            val stage = File.createTempFile("sync-", ".properties", host.cacheDir)
            try {
                stage.writeBytes(encodeSyncFile(before))
                doc.writeFrom(stage)
                return true
            } finally { stage.delete() }
        }
        val remote = if (op == "syncImport") {
            val doc = host.pickOpen(".properties") ?: return null
            doc.openInput().source().buffer().use { readSyncFile(it) }
        } else {
            val dav = WebDav(config(data.getJSONObject("dav")))
            when (op) {
                "davTest" -> { dav.test(); return true }
                "davUpload" -> { dav.upload(before); return true }
                else -> dav.download()
            }
        }
        val profile = prefs.inspectSync(remote)
        val token = UUID.randomUUID().toString()
        pending = Import(token, profile, before)
        return JSONObject().put("token", token).put("devices", profile.deviceIds.size).put("commands", profile.commandCount)
    }

    private fun ids(data: JSONObject): List<String> {
        val list = data.getJSONArray("ids")
        return List(list.length()) { list.getString(it) }
    }

    suspend fun run(op: String, data: JSONObject): Any? = withContext(Dispatchers.IO) {
        val id = data.optString("id")
        when (op) {
            "load" -> prefs.error?.let { error(it) }
            "settings" -> settings(data)
            "saveDevice" -> prefs.saveDevice(id.ifBlank { null }, data.optString("name"),
                normalizedIp(data.getString("ip")), parsePort(data.getString("port")), data.optString("wifi"), data.optString("site"))
            "removeDevice" -> prefs.removeDevice(id)
            "select" -> prefs.select(id)
            "markConnected" -> {
                val previous = prefs.devices.first { it.id == id }
                val moved = if (data.has("port")) previous.copy(port = parsePort(data.getString("port"))) else null
                prefs.markConnected(id, data.optString("digest").ifEmpty { previous.deviceDigest },
                    data.optString("model").ifEmpty { previous.lastModel }, data.getString("verifiedEndpoint"), moved)
            }
            "saveCommand" -> prefs.saveCommand(id.ifBlank { null }, data.getString("name"), data.getString("text"), data.optString("tag"))
            "removeCommand" -> prefs.removeCommand(id)
            "reorderDevices" -> {
                val order = ids(data)
                val grouping = prefs.deviceGrouping
                prefs.reorderDevices(order, grouping, grouping.groupKey(prefs.devices.first { it.id == order.first() }))
            }
            "reorderCommands" -> {
                val order = ids(data)
                val tag = if (prefs.groupCommandsByTag) prefs.commands.first { it.id == order.first() }.tag else null
                prefs.reorderCommands(order, tag)
            }
            "syncApply" -> {
                val request = pending?.takeIf { it.token == data.getString("token") } ?: error("请重新导入")
                pending = null
                prefs.applySync(request.profile, request.before)
            }
            else -> return@withContext sync(op, data)
        }
        snapshot()
    }
}
