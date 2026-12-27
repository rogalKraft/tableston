package de.samuel.usbcd

import android.content.Context

/** Sizes that depend on the screen: a phone has half the height of a tablet. All in dp, without Android for the tests. */
object Fit {
    /** Android's own line between phones and tablets */
    fun isPhone(context: Context) = context.resources.configuration.smallestScreenWidthDp < 600

    /** The column of the panel beside the picture of the PC. */
    fun side(width: Int, phone: Boolean): Int {
        val usual = width * 3 / 10
        return if (phone) maxOf(usual, minOf(280, width * 2 / 5)) else usual
    }

    /** The on-screen keyboard leaves room for what is typed. */
    fun keyboard(height: Int): Int = minOf(Keyboard.HEIGHT, height * 55 / 100)

    /** Icons side by side in the list of apps. */
    fun columns(width: Int): Int = (width / 100).coerceIn(3, 8)

    /** The sign on the waiting screen. */
    fun logo(height: Int): Int = minOf(180, height / 3)
}
