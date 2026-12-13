package app.sonora.host

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.graphics.ImageDecoder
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
        private val loader = Executors.newSingleThreadExecutor()
        private var coverPath: String? = null
        private var cover: Bitmap? = null

        /** Replaces the view for every instance. Position changes do not affect the widget. */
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
            val path = artworkPath.takeIf { current != null }
            if (path != coverPath) {
                coverPath = path
                cover = null
                if (path != null) loadCover(context.applicationContext, path)
            }
            manager.updateAppWidget(ids, views(context, current, state, cover))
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
                    // The cache may have evicted the file. Keep the note in its place.
                    return@execute
                }
                context.mainExecutor.execute {
                    if (coverPath == path) {
                        cover = bitmap
                        MediaHost.refreshWidget(context)
                    }
                }
            }
        }

        private fun views(
            context: Context,
            current: MediaMetadataCompat?,
            state: PlaybackStateCompat?,
            cover: Bitmap?,
        ): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.media_widget)
            views.setImageViewBitmap(R.id.widget_cover, cover)
            views.setViewVisibility(R.id.widget_placeholder, if (cover == null) View.VISIBLE else View.GONE)
            val title = current?.getString(MediaMetadataCompat.METADATA_KEY_TITLE).orEmpty()
            val artist = current?.getString(MediaMetadataCompat.METADATA_KEY_ARTIST).orEmpty()
            views.setTextViewText(
                R.id.widget_title,
                title.ifEmpty { context.getString(R.string.app_name) },
            )
            views.setTextViewText(R.id.widget_artist, artist)
            views.setViewVisibility(R.id.widget_artist, if (artist.isEmpty()) View.GONE else View.VISIBLE)
            views.setOnClickPendingIntent(R.id.widget_track, MediaHost.open(context))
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
