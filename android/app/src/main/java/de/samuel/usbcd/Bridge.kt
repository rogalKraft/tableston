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
 *   C – управление: строки ping, start <token>, mode <режим>, theme <цвета>, lang <ru|en>, pc <имя>, panel <отпечаток сертификата панели>, keyboard; отсюда уходят app <номер сборки> <устройство>, kind <phone|tablet>, version <версия>, mode <режим>, pong, ok, pair, panel <номер>, host <номер>, run <команда>, key <Ctrl…> <клавиша> <символ>
 *   V, A – картинка и звук: передаются локальному StreamServer
 *   P – ответ на panel <номер>: труба от WebView к PhoneBox на ПК
 *   R – ответ на voice <номер> и hear <номер> (без печати на ПК): длина (4 байта) и запись WAV; потом строка said или unsaid
 *   T – ПК забирает планшет себе (кнопка в его окне)
 *   U – новая версия приложения: длина (4 байта) и APK; второй байт 1 – принято (см. Updater)
 * Ключ приходит только через ".Connect", который может открыть лишь adb-shell.
 */
object Bridge {
    const val PORT = 27190
    /** Ответ вместо 1: ключ знаком, но планшет сейчас у другого ПК */
    private const val OTHER_PC = 2
    private const val MAX_APK = 100_000_000L
    private const val PANEL_PORT = 8767
    /** Служба для виджетов iCUE (bridge/src/host.rs) */
    private const val HOST_PORT = 8768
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
    /** Соединения панели и виджетов (местная половина) с выбранным ПК */
    private val pages = ConcurrentHashMap.newKeySet<Socket>()
    /** Действующие потоки картинки и звука */
    private val streams = ConcurrentHashMap<Char, Pair<Socket, Socket>>()
    private val nextId = AtomicInteger(1)
    /** Записи, которые ПК ещё не забрал, и ответы на них */
    private val recordings = ConcurrentHashMap<Int, ByteArray>()
    private val answers = ConcurrentHashMap<Int, java.util.concurrent.SynchronousQueue<String>>()

    private val prefs get() = app.getSharedPreferences("bridge", Context.MODE_PRIVATE)

    /** Строка для журнала моста на ПК. */
    fun report(text: String) {
        thread(name = "bridge-log") { control?.send("log " + text.replace('\n', ' ').take(300)) }
    }

    /** Режим планшета (Shell.Mode): ПК показывает его в своём окне и может сменить */
    @Volatile var onMode: ((String) -> Unit)? = null
    @Volatile private var mode = ""

    fun reportMode(name: String) {
        mode = name
        thread(name = "bridge-mode") { control?.send("mode $name") }
    }

    /** Одноразовый код PhoneBox для панели, ответ на [askPanelCode] */
    @Volatile var onPanelCode: ((String) -> Unit)? = null

    fun askPanelCode() {
        thread(name = "bridge-pair") { control?.send("pair") }
    }

    /** Команда на ПК по имени; что она делает, записано там (actions.json). */
    fun run(action: String) {
        thread(name = "bridge-run") { control?.send("run $action") }
    }

    /** Клавиши уходят строго по порядку */
    private val keys = java.util.concurrent.Executors.newSingleThreadExecutor()

    /** Клавиша экранной клавиатуры, см. bridge/src/keys.rs */
    fun key(mods: String, vk: Int, char: Int) {
        keys.execute { control?.send("key $mods $vk $char") }
    }

    /** Кнопка на панели: показать или спрятать экранную клавиатуру */
    @Volatile var onKeyboard: (() -> Unit)? = null

    /** Готов ли ПК распознавать: ok или причина (no-engine, no-model). Ответ на [askVoice] */
    @Volatile var onVoice: ((String) -> Unit)? = null

    fun askVoice() {
        thread(name = "bridge-voice") { control?.send("voice?") }
    }

    class NoText(val reason: String) : Exception(reason)

    /** Распознаёт запись на ПК и, если [typed], печатает там текст; ошибка – [NoText] с причиной. Не вызывать в UI-потоке. */
    fun transcribe(wav: ByteArray, typed: Boolean = true): Result<String> {
        val id = nextId.getAndIncrement()
        val answer = java.util.concurrent.SynchronousQueue<String>()
        recordings[id] = wav
        answers[id] = answer
        try {
            if (control?.send("${if (typed) "voice" else "hear"} $id") != true) return Result.failure(NoText("no-pc"))
            val a = answer.poll(70, java.util.concurrent.TimeUnit.SECONDS) ?: return Result.failure(NoText(""))
            return if (a.startsWith("+")) Result.success(a.drop(1)) else Result.failure(NoText(a.drop(1)))
        } finally {
            recordings.remove(id)
            answers.remove(id)
        }
    }

    /** Что страница панели показывает службе на ПК; так же считает link.rs */
    fun panelKey(): String = panelKeyOf(prefs.getString("key", "").orEmpty())

    fun panelKeyOf(key: String): String =
        MessageDigest.getInstance("SHA-256").digest("tableston-panel:$key".toByteArray()).joinToString("") { "%02x".format(it) }

    fun takeKey(intent: Intent?) {
        if (intent?.component?.className?.endsWith(".Connect") != true) return
        val key = intent.getStringExtra("bridge_key") ?: return
        intent.removeExtra("bridge_key")
        if (Auth.parseHex(key) != null) choose(key)
    }

    // --- Несколько ПК -------------------------------------------------------------------

    /** Выбран другой ПК: Shell берёт адрес его панели и сеанс в ней */
    @Volatile var onPc: ((Pc) -> Unit)? = null

    /** ПК назвал отпечаток своей панели */
    @Volatile var onPanel: (() -> Unit)? = null
    private const val PANEL_URL = "https://127.0.0.1:$PANEL_PORT/panel/"

    private val chosen get() = prefs.getString("key", null)

    /** Все известные; от версий, знавших один ПК, остался только ключ */
    fun pcs(): List<Pc> = Pc.read(prefs.getString("pcs", "").orEmpty()).ifEmpty { listOfNotNull(chosen?.let { Pc(it) }) }

    fun isChosen(pc: Pc) = pc.key == chosen

    fun chosenPc() = pcs().firstOrNull { isChosen(it) }

    @Synchronized
    private fun change(key: String, how: (Pc) -> Pc) {
        prefs.edit().putString("pcs", Pc.write(Pc.change(pcs(), key, how))).apply()
    }

    fun changeChosen(how: (Pc) -> Pc) {
        chosen?.let { change(it, how) }
    }

    fun change(pc: Pc, how: (Pc) -> Pc) = change(pc.key, how)

    /** Теперь планшет принадлежит этому ПК. Прежнему связь обрывается, новый позвонит сам за пару секунд. */
    fun choose(key: String) {
        val same = key == chosen
        change(key) { it }
        if (same) return
        prefs.edit().putString("key", key).apply()
        // панель держит соединения открытыми: без этого она и дальше работала бы на прежнем ПК
        waiting.clear()
        pages.forEach { runCatching { it.close() } }
        pages.clear()
        pcs().firstOrNull { it.key == key }?.let { onPc?.invoke(it) }
        thread(name = "bridge-switch") {
            runCatching { control?.socket?.close() }
            for (s in streams.values) {
                runCatching { s.second.close() }
                runCatching { s.first.close() }
            }
        }
    }

    /** Выбранный ПК забыть нельзя: планшет остался бы ничей. */
    @Synchronized
    fun forget(pc: Pc) {
        if (!isChosen(pc)) prefs.edit().putString("pcs", Pc.write(pcs().filter { it.key != pc.key })).apply()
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
        forever("bridge-panel") { outServer(PANEL_PORT, "panel") }
        forever("bridge-host") { outServer(HOST_PORT, "host") }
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
            val other = pcs().firstOrNull { p -> Auth.parseHex(p.key)?.let { MessageDigest.isEqual(it, key) } == true }
            if (other != null && type == 'T') {
                accept(out)
                choose(other.key)
                return
            }
            out.write(if (other != null) OTHER_PC else 0)
            out.flush()
            return
        }
        when (type) {
            'T' -> accept(out) // уже его
            'C' -> {
                accept(out)
                runControl(s, inp, out)
            }
            'V', 'A' -> Socket().use { local ->
                // выдернутый кабель и пропавший Wi-Fi старое соединение не закрывают, а StreamServer
                // обслуживает только одно: новое вытесняет старое
                // (закрытие в стороне: у мёртвого TLS-соединения оно само может зависнуть)
                // Местную половину закрываем сразу и первой: без этого поток звука, у которого, в отличие
                // от картинки, нет своего сторожа, вечно ждал данных от пропавшего соединения
                streams.put(type, s to local)?.let { (remote, near) ->
                    runCatching { near.close() }
                    thread(name = "bridge-drop") { runCatching { remote.close() } }
                }
                local.tcpNoDelay = true
                local.connect(InetSocketAddress(LOCAL, if (type == 'V') Proto.VIDEO_PORT else Proto.AUDIO_PORT), 2000)
                accept(out)
                s.soTimeout = 0
                pipe(s, inp, out, local)
            }
            'R' -> recordings.remove(id)?.let { wav ->
                accept(out)
                out.write(java.nio.ByteBuffer.allocate(4).putInt(wav.size).array())
                out.write(wav)
                out.flush()
                s.soTimeout = 5000
                inp.read() // ПК закроет соединение, когда всё прочитает
            }
            'U' -> {
                accept(out)
                s.soTimeout = 15000
                val size = inp.readInt().toLong()
                if (size !in 1..MAX_APK) return
                Updater.install(app, inp, size)
                accept(out) // принято целиком; дальше решает система
            }
            'P' -> waiting.remove(id)?.use { web ->
                try {
                    accept(out)
                    s.soTimeout = 0
                    pipe(s, inp, out, web)
                } finally {
                    pages.remove(web)
                }
            }
        }
    }

    private fun accept(out: OutputStream) {
        out.write(1)
        out.flush()
    }

    /** app <versionCode> <производитель>|<модель>|<имя>: ПК решает по ней, нужно ли обновление. */
    private fun whoAmI(): String {
        val code = app.packageManager.getPackageInfo(app.packageName, 0).longVersionCode
        val name = runCatching { android.provider.Settings.Global.getString(app.contentResolver, "device_name") }.getOrNull()
        val clean = { s: String? -> s.orEmpty().replace(Regex("[|\\p{Cntrl}]"), " ").take(48) }
        return "app $code ${clean(android.os.Build.MANUFACTURER)}|${clean(android.os.Build.MODEL)}|${clean(name)}"
    }

    private fun runControl(s: Socket, inp: InputStream, out: OutputStream) {
        val c = Control(s, out)
        val old = control
        control = c
        runCatching { old?.socket?.close() }
        c.send(whoAmI())
        c.send("version ${app.packageManager.getPackageInfo(app.packageName, 0).versionName}")
        c.send("kind ${if (Fit.isPhone(app)) "phone" else "tablet"}")
        if (mode.isNotEmpty()) c.send("mode $mode")
        s.soTimeout = 8000 // ПК шлёт ping каждые 2 с
        try {
            val lines = inp.bufferedReader()
            while (true) {
                val line = lines.readLine() ?: break
                when {
                    line == "ping" -> c.send("pong")
                    line.startsWith("voice ") -> onVoice?.invoke(line.drop(6))
                    line.startsWith("pc ") -> changeChosen { it.copy(name = line.drop(3).take(40)) }
                    line.startsWith("panel ") -> line.drop(6).takeIf { it.length == 64 }?.let { pin ->
                        changeChosen { it.copy(url = PANEL_URL, pin = pin.lowercase()) }
                        onPanel?.invoke()
                    }
                    line.startsWith("code ") -> onPanelCode?.invoke(line.drop(5))
                    line == "keyboard" -> onKeyboard?.invoke()
                    line.startsWith("theme ") -> Look.take(line.drop(6))
                    line.startsWith("lang ") -> Words.take(line.drop(5))
                    line.startsWith("mode ") -> onMode?.invoke(line.drop(5))
                    // said <номер> <текст> | unsaid <номер>
                    line.startsWith("said ") || line.startsWith("unsaid ") -> {
                        val p = line.split(' ', limit = 3)
                        val text = (if (p[0] == "said") "+" else "-") + p.getOrElse(2) { "" }
                        answers[p[1].toIntOrNull() ?: -1]?.offer(text, 1, java.util.concurrent.TimeUnit.SECONDS)
                    }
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

    /** Локальный порт, соединения с которого ПК забирает к себе: PhoneBox или служба виджетов. */
    private fun outServer(port: Int, name: String) {
        ServerSocket().use { ss ->
            ss.reuseAddress = true
            ss.bind(InetSocketAddress(LOCAL, port), 32)
            while (true) {
                val web = ss.accept()
                web.tcpNoDelay = true
                val id = nextId.getAndIncrement()
                pages.add(web)
                waiting[id] = web
                thread(name = "bridge-panel-wait", isDaemon = true) {
                    if (control?.send("$name $id") == true) Thread.sleep(5000)
                    // ПК не забрал соединение: пусть WebView попробует снова
                    waiting.remove(id)?.let { pages.remove(it); runCatching { it.close() } }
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
