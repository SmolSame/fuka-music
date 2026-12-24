package io.github.smolsame.fuka.ui

import android.content.Intent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.R
import io.github.smolsame.fuka.Session
import kotlinx.coroutines.launch
import uniffi.fuka_mobile.DownloadState
import uniffi.fuka_mobile.Song

/** How many of a song's artists the menu offers to block, which a long list of guests would fill. */
private const val BLOCKABLE = 2

/** What can be done with a song. `playlist` is the listener's own one it was opened from. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SongMenu(song: Song, playlist: String?, onClose: () -> Unit) {
    val actions = LocalActions.current
    val context = LocalContext.current
    val resources = LocalResources.current
    val session by Fuka.session.collectAsStateWithLifecycle()
    val guest = (session as? Session.In)?.profile?.guest != false
    var choosing by rememberSaveable { mutableStateOf(false) }
    var creating by rememberSaveable { mutableStateOf(false) }
    val failed = stringResource(if (song.local) R.string.failed_here else R.string.failed)
    val queued = stringResource(R.string.added_to_queue)
    val id = song.id
    val downloading = stringResource(R.string.download_started)
    val download = LocalDownloads.current[id]

    fun add(to: String, name: String) {
        onClose()
        Fuka.scope.launch {
            Fuka.asking({ actions.say(failed) }) { addToPlaylist(to, listOfNotNull(id)) } ?: return@launch
            Fuka.edited()
            actions.say(resources.getString(R.string.added_to_playlist, name))
        }
    }

    if (creating) {
        // a file can only go where files are kept, and the other way around
        return NewPlaylist(onClose, listOf(if (song.local) Keeping.Phone else Keeping.YouTube)) { made -> add(made.id, made.name) }
    }
    ModalBottomSheet(onClose, sheetState = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))) {
        Row(Modifier.padding(horizontal = EDGE).padding(bottom = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            Cover(song.cover, 52.dp)
            Spacer(Modifier.width(14.dp))
            Column {
                Text(song.title, style = MaterialTheme.typography.titleMedium, maxLines = 2)
                if (song.artists.isNotEmpty()) Text(song.artists, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
            }
        }
        HorizontalDivider()
        if (choosing) {
            Page(ask { if (song.local) localPlaylists().map { it.card(resources) } else ownPlaylists() }) { playlists ->
                LazyColumn(Modifier.heightIn(max = 420.dp)) {
                    item { Choice(R.drawable.ic_plus, stringResource(R.string.new_playlist)) { creating = true } }
                    items(playlists) { card -> CardRow(card, { add(card.id, card.title) }) }
                }
            }
            return@ModalBottomSheet
        }
        Column(Modifier.verticalScroll(rememberScrollState())) {
            Choice(R.drawable.ic_list_start, stringResource(R.string.play_next)) {
                Fuka.enqueue(listOf(song), true)
                actions.say(queued)
                onClose()
            }
            Choice(R.drawable.ic_list_end, stringResource(R.string.add_to_queue)) {
                Fuka.enqueue(listOf(song), false)
                actions.say(queued)
                onClose()
            }
            if (id != null && !song.local) {
                if (download != null && download != DownloadState.FAILED) {
                    Choice(R.drawable.ic_trash_2, stringResource(R.string.remove_download)) {
                        onClose()
                        Fuka.core.removeDownload(id)
                    }
                } else {
                    val label = if (download == null) R.string.download else R.string.download_again
                    Choice(R.drawable.ic_download, stringResource(label)) {
                        onClose()
                        Fuka.download(listOf(song))
                        actions.say(downloading)
                    }
                }
            }
            if (song.local || !guest) {
                Choice(R.drawable.ic_list_plus, stringResource(R.string.add_to_playlist)) { choosing = true }
            }
            if (playlist != null && id != null) {
                Choice(R.drawable.ic_trash_2, stringResource(R.string.remove_from_playlist)) {
                    onClose()
                    Fuka.scope.launch {
                        Fuka.asking({ actions.say(failed) }) { removeFromPlaylist(playlist, id) } ?: return@launch
                        Fuka.edited()
                    }
                }
            }
            song.albumId?.let { album ->
                Choice(R.drawable.ic_disc_3, stringResource(R.string.go_to_album)) {
                    onClose()
                    actions.go(Place.Album(album))
                }
            }
            song.artistId?.let { artist ->
                Choice(R.drawable.ic_user_round, stringResource(R.string.go_to_artist)) {
                    onClose()
                    actions.go(Place.Artist(artist))
                }
            }
            if (id != null && !song.local) {
                Choice(R.drawable.ic_send, stringResource(R.string.share)) {
                    onClose()
                    val send = Intent(Intent.ACTION_SEND)
                        .setType("text/plain")
                        .putExtra(Intent.EXTRA_TEXT, "https://music.youtube.com/watch?v=$id")
                    context.startActivity(Intent.createChooser(send, null))
                }
            }
            if (id != null) {
                Choice(R.drawable.ic_ban, stringResource(R.string.block_song)) {
                    onClose()
                    Fuka.core.blockSong(song)
                    actions.say(resources.getString(R.string.blocked_now, song.title))
                }
            }
            song.credits.filter(String::isNotBlank).take(BLOCKABLE).forEach { artist ->
                Choice(R.drawable.ic_ban, stringResource(R.string.block_artist, artist)) {
                    onClose()
                    Fuka.core.blockArtist(artist)
                    actions.say(resources.getString(R.string.blocked_now, artist))
                }
            }
            Spacer(Modifier.padding(bottom = 16.dp))
        }
    }
}

/** One line of a menu that slides up. */
@Composable
fun Choice(icon: Int, label: String, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = EDGE, vertical = 15.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Glyph(icon, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(18.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge)
    }
}
