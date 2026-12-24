package dev.rprobedesk

import android.content.Context
import io.github.muntashirakon.adb.AdbStream
import java.io.IOException
import java.nio.ByteBuffer
import java.util.Locale
import java.util.UUID
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel

// scrcpy 3.3.4 control-only session. All reports share one ordered writer.
internal class KeyboardConnection(private val context: Context, private val session: AndroidSession) {
    private val outgoing = Channel<Pair<Int, ByteArray>>(256)
    private val streams = CopyOnWriteArrayList<AdbStream>()
    private val job = SupervisorJob()
    private val scope = CoroutineScope(job + Dispatchers.IO)

    private fun message(zh: String, en: String) = if (UiLanguage.english) en else zh

    fun start(ready: () -> Unit, failed: (String) -> Unit) {
        scope.launch {
            val remote = "/data/local/tmp/rprobedesk-${UUID.randomUUID()}.jar"
            var stage = message("上传控制服务", "Uploading control server")
            try {
                withTimeout(40_000) {
                    context.assets.open("scrcpy-server-v3.3.4").use { session.push(remote, it, null) }
                    stage = message("等待目标启动控制服务", "Waiting for control server")
                    val id = java.security.SecureRandom().nextInt(Int.MAX_VALUE)
                    val socket = String.format(Locale.ROOT, "localabstract:scrcpy_%08x", id)
                    val options = "scid=${id.toString(16)} tunnel_forward=true video=false audio=false control=true " +
                        "send_device_meta=false send_dummy_byte=false clipboard_autosync=false cleanup=false"
                    val server = open("shell:CLASSPATH=$remote app_process / com.genymobile.scrcpy.Server 3.3.4 $options")
                    scope.launch {
                        try {
                            server.openInputStream().bufferedReader().useLines { lines ->
                                for (line in lines) {
                                    if (line.contains("Permission denied", true) || line.contains("EACCES"))
                                        throw IOException(message("目标设备拒绝访问", "Access denied") + " · " + line.take(120))
                                    if (line.contains("ERROR") || line.contains("Could not create UHID", true))
                                        throw IOException(line.take(160))
                                }
                            }
                            throw IOException(message("目标控制服务已退出", "Control server stopped"))
                        } catch (e: Exception) {
                            withContext(Dispatchers.Main) { failed(e.message.orEmpty()) }
                        }
                    }
                    val channel = awaitControl(socket)
                    stage = message("等待目标注册键盘和鼠标", "Waiting for keyboard and mouse registration")
                    val output = channel.openOutputStream()
                    output.write(create(1, "RProbeDesk Keyboard", KEYBOARD) +
                        create(2, "RProbeDesk Mouse", MOUSE))
                    output.flush()
                    scope.launch {
                        try {
                            val buffer = ByteArray(256)
                            val input = channel.openInputStream()
                            // Drain lock LED updates and detect a remote disconnect.
                            while (isActive && input.read(buffer) >= 0) { /* consume LED reports */ }
                            throw IOException(message("控制通道已断开", "Control channel disconnected"))
                        } catch (e: Exception) {
                            withContext(Dispatchers.Main) { failed(e.message.orEmpty()) }
                        }
                    }
                    awaitDevices()
                    withContext(Dispatchers.Main) { ready() }
                    output
                }.let { output ->
                    // libadb waits for an ACK before the next write. Drain only already queued
                    // events, with no timer or frame delay on the first event.
                    val batch = InputBatch()
                    for (first in outgoing) {
                        batch.clear()
                        batch.append(first.first, first.second)
                        for (i in 1 until 256) {
                            val (id, report) = outgoing.tryReceive().getOrNull() ?: break
                            batch.append(id, report)
                        }
                        output.write(batch.bytes, 0, batch.size)
                        output.flush()
                    }
                }
            } catch (e: TimeoutCancellationException) {
                withContext(Dispatchers.Main) { failed(stage + message("超时，请重试", " timed out, please retry")) }
            } catch (e: Exception) {
                withContext(Dispatchers.Main) { failed(e.message ?: stage) }
            } finally {
                withContext(NonCancellable) {
                    closeStreams()
                    withTimeoutOrNull(2500) { runCatching { session.shell("rm -f $remote") } }
                }
            }
        }
    }

    private suspend fun awaitControl(socket: String): AdbStream {
        // On busy Android TV boxes app_process may take over ten seconds to bind.
        // Wait locally on the target when possible instead of flooding adbd with failed opens.
        val name = socket.substringAfter(':')
        session.shell("if [ -r /proc/net/unix ]; then i=0; " +
            "while [ \$i -lt 100 ]; do grep -q '$name' /proc/net/unix; [ \$? -ne 1 ] && break; " +
            "sleep 0.2; i=\$((i+1)); done; fi")
        while (true) {
            currentCoroutineContext().ensureActive()
            try { return open(socket) }
            catch (_: java.net.ConnectException) { delay(250) }
        }
    }

    private suspend fun awaitDevices() {
        while (true) {
            delay(250)
            val result = session.shell("dumpsys input | grep -E 'RProbeDesk (Keyboard|Mouse)'")
            if ("Keyboard" in result.stdout && "Mouse" in result.stdout) return
            if (result.stderr.contains("denied", true)) throw IOException(result.stderr.take(120))
        }
    }

    private fun open(service: String): AdbStream {
        job.ensureActive()
        val stream = session.open(service)
        streams.add(stream)
        if (!job.isActive) { stream.close(); throw CancellationException() }
        return stream
    }

    fun send(id: Int, report: ByteArray): Boolean {
        return outgoing.trySend(id to report).isSuccess
    }

    fun close() {
        outgoing.close()
        job.cancel()
        // Closing the socket also destroys the two remote devices, including any held keys.
        CoroutineScope(Dispatchers.IO).launch { closeStreams() }
    }

    private fun closeStreams() {
        streams.forEach { if (streams.remove(it)) runCatching { it.close() } }
    }

    private fun create(id: Int, name: String, descriptor: String): ByteArray {
        val bytes = name.toByteArray()
        val data = descriptor.chunked(2).map { it.toInt(16).toByte() }.toByteArray()
        return ByteBuffer.allocate(10 + bytes.size + data.size).put(12).putShort(id.toShort())
            .putShort(0).putShort(id.toShort()).put(bytes.size.toByte()).put(bytes)
            .putShort(data.size.toShort()).put(data).array()
    }

    companion object {
        // Boot keyboard: modifier bitmap, reserved byte, six usage codes, five output LEDs.
        private const val KEYBOARD = "05010906a101050719e029e715002501750195088102950175088101" +
            "95057501050819012905910295017503910195067508150025650507190029658100c0"
        // Relative mouse: three buttons, padding, signed X, Y and wheel.
        private const val MOUSE = "05010902a1010901a10005091901290315002501950375018102950175058101" +
            "05010930093109381581257f750895038106c0c0"
    }
}
