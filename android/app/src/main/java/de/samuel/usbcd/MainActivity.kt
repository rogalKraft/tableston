package de.samuel.usbcd

import android.Manifest
import android.app.Activity
import android.content.res.Configuration
import android.hardware.display.DisplayManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.Display
import android.view.Gravity
import android.view.KeyEvent
import android.view.InputDevice
import android.view.MotionEvent
import android.view.PointerIcon
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.TextView

/**
 * Vollbild-Anzeige für den PC-Bildschirm.
 * - wählt den höchsten Display-Modus (Auflösung, dann Bildrate)
 * - setzt die Helligkeit (Standard 100 %, vom PC aus änderbar)
 * - meldet dem PC Auflösung, Bildrate und Decoder-Fähigkeiten
 */
class MainActivity : Activity(), SurfaceHolder.Callback {
    private lateinit var surfaceView: SurfaceView
    /** verlustfreies Standbild vom PC, liegt über dem Video bis zum nächsten Videobild */
    private lateinit var stillView: ImageView
    /** Entpacken der Standbilder – nie im UI- oder Lese-Thread */
    private val stillDecode = java.util.concurrent.Executors.newSingleThreadExecutor()
    private lateinit var loading: LoadingScreen
    private lateinit var mode: Display.Mode
    private var server: StreamServer? = null
    private var decoder: VideoDecoder? = null
    private var input: InputForwarder? = null
    private var camera: TabletCamera? = null
    /** Drehung des Displays in Grad – für die Webcam (Bild aufrecht halten) */
    @Volatile private var rotationDeg = 0
    private lateinit var statsView: TextView
    private val ui = Handler(Looper.getMainLooper())
    /** Videobild ist sichtbar (kein Warte-/Verbindungsbildschirm) */
    @Volatile private var showingVideo = false
    /** Verbindung zum PC steht (Monitorbetrieb) */
    @Volatile private var streaming = false
    /** Connected, but the PC wants no picture on the tablet: only panel, sound and webcam */
    @Volatile private var withoutPicture = false
    /** Lautstärketasten an den PC geben (Schalter im Tableston-Menü, nur mit Ton) */
    @Volatile private var volumeKeys = false
    /** Sendet Lautstärketasten – nie im UI-Thread */
    private val keyOut = java.util.concurrent.Executors.newSingleThreadExecutor()
    private lateinit var volumePill: VolumePill
    private lateinit var dnd: TabletDnd
    /** Картинка ПК и всё, что лежит прямо на ней */
    private lateinit var stage: FrameLayout
    private lateinit var shell: Shell
    /** Без него Wi-Fi планшета засыпает между кадрами и задержка скачет */
    private val wifiLock by lazy {
        applicationContext.getSystemService(android.net.wifi.WifiManager::class.java)
            .createWifiLock(android.net.wifi.WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "Tableston")
            .apply { setReferenceCounted(false) }
    }

    override fun attachBaseContext(base: android.content.Context) {
        super.attachBaseContext(base)
        Words.config(base)?.let { applyOverrideConfiguration(it) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Look.load(this)
        Words.onChange = { runOnUiThread { if (!isDestroyed) recreate() } }
        // порт один: второй экземпляр сменяет первый
        live?.takeIf { it !== this }?.let { it.server?.stop(); it.finishAndRemoveTask() }
        live = this
        CrashLog.install(this)
        Bridge.start(this)
        Bridge.takeKey(intent)
        Auth.takeFrom(intent)
        // Rest eines abgebrochenen Laufs zurücknehmen; der PC schaltet bei Bedarf neu ein
        dnd = TabletDnd(this).also { it.release() }

        @Suppress("DEPRECATION")
        val disp: Display = if (Build.VERSION.SDK_INT >= 30) display!! else windowManager.defaultDisplay
        mode = DisplayInfo.bestMode(disp)
        applyWindowSettings()

        val (w, h) = DisplayInfo.landscapeSize(mode)
        val decoders = mapOf(
            "hevc" to DisplayInfo.findDecoder(DisplayInfo.MIME_HEVC, w, h),
            "avc" to DisplayInfo.findDecoder(DisplayInfo.MIME_AVC, w, h),
        )
        val modes = DisplayInfo.decoderModes(w, h)
        Log.i(TAG, "Modus ${mode.modeId}: ${w}x$h @ ${mode.refreshRate} Hz, Decoder: $decoders, Stufen: $modes")

        surfaceView = SurfaceView(this)
        surfaceView.holder.setFixedSize(w, h)
        surfaceView.holder.addCallback(this)

        val window = FrameLayout(this)
        window.setBackgroundColor(Color.BLACK)
        val root = FrameLayout(this)
        stage = root
        window.addView(stage, FrameLayout.LayoutParams(-1, -1))
        root.addView(surfaceView, FrameLayout.LayoutParams(-1, -1))
        stillView = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_XY
            visibility = View.GONE
        }
        root.addView(stillView, FrameLayout.LayoutParams(-1, -1))
        loading = LoadingScreen(this, mode, ui,
            onShow = { showingVideo = false; letGo(); hideStill(); updatePointer() },
            onHide = { showingVideo = true; updatePointer() })
        root.addView(loading.view, FrameLayout.LayoutParams(-1, -1))
        statsView = TextView(this).apply {
            typeface = Fonts.get(this@MainActivity, 500)
            textSize = 13f
            setTextColor(Color.WHITE)
            setLineSpacing(0f, 1.2f)
            setPadding(dp(12), dp(8), dp(12), dp(8))
            background = android.graphics.drawable.GradientDrawable().apply {
                cornerRadius = dp(10).toFloat()
                setColor(Color.argb(150, 0, 0, 0))
            }
            visibility = View.GONE
        }
        root.addView(statsView, FrameLayout.LayoutParams(-2, -2, Gravity.TOP or Gravity.START).apply {
            leftMargin = dp(16); topMargin = dp(16)
        })
        volumePill = VolumePill(this).apply { visibility = View.GONE }
        root.addView(volumePill, FrameLayout.LayoutParams(dp(280), dp(64), Gravity.TOP or Gravity.CENTER_HORIZONTAL).apply {
            topMargin = dp(24)
        })
        setContentView(window)
        shell = Shell(this, window, stage) { tellVisible() }
        shell.takeConfig(intent)
        loading.showWaiting()

        val dec = VideoDecoder(decoders, modes.map { it.name }.toSet()) { runOnUiThread { loading.hide() } }
        dec.reporter = { type, payload -> server?.send(type, payload) }
        decoder = dec
        val appVersion = try {
            packageManager.getPackageInfo(packageName, 0).longVersionCode
        } catch (e: Exception) {
            0L
        }
        val dm = resources.displayMetrics
        val hello = DisplayInfo.helloJson(
            mode, dm.densityDpi, decoders, DisplayInfo.deviceName(this), modes, appVersion, dm.xdpi, dm.ydpi,
        )
        server = StreamServer(
            hello, dec,
            onState = { connected, info ->
                runOnUiThread {
                    streaming = connected
                    withoutPicture = false
                    dnd.setActive(connected)
                    if (connected) {
                        tellVisible()
                        unsupportedShown = false
                        loading.showConnecting(info)
                    } else if (!unsupportedShown) {
                        loading.showWaiting() // der Hinweis „nicht unterstützt“ bleibt stehen
                    }
                }
            },
            onSettings = { s -> runOnUiThread { applySettings(s) } },
            onBlocked = { blocked -> runOnUiThread { if (blocked) loading.showBlocked() else loading.showWaiting() } },
            onCamera = { j -> camera?.control(j) },
            onVolume = { j -> runOnUiThread { showVolume(j) } },
            onUnsupported = { runOnUiThread { showUnsupported() } },
            onStill = { data, gen -> showStill(data, gen) },
            onStillHide = { runOnUiThread { hideStill() } },
            selfTest = { SelfTest.message(applicationContext, decoders) },
            onPresses = { n -> runOnUiThread { measurePresses(n) } },
            onSelfTestSent = { CrashLog.clear(applicationContext) },
        ).also { it.start() }
        updateRotation()
        getSystemService(DisplayManager::class.java)?.registerDisplayListener(displayListener, ui)
        // Webcam: die Selfie-Kamera oder die am PC gewählte, nur solange der PC sie anfordert
        camera = TabletCamera(
            this,
            send = { type, payload -> server?.send(type, payload) ?: false },
            askPermission = { runOnUiThread { requestPermissions(arrayOf(Manifest.permission.CAMERA), REQ_CAMERA) } },
            displayRotation = { rotationDeg },
        )
        input = InputForwarder { type, payload -> server?.send(type, payload) ?: false }
    }

    private var inFront = false

    /** Nobody sees the picture: the PC need not capture and encode it. */
    private fun tellVisible() {
        val seen = inFront && shell.showsPicture
        if (!keyOut.isShutdown) keyOut.execute { server?.send(Proto.T_VISIBLE, byteArrayOf(if (seen) 1 else 0)) }
    }

    // --- Touch und S Pen → PC ---------------------------------------------------

    private fun forward(ev: MotionEvent): Boolean {
        if (!showingVideo) return false
        // «Вместе»: картинка занимает только часть окна
        Latency.touched(ev, surfaceView.holder.surface)
        val e = MotionEvent.obtain(ev)
        e.offsetLocation(-stage.x, -stage.y)
        val taken = input?.handle(e, stage.width, stage.height) == true
        if (taken && e.getToolType(0) != MotionEvent.TOOL_TYPE_FINGER && !InputForwarder.isMouse(e)) watchPen(e) else e.recycle()
        return taken
    }

    /** Конец жеста ПК уже не увидит: отпустить всё там, а остаток жеста ему не отдавать */
    private fun letGo() {
        input?.release()
        gestureToPc = false
    }

    /** В картинке ПК уже есть его курсор: второй, от Android, только мешал бы */
    private var pcCursor = false

    private fun updatePointer() {
        val hide = showingVideo && pcCursor && input?.enabled == true
        stage.pointerIcon = if (hide) PointerIcon.getSystemIcon(this, PointerIcon.TYPE_NULL) else null
    }

    /** Последнее событие пера, которое видел ПК, пока перо у экрана (уже в координатах картинки) */
    private var penNear: MotionEvent? = null

    /**
     * Пока перо у экрана, ПК не принимает пальцы (ладонь при рисовании). Если «перо ушло» потеряется
     * (открылось меню, экран сменился), пальцы не работали бы до переподключения. Поэтому: перо
     * поднято и секунду молчит – сообщить об уходе самим. Живое перо шлёт события постоянно.
     */
    private fun watchPen(e: MotionEvent) {
        ui.removeCallbacks(penGone)
        penNear?.recycle()
        penNear = null
        when (e.actionMasked) {
            MotionEvent.ACTION_HOVER_EXIT, MotionEvent.ACTION_CANCEL -> e.recycle()
            else -> {
                penNear = e
                val lifted = e.actionMasked in setOf(MotionEvent.ACTION_UP, MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE)
                if (lifted) ui.postDelayed(penGone, 1000)
            }
        }
    }

    private val penGone = Runnable {
        val e = penNear ?: return@Runnable
        penNear = null
        e.action = MotionEvent.ACTION_HOVER_EXIT
        input?.handle(e, stage.width, stage.height)
        e.recycle()
    }

    /** Жест целиком принадлежит тому, на чём начался: картинке ПК или оболочке. */
    private var gestureToPc = false
    private var hoverOnPc = false

    /** Начало касания у края, пока неясно, свайп это или обычный жест */
    private var edgeDown: MotionEvent? = null
    private var edge: Shell.Edge? = null
    private var edgeOpened = false

    override fun dispatchTouchEvent(ev: MotionEvent): Boolean {
        if (ev.actionMasked == MotionEvent.ACTION_DOWN) {
            edgeOpened = false
            edgeDown?.recycle()
            // перо не трогаем: штрих от самого края должен дойти целиком
            edge = if (ev.getToolType(0) == MotionEvent.TOOL_TYPE_FINGER && !InputForwarder.isMouse(ev)) shell.edgeAt(ev.x, ev.y) else null
            edgeDown = if (edge != null) MotionEvent.obtain(ev) else null
            if (edgeDown != null) return true
        }
        if (edgeOpened) return true // остаток свайпа никому не отдаём
        edgeDown?.let { down ->
            when (shell.edgeSwipe(edge!!, ev.x - down.x, ev.y - down.y)) {
                true -> edgeOpened = true
                false -> route(down)
                null -> when (ev.actionMasked) {
                    MotionEvent.ACTION_MOVE -> return true
                    MotionEvent.ACTION_CANCEL -> edgeOpened = true
                    else -> route(down) // простое касание у края: отдать с самого начала
                }
            }
            down.recycle()
            edgeDown = null
            if (edgeOpened) return true
        }
        return route(ev)
    }

    private fun route(ev: MotionEvent): Boolean {
        if (ev.actionMasked == MotionEvent.ACTION_DOWN) gestureToPc = shell.stageTakes(ev.x, ev.y)
        return (gestureToPc && forward(ev)) || super.dispatchTouchEvent(ev)
    }

    /** Schwebender Stift (Hover) kommt als „generisches“ Ereignis. */
    override fun dispatchGenericMotionEvent(ev: MotionEvent): Boolean {
        if (shell.stageTakes(ev.x, ev.y)) {
            hoverOnPc = ev.actionMasked != MotionEvent.ACTION_HOVER_EXIT
            return forward(ev) || super.dispatchGenericMotionEvent(ev)
        }
        if (hoverOnPc) {
            // перо ушло с картинки на панель: сообщить ПК, иначе курсор там «зависнет»
            hoverOnPc = false
            val out = MotionEvent.obtain(ev)
            out.action = MotionEvent.ACTION_HOVER_EXIT
            forward(out)
            out.recycle()
        }
        return super.dispatchGenericMotionEvent(ev)
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        // домашний экран: «Назад» только закрывает меню
        shell.closeOverlays()
    }

    // --- Lautstärketasten → Windows-Lautstärke des Tablet-Lautsprechers ------------

    override fun dispatchKeyEvent(ev: KeyEvent): Boolean {
        // боковые кнопки мыши Android присылает ещё и как «Назад» и «Вперёд»; ПК их уже получил
        if (showingVideo && ev.isFromSource(InputDevice.SOURCE_MOUSE) && ev.keyCode in setOf(KeyEvent.KEYCODE_BACK, KeyEvent.KEYCODE_FORWARD)) return true
        val soft = ev.flags and KeyEvent.FLAG_SOFT_KEYBOARD != 0
        if (!soft && input?.key(ev, showingVideo && shell.takesKeys()) == true) return true
        val key = when (ev.keyCode) {
            KeyEvent.KEYCODE_VOLUME_UP -> 1
            KeyEvent.KEYCODE_VOLUME_DOWN -> 2
            KeyEvent.KEYCODE_VOLUME_MUTE -> 3
            else -> return super.dispatchKeyEvent(ev)
        }
        // ohne Verbindung oder ausgeschaltet: normale Android-Lautstärke
        if (!volumeKeys || !(streaming || withoutPicture)) return super.dispatchKeyEvent(ev)
        // Gedrückthalten wiederholt lauter/leiser, Stumm nur einmal
        if (ev.action == KeyEvent.ACTION_DOWN && !(key == 3 && ev.repeatCount > 0)) {
            keyOut.execute { server?.send(Proto.T_VOLUME_KEY, byteArrayOf(key.toByte())) }
        }
        return true
    }

    private val hidePill = Runnable {
        volumePill.animate().alpha(0f).setDuration(200).withEndAction { volumePill.visibility = View.GONE }.start()
    }

    private fun showVolume(j: org.json.JSONObject) {
        volumePill.show(j.optInt("level", 0), j.optBoolean("muted", false))
        volumePill.animate().cancel()
        volumePill.alpha = 1f
        volumePill.visibility = View.VISIBLE
        ui.removeCallbacks(hidePill)
        ui.postDelayed(hidePill, 1500)
    }

    // --- Verlustfreie Standbilder ----------------------------------------------

    /**
     * Steht das Bild am PC still, schickt Tableston ein pixelgenaues Bild (exakte Farben, volle
     * Farbauflösung). Es wird nur gezeigt, wenn es genau die Auflösung des Displays hat
     * (1:1 aufs Panel) und seitdem kein neues Videobild kam.
     */
    private fun showStill(data: ByteArray, gen: Long) {
        try {
            stillDecode.execute {
                val bm = decodeStill(data) ?: return@execute
                runOnUiThread {
                    val srv = server
                    val (w, h) = DisplayInfo.landscapeSize(mode)
                    if (srv == null || !showingVideo || bm.width != w || bm.height != h) {
                        bm.recycle()
                        return@runOnUiThread
                    }
                    // erst als sichtbar markieren, dann prüfen: kommt gleichzeitig ein
                    // Videobild, wird das Standbild sicher wieder entfernt
                    srv.stillVisible.set(true)
                    if (srv.videoGen != gen) {
                        srv.stillVisible.set(false)
                        bm.recycle()
                        return@runOnUiThread
                    }
                    stillView.setImageBitmap(bm)
                    stillView.visibility = View.VISIBLE
                }
            }
        } catch (_: Exception) {
        }
    }

    private fun hideStill() {
        if (stillView.visibility != View.GONE) {
            stillView.visibility = View.GONE
            stillView.setImageDrawable(null)
        }
    }

    /** [Breite u32][Höhe u32][Format u8][zlib-RGBA] → Bitmap; null bei Unstimmigkeiten. */
    private fun decodeStill(data: ByteArray): android.graphics.Bitmap? {
        if (data.size < 10) return null
        val head = java.nio.ByteBuffer.wrap(data, 0, 9)
        val w = head.int
        val h = head.int
        if (head.get().toInt() != Proto.STILL_RGBA_ZLIB) return null
        if (w !in 1..8192 || h !in 1..8192) return null
        val size = w.toLong() * h * 4
        if (size > Proto.MAX_FRAME) return null
        val px = ByteArray(size.toInt())
        val inf = java.util.zip.Inflater()
        try {
            inf.setInput(data, 9, data.size - 9)
            var off = 0
            while (off < px.size && !inf.finished()) {
                val n = inf.inflate(px, off, px.size - off)
                if (n == 0 && (inf.needsInput() || inf.needsDictionary())) break
                off += n
            }
            if (off != px.size) return null
        } catch (e: Exception) {
            Log.w(TAG, "Standbild fehlerhaft", e)
            return null
        } finally {
            inf.end()
        }
        return android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888).apply {
            copyPixelsFromBuffer(java.nio.ByteBuffer.wrap(px))
        }
    }

    /** Test am PC (host/src/press.rs): dort liegt gerade ein Fenster, das bei jeder Berührung die Farbe wechselt. */
    private fun measurePresses(count: Int) {
        val (w, h) = DisplayInfo.landscapeSize(mode)
        Latency.measure(surfaceView.holder.surface, w, h, count, { down -> input?.tap(0.8f, 0.8f, down) }) { ms ->
            val j = org.json.JSONObject().put("ms", org.json.JSONArray(ms))
            keyOut.execute { server?.send(Proto.T_PRESSES, j.toString().toByteArray()) }
        }
    }

    // --- Info-Anzeige ---------------------------------------------------------

    private val statsTick = object : Runnable {
        override fun run() {
            val s = Stats.take()
            statsView.text = getString(R.string.stats_format, s.fps, s.mbit, s.decodeMs, s.usbMs, s.stream)
            ui.postDelayed(this, 1000)
        }
    }

    private fun showStats(on: Boolean) {
        ui.removeCallbacks(statsTick)
        statsView.visibility = if (on) View.VISIBLE else View.GONE
        if (on) {
            Stats.take() // Zähler zurücksetzen
            ui.postDelayed(statsTick, 1000)
            statsView.text = getString(R.string.stats_wait)
        }
    }

    // --- Webcam ------------------------------------------------------------------

    private fun updateRotation() {
        @Suppress("DEPRECATION")
        val d: Display? = if (Build.VERSION.SDK_INT >= 30) display else windowManager.defaultDisplay
        val r = (d?.rotation ?: Surface.ROTATION_0) * 90
        if (r != rotationDeg) {
            rotationDeg = r
            camera?.onRotationChanged()
        }
    }

    /**
     * Drehung um 180° (Querformat ↔ umgedrehtes Querformat) meldet Android nicht als
     * Konfigurationsänderung – nur über den DisplayListener.
     */
    private val displayListener = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(displayId: Int) {}
        override fun onDisplayRemoved(displayId: Int) {}
        override fun onDisplayChanged(displayId: Int) {
            runOnUiThread { updateRotation() }
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        updateRotation()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == Voice.REQUEST) {
            shell.voice.onPermission(grantResults.firstOrNull() == android.content.pm.PackageManager.PERMISSION_GRANTED)
        }
        if (requestCode == REQ_CAMERA) {
            camera?.onPermissionResult(grantResults.firstOrNull() == android.content.pm.PackageManager.PERMISSION_GRANTED)
        }
    }

    override fun onStart() {
        super.onStart()
        wifiLock.acquire()
        camera?.setForeground(true)
        inFront = true
        tellVisible()
    }

    override fun onStop() {
        // im Hintergrund sperrt Android die Kamera – sauber beenden
        camera?.setForeground(false)
        inFront = false
        tellVisible()
        shell.voice.stop()
        shell.quiet()
        letGo()
        if (wifiLock.isHeld) wifiLock.release()
        super.onStop()
    }

    /** Vom PC erneut gestartet (App lief schon): neues Sitzungsgeheimnis übernehmen. */
    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        Bridge.takeKey(intent)
        Auth.takeFrom(intent)
        shell.takeConfig(intent)
        shell.closeOverlays()
    }

    // --- Wartebildschirm ---------------------------------------------------------

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()

    /** Hinweis „Bild nicht unterstützt“ steht (bleibt auch nach dem Trennen) */
    private var unsupportedShown = false

    /** Kein Decoder dieses Tablets kann das Bild anzeigen – klar sagen statt schwarzem Bild. */
    private fun showUnsupported() {
        unsupportedShown = true
        loading.showUnsupported()
    }

    /** Einstellungen vom PC (Taskleisten-Menü), z. B. Helligkeit. */
    private fun applySettings(s: org.json.JSONObject) {
        if (s.has("brightness")) {
            val b = s.getDouble("brightness").toFloat().coerceIn(0.05f, 1f)
            getSharedPreferences("usbcd", MODE_PRIVATE).edit().putFloat("brightness", b).apply()
            applyWindowSettings()
        }
        // an older program on the PC does not say it and always has a monitor
        val monitor = s.optBoolean("monitor", true)
        withoutPicture = !monitor
        shell.setMonitor(monitor)
        if (s.has("input")) input?.enabled = s.getBoolean("input")
        if (s.has("cursor")) pcCursor = s.getBoolean("cursor")
        updatePointer()
        if (s.has("stats")) showStats(s.getBoolean("stats"))
        if (s.has("volume_keys")) volumeKeys = s.getBoolean("volume_keys")
        if (s.has("dnd")) dnd.setWanted(s.getBoolean("dnd"))
    }

    /** Modus, Helligkeit, Bildschirm-an, Vollbild. */
    private fun applyWindowSettings() {
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        // Beim Anstecken auch über dem Sperrbildschirm erscheinen und Display einschalten
        if (Build.VERSION.SDK_INT >= 27) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        } else {
            @Suppress("DEPRECATION")
            window.addFlags(
                WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON
            )
        }
        val lp = window.attributes
        lp.preferredDisplayModeId = mode.modeId
        lp.preferredRefreshRate = mode.refreshRate
        // Standard 100 %, über das Tableston-Menü am PC änderbar
        lp.screenBrightness = getSharedPreferences("usbcd", MODE_PRIVATE).getFloat("brightness", 1f)
        if (Build.VERSION.SDK_INT >= 30) {
            lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        } else if (Build.VERSION.SDK_INT >= 28) {
            lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
        window.attributes = lp
    }

    private fun hideSystemBars() {
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false)
            window.insetsController?.let {
                it.hide(WindowInsets.Type.systemBars())
                it.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        } else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = (View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                or View.SYSTEM_UI_FLAG_FULLSCREEN
                or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                or View.SYSTEM_UI_FLAG_LAYOUT_STABLE)
        }
    }

    override fun onResume() {
        super.onResume()
        applyWindowSettings()
        hideSystemBars()
        dnd.onResume()
        Updater.ask(this)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) hideSystemBars() else input?.releaseKeys()
    }

    override fun onDestroy() {
        if (live === this) {
            live = null
            Words.onChange = null
        }
        ui.removeCallbacks(penGone)
        ui.removeCallbacks(statsTick)
        ui.removeCallbacks(hidePill)
        dnd.release()
        shell.release()
        keyOut.shutdown()
        stillDecode.shutdown()
        server?.stop()
        server = null
        getSystemService(DisplayManager::class.java)?.unregisterDisplayListener(displayListener)
        camera?.release()
        camera = null
        super.onDestroy()
    }

    // --- Surface ---

    override fun surfaceCreated(holder: SurfaceHolder) {
        requestFrameRate(holder.surface)
        decoder?.setSurface(holder.surface)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        decoder?.setSurface(null)
    }

    /** Verhindert, dass "adaptive" Displays bei Video auf 60 Hz herunterschalten. */
    private fun requestFrameRate(s: Surface) {
        try {
            if (Build.VERSION.SDK_INT >= 31) {
                s.setFrameRate(
                    mode.refreshRate,
                    Surface.FRAME_RATE_COMPATIBILITY_DEFAULT,
                    Surface.CHANGE_FRAME_RATE_ALWAYS
                )
            } else if (Build.VERSION.SDK_INT >= 30) {
                s.setFrameRate(mode.refreshRate, Surface.FRAME_RATE_COMPATIBILITY_DEFAULT)
            }
        } catch (e: Exception) {
            Log.w(TAG, "setFrameRate", e)
        }
    }

    companion object {
        private var live: MainActivity? = null
        private const val TAG = "Tableston"
        private const val REQ_CAMERA = 7

        /** In front: right away, otherwise onResume does it. */
        fun askForUpdate() {
            live?.let { it.runOnUiThread { if (it.inFront && !it.isDestroyed) Updater.ask(it) } }
        }
    }
}
