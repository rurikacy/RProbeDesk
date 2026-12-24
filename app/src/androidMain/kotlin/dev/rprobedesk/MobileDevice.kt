package dev.rprobedesk

import android.os.SystemClock
import androidx.annotation.Keep
import java.io.File
import java.io.IOException
import kotlinx.coroutines.*
import org.json.JSONArray
import org.json.JSONObject

/** The bridge dispatches on Main. A reconnect always gets a new handle, even at the same IP. */
internal class MobileDevice(val host: AndroidHost, val prefs: DeskPreferences) : AutoCloseable {
    private data class Link(
        val id: Long, val device: DeskDevice, val transport: DeviceSession,
        val owner: DeviceSessionLease, val probe: DeskProbe, var review: String?,
        val attempt: String,
    ) {
        val alive get() = (transport as? SessionHealth)?.transportAlive != false
        val identity get() = transport.verifiedPeerKey ?: probe.digest
        var lastTraffic = SystemClock.elapsedRealtime()
        var ticks = longArrayOf()
    }
    private data class Recovery(val id: Long, val device: DeskDevice, val identity: String)

    private var nextId = SystemClock.elapsedRealtime()
    private var current: Link? = null
    private val parked = mutableMapOf<String, Link>()
    private var recovery: Recovery? = null
    private var opening: Job? = null
    private var openingId = ""
    private var closed = false
    var onDisconnect: () -> Unit = {}

    private fun parkedInfo() = JSONObject().put("parked", JSONArray(parked.keys.toList()))

    private fun Link.describe() = parkedInfo()
        .put("session", id).put("id", device.id).put("port", device.port)
        .put("serial", device.address).put("model", probe.model).put("deviceDigest", probe.digest)
        .put("review", review?.let { uiMessage(it) }).put("mirror", host.mirrorActive.value)

    private fun selected(data: JSONObject): Link {
        val link = current
        check(link != null && link.id == data.optLong("session") && link.alive) {
            "设备会话已关闭或切换，请重新连接"
        }
        check(link.review == null) { "请先核对目标设备" }
        return link
    }

    fun requireSession(data: JSONObject): DeviceSession = selected(data).transport

    private fun Link.release() {
        // Closing a libadb socket may wait for its reader. Detach it before releasing it on IO.
        CoroutineScope(Dispatchers.IO).launch { runCatching { owner.close() } }
    }

    private fun detach(keep: Boolean = false) {
        val old = current ?: return
        current = null
        if (keep && old.alive && old.review == null) parked[old.device.id] = old
        else old.release()
        host.stopKeyboard()
        host.stopMirror()
        onDisconnect()
    }

    private fun clearParked() {
        parked.values.forEach { it.release() }
        parked.clear()
    }

    override fun close() {
        closed = true
        recovery = null
        opening?.cancel()
        detach()
        clearParked()
    }

    private suspend fun endpoint(data: JSONObject, retry: Recovery?): DeskDevice {
        val saved = prefs.devices.singleOrNull { it.id == (retry?.device?.id ?: data.getString("id")) }
        check(saved != null) { "设备资料已变化，请重新连接" }
        if (retry == null) {
            check(saved.ip == normalizedIp(data.getString("address")) && saved.port == data.getInt("port")) {
                "设备资料已变化，请重新连接"
            }
            return saved
        }
        check(saved.address == retry.device.address) { "原会话已切换" }
        if (!data.optBoolean("rediscover") || !retry.identity.startsWith("tls:")) return saved
        // Only a pinned TLS peer may move to a different advertised port on this IP.
        val ports = withTimeoutOrNull(8000) { host.discoverDevices() }.orEmpty()
            .filter { it.ip == saved.ip && it.port != saved.port && it.service == "_adb-tls-connect._tcp" }
            .map { it.port }.distinct()
        return saved.copy(port = ports.singleOrNull() ?: saved.port)
    }

    private suspend fun connect(data: JSONObject, reconnect: Boolean): JSONObject = coroutineScope {
        check(opening == null) { "正在连接设备" }
        val attempt = if (reconnect) "" else data.getString("attempt")
        val retry = if (reconnect) {
            check(current == null) { "原会话已切换" }
            recovery?.takeIf { it.id == data.optLong("session") } ?: error("原设备没有可用于重连的身份")
        } else {
            check(attempt.isNotBlank() && (current == null || current?.id == data.optLong("session"))) {
                "原会话已切换"
            }
            detach(keep = true)
            recovery = null
            null
        }
        opening = currentCoroutineContext().job
        openingId = attempt
        var pending: DeviceSessionLease? = null
        try {
            withContext(Dispatchers.IO) { NativeCore.ensureLoaded() }
            val device = endpoint(data, retry)
            parked.remove(device.id)?.let { saved ->
                if (retry == null && saved.alive && saved.device.address == device.address) {
                    // A new handle also makes callbacks from the previous visit stale.
                    val link = saved.copy(id = ++nextId, device = device, attempt = attempt)
                    current = link
                    return@coroutineScope link.describe()
                }
                saved.release()
            }
            val owner = DeviceSessionLease()
            pending = owner
            owner.observe(SessionEvent.Connect)
            val transport = if (retry == null) host.connect(device.ip, device.port)
                else host.reconnect(device.ip, device.port, retry.identity)
            try {
                owner.observe(SessionEvent.Authenticate)
                owner.own(transport)
            } catch (error: Throwable) {
                withContext(NonCancellable + Dispatchers.IO) { transport.close() }
                throw error
            }
            val plain = transport.verifiedPeerKey == null
            val output = withTimeoutOrNull(12_000) { transport.shell(probeCommand(plain)) }
                ?: error("连接超时，请检查无线调试主页中的连接端口")
            val probe = parseProbe(output.stdout)
            val identity = transport.verifiedPeerKey ?: probe.digest
            if (retry != null && identity != retry.identity) {
                throw PeerRejected(TransportError.Identity.code, "目标身份已变更，请手动核对设备")
            }
            val review = if (retry == null) probe.review(device, plain) else null
            owner.bind(identity)
            if (review == null) owner.observe(SessionEvent.Verified)
            ensureActive()
            val link = Link(++nextId, device, transport, owner, probe, review, attempt)
            val result = link.describe()
            current = link
            recovery = null
            pending = null
            result
        } finally {
            opening = null
            openingId = ""
            pending?.let { withContext(NonCancellable + Dispatchers.IO) { it.close() } }
        }
    }

    private suspend fun status(data: JSONObject): JSONObject? {
        parked.values.removeAll { link ->
            if (link.alive) false else { link.release(); true }
        }
        // A recreated WebView asks for the live handle before its first render.
        val link = current ?: return if (data.isNull("session") && parked.isNotEmpty()) parkedInfo() else null
        if (!data.isNull("session") && link.id != data.optLong("session")) return null
        if (link.alive && link.review == null && SystemClock.elapsedRealtime() - link.lastTraffic >= 12_000) {
            link.lastTraffic = SystemClock.elapsedRealtime()
            val reply = try { withTimeoutOrNull(10_000) { link.transport.shell("echo RProbeDesk") } }
                catch (_: IOException) { null }
            if (current !== link) return null
            link.owner.observe(if (reply?.exitCode == 0 && reply.stdout.trim() == "RProbeDesk")
                SessionEvent.Verified else SessionEvent.ProbeFailed)
        }
        if (link.alive && link.owner.phase.value != SessionPhase.DeviceUnavailable) return link.describe()
        recovery = link.identity?.takeIf { link.review == null }?.let { Recovery(link.id, link.device, it) }
        detach()
        return null
    }

    // The shared Rust panel formatter returns the CPU baseline separately from the display fields.
    @Keep private external fun panelJson(text: String, previous: LongArray?): String

    private suspend fun panel(link: Link, details: Boolean): JSONObject {
        val previous = if (details) null else link.ticks
        val result = withContext(Dispatchers.IO) {
            val reply = withTimeoutOrNull(12_000) {
                link.transport.shell(if (details) panelCommand else metricCommand)
            } ?: error("采样超时")
            JSONObject(panelJson(reply.stdout, previous))
        }
        check(current === link) { "设备会话已关闭" }
        link.lastTraffic = SystemClock.elapsedRealtime()
        if (!details) {
            val ticks = result.remove("ticks") as JSONArray
            link.ticks = LongArray(ticks.length(), ticks::getLong)
            result.put("facts", JSONObject(link.probe.facts).put("IP", link.device.ip))
        }
        return result
    }

    private suspend fun screenshot(link: Link): String? {
        val output = host.pickSave("RProbeDesk_${System.currentTimeMillis()}.png") ?: return null
        check(current === link) { "设备会话已关闭" }
        return withContext(Dispatchers.IO) {
            val file = File.createTempFile("screenshot-", ".png", host.cacheDir)
            try {
                file.outputStream().use { link.transport.screenshot(it) }
                val header = byteArrayOf(-119, 80, 78, 71, 13, 10, 26, 10)
                check(file.inputStream().use { input -> header.all { input.read() == (it.toInt() and 255) } }) {
                    "设备返回的截图格式无效"
                }
                output.writeFrom(file)
                output.name
            } finally { file.delete() }
        }
    }

    suspend fun run(op: String, data: JSONObject): Any? {
        check(!closed) { "设备会话已关闭" }
        return when (op) {
            "discover" -> JSONArray().apply {
                for (item in host.discoverDevices()) put(JSONObject().put("name", item.name)
                    .put("address", item.ip).put("port", item.port).put("pairing", item.pairing))
            }
            "pair" -> {
                host.pair(normalizedIp(data.getString("address")), parsePort(data.getString("port")), data.getString("code"))
                true
            }
            "connect", "reconnect" -> connect(data, op == "reconnect")
            "confirm" -> {
                val link = current
                check(link != null && link.id == data.optLong("session") && link.alive &&
                    link.review != null && data.optBoolean("accept")) { "设备确认未通过" }
                link.owner.observe(SessionEvent.Verified)
                link.review = null
                link.describe()
            }
            "disconnect" -> {
                if (data.has("cancelAttempt")) {
                    val attempt = data.getString("cancelAttempt")
                    require(attempt.isNotBlank())
                    if (openingId == attempt) opening?.cancel()
                    if (current?.attempt == attempt) detach()
                    return null
                }
                if (data.has("parked")) {
                    parked.remove(data.getString("parked"))?.release()
                    return null
                }
                if (data.optBoolean("clearParked")) {
                    clearParked()
                    return null
                }
                val id = data.optLong("session")
                if (current?.id == id) detach()
                if (recovery?.id == id) {
                    recovery = null
                    opening?.cancel()
                }
                null
            }
            "status" -> status(data)
            "keyboard" -> { host.startKeyboard(requireSession(data)); true }
            "mirror" -> { host.startMirror(requireSession(data)); true }
            "mirrorStop" -> { requireSession(data); host.stopMirror(); null }
            "screenshot" -> screenshot(selected(data))
            "panel", "details" -> panel(selected(data), op == "details")
            else -> error("不支持的设备操作")
        }
    }
}
