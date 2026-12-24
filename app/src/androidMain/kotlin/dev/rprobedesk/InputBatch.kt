package dev.rprobedesk

import java.nio.ByteBuffer

/** One ADB write can carry multiple complete scrcpy input messages. */
internal class InputBatch {
    private val buffer = ByteBuffer.allocate(4096)
    private var motion = -1
    val size get() = buffer.position()
    val bytes: ByteArray get() = buffer.array()

    fun clear() {
        buffer.clear()
        motion = -1
    }

    fun append(id: Int, report: ByteArray) {
        val moving = id == 2 && report[3].toInt() == 0 &&
            (report[1].toInt() != 0 || report[2].toInt() != 0)
        // Relative deltas must be added, never replaced. Buttons, keys and wheel are barriers.
        if (moving && motion >= 0 && bytes[motion] == report[0]) {
            val x = bytes[motion + 1] + report[1]
            val y = bytes[motion + 2] + report[2]
            if (x in -127..127 && y in -127..127) {
                bytes[motion + 1] = x.toByte()
                bytes[motion + 2] = y.toByte()
                return
            }
        }
        buffer.put(13).putShort(id.toShort()).putShort(report.size.toShort())
        motion = if (moving) size else -1
        buffer.put(report)
    }
}
