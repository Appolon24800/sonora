package app.sonora.host

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.text.TextUtils
import android.text.TextWatcher
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputConnectionWrapper
import android.view.inputmethod.InputMethodManager
import android.view.inputmethod.SurroundingText
import android.widget.EditText
import android.widget.FrameLayout
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import androidx.annotation.RequiresApi
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.core.view.inputmethod.EditorInfoCompat
import java.lang.ref.WeakReference

/**
 * Hosts the surface GPUI draws on. It has no UI of its own beyond a one-pixel text field the
 * keyboard types into.
 *
 * The manifest declares the configuration changes this handles, so rotation and resizing do not
 * recreate it. If Android recreates it anyway, GPUI's thread and state live on in the process, and
 * the new surface is handed to them.
 */
class SonoraActivity : Activity() {
    /** The parent for the `SurfaceView`, which fills the window behind the system bars. */
    lateinit var surfaceParent: FrameLayout
        private set

    private var input: InputField? = null
    private var keyboardType = InputType.TYPE_CLASS_TEXT
    private var autocorrect = false
    private var autocapitalize = 0
    private var suggestions = false
    private var editorAction = EditorInfo.IME_ACTION_UNSPECIFIED

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enterEdgeToEdge()
        volumeControlStream = AudioManager.STREAM_MUSIC
        surfaceParent = FrameLayout(this)
        setContentView(surfaceParent)
        val surfaceView = SurfaceView(this)
        surfaceParent.addView(
            surfaceView,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        InsetsHost.attach(surfaceParent)
        ActivityBridge.current = WeakReference(this)
        registerBack()
        recordFrameStats()
        nativeAttach()
        nativeAppearance(isDark(resources.configuration))
        SurfaceHost.attach(surfaceView)
        // A recreated Activity gets its old intent again, which was already handled.
        if (savedInstanceState == null) forwardViewIntent(intent)
    }

    /** `singleTask` delivers a link here while the Activity already exists. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        forwardViewIntent(intent)
    }

    override fun onStart() {
        super.onStart()
        ActivityBridge.current = WeakReference(this)
        nativeLifecycle(0)
    }

    override fun onResume() {
        super.onResume()
        nativeResume()
    }

    override fun onPause() {
        nativePause()
        super.onPause()
    }

    override fun onStop() {
        nativeLifecycle(1)
        super.onStop()
    }

    override fun onDestroy() {
        if (ActivityBridge.current?.get() === this) {
            ActivityBridge.current = null
            nativeLifecycle(2)
        }
        super.onDestroy()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        nativeAppearance(isDark(newConfig))
    }

    /** Every touch goes to GPUI, which answers whether it took it. */
    override fun onTouchEvent(event: MotionEvent): Boolean =
        nativeMotion(event) || super.onTouchEvent(event)

    /** GPUI handles keyboard input. Android handles back and media volume. */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        when (event.keyCode) {
            KeyEvent.KEYCODE_BACK,
            KeyEvent.KEYCODE_VOLUME_UP,
            KeyEvent.KEYCODE_VOLUME_DOWN,
            KeyEvent.KEYCODE_VOLUME_MUTE -> return super.dispatchKeyEvent(event)
        }
        if (event.action == KeyEvent.ACTION_DOWN || event.action == KeyEvent.ACTION_UP) {
            nativeKey(event.keyCode, event.action, event.metaState)
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    /** Only reached below Android 13. Later versions use [OnBackInvokedCallback]. */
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

    /** Registers for back for the Activity's life, so the gesture never leaves the app unasked. */
    private fun registerBack() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        onBackInvokedDispatcher.registerOnBackInvokedCallback(
            OnBackInvokedDispatcher.PRIORITY_DEFAULT,
            OnBackInvokedCallback { ActivityBridge.back() },
        )
    }

    /**
     * The system back action, for [ActivityBridge]. The `external` function stays `private`: Kotlin
     * mangles the JVM name of an `internal` function with the module name, which would break the
     * JNI lookup of `nativeBack` in every build variant.
     */
    internal fun systemBack() = nativeBack()

    /** Passes a link or file to the app, unless Recents is only replaying the original launch. */
    private fun forwardViewIntent(intent: Intent?) {
        val view = intent?.takeIf { it.action == Intent.ACTION_VIEW } ?: return
        if (view.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        nativeOpenUrl(view.dataString ?: return)
    }

    /** Draws behind the system bars and the cutout. The UI keeps clear using reported insets. */
    @Suppress("DEPRECATION")
    private fun enterEdgeToEdge() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowCompat.getInsetsController(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.statusBars())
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

    // ── the keyboard's text field ──────────────────────────────────────────────
    //
    // gpui-mobile's Android IME calls the methods below by name. The field and its input
    // connection follow its example's `GpuiInputActivity` (Apache-2.0 OR GPL-3.0-or-later), on a
    // plain Activity: the keyboard edits a one-pixel transparent field, and every edit is relayed
    // to GPUI as a composing span, a commit, a deletion or a dismissal.

    fun gpuiShowKeyboard(keyboardType: Int, session: Long) {
        runOnUiThread {
            val field = input ?: InputField(this).also { created ->
                created.alpha = 0f
                created.setPadding(0, 0, 0, 0)
                created.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
                addContentView(created, ViewGroup.LayoutParams(1, 1))
                input = created
            }
            field.reset(session)
            this.keyboardType = when (keyboardType) {
                1 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
                2 -> InputType.TYPE_CLASS_PHONE
                3 -> InputType.TYPE_CLASS_NUMBER
                4 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
                5 -> InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL
                else -> InputType.TYPE_CLASS_TEXT
            }
            applyEditorOptions(field)
            field.requestFocus()
            val manager = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
            manager.restartInput(field)
            manager.showSoftInput(field, InputMethodManager.SHOW_IMPLICIT)
        }
    }

    /** Receives the focused field's text assistance and return-key options from GPUI. */
    fun gpuiConfigureIme(autocorrect: Int, autocapitalize: Int, suggestions: Int, action: Int) {
        runOnUiThread {
            this.autocorrect = autocorrect != 0
            this.autocapitalize = autocapitalize
            this.suggestions = suggestions != 0
            editorAction = when (action) {
                2 -> EditorInfo.IME_ACTION_DONE
                3 -> EditorInfo.IME_ACTION_GO
                4 -> EditorInfo.IME_ACTION_NEXT
                5 -> EditorInfo.IME_ACTION_PREVIOUS
                6 -> EditorInfo.IME_ACTION_SEARCH
                7 -> EditorInfo.IME_ACTION_SEND
                else -> EditorInfo.IME_ACTION_UNSPECIFIED
            }
            val field = input ?: return@runOnUiThread
            if (applyEditorOptions(field) && field.hasFocus()) {
                getSystemService(InputMethodManager::class.java).restartInput(field)
            }
        }
    }

    /** Reports whether the current Android input connection needs to reload its options. */
    private fun applyEditorOptions(field: InputField): Boolean {
        var type = keyboardType
        if (type and InputType.TYPE_MASK_CLASS == InputType.TYPE_CLASS_TEXT) {
            if (autocorrect) type = type or InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
            if (!suggestions) type = type or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            type = type or when (autocapitalize) {
                1 -> InputType.TYPE_TEXT_FLAG_CAP_WORDS
                2 -> InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                3 -> InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS
                else -> 0
            }
        }
        var options = editorAction or EditorInfo.IME_FLAG_NO_EXTRACT_UI
        if (!suggestions) options = options or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        val changed = field.inputType != type || field.imeOptions != options
        if (field.inputType != type) field.inputType = type
        if (field.imeOptions != options) field.imeOptions = options
        return changed
    }

    /** Receives GPUI's current document and selection in UTF-16 offsets. */
    fun gpuiPublishImeState(text: String, start: Int, end: Int, composingStart: Int, composingEnd: Int) {
        runOnUiThread {
            val field = input ?: return@runOnUiThread
            if (field.hasFocus()) field.publishDocument(
                ImeDocument(text, start.coerceIn(0, text.length), end.coerceIn(0, text.length)),
                composingStart,
                composingEnd,
            )
        }
    }

    fun gpuiHideKeyboard(session: Long) {
        runOnUiThread {
            val field = input ?: return@runOnUiThread
            field.reset(session)
            val manager = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
            manager.hideSoftInputFromWindow(field.windowToken, 0)
            field.clearFocus()
        }
    }

    fun gpuiResetComposition(session: Long) {
        runOnUiThread {
            val field = input ?: return@runOnUiThread
            field.reset(session, keepDocument = true)
            (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).restartInput(field)
        }
    }

    /** The one-pixel field the keyboard edits. Every change in it reaches GPUI once. */
    private inner class InputField(context: Context) : EditText(context) {
        private var session = 0L
        private var depth = 0
        private var marked = false
        private var composingStart = -1
        private var document = ImeDocument("", 0, 0)

        init {
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence, start: Int, count: Int, after: Int) = Unit
                override fun onTextChanged(s: CharSequence, start: Int, before: Int, count: Int) = Unit
                override fun afterTextChanged(text: Editable) {
                    // Hardware keyboards edit the field directly, outside its input connection.
                    // Keyboard edits nest by depth below.
                    if (depth == 0) {
                        depth++
                        endEdit()
                    }
                }
            })
        }

        fun reset(next: Long, keepDocument: Boolean = false) {
            depth++
            text?.clear()
            marked = false
            composingStart = -1
            session = next
            if (!keepDocument) document = ImeDocument("", 0, 0)
            depth = 0
        }

        fun publishDocument(next: ImeDocument, composingStart: Int, composingEnd: Int) {
            document = next
            this.composingStart = composingStart
            getSystemService(InputMethodManager::class.java)
                .updateSelection(this, next.start, next.end, composingStart, composingEnd)
        }

        private fun endEdit() {
            if (--depth != 0) return
            val text = text ?: return
            val composing = BaseInputConnection.getComposingSpanStart(text) >= 0
            if (composing || marked || text.isNotEmpty()) {
                if (composing && !marked) composingStart = document.start
                nativeIme(
                    session,
                    if (composing) 0 else 1,
                    text.toString(),
                    maxOf(0, Selection.getSelectionStart(text)),
                    maxOf(0, Selection.getSelectionEnd(text)),
                )
                marked = composing
                if (!composing) {
                    depth++
                    text.clear()
                    depth--
                }
            }
        }

        override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
            if (keyCode == KeyEvent.KEYCODE_DEL && text.isNullOrEmpty() && !marked) {
                nativeIme(session, 3, "", 1, 0)
                return true
            }
            return super.onKeyDown(keyCode, event)
        }

        /** Back with the keyboard open closes only the keyboard, which lets this through. */
        override fun onKeyPreIme(keyCode: Int, event: KeyEvent): Boolean {
            if (keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
                nativeIme(session, 4, "", 0, 0)
            }
            return super.onKeyPreIme(keyCode, event)
        }

        override fun onCreateInputConnection(info: EditorInfo): InputConnection? {
            val connection = super.onCreateInputConnection(info) ?: return null
            info.initialSelStart = document.start
            info.initialSelEnd = document.end
            EditorInfoCompat.setInitialSurroundingText(info, document.text)
            val connectionSession = session
            fun live() = connectionSession == this@InputField.session
            fun edit(change: () -> Boolean): Boolean {
                if (!live()) return false
                depth++
                return try {
                    change()
                } finally {
                    endEdit()
                }
            }
            fun delete(before: Int, after: Int, codePoints: Boolean): Boolean {
                if (!live()) return false
                if (text.isNullOrEmpty() && !marked) {
                    nativeIme(session, if (codePoints) 3 else 2, "", before, after)
                    return true
                }
                return edit {
                    if (codePoints) connection.deleteSurroundingTextInCodePoints(before, after)
                    else connection.deleteSurroundingText(before, after)
                }
            }
            fun editComposition(start: Int, end: Int, change: (Int, Int) -> Boolean): Boolean {
                if (!live() || !marked || composingStart < 0) return false
                val localStart = start - composingStart
                val localEnd = end - composingStart
                val length = text?.length ?: 0
                if (localStart !in 0..length || localEnd !in 0..length) return false
                return edit { change(localStart, localEnd) }
            }
            return object : InputConnectionWrapper(connection, false) {
                override fun getTextBeforeCursor(length: Int, flags: Int): CharSequence? =
                    if (live()) document.before(length) else null

                override fun getTextAfterCursor(length: Int, flags: Int): CharSequence? =
                    if (live()) document.after(length) else null

                override fun getSelectedText(flags: Int): CharSequence? =
                    if (live() && document.start != document.end) document.selected() else null

                override fun getCursorCapsMode(reqModes: Int): Int =
                    if (live()) TextUtils.getCapsMode(document.text, document.start, reqModes) else 0

                @RequiresApi(Build.VERSION_CODES.S)
                override fun getSurroundingText(beforeLength: Int, afterLength: Int, flags: Int): SurroundingText? {
                    if (!live()) return null
                    val from = document.beforeStart(beforeLength)
                    val to = document.afterEnd(afterLength)
                    return SurroundingText(
                        document.text.substring(from, to),
                        document.start - from,
                        document.end - from,
                        from,
                    )
                }

                override fun beginBatchEdit(): Boolean {
                    if (!live()) return false
                    depth++
                    return super.beginBatchEdit()
                }

                override fun endBatchEdit(): Boolean {
                    if (!live()) return false
                    val result = super.endBatchEdit()
                    if (depth > 0) endEdit()
                    return result
                }

                override fun setComposingText(text: CharSequence, cursor: Int) =
                    edit { super.setComposingText(text, cursor) }

                override fun setComposingRegion(start: Int, end: Int) =
                    editComposition(start, end) { from, to -> super.setComposingRegion(from, to) }

                override fun finishComposingText() = edit { super.finishComposingText() }

                override fun commitText(text: CharSequence, cursor: Int) =
                    edit { super.commitText(text, cursor) }

                override fun setSelection(start: Int, end: Int): Boolean {
                    if (!live() || start < 0 || end < 0) return false
                    if (marked) {
                        return editComposition(start, end) { from, to -> super.setSelection(from, to) }
                    }
                    nativeIme(session, 5, "", start, end)
                    return true
                }

                override fun deleteSurroundingText(before: Int, after: Int) =
                    delete(before, after, codePoints = false)

                override fun deleteSurroundingTextInCodePoints(before: Int, after: Int) =
                    delete(before, after, codePoints = true)

                override fun sendKeyEvent(event: KeyEvent): Boolean {
                    if (!live()) return false
                    when (event.keyCode) {
                        KeyEvent.KEYCODE_DEL -> if (event.action == KeyEvent.ACTION_DOWN) {
                            deleteSurroundingText(1, 0)
                        }
                        KeyEvent.KEYCODE_ENTER -> if (event.action == KeyEvent.ACTION_DOWN) {
                            performEditorAction(EditorInfo.IME_NULL)
                        }
                        else -> return super.sendKeyEvent(event)
                    }
                    return true
                }

                override fun performEditorAction(action: Int): Boolean {
                    if (!live()) return false
                    finishComposingText()
                    nativeIme(session, 6, "", 0, 0)
                    return true
                }
            }
        }
    }

    /** The keyboard reads this snapshot while the proxy's own text only holds a composition. */
    private data class ImeDocument(val text: String, val start: Int, val end: Int) {
        fun before(length: Int): CharSequence = text.substring(beforeStart(length), start)

        fun after(length: Int): CharSequence = text.substring(end, afterEnd(length))

        fun selected(): CharSequence = text.substring(start, end)

        fun beforeStart(length: Int): Int {
            val from = start - length.coerceIn(0, start)
            return if (splitsSurrogate(from)) (from + 1).coerceAtMost(start) else from
        }

        fun afterEnd(length: Int): Int {
            val to = end + length.coerceIn(0, text.length - end)
            return if (splitsSurrogate(to)) (to - 1).coerceAtLeast(end) else to
        }

        private fun splitsSurrogate(offset: Int) =
            offset in 1 until text.length && text[offset].isLowSurrogate()
    }

    // ── the JNI seam ───────────────────────────────────────────────────────────

    private external fun nativeAttach()

    private external fun nativeResume()

    private external fun nativePause()

    /** Forwards onStart, onStop and onDestroy to GPUI. */
    private external fun nativeLifecycle(phase: Int)

    private external fun nativeAppearance(dark: Boolean)

    private external fun nativeMotion(event: MotionEvent): Boolean

    private external fun nativeKey(code: Int, action: Int, meta: Int)

    private external fun nativeOpenUrl(url: String)

    private external fun nativeBack()

    private external fun nativeIme(session: Long, kind: Int, text: String, start: Int, end: Int)

    companion object {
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
