package dev.rprobedesk

import android.net.Uri
import android.util.Base64
import android.view.DragAndDropPermissions
import java.io.File
import java.nio.ByteBuffer
import java.util.UUID
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.collect
import org.json.JSONArray
import org.json.JSONObject

/** The bridge enters on Main. A request keeps its original transport for its entire lifetime. */
internal class MobileWorkspace(val host: AndroidHost, val device: MobileDevice) : AutoCloseable {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val requests = mutableSetOf<Job>()
    private var transfer: Transfer? = null
    private var shellTask: ShellTask? = null
    private var logs: Capture? = null
    private data class Drop(val uri: Uri, val permission: DragAndDropPermissions)
    private val drops = mutableMapOf<String, Drop>()

    init {
        device.onDisconnect = { disconnect() }
        scope.launch(Dispatchers.IO) { runCatching { recoverLocalStages(host.cacheDir) } }
        scope.launch {
            host.foreground.collect { foreground ->
                if (!foreground) logs?.reader?.cancel()
            }
        }
    }

    // An opaque, single-use name lets the existing drop handler request this document.
    // Never accept a filesystem path or arbitrary content URI from the WebView.
    fun claimDrop(uri: Uri, permission: DragAndDropPermissions): String {
        val token = "${UUID.randomUUID()}.apk"
        drops[token] = Drop(uri, permission)
        scope.launch {
            delay(15_000)
            drops.remove(token)?.permission?.release()
        }
        return token
    }

    private fun disconnect() {
        logs?.close()
        logs = null
        requests.toList().forEach { it.cancel(CancellationException("设备连接已结束，请核实原设备上的操作结果")) }
        transfer = null
        shellTask = null
        drops.values.forEach { it.permission.release() }
        drops.clear()
    }

    override fun close() {
        device.onDisconnect = {}
        disconnect()
        scope.cancel()
    }

    suspend fun run(op: String, data: JSONObject): Any? {
        if (op == "logExport") return withContext(Dispatchers.IO) {
            val doc = host.pickSave("RProbeDesk-${System.currentTimeMillis()}.txt") ?: return@withContext null
            staged("txt") { it.writeText(data.getString("text")); doc.writeFrom(it) }
            doc.name
        }
        val session = device.requireSession(data)
        when (op) {
            "files.cancel", "files.progress" -> return transfer?.takeIf { it.id == data.getString("job") }
                ?.poll(op == "files.cancel")
            "shell.progress", "shell.cancel" -> {
                val active = shellTask?.takeIf { it.id == data.getString("job") } ?: return null
                if (op == "shell.cancel") active.cancel()
                return active.snapshot()
            }
            "logStart" -> {
                val command = logCommand(data.getJSONArray("buffers"))
                logs?.close()
                logs = Capture(session, command)
                return true
            }
            "logStop" -> { logs?.reader?.cancelAndJoin(); return true }
        }
        val capture = logs
        return try {
            coroutineScope {
                val task = coroutineContext.job
                requests.add(task)
                try {
                    if (op == "shell") {
                        check(shellTask == null) { "当前命令仍在运行" }
                        val command = data.getString("command")
                        require(command.isNotBlank()) { "请输入命令" }
                        val active = ShellTask(data.optString("job"))
                        shellTask = active
                        try { active.execute(session, command) }
                        finally { if (shellTask === active) shellTask = null }
                    } else if (op in setOf("apps.install", "files.upload", "files.download")) {
                        check(transfer == null) { "请等待当前传输完成" }
                        val progress = Transfer(data.getString("job"), task)
                        val drop = if (op == "apps.install" && data.has("path")) {
                            requireNotNull(drops.remove(data.getString("path"))) { "拖入的文件授权已失效，请重新选择 APK" }
                        } else null
                        transfer = progress
                        try {
                            withContext(Dispatchers.IO) {
                                when (op) {
                                    "apps.install" -> session.installApk(data, progress, drop)
                                    "files.upload" -> session.upload(data, progress)
                                    else -> session.download(data, progress)
                                }
                            }
                        } finally {
                            if (transfer === progress) transfer = null
                            drop?.permission?.release()
                        }
                    } else withContext(Dispatchers.IO) {
                        when (op) {
                            "apps.list" -> session.currentUser().let { appList(it, session.apps(it)) }
                            "apps.action" -> session.changeApp(data)
                            "apps.catalog" -> session.catalog(data)
                            "files.list" -> session.listFiles(data.getString("dir"))
                            "files.move" -> session.moveFile(data)
                            "logs" -> checkNotNull(capture) { "请先开始日志采集" }
                                .page(data.getLong("after"), data.optBoolean("clear"))
                            else -> error("未知操作 · $op")
                        }
                    }
                } finally {
                    requests.remove(task)
                }
            }
        } catch (e: CancellationException) {
            currentCoroutineContext().ensureActive()
            error(e.message ?: "已取消")
        }
    }

    private class ShellTask(val id: String) {
        private lateinit var reader: Job
        private var cancelled = false

        fun cancel() {
            cancelled = true
            reader.cancel()
        }

        private val stdout = StringBuilder()
        private val stderr = StringBuilder()
        private var changed = false

        @Synchronized private fun append(line: String, error: Boolean) {
            val buffer = if (error) stderr else stdout
            buffer.append(line).append('\n')
            if (buffer.length > 65536) {
                var first = buffer.length - 32768
                if (buffer[first].isLowSurrogate()) first++
                buffer.delete(0, first).insert(0, "…\n")
            }
            changed = true
        }

        @Synchronized fun snapshot(force: Boolean = false): JSONObject? {
            if (!changed && !force) return null
            changed = false
            return JSONObject().put("stdout", stdout.toString()).put("stderr", stderr.toString())
        }

        suspend fun execute(session: DeviceSession, command: String): JSONObject = supervisorScope {
            val pending = async(Dispatchers.IO) { session.shell(command, ::append) }
            reader = pending
            try {
                val reply = pending.await()
                JSONObject().put("stdout", reply.stdout).put("stderr", reply.stderr)
                    .put("code", reply.exitCode ?: JSONObject.NULL)
            } catch (e: Exception) {
                // Closing an active stream can end the read with an IOException.
                ensureActive()
                if (!cancelled) throw e
                checkNotNull(snapshot(force = true)).put("cancelled", true)
            }
        }
    }

    private fun appList(user: Int, apps: List<TargetApp>): JSONObject {
        val rows = JSONArray()
        for (app in apps) {
            rows.put(JSONObject().put("name", app.name).put("version", app.version)
                .put("system", app.system).put("frozen", app.frozen).put("launchable", app.launchable))
        }
        return JSONObject().put("user", user).put("apps", rows)
    }

    private val packagePattern = Regex("[A-Za-z][A-Za-z0-9_]*(?:[.][A-Za-z][A-Za-z0-9_]*)*")
    private fun packageName(name: String): String {
        require(name.length <= 255 && packagePattern.matches(name)) { "应用包名无效" }
        return name
    }

    private suspend fun DeviceSession.verifyUser(user: Int) {
        check(user == currentUser()) { "Android 用户已切换，请刷新应用列表" }
    }

    private suspend fun DeviceSession.catalog(data: JSONObject): JSONObject {
        val user = data.getInt("user")
        val packages = data.getJSONArray("packages")
        require(packages.length() in 1..120) { "应用图标请求数量无效" }
        val names = List(packages.length()) { packageName(packages.getString(it)) }
        verifyUser(user)
        val resources = appResources(user, names)
        val entries = JSONObject()
        for (name in names) {
            val (label, icon) = resources[name] ?: continue
            entries.put(name, JSONObject().put("label", label)
                .put("icon", icon?.let { Base64.encodeToString(it, Base64.NO_WRAP) }.orEmpty()))
        }
        return entries
    }

    private suspend fun DeviceSession.changeApp(data: JSONObject): JSONObject {
        val user = data.getInt("user")
        val name = packageName(data.getString("name"))
        val action = when (data.getString("action")) {
            "launch" -> "启动"
            "stop" -> "停止"
            "freeze" -> "冻结"
            "enable" -> "解冻"
            "uninstall" -> "卸载"
            else -> error("未知应用操作")
        }
        verifyUser(user)
        val activities = if (action == "启动") {
            checked("cmd package resolve-activity --brief --user $user -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -p ${remoteArg(name)}")
        } else null
        val output = checked(NativeWorkspace.action(user, name, action, activities))
        check(!output.contains("Failure", true) && !output.contains("Error:", true)) { output.takeLast(1200) }
        val apps = apps(user)
        val app = apps.find { it.name == name }
        verifyUser(user)
        val verified = when (action) {
            "冻结" -> app?.frozen == true
            "解冻" -> app?.frozen == false
            "卸载" -> app == null
            else -> true
        }
        check(verified) { "未能核实操作结果，请刷新应用列表" }
        return appList(user, apps)
    }

    private class Transfer(val id: String, val task: Job) {
        private var phase = ""
        private var done = 0L
        private var total: Long? = null

        @Synchronized fun update(name: String, bytes: Long, size: Long?) {
            task.ensureActive()
            phase = name
            done = bytes
            total = size
        }

        // Make cancellation and the transition to an irreversible step mutually exclusive.
        @Synchronized fun finishPhase() {
            task.ensureActive()
            phase = ""
        }

        @Synchronized fun poll(cancel: Boolean): JSONObject? {
            if (phase.isEmpty()) return null
            if (cancel) task.cancel(CancellationException("已取消"))
            return JSONObject().put("phase", phase).put("done", done).put("total", total)
                .put("cancelled", !task.isActive)
        }
    }

    private suspend fun <T> staged(suffix: String, block: suspend (File) -> T): T {
        val ticket = WorkTicket.create(host.cacheDir, "local", mapOf("suffix" to suffix))
        val file = ticket.localFile
        try { return block(file) }
        finally { ticket.release(!file.exists() || file.delete()) }
    }

    private suspend fun confirm(title: String, message: String) {
        check(withContext(Dispatchers.Main.immediate) { host.confirm(title, message) }) { "已取消" }
    }

    private suspend fun DeviceSession.installApk(data: JSONObject, progress: Transfer, drop: Drop?): String? {
        val user = if (data.isNull("user")) currentUser() else data.getInt("user")
        val en = data.optBoolean("en")
        val doc = when {
            drop != null -> host.inputDocument(drop.uri).also {
                require(it.name.endsWith(".apk", true)) { "请选择 APK 文件" }
            }
            data.has("url") -> null
            else -> host.pickOpen(".apk") ?: return null
        }
        return staged("apk") { file ->
            val source = if (doc != null) {
                progress.update("read", 0, doc.size)
                doc.openInput().use { input ->
                    stageStream(input, file, doc.size) { progress.update("read", it, doc.size) }
                }
                doc.name
            } else {
                downloadApk(data.getString("url"), file, { address ->
                    confirm(if (en) "Allow unencrypted HTTP download?" else "允许明文 HTTP 下载？", address)
                }) { n, size -> progress.update("download", n, size) }
            }
            progress.finishPhase()
            val apk = readApk(file)
            verifyUser(user)
            val installed = apps(user).find { it.name == apk.packageName }
            val title = if (installed == null) {
                if (en) "Install APK" else "安装 APK"
            } else if (en) "Update APK" else "更新 APK"
            val replacement = installed?.let {
                if (en) "\nThis will replace the installed version ${it.version}."
                else "\n更新将替换设备上的版本 ${it.version}。"
            }.orEmpty()
            val target = if (en) "Android user $user" else "Android 用户 $user"
            val size = file.length()
            confirm(title, "$serial · $target\n${apk.packageName}\n${apk.versionName.orEmpty()} (${apk.versionCode})\n$source · ${byteCount(size)}$replacement")
            verifyUser(user)
            progress.update("upload", 0, size)
            val output = install(file, user, { progress.update("upload", it, size) }, progress::finishPhase)
            check(!output.contains("Failure", true) && !output.contains("Error:", true)) { output.takeLast(1200) }
            check(apps(user).any { it.name == apk.packageName && it.version == apk.versionCode.toString() }) {
                "未能核实安装版本，请刷新应用列表"
            }
            apk.packageName
        }
    }

    private suspend fun DeviceSession.listFiles(dir: String): JSONArray {
        require(dir.startsWith('/') && '\u0000' !in dir) { "请输入设备绝对路径" }
        val rows = JSONArray()
        for (file in files(dir)) {
            rows.put(JSONObject().put("name", file.name).put("directory", file.directory)
                .put("link", file.link).put("regular", file.regular)
                .put("size", file.bytes).put("modified", file.modified))
        }
        return rows
    }

    private suspend fun DeviceSession.moveFile(data: JSONObject): String {
        val name = data.getString("name")
        val source = remotePath(data.getString("dir"), name)
        val destination = remotePath(data.getString("destination"), name)
        require(source != destination) { "文件已在该目录" }
        val original = fileStamp(source)
        require(regularStamp(original)) { "源文件已变化，请刷新后重试" }
        val existing = fileStamp(destination)
        require(existing.isEmpty() || regularStamp(existing)) { "目标不是普通文件，无法覆盖" }
        require(original != existing) { "源和目标指向同一文件" }
        val en = data.optBoolean("en")
        val title = if (existing.isEmpty()) {
            if (en) "Move file?" else "移动文件？"
        } else if (en) "Move and overwrite file?" else "移动并覆盖同名文件？"
        confirm(title, "$serial\n$source\n→ $destination")
        publishFile(source, destination, existing, original)
        return destination
    }

    private suspend fun DeviceSession.upload(data: JSONObject, progress: Transfer): String? {
        val dir = data.getString("dir")
        val doc = host.pickOpen() ?: return null
        val path = remotePath(dir, doc.name)
        val existing = fileStamp(path)
        if (existing.isNotEmpty()) {
            require(regularStamp(existing)) { "目标不是普通文件，无法覆盖" }
            confirm(if (data.optBoolean("en")) "Overwrite existing file?" else "覆盖同名文件？", "$serial\n$path")
        }
        val marker = UUID.randomUUID().toString()
        val ticket = WorkTicket.create(host.settingsDir, "upload",
            mapOf("profile" to (verifiedPeerKey ?: serial), "directory" to dir, "marker" to marker))
        val folder = remoteArg(remoteStage(ticket))
        val temp = remotePath(remoteStage(ticket), "payload")
        try {
            checked("umask 077; mkdir -- $folder && cd $folder && printf '%s' ${remoteArg(marker)} > owner")
            progress.update("upload", 0, doc.size)
            doc.openInput().use { input ->
                push(temp, input, doc.size) { progress.update("upload", it, doc.size) }
            }
            val actual = checked("stat -c %s -- ${remoteArg(temp)}").trim().toLong()
            check(doc.size == null || doc.size == actual) { "上传字节数不一致" }
            progress.finishPhase()
            publishFile(temp, path, existing)
        } finally {
            val cleaned = withContext(NonCancellable) {
                withTimeoutOrNull(3500) { runCatching { cleanUpload(ticket, sameSession = true) }.isSuccess } == true
            }
            ticket.release(cleaned)
            check(cleaned) { "暂存目录和上传结果待核实 · ${remoteStage(ticket)}" }
        }
        return path
    }

    private suspend fun DeviceSession.download(data: JSONObject, progress: Transfer): String? {
        val name = data.getString("name")
        val path = remotePath(data.getString("dir"), name)
        val size = data.getLong("size")
        val doc = host.pickSave(name) ?: return null
        staged("part") { file ->
            val before = fileStamp(path)
            require(regularStamp(before)) { "源文件已变化，请刷新后重试" }
            progress.update("download", 0, size)
            file.outputStream().use { output -> pull(path, output) { progress.update("download", it, size) } }
            check(file.length() == size && fileStamp(path) == before) { "设备文件已变化，请刷新后重试" }
            progress.finishPhase()
            doc.writeFrom(file)
        }
        return doc.name
    }

    private fun logCommand(buffers: JSONArray): String = buildString {
        append("logcat -v threadtime -T 100")
        val choices = setOf("main", "system", "radio", "events", "crash", "kernel", "all", "default")
        for (i in 0 until buffers.length()) {
            val buffer = buffers.getString(i)
            require(buffer in choices) { "日志缓冲区无效" }
            append(" -b ").append(buffer)
        }
    }

    private inner class Capture(session: DeviceSession, command: String) : AutoCloseable {
        private val handle = NativeCore.openLog()
        @Volatile private var failure: String? = null
        val reader = scope.launch(Dispatchers.IO) {
            try {
                val reply = (session as LogSource).collectLog(command) { bytes, size ->
                    NativeCore.appendLog(handle, bytes, size)
                }
                if (isActive && reply.exitCode != 0) failure = "logcat (${reply.exitCode}) ${reply.stderr.takeLast(500)}"
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) {
                // Stopping the reader closes the ADB stream and can unblock it with an IOException.
                if (isActive) failure = e.message ?: "读取日志失败"
            }
            finally { NativeCore.finishLog(handle) }
        }

        override fun close() {
            reader.cancel()
            reader.invokeOnCompletion { NativeCore.closeLog(handle) }
        }

        private var lastCursor = 0L
        private var lastRow: DeviceLog? = null

        @Synchronized fun page(after: Long, clear: Boolean): JSONObject {
            val running = !reader.isCompleted
            val rows = JSONArray()
            var cursor = after
            var parent = lastRow.takeIf { after == lastCursor }
            val fields = IntArray(9)
            // Each native packet holds at most 256 entries. Bound one poll to the ring size.
            while (rows.length() < 1500) {
                val packet = ByteBuffer.wrap(NativeCore.readLogPage(handle, cursor))
                if (!packet.hasRemaining()) break
                val end = packet.long
                val evicted = packet.long
                val newest = packet.long
                if (clear) { cursor = newest; break }
                if (cursor < evicted) parent = null
                while (packet.hasRemaining()) {
                    val size = packet.int
                    for (i in fields.indices) fields[i] = packet.int
                    val text = String(packet.array(), packet.position(), size, Charsets.UTF_8)
                    packet.position(packet.position() + size)
                    val row = logRow(text, fields, 0, parent)
                    rows.put(JSONObject().put("text", text).put("level", row.level?.toString().orEmpty())
                        .put("pid", row.pid).put("tag", row.tag))
                    parent = row
                }
                cursor = end
                if (cursor >= newest) break
            }
            if (cursor >= lastCursor) {
                lastCursor = cursor
                lastRow = if (clear) null else parent
            }
            return JSONObject().put("running", running).put("rows", rows).put("after", cursor)
                .put("error", failure ?: JSONObject.NULL)
        }
    }
}
