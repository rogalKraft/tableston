package de.samuel.usbcd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DeviceTest {
    @Test
    fun batteryAsThePanelReadsIt() {
        assertEquals("""{"level":50,"plugged":true,"temp":31.5,"source":"usb"}""", Device.batteryJson(100, 200, 2, 315))
        assertEquals("""{"level":-1,"plugged":false,"temp":0.0,"source":""}""", Device.batteryJson(-1, 100, 0, 0))
    }

    /** The same value as in link.rs */
    @Test
    fun bothSidesMakeTheSameKey() {
        assertEquals("3c29907131dcb5968a4e47856d7b8dffc11265e880beedd0518fcd2336f5a2af", Bridge.panelKeyOf("00ff"))
    }

    @Test
    fun aPauseEndsTheSentence() {
        val speech = Ear.Pause()
        assertTrue((0 until 20).none { speech.after(60.0) }) // silence before the first word
        assertTrue((0 until 10).none { speech.after(3000.0) } && speech.spoken)
        assertTrue((0 until 14).none { speech.after(70.0) }) // a breath
        assertTrue(speech.after(70.0))
        val nobody = Ear.Pause()
        assertTrue((0 until 69).none { nobody.after(50.0) } && nobody.after(50.0) && !nobody.spoken)
        assertEquals(100.0, Ear.loudness(shortArrayOf(100, -100, 100, 9999), 3), 0.01)
    }

    @Test
    fun idsFitIntoAnAddress() {
        val id = Device.appId("com.example", ".Main")
        assertTrue(id.matches(Regex("[0-9a-f]{24}")))
        assertNotEquals(id, Device.appId("com.example", ".Other"))
    }
}