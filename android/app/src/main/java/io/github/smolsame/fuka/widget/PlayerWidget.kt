package io.github.smolsame.fuka.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.view.View
import android.widget.RemoteViews
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.request.transformations
import coil3.toBitmap
import coil3.transform.RoundedCornersTransformation
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.MainActivity
import io.github.smolsame.fuka.Picture
import io.github.smolsame.fuka.Playing
import io.github.smolsame.fuka.R
import io.github.smolsame.fuka.play.PlaybackService
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChangedBy
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.launch

/** What plays, with its controls, on the home screen. */
class PlayerWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        Fuka.playing.value?.let { playing -> Fuka.scope.launch { draw(context.applicationContext, playing) } }
    }

    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            TOGGLE -> press(context) { Fuka.toggle() }
            NEXT -> press(context) { Fuka.core.next() }
            PREVIOUS -> press(context) { Fuka.core.previous() }
            else -> super.onReceive(context, intent)
        }
    }

    /**
     * Does what a button says with the playback service up, which then stays for as long as the
     * music plays. The app may not have been running at all.
     */
    private fun press(context: Context, work: () -> Unit) {
        val app = context.applicationContext
        val pending = goAsync()
        val token = SessionToken(app, ComponentName(app, PlaybackService::class.java))
        val controller = MediaController.Builder(app, token).buildAsync()
        controller.addListener(
            {
                work()
                Fuka.scope.launch {
                    delay(HOLD)
                    MediaController.releaseFuture(controller)
                    pending.finish()
                }
            },
            app.mainExecutor,
        )
    }

    companion object {
        private const val TOGGLE = "io.github.smolsame.fuka.TOGGLE"
        private const val NEXT = "io.github.smolsame.fuka.NEXT"
        private const val PREVIOUS = "io.github.smolsame.fuka.PREVIOUS"
        private const val COVER = 220

        /** How long the service is held for the music to start in. A receiver has ten seconds. */
        private const val HOLD = 8_000L

        /** Draws the widgets again whenever what they show changes. */
        fun follow(context: Context) {
            Fuka.scope.launch {
                Fuka.playing.filterNotNull()
                    .distinctUntilChangedBy { Triple(it.now.song?.id, it.now.song?.cover, it.active) }
                    .collect { draw(context, it) }
            }
        }

        private suspend fun draw(context: Context, playing: Playing) {
            val manager = AppWidgetManager.getInstance(context) ?: return
            val widgets = ComponentName(context, PlayerWidget::class.java)
            if (manager.getAppWidgetIds(widgets).isEmpty()) return
            val song = playing.now.song
            val views = RemoteViews(context.packageName, R.layout.widget)
            views.setTextViewText(R.id.title, song?.title ?: context.getString(R.string.app_name))
            views.setTextViewText(R.id.artists, song?.artists ?: context.getString(R.string.slogan))
            views.setImageViewResource(R.id.toggle, if (playing.active) R.drawable.ic_pause_filled else R.drawable.ic_play_filled)
            views.setContentDescription(R.id.toggle, context.getString(if (playing.active) R.string.pause else R.string.play))
            val controls = if (song == null) View.GONE else View.VISIBLE
            listOf(R.id.previous, R.id.toggle, R.id.next).forEach { views.setViewVisibility(it, controls) }
            views.setOnClickPendingIntent(R.id.previous, button(context, PREVIOUS))
            views.setOnClickPendingIntent(R.id.toggle, button(context, TOGGLE))
            views.setOnClickPendingIntent(R.id.next, button(context, NEXT))
            views.setOnClickPendingIntent(
                R.id.widget,
                PendingIntent.getActivity(
                    context,
                    2,
                    Intent(context, MainActivity::class.java),
                    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                ),
            )
            when (val cover = song?.cover?.let { cover(context, it) }) {
                null -> views.setImageViewResource(R.id.cover, R.drawable.widget_mark)
                else -> views.setImageViewBitmap(R.id.cover, cover)
            }
            manager.updateAppWidget(widgets, views)
        }

        private suspend fun cover(context: Context, url: String): Bitmap? {
            val request = ImageRequest.Builder(context)
                .data(Picture(url, COVER))
                .size(COVER)
                // the launcher draws it in its own process, which a hardware bitmap does not reach
                .allowHardware(false)
                .transformations(RoundedCornersTransformation(COVER / 7f))
                .build()
            return (SingletonImageLoader.get(context).execute(request) as? SuccessResult)?.image?.toBitmap()
        }

        private fun button(context: Context, action: String): PendingIntent = PendingIntent.getBroadcast(
            context,
            0,
            Intent(context, PlayerWidget::class.java).setAction(action),
            PendingIntent.FLAG_IMMUTABLE,
        )
    }
}
