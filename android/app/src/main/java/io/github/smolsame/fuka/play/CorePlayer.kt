package io.github.smolsame.fuka.play

import android.net.Uri
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import io.github.smolsame.fuka.Fuka
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import uniffi.fuka_mobile.Phase
import uniffi.fuka_mobile.Repeat
import uniffi.fuka_mobile.Song

/**
 * The core as Android's own player interface, which is what the notification, the lock screen, a
 * headset's buttons and a watch all talk to. It holds nothing itself.
 */
@OptIn(UnstableApi::class)
class CorePlayer(scope: CoroutineScope) : SimpleBasePlayer(Looper.getMainLooper()) {
    init {
        scope.launch {
            combine(Fuka.playing, Fuka.queue) { _, _ -> }.collect { invalidateState() }
        }
    }

    override fun getState(): State {
        val playing = Fuka.playing.value
        val now = playing?.now
        val song = now?.song ?: return State.Builder()
            .setAvailableCommands(Player.Commands.Builder().add(Player.COMMAND_GET_TIMELINE).build())
            .setPlaybackState(Player.STATE_IDLE)
            .build()
        val items = buildList {
            add(item(CURRENT, song, now.durationMs.toLong()))
            Fuka.queue.value.take(SHOWN).forEach { row ->
                add(item(row.uid, row.song, row.song.durationMs.toLong()))
            }
        }
        return State.Builder()
            .setAvailableCommands(COMMANDS)
            .setPlaylist(items)
            .setCurrentMediaItemIndex(0)
            .setPlaybackState(if (now.phase == Phase.LOADING) Player.STATE_BUFFERING else Player.STATE_READY)
            .setPlayWhenReady(playing.active, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
            .setContentPositionMs { playing.position() }
            .setPlaybackParameters(PlaybackParameters(now.speed.toInt() / 100f))
            .setShuffleModeEnabled(now.shuffle)
            .setRepeatMode(
                when (now.repeat) {
                    Repeat.OFF -> Player.REPEAT_MODE_OFF
                    Repeat.ALL -> Player.REPEAT_MODE_ALL
                    Repeat.ONE -> Player.REPEAT_MODE_ONE
                },
            )
            .build()
    }

    private fun item(uid: String, song: Song, length: Long): MediaItemData {
        val metadata = MediaMetadata.Builder()
            .setTitle(song.title)
            .setArtist(song.artists)
            .setAlbumTitle(song.album)
            .setArtworkUri(song.cover?.let { Uri.parse(Fuka.core.coversAt(it, ARTWORK.toUInt()).last()) })
            .build()
        return MediaItemData.Builder(uid)
            .setMediaItem(MediaItem.Builder().setMediaId(song.id ?: uid).setMediaMetadata(metadata).build())
            .setMediaMetadata(metadata)
            .setDurationUs(if (length > 0) length * 1000 else C.TIME_UNSET)
            .setIsSeekable(true)
            .build()
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean) = done {
        if (playWhenReady) Fuka.resume() else Fuka.pause()
    }

    override fun handlePrepare() = done {}

    override fun handleStop() = done { Fuka.pause() }

    override fun handleRelease() = done {}

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int) = done {
        when (seekCommand) {
            Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> Fuka.core.next()
            Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> Fuka.core.previous()
            else -> when (val row = Fuka.queue.value.getOrNull(mediaItemIndex - 1)) {
                null -> Fuka.core.seek(positionMs.coerceAtLeast(0).toULong())
                else -> Fuka.jumpTo(row.uid)
            }
        }
    }

    override fun handleSetShuffleModeEnabled(shuffleModeEnabled: Boolean) = done {
        Fuka.core.setShuffle(shuffleModeEnabled)
    }

    override fun handleSetRepeatMode(repeatMode: Int) = done {
        Fuka.core.setRepeat(
            when (repeatMode) {
                Player.REPEAT_MODE_ALL -> Repeat.ALL
                Player.REPEAT_MODE_ONE -> Repeat.ONE
                else -> Repeat.OFF
            },
        )
    }

    private inline fun done(work: () -> Unit): ListenableFuture<*> {
        work()
        return Futures.immediateVoidFuture()
    }

    companion object {
        private const val CURRENT = "current"

        /** How many upcoming songs the system is told about. */
        private const val SHOWN = 20
        const val ARTWORK = 720

        private val COMMANDS: Player.Commands = Player.Commands.Builder()
            .addAll(
                Player.COMMAND_PLAY_PAUSE,
                Player.COMMAND_PREPARE,
                Player.COMMAND_STOP,
                Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
                Player.COMMAND_SEEK_TO_NEXT,
                Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
                Player.COMMAND_SEEK_TO_PREVIOUS,
                Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
                Player.COMMAND_SEEK_TO_MEDIA_ITEM,
                Player.COMMAND_SET_SHUFFLE_MODE,
                Player.COMMAND_SET_REPEAT_MODE,
                Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
                Player.COMMAND_GET_TIMELINE,
                Player.COMMAND_GET_METADATA,
                Player.COMMAND_RELEASE,
            )
            .build()
    }
}
