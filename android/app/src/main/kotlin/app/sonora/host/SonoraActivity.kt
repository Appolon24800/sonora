package app.sonora.host

import android.app.Activity
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceView
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.FrameLayout
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import java.lang.ref.WeakReference

/**
 * Hosts the surface GPUI draws on and delegates software keyboard input to [KeyboardHost].
 *
 * The manifest declares the configuration changes this handles, so rotation and resizing do not
 * recreate it. If Android recreates it anyway, GPUI's thread and state live on in the process, and
 * the new surface is handed to them.
 */
class SonoraActivity : Activity() {
    /** The parent for the `SurfaceView`, which fills the window behind the system bars. */
    lateinit var surfaceParent: FrameLayout
        private set

    private lateinit var keyboard: KeyboardHost

    /** Who takes the system's back gesture. */
    internal val back by lazy { BackHost(this) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enterEdgeToEdge()
        volumeControlStream = AudioManager.STREAM_MUSIC
        surfaceParent = FrameLayout(this)
        setContentView(surfaceParent)
        val surfaceView = SurfaceView(this).apply {
            isFocusable = true
            isFocusableInTouchMode = true
        }
        surfaceParent.addView(
            surfaceView,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        SplashHost.hold(surfaceParent, surfaceView)
        keyboard = KeyboardHost(
            activity = this,
            fallbackFocusView = surfaceView,
            onIme = ::nativeIme,
            onKey = ::nativeKey,
        )
        keyboard.attach(surfaceParent)
        surfaceView.requestFocus()
        InsetsHost.attach(surfaceParent, surfaceView)
        ActivityBridge.current = WeakReference(this)
        back.hold(ActivityBridge.holdsBack)
        recordFrameStats()
        nativeAttach()
        nativeAppearance(isDark(resources.configuration))
        SurfaceHost.attach(surfaceView)
        // A recreated Activity gets its old intent again, which was already handled.
        if (savedInstanceState == null) forwardIntent(intent)
    }

    /** `singleTask` delivers a link here while the Activity already exists. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        forwardIntent(intent)
    }

    override fun onStart() {
        super.onStart()
        ActivityBridge.current = WeakReference(this)
        nativeLifecycle(0)
    }

    override fun onResume() {
        super.onResume()
        SurfaceHost.resume()
        nativeResume()
    }

    override fun onPause() {
        nativeCancelTouches()
        nativePause()
        SurfaceHost.pause()
        super.onPause()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus) nativeCancelTouches()
    }

    override fun onStop() {
        nativeLifecycle(1)
        SplashHost.skipOnReturn(this)
        super.onStop()
    }

    override fun onDestroy() {
        if (ActivityBridge.current?.get() === this) {
            ActivityBridge.current = null
            nativeLifecycle(2)
        }
        super.onDestroy()
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        PickerHost.onActivityResult(this, requestCode, data.takeIf { resultCode == RESULT_OK })
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        PickerHost.onPermissionResult(this, requestCode)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        nativeAppearance(isDark(newConfig))
    }

    /**
     * Every touch goes to GPUI before child views so cancellations cannot be dropped. Those of a
     * back gesture go to Android alone.
     */
    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        // GPUI matches the finger's movement to its own frames, so it wants every report as it
        // comes. Android would hold them for the next frame of its own.
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            window.decorView.requestUnbufferedDispatch(event)
        }
        return (!back.takes(event) && nativeMotion(event, nanos(event))) ||
            super.dispatchTouchEvent(event)
    }

    /** When the panel reported the event, to the millisecond before Android 14. */
    private fun nanos(event: MotionEvent): Long =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            event.eventTimeNanos
        } else {
            event.eventTime * 1_000_000
        }

    /** GPUI handles keyboard input. Android handles back, volume and the media buttons. */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        when (event.keyCode) {
            KeyEvent.KEYCODE_BACK,
            KeyEvent.KEYCODE_VOLUME_UP,
            KeyEvent.KEYCODE_VOLUME_DOWN,
            KeyEvent.KEYCODE_VOLUME_MUTE,
            // Android hands these to the media session, as it does while the app is off screen.
            KeyEvent.KEYCODE_HEADSETHOOK,
            KeyEvent.KEYCODE_MEDIA_PLAY,
            KeyEvent.KEYCODE_MEDIA_PAUSE,
            KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE,
            KeyEvent.KEYCODE_MEDIA_STOP,
            KeyEvent.KEYCODE_MEDIA_NEXT,
            KeyEvent.KEYCODE_MEDIA_PREVIOUS,
            KeyEvent.KEYCODE_MEDIA_REWIND,
            KeyEvent.KEYCODE_MEDIA_FAST_FORWARD -> return super.dispatchKeyEvent(event)
        }
        if (::keyboard.isInitialized && keyboard.handleHardwareKey(event)) {
            return true
        }
        if (event.action == KeyEvent.ACTION_DOWN || event.action == KeyEvent.ACTION_UP) {
            nativeKey(event.keyCode, event.action, event.metaState)
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    /** Only reached below Android 13. Later versions use [BackHost]. */
    @Deprecated("Replaced by OnBackInvokedCallback on Android 13 and later")
    override fun onBackPressed() {
        ActivityBridge.back()
    }

    /**
     * For benchmarks: launched with `--ez frame_stats true`, GPUI appends its per-frame phase
     * timings to `frame_stats.txt` in the app's external files folder, where `adb pull` reaches
     * it. It must run before GPUI's first frame, which reads the variable once per process.
     */
    private fun recordFrameStats() {
        if (!intent.getBooleanExtra("frame_stats", false)) return
        if (packageName.endsWith(".benchmark")) {
            window.attributes = window.attributes.apply {
                screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_OFF
            }
        }
        val folder = getExternalFilesDir(null) ?: return
        android.system.Os.setenv("GPUI_FRAME_STATS", "$folder/frame_stats.txt", true)
    }

    /**
     * The system back action, for [ActivityBridge]. The `external` function stays `private`: Kotlin
     * mangles the JVM name of an `internal` function with the module name, which would break the
     * JNI lookup of `nativeBack` in every build variant.
     */
    internal fun systemBack() = nativeBack()

    /**
     * Passes a link, a song or the widget's request for the player to the app, unless Recents is
     * only replaying the original launch.
     */
    private fun forwardIntent(intent: Intent?) {
        if (intent == null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        when (intent.action) {
            OPEN_PLAYER -> {
                val track = intent.sourceBounds
                nativeOpenPlayer(
                    (track?.width() ?: 0) / resources.displayMetrics.widthPixels.toFloat(),
                    MediaWidget.shape(this, track),
                )
            }
            else -> ShareHost.receive(this, intent) { nativeOpenUrl(it) }
        }
    }

    /** Draws behind the system bars and the cutout. The UI keeps clear using reported insets. */
    @Suppress("DEPRECATION")
    private fun enterEdgeToEdge() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowCompat.getInsetsController(window, window.decorView).apply {
            isAppearanceLightNavigationBars = false
            ActivityBridge.applyGestureBar(this)
            ActivityBridge.applyStatusBar(this)
        }
        window.statusBarColor = Color.TRANSPARENT
        window.navigationBarColor = Color.TRANSPARENT
        window.isNavigationBarContrastEnforced = false
        window.attributes = window.attributes.apply {
            layoutInDisplayCutoutMode = when {
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.R ->
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                else -> WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
    }

    private fun isDark(configuration: Configuration): Boolean =
        configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK ==
            Configuration.UI_MODE_NIGHT_YES

    /** GPUI can post keyboard work before the Activity finishes creating its views. */
    private fun withKeyboard(action: KeyboardHost.() -> Unit) {
        runOnUiThread {
            if (::keyboard.isInitialized) keyboard.action()
        }
    }

    fun gpuiShowKeyboard(keyboardType: Int, session: Long) =
        withKeyboard { show(keyboardType, session) }

    fun gpuiConfigureIme(autocorrect: Int, autocapitalize: Int, suggestions: Int, action: Int) =
        withKeyboard { configure(autocorrect, autocapitalize, suggestions, action) }

    /** GPUI reports the document and selection in UTF-16 offsets. */
    fun gpuiPublishImeState(text: String, start: Int, end: Int, composingStart: Int, composingEnd: Int) =
        withKeyboard { publishState(text, start, end, composingStart, composingEnd) }

    fun gpuiHideKeyboard(session: Long) = withKeyboard { hide(session) }

    fun gpuiResetComposition(session: Long) = withKeyboard { resetComposition(session) }

    private external fun nativeAttach()

    private external fun nativeResume()

    private external fun nativePause()

    /** Forwards onStart, onStop and onDestroy to GPUI. */
    private external fun nativeLifecycle(phase: Int)

    private external fun nativeAppearance(dark: Boolean)

    private external fun nativeMotion(event: MotionEvent, nanos: Long): Boolean

    private external fun nativeCancelTouches()

    private external fun nativeKey(code: Int, action: Int, meta: Int)

    private external fun nativeOpenUrl(url: String)

    /**
     * `width` is the share of the screen the tapped widget takes, and `shape` its height over its
     * width, or 0 when the cover has nothing to come out of.
     */
    private external fun nativeOpenPlayer(width: Float, shape: Float)

    private external fun nativeBack()

    private external fun nativeIme(session: Long, kind: Int, text: String, start: Int, end: Int)

    companion object {
        /** The action of an intent that opens the app on the player. */
        const val OPEN_PLAYER = "app.sonora.action.OPEN_PLAYER"

        init {
            System.loadLibrary("sonora")
        }
    }
}

/** The JNI seam for the Activity. It outlives any one Activity, as the native app does. */
internal object ActivityBridge {
    private val mainThread = Handler(Looper.getMainLooper())

    /** The Activity on screen, if any. Touched only on the main thread. */
    var current: WeakReference<SonoraActivity>? = null

    /** When the last back action was forwarded, so a key and a callback cannot both count. */
    private var lastBack = 0L

    /** Whether back has something to do in the app. Until the app says otherwise, it has. */
    var holdsBack = true
        private set

    private var showStatus = false
    private var darkIcons = false

    /** Restore the current page's policy after Android recreates the Activity. */
    fun applyStatusBar(controller: WindowInsetsControllerCompat) {
        val bars = WindowInsetsCompat.Type.statusBars()
        if (showStatus) {
            controller.isAppearanceLightStatusBars = darkIcons
            controller.show(bars)
        } else {
            controller.hide(bars)
        }
    }

    @JvmStatic
    fun statusBar(reserve: Boolean, visible: Boolean, dark: Boolean) {
        // The app first says this as it builds its first page.
        SplashHost.release()
        mainThread.post {
            showStatus = visible
            darkIcons = dark
            val changed = InsetsHost.reserveStatus != reserve
            InsetsHost.reserveStatus = reserve
            val window = current?.get()?.window ?: return@post
            applyStatusBar(WindowCompat.getInsetsController(window, window.decorView))
            if (changed) window.decorView.requestApplyInsets()
        }
    }

    /** Whether the player is on show, which hides the gesture bar. */
    private var hideGestures = false
    private val rehide = Runnable { applyBars() }

    /** By now the bar has gone. One that is still there takes its room again. */
    private val barLeft = Runnable {
        InsetsHost.barLeaves = false
        current?.get()?.window?.decorView?.requestApplyInsets()
    }

    private fun applyBars() {
        val window = current?.get()?.window ?: return
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        applyGestureBar(controller)
        applyStatusBar(controller)
    }

    /**
     * Hides or shows the gesture bar. The default behavior leaves home and back to a single swipe
     * while it is hidden, where transient bars would take the first one to show themselves.
     */
    fun applyGestureBar(controller: WindowInsetsControllerCompat) {
        val bars = WindowInsetsCompat.Type.navigationBars()
        if (hideGestures && InsetsHost.gestures) {
            controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_DEFAULT
            controller.hide(bars)
        } else {
            controller.systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.show(bars)
        }
    }

    @JvmStatic
    fun hideGestureBar(hidden: Boolean) {
        mainThread.post {
            if (hideGestures == hidden) return@post
            hideGestures = hidden
            mainThread.removeCallbacks(rehide)
            mainThread.removeCallbacks(barLeft)
            InsetsHost.barLeaves = hidden
            if (hidden) mainThread.postDelayed(barLeft, 3000)
            applyBars()
            current?.get()?.window?.decorView?.requestApplyInsets()
        }
    }

    /** Puts bars a swipe brought up over the player away again after a moment. */
    fun barsChanged(visible: Boolean) {
        mainThread.removeCallbacks(rehide)
        if (hideGestures && InsetsHost.gestures && visible) mainThread.postDelayed(rehide, 3000)
    }

    /** Says whether back has something to do in the app, or belongs to Android. */
    @JvmStatic
    fun holdBack(held: Boolean) {
        mainThread.post {
            holdsBack = held
            current?.get()?.back?.hold(held)
        }
    }

    /** Moves the app to the background, as the Home button does, without ending the Activity. */
    @JvmStatic
    fun leave() {
        mainThread.post { current?.get()?.moveTaskToBack(true) }
    }

    /** The system back action, forwarded to the app once per press. */
    fun back() {
        val now = System.currentTimeMillis()
        if (now - lastBack < 300) return
        lastBack = now
        current?.get()?.systemBack()
    }
}
