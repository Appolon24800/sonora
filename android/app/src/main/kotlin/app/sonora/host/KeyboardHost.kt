package app.sonora.host

import android.app.Activity
import android.content.Context
import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.text.SpannableStringBuilder
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.inputmethod.EditorInfoCompat

/**
 * Owns the Android IME connection for GPUI text fields.
 *
 * Uses a plain, touch-transparent [View] with a custom [BaseInputConnection] backed by a single
 * [SpannableStringBuilder] mirror of the focused document. Keeping one synchronized buffer avoids
 * `EditText`'s internal state machine and lets keyboards query surrounding text synchronously
 * between GPUI frames while reconciling asynchronous snapshots from the render thread.
 */
internal class KeyboardHost(
    private val activity: Activity,
    private val fallbackFocusView: View,
    private val onIme: (session: Long, kind: Int, text: String, start: Int, end: Int) -> Unit,
    private val onKey: (code: Int, action: Int, meta: Int) -> Unit,
) {
    private val imm: InputMethodManager
        get() = activity.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager

    private val buffer = SpannableStringBuilder()
    private val pendingStates = ArrayDeque<ImeSnapshot>()

    private var active = false
    private var session = 0L
    private var batchDepth = 0
    private var deferredSnapshot: ImeSnapshot? = null

    private var keyboardType = InputType.TYPE_CLASS_TEXT
    private var autocorrect = false
    private var autocapitalize = 0
    private var suggestions = false
    private var editorAction = EditorInfo.IME_ACTION_UNSPECIFIED
    private var appliedInputType = InputType.TYPE_NULL
    private var appliedImeOptions = EditorInfo.IME_NULL

    private val view = ImeView(activity)
    private val spanHelper = object : BaseInputConnection(view, true) {
        override fun getEditable(): Editable = buffer
    }
    private var activeConnection: ImeConnection? = null

    /** Attaches the hidden IME target to [parent] once during `Activity.onCreate`. */
    fun attach(parent: ViewGroup) {
        if (view.parent == null) {
            parent.addView(view, ViewGroup.LayoutParams(1, 1))
        }
    }

    /** Shows the software keyboard for the focused GPUI field. */
    fun show(keyboardType: Int, session: Long) {
        val wasActive = active
        active = true
        this.session = session
        batchDepth = 0
        deferredSnapshot = null
        pendingStates.clear()
        BaseInputConnection.removeComposingSpans(buffer)

        this.keyboardType = when (keyboardType) {
            1 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
            2 -> InputType.TYPE_CLASS_PHONE
            3 -> InputType.TYPE_CLASS_NUMBER
            4 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            5 -> InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL
            else -> InputType.TYPE_CLASS_TEXT
        }

        val (nextInputType, nextImeOptions) = buildEditorOptions()
        val optionsChanged = nextInputType != appliedInputType || nextImeOptions != appliedImeOptions
        appliedInputType = nextInputType
        appliedImeOptions = nextImeOptions

        if (!view.hasFocus()) {
            view.requestFocus()
        }
        if (!wasActive || optionsChanged || activeConnection == null) {
            imm.restartInput(view)
        }
        requestShowSoftInput()
    }

    /** Updates IME options (autocorrect, capitalization, suggestions, return action). */
    fun configure(autocorrect: Int, autocapitalize: Int, suggestions: Int, action: Int) {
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
        val (nextInputType, nextImeOptions) = buildEditorOptions()
        val optionsChanged = nextInputType != appliedInputType || nextImeOptions != appliedImeOptions
        appliedInputType = nextInputType
        appliedImeOptions = nextImeOptions
        if (active && optionsChanged && view.hasFocus()) {
            imm.restartInput(view)
        }
    }

    /** Reconciles GPUI's latest document snapshot (in UTF-16 offsets) with the local buffer. */
    fun publishState(
        text: String,
        selStart: Int,
        selEnd: Int,
        composingStart: Int,
        composingEnd: Int,
    ) {
        val len = text.length
        val s = selStart.coerceIn(0, len)
        val e = selEnd.coerceIn(0, len)
        val normStart = minOf(s, e)
        val normEnd = maxOf(s, e)
        val hasComp = composingStart in 0..len && composingEnd in 0..len && composingStart < composingEnd
        val incoming = ImeSnapshot(
            text = text,
            selStart = normStart,
            selEnd = normEnd,
            compStart = if (hasComp) composingStart else -1,
            compEnd = if (hasComp) composingEnd else -1,
        )
        if (batchDepth > 0) {
            deferredSnapshot = incoming
            return
        }
        applyPublishedState(incoming)
    }

    /** Clears the composing span and restarts the IME connection so no word leaks across taps. */
    fun resetComposition(session: Long) {
        this.session = session
        batchDepth = 0
        deferredSnapshot = null
        pendingStates.clear()
        if (BaseInputConnection.getComposingSpanStart(buffer) >= 0) {
            BaseInputConnection.removeComposingSpans(buffer)
            if (active && view.hasFocus()) {
                imm.restartInput(view)
            }
        }
    }

    /** Hides the software keyboard and returns view focus to the surface. */
    fun hide(session: Long) {
        active = false
        this.session = session
        batchDepth = 0
        deferredSnapshot = null
        pendingStates.clear()
        BaseInputConnection.removeComposingSpans(buffer)
        WindowCompat.getInsetsController(activity.window, view)
            .hide(WindowInsetsCompat.Type.ime())
        imm.hideSoftInputFromWindow(view.windowToken, 0)
        if (view.hasFocus()) {
            view.clearFocus()
        }
        fallbackFocusView.requestFocus()
    }

    /** Routes non-shortcut hardware typing through the active IME connection when a field is focused. */
    @Suppress("DEPRECATION")
    fun handleHardwareKey(event: KeyEvent): Boolean {
        if (!active) return false
        val connection = activeConnection ?: return false
        if (event.isCtrlPressed || event.isAltPressed || event.isMetaPressed) return false
        return when (event.keyCode) {
            KeyEvent.KEYCODE_DEL,
            KeyEvent.KEYCODE_FORWARD_DEL,
            KeyEvent.KEYCODE_ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER,
            KeyEvent.KEYCODE_DPAD_LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT,
            KeyEvent.KEYCODE_MOVE_HOME,
            KeyEvent.KEYCODE_MOVE_END -> connection.sendKeyEvent(event)
            else -> {
                val hasText = event.unicodeChar != 0 ||
                    (event.action == KeyEvent.ACTION_MULTIPLE && !event.characters.isNullOrEmpty())
                if (hasText) connection.sendKeyEvent(event) else false
            }
        }
    }

    private fun requestShowSoftInput() {
        val showNow = Runnable {
            if (!active) return@Runnable
            if (!view.hasFocus()) view.requestFocus()
            WindowCompat.getInsetsController(activity.window, view)
                .show(WindowInsetsCompat.Type.ime())
            imm.showSoftInput(view, 0)
        }
        if (view.isAttachedToWindow && view.hasWindowFocus()) {
            showNow.run()
        } else {
            view.post(showNow)
        }
    }

    private fun buildEditorOptions(): Pair<Int, Int> {
        var type = keyboardType
        if (type and InputType.TYPE_MASK_CLASS == InputType.TYPE_CLASS_TEXT) {
            if (autocorrect) type = type or InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
            if (!suggestions) {
                type = type or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            }
            type = type or when (autocapitalize) {
                1 -> InputType.TYPE_TEXT_FLAG_CAP_WORDS
                2 -> InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                3 -> InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS
                else -> 0
            }
        }
        var options = editorAction or EditorInfo.IME_FLAG_NO_EXTRACT_UI
        if (!suggestions) {
            options = options or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        }
        return type to options
    }

    private fun currentSelection(): Pair<Int, Int> {
        val len = buffer.length
        val rawStart = Selection.getSelectionStart(buffer)
        val rawEnd = Selection.getSelectionEnd(buffer)
        val start = if (rawStart < 0) len else rawStart.coerceIn(0, len)
        val end = if (rawEnd < 0) start else rawEnd.coerceIn(0, len)
        return minOf(start, end) to maxOf(start, end)
    }

    private fun currentComposing(): Pair<Int, Int> {
        val rawStart = BaseInputConnection.getComposingSpanStart(buffer)
        val rawEnd = BaseInputConnection.getComposingSpanEnd(buffer)
        val len = buffer.length
        return if (rawStart in 0..len && rawEnd in 0..len && rawStart < rawEnd) {
            rawStart to rawEnd
        } else {
            -1 to -1
        }
    }

    private fun currentSnapshot(): ImeSnapshot {
        val (selStart, selEnd) = currentSelection()
        val (compStart, compEnd) = currentComposing()
        return ImeSnapshot(buffer.toString(), selStart, selEnd, compStart, compEnd)
    }

    private fun recordPending() {
        if (pendingStates.size >= MAX_PENDING_STATES) {
            pendingStates.removeFirst()
        }
        pendingStates.addLast(currentSnapshot())
    }

    private fun applyPublishedState(incoming: ImeSnapshot) {
        val current = currentSnapshot()
        if (incoming == current) {
            pendingStates.clear()
            return
        }
        val matchedIndex = pendingStates.indexOfFirst { it == incoming }
        if (matchedIndex >= 0) {
            repeat(matchedIndex + 1) { pendingStates.removeFirst() }
            return
        }

        // GPUI changed the document externally (field switch, clear, caret tap, paste, or clamping).
        val textChanged = incoming.text != current.text
        pendingStates.clear()
        BaseInputConnection.removeComposingSpans(buffer)
        buffer.replace(0, buffer.length, incoming.text)
        Selection.setSelection(buffer, incoming.selStart, incoming.selEnd)
        if (incoming.compStart >= 0 && incoming.compEnd > incoming.compStart) {
            spanHelper.setComposingRegion(incoming.compStart, incoming.compEnd)
        }
        if (active) {
            if (textChanged && view.hasFocus()) {
                // Tell the IME the underlying document changed so its internal composing
                // buffer and predictions from a previous field do not leak into this one.
                imm.restartInput(view)
            } else {
                imm.updateSelection(
                    view,
                    incoming.selStart,
                    incoming.selEnd,
                    incoming.compStart,
                    incoming.compEnd,
                )
            }
        }
    }

    private fun syncSelectionToImm() {
        if (!active || batchDepth > 0) return
        val (selStart, selEnd) = currentSelection()
        val (compStart, compEnd) = currentComposing()
        imm.updateSelection(view, selStart, selEnd, compStart, compEnd)
    }

    private inner class ImeView(context: Context) : View(context) {
        init {
            isFocusable = true
            isFocusableInTouchMode = true
            isClickable = false
            isLongClickable = false
            setWillNotDraw(true)
            importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
            importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO
        }

        override fun onTouchEvent(event: MotionEvent): Boolean = false

        override fun onCheckIsTextEditor(): Boolean = active

        override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? {
            if (!active) return null
            val (inputType, imeOptions) = buildEditorOptions()
            appliedInputType = inputType
            appliedImeOptions = imeOptions
            outAttrs.inputType = inputType
            outAttrs.imeOptions = imeOptions
            val (selStart, selEnd) = currentSelection()
            outAttrs.initialSelStart = selStart
            outAttrs.initialSelEnd = selEnd
            EditorInfoCompat.setInitialSurroundingText(outAttrs, buffer)
            return ImeConnection(this).also { activeConnection = it }
        }
    }

    private inner class ImeConnection(targetView: View) : BaseInputConnection(targetView, true) {
        override fun getEditable(): Editable = buffer

        override fun getExtractedText(request: ExtractedTextRequest?, flags: Int): ExtractedText? = null

        override fun beginBatchEdit(): Boolean {
            if (!active) return false
            batchDepth += 1
            return super.beginBatchEdit()
        }

        override fun endBatchEdit(): Boolean {
            val result = super.endBatchEdit()
            if (batchDepth > 0) {
                batchDepth -= 1
            }
            if (batchDepth == 0) {
                syncSelectionToImm()
                deferredSnapshot?.let { snapshot ->
                    deferredSnapshot = null
                    applyPublishedState(snapshot)
                }
            }
            return result
        }

        override fun closeConnection() {
            super.closeConnection()
            batchDepth = 0
            if (activeConnection === this) {
                activeConnection = null
            }
        }

        override fun setComposingText(text: CharSequence, newCursorPosition: Int): Boolean {
            if (!active) return false
            super.setComposingText(text, newCursorPosition)
            val (compStart, compEnd) = currentComposing()
            val (selStart, selEnd) = currentSelection()
            if (compStart >= 0 && compEnd > compStart) {
                val compText = buffer.subSequence(compStart, compEnd).toString()
                if (selStart in compStart..compEnd && selEnd in compStart..compEnd) {
                    onIme(session, IME_COMPOSING, compText, selStart - compStart, selEnd - compStart)
                } else {
                    onIme(session, IME_COMPOSING, compText, compText.length, compText.length)
                    onIme(session, IME_SET_SELECTION, "", selStart, selEnd)
                }
            } else {
                onIme(session, IME_COMPOSING, "", 0, 0)
            }
            recordPending()
            syncSelectionToImm()
            return true
        }

        override fun setComposingRegion(start: Int, end: Int): Boolean {
            if (!active) return false
            val len = buffer.length
            val from = minOf(start, end).coerceIn(0, len)
            val to = maxOf(start, end).coerceIn(0, len)
            val (oldStart, oldEnd) = currentComposing()
            if (oldStart == from && oldEnd == to && (from < to || oldStart < 0)) {
                return true
            }
            val (curStart, curEnd) = currentSelection()
            if (oldStart >= 0 && oldEnd > oldStart) {
                val oldText = buffer.subSequence(oldStart, oldEnd).toString()
                onIme(session, IME_COMMIT, oldText, 0, 0)
            }
            if (from == to) {
                removeComposingSpans(buffer)
                onIme(session, IME_SET_SELECTION, "", curStart, curEnd)
            } else {
                super.setComposingRegion(from, to)
                val compText = buffer.subSequence(from, to).toString()
                val localStart = (curStart - from).coerceIn(0, compText.length)
                val localEnd = (curEnd - from).coerceIn(0, compText.length)
                onIme(session, IME_SET_SELECTION, "", from, to)
                onIme(session, IME_COMPOSING, compText, localStart, localEnd)
                if (curStart !in from..to || curEnd !in from..to) {
                    onIme(session, IME_SET_SELECTION, "", curStart, curEnd)
                }
            }
            recordPending()
            syncSelectionToImm()
            return true
        }

        override fun commitText(text: CharSequence, newCursorPosition: Int): Boolean {
            if (!active) return false
            val committed = text.toString()
            super.commitText(committed, newCursorPosition)
            val (selStart, selEnd) = currentSelection()
            onIme(session, IME_COMMIT, committed, 0, 0)
            if (newCursorPosition != 1) {
                onIme(session, IME_SET_SELECTION, "", selStart, selEnd)
            }
            recordPending()
            syncSelectionToImm()
            return true
        }

        override fun finishComposingText(): Boolean {
            if (!active) return false
            val (compStart, compEnd) = currentComposing()
            if (compStart >= 0 && compEnd > compStart) {
                val compText = buffer.subSequence(compStart, compEnd).toString()
                val (selStart, selEnd) = currentSelection()
                super.finishComposingText()
                onIme(session, IME_COMMIT, compText, 0, 0)
                if (selStart != compEnd || selEnd != compEnd) {
                    onIme(session, IME_SET_SELECTION, "", selStart, selEnd)
                }
                recordPending()
                syncSelectionToImm()
            }
            return true
        }

        override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean =
            deleteSurrounding(beforeLength, afterLength, codePoints = false)

        override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int): Boolean =
            deleteSurrounding(beforeLength, afterLength, codePoints = true)

        private fun deleteSurrounding(before: Int, after: Int, codePoints: Boolean): Boolean {
            if (!active || before < 0 || after < 0) return false
            if (before == 0 && after == 0) return true
            if (currentComposing().first >= 0) {
                finishComposingText()
            }
            val (selStart, selEnd) = currentSelection()
            val ok = if (codePoints) {
                super.deleteSurroundingTextInCodePoints(before, after)
            } else {
                super.deleteSurroundingText(before, after)
            }
            if (!ok) return false
            if (selStart != selEnd) {
                val (afterStart, afterEnd) = currentSelection()
                if (afterEnd > afterStart) {
                    buffer.delete(afterStart, afterEnd)
                    Selection.setSelection(buffer, afterStart)
                }
            }
            onIme(session, if (codePoints) IME_DELETE_CODE_POINTS else IME_DELETE_UTF16, "", before, after)
            recordPending()
            syncSelectionToImm()
            return true
        }

        override fun setSelection(start: Int, end: Int): Boolean {
            if (!active || start < 0 || end < 0) return false
            val len = buffer.length
            val s = start.coerceIn(0, len)
            val e = end.coerceIn(0, len)
            super.setSelection(s, e)
            onIme(session, IME_SET_SELECTION, "", s, e)
            recordPending()
            syncSelectionToImm()
            return true
        }

        override fun performEditorAction(editorAction: Int): Boolean {
            if (!active) return false
            finishComposingText()
            onIme(session, IME_SUBMIT, "", 0, 0)
            return true
        }

        @Suppress("DEPRECATION")
        override fun sendKeyEvent(event: KeyEvent): Boolean {
            if (!active) return false
            if (event.action == KeyEvent.ACTION_MULTIPLE) {
                val chars = event.characters
                if (!chars.isNullOrEmpty()) {
                    return commitText(chars, 1)
                }
                return false
            }
            val down = event.action == KeyEvent.ACTION_DOWN
            when (event.keyCode) {
                KeyEvent.KEYCODE_DEL -> {
                    if (down) {
                        val (s, e) = currentSelection()
                        if (s != e) {
                            commitText("", 1)
                        } else {
                            deleteSurroundingTextInCodePoints(1, 0)
                        }
                    }
                    return true
                }
                KeyEvent.KEYCODE_FORWARD_DEL -> {
                    if (down) {
                        val (s, e) = currentSelection()
                        if (s != e) {
                            commitText("", 1)
                        } else {
                            deleteSurroundingTextInCodePoints(0, 1)
                        }
                    }
                    return true
                }
                KeyEvent.KEYCODE_ENTER,
                KeyEvent.KEYCODE_NUMPAD_ENTER -> {
                    if (down) performEditorAction(EditorInfo.IME_NULL)
                    return true
                }
                KeyEvent.KEYCODE_DPAD_LEFT -> {
                    if (down) moveCursor(-1)
                    return true
                }
                KeyEvent.KEYCODE_DPAD_RIGHT -> {
                    if (down) moveCursor(1)
                    return true
                }
                KeyEvent.KEYCODE_MOVE_HOME -> {
                    if (down) setSelection(0, 0)
                    return true
                }
                KeyEvent.KEYCODE_MOVE_END -> {
                    if (down) setSelection(buffer.length, buffer.length)
                    return true
                }
            }
            if (!event.isCtrlPressed && !event.isAltPressed && !event.isMetaPressed) {
                val codePoint = event.unicodeChar
                if (codePoint != 0) {
                    if (down) {
                        commitText(String(Character.toChars(codePoint)), 1)
                    }
                    return true
                }
            }
            if (down || event.action == KeyEvent.ACTION_UP) {
                onKey(event.keyCode, event.action, event.metaState)
                return true
            }
            return false
        }

        private fun moveCursor(delta: Int) {
            val (s, e) = currentSelection()
            val target = when {
                s != e -> if (delta < 0) s else e
                delta < 0 && s > 0 -> Character.offsetByCodePoints(buffer, s, -1)
                delta > 0 && e < buffer.length -> Character.offsetByCodePoints(buffer, e, 1)
                else -> s
            }
            setSelection(target, target)
        }
    }

    private data class ImeSnapshot(
        val text: String,
        val selStart: Int,
        val selEnd: Int,
        val compStart: Int,
        val compEnd: Int,
    )

    companion object {
        private const val MAX_PENDING_STATES = 32
        private const val IME_COMPOSING = 0
        private const val IME_COMMIT = 1
        private const val IME_DELETE_UTF16 = 2
        private const val IME_DELETE_CODE_POINTS = 3
        private const val IME_SET_SELECTION = 5
        private const val IME_SUBMIT = 6
    }
}
