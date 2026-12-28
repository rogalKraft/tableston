package de.samuel.usbcd

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log
import java.io.InputStream

/**
 * Новая версия приложения, присланная с ПК по мосту. Android сам проверяет, что подпись та же,
 * что у установленной, и что это не более старая версия.
 */
object Updater {
    private const val TAG = "Tableston"

    /** The question of Android that nobody has seen yet. */
    private var question: Intent? = null

    /**
     * Android drops the question without a word when the app is not in front (display off, another
     * app). So it is kept, and MainActivity asks for it whenever it comes to the front.
     */
    @Synchronized fun ask(activity: android.app.Activity) {
        val q = question ?: return
        question = null
        runCatching { activity.startActivity(q) }.onFailure { Bridge.report("update: the question cannot be shown: $it") }
    }

    @Synchronized private fun keep(q: Intent?) { question = q }

    /** Принимает APK ровно в [size] байт и отдаёт его системе; ошибка – исключение. */
    fun install(context: Context, inp: InputStream, size: Long) {
        val installer = context.packageManager.packageInstaller
        keep(null)
        // прежние попытки, которые так и ждут ответа, мешают новой
        installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(context.packageName)
            setSize(size)
            // обновление самого себя: с Android 12 без вопроса, раньше система спросит
            if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val id = installer.createSession(params)
        try {
            installer.openSession(id).use { session ->
                session.openWrite("app", 0, size).use { out ->
                    val buf = ByteArray(64 * 1024)
                    var left = size
                    while (left > 0) {
                        val n = inp.read(buf, 0, minOf(left, buf.size.toLong()).toInt())
                        if (n < 0) throw java.io.EOFException("APK оборвался")
                        out.write(buf, 0, n)
                        left -= n
                    }
                    session.fsync(out)
                }
                val back = PendingIntent.getBroadcast(
                    context, id, Intent(context, UpdateReceiver::class.java),
                    PendingIntent.FLAG_UPDATE_CURRENT or (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0),
                )
                session.commit(back.intentSender)
            }
        } catch (e: Exception) {
            runCatching { installer.abandonSession(id) }
            throw e
        }
    }

    /** Ответ системы. При удаче приложения в этот момент уже нет: его перезапустили. */
    class UpdateReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
            if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                @Suppress("DEPRECATION")
                keep(intent.getParcelableExtra(Intent.EXTRA_INTENT))
                Bridge.report("update: Android wants a yes on the tablet")
                MainActivity.askForUpdate()
            } else if (status != PackageInstaller.STATUS_SUCCESS) {
                val why = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "код $status"
                Log.w(TAG, "update: $why")
                Bridge.report("update failed: $why")
            }
        }
    }

    /** После обновления вернуться на экран (если система это разрешит; домашний экран вернётся и сам). */
    class ReplacedReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
            runCatching { context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
        }
    }
}
