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

    @Test
    fun idsFitIntoAnAddress() {
        val id = Device.appId("com.example", ".Main")
        assertTrue(id.matches(Regex("[0-9a-f]{24}")))
        assertNotEquals(id, Device.appId("com.example", ".Other"))
    }
}