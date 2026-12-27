package de.samuel.usbcd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Kamera-Auswahl für die Webcam (Gegenstück: host/src/camera.rs). */
class CameraListTest {
    private val front = 0
    private val back = 1
    private val external = 2
    private val color = intArrayOf(0) // BACKWARD_COMPATIBLE

    @Test
    fun normalCamerasAreUsable() {
        assertTrue(CameraList.usable(front, color, 0, 1920, 1080))
        assertTrue(CameraList.usable(back, intArrayOf(0, 1, 2), null, 4000, 3000))
    }

    @Test
    fun specialCamerasAreHidden() {
        // reine Tiefenkamera: nur DEPTH_OUTPUT (8), kein normales Bild
        assertFalse(CameraList.usable(back, intArrayOf(8), null, 640, 480))
        // Schwarzweiß
        assertFalse(CameraList.usable(back, intArrayOf(0, 12), null, 1920, 1080))
        assertFalse(CameraList.usable(back, color, 5, 1920, 1080))
        // Infrarot (z. B. Gesichtsentsperrung)
        assertFalse(CameraList.usable(front, color, 6, 1280, 720))
        // externe Kamera, unbekannte Richtung, winziger Sensor, keine Fähigkeiten
        assertFalse(CameraList.usable(external, color, 0, 1920, 1080))
        assertFalse(CameraList.usable(null, color, 0, 1920, 1080))
        assertFalse(CameraList.usable(back, color, 0, 320, 240))
        assertFalse(CameraList.usable(back, null, 0, 1920, 1080))
    }

    @Test
    fun equivalentFocalLength() {
        // typische Hauptkamera: 5,4 mm Brennweite, Sensor 6,4 × 4,8 mm → ~29 mm
        assertEquals(29, CameraList.equivalentMm(5.4f, 6.4f, 4.8f))
        assertNull(CameraList.equivalentMm(null, 6.4f, 4.8f))
        assertNull(CameraList.equivalentMm(5.4f, 0f, 4.8f))
        assertNull(CameraList.equivalentMm(500f, 1f, 1f)) // unsinnige Angaben
    }

    @Test
    fun frontFirstThenByFocalLength() {
        val tele = CameraList.Cam("3", CameraList.BACK, 70)
        val main = CameraList.Cam("0", CameraList.BACK, 26)
        val wide = CameraList.Cam("2", CameraList.BACK, 13)
        val selfie = CameraList.Cam("1", CameraList.FRONT, 24)
        val unknown = CameraList.Cam("4", CameraList.BACK, null)
        assertEquals(
            listOf("1", "2", "0", "3", "4"),
            CameraList.sorted(listOf(tele, unknown, main, selfie, wide)).map { it.id },
        )
    }

    @Test
    fun pickWantedElseFront() {
        val cams = listOf(
            CameraList.Cam("1", CameraList.FRONT, 24),
            CameraList.Cam("0", CameraList.BACK, 26),
        )
        assertEquals("0", CameraList.pick(cams, "0")?.id)
        assertEquals("1", CameraList.pick(cams, null)?.id)
        // gewählte Kamera gibt es nicht (mehr): Frontkamera
        assertEquals("1", CameraList.pick(cams, "7")?.id)
        // ohne Frontkamera nie ungefragt die Rückkamera
        assertNull(CameraList.pick(listOf(CameraList.Cam("0", CameraList.BACK, 26)), null))
    }

    @Test
    fun ratesOfACamera() {
        assertEquals(30, CameraList.rate(33_333_333, 60))
        assertEquals(60, CameraList.rate(16_666_666, 60))
        assertEquals(30, CameraList.rate(16_666_666, 30))
        assertEquals(30, CameraList.rate(0, 30)) // the camera does not say
        val ranges = listOf(15 to 15, 24 to 24, 10 to 30, 15 to 30, 30 to 30)
        assertEquals(3, TabletCamera.pickRange(ranges, 30, false))
        assertEquals(4, TabletCamera.pickRange(ranges, 30, true))
        assertEquals(1, TabletCamera.pickRange(ranges, 24, false))
        assertEquals(4, TabletCamera.pickRange(ranges, 60, true)) // cannot do more
        assertEquals(0, TabletCamera.pickRange(listOf(30 to 30, 60 to 60), 15, false))
    }

    @Test
    fun zoomAndBrightness() {
        assertEquals(listOf(0, 0, 4000, 3000), CameraList.crop(4000, 3000, 100).toList())
        assertEquals(listOf(1000, 750, 3000, 2250), CameraList.crop(4000, 3000, 200).toList())
        assertEquals(listOf(0, 0, 4000, 3000), CameraList.crop(4000, 3000, 0).toList())
        assertEquals(10, CameraList.exposure(10, 0.1f, -20, 20))
        assertEquals(-6, CameraList.exposure(-20, 1 / 3f, -12, 12))
        assertEquals(4, CameraList.exposure(20, 0.1f, -4, 4))
        assertEquals(0, CameraList.exposure(20, 0f, 0, 0))
    }

    @Test
    fun rotationDependsOnSide() {
        // Frontkamera wie bisher: Sensor + Display
        assertEquals(0, CameraList.rotation(270, 90, true))
        assertEquals(270, CameraList.rotation(270, 0, true))
        // Rückkamera: Sensor − Display
        assertEquals(0, CameraList.rotation(90, 90, false))
        assertEquals(90, CameraList.rotation(90, 0, false))
        assertEquals(180, CameraList.rotation(90, 270, false))
    }
}
