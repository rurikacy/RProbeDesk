package dev.rprobedesk

import java.io.DataInputStream
import java.io.File
import java.util.zip.ZipFile
import java.util.zip.ZipException

internal data class ApkDetails(val packageName: String, val versionCode: Long, val versionName: String?)

internal fun readApk(file: File): ApkDetails = try {
    ZipFile(file).use { apk ->
        val manifest = apk.getEntry("AndroidManifest.xml") ?: error("文件中缺少 AndroidManifest.xml")
        require(manifest.size in 8..(8L * 1024 * 1024)) { "APK 清单大小无效" }
        val bytes = ByteArray(manifest.size.toInt())
        DataInputStream(apk.getInputStream(manifest)).use { it.readFully(bytes) }
        readManifest(bytes)
    }
} catch (e: ZipException) {
    throw IllegalArgumentException("文件不是有效的 APK，或下载未完成", e)
}

internal fun readManifest(bytes: ByteArray): ApkDetails = NativeWorkspace.manifest(bytes)
