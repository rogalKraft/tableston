package de.samuel.usbcd

import android.annotation.SuppressLint
import android.app.Activity
import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.content.pm.ResolveInfo
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.graphics.Rect
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.net.http.SslError
import android.provider.Settings
import android.util.Log
import android.view.DisplayCutout
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.BaseAdapter
import android.widget.FrameLayout
import android.widget.GridView
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.security.MessageDigest
import kotlin.concurrent.thread

/**
 * Tableston: оболочка вокруг экрана ПК.
 * - режимы: панель (PhoneBox в WebView), монитор, вместе
 * - меню свайпом от правого края, список приложений Android, закрепление экрана
 *
 * [stage] – область с картинкой ПК; оболочка только меняет её размер.
 */
class Shell(private val activity: Activity, private val root: FrameLayout, private val stage: View, private val onMode: () -> Unit) {
    enum class Mode { PANEL, MONITOR, BOTH }

    /** The picture of the PC has a place on the screen. */
    val showsPicture get() = mode != Mode.PANEL

    private class App(val label: String, val icon: Drawable, val info: ResolveInfo)

    private val prefs = activity.getSharedPreferences("shell", Context.MODE_PRIVATE)
    private var chosen = Mode.entries.firstOrNull { it.name == prefs.getString("mode", null) } ?: Mode.BOTH
    /** The PC sends a picture; without one there is only the panel. The choice of before is kept. */
    private var monitor = prefs.getBoolean("monitor", true)
    private val mode get() = if (monitor) chosen else Mode.PANEL

    private val panel = WebView(activity)
    private val device = Device(activity, { js -> root.post { panel.evaluateJavascript(js, null) } }) { i -> root.post { open(i) } }
    /** The page has got the functions of the tablet; it then has no pairing screen of its own */
    private var native = prefs.getBoolean("native", true)
    private val panelNote = label(18f, Look.text).apply { gravity = Gravity.CENTER }
    private val panelBox = FrameLayout(activity).apply { setBackgroundColor(Look.back) }
    private val phone = Fit.isPhone(activity)
    private val menu = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
    /** on a phone the menu can be higher than the screen */
    private val menuBox = ScrollView(activity).apply { isVerticalScrollBarEnabled = false; addView(menu) }
    /** the hole of the camera; the picture of the PC may lie under it, what one reads and presses not */
    private var cutout: DisplayCutout? = null
    private val scrim = FrameLayout(activity).apply { setBackgroundColor(Color.argb(120, 0, 0, 0)); visibility = View.GONE }
    private val drawer = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL; visibility = View.GONE }
    private val grid = GridView(activity)
    private var apps = emptyList<App>()
    val voice = Voice(activity)
    private val keyboard = Keyboard(activity) { showKeyboard(false) }
    private var panelFailed = false

    // до init: setupDrawer() уже использует адаптер
    private val adapter = object : BaseAdapter() {
        override fun getCount() = apps.size
        override fun getItem(i: Int) = apps[i]
        override fun getItemId(i: Int) = i.toLong()
        override fun getView(i: Int, old: View?, parent: ViewGroup): View {
            val cell = old as? LinearLayout ?: LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER_HORIZONTAL
                setPadding(dp(4), dp(14), dp(4), dp(14))
                addView(ImageView(activity), LinearLayout.LayoutParams(dp(56), dp(56)))
                addView(label(14f, Look.text).apply { gravity = Gravity.CENTER; maxLines = 1 },
                    LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })
            }
            (cell.getChildAt(0) as ImageView).setImageDrawable(apps[i].icon)
            (cell.getChildAt(1) as TextView).text = apps[i].label
            return cell
        }
    }

    init {
        setupPanel()
        root.addView(panelBox)

        root.addView(keyboard.view, FrameLayout.LayoutParams(-1, dp(Keyboard.HEIGHT), Gravity.BOTTOM))

        scrim.setOnClickListener { closeOverlays() }
        menu.background = round(Look.card, 26)
        menu.setPadding(dp(12), dp(12), dp(12), dp(12))
        menu.isClickable = true
        scrim.addView(menuBox, FrameLayout.LayoutParams(dp(250), -2, Gravity.CENTER_VERTICAL or Gravity.END).apply { setMargins(0, dp(8), dp(20), dp(8)) })
        root.addView(scrim, FrameLayout.LayoutParams(-1, -1))

        setupDrawer()
        root.addView(drawer, FrameLayout.LayoutParams(-1, -1))
        root.addView(voice.view, FrameLayout.LayoutParams(-2, dp(56), Gravity.TOP or Gravity.CENTER_HORIZONTAL).apply { topMargin = dp(36) })
        root.addOnLayoutChangeListener { _, l, t, r, b, ol, ot, or, ob ->
            if (r - l != or - ol || b - t != ob - ot) root.post { layout() }
        }
        root.setOnApplyWindowInsetsListener { _, insets ->
            if (cutout != insets.displayCutout) {
                cutout = insets.displayCutout
                root.post { layout() }
            }
            insets
        }
        layout()
        loadPanel()
        Look.onChange = { root.post { restyle() } }
        Bridge.onKeyboard = { root.post { showKeyboard(keyboard.view.visibility != View.VISIBLE) } }
        // at once when it comes from an intent: takeConfig right after it must not be undone
        Bridge.onPc = { if (android.os.Looper.myLooper() == android.os.Looper.getMainLooper()) changePc() else root.post { changePc() } }
        Bridge.onPanel = { root.post { knowPanel() } }
        Bridge.reportMode(mode.name)
        Bridge.onMode = { name -> Mode.entries.firstOrNull { it.name == name }?.let { root.post { setMode(it) } } }
    }

    // --- Режимы -------------------------------------------------------------------

    fun setMode(m: Mode) {
        chosen = m
        prefs.edit().putString("mode", m.name).apply()
        closeOverlays()
        layout()
        onMode()
        Bridge.reportMode(mode.name)
    }

    fun setMonitor(on: Boolean) {
        if (on == monitor) return
        monitor = on
        prefs.edit().putBoolean("monitor", on).apply()
        closeOverlays()
        layout()
        onMode()
        Bridge.reportMode(mode.name)
    }

    /** Картинка ПК и панель уступают клавиатуре место: поле, в которое печатают, должно быть видно. */
    private fun showKeyboard(on: Boolean) {
        closeOverlays()
        keyboard.show(on)
        layout()
    }

    private fun layout() {
        // a phone with nothing but the panel can stand upright; the picture of the PC is wide
        activity.requestedOrientation = if (phone && mode == Mode.PANEL) ActivityInfo.SCREEN_ORIENTATION_FULL_USER else ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        val w = root.width
        val h = root.height
        if (w == 0 || h == 0) return
        val density = activity.resources.displayMetrics.density
        val high = dp(Fit.keyboard((h / density).toInt()))
        if (keyboard.view.layoutParams.height != high) keyboard.view.layoutParams = FrameLayout.LayoutParams(-1, high, Gravity.BOTTOM)
        val taken = if (keyboard.view.visibility == View.VISIBLE) high else 0
        // otherwise Android takes the swipe from the right edge for its own "back"
        root.systemGestureExclusionRects = listOf(Rect(w - dp(24), 0, w, h))
        val free = h - taken
        // «Вместе»: картинка ПК слева с сохранением пропорций, панель – колонкой справа
        val side = if (mode == Mode.BOTH) dp(Fit.side((w / density).toInt(), phone)) else 0
        val sh = minOf(h * (w - side) / w, free)
        val sw = if (sh == h) w else w * sh / h
        stage.layoutParams = FrameLayout.LayoutParams(sw, sh, Gravity.TOP or Gravity.START).apply {
            topMargin = (free - sh) / 2
            leftMargin = (w - side - sw) / 2
        }
        panelBox.layoutParams = FrameLayout.LayoutParams(if (mode == Mode.BOTH) side else -1, free, Gravity.TOP or Gravity.END)
        cutout.let { c ->
            val l = c?.safeInsetLeft ?: 0
            val r = c?.safeInsetRight ?: 0
            panelBox.setPadding(if (mode == Mode.PANEL) l else 0, if (mode == Mode.PANEL) c?.safeInsetTop ?: 0 else 0, r, 0)
            val edge = dp(if (phone) 16 else 40)
            drawer.setPadding(edge + l, dp(if (phone) 12 else 28) + (c?.safeInsetTop ?: 0), edge + r, 0)
            grid.numColumns = Fit.columns(((w - 2 * edge - l - r) / density).toInt())
        }
        val shown = mode != Mode.MONITOR
        panelBox.visibility = if (shown) View.VISIBLE else View.GONE
        if (shown) panel.onResume() else panel.onPause()
    }

    /** Точка (в координатах окна) принадлежит картинке ПК, а не оболочке. */
    fun stageTakes(x: Float, y: Float): Boolean {
        if (mode == Mode.PANEL || scrim.visibility == View.VISIBLE || drawer.visibility == View.VISIBLE) return false
        if (voice.view.visibility == View.VISIBLE && hit(voice.view, x, y)) return false
        if (keyboard.view.visibility == View.VISIBLE && hit(keyboard.view, x, y)) return false
        return hit(stage, x, y)
    }

    /** Клавиатура, подключённая к планшету, печатает на ПК: его картинка видна и не закрыта меню. */
    fun takesKeys() = mode != Mode.PANEL && scrim.visibility != View.VISIBLE && drawer.visibility != View.VISIBLE

    private fun hit(v: View, x: Float, y: Float) = x >= v.x && x < v.x + v.width && y >= v.y && y < v.y + v.height

    /** true = что-то было открыто и закрылось. */
    fun closeOverlays(): Boolean {
        val open = scrim.visibility == View.VISIBLE || drawer.visibility == View.VISIBLE
        scrim.visibility = View.GONE
        drawer.visibility = View.GONE
        return open
    }

    // --- Меню -------------------------------------------------------------------

    enum class Edge { RIGHT, TOP, BOTTOM }

    /**
     * Касание пальцем началось у края: возможно, это свайп оболочки или самого Android.
     * Системный свайп (шторка, кнопки) Android отбирает на полпути. Если его начало уже ушло
     * на ПК, там остаётся «зависший» жест: например, YouTube не возвращает видео на место.
     */
    fun edgeAt(x: Float, y: Float): Edge? = when {
        scrim.visibility == View.VISIBLE || drawer.visibility == View.VISIBLE -> null
        x >= root.width - dp(16) -> Edge.RIGHT
        keyboard.view.visibility == View.VISIBLE && hit(keyboard.view, x, y) -> null // быстрый набор не ждёт
        y < dp(24) -> Edge.TOP // столько же берёт себе Android
        y >= root.height - dp(24) -> Edge.BOTTOM
        else -> null
    }

    /** true = свайп от края (ПК его не увидит), false = обычный жест, null = пока неясно. */
    fun edgeSwipe(edge: Edge, dx: Float, dy: Float): Boolean? {
        val away = when (edge) {
            Edge.RIGHT -> -dx
            Edge.TOP -> dy
            Edge.BOTTOM -> -dy
        }
        val along = Math.abs(if (edge == Edge.RIGHT) dy else dx)
        return when {
            away > dp(if (edge == Edge.RIGHT) 32 else 12) && away > along -> {
                if (edge == Edge.RIGHT) openMenu()
                true
            }
            along > dp(12) -> false
            else -> null
        }
    }

    private fun openMenu() {
        menu.removeAllViews()
        if (monitor) {
            item(R.string.mode_panel, mode == Mode.PANEL) { setMode(Mode.PANEL) }
            item(R.string.mode_monitor, mode == Mode.MONITOR) { setMode(Mode.MONITOR) }
            item(R.string.mode_both, mode == Mode.BOTH) { setMode(Mode.BOTH) }
            menu.addView(View(activity).apply { setBackgroundColor(Look.line) }, LinearLayout.LayoutParams(-1, dp(1)).apply {
                topMargin = dp(8); bottomMargin = dp(8)
            })
        }
        item(R.string.dictate, false) { closeOverlays(); voice.start() }
        item(R.string.keyboard, keyboard.view.visibility == View.VISIBLE) { showKeyboard(keyboard.view.visibility != View.VISIBLE) }
        item(R.string.apps, false) { openDrawer() }
        item(if (pinned()) R.string.unpin else R.string.pin, pinned()) {
            closeOverlays()
            if (pinned()) activity.stopLockTask() else activity.startLockTask()
        }
        scrim.visibility = View.VISIBLE
        menuBox.scrollTo(0, 0)
        menuBox.translationX = dp(270).toFloat()
        menuBox.animate().translationX(0f).setDuration(180).start()
    }

    private fun item(text: Int, active: Boolean, onClick: () -> Unit) {
        menu.addView(button(text, active, onClick), LinearLayout.LayoutParams(-1, dp(if (phone) 48 else 54)))
    }

    private fun button(text: Int, active: Boolean, onClick: () -> Unit) = label(17f, if (active) Look.accent else Look.text).apply {
        setText(text)
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(18), 0, dp(18), 0)
        if (active) background = round(Look.chosen, 16)
        setOnClickListener { onClick() }
    }

    private fun pinned(): Boolean =
        activity.getSystemService(ActivityManager::class.java).lockTaskModeState != ActivityManager.LOCK_TASK_MODE_NONE

    /** Новая тема: меню строится при каждом открытии, остальное перекрашиваем. */
    private fun restyle() {
        closeOverlays()
        menu.background = round(Look.card, 26)
        panelBox.setBackgroundColor(Look.back)
        panel.setBackgroundColor(Look.back)
        panelNote.setBackgroundColor(Look.back)
        panelNote.setTextColor(Look.text)
        drawer.removeAllViews()
        setupDrawer()
        voice.restyle()
        keyboard.restyle()
    }

    // --- Приложения Android --------------------------------------------------------

    private fun setupDrawer() {
        drawer.setBackgroundColor(Look.drawer)
        drawer.isClickable = true
        val head = LinearLayout(activity).apply { gravity = Gravity.CENTER_VERTICAL }
        head.addView(label(28f, Look.text).apply { setText(R.string.apps) }, LinearLayout.LayoutParams(0, -2, 1f))
        // upright, a phone has no room for all of them beside the title
        val more = if (phone) LinearLayout(activity) else head
        more.addView(button(R.string.android_settings, false) { open(Intent(Settings.ACTION_SETTINGS)) }, LinearLayout.LayoutParams(-2, dp(48)))
        more.addView(button(R.string.make_home, false) { open(Intent(Settings.ACTION_HOME_SETTINGS)) }, LinearLayout.LayoutParams(-2, dp(48)))
        head.addView(button(R.string.close, true) { closeOverlays() }, LinearLayout.LayoutParams(-2, dp(48)))
        drawer.addView(head)
        if (phone) drawer.addView(HorizontalScrollView(activity).apply { isHorizontalScrollBarEnabled = false; addView(more) })
        drawer.addView(grid.apply {
            adapter = this@Shell.adapter
            isVerticalScrollBarEnabled = false
            setOnItemClickListener { _, _, i, _ ->
                val a = apps[i].info.activityInfo
                open(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setClassName(a.packageName, a.name))
            }
        }, LinearLayout.LayoutParams(-1, 0, 1f).apply { topMargin = dp(18) })
    }

    private fun openDrawer() {
        closeOverlays()
        drawer.visibility = View.VISIBLE
        val pm = activity.packageManager
        thread(name = "apps") {
            val list = pm.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
                .filter { it.activityInfo.packageName != activity.packageName }
                .map { App(it.loadLabel(pm).toString(), it.loadIcon(pm), it) }
                .sortedBy { it.label.lowercase() }
            activity.runOnUiThread { apps = list; adapter.notifyDataSetChanged() }
        }
    }

    private fun open(i: Intent) {
        // закреплённый экран не пускает другие приложения
        if (pinned()) activity.stopLockTask()
        closeOverlays()
        try {
            activity.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (e: Exception) {
            Log.w(TAG, "start ${i.component}", e)
        }
    }

    // --- Панель PhoneBox -------------------------------------------------------------

    /**
     * Адрес панели и отпечаток сертификата приходят с ПК через ".Connect" –
     * его может открыть только adb-shell (см. Auth).
     */
    fun takeConfig(intent: Intent?) {
        if (intent?.component?.className?.endsWith(".Connect") != true) return
        val url = intent.getStringExtra("panel_url") ?: return
        val pin = intent.getStringExtra("panel_pin") ?: return
        if (!url.startsWith("https://") || pin.length != 64) return
        prefs.edit().putString("url", url).putString("pin", pin.lowercase()).apply()
        Bridge.changeChosen { it.copy(url = url, pin = pin.lowercase()) }
        loadPanel()
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun setupPanel() {
        panel.setBackgroundColor(Look.back)
        panel.settings.javaScriptEnabled = true
        panel.settings.domStorageEnabled = true
        panel.settings.allowFileAccess = false
        panel.settings.allowContentAccess = false
        CookieManager.getInstance().setAcceptCookie(true)
        if (native) panel.addJavascriptInterface(device, "Android")
        panel.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(v: WebView, r: WebResourceRequest): Boolean =
                r.isForMainFrame && !samePanel(r.url.toString())

            override fun onReceivedSslError(v: WebView, h: SslErrorHandler, e: SslError) {
                val der = e.certificate.x509Certificate?.encoded
                val sha = der?.let { MessageDigest.getInstance("SHA-256").digest(it).joinToString("") { b -> "%02x".format(b) } }
                if (sha != null && sha == prefs.getString("pin", null) && samePanel(e.url)) h.proceed() else h.cancel()
            }

            override fun shouldInterceptRequest(v: WebView, r: WebResourceRequest): WebResourceResponse? = device.icon(r) ?: device.fromPc(r)

            override fun onPageStarted(v: WebView, url: String?, icon: android.graphics.Bitmap?) {
                panelFailed = false
                tellKey()
            }

            override fun onPageCommitVisible(v: WebView, url: String?) = tellKey()

            override fun onReceivedError(v: WebView, r: WebResourceRequest, e: WebResourceError) {
                if (!r.isForMainFrame) return
                panelFailed = true
                note(R.string.panel_offline)
                root.removeCallbacks(retry)
                root.postDelayed(retry, 2000)
            }

            override fun onPageFinished(v: WebView, url: String?) {
                tellKey()
                if (panelFailed) return
                // the note goes when the panel has let us in (see pair)
                pairChecks = 0
                root.removeCallbacks(pair)
                root.post(pair)
            }
        }
        Bridge.onPanelCode = { code -> root.post { enterCode(code) } }
        panelBox.addView(panel, FrameLayout.LayoutParams(-1, -1))
        panelNote.setBackgroundColor(Look.back)
        panelBox.addView(panelNote, FrameLayout.LayoutParams(-1, -1))
    }

    private val retry = Runnable { loadPanel() }

    /**
     * Панель другого ПК живёт по тому же адресу планшета: у неё другой сертификат и свой сеанс.
     * Сеанс прежнего ПК откладывается, чтобы не входить заново.
     */
    private fun changePc() {
        // nobody may press a key of the previous PC any more
        note(R.string.panel_offline)
        panel.stopLoading()
        val cookies = CookieManager.getInstance()
        val url = prefs.getString("url", null)
        val old = Bridge.pcs().firstOrNull { it.pin.isNotEmpty() && it.pin == prefs.getString("pin", null) }
        if (url != null && old != null) Bridge.change(old) { it.copy(cookies = cookies.getCookie(url).orEmpty()) }
        cookies.removeAllCookies {
            // read only now: address and certificate may have come in meanwhile
            val pc = Bridge.chosenPc() ?: return@removeAllCookies
            val to = pc.url.ifEmpty { url ?: return@removeAllCookies }
            pc.cookies.split("; ").filter { it.contains('=') }.forEach { cookies.setCookie(to, "$it; Path=/; Secure; HttpOnly") }
            cookies.flush()
            prefs.edit().putString("url", to).putString("pin", pc.pin).apply()
            panel.clearSslPreferences()
            panel.clearCache(true) // the same addresses, but widgets and pictures of another PC
            loadPanel()
        }
    }

    // --- PhoneBox пускает новую панель только по одноразовому коду. Его выдаёт ПК по нашему
    // --- соединению, и панель отдаёт его сама: экран PhoneBox с полем для кода не показывается.
    private var pairChecks = 0
    private var refused = 0
    private val pair: Runnable = object : Runnable {
        override fun run() {
            panel.evaluateJavascript(SESSION) { said ->
                val answer = said.trim('"').split('|')
                var next = 400L
                when (answer[0]) {
                    "in" -> {
                        pairChecks = 0
                        refused = 0
                        next = 60_000L // вход могли отозвать
                        // paired: from now on with the functions of the tablet
                        if (!native) reload(true) else if (!panelFailed) panelNote.visibility = View.GONE
                    }
                    "out" -> {
                        answer.getOrNull(1)?.let { Bridge.report("panel pairing refused: $it") }
                        note(if (++refused > 6) R.string.panel_refused else R.string.panel_linking)
                        Bridge.askPanelCode()
                        next = 2500L
                    }
                    // no answer yet; a page that never gives one is better than none
                    else -> if (++pairChecks > 25) {
                        next = 5000L
                        if (!panelFailed) panelNote.visibility = View.GONE
                    }
                }
                root.removeCallbacks(this)
                root.postDelayed(this, next)
            }
        }
    }

    /** Only the page itself hears the key, not the frames in it (see Device). */
    private fun tellKey() {
        if (native) panel.evaluateJavascript("window.__phoneboxKey='${device.key}'", null)
    }

    private fun reload(with: Boolean) {
        native = with
        prefs.edit().putBoolean("native", with).apply()
        if (with) panel.addJavascriptInterface(device, "Android") else panel.removeJavascriptInterface("Android")
        loadPanel() // it is only there in a page loaded after that
    }

    private fun enterCode(code: String) {
        if (!code.matches(Regex("[A-Za-z0-9-]{4,16}"))) return
        panel.evaluateJavascript(
            "fetch('/agent/api/pair/browser',{method:'POST',cache:'no-store',credentials:'same-origin'," +
                "headers:{'Content-Type':'application/json','X-PhoneBox-Panel':'1'},body:JSON.stringify({code:'$code',name:'Tableston'})})" +
                ".then(r=>{if(r.ok)location.reload();else window.__tablestonNo=r.status}).catch(()=>{window.__tablestonNo='no answer'});0", null,
        )
    }

    private fun samePanel(url: String): Boolean {
        val own = prefs.getString("url", null)?.let { android.net.Uri.parse(it) } ?: return false
        val u = android.net.Uri.parse(url)
        return u.scheme == own.scheme && u.authority == own.authority
    }

    /** The chosen PC has told what its panel looks like. */
    private fun knowPanel() {
        val pc = Bridge.chosenPc()?.takeIf { it.pin.isNotEmpty() && it.url.isNotEmpty() } ?: return
        val same = pc.pin == prefs.getString("pin", null) && pc.url == prefs.getString("url", null)
        if (same && !panelFailed) return
        prefs.edit().putString("url", pc.url).putString("pin", pc.pin).apply()
        if (!same) panel.clearSslPreferences()
        root.removeCallbacks(retry)
        loadPanel()
    }

    private fun loadPanel() {
        val url = prefs.getString("url", null)
        if (url == null) note(R.string.panel_setup) else panel.loadUrl(url)
    }

    private fun note(text: Int) {
        panelNote.setText(text)
        panelNote.visibility = View.VISIBLE
    }

    /** Приложение уходит с экрана */
    fun quiet() = device.quiet()

    fun release() {
        root.removeCallbacks(retry)
        root.removeCallbacks(pair)
        Bridge.onPanelCode = null
        Bridge.onPc = null
        Bridge.onPanel = null
        Bridge.onMode = null
        Bridge.onKeyboard = null
        Look.onChange = null
        device.close()
        panel.destroy()
    }

    // --- Мелочи ----------------------------------------------------------------------

    private fun dp(v: Int) = (v * activity.resources.displayMetrics.density).toInt()

    private fun round(color: Int, radius: Int) = GradientDrawable().apply {
        setColor(color)
        cornerRadius = dp(radius).toFloat()
    }

    private fun label(size: Float, color: Int) = TextView(activity).apply {
        typeface = Fonts.get(activity, 500)
        textSize = size
        setTextColor(color)
    }

    companion object {
        private const val TAG = "Tableston"

        /**
         * Does the panel let us in? The answer to the question of the last round: "in" or "out",
         * with the reason when the last code was refused; empty while there is none or it is old.
         */
        private const val SESSION = "(()=>{const fresh=Date.now()-(window.__tablestonAt||0)<5000;const was=(fresh&&window.__tablestonIn||'')+(window.__tablestonNo?'|'+window.__tablestonNo:'');" +
            "window.__tablestonNo='';" +
            "fetch('/agent/api/browser/session',{cache:'no-store',credentials:'same-origin',headers:{'X-PhoneBox-Panel':'1'}})" +
            ".then(r=>{window.__tablestonIn=r.ok?'in':r.status===401?'out':'';window.__tablestonAt=Date.now()}).catch(()=>{window.__tablestonIn=''});return was})()"
    }
}
