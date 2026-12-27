package de.samuel.usbcd

import android.content.Context
import android.os.Handler
import android.view.Display
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Экран ожидания Tableston поверх картинки ПК: знак, состояние, подсказка.
 *
 * [onShow] / [onHide]: Activity прячет или показывает картинку (касания, стоп-кадр).
 */
class LoadingScreen(
    private val context: Context,
    private val mode: Display.Mode,
    @Suppress("UNUSED_PARAMETER") ui: Handler,
    private val onShow: () -> Unit,
    private val onHide: () -> Unit,
) {
    private lateinit var status: TextView
    private lateinit var detail: TextView

    val view: FrameLayout = build()

    private fun dp(v: Int) = (v * context.resources.displayMetrics.density).toInt()

    private fun text(size: Float, color: Int) = TextView(context).apply {
        typeface = Fonts.get(context, 500)
        textSize = size
        setTextColor(color)
        gravity = Gravity.CENTER
    }

    private fun build(): FrameLayout {
        val box = FrameLayout(context)
        box.setBackgroundColor(Look.back)
        val column = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
        }
        val logo = ImageView(context).apply { setImageResource(R.drawable.ic_launcher_foreground) }
        column.addView(logo, LinearLayout.LayoutParams(dp(180), dp(180)))
        status = text(26f, Look.text)
        column.addView(status, LinearLayout.LayoutParams(-2, -2))
        detail = text(15f, Look.soft)
        column.addView(detail, LinearLayout.LayoutParams(-2, -2).apply { topMargin = dp(12) })
        box.addView(column, FrameLayout.LayoutParams(-2, -2, Gravity.CENTER))
        val (w, h) = DisplayInfo.landscapeSize(mode)
        val about = text(12f, Look.soft).apply {
            text = "${context.getString(R.string.app_name)} · " +
                context.getString(R.string.display_info, w, h, "%.0f".format(mode.refreshRate))
        }
        box.addView(about, FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply { bottomMargin = dp(24) })
        // the picture of the PC, and with it this screen, can be small: a phone, or next to the panel
        box.addOnLayoutChangeListener { _, _, t, _, b, _, ot, _, ob ->
            if (b - t != ob - ot) box.post {
                val high = ((b - t) / context.resources.displayMetrics.density).toInt()
                val side = dp(Fit.logo(high))
                logo.layoutParams = LinearLayout.LayoutParams(side, side)
                about.visibility = if (high < 320) View.GONE else View.VISIBLE
            }
        }
        return box
    }

    private fun show(title: String, text: String) {
        onShow()
        view.animate().cancel()
        view.alpha = 1f
        view.visibility = View.VISIBLE
        status.text = title
        detail.text = text
    }

    /** Первый кадр пришёл. */
    fun hide() {
        onHide()
        view.animate().alpha(0f).setDuration(250).withEndAction { view.visibility = View.GONE }.start()
    }

    fun showWaiting() = show(context.getString(R.string.waiting), context.getString(R.string.waiting_detail))

    fun showBlocked() = show(context.getString(R.string.port_busy), context.getString(R.string.port_busy_detail))

    fun showUnsupported() = show(context.getString(R.string.unsupported), context.getString(R.string.unsupported_detail))

    fun showConnecting(info: String) = show(context.getString(R.string.connected), context.getString(R.string.starting, info))
}
