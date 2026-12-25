package app.sonora.host

import android.content.res.Configuration
import android.view.RoundedCorner
import android.view.SurfaceView
import android.view.ViewOutlineProvider
import android.view.View
import android.graphics.Outline
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsAnimationCompat
import androidx.core.view.WindowInsetsCompat

/** Reports what covers the window's edges, the keyboard included, including while it animates. */
internal object InsetsHost {
    // Keep the content still during the system bar animation.
    var reserveStatus = false

    /** Whether the gesture bar was just told to hide. It takes a moment to go. */
    var barLeaves = false

    /** Whether the system is driven by gestures, so its bar holds no buttons. */
    var gestures = false
        private set
    private val safeTypes =
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()

    /** Starts reporting for `view`, which should fill the window. */
    fun attach(view: View, surface: SurfaceView? = null) {
        val outline = surface?.let { RoundedSurfaceOutline(it) }
        if (outline != null) {
            surface.outlineProvider = outline
            surface.clipToOutline = true
        }
        var animations = 0
        ViewCompat.setOnApplyWindowInsetsListener(view) { _, insets ->
            // A running animation reports its own frames. These are already its final values.
            gestures = insets.getInsetsIgnoringVisibility(
                WindowInsetsCompat.Type.tappableElement(),
            ).run { left == 0 && right == 0 && bottom == 0 }
            ActivityBridge.barsChanged(
                insets.isVisible(WindowInsetsCompat.Type.navigationBars()),
            )
            if (animations == 0) report(view, insets, outline)
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.setWindowInsetsAnimationCallback(
            view,
            object : WindowInsetsAnimationCompat.Callback(
                WindowInsetsAnimationCompat.Callback.DISPATCH_MODE_CONTINUE_ON_SUBTREE,
            ) {
                override fun onPrepare(animation: WindowInsetsAnimationCompat) {
                    animations += 1
                }

                override fun onProgress(
                    insets: WindowInsetsCompat,
                    running: MutableList<WindowInsetsAnimationCompat>,
                ): WindowInsetsCompat {
                    report(view, insets, outline)
                    return insets
                }

                override fun onEnd(animation: WindowInsetsAnimationCompat) {
                    animations = (animations - 1).coerceAtLeast(0)
                    if (animations > 0) return
                    ViewCompat.getRootWindowInsets(view)?.let { report(view, it, outline) }
                }
            },
        )
        ViewCompat.requestApplyInsets(view)
    }

    /** The system bars and cutout on every edge, and the keyboard wherever it covers one. */
    private fun report(view: View, insets: WindowInsetsCompat, outline: RoundedSurfaceOutline?) {
        val sideways =
            view.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        val safe = insets.getInsets(safeTypes)
        val status = WindowInsetsCompat.Type.statusBars()
        val top = if (reserveStatus) {
            maxOf(safe.top, insets.getInsetsIgnoringVisibility(status).top)
        } else {
            // A page without the icons does not move when a swipe brings them up over it.
            insets.getInsets(WindowInsetsCompat.Type.displayCutout()).top
        }
        // The gesture bar keeps its room while the player hides it, so nothing moves. A phone on
        // its side has no height to spare, so there the bar takes room only while it shows, and
        // gives it up as it starts to hide.
        val bar = insets.getInsetsIgnoringVisibility(WindowInsetsCompat.Type.navigationBars())
        val bottom = when {
            gestures && !sideways -> maxOf(safe.bottom, bar.bottom)
            gestures && barLeaves ->
                insets.getInsets(WindowInsetsCompat.Type.displayCutout()).bottom
            else -> safe.bottom
        }
        val ime: Insets = insets.getInsets(WindowInsetsCompat.Type.ime())
        // Toolbars stand on either side of the camera. Report it under the status bar too, or a
        // page's toolbar moves once the bar has gone.
        val cutouts = insets.displayCutout?.boundingRects.orEmpty().filter { it.top < safe.top }
        val cornerRadius = if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.S) {
            insets.toWindowInsets()?.let { windowInsets ->
                listOf(
                    RoundedCorner.POSITION_TOP_LEFT,
                    RoundedCorner.POSITION_TOP_RIGHT,
                    RoundedCorner.POSITION_BOTTOM_RIGHT,
                    RoundedCorner.POSITION_BOTTOM_LEFT,
                ).maxOfOrNull { position: Int ->
                    windowInsets.getRoundedCorner(position)?.radius ?: 0
                } ?: 0
            } ?: 0
        } else 0
        outline?.setRadius(cornerRadius)
        nativeInsets(
            safe.left,
            top,
            safe.right,
            bottom,
            ime.left,
            ime.top,
            ime.right,
            ime.bottom,
            cutouts.minOfOrNull { it.left } ?: 0,
            cutouts.maxOfOrNull { it.right } ?: 0,
            cornerRadius,
        )
    }

    /** Clips the GPUI surface to the physical display corners reported by Android. */
    private class RoundedSurfaceOutline(private val view: SurfaceView) : ViewOutlineProvider() {
        private var radius = 0f

        fun setRadius(radius: Int) {
            this.radius = radius.toFloat()
            view.invalidateOutline()
        }

        override fun getOutline(view: View, outline: Outline) {
            outline.setRoundRect(0, 0, view.width, view.height, radius)
        }
    }

    @JvmStatic
    external fun nativeInsets(
        safeLeft: Int,
        safeTop: Int,
        safeRight: Int,
        safeBottom: Int,
        imeLeft: Int,
        imeTop: Int,
        imeRight: Int,
        imeBottom: Int,
        cutoutLeft: Int,
        cutoutRight: Int,
        cornerRadius: Int,
    )
}
