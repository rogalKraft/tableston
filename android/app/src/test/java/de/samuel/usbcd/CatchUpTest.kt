package de.samuel.usbcd

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CatchUpTest {
    private val rate = 192_000 // 48 кГц, стерео, 16 бит
    private fun bytes(ms: Int) = rate / 1000 * ms

    @Test
    fun `ordinary jitter is played`() {
        val c = CatchUp()
        for (ms in listOf(0, 10, 60, 100, 40, 119)) assertFalse(c.skip(bytes(ms), rate))
    }

    @Test
    fun `a backlog is skipped down to almost nothing`() {
        val c = CatchUp()
        for (ms in listOf(900, 400, 130, 60, 30)) assertTrue(c.skip(bytes(ms), rate))
        assertFalse(c.skip(bytes(20), rate))
        assertFalse(c.skip(bytes(100), rate))
    }
}