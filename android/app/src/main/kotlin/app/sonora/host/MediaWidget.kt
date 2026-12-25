package app.sonora.host

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.graphics.Rect
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.support.v4.media.MediaMetadataCompat
import android.support.v4.media.session.PlaybackStateCompat
import android.view.KeyEvent
import android.view.View
import android.widget.RemoteViews
import app.sonora.R
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

/** Publishes the media session's track and transport controls to the launcher. */
class MediaWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        MediaHost.refreshWidget(context)
    }

    internal companion object {
        // A 320 px ARGB cover takes at most 400 KiB in the launcher's RemoteViews.
        private const val COVER_PX = 320

        // A new track is published before its cover file. The old cover stays up this long.
        private const val COVER_WAIT_MS = 1000L

        private val COVERS = intArrayOf(R.id.widget_cover_a, R.id.widget_cover_b)
        private val NAMES = intArrayOf(R.id.widget_names_a, R.id.widget_names_b)
        private val TITLES = intArrayOf(R.id.widget_title_a, R.id.widget_title_b)
        private val ARTISTS = intArrayOf(R.id.widget_artist_a, R.id.widget_artist_b)

        private val main = Handler(Looper.getMainLooper())
        private val loader = Executors.newSingleThreadExecutor()

        /** The file the current track asks for, which may still be loading. */
        private var wantedPath: String? = null

        /** The cover on show and its file. */
        private var coverPath: String? = null
        private var cover: Bitmap? = null

        /** The title and artist on show. */
        private var names: Pair<String, String>? = null

        /** The layer that shows the cover, and the one that shows the names. */
        private var coverLayer = 0
        private var namesLayer = 0

        /** Updates every instance. Position changes do not affect the widget. */
        fun update(
            context: Context,
            track: MediaMetadataCompat?,
            state: PlaybackStateCompat?,
            artworkPath: String?,
        ) {
            val manager = AppWidgetManager.getInstance(context)
            val provider = ComponentName(context, MediaWidget::class.java)
            val ids = manager.getAppWidgetIds(provider)
            if (ids.isEmpty()) return

            val current = track.takeIf { state != null }
            wantCover(context.applicationContext, artworkPath.takeIf { current != null }, current != null)
            val title = current?.getString(MediaMetadataCompat.METADATA_KEY_TITLE).orEmpty()
                .ifEmpty { context.getString(R.string.app_name) }
            val artist = current?.getString(MediaMetadataCompat.METADATA_KEY_ARTIST).orEmpty()
            val next = title to artist
            if (next != names) {
                names = next
                namesLayer = 1 - namesLayer
            }
            val open = if (current != null) MediaHost.openPlayer(context) else MediaHost.open(context)
            manager.updateAppWidget(ids, views(context, title, artist, state, open))
        }

        /** Loads the cover at [path]. A track without one keeps the old cover for a moment. */
        private fun wantCover(context: Context, path: String?, playing: Boolean) {
            if (path == wantedPath && (path != null || playing)) return
            wantedPath = path
            main.removeCallbacksAndMessages(null)
            when {
                path == coverPath -> {}
                path != null -> loadCover(context, path)
                playing -> main.postDelayed({
                    showCover(null, null)
                    MediaHost.refreshWidget(context)
                }, COVER_WAIT_MS)
                else -> showCover(null, null)
            }
        }

        /** Puts a cover on the hidden layer and makes that layer the visible one. */
        private fun showCover(path: String?, bitmap: Bitmap?) {
            coverPath = path
            if (bitmap === cover) return
            cover = bitmap
            coverLayer = 1 - coverLayer
        }

        /** A paused queue can have a widget without a running playback service. */
        private fun loadCover(context: Context, path: String) {
            loader.execute {
                val bitmap = try {
                    ImageDecoder.decodeBitmap(ImageDecoder.createSource(File(path))) { decoder, info, _ ->
                        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                        val size = info.size
                        val edge = maxOf(size.width, size.height)
                        if (edge > COVER_PX) {
                            decoder.setTargetSize(
                                (size.width * COVER_PX / edge).coerceAtLeast(1),
                                (size.height * COVER_PX / edge).coerceAtLeast(1),
                            )
                        }
                    }
                } catch (_: IOException) {
                    // The cache may have evicted the file. Show the note in its place.
                    null
                }
                context.mainExecutor.execute {
                    if (wantedPath == path) {
                        showCover(path, bitmap)
                        MediaHost.refreshWidget(context)
                    }
                }
            }
        }

        /**
         * The height of the widget over its width, from where its track was tapped, which is all of
         * it above the buttons. 0 when the launcher did not say, and on any but Samsung's: the
         * others fade the widget out before they show the app, so its cover starts in its place.
         */
        fun shape(context: Context, track: Rect?): Float {
            if (track == null || track.isEmpty) return 0f
            if (!Build.MANUFACTURER.equals("samsung", ignoreCase = true)) return 0f
            val buttons = context.resources.getDimension(R.dimen.widget_button_size) +
                context.resources.getDimension(R.dimen.widget_bottom_inset)
            return (track.height() + buttons) / track.width()
        }

        /**
         * Fills the visible layers only, so the launcher still has the old track to fade from.
         * A layer fades when its enabled state changes, and an update that repeats the state
         * starts no animation.
         */
        private fun views(
            context: Context,
            title: String,
            artist: String,
            state: PlaybackStateCompat?,
            open: PendingIntent,
        ): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.media_widget)
            views.setImageViewBitmap(COVERS[coverLayer], cover)
            // The first cover is opaque and stays put. The second one fades in and out above it.
            views.setBoolean(R.id.widget_cover_b, "setEnabled", coverLayer == 1)
            views.setBoolean(R.id.widget_placeholder, "setEnabled", cover == null)
            views.setTextViewText(TITLES[namesLayer], title)
            views.setTextViewText(ARTISTS[namesLayer], artist)
            views.setViewVisibility(
                ARTISTS[namesLayer],
                if (artist.isEmpty()) View.GONE else View.VISIBLE,
            )
            for (layer in NAMES.indices) {
                views.setBoolean(NAMES[layer], "setEnabled", layer == namesLayer)
            }
            views.setOnClickPendingIntent(R.id.widget_track, open)
            val playing = state?.state == PlaybackStateCompat.STATE_PLAYING
            views.setImageViewResource(
                R.id.widget_toggle,
                if (playing) R.drawable.ic_widget_pause else R.drawable.ic_widget_play,
            )
            views.setContentDescription(
                R.id.widget_toggle,
                context.getString(
                    if (playing) R.string.notification_pause else R.string.notification_play,
                ),
            )
            views.setOnClickPendingIntent(
                R.id.widget_toggle,
                MediaHost.button(context, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE, 100),
            )

            val actions = state?.actions ?: 0L
            views.setViewVisibility(
                R.id.widget_previous,
                if (actions and PlaybackStateCompat.ACTION_SKIP_TO_PREVIOUS != 0L) {
                    View.VISIBLE
                } else {
                    View.INVISIBLE
                },
            )
            views.setOnClickPendingIntent(
                R.id.widget_previous,
                MediaHost.button(context, KeyEvent.KEYCODE_MEDIA_PREVIOUS, 101),
            )
            views.setViewVisibility(
                R.id.widget_next,
                if (actions and PlaybackStateCompat.ACTION_SKIP_TO_NEXT != 0L) {
                    View.VISIBLE
                } else {
                    View.INVISIBLE
                },
            )
            views.setOnClickPendingIntent(
                R.id.widget_next,
                MediaHost.button(context, KeyEvent.KEYCODE_MEDIA_NEXT, 102),
            )
            return views
        }
    }
}
