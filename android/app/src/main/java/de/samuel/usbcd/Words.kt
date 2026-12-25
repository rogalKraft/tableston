package de.samuel.usbcd

import android.content.Context
import android.content.SharedPreferences
import android.content.res.Configuration
import java.util.Locale

/**
 * Язык приложения: русский или английский. Его выбирают на ПК, один на всё. До первого
 * подключения – язык планшета.
 */
object Words {
    /** Новый язык; вызывается не в UI-потоке */
    @Volatile var onChange: (() -> Unit)? = null
    @Volatile private var prefs: SharedPreferences? = null

    /** Чем дополнить настройки Activity; null – ничего не выбрано */
    fun config(context: Context): Configuration? {
        val p = context.getSharedPreferences("look", Context.MODE_PRIVATE)
        prefs = p
        val lang = p.getString("lang", null) ?: return null
        return Configuration().apply {
            fontScale = 0f // иначе заменит размер шрифта, выбранный в Android
            setLocale(Locale(lang))
        }
    }

    fun take(lang: String) {
        val p = prefs ?: return
        if (!known(lang) || lang == p.getString("lang", null)) return
        p.edit().putString("lang", lang).apply()
        onChange?.invoke()
    }

    fun known(lang: String) = lang == "ru" || lang == "en"
}
