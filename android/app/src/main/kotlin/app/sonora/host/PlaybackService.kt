package app.sonora.host

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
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
import androidx.core.content.IntentCompat
import androidx.media.session.MediaButtonReceiver
import app.sonora.R

/**
 * Keeps playback alive without an Activity, and owns what the system shows for it: the media
 * session, the notification, audio focus and the wake lock.
 *
 * It is a mirror of the native player. The native side publishes metadata and playback state and
 * receives the session's requests back through [NativeBridge.nativeMedia]. It runs in the
 * foreground while playing or waiting for audio focus to return. A regular pause leaves a
 * notification the listener can dismiss.
 */
class PlaybackService : Service() {
    private companion object {
        const val PLAY_START_TIMEOUT_MS = 20_000L
        // The system media card and notification share this bitmap.
        const val MEDIA_ARTWORK_MAX_EDGE = 512
    }

    private lateinit var session: MediaSessionCompat
    private lateinit var audio: AudioManager
    private lateinit var wake: PowerManager.WakeLock
    private val main = Handler(Looper.getMainLooper())

    private var metadata: MediaMetadataCompat = MediaMetadataCompat.Builder().build()
    private var artworkPath: String? = null
    private var artwork: Bitmap? = null
    private var loadingArtwork = false
    private var state: PlaybackStateCompat? = null
    private var foreground = false
    private var focus: AudioFocusRequest? = null
    private var resumeOnGain = false
    private var noisy: BroadcastReceiver? = null
    private var awaitingPlayback = false
    private val playExpired = Runnable {
        NativeBridge.nativeMedia("pause", 0)
        stopped()
    }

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
    }

    override fun onBind(intent: Intent?): IBinder? = null

    /** A headset button or the notification reached the service, possibly starting it. */
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        MediaHost.attached(this)
        // A foreground start must post the notification before a paused service can step down.
        if (!becomeForeground()) return START_NOT_STICKY
        intent?.let { dispatchButton(it) }
        if (state == null && !awaitingPlayback) stopped() else syncPlayback()
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        clearPlayRequest()
        MediaHost.detached(this)
        artworkPath = null
        release()
        session.release()
        super.onDestroy()
    }

    /** Routes a media-button intent through the session's active controls. */
    fun dispatchButton(intent: Intent) {
        val key = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_KEY_EVENT, KeyEvent::class.java)
        if (intent.action == Intent.ACTION_MEDIA_BUTTON && key?.action == KeyEvent.ACTION_DOWN) {
            when (key.keyCode) {
                KeyEvent.KEYCODE_MEDIA_PLAY -> {
                    if (key.repeatCount == 0) requestPlay()
                    return
                }
                KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE, KeyEvent.KEYCODE_HEADSETHOOK -> {
                    if (awaitingPlayback || state == null) {
                        if (key.repeatCount == 0) {
                            if (awaitingPlayback) pause() else requestPlay()
                        }
                        return
                    }
                }
                KeyEvent.KEYCODE_MEDIA_PAUSE, KeyEvent.KEYCODE_MEDIA_STOP -> {
                    if (awaitingPlayback) {
                        if (key.repeatCount == 0) pause()
                        return
                    }
                }
            }
        }
        MediaButtonReceiver.handleIntent(session, intent)
    }

    /** Keeps the service eligible for audio focus while a cold Play restores the queue. */
    private fun requestPlay() {
        if (!isPlaying()) {
            if (!becomeForeground()) return
            awaitingPlayback = true
            main.removeCallbacks(playExpired)
            main.postDelayed(playExpired, PLAY_START_TIMEOUT_MS)
        }
        NativeBridge.nativeMedia("play", 0)
    }

    private fun clearPlayRequest() {
        awaitingPlayback = false
        main.removeCallbacks(playExpired)
    }

    private fun pause() {
        if (resumeOnGain) cancelFocusResume()
        NativeBridge.nativeMedia("pause", 0)
        if (awaitingPlayback) {
            clearPlayRequest()
            if (state == null) stopped() else syncPlayback()
        }
    }

    /** Receives the latest player state before handling a service start. */
    fun take(metadata: MediaMetadataCompat?, artworkPath: String?, state: PlaybackStateCompat?) {
        this.state = state
        session.setPlaybackState(state)
        show(metadata ?: MediaMetadataCompat.Builder().build(), artworkPath)
    }

    /** Replaces the track and loads its artwork if the file changed. */
    fun show(track: MediaMetadataCompat, path: String?) {
        metadata = track
        if (artworkPath != path) {
            artworkPath = path
            artwork = null
            loadArtwork()
        }
        publishMetadata()
    }

    /** Publishes every position update. The notification only needs updates when controls change. */
    fun playback(next: PlaybackStateCompat) {
        val controlsChanged = state?.actions != next.actions || state?.state != next.state
        if (!isPlaying() && next.state == PlaybackStateCompat.STATE_PLAYING && resumeOnGain) {
            // An explicit play during an interruption needs a fresh focus request.
            abandonFocus()
        }
        state = next
        session.setPlaybackState(next)
        syncPlayback()
        if (controlsChanged) notifyListeners()
    }

    /** Keeps focus through a transient pause so Android can tell us when to resume. */
    private fun syncPlayback() {
        if (isPlaying()) {
            clearPlayRequest()
            if (!becomeForeground()) return
            if (!holdFocus()) {
                NativeBridge.nativeMedia("pause", 0)
                return
            }
            if (!wake.isHeld) wake.acquire(3 * 60 * 60 * 1000L)
            if (noisy == null) listenForNoisy()
        } else {
            if (wake.isHeld) wake.release()
            if (!resumeOnGain && !awaitingPlayback) {
                if (foreground) dropForeground(ServiceCompat.STOP_FOREGROUND_DETACH)
                release()
            }
        }
    }

    private fun isPlaying() = state?.state == PlaybackStateCompat.STATE_PLAYING

    fun stopped() {
        clearPlayRequest()
        MediaHost.detached(this)
        state = PlaybackStateCompat.Builder()
            .setState(PlaybackStateCompat.STATE_STOPPED, 0, 0f)
            .build()
        session.setPlaybackState(state)
        dropForeground(ServiceCompat.STOP_FOREGROUND_REMOVE)
        release()
        stopSelf()
    }

    private fun becomeForeground(): Boolean {
        if (foreground) return true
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
            if (isPlaying()) NativeBridge.nativeMedia("pause", 0)
            stopSelf()
            return false
        }
        foreground = true
        return true
    }

    private fun dropForeground(reason: Int) {
        foreground = false
        ServiceCompat.stopForeground(this, reason)
    }

    /** Gives up what only playing needs: audio focus, the wake lock and the headset watch. */
    private fun release() {
        abandonFocus()
        if (wake.isHeld) wake.release()
        noisy?.let { runCatching { unregisterReceiver(it) } }
        noisy = null
    }

    private fun abandonFocus() {
        val request = focus
        focus = null
        resumeOnGain = false
        request?.let { audio.abandonAudioFocusRequest(it) }
    }

    /** Requests focus after foreground promotion. Android can reject it. */
    private fun holdFocus(): Boolean {
        if (focus != null) return true
        lateinit var request: AudioFocusRequest
        request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build(),
            )
            .setOnAudioFocusChangeListener({ change ->
                if (focus !== request) return@setOnAudioFocusChangeListener
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS -> {
                        cancelFocusResume()
                        NativeBridge.nativeMedia("pause", 0)
                    }
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT,
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> if (!resumeOnGain) {
                        resumeOnGain = true
                        NativeBridge.nativeMedia("focus-lost", 0)
                    }
                    AudioManager.AUDIOFOCUS_GAIN ->
                        if (resumeOnGain) {
                            resumeOnGain = false
                            NativeBridge.nativeMedia("focus-gain", 0)
                        }
                }
            }, main)
            .build()
        focus = request
        if (audio.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return true
        focus = null
        android.util.Log.w("sonora", "media: audio focus was denied")
        return false
    }

    /** Ends a focus interruption when the system or listener cancels automatic resume. */
    private fun cancelFocusResume() {
        abandonFocus()
        if (!isPlaying()) syncPlayback()
    }

    /** Headphones unplugged pause the music, as every player does. */
    private fun listenForNoisy() {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) {
                    if (resumeOnGain) cancelFocusResume()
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

    /** Decodes one cover at a time and skips over tracks the listener has already passed. */
    private fun loadArtwork() {
        val path = artworkPath ?: return
        if (loadingArtwork) return
        loadingArtwork = true
        Thread {
            val bitmap = decodeArtwork(path)
            main.post {
                loadingArtwork = false
                if (artworkPath == path) {
                    artwork = bitmap
                    publishMetadata()
                } else {
                    loadArtwork()
                }
            }
        }.start()
    }

    /** Reads image dimensions before allocating the bitmap for the system media card. */
    private fun decodeArtwork(path: String): Bitmap? {
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, options)
        if (options.outWidth <= 0 || options.outHeight <= 0) return null
        val edge = maxOf(options.outWidth, options.outHeight)
        var sample = 1
        while (edge > MEDIA_ARTWORK_MAX_EDGE.toLong() * sample) sample *= 2
        options.inJustDecodeBounds = false
        options.inSampleSize = sample
        return BitmapFactory.decodeFile(path, options)
    }

    /** Android's system player reads artwork from the session metadata. */
    private fun publishMetadata() {
        session.setMetadata(artwork?.let {
            MediaMetadataCompat.Builder(metadata)
                .putBitmap(MediaMetadataCompat.METADATA_KEY_ART, it)
                .build()
        } ?: metadata)
        notifyListeners()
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
        val playing = isPlaying()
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
        override fun onPlay() = requestPlay()
        override fun onPause() = pause()
        override fun onStop() = onPause()
        override fun onSkipToNext() = NativeBridge.nativeMedia("next", 0)
        override fun onSkipToPrevious() = NativeBridge.nativeMedia("previous", 0)
        override fun onSeekTo(pos: Long) = NativeBridge.nativeMedia("seek", pos)
    }

    @Deprecated("Deprecated in Java")
    override fun onTaskRemoved(rootIntent: Intent?) {
        // Swiping the app from Recents keeps the music playing; a paused app has nothing to keep.
        if (!isPlaying()) stopSelf()
        super.onTaskRemoved(rootIntent)
    }
}
