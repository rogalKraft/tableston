package de.samuel.usbcd

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.pm.PackageManager
import android.graphics.drawable.GradientDrawable
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.util.Log
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.concurrent.thread

/**
 * Диктовка в микрофон планшета. Запись целиком уходит на ПК, там её распознаёт Hex,
 * и текст печатается туда, где стоит курсор. На планшете ничего не сохраняется.
 */
class Voice(private val activity: Activity) {
    private val status = text(17f, Look.text)
    private val done = text(16f, Look.accent).apply { setText(R.string.voice_done); setOnClickListener { finish() } }
    private val cancel = text(16f, Look.soft).apply { setText(R.string.voice_cancel); setOnClickListener { stop() } }

    /** Плашка сверху: состояние и кнопки */
    val view = LinearLayout(activity).apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(22), 0, dp(10), 0)
        background = GradientDrawable().apply { setColor(Look.card); cornerRadius = dp(28).toFloat() }
        isClickable = true
        visibility = View.GONE
        addView(status)
        for (b in listOf(done, cancel)) {
            b.gravity = Gravity.CENTER
            b.setPadding(dp(16), 0, dp(16), 0)
            addView(b, LinearLayout.LayoutParams(-2, -1))
        }
    }

    fun restyle() {
        view.background = GradientDrawable().apply { setColor(Look.card); cornerRadius = dp(28).toFloat() }
        status.setTextColor(Look.text)
        done.setTextColor(Look.accent)
        cancel.setTextColor(Look.soft)
    }

    @Volatile private var recording = false
    /** Номер попытки: ответы и записи прежних попыток игнорируются */
    @Volatile private var turn = 0
    private var pcm = ByteArrayOutputStream()
    private var worker: Thread? = null

    fun start() {
        if (recording) return
        if (activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            activity.requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQUEST)
            return
        }
        record()
    }

    fun onPermission(granted: Boolean) {
        if (granted) record() else message(R.string.voice_no_mic)
    }

    @SuppressLint("MissingPermission")
    private fun record() {
        val my = ++turn
        val min = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val mic = AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, RATE, AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT, maxOf(min, RATE))
        if (mic.state != AudioRecord.STATE_INITIALIZED) {
            mic.release()
            message(R.string.voice_no_mic)
            return
        }
        val out = ByteArrayOutputStream()
        pcm = out
        recording = true
        show(activity.getString(R.string.voice_listening, "0:00"), buttons = true)
        Bridge.onVoice = { answer ->
            activity.runOnUiThread {
                if (recording && turn == my && answer != "ok") {
                    recording = false
                    turn++
                    message(reason(answer))
                }
            }
        }
        Bridge.askVoice()
        worker = thread(name = "voice") {
            val buf = ByteArray(RATE / 5) // 0,1 с
            var second = 0
            try {
                mic.startRecording()
                while (recording && turn == my) {
                    val n = mic.read(buf, 0, buf.size)
                    if (n <= 0) break
                    out.write(buf, 0, n)
                    val s = out.size() / (RATE * 2)
                    if (s != second) {
                        second = s
                        activity.runOnUiThread {
                            if (recording && turn == my) status.text = activity.getString(R.string.voice_listening, "%d:%02d".format(s / 60, s % 60))
                        }
                        if (s >= MAX_SECONDS) activity.runOnUiThread { if (turn == my) finish() }
                    }
                }
            } catch (e: Exception) {
                Log.w("Tableston", "voice", e)
            } finally {
                runCatching { mic.stop() }
                mic.release()
            }
        }
    }

    /** Закончить запись и отправить на распознавание. */
    private fun finish() {
        if (!recording) return
        recording = false
        val my = turn
        val out = pcm
        val w = worker
        show(activity.getString(R.string.voice_thinking), buttons = false)
        thread(name = "voice-send") {
            w?.join(1000)
            val result = Bridge.transcribe(wav(out.toByteArray()))
            activity.runOnUiThread {
                if (turn != my) return@runOnUiThread
                result.fold(
                    { if (it.isBlank()) message(R.string.voice_empty) else message(it) },
                    { message(reason((it as? Bridge.NoText)?.reason)) },
                )
            }
        }
    }

    /** Прервать без распознавания (кнопка «Отмена», уход из приложения). */
    fun stop() {
        turn++
        recording = false
        view.visibility = View.GONE
    }

    private fun reason(word: String?) = when (word) {
        "no-engine" -> R.string.voice_no_engine
        "no-model" -> R.string.voice_no_model
        "no-pc" -> R.string.voice_no_pc
        else -> R.string.voice_failed
    }

    private fun message(res: Int) = message(activity.getString(res))

    private fun message(s: String) {
        val my = turn
        show(if (s.length > 90) s.take(87) + "…" else s, buttons = false)
        view.postDelayed({ if (turn == my && !recording) view.visibility = View.GONE }, if (s.length > 40) 5000 else 2500)
    }

    private fun show(s: String, buttons: Boolean) {
        status.text = s
        val v = if (buttons) View.VISIBLE else View.GONE
        done.visibility = v
        cancel.visibility = v
        view.setPadding(dp(22), 0, dp(if (buttons) 10 else 22), 0)
        view.visibility = View.VISIBLE
    }

    private fun dp(v: Int) = (v * activity.resources.displayMetrics.density).toInt()

    private fun text(size: Float, color: Int) = TextView(activity).apply {
        typeface = Fonts.get(activity, 500)
        textSize = size
        setTextColor(color)
        maxLines = 1
    }

    companion object {
        const val REQUEST = 8
        private const val RATE = 16000
        private const val MAX_SECONDS = 300

        /** PCM 16 бит, 16 кГц, моно → WAV */
        fun wav(pcm: ByteArray): ByteArray = ByteBuffer.allocate(44 + pcm.size).order(ByteOrder.LITTLE_ENDIAN).apply {
            put("RIFF".toByteArray()); putInt(36 + pcm.size); put("WAVEfmt ".toByteArray())
            putInt(16); putShort(1); putShort(1); putInt(RATE); putInt(RATE * 2); putShort(2); putShort(16)
            put("data".toByteArray()); putInt(pcm.size); put(pcm)
        }.array()
    }
}
