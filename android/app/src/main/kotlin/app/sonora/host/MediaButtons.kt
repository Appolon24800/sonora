package app.sonora.host

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.content.ContextCompat

/**
 * The notification's buttons and headset buttons, which reach the media session through the
 * service. A press with no service running starts it, which brings a dead process back for a
 * headset button alone.
 */
class MediaButtons : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_MEDIA_BUTTON) return
        if (MediaHost.dispatchButton(intent)) return
        val pending = goAsync()
        val service = Intent(context, PlaybackService::class.java)
            .setAction(Intent.ACTION_MEDIA_BUTTON)
            .putExtras(intent)
        try {
            ContextCompat.startForegroundService(context, service)
        } catch (error: Exception) {
            android.util.Log.w("sonora", "media: cannot start the playback service: $error")
        } finally {
            pending.finish()
        }
    }
}
