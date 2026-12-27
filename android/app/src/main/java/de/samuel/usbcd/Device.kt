package de.samuel.usbcd

import android.app.Activity
import android.app.AlarmManager
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.os.BatteryManager
import android.provider.AlarmClock
import android.provider.Settings
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.text.format.DateFormat
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL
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
class Device(private val context: Activity, private val script: (String) -> Unit, private val open: (Intent) -> Unit) {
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

    // --- Computers this tablet belongs to ---

    private fun pc(k: String?, id: String?) = if (ours(k)) Bridge.pcs().firstOrNull { it.id == id } else null

    @JavascriptInterface
    fun pcs(k: String?): String {
        if (!ours(k)) return "[]"
        return JSONArray(Bridge.pcs().map {
            JSONObject().put("id", it.id).put("name", it.name).put("active", Bridge.isChosen(it)).put("icon", it.icon).put("color", it.color)
        }).toString()
    }

    @JavascriptInterface
    fun selectPc(k: String?, id: String?) {
        pc(k, id)?.let { Bridge.choose(it.key) }
    }

    @JavascriptInterface
    fun forgetPc(k: String?, id: String?) {
        pc(k, id)?.let { Bridge.forget(it) }
    }

    @JavascriptInterface
    fun setPcLook(k: String?, id: String?, icon: String?, color: String?) {
        pc(k, id)?.let { p -> Bridge.change(p) { it.copy(icon = icon.orEmpty().take(40), color = color.orEmpty().take(20)) } }
    }

    // --- Speaking and listening ---

    private val ear = Ear(context) { kind, text, id -> script("window.onAndroidSpeech&&onAndroidSpeech('$kind',${JSONObject.quote(text)},$id)") }

    @JavascriptInterface
    fun canListen(k: String?): Boolean = ours(k)

    /** The PC knows its language itself (Hex), and always works without a service in the internet. */
    @JavascriptInterface
    fun listen(k: String?, language: String?, offline: Boolean): Int = if (ours(k)) ear.listen() else 0

    @JavascriptInterface
    fun stopListening(k: String?, id: Int) {
        if (ours(k)) ear.stop(id)
    }

    @JavascriptInterface
    fun cancelListening(k: String?, id: Int) {
        if (ours(k)) ear.cancel(id)
    }

    private var speaker: TextToSpeech? = null

    @JavascriptInterface
    fun speakHaVoice(k: String?, text: String?, language: String?): Boolean {
        if (!ours(k) || text.isNullOrBlank()) return false
        context.runOnUiThread { speak(text.take(TextToSpeech.getMaxSpeechInputLength()), language.orEmpty()) }
        return true
    }

    @JavascriptInterface
    fun stopHaVoice(k: String?) {
        if (ours(k)) context.runOnUiThread { speaker?.stop(); said(false) }
    }

    private fun said(active: Boolean) = script("window.onHaVoiceSpeechChanged&&onHaVoiceSpeechChanged($active)")

    private fun speak(text: String, language: String) {
        speaker?.let { return say(it, text, language) }
        // the first time it has to get ready
        speaker = TextToSpeech(context) { status ->
            val s = speaker
            if (status == TextToSpeech.SUCCESS && s != null) context.runOnUiThread { say(s, text, language) } else said(false)
        }
    }

    private fun say(s: TextToSpeech, text: String, language: String) {
        val wanted = if (language.isEmpty()) context.resources.configuration.locales[0] else java.util.Locale.forLanguageTag(language)
        s.setLanguage(wanted)
        s.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(id: String?) = said(true)
            override fun onDone(id: String?) = said(false)

            @Deprecated("Deprecated in Java")
            override fun onError(id: String?) = said(false)
        })
        if (s.speak(text, TextToSpeech.QUEUE_FLUSH, null, "ha") != TextToSpeech.SUCCESS) said(false)
    }

    /** The app leaves the screen: nobody may be listened to any more. */
    fun quiet() {
        ear.cancelAll()
        speaker?.stop()
    }

    fun close() {
        pointer.shutdown()
        quiet()
        speaker?.shutdown()
        speaker = null
    }

    // --- Music of the tablet ---

    private val players = Players(context)

    @JavascriptInterface
    fun phoneQueue(k: String?): String = if (ours(k)) players.queue() else "null"

    @JavascriptInterface
    fun phoneQueuePlay(k: String?, id: String?): Boolean = ours(k) && players.play(id)

    /** Where the user allows it, see [PlayerAccess] */
    @JavascriptInterface
    fun openPhoneMedia(k: String?) {
        if (ours(k)) open(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
    }

    // --- What PhoneBox cannot do on Windows: our bridge on the PC answers instead (host.rs: apps.rs, equalizer.rs) ---

    /** Runs on a thread of the WebView, not on the UI thread. */
    fun fromPc(r: WebResourceRequest): WebResourceResponse? {
        val path = r.url.path ?: return null
        if (path !in FROM_PC && !(path in TYPED && r.method == "POST")) return null
        // pictures come without the header; their ids cannot be guessed
        val asked = r.requestHeaders.keys.any { it.equals("X-PhoneBox-Panel", true) }
        if (!asked && path != "/agent/api/apps/icon") return empty(403, "Forbidden")
        val query = r.url.encodedQuery.orEmpty()
        val what = path.removePrefix("/agent/api")
        return try {
            // what is typed can be long: as the body
            val a = if (path in TYPED) ask("POST", what, query.toByteArray(), typed = true)
            else ask(if (r.method == "POST") "POST" else "GET", if (query.isEmpty()) what else "$what?$query", null)
            if (path == STATE && a.code != 200) return null // the panel itself knows all of it but the equalizer
            WebResourceResponse(a.kind, if (a.kind == "application/json") "utf-8" else null, a.code, "Answer", mapOf("Cache-Control" to "no-store"), ByteArrayInputStream(a.body))
        } catch (_: Exception) {
            if (path == STATE) null else empty(502, "No PC")
        }
    }

    private class Answer(val code: Int, val kind: String, val body: ByteArray)

    /** Asks our bridge on the PC. Not on the UI thread. */
    private fun ask(method: String, what: String, body: ByteArray?, typed: Boolean = false, wait: Int = 45_000): Answer {
        val c = URL("http://127.0.0.1:8768/panel$what").openConnection() as HttpURLConnection
        c.requestMethod = method
        c.connectTimeout = 5000
        c.readTimeout = wait
        c.setRequestProperty("X-Tableston-Key", Bridge.panelKey())
        if (typed) c.setRequestProperty("X-Tableston-Query", "1")
        if (body != null) {
            c.doOutput = true
            c.setFixedLengthStreamingMode(body.size)
            c.outputStream.use { it.write(body) }
        }
        val code = c.responseCode
        val answer = (if (code < 400) c.inputStream else c.errorStream)?.use { it.readBytes() } ?: ByteArray(0)
        return Answer(code, c.contentType?.substringBefore(';') ?: "text/plain", answer)
    }

    /** A question to Home Assistant; the answer comes to onHaVoiceResult of the page. */
    @JavascriptInterface
    fun postHaVoice(k: String?, request: Int, path: String?, json: String?, wait: Int): Boolean {
        if (!ours(k) || path == null || json == null || !path.startsWith("/api/conversation/process?")) return false
        thread(name = "ha-voice") {
            val a = try {
                ask("POST", path.removePrefix("/api"), json.toByteArray(), wait = wait.coerceIn(1000, 45_000))
            } catch (_: Exception) {
                Answer(502, "", ByteArray(0))
            }
            val o = JSONObject().put("requestId", request).put("status", a.code).put("body", String(a.body))
            script("window.onHaVoiceResult&&onHaVoiceResult($o)")
        }
        return true
    }

    /** The touchpad: one after another, or a click would overtake the movement before it. */
    private val pointer = java.util.concurrent.Executors.newSingleThreadExecutor()
    /** Movement that still waits for its turn */
    private var waiting: DoubleArray? = null

    @JavascriptInterface
    fun trackpad(k: String?, type: String?, dx: Double, dy: Double, delta: Double) {
        if (!ours(k) || type == null) return
        synchronized(pointer) {
            if (type != "move") {
                waiting = null // what comes after a click must not be added to what came before
                pointer.execute { point(type, dx, dy, delta) }
                return
            }
            // the network is slower than a finger: what waits is added up
            waiting?.let {
                it[0] += dx
                it[1] += dy
                return
            }
            val sum = doubleArrayOf(dx, dy)
            waiting = sum
            pointer.execute {
                synchronized(pointer) { if (waiting === sum) waiting = null }
                point(type, sum[0], sum[1], 0.0)
            }
        }
    }
    private fun point(type: String, dx: Double, dy: Double, delta: Double) {
        val o = JSONObject().put("type", type).put("dx", dx).put("dy", dy).put("delta", delta)
        runCatching { ask("POST", "/trackpad", o.toString().toByteArray(), wait = 3000) }
    }
    private fun empty(code: Int, why: String) = WebResourceResponse("text/plain", null, code, why, emptyMap(), ByteArrayInputStream(ByteArray(0)))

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
        if (png == null) return empty(404, "Not Found")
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
        private val FROM_PC = setOf("/agent/api/apps", "/agent/api/apps/icon", "/agent/api/apps/open", STATE, "/agent/api/controls/command/equalizer")
        private const val STATE = "/agent/api/controls/state"
        /** PhoneBox lets the app do these, but not a page that came in with a code, as ours does (PASSED in host.rs) */
        private val TYPED = setOf("/agent/api/dictate", "/agent/api/dictate/clipboard", "/agent/api/phone/battery")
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