package app.sonora.host

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Rect
import android.graphics.drawable.Animatable
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Gravity
import android.view.PixelCopy
import android.view.SurfaceView
import android.view.ViewTreeObserver
import android.widget.FrameLayout
import android.widget.ImageView
import app.sonora.R

/**
 * Shows the moving logo until GPUI has drawn, in place of a black `SurfaceView`.
 *
 * Android takes its splash screen away once the window draws, so the window waits until the app
 * has built its first page. That page is usually on the surface by the time the splash screen
 * fades. When it is not, the same logo stands in the window until it is.
 */
internal object SplashHost {
    /** When both logos go regardless, so that a failed start cannot hide behind them. */
    private const val LONGEST_WAIT_MS = 10_000L

    /** The size Android gives the icon of a splash screen that has no background of its own. */
    private const val LOGO_DP = 288

    /** Whether the app has built its first page, which it does once per process. */
    @Volatile
    private var built = false

    /** Covers `surface`, a child of `parent`, until it has a frame. Call from `onCreate`. */
    fun hold(parent: FrameLayout, surface: SurfaceView) {
        val deadline = SystemClock.uptimeMillis() + LONGEST_WAIT_MS
        val logo = ImageView(parent.context).apply { setImageResource(R.drawable.startup_animation) }
        val cover = FrameLayout(parent.context).apply {
            setBackgroundResource(R.color.startup_background)
            val size = (LOGO_DP * resources.displayMetrics.density).toInt()
            addView(logo, FrameLayout.LayoutParams(size, size, Gravity.CENTER))
        }
        parent.addView(cover)
        (logo.drawable as? Animatable)?.start()
        FirstFrame(surface, deadline) { parent.removeView(cover) }.run()

        if (built) return
        parent.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
            /** Refuses to draw, which Android then tries again on the next frame. */
            override fun onPreDraw(): Boolean {
                if (!built && SystemClock.uptimeMillis() < deadline) return false
                parent.viewTreeObserver.removeOnPreDrawListener(this)
                return true
            }
        })
    }

    /** Lets Android's splash screen go, now that the app has built its first page. */
    fun release() {
        built = true
    }

    /**
     * Android covers an app that comes back from a tap on the widget with an empty splash screen,
     * and uncovers it in a growing circle. This takes that away as soon as the app has drawn. Call
     * it as `activity` stops, so that a start keeps the moving logo and the way it leaves.
     */
    fun skipOnReturn(activity: Activity) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return
        activity.splashScreen.setOnExitAnimationListener { it.remove() }
    }

    /** Calls `shown` once `surface` has a frame. */
    private class FirstFrame(
        private val surface: SurfaceView,
        private val deadline: Long,
        private val shown: () -> Unit,
    ) : Runnable {
        private val handler = Handler(Looper.getMainLooper())
        private val pixel = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
        private val corner = Rect(0, 0, 1, 1)

        /** Copies one pixel, which finds no data for as long as nothing has been drawn. */
        override fun run() {
            when {
                SystemClock.uptimeMillis() >= deadline -> shown()
                surface.holder.surface?.isValid != true -> surface.postOnAnimation(this)
                else -> PixelCopy.request(surface, corner, pixel, { result ->
                    when (result) {
                        PixelCopy.ERROR_SOURCE_NO_DATA -> surface.postOnAnimation(this)
                        else -> shown()
                    }
                }, handler)
            }
        }
    }
}
