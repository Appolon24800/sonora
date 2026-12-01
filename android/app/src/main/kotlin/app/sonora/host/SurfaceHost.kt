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
            nativeSurfaceCreated(holder.surface, view.resources.displayMetrics.density)
        }

        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
            nativeSurfaceCreated(holder.surface, view.resources.displayMetrics.density)
        }

        override fun surfaceDestroyed(holder: SurfaceHolder) {
            nativeSurfaceDestroyed()
        }
    }

    @JvmStatic
    private external fun nativeSurfaceCreated(surface: Surface, scale: Float)

    @JvmStatic
    private external fun nativeSurfaceDestroyed()
}
