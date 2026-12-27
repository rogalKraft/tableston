package de.samuel.usbcd

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.util.Log
import java.io.ByteArrayOutputStream
import kotlin.concurrent.thread
import kotlin.math.sqrt

/**
 * The microphone for blocks of the panel (dictation, Home Assistant voice). As in [Voice], the PC
 * turns the recording into text, but the block gets it and nothing is typed.
 *
 * [tell] kind, text, number of the session: "ready", "final", or "error" with a word that
 * PhoneBox knows (dictationErrors in its dictation-session.js).
 */
class Ear(private val activity: Activity, private val tell: (String, String, Int) -> Unit) {
    /** The session that is listening or being recognised; 0: none */
    @Volatile private var session = 0
    @Volatile private var recording = false
    private var last = 0

    @Synchronized
    fun listen(): Int {
        if (session != 0) cancel(session)
        val my = ++last
        session = my
        if (activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            activity.runOnUiThread { activity.requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQUEST) }
            end(my, "error", "permission")
            return my
        }
        recording = true
        thread(name = "ear") { work(my) }
        return my
    }

    /** Enough said; what is there gets recognised. */
    fun stop(id: Int) {
        if (id == session) recording = false
    }

    fun cancel(id: Int) = end(id, "error", "cancelled")

    fun cancelAll() = cancel(session)

    private fun end(id: Int, kind: String, text: String) {
        if (id == 0 || id != session) return
        session = 0
        recording = false
        tell(kind, text, id)
    }

    private fun work(my: Int) {
        try {
            val pcm = record(my)
            if (session != my) return
            if (pcm == null) return end(my, "error", NOTHING)
            Bridge.transcribe(Voice.wav(pcm), typed = false).fold(
                { if (it.isBlank()) end(my, "error", NOTHING) else end(my, "final", it) },
                { end(my, "error", if ((it as? Bridge.NoText)?.reason in setOf("no-engine", "no-model")) "unavailable" else NETWORK) },
            )
        } catch (e: Exception) {
            Log.w("Tableston", "ear", e)
            end(my, "error", "unavailable")
        }
    }

    /** null: nobody has spoken */
    @SuppressLint("MissingPermission")
    private fun record(my: Int): ByteArray? {
        val min = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val mic = AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, RATE, AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT, maxOf(min, RATE))
        val out = ByteArrayOutputStream()
        val pause = Pause()
        try {
            check(mic.state == AudioRecord.STATE_INITIALIZED) { "microphone" }
            mic.startRecording()
            tell("ready", "", my)
            val buf = ShortArray(RATE / 10)
            while (recording && session == my && out.size() < MAX_SECONDS * RATE * 2) {
                val n = mic.read(buf, 0, buf.size)
                if (n <= 0) break
                for (i in 0 until n) {
                    out.write(buf[i].toInt())
                    out.write(buf[i].toInt() shr 8)
                }
                if (pause.after(loudness(buf, n))) break
            }
            runCatching { mic.stop() }
        } finally {
            mic.release()
            recording = false
        }
        return if (pause.spoken || out.size() > RATE) out.toByteArray() else null
    }

    /** Notices when somebody has stopped speaking; fed with the loudness of every tenth of a second. */
    class Pause {
        private var floor = Double.MAX_VALUE
        private var loud = 0
        private var quiet = 0
        val spoken get() = loud >= 3

        /** true: the sentence is over, or nobody has begun one */
        fun after(level: Double): Boolean {
            floor = minOf(level, floor * 1.02 + 1)
            if (level > maxOf(250.0, floor * 3)) {
                loud++
                quiet = 0
            } else {
                quiet++
            }
            return quiet >= if (spoken) 15 else 70
        }
    }

    companion object {
        const val REQUEST = 9
        private const val RATE = 16000
        private const val MAX_SECONDS = 60
        private const val NOTHING = "7"
        private const val NETWORK = "2"

        fun loudness(b: ShortArray, n: Int): Double {
            var sum = 0.0
            for (i in 0 until n) sum += b[i].toDouble() * b[i]
            return if (n == 0) 0.0 else sqrt(sum / n)
        }
    }
}