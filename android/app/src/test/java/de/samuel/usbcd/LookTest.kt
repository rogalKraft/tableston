package de.samuel.usbcd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LookTest {
    @Test
    fun readsWhatThePcSends() {
        assertEquals(listOf(0xFF1D2233.toInt(), 0xFF2A3047.toInt(), 0xFFF3EEE6.toInt(), 0xFFB3B4C6.toInt(), 0xFFF2C078.toInt()),
            Look.parse("dusk 1d2233 2a3047 f3eee6 b3b4c6 f2c078"))
        for (bad in listOf("", "dusk", "dusk 1 2 3 4 5", "dusk 1d2233 2a3047 f3eee6 b3b4c6", "dusk 1d2233 2a3047 f3eee6 b3b4c6 zzzzzz")) assertNull(bad, Look.parse(bad))
    }
}
