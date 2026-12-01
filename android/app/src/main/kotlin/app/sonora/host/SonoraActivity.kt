package app.sonora.host

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.text.TextWatcher
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceView
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputConnectionWrapper
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.FrameLayout
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import androidx.core.view.WindowCompat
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

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enterEdgeToEdge()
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
    }

    override fun onResume() {
        super.onResume()
        nativeResume()
    }

    override fun onPause() {
        nativePause()
        super.onPause()
    }

    override fun onDestroy() {
        if (ActivityBridge.current?.get() === this) ActivityBridge.current = null
        super.onDestroy()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        nativeAppearance(isDark(newConfig))
    }

    /** Every touch goes to GPUI, which answers whether it took it. */
    override fun onTouchEvent(event: MotionEvent): Boolean =
        nativeMotion(event) || super.onTouchEvent(event)

    /** Hardware keys go to GPUI. Back is the system's to route, through [ActivityBridge]. */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.keyCode == KeyEvent.KEYCODE_BACK) return super.dispatchKeyEvent(event)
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

    /** Registers for back for the Activity's life, so the gesture never leaves the app unasked. */
    private fun registerBack() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        onBackInvokedDispatcher.registerOnBackInvokedCallback(
            OnBackInvokedDispatcher.PRIORITY_DEFAULT,
            OnBackInvokedCallback { ActivityBridge.back() },
        )
    }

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
    // gpui-mobile's Android IME calls the three methods below by name. The field and its input
    // connection follow its example's `GpuiInputActivity` (Apache-2.0 OR GPL-3.0-or-later), on a
    // plain Activity: the keyboard edits a one-pixel transparent field, and every edit is relayed
    // to GPUI as a composing span, a commit, a deletion or a dismissal.

    fun gpuiShowKeyboard(keyboardType: Int, session: Long) {
        runOnUiThread {
            val field = input ?: InputField(this).also { created ->
                created.alpha = 0f
                created.setPadding(0, 0, 0, 0)
                addContentView(created, ViewGroup.LayoutParams(1, 1))
                input = created
            }
            field.reset(session)
            field.inputType = when (keyboardType) {
                1 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
                2 -> InputType.TYPE_CLASS_PHONE
                3 -> InputType.TYPE_CLASS_NUMBER
                4 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
                5 -> InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL
                else -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            }
            field.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI
            field.requestFocus()
            val manager = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
            manager.restartInput(field)
            manager.showSoftInput(field, InputMethodManager.SHOW_IMPLICIT)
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
            field.reset(session)
            (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).restartInput(field)
        }
    }

    /** The one-pixel field the keyboard edits. Every change in it reaches GPUI once. */
    private inner class InputField(context: Context) : EditText(context) {
        private var session = 0L
        private var depth = 0
        private var marked = false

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

        fun reset(next: Long) {
            depth++
            text?.clear()
            marked = false
            session = next
            depth = 0
        }

        private fun endEdit() {
            if (--depth != 0) return
            val text = text ?: return
            val composing = BaseInputConnection.getComposingSpanStart(text) >= 0
            if (composing || marked || text.isNotEmpty()) {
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
            return object : InputConnectionWrapper(connection, false) {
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
                    edit { super.setComposingRegion(start, end) }

                override fun finishComposingText() = edit { super.finishComposingText() }

                override fun commitText(text: CharSequence, cursor: Int) =
                    edit { super.commitText(text, cursor) }

                override fun setSelection(start: Int, end: Int) =
                    edit { super.setSelection(start, end) }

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
                            commitText("\n", 1)
                        }
                        else -> return super.sendKeyEvent(event)
                    }
                    return true
                }

                override fun performEditorAction(action: Int): Boolean {
                    if (!live()) return false
                    if (action == EditorInfo.IME_ACTION_DONE) {
                        finishComposingText()
                        nativeIme(session, 4, "", 0, 0)
                        return true
                    }
                    return commitText("\n", 1)
                }
            }
        }
    }

    // ── the JNI seam ───────────────────────────────────────────────────────────

    private external fun nativeAttach()

    private external fun nativeResume()

    private external fun nativePause()

    private external fun nativeAppearance(dark: Boolean)

    private external fun nativeMotion(event: MotionEvent): Boolean

    private external fun nativeKey(code: Int, action: Int, meta: Int)

    private external fun nativeOpenUrl(url: String)

    internal external fun nativeBack()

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
        current?.get()?.nativeBack()
    }
}
