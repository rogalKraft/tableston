package de.samuel.usbcd

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer

/** Touch/Stift: Umrechnung, Nachrichtenformat (host/src/input.rs) und Warteschlange. */
class InputTest {
    @Test
    fun positionsAreClamped() {
        assertEquals(0, InputForwarder.norm(-5f, 100))
        assertEquals(65535, InputForwarder.norm(150f, 100))
        assertEquals(32767, InputForwarder.norm(50f, 100))
        assertTrue(InputForwarder.norm(5f, 0) in 0..65535) // Größe 0: kein Absturz, im Bereich
    }

    @Test
    fun tilt() {
        assertEquals(0 to 0, InputForwarder.tiltXY(0f, 1f))
        // nach rechts geneigt (Richtung +90°): positive X-Neigung, keine Y-Neigung
        val (x, y) = InputForwarder.tiltXY(0.5f, (Math.PI / 2).toFloat())
        assertTrue(x > 20 && y == 0)
        // starke Neigung bleibt im Bereich
        val (x2, y2) = InputForwarder.tiltXY(9f, 2f)
        assertTrue(x2 in -90..90 && y2 in -90..90)
    }

    @Test
    fun penMessage() {
        val b = InputForwarder.penBytes(2 or 4, 100f, 50f, 2f, 0f, 0f, 200, 100)
        assertEquals(10, b.size)
        val bb = ByteBuffer.wrap(b)
        assertEquals(1.toByte(), bb.get())
        assertEquals(6.toByte(), bb.get())
        assertEquals(32767, bb.short.toInt() and 0xFFFF)
        assertEquals(32767, bb.short.toInt() and 0xFFFF)
        assertEquals(1024, bb.short.toInt()) // Druck auf 1 begrenzt
    }

    /** Gleiche Bytes wie im Test in host/src/input.rs */
    @Test
    fun mouseAndKeys() {
        assertArrayEquals(byteArrayOf(3, 3, 127, -1, 0, 0, -1, -120, 0, 60), InputForwarder.mouseBytes(3, 100f, 0f, -1f, 0.5f, 200, 100))
        assertEquals(1 or 2 or 4 or 8 or 16, InputForwarder.buttons(1 or 2 or 4 or 8 or 16))
        assertEquals(0, InputForwarder.buttons(0x20)) // Stifttaste
        assertArrayEquals(byteArrayOf(4, 1, 65), InputForwarder.keyBytes(65, true))
        assertArrayEquals(byteArrayOf(4, 0, -94), InputForwarder.keyBytes(162, false))
    }

    @Test
    fun pongCarriesTotals() {
        Stats.allShown.set(7)
        val b = ByteBuffer.wrap(Stats.pong(ByteArray(12) { 1 }))
        assertEquals(32, b.remaining())
        assertEquals(0x0101010101010101L, b.long)
        assertEquals(7L, b.long)
    }

    @Test
    fun hardwareKeys() {
        // A, Z, 0, F12, Enter, Strg links; Lautstärke, Zurück und Home bleiben bei Android
        assertEquals(listOf(65, 90, 48, 123, 13, 162), listOf(29, 54, 7, 142, 66, 113).map { HardKeys.vk(it) })
        assertEquals(listOf(null, null, null), listOf(24, 4, 3).map { HardKeys.vk(it) })
    }

    @Test
    fun sideButtonsIncludeOtherPens() {
        // S Pen, USI/Wacom und zweite Taste zählen alle als Seitentaste
        for (b in listOf(0x20, 0x40, 0x02, 0x04)) {
            assertTrue(InputForwarder.SIDE_BUTTONS and b != 0)
        }
    }

    @Test
    fun queueKeepsPressAndRelease() {
        val q = InputQueue(4)
        q.put(byteArrayOf(1), false) // Aufsetzen
        repeat(10) { q.put(byteArrayOf(2), true) } // Bewegungen
        q.put(byteArrayOf(3), false) // Abheben
        val got = List(q.size) { q.take()[0].toInt() }
        assertEquals(1, got.first())
        assertEquals(3, got.last())
        assertEquals(4, got.size)
    }

    @Test
    fun queueWaitsOnlyForAWhile() {
        val q = InputQueue(4)
        assertEquals(null, q.take(5))
        q.put(byteArrayOf(7), true)
        assertArrayEquals(byteArrayOf(7), q.take(5))
    }

    /** As host/src/input.rs reads it: flag 2 for every finger, places unchanged */
    @Test
    fun fingersAreCanceledWhereTheyWere() {
        val two = byteArrayOf(2, 2, 0, 1, 10, 11, 12, 13, 3, 1, 20, 21, 22, 23)
        assertArrayEquals(byteArrayOf(2, 2, 0, 2, 10, 11, 12, 13, 3, 2, 20, 21, 22, 23), InputForwarder.canceled(two))
        assertEquals(1.toByte(), two[3])
    }

    @Test
    fun queueOnlyImportantEvents() {
        val q = InputQueue(2)
        repeat(3) { q.put(byteArrayOf(it.toByte()), false) }
        q.put(byteArrayOf(9), true) // Bewegung entfällt, wichtige bleiben
        assertEquals(3, q.size)
        repeat(3) { q.put(byteArrayOf(5), false) } // höchstens doppelte Größe
        assertEquals(4, q.size)
        assertArrayEquals(byteArrayOf(2), q.take()) // Ältestes entfällt erst dann
    }
}
