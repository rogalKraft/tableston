package de.samuel.usbcd

import android.view.KeyEvent

/**
 * Клавиатура, подключённая к планшету: клавиши Android → коды клавиш Windows. Уходят сами нажатия,
 * а символ выбирает раскладка Windows, как у клавиатуры, подключённой к ПК.
 */
object HardKeys {
    private val special = mapOf(
        KeyEvent.KEYCODE_ENTER to 13, KeyEvent.KEYCODE_NUMPAD_ENTER to 13, KeyEvent.KEYCODE_ESCAPE to 27,
        KeyEvent.KEYCODE_DEL to 8, KeyEvent.KEYCODE_FORWARD_DEL to 46, KeyEvent.KEYCODE_TAB to 9, KeyEvent.KEYCODE_SPACE to 32,
        KeyEvent.KEYCODE_DPAD_LEFT to 37, KeyEvent.KEYCODE_DPAD_UP to 38, KeyEvent.KEYCODE_DPAD_RIGHT to 39, KeyEvent.KEYCODE_DPAD_DOWN to 40,
        KeyEvent.KEYCODE_PAGE_UP to 33, KeyEvent.KEYCODE_PAGE_DOWN to 34, KeyEvent.KEYCODE_MOVE_END to 35, KeyEvent.KEYCODE_MOVE_HOME to 36, KeyEvent.KEYCODE_INSERT to 45,
        KeyEvent.KEYCODE_SHIFT_LEFT to 160, KeyEvent.KEYCODE_SHIFT_RIGHT to 161, KeyEvent.KEYCODE_CTRL_LEFT to 162, KeyEvent.KEYCODE_CTRL_RIGHT to 163,
        KeyEvent.KEYCODE_ALT_LEFT to 164, KeyEvent.KEYCODE_ALT_RIGHT to 165, KeyEvent.KEYCODE_META_LEFT to 91, KeyEvent.KEYCODE_META_RIGHT to 92, KeyEvent.KEYCODE_MENU to 93,
        KeyEvent.KEYCODE_CAPS_LOCK to 20, KeyEvent.KEYCODE_NUM_LOCK to 144, KeyEvent.KEYCODE_SCROLL_LOCK to 145, KeyEvent.KEYCODE_BREAK to 19, KeyEvent.KEYCODE_SYSRQ to 44,
        KeyEvent.KEYCODE_NUMPAD_MULTIPLY to 106, KeyEvent.KEYCODE_NUMPAD_ADD to 107, KeyEvent.KEYCODE_NUMPAD_SUBTRACT to 109, KeyEvent.KEYCODE_NUMPAD_DOT to 110, KeyEvent.KEYCODE_NUMPAD_DIVIDE to 111,
        KeyEvent.KEYCODE_SEMICOLON to 186, KeyEvent.KEYCODE_EQUALS to 187, KeyEvent.KEYCODE_COMMA to 188, KeyEvent.KEYCODE_MINUS to 189, KeyEvent.KEYCODE_PERIOD to 190,
        KeyEvent.KEYCODE_SLASH to 191, KeyEvent.KEYCODE_GRAVE to 192, KeyEvent.KEYCODE_LEFT_BRACKET to 219, KeyEvent.KEYCODE_BACKSLASH to 220, KeyEvent.KEYCODE_RIGHT_BRACKET to 221, KeyEvent.KEYCODE_APOSTROPHE to 222,
    )

    /** null = такую клавишу ПК не получает (громкость, «Назад», «Домой») */
    fun vk(code: Int): Int? = when (code) {
        in KeyEvent.KEYCODE_A..KeyEvent.KEYCODE_Z -> 65 + code - KeyEvent.KEYCODE_A
        in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 -> 48 + code - KeyEvent.KEYCODE_0
        in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12 -> 112 + code - KeyEvent.KEYCODE_F1
        in KeyEvent.KEYCODE_NUMPAD_0..KeyEvent.KEYCODE_NUMPAD_9 -> 96 + code - KeyEvent.KEYCODE_NUMPAD_0
        else -> special[code]
    }
}
