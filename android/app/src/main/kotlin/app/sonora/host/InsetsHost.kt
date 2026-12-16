package app.sonora.host

import android.view.View
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsAnimationCompat
import androidx.core.view.WindowInsetsCompat

/** Reports what covers the window's edges, the keyboard included, including while it animates. */
internal object InsetsHost {
    // Keep the content still during the system bar animation.
    var reserveStatus = false
    private val safeTypes =
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()

    /** Starts reporting for `view`, which should fill the window. */
    fun attach(view: View) {
        var animations = 0
        ViewCompat.setOnApplyWindowInsetsListener(view) { _, insets ->
            // A running animation reports its own frames. These are already its final values.
            if (animations == 0) report(insets)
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
                    report(insets)
                    return insets
                }

                override fun onEnd(animation: WindowInsetsAnimationCompat) {
                    animations = (animations - 1).coerceAtLeast(0)
                    if (animations > 0) return
                    ViewCompat.getRootWindowInsets(view)?.let { report(it) }
                }
            },
        )
        ViewCompat.requestApplyInsets(view)
    }

    /** The system bars and cutout on every edge, and the keyboard wherever it covers one. */
    private fun report(insets: WindowInsetsCompat) {
        val safe = insets.getInsets(safeTypes)
        val status = WindowInsetsCompat.Type.statusBars()
        val top = if (reserveStatus) {
            maxOf(safe.top, insets.getInsetsIgnoringVisibility(status).top)
        } else safe.top
        val ime: Insets = insets.getInsets(WindowInsetsCompat.Type.ime())
        // With the status bar hidden the toolbar can use either side of the camera.
        val cutouts = if (!reserveStatus && insets.getInsets(status).top == 0) {
            insets.displayCutout?.boundingRects.orEmpty().filter { it.top < safe.top }
        } else emptyList()
        nativeInsets(
            safe.left,
            top,
            safe.right,
            safe.bottom,
            ime.left,
            ime.top,
            ime.right,
            ime.bottom,
            cutouts.minOfOrNull { it.left } ?: 0,
            cutouts.maxOfOrNull { it.right } ?: 0,
        )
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
    )
}
