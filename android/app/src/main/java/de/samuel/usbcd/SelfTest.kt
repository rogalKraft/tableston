package de.samuel.usbcd

import android.Manifest
import android.app.ActivityManager
import android.app.NotificationManager
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.camera2.CameraManager
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.os.Build
import android.os.StatFs
import android.view.InputDevice
import org.json.JSONObject
import java.io.File

/**
 * Selbsttest beim Verbinden: Was kann dieses Tablet, was fehlt? Das Ergebnis geht nach der
 * Anmeldung an den PC und steht dort im Log (Block „Self-test of the tablet“) – hilfreich bei
 * Geräteberichten von anderen Tablets.
 *
 * Enthält nur Fähigkeiten des Geräts, keine Seriennummer und keine persönlichen Daten.
 * Jede Prüfung läuft für sich; scheitert eine, steht dort „error: …“.
 */
object SelfTest {
    /** Größte Nachricht, die der PC annimmt (siehe host/src/session.rs) */
    const val MAX_BYTES = 8192

    fun run(ctx: Context, decoders: Map<String, DecoderChoice?>): JSONObject {
        val r = JSONObject()
        fun check(key: String, f: () -> String) {
            r.put(key, try {
                f()
            } catch (e: Throwable) {
                "error: ${e.javaClass.simpleName}"
            })
        }
        check("android") { "${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})" }
        check("maker") { Build.MANUFACTURER }
        // Chip als interne Modellnummer (z. B. „Samsung S5E8825“ = Exynos 1280,
        // „QTI SM7125“ = Snapdragon 720G); Android liefert keinen Verkaufsnamen
        check("chip") {
            if (Build.VERSION.SDK_INT >= 31 && Build.SOC_MODEL != Build.UNKNOWN) {
                "${Build.SOC_MANUFACTURER} ${Build.SOC_MODEL}"
            } else {
                "Hardware ${Build.HARDWARE}, board ${Build.BOARD}"
            }
        }
        check("memory") {
            val mi = ActivityManager.MemoryInfo()
            val am = ctx.getSystemService(ActivityManager::class.java)
            am.getMemoryInfo(mi)
            "${mi.totalMem shr 20} MB" + if (am.isLowRamDevice) " (low)" else ""
        }
        check("storage_free") { "${StatFs(ctx.filesDir.path).availableBytes shr 20} MB" }
        check("opengl_es") {
            ctx.getSystemService(ActivityManager::class.java).deviceConfigurationInfo.glEsVersion
        }
        for ((codec, d) in decoders) {
            check("decoder_$codec") {
                if (d == null) "none" else "${d.name}, " +
                    (if (d.hardware) "Hardware" else "Software") + ", low latency: " + lowLatency(d)
            }
        }
        check("sound") {
            val min = AudioTrack.getMinBufferSize(
                48000, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT,
            )
            val am = ctx.getSystemService(AudioManager::class.java)
            val rate = am.getProperty(AudioManager.PROPERTY_OUTPUT_SAMPLE_RATE) ?: "?"
            val ll = ctx.packageManager.hasSystemFeature(PackageManager.FEATURE_AUDIO_LOW_LATENCY)
            (if (min > 0) "ok" else "no output ($min)") +
                ", own rate $rate Hz, low latency: " + if (ll) "yes" else "no"
        }
        check("cameras") {
            // die Kameras, die im Menü „Kamera für die Webcam“ stehen
            val scan = CameraList.scan(ctx.getSystemService(CameraManager::class.java))
            val perm = ctx.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
            val list = scan.cams.joinToString { c ->
                (if (c.facing == CameraList.FRONT) "front" else "rear") + (c.mm?.let { " $it mm" } ?: "")
            }.ifEmpty { "none" }
            list + (if (scan.hidden > 0) ", hidden: ${scan.hidden}" else "") +
                ", permission: " + if (perm) "yes" else "no"
        }
        check("do_not_disturb") {
            val nm = ctx.getSystemService(NotificationManager::class.java)
            if (nm.isNotificationPolicyAccessGranted) "allowed" else "not allowed"
        }
        check("input") {
            var touch = false
            var stylus = false
            for (id in InputDevice.getDeviceIds()) {
                val d = InputDevice.getDevice(id) ?: continue
                if (d.supportsSource(InputDevice.SOURCE_TOUCHSCREEN)) touch = true
                if (d.supportsSource(InputDevice.SOURCE_STYLUS) ||
                    d.supportsSource(InputDevice.SOURCE_BLUETOOTH_STYLUS)
                ) stylus = true
            }
            "touch: " + (if (touch) "yes" else "no") + ", pen: " + if (stylus) "yes" else "no"
        }
        CrashLog.peek(ctx)?.let { r.put("absturz", it) }
        return r
    }

    /** Selbsttest als Nachricht – höchstens [MAX_BYTES], notfalls ohne Absturzbericht. */
    fun message(ctx: Context, decoders: Map<String, DecoderChoice?>): ByteArray {
        val j = run(ctx, decoders)
        var b = j.toString().toByteArray()
        if (b.size > MAX_BYTES) {
            j.remove("absturz")
            b = j.toString().toByteArray()
        }
        return if (b.size > MAX_BYTES) ByteArray(0) else b
    }

    private fun lowLatency(d: DecoderChoice): String {
        if (Build.VERSION.SDK_INT < 30) return "unknown (Android < 11)"
        val info = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.firstOrNull { it.name == d.name }
            ?: return "unknown"
        val caps = info.getCapabilitiesForType(d.mime)
        return if (caps.isFeatureSupported(MediaCodecInfo.CodecCapabilities.FEATURE_LowLatency)) "yes" else "no"
    }
}

/**
 * Merkt sich den letzten Absturz der App (Uhrzeit, Thread, Fehler, erste Zeilen des
 * Aufrufstapels) in einer Datei im privaten App-Ordner. Der Selbsttest meldet ihn beim
 * nächsten Verbinden an den PC; danach wird die Datei gelöscht.
 */
object CrashLog {
    private const val FILE = "letzter-absturz.txt"
    private const val MAX_CHARS = 3000

    fun install(ctx: Context) {
        val dir = ctx.applicationContext.filesDir
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { t, e ->
            try {
                File(dir, FILE).writeText(format(System.currentTimeMillis(), t.name, e))
            } catch (_: Throwable) {
            }
            previous?.uncaughtException(t, e)
        }
    }

    /** Bericht in fester Form, gekürzt auf [MAX_CHARS] Zeichen. */
    fun format(timeMs: Long, thread: String, e: Throwable): String {
        val time = java.text.SimpleDateFormat("yyyy-MM-dd HH:mm:ss", java.util.Locale.ROOT)
            .format(java.util.Date(timeMs))
        val stack = e.stackTraceToString().lineSequence().take(15).joinToString("\n")
        return "$time · Thread $thread\n$stack".take(MAX_CHARS)
    }

    fun peek(ctx: Context): String? = try {
        File(ctx.filesDir, FILE).takeIf { it.exists() }?.readText()?.take(MAX_CHARS)
    } catch (_: Exception) {
        null
    }

    fun clear(ctx: Context) {
        runCatching { File(ctx.filesDir, FILE).delete() }
    }
}
