package app.sonora.host

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.support.v4.media.MediaMetadataCompat
import android.support.v4.media.session.PlaybackStateCompat
import android.view.KeyEvent
import android.view.View
import android.widget.RemoteViews
import app.sonora.R

/** Publishes the media session's track and transport controls to the launcher. */
class MediaWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        MediaHost.refreshWidget(context)
    }

    internal companion object {
        /** Replaces the view for every instance. Position changes do not affect the widget. */
        fun update(context: Context, track: MediaMetadataCompat?, state: PlaybackStateCompat?) {
            val manager = AppWidgetManager.getInstance(context)
            val provider = ComponentName(context, MediaWidget::class.java)
            val ids = manager.getAppWidgetIds(provider)
            if (ids.isEmpty()) return

            val views = RemoteViews(context.packageName, R.layout.media_widget)
            val current = track.takeIf { state != null }
            val title = current?.getString(MediaMetadataCompat.METADATA_KEY_TITLE).orEmpty()
            val artist = current?.getString(MediaMetadataCompat.METADATA_KEY_ARTIST).orEmpty()
            views.setTextViewText(
                R.id.widget_title,
                title.ifEmpty { context.getString(R.string.app_name) },
            )
            views.setTextViewText(R.id.widget_artist, artist)
            views.setViewVisibility(R.id.widget_artist, if (artist.isEmpty()) View.GONE else View.VISIBLE)
            views.setOnClickPendingIntent(R.id.widget_track, MediaHost.open(context))
            views.setViewVisibility(R.id.widget_controls, if (state == null) View.GONE else View.VISIBLE)

            if (state != null) {
                val playing = state.state == PlaybackStateCompat.STATE_PLAYING
                views.setImageViewResource(
                    R.id.widget_toggle,
                    if (playing) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play,
                )
                views.setContentDescription(
                    R.id.widget_toggle,
                    context.getString(
                        if (playing) R.string.notification_pause else R.string.notification_play,
                    ),
                )
                views.setOnClickPendingIntent(
                    R.id.widget_toggle,
                    MediaHost.button(
                        context,
                        if (playing) KeyEvent.KEYCODE_MEDIA_PAUSE else KeyEvent.KEYCODE_MEDIA_PLAY,
                        100,
                    ),
                )
                views.setViewVisibility(
                    R.id.widget_previous,
                    if (state.actions and PlaybackStateCompat.ACTION_SKIP_TO_PREVIOUS != 0L) {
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
                    if (state.actions and PlaybackStateCompat.ACTION_SKIP_TO_NEXT != 0L) {
                        View.VISIBLE
                    } else {
                        View.INVISIBLE
                    },
                )
                views.setOnClickPendingIntent(
                    R.id.widget_next,
                    MediaHost.button(context, KeyEvent.KEYCODE_MEDIA_NEXT, 102),
                )
            }
            manager.updateAppWidget(ids, views)
        }
    }
}
