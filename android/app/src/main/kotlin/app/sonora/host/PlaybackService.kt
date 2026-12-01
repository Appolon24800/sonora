package app.sonora.host

import android.content.BroadcastReceiver
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.app.PendingIntent
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.support.v4.media.MediaMetadataCompat
import android.support.v4.media.session.MediaSessionCompat
import android.support.v4.media.session.PlaybackStateCompat
import android.view.KeyEvent
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import androidx.media.session.MediaButtonReceiver
import app.sonora.R

/**
 * Keeps playback alive without an Activity, and owns what the system shows for it: the media
 * session, the notification, audio focus and the wake lock.
 *
 * It is a mirror of the native player. The native side publishes metadata and playback state and
 * receives the session's requests back through [NativeBridge.nativeMedia]. It runs in the
 * foreground only while playing: a paused track keeps a notification the listener can dismiss.
 */
class PlaybackService : Service() {
    private lateinit var session: MediaSessionCompat
    private lateinit var audio: AudioManager
    private lateinit var wake: PowerManager.WakeLock
    private val main = Handler(Looper.getMainLooper())

    private var metadata: MediaMetadataCompat = MediaMetadataCompat.Builder().build()
    private var artworkPath: String? = null
    private var artwork: Bitmap? = null
    private var artworkLoading: String? = null
    private var state: PlaybackStateCompat? = null
    private var foreground = false
    private var focus: AudioFocusRequest? = null
    private var resumeOnGain = false
    private var noisy: BroadcastReceiver? = null

    override fun onCreate() {
        super.onCreate()
        channel()
        session = MediaSessionCompat(this, "Sonora")
        session.setCallback(Buttons())
        session.isActive = true
        audio = getSystemService(AudioManager::class.java)
        wake = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Sonora:playback")
            .apply { setReferenceCounted(false) }
        MediaHost.attached(this)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    /** A headset button or the notification reached the service, possibly starting it. */
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        intent?.let { MediaButtonReceiver.handleIntent(session, it) }
        // Whoever started the service asked for a foreground one, which Android crashes unless
        // it shows its notification at once. With nothing to play, it then steps down again.
        if (!foreground) {
            becomeForeground()
            if (state == null) stopped()
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        MediaHost.detached(this)
        release()
        session.release()
        super.onDestroy()
    }

    /** Takes what was published before the service existed. */
    fun take(metadata: MediaMetadataCompat?, artworkPath: String?, state: PlaybackStateCompat?, playing: Boolean) {
        metadata?.let { this.metadata = it }
        this.artworkPath = artworkPath
        state?.let { this.state = it }
        if (playing) becomeForeground() else if (this.state != null) paused()
    }

    /** The track changed. */
    fun show() {
        session.setMetadata(metadata)
        loadArtwork()
        notifyListeners()
    }

    fun playing() {
        state?.let { session.setPlaybackState(it) }
        becomeForeground()
        notifyListeners()
    }

    fun paused() {
        state?.let { session.setPlaybackState(it) }
        if (foreground) dropForeground(ServiceCompat.STOP_FOREGROUND_DETACH)
        release()
        notifyListeners()
    }

    fun stopped() {
        state = PlaybackStateCompat.Builder()
            .setState(PlaybackStateCompat.STATE_STOPPED, 0, 0f)
            .build()
        session.setPlaybackState(state)
        dropForeground(ServiceCompat.STOP_FOREGROUND_REMOVE)
        release()
        stopSelf()
    }

    private fun becomeForeground() {
        if (foreground) return
        try {
            ServiceCompat.startForeground(
                this,
                MediaHost.notification(),
                notification(),
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
                } else {
                    0
                },
            )
        } catch (error: Exception) {
            // Android 12 refuses a foreground service started from the background.
            android.util.Log.w("sonora", "media: cannot run in the foreground: $error")
            stopSelf()
            return
        }
        foreground = true
        holdFocus()
        // Three hours covers an album and is renewed at every track, so a forgotten lock cannot
        // outlive the music by more than that.
        wake.acquire(3 * 60 * 60 * 1000L)
        listenForNoisy()
    }

    private fun dropForeground(reason: Int) {
        foreground = false
        ServiceCompat.stopForeground(this, reason)
    }

    /** Gives up what only playing needs: audio focus, the wake lock and the headset watch. */
    private fun release() {
        focus?.let { audio.abandonAudioFocusRequest(it) }
        focus = null
        resumeOnGain = false
        if (wake.isHeld) wake.release()
        noisy?.let { runCatching { unregisterReceiver(it) } }
        noisy = null
    }

    private fun holdFocus() {
        if (focus != null) return
        val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build(),
            )
            .setOnAudioFocusChangeListener { change ->
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS -> NativeBridge.nativeMedia("focus-lost", 0)
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                        resumeOnGain = true
                        NativeBridge.nativeMedia("focus-lost", 0)
                    }
                    AudioManager.AUDIOFOCUS_GAIN ->
                        if (resumeOnGain) {
                            resumeOnGain = false
                            NativeBridge.nativeMedia("focus-gain", 0)
                        }
                }
            }
            .build()
        focus = request
        audio.requestAudioFocus(request)
    }

    /** Headphones unplugged pause the music, as every player does. */
    private fun listenForNoisy() {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) {
                    NativeBridge.nativeMedia("noisy", 0)
                }
            }
        }
        ContextCompat.registerReceiver(
            this,
            receiver,
            IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        noisy = receiver
    }

    private fun loadArtwork() {
        val path = artworkPath ?: run { artwork = null; return }
        if (path == artworkLoading) return
        artworkLoading = path
        artwork = null
        Thread {
            val bitmap = BitmapFactory.decodeFile(path)
            main.post {
                if (artworkLoading == path) {
                    artwork = bitmap
                    notifyListeners()
                }
            }
        }.start()
    }

    private fun channel() {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(
                MediaHost.channel(),
                getString(R.string.notification_channel),
                NotificationManager.IMPORTANCE_LOW,
            ),
        )
    }

    private fun notifyListeners() {
        if (foreground || state?.state == PlaybackStateCompat.STATE_PAUSED) {
            NotificationManagerCompat.from(this).notify(MediaHost.notification(), notification())
        }
    }

    private fun notification(): Notification {
        val playing = state?.state == PlaybackStateCompat.STATE_PLAYING
        val toggle = if (playing) KeyEvent.KEYCODE_MEDIA_PAUSE else KeyEvent.KEYCODE_MEDIA_PLAY
        val style = androidx.media.app.NotificationCompat.MediaStyle()
            .setMediaSession(session.sessionToken)
            .setShowActionsInCompactView(0, 1, 2)
        val builder = NotificationCompat.Builder(this, MediaHost.channel())
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(metadata.getString(MediaMetadataCompat.METADATA_KEY_TITLE))
            .setContentText(metadata.getString(MediaMetadataCompat.METADATA_KEY_ARTIST))
            .setSubText(metadata.getString(MediaMetadataCompat.METADATA_KEY_ALBUM))
            .setLargeIcon(artwork)
            .setContentIntent(MediaHost.open(this))
            .setDeleteIntent(
                MediaHost.button(this, KeyEvent.KEYCODE_MEDIA_STOP, 3),
            )
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setOnlyAlertOnce(true)
            .setOngoing(playing)
            .setShowWhen(false)
            .setCategory(NotificationCompat.CATEGORY_TRANSPORT)
            .setStyle(style)
            .addAction(R.drawable.ic_notification, getString(R.string.notification_previous), MediaHost.button(this, KeyEvent.KEYCODE_MEDIA_PREVIOUS, 1))
            .addAction(R.drawable.ic_notification, getString(if (playing) R.string.notification_pause else R.string.notification_play), MediaHost.button(this, toggle, 2))
            .addAction(R.drawable.ic_notification, getString(R.string.notification_next), MediaHost.button(this, KeyEvent.KEYCODE_MEDIA_NEXT, 0))
        return builder.build()
    }

    /** The session's requests, handed to the native player, which publishes the result. */
    private inner class Buttons : MediaSessionCompat.Callback() {
        override fun onPlay() = NativeBridge.nativeMedia("play", 0)
        override fun onPause() = NativeBridge.nativeMedia("pause", 0)
        override fun onStop() = NativeBridge.nativeMedia("pause", 0)
        override fun onSkipToNext() = NativeBridge.nativeMedia("next", 0)
        override fun onSkipToPrevious() = NativeBridge.nativeMedia("previous", 0)
        override fun onSeekTo(pos: Long) = NativeBridge.nativeMedia("seek", pos)
    }

    @Deprecated("Deprecated in Java")
    override fun onTaskRemoved(rootIntent: Intent?) {
        // Swiping the app from Recents keeps the music playing; a paused app has nothing to keep.
        if (state?.state != PlaybackStateCompat.STATE_PLAYING) stopSelf()
        super.onTaskRemoved(rootIntent)
    }
}
