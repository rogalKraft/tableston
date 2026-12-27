package de.samuel.usbcd

import org.junit.Assert.assertEquals
import org.junit.Test

class FitTest {
    @Test
    fun tabletsStayAsTheyAre() {
        // Galaxy Tab S6: 1280 x 800 dp
        assertEquals(384, Fit.side(1280, false))
        assertEquals(Keyboard.HEIGHT, Fit.keyboard(800))
        assertEquals(8, Fit.columns(1200))
        assertEquals(180, Fit.logo(800))
    }

    @Test
    fun phonesGetWhatFits() {
        // 20:9 phone, 803 x 360 dp, and upright
        assertEquals(280, Fit.side(803, true))
        assertEquals(256, Fit.side(640, true))
        assertEquals(198, Fit.keyboard(360))
        assertEquals(7, Fit.columns(771))
        assertEquals(3, Fit.columns(328))
        assertEquals(120, Fit.logo(360))
    }
}
