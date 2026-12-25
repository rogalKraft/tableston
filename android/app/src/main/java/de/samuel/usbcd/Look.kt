package de.samuel.usbcd

import android.content.Context
import android.content.SharedPreferences
import android.graphics.Color

/**
 * Цвета всего, что приложение рисует само: меню, список приложений, диктовка, ожидание.
 * Тему выбирают на ПК, она общая с панелью и окном (panel/themes.json).
 */
object Look {
    private const val HEARTH = "hearth 1d120d 312119 f8ebdd c9ab93 f0a060"

    var back = 0; private set
    var card = 0; private set
    var text = 0; private set
    var soft = 0; private set
    var accent = 0; private set
    val line get() = Color.argb(46, Color.red(text), Color.green(text), Color.blue(text))
    val drawer get() = Color.argb(244, Color.red(back), Color.green(back), Color.blue(back))
    val chosen get() = Color.argb(38, Color.red(accent), Color.green(accent), Color.blue(accent))

    /** Новая тема; вызывается не в UI-потоке */
    @Volatile var onChange: (() -> Unit)? = null
    private var prefs: SharedPreferences? = null
    private var now = ""

    init {
        apply(HEARTH)
    }

    fun load(context: Context) {
        val p = context.applicationContext.getSharedPreferences("look", Context.MODE_PRIVATE)
        prefs = p
        p.getString("theme", null)?.let { apply(it) }
    }

    /** id и пять цветов через пробел, как их присылает ПК */
    fun take(theme: String) {
        if (theme == now || !apply(theme)) return
        prefs?.edit()?.putString("theme", theme)?.apply()
        onChange?.invoke()
    }

    private fun apply(theme: String): Boolean {
        val c = parse(theme) ?: return false
        now = theme
        back = c[0]; card = c[1]; text = c[2]; soft = c[3]; accent = c[4]
        return true
    }

    fun parse(theme: String): List<Int>? {
        val c = theme.split(' ').drop(1).map { if (it.length == 6) it.toIntOrNull(16) else null }
        return if (c.size == 5 && c.all { it != null }) c.map { it!! or (0xFF shl 24) } else null
    }
}
