package dev.rprobedesk

import android.app.Dialog
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.StateListDrawable
import android.view.*
import android.view.MotionEvent.*
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.activity.ComponentActivity
import kotlin.math.abs
import kotlin.math.roundToInt

internal class KeyboardWindow(
    private val activity: ComponentActivity,
    session: AndroidSession,
    private val onClose: () -> Unit,
) {
    private val dialog = Dialog(activity, android.R.style.Theme_Material_NoActionBar)
    private val connection = KeyboardConnection(activity, session)
    private val originalOrientation = activity.requestedOrientation
    private val density = activity.resources.displayMetrics.density
    private val keys = linkedSetOf<Int>()
    private val buttons = mutableSetOf<Int>()
    private var online = false
    private var closed = false
    private val english = UiLanguage.english
    private val root = object : LinearLayout(activity) {
        override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
            super.onWindowFocusChanged(hasWindowFocus)
            if (!hasWindowFocus && online) {
                if (keys.isNotEmpty()) { keys.clear(); send(1, ByteArray(8)) }
                if (buttons.isNotEmpty()) { buttons.clear(); mouse() }
            }
        }
    }

    fun show() {
        activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        root.setBackgroundColor(0xff111218.toInt())
        val inset = dp(6)
        root.setOnApplyWindowInsetsListener { view, insets ->
            val edge = insets.getInsets(WindowInsets.Type.displayCutout())
            view.setPadding(inset + edge.left, inset + edge.top, inset + edge.right, inset + edge.bottom)
            insets
        }
        val keyboard = root.group(70f, true)
        val right = root.group(30f, true)
        keyboardRows(keyboard)
        val pad = TextView(activity).apply {
            gravity = Gravity.CENTER
            setTextColor(0xffaea9c9.toInt())
            textSize = 14f
            background = shape(0xff20212b.toInt())
            text = if (english) "Connecting…" else "正在连接…"
            setOnTouchListener(Pad())
        }
        right.addView(pad, params(5f, true))
        val row = right.group(1f, false)
        row.key(if (english) "Left" else "左键", 1f) { mouseButton(1, it) }
        row.key(if (english) "Right" else "右键", 1f) { mouseButton(2, it) }
        dialog.setContentView(root)
        dialog.setOnDismissListener { close() }
        dialog.window!!.apply {
            androidx.core.view.WindowCompat.setDecorFitsSystemWindows(this, false)
            addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            insetsController?.apply {
                systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(WindowInsets.Type.systemBars())
            }
        }
        dialog.show()
        connection.start({
            online = true
            pad.text = ""
        }, { reason ->
            fail((if (english) "Virtual keyboard unavailable" else "虚拟键盘连接中断") + "\n" + reason)
        })
    }

    fun close() {
        if (closed) return
        closed = true
        online = false
        connection.close()
        dialog.dismiss()
        activity.requestedOrientation = originalOrientation
        onClose()
    }

    private fun fail(message: String) {
        if (closed) return
        Toast.makeText(activity, message, Toast.LENGTH_LONG).show()
        close()
    }

    private fun dp(n: Int) = (density * n).roundToInt()
    private fun shape(color: Int) = GradientDrawable().apply {
        cornerRadius = dp(6).toFloat()
        setColor(color)
    }

    private fun params(weight: Float, vertical: Boolean) =
        LinearLayout.LayoutParams(if (vertical) -1 else 0, if (vertical) 0 else -1, weight).apply {
            val gap = dp(2)
            setMargins(gap, gap, gap, gap)
        }

    private fun LinearLayout.group(size: Float, column: Boolean) = LinearLayout(activity).also {
        it.orientation = if (column) LinearLayout.VERTICAL else LinearLayout.HORIZONTAL
        it.isMotionEventSplittingEnabled = true
        addView(it, LinearLayout.LayoutParams(if (column) 0 else -1, if (column) -1 else 0, size))
    }

    private fun LinearLayout.key(label: String, size: Float, change: (Boolean) -> Unit) {
        val view = TextView(activity).apply {
            text = label
            gravity = Gravity.CENTER
            maxLines = 1
            setAutoSizeTextTypeUniformWithConfiguration(7, 16, 1, android.util.TypedValue.COMPLEX_UNIT_DIP)
            setPadding(dp(2), 0, dp(2), 0)
            setTextColor(Color.WHITE)
            background = StateListDrawable().apply {
                addState(intArrayOf(android.R.attr.state_pressed), shape(0xff795ad4.toInt()))
                addState(intArrayOf(), shape(if (label.length == 1) 0xff383944.toInt() else 0xff292b36.toInt()))
            }
            setOnTouchListener { v, e ->
                when (e.actionMasked) {
                    ACTION_DOWN -> if (online || label == "×") {
                        v.isPressed = true
                        change(true)
                    }
                    ACTION_UP, ACTION_CANCEL -> if (v.isPressed) {
                        v.isPressed = false
                        change(false)
                    }
                }
                true
            }
        }
        addView(view, params(size, false))
    }

    private fun keyboardRows(parent: LinearLayout) {
        fun row() = parent.group(1f, false)
        fun LinearLayout.hid(label: String, code: Int, size: Float = 1f) =
            key(label, size) { down ->
                if (down) keys.add(code) else keys.remove(code)
                val report = ByteArray(8)
                var next = 2
                for (usage in keys) {
                    if (usage in 224..231) report[0] = (report[0].toInt() or (1 shl (usage - 224))).toByte()
                    else if (next < 8) report[next++] = usage.toByte()
                }
                send(1, report)
            }
        fun LinearLayout.letters(chars: String) = chars.forEach { hid(it.toString(), 4 + (it - 'A')) }
        with(row()) {
            hid("Esc", 41)
            for (i in 1..12) hid("F$i", 57 + i)
            hid("Del", 76)
            key("×", 1f) { if (it) close() }
        }
        with(row()) {
            hid("`~", 53)
            listOf("1!", "2@", "3#", "4$", "5%", "6^", "7&", "8*", "9(", "0)", "-_", "=+")
                .forEachIndexed { i, name -> hid(name, if (i < 10) 30 + i else 35 + i) }
            hid("⌫", 42, 2f)
        }
        with(row()) {
            hid("Tab", 43, 1.5f)
            letters("QWERTYUIOP")
            hid("[{", 47); hid("]}", 48); hid("\\|", 49, 1.5f)
        }
        with(row()) {
            hid("Caps", 57, 1.8f)
            letters("ASDFGHJKL")
            hid(";:", 51); hid("'\"", 52); hid("Enter", 40, 2.2f)
        }
        with(row()) {
            hid("Shift", 225, 2f)
            letters("ZXCVBNM")
            hid(",<", 54); hid(".>", 55); hid("/?", 56)
            hid("↑", 82); hid("PgUp", 75, 2f)
        }
        with(row()) {
            hid("Ctrl", 224, 1.5f); hid("Win", 227, 1.5f); hid("Alt", 226, 1.5f)
            hid(if (english) "Space" else "空格", 44, 5.5f)
            hid("←", 80); hid("↓", 81); hid("→", 79); hid("PgDn", 78, 2f)
        }
    }

    private fun send(id: Int, data: ByteArray) {
        if (online && !connection.send(id, data))
            fail(if (english) "Input queue full" else "输入通道拥堵，请重新打开虚拟键盘")
    }

    private fun mouseButton(bit: Int, down: Boolean) {
        if (down) buttons.add(bit) else buttons.remove(bit)
        mouse()
    }

    private fun mouse(dx: Int = 0, dy: Int = 0, wheel: Int = 0) {
        var x = dx
        var y = dy
        do {
            val mx = x.coerceIn(-127, 127)
            val my = y.coerceIn(-127, 127)
            send(2, byteArrayOf(buttons.sum().toByte(), mx.toByte(), my.toByte(), wheel.coerceIn(-127,127).toByte()))
            x -= mx
            y -= my
        } while (x != 0 || y != 0)
    }

    private inner class Pad : View.OnTouchListener {
        private var x = 0f
        private var y = 0f
        private var startX = 0f
        private var startY = 0f
        private var fingers = 0
        private var moved = false
        private val slop = dp(2)

        override fun onTouch(v: View, e: MotionEvent): Boolean {
            if (!online) return true
            val two = e.pointerCount == 2
            val px = if (two) (e.x + e.getX(1)) / 2 else e.x
            val py = if (two) (e.y + e.getY(1)) / 2 else e.y
            when (e.actionMasked) {
                ACTION_DOWN, ACTION_POINTER_DOWN -> {
                    if (e.actionMasked == ACTION_DOWN) {
                        v.requestUnbufferedDispatch(e)
                        fingers = 0
                        moved = false
                    }
                    fingers = maxOf(fingers, e.pointerCount)
                    x = px; y = py; startX = px; startY = py
                }
                ACTION_MOVE -> {
                    if (e.pointerCount != fingers || fingers > 2) return true
                    if (abs(px - startX) > slop || abs(py - startY) > slop) moved = true
                    if (!moved) return true
                    if (two) {
                        val step = dp(18)
                        val ticks = ((y - py) / step).toInt()
                        if (ticks != 0) { mouse(wheel = ticks); y -= ticks * step }
                    } else {
                        val gain = 2f / density
                        val dx = ((px - x) * gain).roundToInt()
                        val dy = ((py - y) * gain).roundToInt()
                        if (dx != 0 || dy != 0) mouse(dx, dy)
                        x += dx / gain; y += dy / gain
                    }
                }
                ACTION_UP -> if (!moved && fingers in 1..2 && buttons.isEmpty() && e.eventTime - e.downTime < 300) {
                    mouseButton(fingers, true)
                    mouseButton(fingers, false)
                }
            }
            return true
        }
    }
}
