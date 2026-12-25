package de.samuel.usbcd

import android.app.Activity
import android.content.Intent
import android.os.Bundle

/**
 * Домашний экран: только открывает MainActivity и закрывается.
 *
 * Android держит домашнюю Activity отдельно от запущенной обычным способом (её открывает ПК
 * через ".Connect"). Будь MainActivity домашней сама, жили бы два экземпляра с одним портом.
 */
class HomeActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        overridePendingTransition(0, 0)
        finish()
    }
}
