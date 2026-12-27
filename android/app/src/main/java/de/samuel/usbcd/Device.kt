package de.samuel.usbcd

import android.app.AlarmManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.os.BatteryManager
import android.provider.AlarmClock
import android.provider.Settings
import android.text.format.DateFormat
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.security.MessageDigest
import java.security.SecureRandom
import kotlin.concurrent.thread

/**
 * What blocks of the panel may ask of the tablet: battery, its apps, the next alarm. PhoneBox
 * looks for these functions under the name "Android" (BRIDGE in its main.js), a missing one
 * is simply not used.
 *
 * Every frame of the page sees this object, also the frames of widgets by other people. So each
 * call has to carry [key], which only the page of the panel itself is told (Shell).
 */
class Device(private val context: Context, private val open: (Intent) -> Unit) {
    val key: String = ByteArray(16).also { SecureRandom().nextBytes(it) }.joinToString("") { "%02x".format(it) }

    private class App(val id: String, val name: String, val version: String, val pkg: String, val activity: String)

    @Volatile private var apps: List<App>? = null
    @Volatile private var readAt = 0L

    private fun ours(k: String?) = k == key

    @JavascriptInterface
    fun battery(k: String?): String {
        if (!ours(k)) return ""
        val i = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED)) ?: return ""
        return batteryJson(
            i.getIntExtra(BatteryManager.EXTRA_LEVEL, -1), i.getIntExtra(BatteryManager.EXTRA_SCALE, 100),
            i.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0), i.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0),
        )
    }

    @JavascriptInterface
    fun is24Hour(k: String?): Boolean = !ours(k) || DateFormat.is24HourFormat(context)

    @JavascriptInterface
    fun nextAlarm(k: String?): String {
        if (!ours(k)) return "null"
        val at = context.getSystemService(AlarmManager::class.java)?.nextAlarmClock?.triggerTime ?: return "null"
        return JSONObject().put("at", at).toString()
    }

    @JavascriptInterface
    fun openAlarms(k: String?, create: Boolean) {
        if (ours(k)) open(Intent(if (create) AlarmClock.ACTION_SET_ALARM else AlarmClock.ACTION_SHOW_ALARMS))
    }

    /** "null": still reading; the block asks again soon. */
    @JavascriptInterface
    fun phoneApps(k: String?): String {
        if (!ours(k)) return "null"
        if (System.currentTimeMillis() - readAt > 60_000) {
            readAt = System.currentTimeMillis()
            thread(name = "panel-apps") { apps = read() }
        }
        val all = apps ?: return "null"
        return JSONArray(all.map { JSONObject().put("id", it.id).put("name", it.name).put("iconVersion", it.version) }).toString()
    }

    @JavascriptInterface
    fun launchApp(k: String?, id: String?): Boolean {
        val a = find(k, id) ?: return false
        open(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setClassName(a.pkg, a.activity))
        return true
    }

    @JavascriptInterface
    fun appInfo(k: String?, id: String?): Boolean {
        val a = find(k, id) ?: return false
        open(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", a.pkg, null)))
        return true
    }

    private fun find(k: String?, id: String?) = if (ours(k)) apps?.firstOrNull { it.id == id } else null

    private fun read(): List<App> {
        val pm = context.packageManager
        return pm.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
            .map { it.activityInfo }
            .filter { it.packageName != context.packageName }
            .map { App(appId(it.packageName, it.name), it.loadLabel(pm).toString(), Integer.toHexString(it.applicationInfo.sourceDir.hashCode()), it.packageName, it.name) }
    }

    /**
     * /phoneicons/<id>.png. The panel asks with a header of its own, which a frame of another
     * origin cannot send: a widget must not find out which apps there are.
     */
    fun icon(r: WebResourceRequest): WebResourceResponse? {
        val path = r.url.path ?: return null
        if (!path.startsWith(ICONS)) return null
        val asked = r.method == "GET" && r.requestHeaders.keys.any { it.equals("X-PhoneBox-Panel", true) }
        val app = apps?.firstOrNull { asked && path == "$ICONS${it.id}.png" }
        val png = app?.let {
            try {
                draw(it)
            } catch (_: Exception) {
                null // removed just now
            }
        }
        if (png == null) return WebResourceResponse("text/plain", null, 404, "Not Found", emptyMap(), ByteArrayInputStream(ByteArray(0)))
        return WebResourceResponse("image/png", null, 200, "OK", mapOf("Cache-Control" to "max-age=86400"), ByteArrayInputStream(png))
    }

    private fun draw(a: App): ByteArray {
        val d = context.packageManager.getActivityIcon(android.content.ComponentName(a.pkg, a.activity))
        val b = Bitmap.createBitmap(SIZE, SIZE, Bitmap.Config.ARGB_8888)
        d.setBounds(0, 0, SIZE, SIZE)
        d.draw(Canvas(b))
        return ByteArrayOutputStream().also { b.compress(Bitmap.CompressFormat.PNG, 100, it); b.recycle() }.toByteArray()
    }

    companion object {
        private const val ICONS = "/phoneicons/"
        private const val SIZE = 144

        fun appId(pkg: String, activity: String): String =
            MessageDigest.getInstance("SHA-256").digest("$pkg/$activity".toByteArray()).take(12).joinToString("") { "%02x".format(it) }

        /** [temp]: tenths of a degree, as Android gives it */
        fun batteryJson(level: Int, scale: Int, plugged: Int, temp: Int): String {
            val percent = if (level < 0 || scale <= 0) -1 else level * 100 / scale
            val source = when (plugged) {
                0 -> ""
                BatteryManager.BATTERY_PLUGGED_USB -> "usb"
                BatteryManager.BATTERY_PLUGGED_AC -> "ac"
                else -> "wireless"
            }
            return """{"level":$percent,"plugged":${plugged != 0},"temp":${temp / 10.0},"source":"$source"}"""
        }
    }
}