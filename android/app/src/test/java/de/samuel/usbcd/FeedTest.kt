package de.samuel.usbcd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class FeedTest {
    private var time = 0L
    private val feed = Feed({ time }, { time += 2 })

    @Test
    fun `a full output is waited for and everything arrives in order`() {
        val got = mutableListOf<Pair<Int, Int>>()
        var calls = 0
        feed.push(10) { from, count ->
            if (++calls % 3 != 0) 0 else minOf(4, count).also { got += from to it }
        }
        assertEquals(listOf(0 to 4, 4 to 4, 8 to 2), got)
    }

    @Test
    fun `an output that takes nothing ends the connection`() {
        assertThrows(IOException::class.java) { feed.push(10) { _, _ -> 0 } }
        assertTrue(time in Feed.STUCK_MS..Feed.STUCK_MS + 10)
    }

    @Test
    fun `an output that is gone ends it at once`() {
        assertThrows(IOException::class.java) { feed.push(10) { _, _ -> -6 } }
        assertEquals(0L, time)
    }
}
