package de.samuel.usbcd

import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import java.nio.ByteBuffer
import kotlin.math.atan
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.tan

/**
 * Schickt Touch, S Pen, Maus und Tastatur an den PC (Format: host/src/input.rs).
 * Gesendet wird in einem eigenen Thread – nie im UI-Thread.
 */
class InputForwarder(private val send: (Int, ByteArray) -> Boolean) {
    @Volatile var enabled = true
        set(on) {
            field = on
            if (!on) release()
        }
    private val queue = InputQueue(2048)

    /** Last message about fingers or a pen that still touch: a resting one sends no events of its own. */
    @Volatile private var restingTouch: ByteArray? = null
    @Volatile private var restingPen: ByteArray? = null

    init {
        Thread({
            while (true) {
                val b = queue.take(ALIVE_MS)
                if (b != null) send(Proto.T_INPUT, b)
                // nothing new: tell the PC that they are still there, or it lets go (host/src/input.rs)
                else for (still in listOfNotNull(restingTouch, restingPen)) send(Proto.T_INPUT, still)
            }
        }, "input-out").apply { isDaemon = true }.start()
    }

    /** [droppable]: reine Bewegung, darf bei Überlast entfallen (Drücken/Loslassen nie). */
    private fun post(b: ByteArray, droppable: Boolean) = queue.put(b, droppable)

    /** true = Ereignis wurde an den PC weitergegeben. */
    fun handle(ev: MotionEvent, w: Int, h: Int): Boolean {
        if (!enabled || w <= 0 || h <= 0) return false
        if (isMouse(ev)) {
            mouse(ev, w, h)
            return true
        }
        val stylus = (0 until ev.pointerCount).firstOrNull {
            val t = ev.getToolType(it)
            t == MotionEvent.TOOL_TYPE_STYLUS || t == MotionEvent.TOOL_TYPE_ERASER
        }
        if (stylus != null) {
            pen(ev, stylus, w, h)
            return true
        }
        val fingers = (0 until ev.pointerCount).any { ev.getToolType(it) == MotionEvent.TOOL_TYPE_FINGER }
        if (fingers && ev.actionMasked !in HOVER) {
            touch(ev, w, h)
            return true
        }
        return false
    }

    // --- Maus (am Tablet angeschlossen) ---

    private var lastButtons = 0
    private var lastMouseX = 0f
    private var lastMouseY = 0f

    private fun mouse(ev: MotionEvent, w: Int, h: Int) {
        val action = ev.actionMasked
        if (action == MotionEvent.ACTION_HOVER_EXIT) return // kommt auch vor jedem Klick
        val pressed = action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_MOVE
        val buttons = when {
            action == MotionEvent.ACTION_CANCEL -> 0
            // Tippen auf einem Touchpad: gedrückt, aber ohne Taste
            pressed && ev.buttonState == 0 -> 1
            else -> buttons(ev.buttonState)
        }
        val scroll = action == MotionEvent.ACTION_SCROLL
        val moving = action == MotionEvent.ACTION_MOVE || action == MotionEvent.ACTION_HOVER_MOVE
        val droppable = moving && buttons == lastButtons
        lastButtons = buttons
        lastMouseX = ev.x / w
        lastMouseY = ev.y / h
        post(mouseBytes(buttons, ev.x, ev.y,
            if (scroll) ev.getAxisValue(MotionEvent.AXIS_VSCROLL) else 0f,
            if (scroll) ev.getAxisValue(MotionEvent.AXIS_HSCROLL) else 0f, w, h), droppable)
    }

    // --- Tastatur (am Tablet angeschlossen) ---

    /** Am PC gedrückte Tasten; Loslassen geht immer an den PC, auch wenn inzwischen ein Menü offen ist */
    private val keys = sortedSetOf<Int>()

    /** true = der PC hat die Taste bekommen. [allowed]: neue Tastendrücke gehören gerade dem PC. */
    fun key(ev: KeyEvent, allowed: Boolean): Boolean {
        val vk = HardKeys.vk(ev.keyCode) ?: return false
        if (ev.action == KeyEvent.ACTION_UP) {
            if (!keys.remove(vk)) return false
            post(keyBytes(vk, false), false)
            return true
        }
        if (ev.action != KeyEvent.ACTION_DOWN || !allowed || !enabled) return false
        keys += vk
        post(keyBytes(vk, true), false)
        return true
    }

    /** Fenster verliert den Fokus: das Loslassen käme nicht mehr an. */
    fun releaseKeys() {
        keys.forEach { post(keyBytes(it, false), false) }
        keys.clear()
    }

    /**
     * The PC is not going to hear how this ends (picture gone, input switched off, app left):
     * nothing may stay pressed there. UI thread only.
     */
    fun release() {
        releaseKeys()
        restingTouch?.let { restingTouch = null; post(canceled(it), false) }
        if (lastPenFlags > 0) {
            restingPen = null
            penContact = false
            lastPenFlags = 0
            post(penBytes(0, lastPenX, lastPenY, 0f, 0f, 0f, 1, 1), false)
        }
        if (lastButtons != 0) {
            lastButtons = 0
            post(mouseBytes(0, lastMouseX, lastMouseY, 0f, 0f, 1, 1), false)
        }
    }

    // --- Stift ---

    private var lastPenX = 0f
    private var lastPenY = 0f

    /** Stift liegt gerade auf (für Tastendrücke, die ohne Bewegung kommen). */
    private var penContact = false

    private fun pen(ev: MotionEvent, i: Int, w: Int, h: Int) {
        val (inRange, contact) = when (ev.actionMasked) {
            MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE -> true to false
            MotionEvent.ACTION_HOVER_EXIT -> false to false
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_POINTER_DOWN -> true to true
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> true to false
            MotionEvent.ACTION_CANCEL -> false to false
            // Seitentaste gedrückt/losgelassen: sofort melden, nicht erst bei der nächsten Bewegung
            MotionEvent.ACTION_BUTTON_PRESS, MotionEvent.ACTION_BUTTON_RELEASE -> true to penContact
            else -> return
        }
        penContact = contact
        val moving = ev.actionMasked == MotionEvent.ACTION_MOVE || ev.actionMasked == MotionEvent.ACTION_HOVER_MOVE
        var flags = 0
        if (inRange) flags = flags or 1
        if (contact) flags = flags or 2
        if (ev.buttonState and SIDE_BUTTONS != 0) flags = flags or 4
        if (ev.getToolType(i) == MotionEvent.TOOL_TYPE_ERASER) flags = flags or 8
        // Nur eine Bewegung ohne Zustandswechsel (Kontakt, Taste, Radierer) darf bei Überlast entfallen
        val droppable = moving && flags == lastPenFlags
        lastPenFlags = flags
        // Zwischenwerte (der Stift tastet schneller ab, als Ereignisse kommen) für glatte Linien
        if (contact && ev.actionMasked == MotionEvent.ACTION_MOVE) {
            for (k in 0 until ev.historySize) {
                post(penBytes(flags, ev.getHistoricalX(i, k), ev.getHistoricalY(i, k),
                    ev.getHistoricalPressure(i, k),
                    ev.getHistoricalAxisValue(MotionEvent.AXIS_TILT, i, k),
                    ev.getHistoricalAxisValue(MotionEvent.AXIS_ORIENTATION, i, k), w, h), true)
            }
        }
        val pressure = if (contact) ev.getPressure(i) else 0f
        lastPenX = ev.getX(i) / w
        lastPenY = ev.getY(i) / h
        val b = penBytes(flags, ev.getX(i), ev.getY(i), pressure,
            ev.getAxisValue(MotionEvent.AXIS_TILT, i), ev.getAxisValue(MotionEvent.AXIS_ORIENTATION, i), w, h)
        restingPen = if (contact) b else null
        restingTouch = null // the PC drops the palm when the pen comes
        post(b, droppable)
    }

    /** Zuletzt gemeldeter Stiftzustand (Flags) */
    private var lastPenFlags = -1

    // --- Finger ---

    private fun touch(ev: MotionEvent, w: Int, h: Int) {
        val action = ev.actionMasked
        val lifted = if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_POINTER_UP) ev.actionIndex else -1
        val canceled = action == MotionEvent.ACTION_CANCEL
        val ids = (0 until ev.pointerCount).filter {
            ev.getToolType(it) == MotionEvent.TOOL_TYPE_FINGER && ev.getPointerId(it) < MAX_TOUCH
        }
        val b = ByteBuffer.allocate(2 + ids.size * 6)
        b.put(2)
        b.put(ids.size.toByte())
        for (i in ids) {
            var f = 0
            if (!canceled && i != lifted) f = f or 1
            if (canceled) f = f or 2
            b.put(ev.getPointerId(i).toByte())
            b.put(f.toByte())
            b.putShort(norm(ev.getX(i), w).toShort())
            b.putShort(norm(ev.getY(i), h).toShort())
        }
        restingTouch = b.array().takeIf { !canceled && ids.any { i -> i != lifted } }
        // reine Bewegung der Finger darf bei Überlast entfallen, Aufsetzen/Abheben nie
        post(b.array(), action == MotionEvent.ACTION_MOVE)
    }

    /** Ein Finger ohne Hand, für die Messung (Latency); Lage 0…1 */
    fun tap(x: Float, y: Float, down: Boolean) {
        if (!enabled) return
        post(ByteBuffer.allocate(8).put(2).put(1).put(0).put(if (down) 1 else 0)
            .putShort(norm(x, 1).toShort()).putShort(norm(y, 1).toShort()).array(), false)
    }

    companion object {
        private const val MAX_TOUCH = 10
        /** The PC waits 1.5 s for a sign of life (SILENCE in host/src/input.rs) */
        private const val ALIVE_MS = 100L

        /** The same fingers at the same places, but gone without a tap */
        fun canceled(touch: ByteArray): ByteArray = touch.clone().also { b -> for (i in 0 until b[1]) b[2 + i * 6 + 1] = 2 }

        /** Maus oder Touchpad, nicht der Bildschirm und kein Stift */
        fun isMouse(ev: MotionEvent): Boolean {
            val t = ev.getToolType(0)
            return ev.isFromSource(InputDevice.SOURCE_MOUSE) && t != MotionEvent.TOOL_TYPE_STYLUS && t != MotionEvent.TOOL_TYPE_ERASER
        }

        /** Android-Tasten → 1 links, 2 rechts, 4 Mitte, 8 zurück, 16 vor */
        fun buttons(state: Int): Int {
            var b = 0
            if (state and MotionEvent.BUTTON_PRIMARY != 0) b = b or 1
            if (state and MotionEvent.BUTTON_SECONDARY != 0) b = b or 2
            if (state and MotionEvent.BUTTON_TERTIARY != 0) b = b or 4
            if (state and MotionEvent.BUTTON_BACK != 0) b = b or 8
            if (state and MotionEvent.BUTTON_FORWARD != 0) b = b or 16
            return b
        }

        /** Maus-Nachricht (Format: host/src/input.rs); [wheel]: Rasten des Rads */
        fun mouseBytes(buttons: Int, x: Float, y: Float, wheel: Float, tilt: Float, w: Int, h: Int): ByteArray =
            ByteBuffer.allocate(10).apply {
                put(3)
                put(buttons.toByte())
                putShort(norm(x, w).toShort())
                putShort(norm(y, h).toShort())
                putShort((wheel.coerceIn(-20f, 20f) * 120f).toInt().toShort())
                putShort((tilt.coerceIn(-20f, 20f) * 120f).toInt().toShort())
            }.array()

        fun keyBytes(vk: Int, down: Boolean) = byteArrayOf(4, if (down) 1 else 0, vk.toByte())

        /** Position 0 … Größe → 0 … 65535 */
        fun norm(v: Float, size: Int): Int = ((v / size.coerceAtLeast(1)) * 65535f).toInt().coerceIn(0, 65535)

        /**
         * Android: Neigung (Bogenmaß, 0 = senkrecht) + Richtung → Windows: Neigung nach
         * rechts (X) bzw. unten (Y) in Grad.
         */
        fun tiltXY(tilt: Float, orient: Float): Pair<Int, Int> {
            val t = tilt.coerceIn(0f, 1.5f)
            val tx = Math.toDegrees(atan(tan(t) * sin(orient)).toDouble()).toInt().coerceIn(-90, 90)
            val ty = Math.toDegrees(atan(-tan(t) * cos(orient)).toDouble()).toInt().coerceIn(-90, 90)
            return tx to ty
        }

        /** Stift-Nachricht (Format: host/src/input.rs) */
        fun penBytes(flags: Int, x: Float, y: Float, pressure: Float, tilt: Float, orient: Float, w: Int, h: Int): ByteArray {
            val (tx, ty) = tiltXY(tilt, orient)
            return ByteBuffer.allocate(10).apply {
                put(1)
                put(flags.toByte())
                putShort(norm(x, w).toShort())
                putShort(norm(y, h).toShort())
                putShort((pressure.coerceIn(0f, 1f) * 1024f).toInt().toShort())
                put(tx.toByte())
                put(ty.toByte())
            }.array()
        }

        /**
         * Seitentaste(n) des Stifts. Der S Pen meldet BUTTON_STYLUS_PRIMARY; andere Stifte
         * (USI, Wacom, Lenovo …) melden je nach Gerät BUTTON_SECONDARY, BUTTON_TERTIARY oder
         * die zweite Taste als BUTTON_STYLUS_SECONDARY. Alle wirken wie die Seitentaste.
         */
        const val SIDE_BUTTONS = MotionEvent.BUTTON_STYLUS_PRIMARY or
            MotionEvent.BUTTON_STYLUS_SECONDARY or MotionEvent.BUTTON_SECONDARY or
            MotionEvent.BUTTON_TERTIARY

        private val HOVER = setOf(
            MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE, MotionEvent.ACTION_HOVER_EXIT
        )
    }
}
