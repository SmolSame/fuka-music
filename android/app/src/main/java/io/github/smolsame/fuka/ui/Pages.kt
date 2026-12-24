package io.github.smolsame.fuka.ui

import android.content.res.Resources
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil3.compose.AsyncImage
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.Picture
import io.github.smolsame.fuka.R
import io.github.smolsame.fuka.Session
import io.github.smolsame.fuka.work.Installing
import io.github.smolsame.fuka.work.Updates
import io.github.smolsame.fuka.work.held
import io.github.smolsame.fuka.work.importLine
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.fuka_mobile.Card
import uniffi.fuka_mobile.CardKind
import uniffi.fuka_mobile.CollectionPage
import uniffi.fuka_mobile.DownloadProgress
import uniffi.fuka_mobile.DownloadState
import uniffi.fuka_mobile.ImportProgress
import uniffi.fuka_mobile.LocalPlaylist
import uniffi.fuka_mobile.Shelf
import uniffi.fuka_mobile.ShelfKind
import uniffi.fuka_mobile.Song

/** What the liked songs go by as a playlist, here and on YouTube. */
private const val LIKED = "LM"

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
                GlyphButton(R.drawable.ic_palette, stringResource(R.string.theme)) { actions.go(Place.Themes) }
                GlyphButton(R.drawable.ic_settings, stringResource(R.string.settings)) { actions.go(Place.Settings) }
            }
        }
        item { UpdateCard() }
        if (shelves.isEmpty()) {
            item {
                val downloads by Fuka.downloads.collectAsStateWithLifecycle()
                val cut = (asked.answer as? Answer.Failed)?.failure is uniffi.fuka_mobile.Failure.Offline
                val files = (ask { localPlaylists() }.answer as? Answer.Got)?.value.orEmpty()
                if (cut && (downloads.songs.isNotEmpty() || files.isNotEmpty())) {
                    Message(
                        stringResource(R.string.downloads_offline),
                        icon = R.drawable.ic_wifi_off,
                        action = stringResource(R.string.library),
                        onAction = { actions.go(Place.Library) },
                    )
                } else {
                    Page(asked) { Message(stringResource(R.string.library_empty)) }
                }
            }
        }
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
fun SearchField(
    text: String,
    onText: (String) -> Unit,
    hint: String,
    modifier: Modifier = Modifier,
    focus: FocusRequester = remember { FocusRequester() },
    onSearch: () -> Unit = {},
) {
    val keyboard = LocalFocusManager.current
    TextField(
        text,
        onText,
        modifier.fillMaxWidth().focusRequester(focus),
        placeholder = { Text(hint) },
        leadingIcon = { Glyph(R.drawable.ic_search, null) },
        trailingIcon = {
            if (text.isNotEmpty()) {
                GlyphButton(R.drawable.ic_x, stringResource(R.string.clear)) {
                    onText("")
                    focus.requestFocus()
                }
            }
        },
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions {
            onSearch()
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
        SearchField(
            typed,
            { typed = it },
            stringResource(R.string.search_hint),
            Modifier.statusBarsPadding().padding(horizontal = EDGE, vertical = 12.dp),
            focus,
        ) { query = typed.trim() }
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

/** Says a newer version is out, until it is opened or sent away. */
@Composable
fun UpdateCard() {
    val release by Updates.release.collectAsStateWithLifecycle()
    val installing by Updates.installing.collectAsStateWithLifecycle()
    val found = release ?: return
    val context = LocalContext.current
    Surface(
        Modifier.fillMaxWidth().padding(horizontal = EDGE, vertical = 12.dp),
        shape = RoundedCornerShape(14.dp),
        color = MaterialTheme.colorScheme.primaryContainer,
    ) {
        Row(Modifier.padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            val step = installing
            Text(
                when (step) {
                    is Installing.Fetching -> stringResource(R.string.update_fetching, (step.share * 100).toInt())
                    Installing.Handed -> stringResource(R.string.update_handed)
                    Installing.Failed -> stringResource(R.string.update_refused)
                    Installing.Idle -> stringResource(R.string.update_found, found.version)
                },
                Modifier.weight(1f).padding(vertical = 14.dp),
                style = MaterialTheme.typography.bodyLarge,
            )
            // the page stays the way in where the app cannot do it itself
            if (found.file == null || step == Installing.Failed) {
                TextButton({ openPage(context, found.page) }) { Text(stringResource(R.string.update_open)) }
            } else {
                TextButton({ Updates.install(context.applicationContext, found) }, enabled = step !is Installing.Fetching) {
                    Text(stringResource(R.string.update_install))
                }
            }
            GlyphButton(R.drawable.ic_x, stringResource(R.string.close)) { Updates.dismiss(context) }
        }
    }
}

private enum class Shelving(val label: Int) {
    Playlists(R.string.playlists),
    Phone(R.string.on_phone),
    Liked(R.string.liked),
    Albums(R.string.albums),
    Artists(R.string.artists),
    Downloads(R.string.downloads),
    ;

    /** Whether it lists what is on the phone, which needs no account. */
    val here get() = this == Phone || this == Downloads
}

@Composable
fun LibraryPage(padding: PaddingValues) {
    val session by Fuka.session.collectAsStateWithLifecycle()
    val guest = guest()
    val actions = LocalActions.current
    var picked by rememberSaveable { mutableStateOf(Shelving.Playlists) }
    val tabs = Shelving.entries.filter { it.here || !guest }
    val tab = picked.takeIf(tabs::contains) ?: tabs.first()
    var creating by rememberSaveable { mutableStateOf(false) }
    var importing by rememberSaveable { mutableStateOf(false) }
    val playing = playingId()
    val liked = stringResource(R.string.liked)
    val imported by Fuka.imported.collectAsStateWithLifecycle()

    Column(Modifier.fillMaxSize().padding(top = padding.calculateTopPadding())) {
        PageTitle(stringResource(R.string.library)) {
            GlyphButton(R.drawable.ic_plus, stringResource(R.string.new_playlist)) { creating = true }
        }
        LazyRow(
            Modifier.padding(vertical = 8.dp),
            contentPadding = PaddingValues(horizontal = EDGE),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(tabs) { entry ->
                FilterChip(entry == tab, { picked = entry }, { Text(stringResource(entry.label)) }, shape = CircleShape)
            }
        }
        ImportCard()
        val rest = PaddingValues(bottom = padding.calculateBottomPadding() + 24.dp)
        when (tab) {
            Shelving.Downloads -> DownloadsList(rest, playing, session)
            Shelving.Phone -> PhonePlaylists(rest, session) { creating = true }
            Shelving.Liked -> Page(ask { likedSongs() }) { songs ->
                if (songs.isEmpty()) return@Page Message(stringResource(R.string.library_empty))
                val page = CollectionPage(LIKED, liked, "", songs.first().cover, songs, editable = false, local = false)
                LazyColumn(Modifier.fillMaxSize(), contentPadding = rest) {
                    item { PlayRow(songs, liked) { DownloadSetButton(page, CardKind.PLAYLIST) } }
                    songs(songs, playing, liked) { actions.menu(it, null) }
                }
            }
            else -> Page(
                ask(tab, imported) {
                    when (tab) {
                        Shelving.Albums -> savedAlbums()
                        Shelving.Artists -> savedArtists()
                        else -> playlists()
                    }
                }.afterEdits(),
            ) { cards ->
                if (cards.isEmpty()) return@Page Message(stringResource(R.string.library_empty))
                LazyColumn(Modifier.fillMaxSize(), contentPadding = rest) {
                    items(cards) { card -> CardRow(card, { actions.open(card) }) }
                }
            }
        }
    }
    if (importing) SpotifyImport { importing = false }
    if (creating) {
        NewPlaylist(
            { creating = false },
            when {
                guest -> listOf(Keeping.Phone)
                tab == Shelving.Phone -> listOf(Keeping.Phone, Keeping.YouTube)
                else -> listOf(Keeping.YouTube, Keeping.Phone)
            },
            onSpotify = {
                creating = false
                importing = true
            },
        ) { made ->
            picked = if (made.keeping == Keeping.Phone) Shelving.Phone else Shelving.Playlists
            // an empty one opens on the way to fill it
            if (made.keeping == Keeping.Phone) actions.go(Place.Playlist(made.id))
        }
    }
}

/** Asks the core how something is getting on, for as long as it is shown. */
@Composable
private fun <T> watching(key: Any?, look: () -> T?): T? {
    var state by remember { mutableStateOf<T?>(null) }
    LaunchedEffect(key) {
        while (true) {
            state = look()
            if (state == null) break
            delay(500)
        }
    }
    return state
}

/** What is under way, how far it has got, and a way to stop it. */
@Composable
private fun WorkCard(title: String, detail: String, fraction: Float?, onStop: () -> Unit) {
    Surface(
        Modifier.fillMaxWidth().padding(horizontal = EDGE, vertical = 8.dp),
        shape = RoundedCornerShape(14.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(Modifier.padding(start = 16.dp, end = 4.dp, bottom = 14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).padding(top = 10.dp, bottom = 10.dp)) {
                    Text(title, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        detail,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                GlyphButton(R.drawable.ic_x, stringResource(R.string.cancel), onClick = onStop)
            }
            val bar = Modifier.fillMaxWidth().padding(end = 12.dp)
            if (fraction == null) LinearProgressIndicator(bar) else LinearProgressIndicator({ fraction }, bar)
        }
    }
}

@Composable
private fun ImportCard() {
    val importing by Fuka.importing.collectAsStateWithLifecycle()
    if (!importing) return
    val state = watching(Unit) { Fuka.core.importProgress() ?: ImportProgress(0u, 0u, false) } ?: return
    WorkCard(
        stringResource(R.string.importing),
        importLine(LocalContext.current, state),
        if (state.total > 0u) state.looked.toFloat() / state.total.toFloat() else null,
    ) { Fuka.core.stopImport() }
}

/** Everything on the phone: the albums and playlists first, then every song. */
@Composable
private fun DownloadsList(rest: PaddingValues, playing: String?, session: Session) {
    val actions = LocalActions.current
    val context = LocalContext.current
    val page by Fuka.downloads.collectAsStateWithLifecycle()
    val name = stringResource(R.string.downloads)
    val progress: DownloadProgress? = watching(page) { Fuka.core.downloadProgress() }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = rest) {
        progress?.let { state ->
            item(key = "progress") {
                WorkCard(
                    stringResource(R.string.downloading),
                    held(context, state.hold)
                        ?: stringResource(R.string.progress_count, state.done.toInt(), state.total.toInt()),
                    state.fraction,
                ) { Fuka.core.stopDownloads() }
            }
        }
        if (page.songs.isEmpty()) {
            item { Message(stringResource(R.string.downloads_empty), icon = R.drawable.ic_download) }
        } else {
            val here = page.songs.filter { it.state == DownloadState.DONE }.map { it.song }
            if (here.isNotEmpty()) item { PlayRow(here, name) }
            items(page.sets) { set ->
                val count = stringResource(R.string.set_count, set.done.toInt(), set.songs.toInt())
                CardRow(set.card.copy(subtitle = count), { actions.open(set.card) })
            }
            item { SectionTitle(stringResource(R.string.songs)) }
            itemsIndexed(page.songs) { _, row ->
                SongRow(
                    // one that is not in yet plays only with a network
                    row.song.copy(playable = row.state == DownloadState.DONE || session is Session.In),
                    {
                        val at = here.indexOf(row.song)
                        if (at >= 0) Fuka.play(here, at, name) else Fuka.play(listOf(row.song), 0, name)
                    },
                    current = row.song.id == playing,
                    onMenu = { actions.menu(row.song, null) },
                )
            }
        }
        signInNote(session)
    }
}

/** Tells a guest what an account would add. */
private fun LazyListScope.signInNote(session: Session) {
    if ((session as? Session.In)?.profile?.guest != true) return
    item {
        Message(
            stringResource(R.string.library_guest),
            icon = R.drawable.ic_library_big,
            action = stringResource(R.string.sign_in),
            onAction = Fuka::signOut,
        )
    }
}

/** The playlist as the row of a list. */
fun LocalPlaylist.card(resources: Resources): Card {
    val count = resources.getQuantityString(R.plurals.songs_in, songs.toInt(), songs.toInt())
    return Card(CardKind.PLAYLIST, id, name, count, cover, null)
}

/** The playlists of files on the phone. */
@Composable
private fun PhonePlaylists(rest: PaddingValues, session: Session, onNew: () -> Unit) {
    val actions = LocalActions.current
    val resources = LocalResources.current
    Page(ask { localPlaylists() }.afterEdits()) { playlists ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = rest) {
            if (playlists.isEmpty()) {
                item {
                    Message(
                        stringResource(R.string.phone_empty),
                        icon = R.drawable.ic_file_music,
                        action = stringResource(R.string.new_playlist),
                        onAction = onNew,
                    )
                }
            }
            items(playlists) { playlist ->
                val card = playlist.card(resources)
                CardRow(card, { actions.open(card) })
            }
            signInNote(session)
        }
    }
}

/** Downloads a whole album or playlist, or removes it once it is all in. */
@Composable
private fun DownloadSetButton(page: CollectionPage, kind: CardKind) {
    val actions = LocalActions.current
    val downloads by Fuka.downloads.collectAsStateWithLifecycle()
    val marks = LocalDownloads.current
    var removing by remember { mutableStateOf(false) }
    val started = stringResource(R.string.download_started)
    val kept = downloads.sets.any { it.card.kind == kind && it.card.id == page.id }
    val whole = kept && page.songs.all { !it.playable || (marks[it.id] ?: DownloadState.FAILED) != DownloadState.FAILED }
    FilledTonalIconButton(
        {
            if (whole) {
                removing = true
            } else {
                Fuka.download(page, kind)
                actions.say(started)
            }
        },
        Modifier.size(48.dp),
    ) {
        Glyph(
            if (whole) R.drawable.ic_circle_arrow_down else R.drawable.ic_download,
            stringResource(
                when {
                    whole -> R.string.remove_download
                    kept -> R.string.download_update
                    else -> R.string.download_all
                },
            ),
            tint = if (whole) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
        )
    }
    if (removing) {
        AlertDialog(
            onDismissRequest = { removing = false },
            title = { Text(stringResource(R.string.remove_download)) },
            text = { Text(page.title) },
            confirmButton = {
                TextButton({
                    removing = false
                    Fuka.core.removeDownloadedSet(kind, page.id)
                }) { Text(stringResource(R.string.remove)) }
            },
            dismissButton = { TextButton({ removing = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

/** Where a playlist is kept: in the account, or on the phone for the files there. */
enum class Keeping(val label: Int, val icon: Int) {
    YouTube(R.string.keep_youtube, R.drawable.ic_library_big),
    Phone(R.string.on_phone, R.drawable.ic_smartphone),
}

/** A playlist that was just made. */
class NewList(val id: String, val name: String, val keeping: Keeping)

/** Asks for a name and makes a playlist of it, kept in one of `places`, the first by default. */
@Composable
fun NewPlaylist(onClose: () -> Unit, places: List<Keeping>, onSpotify: (() -> Unit)? = null, onMade: (NewList) -> Unit) {
    var name by rememberSaveable { mutableStateOf("") }
    var keeping by rememberSaveable { mutableStateOf(places.first()) }
    val actions = LocalActions.current
    val failed = stringResource(if (keeping == Keeping.Phone) R.string.failed_here else R.string.failed)
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.new_playlist)) },
        text = {
            Column {
                OutlinedTextField(
                    name,
                    { name = it },
                    Modifier.fillMaxWidth(),
                    label = { Text(stringResource(R.string.playlist_name)) },
                    singleLine = true,
                )
                if (places.size > 1) {
                    FlowRow(Modifier.padding(top = 12.dp), Arrangement.spacedBy(8.dp)) {
                        places.sorted().forEach { place ->
                            FilterChip(
                                place == keeping,
                                { keeping = place },
                                { Text(stringResource(place.label), maxLines = 1) },
                                leadingIcon = { Icon(painterResource(place.icon), null, Modifier.size(18.dp)) },
                                shape = CircleShape,
                            )
                        }
                    }
                }
                if (keeping == Keeping.Phone) {
                    Text(
                        stringResource(R.string.keep_phone_detail),
                        Modifier.padding(top = 12.dp),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
                if (onSpotify != null && keeping == Keeping.YouTube) {
                    TextButton(onSpotify, Modifier.padding(top = 8.dp)) { Text(stringResource(R.string.import_spotify)) }
                }
            }
        },
        confirmButton = {
            TextButton(
                {
                    onClose()
                    val given = name.trim()
                    val where = keeping
                    Fuka.scope.launch {
                        val id = Fuka.asking({ actions.say(failed) }) {
                            when (where) {
                                Keeping.Phone -> createLocalPlaylist(given, emptyList()).id
                                Keeping.YouTube -> createPlaylist(given)
                            }
                        } ?: return@launch
                        Fuka.edited()
                        onMade(NewList(id, given, where))
                    }
                },
                enabled = name.isNotBlank(),
            ) { Text(stringResource(R.string.create)) }
        },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

/** How tall the picture at the top of a page is, and how far down the page's own head starts. */
private val BLEED = 380.dp
private val HEADROOM = 112.dp

/**
 * The cover of a page run up under the clock and out to both sides. It starts to melt into the page
 * at [melt] of its height and is mostly gone at [thin].
 */
@Composable
fun BleedingArt(url: String?, tall: Dp, modifier: Modifier = Modifier, melt: Float = 0.42f, thin: Float = 0.72f) {
    if (url == null) return
    val wide = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
    val edge = LocalWindowInfo.current.containerSize.width
    AsyncImage(
        Picture(url, edge),
        null,
        modifier
            .size(wide, tall)
            .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
            .drawWithContent {
                drawContent()
                drawRect(
                    Brush.verticalGradient(melt to Color.Black, thin to Color.Black.copy(alpha = 0.34f), 1f to Color.Transparent),
                    blendMode = BlendMode.DstIn,
                )
            },
        contentScale = ContentScale.Crop,
        alignment = BiasAlignment(0f, -0.28f),
    )
}

/** The top of a page that has a picture: the picture itself where glass is drawn, and the way back. */
@Composable
private fun PageTop(cover: String?, padding: PaddingValues) {
    if (LocalGlass.current == null || cover == null) return BackBar()
    val above = padding.calculateTopPadding()
    val aside = padding.calculateLeftPadding(LocalLayoutDirection.current)
    // The list drops the picture once this row has scrolled out, so it is gone by then.
    var left by remember { mutableFloatStateOf(1f) }
    val lead = with(LocalDensity.current) { above.toPx() }
    Box(Modifier.onGloballyPositioned { left = ((it.positionInRoot().y + it.size.height * 0.9f) / (lead + it.size.height * 0.9f)).coerceIn(0f, 1f) }) {
        // it takes no room in the list, so the page's head lies over it
        BleedingArt(
            cover,
            BLEED,
            Modifier.layout { art, limits ->
                val placed = art.measure(limits.copy(minWidth = 0, maxWidth = Constraints.Infinity, minHeight = 0, maxHeight = Constraints.Infinity))
                layout(0, 0) { placed.place(-aside.roundToPx(), -above.roundToPx()) }
            }.graphicsLayer { alpha = left },
            melt = 0.24f,
            thin = 0.58f,
        )
        Column {
            BackBar(bare = true)
            Spacer(Modifier.height(HEADROOM))
        }
    }
}

@Composable
private fun PlayRow(songs: List<Song>, from: String, trailing: @Composable () -> Unit = {}) {
    Row(Modifier.padding(horizontal = EDGE, vertical = 12.dp), Arrangement.spacedBy(12.dp)) {
        Button(
            { Fuka.open(songs, false, from) },
            Modifier.weight(1f).height(48.dp),
            contentPadding = PaddingValues(horizontal = 14.dp),
        ) {
            Glyph(R.drawable.ic_play_filled, null)
            Spacer(Modifier.width(10.dp))
            Text(stringResource(R.string.play))
        }
        FilledTonalButton(
            { Fuka.open(songs, true, from) },
            // the longer label gets the wider button
            Modifier.weight(1.5f).height(48.dp),
            contentPadding = PaddingValues(horizontal = 14.dp),
        ) {
            Glyph(R.drawable.ic_shuffle, null)
            Spacer(Modifier.width(10.dp))
            Text(stringResource(R.string.shuffle), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        trailing()
    }
}

@Composable
private fun BackBar(bare: Boolean = false) {
    val actions = LocalActions.current
    Row(Modifier.padding(horizontal = 8.dp)) {
        GlassButton(
            R.drawable.ic_chevron_left,
            stringResource(R.string.back),
            42.dp,
            if (LocalGlass.current == null) Modifier else Modifier.padding(start = 6.dp, top = 4.dp),
            bare = bare,
            onClick = actions.back,
        )
    }
}

@Composable
fun CollectionPage(id: String, playlist: Boolean, padding: PaddingValues) {
    val actions = LocalActions.current
    val playing = playingId()
    val asked = ask(id, playlist) { if (playlist) playlist(id) else album(id) }.afterEdits()
    val kept = (asked.answer as? Answer.Got)?.value?.takeIf { it.local }
    var managing by rememberSaveable { mutableStateOf(false) }
    var arranging by rememberSaveable { mutableStateOf(false) }
    if (kept != null && arranging) return ArrangePage(kept, padding) { arranging = false }
    if (kept != null && managing) {
        PlaylistMenu(kept, { managing = false }) { arranging = true }
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item { PageTop((asked.answer as? Answer.Got)?.value?.cover, padding) }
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
                                if (page.local) pluralStringResource(R.plurals.songs_in, page.songs.size, page.songs.size) else page.subtitle,
                                Modifier.padding(top = 6.dp),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        if (page.local) GlyphButton(R.drawable.ic_ellipsis, stringResource(R.string.more)) { managing = true }
                    }
                }
                if (page.songs.isEmpty() && page.local) {
                    item {
                        Message(
                            stringResource(R.string.phone_playlist_empty),
                            icon = R.drawable.ic_file_music,
                            action = stringResource(R.string.add_music),
                            onAction = { actions.go(Place.AddMusic(id)) },
                        )
                    }
                } else if (page.songs.isEmpty()) {
                    item { Message(stringResource(R.string.library_empty)) }
                } else {
                    item {
                        PlayRow(page.songs, page.title) {
                            when {
                                page.local -> FilledTonalIconButton({ actions.go(Place.AddMusic(id)) }, Modifier.size(48.dp)) {
                                    Glyph(R.drawable.ic_plus, stringResource(R.string.add_music))
                                }
                                else -> DownloadSetButton(page, if (playlist) CardKind.PLAYLIST else CardKind.ALBUM)
                            }
                        }
                    }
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
        item { PageTop((asked.answer as? Answer.Got)?.value?.cover, padding) }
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
