package app.sonora.host

import android.app.Activity
import android.content.Intent
import android.os.Build
import android.view.MotionEvent
import android.view.animation.AnimationUtils
import android.window.BackEvent
import android.window.OnBackAnimationCallback
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import android.window.SystemOnBackInvokedCallbacks
import androidx.annotation.RequiresApi

/**
 * Passes the system's back gesture to the app, from Android 13 on. While nothing in the app is left
 * to go back from, it steps aside, so that Android previews the home screen under the finger.
 */
internal class BackHost(private val activity: Activity) {
    /** Whether Android would keep the app in the background, rather than end it, on its own. */
    private val launched = activity.intent.let {
        it.action == Intent.ACTION_MAIN && it.hasCategory(Intent.CATEGORY_LAUNCHER)
    }
    private var registered: Any? = null

    /** Takes back for the app when `held`, and otherwise leaves it to Android. */
    fun hold(held: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        register(
            when {
                held -> ours
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA -> away
                launched -> null
                else -> ours
            } as OnBackInvokedCallback?,
        )
    }

    private val ours: Any? by lazy {
        when {
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE -> Gesture()
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ->
                OnBackInvokedCallback { goBack() }
            else -> null
        }
    }

    private val away: Any? by lazy {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) {
            SystemOnBackInvokedCallbacks.moveTaskToBackCallback(activity)
        } else null
    }

    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    private fun register(callback: OnBackInvokedCallback?) {
        val last = registered as OnBackInvokedCallback?
        if (last === callback) return
        val dispatcher = activity.onBackInvokedDispatcher
        last?.let(dispatcher::unregisterOnBackInvokedCallback)
        callback?.let {
            dispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, it)
        }
        registered = callback
    }

    /**
     * Whether `event` belongs to a back gesture. The window works out how far the finger is from
     * the touches its views get, which it goes on sending here once the gesture has begun.
     */
    fun takes(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) taking = false
        return taking
    }

    /** From the start of a back gesture until the next touch. */
    private var taking = false

    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private inner class Gesture : OnBackAnimationCallback {
        override fun onBackStarted(event: BackEvent) {
            // A back button that is held down starts one too, without a finger on the page.
            taking = event.swipeEdge == BackEvent.EDGE_LEFT ||
                event.swipeEdge == BackEvent.EDGE_RIGHT
            report(STARTED, event)
        }

        override fun onBackProgressed(event: BackEvent) = report(MOVED, event)

        override fun onBackCancelled() = nativeBackGesture(CANCELLED, false, 0f, 0f, 0L)

        override fun onBackInvoked() = goBack()

        private fun report(step: Int, event: BackEvent) = nativeBackGesture(
            step,
            event.swipeEdge == BackEvent.EDGE_RIGHT,
            event.progress,
            // A back button has no place on the screen.
            event.touchY.takeUnless { it.isNaN() } ?: 0f,
            // The system moves the gesture on in its frames, so this is the refresh of the frame.
            AnimationUtils.currentAnimationTimeMillis(),
        )
    }

    companion object {
        /** Android calls back once for each press or gesture, however fast they follow. */
        private fun goBack() {
            ActivityBridge.current?.get()?.systemBack()
        }

        private const val STARTED = 0
        private const val MOVED = 1
        private const val CANCELLED = 2

        /**
         * Reports a step of the gesture at `millis` of the animation clock. `y` is in the window's
         * physical pixels.
         */
        @JvmStatic
        private external fun nativeBackGesture(
            step: Int,
            right: Boolean,
            progress: Float,
            y: Float,
            millis: Long,
        )
    }
}
