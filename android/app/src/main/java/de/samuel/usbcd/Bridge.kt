package de.samuel.usbcd

import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.io.DataInputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import kotlin.concurrent.thread

/**
 * Мост к ПК без отладки Android (вторая половина: bridge/ на ПК).
 *
 * ПК всегда звонит сам: TLS на порт [PORT], сертификат планшета ПК запомнил по кабелю.
 * Каждое соединение начинается с ключа (32 байта), типа и номера; ответ – байт 1.
 *   C – управление: строки ping, start <token>; отсюда уходят pong, ok, panel <номер>, run <команда>
 *   V, A – картинка и звук: передаются локальному StreamServer
 *   P – ответ на panel <номер>: труба от WebView к PhoneBox на ПК
 * Ключ приходит только через ".Connect", который может открыть лишь adb-shell.
 */
object Bridge {
    const val PORT = 27190
    private const val PANEL_PORT = 8767
    private const val TAG = "Tableston"
    private const val ALIAS = "tableston-bridge"

    private class Control(val socket: Socket, val out: OutputStream) {
        fun send(line: String): Boolean = try {
            synchronized(out) { out.write((line + "\n").toByteArray()); out.flush() }
            true
        } catch (e: Exception) {
            false
        }
    }

    private lateinit var app: Context
    @Volatile private var started = false
    @Volatile private var control: Control? = null
    private val waiting = ConcurrentHashMap<Int, Socket>()
    private val nextId = AtomicInteger(1)

    private val prefs get() = app.getSharedPreferences("bridge", Context.MODE_PRIVATE)

    /** Команда на ПК по имени; что она делает, записано там (actions.json). */
    fun run(action: String) {
        thread(name = "bridge-run") { control?.send("run $action") }
    }

    fun takeKey(intent: Intent?) {
        if (intent?.component?.className?.endsWith(".Connect") != true) return
        val key = intent.getStringExtra("bridge_key") ?: return
        intent.removeExtra("bridge_key")
        if (Auth.parseHex(key) != null) prefs.edit().putString("key", key).apply()
    }

    @Synchronized
    fun start(context: Context) {
        if (started) return
        started = true
        app = context.applicationContext
        // принимать широковещательный поиск ПК
        app.getSystemService(WifiManager::class.java).createMulticastLock(TAG).apply { setReferenceCounted(false); acquire() }
        forever("bridge") { listen() }
        forever("bridge-find") { answerSearch() }
        forever("bridge-panel") { panelServer() }
    }

    private fun forever(name: String, body: () -> Unit) = thread(name = name, isDaemon = true) {
        while (true) {
            try {
                body()
            } catch (e: Exception) {
                Log.w(TAG, name, e)
            }
            Thread.sleep(1000)
        }
    }

    // --- Приём соединений ---------------------------------------------------------

    private fun tls(): SSLContext {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        if (!ks.containsAlias(ALIAS)) {
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").apply {
                initialize(
                    KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
                        .setAlgorithmParameterSpec(java.security.spec.ECGenParameterSpec("secp256r1"))
                        .setDigests(KeyProperties.DIGEST_NONE, KeyProperties.DIGEST_SHA256)
                        .build()
                )
            }.generateKeyPair()
        }
        val km = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm()).apply { init(ks, null) }
        return SSLContext.getInstance("TLS").apply { init(km.keyManagers, null, null) }
    }

    private fun listen() {
        tls().serverSocketFactory.createServerSocket().use { ss ->
            ss.reuseAddress = true
            ss.bind(InetSocketAddress(PORT), 16)
            while (true) {
                val s = ss.accept()
                thread(name = "bridge-in", isDaemon = true) {
                    try {
                        serve(s)
                    } catch (e: Exception) {
                        Log.i(TAG, "bridge: ${e.message}")
                    } finally {
                        runCatching { s.close() }
                    }
                }
            }
        }
    }

    private fun serve(s: Socket) {
        s.tcpNoDelay = true
        s.soTimeout = 5000
        val inp = DataInputStream(s.getInputStream())
        val out = s.getOutputStream()
        val key = ByteArray(32).also { inp.readFully(it) }
        val type = inp.readByte().toInt().toChar()
        val id = inp.readInt()
        val own = prefs.getString("key", null)?.let { Auth.parseHex(it) }
        if (own == null || !MessageDigest.isEqual(own, key)) {
            out.write(0)
            out.flush()
            return
        }
        when (type) {
            'C' -> {
                accept(out)
                runControl(s, inp, out)
            }
            'V', 'A' -> Socket().use { local ->
                local.tcpNoDelay = true
                local.connect(InetSocketAddress(LOCAL, if (type == 'V') Proto.VIDEO_PORT else Proto.AUDIO_PORT), 2000)
                accept(out)
                s.soTimeout = 0
                pipe(s, inp, out, local)
            }
            'P' -> waiting.remove(id)?.use { web ->
                accept(out)
                s.soTimeout = 0
                pipe(s, inp, out, web)
            }
        }
    }

    private fun accept(out: OutputStream) {
        out.write(1)
        out.flush()
    }

    private fun runControl(s: Socket, inp: InputStream, out: OutputStream) {
        val c = Control(s, out)
        val old = control
        control = c
        runCatching { old?.socket?.close() }
        s.soTimeout = 8000 // ПК шлёт ping каждые 2 с
        try {
            val lines = inp.bufferedReader()
            while (true) {
                val line = lines.readLine() ?: break
                when {
                    line == "ping" -> c.send("pong")
                    line.startsWith("start ") -> {
                        Auth.set(line.removePrefix("start "))
                        app.startActivity(Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                        c.send("ok")
                    }
                }
            }
        } finally {
            if (control === c) control = null
        }
    }

    /** Две трубы; закрытие любой стороны закрывает обе. */
    private fun pipe(a: Socket, aIn: InputStream, aOut: OutputStream, b: Socket) {
        val back = thread(name = "bridge-pipe", isDaemon = true) {
            copy(b.getInputStream(), aOut)
            runCatching { a.close() }
            runCatching { b.close() }
        }
        copy(aIn, b.getOutputStream())
        runCatching { b.close() }
        runCatching { a.close() }
        back.join()
    }

    private fun copy(from: InputStream, to: OutputStream) {
        val buf = ByteArray(64 * 1024)
        try {
            while (true) {
                val n = from.read(buf)
                if (n < 0) return
                to.write(buf, 0, n)
                to.flush()
            }
        } catch (_: Exception) {
        }
    }

    // --- Панель --------------------------------------------------------------------

    private fun panelServer() {
        ServerSocket().use { ss ->
            ss.reuseAddress = true
            ss.bind(InetSocketAddress(LOCAL, PANEL_PORT), 32)
            while (true) {
                val web = ss.accept()
                web.tcpNoDelay = true
                val id = nextId.getAndIncrement()
                waiting[id] = web
                thread(name = "bridge-panel-wait", isDaemon = true) {
                    if (control?.send("panel $id") == true) Thread.sleep(5000)
                    // ПК не забрал соединение: пусть WebView попробует снова
                    waiting.remove(id)?.let { runCatching { it.close() } }
                }
            }
        }
    }

    // --- Поиск планшета, если адрес сменился ------------------------------------------

    private fun answerSearch() {
        DatagramSocket(null).use { u ->
            u.reuseAddress = true
            u.bind(InetSocketAddress(PORT))
            val buf = ByteArray(64)
            while (true) {
                val p = DatagramPacket(buf, buf.size)
                u.receive(p)
                if (String(p.data, 0, p.length) != "tableston?") continue
                val answer = "tableston!".toByteArray()
                u.send(DatagramPacket(answer, answer.size, p.address, p.port))
            }
        }
    }

    private val LOCAL: InetAddress = InetAddress.getByName("127.0.0.1")
}
