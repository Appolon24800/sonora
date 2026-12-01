package app.sonora.host

import android.content.Context

/** The JNI seam. Every native method Kotlin calls is declared here or in its lane's host file. */
object NativeBridge {
    init {
        System.loadLibrary("sonora")
    }

    /** Prepares the process and starts `gpui-main`. Safe to call more than once. */
    @JvmStatic
    external fun nativeStart(context: Context)

    /** A request from the media session, the notification, a headset button or audio focus.
     * `value` is a position in milliseconds for `seek`, and `0` otherwise. */
    @JvmStatic
    external fun nativeMedia(action: String, value: Long)
}
