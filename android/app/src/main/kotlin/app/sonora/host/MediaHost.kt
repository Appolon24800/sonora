package app.sonora.host

import android.app.Application
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.view.KeyEvent
import android.os.Looper
import android.support.v4.media.MediaMetadataCompat
import android.support.v4.media.session.PlaybackStateCompat
import androidx.core.content.ContextCompat
import java.lang.ref.WeakReference

/**
 * What the native player publishes, and the [PlaybackService] that keeps it alive without an
 * Activity. Everything here runs on the main thread: the native side posts into it.
 */
internal object MediaHost {
    private const val CHANNEL = "playback"
    private const val NOTIFICATION = 0x536F

    private val main = Handler(Looper.getMainLooper())
    private var app: Application? = null

    /** The service, while it exists. */
    private var service: WeakReference<PlaybackService>? = null

    /** What arrived before the service existed, for it to pick up in `onCreate`. */
    private var metadata: MediaMetadataCompat? = null
    private var artworkPath: String? = null
    private var state: PlaybackStateCompat? = null

    /** Keeps the application context for the media service. */
    fun attach(application: Application) {
        app = application
        main.post { refreshWidget(application) }
    }

    @JvmStatic
    fun publish(title: String, artists: String, album: String, artwork: String?, duration: Long) {
        main.post {
            val track = MediaMetadataCompat.Builder()
                .putString(MediaMetadataCompat.METADATA_KEY_TITLE, title)
                .putString(MediaMetadataCompat.METADATA_KEY_ARTIST, artists)
                .putString(MediaMetadataCompat.METADATA_KEY_ALBUM, album)
                .putLong(MediaMetadataCompat.METADATA_KEY_DURATION, duration)
                .build()
            metadata = track
            // Only a file the cover cache holds can be shown; a link is still being fetched.
            artworkPath = artwork?.takeIf { it.startsWith("/") }
            service()?.show(track, artworkPath)
            app?.let(::refreshWidget)
        }
    }

    @JvmStatic
    fun playback(playing: Boolean, position: Long, next: Boolean, previous: Boolean, seek: Boolean) {
        main.post {
            var actions = PlaybackStateCompat.ACTION_PLAY or
                PlaybackStateCompat.ACTION_PAUSE or
                PlaybackStateCompat.ACTION_PLAY_PAUSE or
                PlaybackStateCompat.ACTION_STOP
            if (next) actions = actions or PlaybackStateCompat.ACTION_SKIP_TO_NEXT
            if (previous) actions = actions or PlaybackStateCompat.ACTION_SKIP_TO_PREVIOUS
            if (seek) actions = actions or PlaybackStateCompat.ACTION_SEEK_TO
            val playback = PlaybackStateCompat.Builder()
                .setState(
                    if (playing) {
                        PlaybackStateCompat.STATE_PLAYING
                    } else {
                        PlaybackStateCompat.STATE_PAUSED
                    },
                    position,
                    if (playing) 1f else 0f,
                )
                .setActions(actions)
                .build()
            val controlsChanged = state?.state != playback.state || state?.actions != actions
            state = playback
            val service = service()
            if (service != null) service.playback(playback) else if (playing) start()
            if (controlsChanged) app?.let(::refreshWidget)
        }
    }

    /** Playback ended, as at the end of a queue: the notification goes and the service stops. */
    @JvmStatic
    fun stop() {
        main.post {
            state = null
            service()?.stopped()
            app?.let(::refreshWidget)
        }
    }

    /** Starts the service in the foreground. It must show its notification at once. */
    private fun start() {
        val context = app ?: return
        val intent = Intent(context, PlaybackService::class.java)
        try {
            ContextCompat.startForegroundService(context, intent)
        } catch (error: Exception) {
            // Android refuses a foreground service started from the background.
            android.util.Log.w("sonora", "media: cannot start the playback service: $error")
            NativeBridge.nativeMedia("pause", 0)
        }
    }

    /** The service takes what was published before it existed. */
    fun attached(created: PlaybackService) {
        service = WeakReference(created)
        created.take(metadata, artworkPath, state)
    }

    fun detached(gone: PlaybackService) {
        if (service?.get() === gone) service = null
    }

    /** Sends a button to the live session without promoting a paused service. */
    fun dispatchButton(intent: Intent): Boolean {
        val service = service() ?: return false
        service.dispatchButton(intent)
        return true
    }

    fun channel(): String = CHANNEL

    fun notification(): Int = NOTIFICATION

    /** Android 12 wants this said, and earlier versions need nothing. */
    private val mutable =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0

    /**
     * Opens Sonora on the player, from the widget. Android shows a picture of the page the app was
     * left on while it opens for an intent it has seen before, but never for one with an extra.
     * It is mutable for the launcher to add where the widget stands, which [MediaWidget.shape] reads.
     */
    fun openPlayer(context: Context): PendingIntent =
        PendingIntent.getActivity(
            context,
            0,
            Intent(context, SonoraActivity::class.java)
                .setAction(SonoraActivity.OPEN_PLAYER)
                .putExtra(SonoraActivity.OPEN_PLAYER, true),
            mutable or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    /** Opens Sonora from the notification, or from a widget without a track. */
    fun open(context: Context): PendingIntent =
        PendingIntent.getActivity(
            context,
            0,
            Intent(context, SonoraActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    /** Refreshes the widget with the last metadata and transport state the player published. */
    fun refreshWidget(context: Context) {
        MediaWidget.update(context, metadata, state, artworkPath)
    }

    private fun service(): PlaybackService? = service?.get()

    /** A button of the notification or a headset, as a broadcast the receiver hands to the session. */
    fun button(context: Context, code: Int, request: Int): PendingIntent {
        val intent = Intent(context, MediaButtons::class.java)
            .setAction(Intent.ACTION_MEDIA_BUTTON)
            .putExtra(Intent.EXTRA_KEY_EVENT, KeyEvent(KeyEvent.ACTION_DOWN, code))
        return PendingIntent.getBroadcast(
            context,
            request,
            intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }
}
