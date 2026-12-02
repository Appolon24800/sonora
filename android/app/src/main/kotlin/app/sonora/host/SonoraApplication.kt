package app.sonora.host

import android.app.Application

/** Starts GPUI's thread with the process, so the app outlives any one Activity. */
class SonoraApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        MediaHost.attach(this)
        NativeBridge.nativeStart(this)
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        NativeBridge.nativeTrimMemory(level)
    }
}
