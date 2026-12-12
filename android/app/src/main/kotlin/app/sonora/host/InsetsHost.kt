package app.sonora.host

import android.view.View
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsAnimationCompat
import androidx.core.view.WindowInsetsCompat

/** Reports what covers the window's edges, the keyboard included, including while it animates. */
internal object InsetsHost {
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
        val safe: Insets = insets.getInsets(safeTypes)
        val ime: Insets = insets.getInsets(WindowInsetsCompat.Type.ime())
        // A collapsed toolbar can sit beside a camera when the status bar is hidden.
        val cutoutRight = if (insets.getInsets(WindowInsetsCompat.Type.statusBars()).top == 0) {
            insets.displayCutout?.boundingRects?.filter { it.top < safe.top }?.maxOfOrNull { it.right }
        } else null
        nativeInsets(
            safe.left,
            safe.top,
            safe.right,
            safe.bottom,
            ime.left,
            ime.top,
            ime.right,
            ime.bottom,
            cutoutRight ?: 0,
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
        cutoutRight: Int,
    )
}
