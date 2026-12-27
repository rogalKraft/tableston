package de.samuel.usbcd

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Экранная клавиатура для ПК. Рисует её планшет, поэтому она всегда на нём, а печатает туда,
 * где на ПК стоит курсор. Буквы уходят как готовые символы и не зависят от раскладки Windows;
 * сочетания с Ctrl, Alt и Win – как клавиши (bridge/src/keys.rs).
 */
class Keyboard(private val activity: Activity, private val onClose: () -> Unit) {
    val view = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL; visibility = View.GONE; isClickable = true }

    private val prefs = activity.getSharedPreferences("shell", Context.MODE_PRIVATE)
    private var russian = prefs.getBoolean("kb_ru", activity.resources.configuration.locales[0].language == "ru")
    private val phone = Fit.isPhone(activity)
    private var shift = false
    private var caps = false
    /** Ctrl (c), Alt (a), Win (w): действуют на одну следующую клавишу */
    private val held = sortedSetOf<Char>()
    private val shown = mutableListOf<Pair<TextView, KeyMap.Key>>()

    init {
        build()
    }

    fun restyle() = build()

    fun show(on: Boolean) {
        shift = false
        held.clear()
        refresh()
        view.visibility = if (on) View.VISIBLE else View.GONE
    }

    private fun build() {
        view.removeAllViews()
        shown.clear()
        view.setBackgroundColor(Look.back)
        if (phone) view.setPadding(dp(6), dp(4), dp(6), dp(4)) else view.setPadding(dp(16), dp(8), dp(16), dp(10))
        val gap = dp(if (phone) 2 else 3)
        for (keys in KeyMap.rows(russian)) {
            val row = LinearLayout(activity)
            for (k in keys) {
                val v = key(k)
                shown += v to k
                row.addView(v, LinearLayout.LayoutParams(0, -1, k.width).apply { setMargins(gap, gap, gap, gap) })
            }
            view.addView(row, LinearLayout.LayoutParams(-1, 0, 1f))
        }
        refresh()
    }

    /** Подписи и цвета по состоянию Shift, Caps и остальных. */
    private fun refresh() {
        for ((v, k) in shown) {
            v.text = k.label ?: k.text(shift, caps)
            val on = when (k.vk) {
                KeyMap.SHIFT -> shift
                KeyMap.CAPS -> caps
                KeyMap.CTRL -> 'c' in held
                KeyMap.ALT -> 'a' in held
                KeyMap.WIN -> 'w' in held
                else -> false
            }
            v.setTextColor(if (on) Look.back else Look.text)
            v.background = GradientDrawable().apply { setColor(if (on) Look.accent else Look.card); cornerRadius = dp(10).toFloat() }
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun key(k: KeyMap.Key) = TextView(activity).apply {
        typeface = Fonts.get(activity, 500)
        textSize = if (k.label == null) (if (phone) 16f else 20f) else if (phone) 11f else 15f
        gravity = Gravity.CENTER
        maxLines = 1
        // удержание повторяет клавишу, как на обычной клавиатуре
        val again = object : Runnable {
            override fun run() {
                press(k)
                postDelayed(this, 45)
            }
        }
        setOnTouchListener { _, e ->
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    alpha = 0.55f
                    press(k)
                    if (k.repeats) postDelayed(again, 420)
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    alpha = 1f
                    removeCallbacks(again)
                }
            }
            true
        }
    }

    private fun press(k: KeyMap.Key) {
        when (k.vk) {
            KeyMap.HIDE -> return onClose()
            KeyMap.LANG -> {
                russian = !russian
                prefs.edit().putBoolean("kb_ru", russian).apply()
                // не из обработчика касания самой клавиши
                view.post { build() }
                return
            }
            KeyMap.SHIFT -> shift = !shift
            KeyMap.CAPS -> caps = !caps
            KeyMap.CTRL -> hold('c')
            KeyMap.ALT -> hold('a')
            KeyMap.WIN -> if ('w' in held && held.size == 1) {
                // второе нажатие – сама клавиша: меню «Пуск»
                held.clear()
                Bridge.key("-", KeyMap.WIN, 0)
            } else hold('w')
            else -> {
                val mods = held.joinToString("") + if (shift) "s" else ""
                Bridge.key(mods.ifEmpty { "-" }, k.vk, if (held.isEmpty()) k.code(shift, caps) else 0)
                shift = false
                held.clear()
            }
        }
        refresh()
    }

    private fun hold(c: Char) {
        if (!held.remove(c)) held += c
    }

    private fun dp(v: Int) = (v * activity.resources.displayMetrics.density).toInt()

    companion object {
        private const val ROW = 54
        /** Высота вместе с отступами, dp; на телефоне меньше, см. Fit.keyboard */
        const val HEIGHT = ROW * 5 + 18
    }
}

/** Клавиши и их коды Windows. Без Android, чтобы проверять тестами. */
object KeyMap {
    const val SHIFT = 16
    const val CTRL = 17
    const val ALT = 18
    const val CAPS = 20
    const val WIN = 91
    // только у нас, на ПК не уходят
    const val LANG = -1
    const val HIDE = -2

    /** [low]/[up] – символы без Shift и с ним; [label] – подпись клавиши без символа */
    class Key(val vk: Int, val low: Char = '\u0000', val up: Char = '\u0000', val label: String? = null, val width: Float = 1f, val repeats: Boolean = true) {
        fun char(shift: Boolean, caps: Boolean): Char = if (shift != (caps && low.isLetter())) up else low
        fun text(shift: Boolean, caps: Boolean) = char(shift, caps).toString()
        fun code(shift: Boolean, caps: Boolean) = char(shift, caps).code
    }

    private val DIGITS = listOf(192) + (49..57) + listOf(48, 189, 187)
    private val TOP = "QWERTYUIOP".map { it.code } + listOf(219, 221, 220)
    private val MIDDLE = "ASDFGHJKL".map { it.code } + listOf(186, 222)
    private val BOTTOM = "ZXCVBNM".map { it.code } + listOf(188, 190, 191)

    private fun keys(vks: List<Int>, low: String, up: String) = vks.mapIndexed { i, vk -> Key(vk, low[i], up[i]) }
    private fun special(vk: Int, label: String, width: Float, repeats: Boolean = false) = Key(vk, label = label, width = width, repeats = repeats)

    fun rows(russian: Boolean): List<List<Key>> {
        val r = if (russian) listOf(
            "ё1234567890-=" to "Ё!\"№;%:?*()_+", "йцукенгшщзхъ\\" to "ЙЦУКЕНГШЩЗХЪ/", "фывапролджэ" to "ФЫВАПРОЛДЖЭ", "ячсмитьбю." to "ЯЧСМИТЬБЮ,",
        ) else listOf(
            "`1234567890-=" to "~!@#$%^&*()_+", "qwertyuiop[]\\" to "QWERTYUIOP{}|", "asdfghjkl;'" to "ASDFGHJKL:\"", "zxcvbnm,./" to "ZXCVBNM<>?",
        )
        return listOf(
            listOf(special(27, "Esc", 1.2f)) + keys(DIGITS, r[0].first, r[0].second) + special(8, "⌫", 1.8f, true),
            listOf(special(9, "Tab", 1.6f, true)) + keys(TOP, r[1].first, r[1].second) + special(46, "Del", 1.4f, true),
            listOf(special(CAPS, "Caps", 1.9f)) + keys(MIDDLE, r[2].first, r[2].second) + special(13, "Enter", 3.1f, true),
            listOf(special(SHIFT, "Shift", 2.4f)) + keys(BOTTOM, r[3].first, r[3].second) + listOf(special(38, "↑", 1.3f, true), special(SHIFT, "Shift", 2.3f)),
            listOf(
                special(CTRL, "Ctrl", 1.5f), special(WIN, "Win", 1.3f), special(ALT, "Alt", 1.3f), special(LANG, if (russian) "РУ" else "EN", 1.3f),
                special(32, " ", 6f, true).let { Key(32, ' ', ' ', width = 6f) },
                special(37, "←", 1.2f, true), special(40, "↓", 1.2f, true), special(39, "→", 1.2f, true), special(HIDE, "▼", 1f),
            ),
        )
    }
}
