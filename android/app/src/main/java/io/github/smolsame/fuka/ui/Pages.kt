package io.github.smolsame.fuka.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.R
import io.github.smolsame.fuka.Session
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.fuka_mobile.Card
import uniffi.fuka_mobile.Shelf
import uniffi.fuka_mobile.ShelfKind
import uniffi.fuka_mobile.Song

/** How many of the quick picks stand in the list at the top of the home page. */
private const val PICKS = 6

@Composable
private fun guest(): Boolean {
    val session by Fuka.session.collectAsStateWithLifecycle()
    return (session as? Session.In)?.profile?.guest != false
}

@Composable
private fun PageTitle(text: String, modifier: Modifier = Modifier, trailing: @Composable () -> Unit = {}) {
    Row(
        modifier.fillMaxWidth().padding(start = EDGE, end = 8.dp, top = 20.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.headlineLarge)
        trailing()
    }
}

/** The songs of a list, where a tap plays the list from there on. */
private fun LazyListScope.songs(songs: List<Song>, playing: String?, from: String?, menu: (Song) -> Unit) {
    // a playlist can hold one song twice, so a row is known by its place
    itemsIndexed(songs) { index, song ->
        SongRow(
            song,
            { Fuka.play(songs, index, from) },
            current = song.id != null && song.id == playing,
            onMenu = { menu(song) },
        )
    }
}

@Composable
private fun playingId(): String? {
    val playing by Fuka.playing.collectAsStateWithLifecycle()
    return playing?.now?.song?.id
}

@Composable
fun HomePage(padding: PaddingValues) {
    val actions = LocalActions.current
    val early by Fuka.home.collectAsStateWithLifecycle()
    val asked = ask { home() }
    // the shelves show as they arrive, ahead of the whole answer
    val shelves = (asked.answer as? Answer.Got)?.value ?: early
    val playing = playingId()
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item {
            Row(
                Modifier.fillMaxWidth().padding(start = EDGE, end = 8.dp, top = 20.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Mark(Modifier.size(36.dp))
                Spacer(Modifier.width(12.dp))
                Text(
                    stringResource(R.string.app_name),
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.headlineLarge.copy(fontWeight = FontWeight.Bold),
                )
                GlyphButton(R.drawable.ic_settings, stringResource(R.string.settings)) { actions.go(Place.Settings) }
            }
        }
        if (shelves.isEmpty()) item { Page(asked) { Message(stringResource(R.string.library_empty)) } }
        shelves.forEach { shelf -> shelf(shelf, playing, actions) }
        item { Spacer(Modifier.height(24.dp)) }
    }
}

private fun LazyListScope.shelf(shelf: Shelf, playing: String?, actions: Actions) {
    item {
        SectionTitle(
            when (shelf.kind) {
                ShelfKind.QUICK_PICKS -> stringResource(R.string.quick_picks)
                ShelfKind.LISTEN_AGAIN -> stringResource(R.string.listen_again)
                ShelfKind.TITLED -> shelf.title
            },
        )
    }
    if (shelf.kind == ShelfKind.QUICK_PICKS) {
        val songs = shelf.cards.mapNotNull(Card::song)
        itemsIndexed(songs.take(PICKS)) { index, song ->
            SongRow(
                song,
                { Fuka.play(songs, index) },
                current = song.id == playing,
                onMenu = { actions.menu(song, null) },
            )
        }
        return
    }
    item {
        LazyRow(
            contentPadding = PaddingValues(horizontal = EDGE),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            items(shelf.cards) { card ->
                CardTile(card, { actions.open(card, shelf.cards) }, card.song?.let { song -> { actions.menu(song, null) } })
            }
        }
    }
}

@Composable
fun SearchPage(padding: PaddingValues) {
    val actions = LocalActions.current
    var typed by rememberSaveable { mutableStateOf("") }
    var query by rememberSaveable { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    val keyboard = LocalFocusManager.current
    val started = playingId()
    var before by remember { mutableStateOf(started) }
    LaunchedEffect(typed) {
        // each letter would be a request of its own
        if (typed.isNotBlank()) delay(450)
        query = typed.trim()
    }
    LaunchedEffect(Unit) { if (typed.isEmpty()) focus.requestFocus() }

    Column(Modifier.fillMaxSize()) {
        TextField(
            typed,
            { typed = it },
            Modifier
                .statusBarsPadding()
                .fillMaxWidth()
                .padding(horizontal = EDGE, vertical = 12.dp)
                .focusRequester(focus),
            placeholder = { Text(stringResource(R.string.search_hint)) },
            leadingIcon = { Glyph(R.drawable.ic_search, null) },
            trailingIcon = {
                if (typed.isNotEmpty()) {
                    GlyphButton(R.drawable.ic_x, stringResource(R.string.clear)) {
                        typed = ""
                        focus.requestFocus()
                    }
                }
            },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions {
                query = typed.trim()
                keyboard.clearFocus()
            },
            singleLine = true,
            shape = RoundedCornerShape(14.dp),
            colors = TextFieldDefaults.colors(
                focusedIndicatorColor = Color.Transparent,
                unfocusedIndicatorColor = Color.Transparent,
                focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            ),
        )
        val rest = PaddingValues(bottom = padding.calculateBottomPadding())
        if (query.isEmpty()) return@Column Message(stringResource(R.string.search_empty))
        val playing = playingId()
        val results = rememberSaveable(query, saver = LazyListState.Saver) { LazyListState() }
        LaunchedEffect(results.isScrollInProgress, playing) {
            // scrolling through the results or playing one puts the keyboard away
            if (results.isScrollInProgress || playing != before) keyboard.clearFocus()
            before = playing
        }
        Page(ask(query) { search(query) }) { found ->
            val empty = found.songs.isEmpty() && found.albums.isEmpty() &&
                found.artists.isEmpty() && found.playlists.isEmpty()
            if (empty) return@Page Message(stringResource(R.string.search_nothing, query))
            LazyColumn(Modifier.fillMaxSize(), results, rest) {
                found.artists.firstOrNull()?.let { artist ->
                    item { CardRow(artist, { actions.open(artist) }) }
                }
                if (found.songs.isNotEmpty()) {
                    item { SectionTitle(stringResource(R.string.songs)) }
                    songs(found.songs, playing, query) { actions.menu(it, null) }
                }
                listOf(
                    R.string.albums to found.albums,
                    R.string.artists to found.artists.drop(1),
                    R.string.playlists to found.playlists,
                ).forEach { (title, cards) ->
                    if (cards.isEmpty()) return@forEach
                    item { SectionTitle(stringResource(title)) }
                    item {
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = EDGE),
                            horizontalArrangement = Arrangement.spacedBy(16.dp),
                        ) { items(cards) { card -> CardTile(card, { actions.open(card) }, null) } }
                    }
                }
                item { Spacer(Modifier.height(24.dp)) }
            }
        }
    }
}

@Composable
fun LibraryPage(padding: PaddingValues) {
    if (guest()) {
        Column(Modifier.padding(padding)) {
            PageTitle(stringResource(R.string.library))
            Message(
                stringResource(R.string.library_guest),
                icon = R.drawable.ic_library_big,
                action = stringResource(R.string.sign_in),
                onAction = Fuka::signOut,
            )
        }
        return
    }
    val actions = LocalActions.current
    var tab by rememberSaveable { mutableIntStateOf(0) }
    var creating by remember { mutableStateOf(false) }
    var made by remember { mutableIntStateOf(0) }
    val playing = playingId()
    val liked = stringResource(R.string.liked)

    Column(Modifier.fillMaxSize().padding(top = padding.calculateTopPadding())) {
        PageTitle(stringResource(R.string.library)) {
            GlyphButton(R.drawable.ic_plus, stringResource(R.string.new_playlist)) { creating = true }
        }
        LazyRow(
            Modifier.padding(vertical = 8.dp),
            contentPadding = PaddingValues(horizontal = EDGE),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            itemsIndexed(listOf(R.string.playlists, R.string.liked, R.string.albums, R.string.artists)) { index, name ->
                FilterChip(index == tab, { tab = index }, { Text(stringResource(name)) }, shape = CircleShape)
            }
        }
        val rest = PaddingValues(bottom = padding.calculateBottomPadding() + 24.dp)
        if (tab == 1) {
            Page(ask { likedSongs() }) { songs ->
                if (songs.isEmpty()) return@Page Message(stringResource(R.string.library_empty))
                LazyColumn(Modifier.fillMaxSize(), contentPadding = rest) {
                    item { PlayRow(songs, liked) }
                    songs(songs, playing, liked) { actions.menu(it, null) }
                }
            }
            return@Column
        }
        val asked = ask(tab, made) {
            when (tab) {
                0 -> playlists()
                2 -> savedAlbums()
                else -> savedArtists()
            }
        }
        Page(asked) { cards ->
            if (cards.isEmpty()) return@Page Message(stringResource(R.string.library_empty))
            LazyColumn(Modifier.fillMaxSize(), contentPadding = rest) {
                items(cards) { card -> CardRow(card, { actions.open(card) }) }
            }
        }
    }
    if (creating) {
        NewPlaylist({ creating = false }) {
            tab = 0
            made++
        }
    }
}

/** Asks for a name and makes a playlist of it. `onMade` gets its id. */
@Composable
fun NewPlaylist(onClose: () -> Unit, onMade: (String) -> Unit) {
    var name by rememberSaveable { mutableStateOf("") }
    val actions = LocalActions.current
    val failed = stringResource(R.string.failed)
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.new_playlist)) },
        text = {
            OutlinedTextField(name, { name = it }, label = { Text(stringResource(R.string.playlist_name)) }, singleLine = true)
        },
        confirmButton = {
            TextButton(
                {
                    onClose()
                    Fuka.scope.launch {
                        Fuka.asking({ actions.say(failed) }) { createPlaylist(name.trim()) }?.let(onMade)
                    }
                },
                enabled = name.isNotBlank(),
            ) { Text(stringResource(R.string.create)) }
        },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun PlayRow(songs: List<Song>, from: String) {
    Row(Modifier.padding(horizontal = EDGE, vertical = 12.dp), Arrangement.spacedBy(12.dp)) {
        Button(
            {
                Fuka.core.setShuffle(false)
                Fuka.play(songs, songs.indexOfFirst(Song::playable).coerceAtLeast(0), from)
            },
            Modifier.weight(1f).height(48.dp),
        ) {
            Glyph(R.drawable.ic_play_filled, null)
            Spacer(Modifier.width(10.dp))
            Text(stringResource(R.string.play))
        }
        FilledTonalButton(
            {
                Fuka.core.setShuffle(true)
                Fuka.play(songs, songs.indices.filter { songs[it].playable }.randomOrNull() ?: 0, from)
            },
            Modifier.weight(1f).height(48.dp),
        ) {
            Glyph(R.drawable.ic_shuffle, null)
            Spacer(Modifier.width(10.dp))
            Text(stringResource(R.string.shuffle), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun BackBar() {
    val actions = LocalActions.current
    Row(Modifier.padding(horizontal = 8.dp)) {
        GlyphButton(R.drawable.ic_chevron_left, stringResource(R.string.back), onClick = actions.back)
    }
}

@Composable
fun CollectionPage(id: String, playlist: Boolean, padding: PaddingValues) {
    val actions = LocalActions.current
    val playing = playingId()
    val asked = ask(id, playlist) { if (playlist) playlist(id) else album(id) }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item { BackBar() }
        when (val answer = asked.answer) {
            is Answer.Got -> {
                val page = answer.value
                item {
                    Row(Modifier.padding(horizontal = EDGE, vertical = 8.dp), verticalAlignment = Alignment.Bottom) {
                        Cover(page.cover, 132.dp, shape = RoundedCornerShape(12.dp))
                        Spacer(Modifier.width(18.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                page.title,
                                style = MaterialTheme.typography.headlineSmall,
                                maxLines = 4,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                page.subtitle,
                                Modifier.padding(top = 6.dp),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
                if (page.songs.isEmpty()) {
                    item { Message(stringResource(R.string.library_empty)) }
                } else {
                    item { PlayRow(page.songs, page.title) }
                    songs(page.songs, playing, page.title) { actions.menu(it, id.takeIf { page.editable }) }
                }
                item { Spacer(Modifier.height(24.dp)) }
            }
            else -> item { Page(asked) {} }
        }
    }
}

@Composable
fun ArtistPage(id: String, padding: PaddingValues) {
    val actions = LocalActions.current
    val playing = playingId()
    val asked = ask(id) { artist(id) }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item { BackBar() }
        when (val answer = asked.answer) {
            is Answer.Got -> {
                val page = answer.value
                item {
                    Row(Modifier.padding(horizontal = EDGE, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Cover(page.cover, 112.dp, shape = CircleShape)
                        Spacer(Modifier.width(18.dp))
                        Text(page.name, Modifier.weight(1f), style = MaterialTheme.typography.headlineLarge)
                    }
                }
                if (page.songs.isNotEmpty()) {
                    item { PlayRow(page.songs, page.name) }
                    item { SectionTitle(stringResource(R.string.popular)) }
                    songs(page.songs, playing, page.name) { actions.menu(it, null) }
                }
                if (page.albums.isNotEmpty()) {
                    item { SectionTitle(stringResource(R.string.albums)) }
                    item {
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = EDGE),
                            horizontalArrangement = Arrangement.spacedBy(16.dp),
                        ) { items(page.albums) { card -> CardTile(card, { actions.open(card) }, null) } }
                    }
                }
                item { Spacer(Modifier.height(24.dp)) }
            }
            else -> item { Page(asked) {} }
        }
    }
}
