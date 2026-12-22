package io.github.smolsame.fuka.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.R

/** The songs and artists the listener keeps out, each with a way back in. */
@Composable
fun BlockedPage(padding: PaddingValues) {
    val actions = LocalActions.current
    var blocked by remember { mutableStateOf(Fuka.core.blocked()) }
    // a song can be blocked in the player, which opens over this page
    val playing by Fuka.playing.collectAsStateWithLifecycle()
    LaunchedEffect(playing) { blocked = Fuka.core.blocked() }
    fun allow(work: () -> Unit) {
        work()
        blocked = Fuka.core.blocked()
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item {
            Row(Modifier.padding(horizontal = 8.dp)) {
                GlyphButton(R.drawable.ic_chevron_left, stringResource(R.string.back), onClick = actions.back)
            }
            Text(
                stringResource(R.string.blocked),
                Modifier.padding(horizontal = EDGE),
                style = MaterialTheme.typography.headlineLarge,
            )
        }
        if (blocked.artists.isEmpty() && blocked.songs.isEmpty()) {
            item { Message(stringResource(R.string.blocked_empty), icon = R.drawable.ic_ban) }
        }
        if (blocked.artists.isNotEmpty()) {
            item { SectionTitle(stringResource(R.string.blocked_artists)) }
            items(blocked.artists) { name ->
                BlockedRow(name, null) { allow { Fuka.core.allowArtist(name) } }
            }
        }
        if (blocked.songs.isNotEmpty()) {
            item { SectionTitle(stringResource(R.string.blocked_songs)) }
            items(blocked.songs) { song ->
                BlockedRow(song.title, song.artists) { allow { Fuka.core.allowSong(song.id) } }
            }
        }
    }
}

@Composable
private fun BlockedRow(name: String, detail: String?, onAllow: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(start = EDGE, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (!detail.isNullOrBlank()) {
                Text(
                    detail,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        GlyphButton(R.drawable.ic_x, stringResource(R.string.blocked_allow, name), onClick = onAllow)
    }
}
