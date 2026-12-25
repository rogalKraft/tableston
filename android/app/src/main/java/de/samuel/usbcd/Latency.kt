package de.samuel.usbcd

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.view.MotionEvent
import android.view.PixelCopy
import android.view.Surface

/**
 * Полный круг: касание на планшете → ПК → картинка на планшете изменилась.
 * tools/latency.ps1 показывает на мониторе планшета окно, которое от касания меняет чёрный цвет
 * на белый и обратно; здесь после касания точка картинки читается снова и снова, пока цвет не
 * сменится. Само чтение и вывод на матрицу добавляют к настоящей задержке несколько миллисекунд.
 * Включается отдельно: adb shell setprop log.tag.TablestonLatency DEBUG
 */
object Latency {
    private const val TAG = "TablestonLatency"
    private const val GIVE_UP_MS = 350
    private val handler by lazy { Handler(HandlerThread("latency").apply { start() }.looper) }
    private val spot = Rect(1200, 900, 1202, 902)
    private var turn = 0

    fun touched(ev: MotionEvent, surface: Surface) {
        if (ev.actionMasked != MotionEvent.ACTION_DOWN || !Log.isLoggable(TAG, Log.DEBUG)) return
        val at = ev.eventTime * 1_000_000
        handler.post { look(surface, at, ++turn, null, 0) }
    }

    private fun look(surface: Surface, at: Long, my: Int, before: Int?, reads: Int) {
        if (my != turn || !surface.isValid) return
        val bm = Bitmap.createBitmap(2, 2, Bitmap.Config.ARGB_8888)
        PixelCopy.request(surface, spot, bm, { result ->
            val ms = (System.nanoTime() - at) / 1e6
            val now = if (result == PixelCopy.SUCCESS) Color.green(bm.getPixel(0, 0)) else null
            when {
                now != null && before != null && Math.abs(now - before) > 100 ->
                    Log.d(TAG, "ms=%.1f reads=%d".format(java.util.Locale.US, ms, reads + 1))
                ms > GIVE_UP_MS -> Log.d(TAG, "no change, value $now")
                else -> look(surface, at, my, before ?: now, reads + 1)
            }
        }, handler)
    }
}