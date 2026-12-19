package app.sonora.host

import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView

/**
 * Reports a `SurfaceView`'s native window to GPUI.
 *
 * Nothing here keeps a view alive: each callback belongs to its view's holder, so an old Activity
 * can be collected. `surfaceDestroyed` blocks until the renderer has released the surface.
 */
internal object SurfaceHost {
    init {
        System.loadLibrary("sonora")
    }

    private var currentSurface: Surface? = null
    private var currentScale = 0f
    private var resumed = false
    private var reported = false

    /** Reports the current surface after the Activity has reached the foreground. */
    fun resume() {
        resumed = true
        reportCurrentSurface()
    }

    /** Stops new surface reports while the Activity is leaving the foreground. */
    fun pause() {
        resumed = false
    }

    /** Starts reporting `view`'s surface, including one that already exists. */
    fun attach(view: SurfaceView) {
        val callback = Callback(view)
        val holder = view.holder
        holder.addCallback(callback)
        if (holder.surface?.isValid == true) {
            callback.surfaceCreated(holder)
            val frame = holder.surfaceFrame
            callback.surfaceChanged(holder, 0, frame.width(), frame.height())
        }
    }

    /** Forwards one view's surface callbacks. A repeat of a surface is a resize to GPUI. */
    private class Callback(private val view: SurfaceView) : SurfaceHolder.Callback {
        override fun surfaceCreated(holder: SurfaceHolder) {
            currentSurface = holder.surface
            currentScale = view.resources.displayMetrics.density
            reportCurrentSurface()
        }

        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
            currentSurface = holder.surface
            currentScale = view.resources.displayMetrics.density
            reportCurrentSurface()
        }

        override fun surfaceDestroyed(holder: SurfaceHolder) {
            currentSurface = null
            if (reported) {
                reported = false
                nativeSurfaceDestroyed()
            }
        }
    }

    private fun reportCurrentSurface() {
        val surface = currentSurface ?: return
        if (!resumed || !surface.isValid) return
        nativeSurfaceCreated(surface, currentScale)
        reported = true
    }

    @JvmStatic
    private external fun nativeSurfaceCreated(surface: Surface, scale: Float)

    @JvmStatic
    private external fun nativeSurfaceDestroyed()
}
