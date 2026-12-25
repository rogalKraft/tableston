package de.samuel.usbcd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyMapTest {
    private fun all(russian: Boolean) = KeyMap.rows(russian).flatten()

    @Test
    fun everyLetterIsThere() {
        for ((russian, letters) in listOf(true to "абвгдеёжзийклмнопрстуфхцчшщъыьэюя", false to "abcdefghijklmnopqrstuvwxyz")) {
            val low = all(russian).map { it.low }
            for (c in letters + "0123456789") assertTrue("$c", c in low)
        }
    }

    @Test
    fun shiftAndCaps() {
        val d = all(true).first { it.low == 'д' }
        assertEquals(listOf("д", "Д", "Д", "д"), listOf(d.text(false, false), d.text(true, false), d.text(false, true), d.text(true, true)))
        // Caps не трогает цифры
        val one = all(false).first { it.low == '1' }
        assertEquals(listOf("1", "!"), listOf(one.text(false, true), one.text(true, true)))
    }

    /** Ctrl+С должен быть той же клавишей, что Ctrl+C. */
    @Test
    fun samePlaceSameKey() {
        assertEquals('C'.code, all(true).first { it.low == 'с' }.vk)
        assertEquals('V'.code, all(true).first { it.low == 'м' }.vk)
        assertEquals(all(true).map { it.vk }, all(false).map { it.vk })
    }

    @Test
    fun rowsFillTheSameWidth() {
        for (r in KeyMap.rows(false)) assertEquals(16f, r.sumOf { it.width.toDouble() }.toFloat(), 0.45f)
    }
}
