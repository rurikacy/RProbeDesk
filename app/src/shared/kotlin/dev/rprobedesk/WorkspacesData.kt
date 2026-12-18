package dev.rprobedesk

import java.io.File
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URI
import java.util.Locale
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

internal fun remoteArg(value: String): String {
    require('\u0000' !in value)
    return "'" + value.replace("'", "'\\''") + "'"
}

internal suspend fun DeviceSession.checked(command: String): String {
    // A status trailer also works on older ADB shell transports with no exit-code channel.
    val result = shell("(\n$command\n)\nrpd_status=$?\nprintf '\\n__RPD_STATUS__%d\\n' \"\$rpd_status\"")
    val text = result.stdout.trimEnd('\n', '\r')
    val position = text.lastIndexOf("\n__RPD_STATUS__")
    check(position >= 0) { result.stderr.trim().ifBlank { "设备响应不完整，请核对连接" } }
    val output = text.substring(0, position).removeSuffix("\r")
    if (text.substring(position + 15).trim() != "0") {
        error((result.stderr.trim() + "\n" + output.trim()).trim().takeLast(1200).ifBlank { "设备操作失败" })
    }
    return output
}

internal suspend fun DeviceSession.currentUser(): Int =
    checked("am get-current-user").trim().toIntOrNull()?.takeIf { it >= 0 } ?: error("无法读取当前 Android 用户")

internal data class TargetApp(val name: String, val version: String, val system: Boolean, val frozen: Boolean, val launchable: Boolean?, val label:String = "", val icon:ByteArray? = null)
internal suspend fun DeviceSession.apps(user: Int): List<TargetApp> {
    val all = checked("pm list packages --show-versioncode --user $user")
    val frozen = checked("pm list packages -d --user $user")
    val system = checked("pm list packages -s --user $user")
    val launcher = shell("cmd package query-activities --components --user $user -a android.intent.action.MAIN -c android.intent.category.LAUNCHER")
    return NativeWorkspace.apps(all, frozen, system, launcher.stdout.takeIf { launcher.exitCode == 0 }).asList()
}

internal suspend fun DeviceSession.appResources(user:Int, packages:List<String> = emptyList()): Map<String,Pair<String,ByteArray?>> {
    val remote="/data/local/tmp/rpd-catalog-${java.util.UUID.randomUUID()}.jar"
    try {
        kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
            val bytes = requireNotNull(TargetApp::class.java.getResourceAsStream("/rprobe-catalog.jar")).use { it.readBytes() }
            bytes.inputStream().use { push(remote,it,bytes.size.toLong()) }
        }
        val result = mutableMapOf<String,Pair<String,ByteArray?>>()
        val args=packages.joinToString("") { " " + remoteArg(it) }
        val reply = shell("chmod 444 $remote && CLASSPATH=$remote app_process /system/bin dev.rprobedesk.catalog.AppCatalog $user$args") { line,err ->
            if (!err) NativeWorkspace.catalog(line)?.let { result[it.name] = it.label to it.icon }
        }
        check(reply.exitCode==0 && result.isNotEmpty()) { "设备未提供应用名称和图标" }
        return result
    } finally {
        kotlinx.coroutines.withContext(kotlinx.coroutines.NonCancellable) {
            kotlinx.coroutines.withTimeoutOrNull(3000) { runCatching { shell("rm -f $remote") } }
        }
    }
}

internal fun isCatalogIcon(bytes: ByteArray) = NativeWorkspace.isIcon(bytes)

internal data class TargetFile(
    val name: String, val directory: Boolean, val link: Boolean, val bytes: Long, val modified: Long,
    val regular: Boolean = !directory && !link
)
internal fun remotePath(dir: String, name: String) = NativeWorkspace.path(dir, name)
internal fun parentPath(dir: String) = dir.trimEnd('/').substringBeforeLast('/', "").ifEmpty { "/" }

private const val stampCommand = "stat -c '%f:%d:%i:%s:%y' --"

internal suspend fun DeviceSession.fileStamp(path: String): String {
    val file = remoteArg(path)
    return checked("if [ -e $file ] || [ -L $file ]; then $stampCommand $file; fi").trim()
}

internal fun regularStamp(stamp: String) = NativeWorkspace.regular(stamp)

internal suspend fun DeviceSession.publishFile(source: String, destination: String, existing: String, sourceStamp: String? = null) {
    checked(NativeWorkspace.publish(source, destination, existing, sourceStamp))
}

internal suspend fun DeviceSession.files(dir: String): List<TargetFile> {
    // Encode the listing as one stream so platform line readers preserve CR and LF inside file names.
    val listing = """
        set -o pipefail
        cd ${remoteArg(dir)} || exit 1
        if find . -maxdepth 0 -printf '' >/dev/null 2>&1; then
            find . -mindepth 1 -maxdepth 1 -type l -exec test -d {} \; -printf 'ld %s %T@\n%f\0' -o -printf '%M %s %T@\n%f\0'
        else
            ls -A -- . >/dev/null || exit 1
            for f in ./* ./.[!.]* ./..?*; do
                [ -e "${'$'}f" ] || [ -L "${'$'}f" ] || continue
                if [ -L "${'$'}f" ] && [ -d "${'$'}f" ]; then stat -c 'ld %s %Y' -- "${'$'}f"
                else stat -c '%f %s %Y' -- "${'$'}f"; fi || exit 1
                printf '%s\0' "${'$'}{f#./}"
            done
        fi
    """.trimIndent()
    val data=StringBuilder()
    val reply=shell("set -o pipefail\n(\n$listing\n) | base64") { line,err -> if(!err) data.append(line) }
    check(reply.exitCode==0) { reply.stderr.trim().ifEmpty { "目录不可读" } }
    return NativeWorkspace.files(if(data.isEmpty()) reply.stdout else data.toString(), true).asList()
}

internal fun parseFiles(raw: String): List<TargetFile> = NativeWorkspace.files(raw, false).asList()

internal data class DeviceLog(val text: String, val level: Char? = null, val tag: String = "", val pid: String = "",
                              val timestamp: String = "", val tid: String = "", val sequence:Long = 0)
internal fun logRow(raw:String, fields:IntArray, offset:Int, previous:DeviceLog?,sequence:Long=0):DeviceLog {
    val level=fields[offset]
    if (level == -1 && previous != null) return previous.copy(text = raw,sequence=sequence)
    if (level <= 0) return DeviceLog(raw,sequence=sequence)
    return DeviceLog(raw,level.toChar(),raw.substring(fields[offset+3],fields[offset+4]).trim(),
        raw.substring(fields[offset+1],fields[offset+2]),
        if (fields.size == 9) raw.substring(fields[5],fields[6]) else "",
        if (fields.size == 9) raw.substring(fields[7],fields[8]) else "",sequence)
}
internal fun parseLog(raw:String, previous:DeviceLog?) = logRow(raw,NativeCore.logFields(arrayOf(raw)),0,previous)
internal const val levels = "VDIWEF"
internal data class LogFilter(val level: Char = 'V', val tag: String = "", val pid: String = "", val text: String = "") {
    fun accepts(row: DeviceLog) = (level == 'V' || levels.indexOf(row.level ?: ' ') >= levels.indexOf(level)) &&
        (tag.isBlank() || row.tag.contains(tag.trim(), true)) && (pid.isBlank() || row.pid == pid.trim()) &&
        (text.isBlank() || row.text.contains(text, true))
}

internal fun byteCount(n: Long): String = when {
    n < 1024 -> "$n B"
    n < 1024 * 1024 -> "%.1f KiB".format(Locale.ROOT, n / 1024.0)
    else -> "%.1f MiB".format(Locale.ROOT, n / 1048576.0)
}

internal suspend fun stageStream(input: InputStream, target: File, expected: Long?, progress: (Long) -> Unit): Long {
    val context = currentCoroutineContext()
    var count = 0L
    val bytes = ByteArray(64 * 1024)
    target.outputStream().buffered().use { out ->
        while (true) {
            context.ensureActive()
            val n = input.read(bytes)
            if (n == -1) break
            out.write(bytes, 0, n)
            count += n
            progress(count)
        }
    }
    check(expected == null || count == expected) { "传输不完整，已收到 $count / $expected 字节" }
    return count
}

internal fun apkRedirect(current: URI, location: String): URI {
    val next = try { current.resolve(location) } catch (_: IllegalArgumentException) { error("跳转地址无效") }
    require(next.scheme.equals("http", true) || next.scheme.equals("https", true)) { "跳转仅支持 HTTP 和 HTTPS" }
    check(!(current.scheme.equals("https", true) && next.scheme.equals("http", true))) { "HTTPS 被重定向到明文 HTTP，请重新核对来源" }
    return next
}

internal suspend fun downloadApk(
    text: String, target: File, confirmHttp: suspend (String) -> Unit, progress: (Long, Long?) -> Unit
): String {
    var uri = try { URI(text.trim()) } catch (_: Exception) { error("链接格式无效") }
    repeat(10) {
        currentCoroutineContext().ensureActive()
        val scheme = uri.scheme?.lowercase(Locale.ROOT)
        require(scheme in setOf("http", "https") && !uri.host.isNullOrBlank() && uri.userInfo == null) { "请输入有效的 HTTP 或 HTTPS 直链" }
        if (scheme == "http") confirmHttp(uri.rawAuthority)
        val c = uri.toURL().openConnection() as HttpURLConnection
        try {
            c.instanceFollowRedirects = false
            c.connectTimeout = 10000
            c.readTimeout = 10000
            c.setRequestProperty("Accept-Encoding", "identity")
            val status = c.responseCode
            if (status in listOf(301, 302, 303, 307, 308)) {
                uri = apkRedirect(uri, c.getHeaderField("Location") ?: error("链接跳转缺少地址"))
            } else {
                check(status == 200) { "下载失败，HTTP $status" }
                val size = c.contentLengthLong.takeIf { it >= 0 }
                progress(0, size)
                c.inputStream.use { stageStream(it, target, size) { done -> progress(done, size) } }
                return uri.host
            }
        } catch (e: java.io.IOException) {
            error("下载失败（${e.javaClass.simpleName}），请检查来源和网络")
        } finally { c.disconnect() }
    }
    error("重定向次数过多")
}

