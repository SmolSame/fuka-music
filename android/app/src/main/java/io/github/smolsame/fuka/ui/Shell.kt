package io.github.smolsame.fuka.ui

import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsTopHeight
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.Playing
import io.github.smolsame.fuka.R
import io.github.smolsame.fuka.work.outcomeLine
import kotlinx.coroutines.launch
import uniffi.fuka_mobile.Card
import uniffi.fuka_mobile.CardKind
import uniffi.fuka_mobile.ImportOutcome
import uniffi.fuka_mobile.Song

/** A page of the app. The first three are the tabs, and the rest open on top of one. */
sealed interface Place {
    data object Home : Place
    data object Search : Place
    data object Library : Place
    data object Settings : Place
    data object Themes : Place
    data object GlassLook : Place
    data object Blocked : Place
    data class Album(val id: String) : Place
    data class Playlist(val id: String) : Place
    data class Artist(val id: String) : Place

    /** The music on the phone, to pick from for the local playlist [playlist]. */
    data class AddMusic(val playlist: String) : Place

    /** The place as text, for Android to keep while the app is away. */
    fun saved(): String = when (this) {
        Home -> "home"
        Search -> "search"
        Library -> "library"
        Settings -> "settings"
        Themes -> "themes"
        GlassLook -> "glass"
        Blocked -> "blocked"
        is Album -> "album:$id"
        is Playlist -> "playlist:$id"
        is Artist -> "artist:$id"
        is AddMusic -> "add:$playlist"
    }

    companion object {
        fun read(text: String): Place {
            val id = text.substringAfter(':')
            return when (text.substringBefore(':')) {
                "search" -> Search
                "library" -> Library
                "settings" -> Settings
                "themes" -> Themes
                "glass" -> GlassLook
                "blocked" -> Blocked
                "album" -> Album(id)
                "playlist" -> Playlist(id)
                "artist" -> Artist(id)
                "add" -> AddMusic(id)
                else -> Home
            }
        }
    }
}

private enum class Tab(val place: Place, @param:DrawableRes val icon: Int, @param:StringRes val label: Int) {
    Home(Place.Home, R.drawable.ic_house, R.string.home),
    Search(Place.Search, R.drawable.ic_search, R.string.search),
    Library(Place.Library, R.drawable.ic_library_big, R.string.library),
}

/** What any page can do to the app around it. */
class Actions(
    val go: (Place) -> Unit,
    val back: () -> Unit,
    val menu: (Song, String?) -> Unit,
    val say: (String) -> Unit,
) {
    /** Opens what a card stands for, or plays it when it is a song of `shelf`. */
    fun open(card: Card, shelf: List<Card> = listOf(card)) {
        when (card.kind) {
            CardKind.ALBUM -> go(Place.Album(card.id))
            CardKind.PLAYLIST -> go(Place.Playlist(card.id))
            CardKind.ARTIST -> go(Place.Artist(card.id))
            CardKind.SONG -> {
                val songs = shelf.mapNotNull(Card::song)
                Fuka.play(songs, songs.indexOf(card.song).coerceAtLeast(0))
            }
        }
    }
}

/** The song whose menu is open and the playlist it was opened from, kept while the screen turns. */
private var menu by mutableStateOf<Pair<Song, String?>?>(null)

val LocalActions = staticCompositionLocalOf<Actions> { error("no shell around this page") }

@Composable
fun Shell() {
    val stack = rememberSaveable(
        saver = listSaver<SnapshotStateList<Place>, String>(
            { places -> places.map(Place::saved) },
            { texts -> mutableStateListOf(*texts.map(Place::read).toTypedArray()) },
        ),
    ) {
        // home has nothing for someone who only plays the music on the phone
        if (Fuka.alone.value) mutableStateListOf(Place.Home, Place.Library) else mutableStateListOf(Place.Home)
    }
    var full by rememberSaveable { mutableStateOf(false) }
    val snackbar = remember { SnackbarHostState() }
    val playing by Fuka.playing.collectAsStateWithLifecycle()
    val look = coverLook(playing?.now?.song?.cover)
    val resources = LocalResources.current
    val downloads by Fuka.downloads.collectAsStateWithLifecycle()
    val marks = remember(downloads) {
        downloads.songs.mapNotNull { row -> row.song.id?.let { it to row.state } }.toMap()
    }

    val say = { text: String ->
        Fuka.scope.launch {
            snackbar.currentSnackbarData?.dismiss()
            snackbar.showSnackbar(text)
        }
        Unit
    }
    val actions = remember {
        Actions(
            go = { place ->
                full = false
                if (stack.last() != place) stack += place
            },
            back = { if (stack.size > 1) stack.removeAt(stack.lastIndex) },
            menu = { song, playlist -> menu = song to playlist },
            say = say,
        )
    }
    LaunchedEffect(Unit) {
        Fuka.trouble.collect { trouble ->
            say(
                when (trouble.stopped) {
                    true -> resources.getString(R.string.playback_stopped)
                    false -> resources.getString(R.string.song_failed, trouble.title)
                },
            )
        }
    }

    BackHandler(stack.size > 1) { actions.back() }
    val glass = Glasses.current()
    val backdrop = rememberBackdrop()
    CompositionLocalProvider(LocalActions provides actions, LocalDownloads provides marks, LocalGlass provides glass) {
        Box(Modifier.fillMaxSize()) {
            // keys and TalkBack stay out of the page while the player covers it
            val covered = full && playing?.now?.song != null
            val player = remember { FocusRequester() }
            LaunchedEffect(covered) { if (covered) player.requestFocus() }
            Scaffold(
                Modifier
                    .then(if (covered) Modifier.clearAndSetSemantics {} else Modifier)
                    .focusProperties { onEnter = { if (covered) cancelFocusChange() } }
                    .focusGroup(),
                containerColor = MaterialTheme.colorScheme.background,
                snackbarHost = { if (!full) SnackbarHost(snackbar) },
                bottomBar = {
                    CompositionLocalProvider(LocalBackdrop provides backdrop) {
                        Column {
                            playing?.takeIf { it.now.song != null }?.let {
                                CoverTheme(look) { MiniPlayer(it, look, !full) { full = true } }
                            }
                            val current = stack.last { place -> Tab.entries.any { it.place == place } }
                            val open = { tab: Tab ->
                                // home stays underneath, so Back leaves the app from there
                                stack.clear()
                                stack += Place.Home
                                if (tab.place != Place.Home) stack += tab.place
                            }
                            when (glass) {
                                null -> Tabs(current, open)
                                else -> GlassAccent(look) { GlassTabs(current, open) }
                            }
                        }
                    }
                },
            ) { padding ->
                val pages = rememberSaveableStateHolder()
                val place = stack.last()
                Box(if (glass == null) Modifier.fillMaxSize() else Modifier.fillMaxSize().behindGlass(backdrop)) {
                    if (glass != null) {
                        Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background))
                        CoverBackdrop(look, Modifier.fillMaxSize().alpha(glass.wash))
                    }
                    pages.SaveableStateProvider("${stack.size}:${place.saved()}") { Draw(place, padding) }
                    // what passes under the floating bars sinks into the ground below them
                    if (glass != null) {
                        val under = MaterialTheme.colorScheme.background
                        val tall = padding.calculateBottomPadding() + RISE
                        Box(
                            Modifier
                                .align(Alignment.BottomCenter)
                                .fillMaxWidth()
                                .height(tall)
                                .background(
                                    Brush.verticalGradient(
                                        0f to under.copy(alpha = 0f),
                                        RISE / tall to under.copy(alpha = UNDER_BARS),
                                        1f to under.copy(alpha = FOOT),
                                    ),
                                ),
                        )
                    }
                }
            }

            // a page scrolls up to the clock, not under it
            val ground = MaterialTheme.colorScheme.background
            Box(
                Modifier
                    .fillMaxWidth()
                    .windowInsetsTopHeight(WindowInsets.statusBars)
                    .background(
                        when (glass) {
                            null -> SolidColor(ground)
                            else -> underClock(ground)
                        },
                    ),
            )
            AnimatedVisibility(
                covered,
                Modifier.focusRequester(player).focusGroup(),
                enter = slideInVertically(tween(320)) { it },
                exit = slideOutVertically(tween(260)) { it },
            ) {
                BackHandler { full = false }
                playing?.let { CoverTheme(look) { PlayerPage(it, look) { full = false } } }
            }
            // the player covers the page, and what the page would say with it
            if (full) SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).navigationBarsPadding())
            menu?.let { (song, playlist) -> SongMenu(song, playlist) { menu = null } }
            ImportResult(actions)
            WhatsNewOnce()
        }
    }
}

/** How much of the ground lies behind the clock, where a page runs up under it. */
private const val CLOCK = 0.84f

/** The ground behind the clock, which holds down to its foot and only then fades out, slowly at
 * both ends so that no edge shows. */
fun underClock(ground: Color) = Brush.verticalGradient(
    0f to ground.copy(alpha = CLOCK),
    0.55f to ground.copy(alpha = CLOCK * 0.95f),
    0.7f to ground.copy(alpha = CLOCK * 0.78f),
    0.85f to ground.copy(alpha = CLOCK * 0.32f),
    0.94f to ground.copy(alpha = CLOCK * 0.08f),
    1f to ground.copy(alpha = 0f),
)

/** How much of it lies at the very foot of a page, under the floating bars, how much behind the
 * upper one of them, and how far above that it starts. */
private const val FOOT = 0.94f
private const val UNDER_BARS = 0.6f
private val RISE = 44.dp

@Composable
private fun Tabs(current: Place, onOpen: (Tab) -> Unit) {
    NavigationBar(containerColor = MaterialTheme.colorScheme.surfaceContainerLow) {
        Tab.entries.forEach { tab ->
            NavigationBarItem(
                selected = tab.place == current,
                onClick = { onOpen(tab) },
                icon = { Glyph(tab.icon, null) },
                label = { Text(stringResource(tab.label)) },
            )
        }
    }
}

/** The tabs as one floating capsule of glass, with a drop that glides to the one that is open. */
@Composable
private fun GlassTabs(current: Place, onOpen: (Tab) -> Unit) {
    val round = 32.dp
    Box(Modifier.fillMaxWidth().navigationBarsPadding().padding(bottom = 10.dp), Alignment.Center) {
        DropletRow(
            Tab.entries.indexOfFirst { it.place == current },
            round,
            Modifier.shadow(12.dp, RoundedCornerShape(round), clip = false).glass(round).padding(5.dp).selectableGroup(),
        ) {
            Tab.entries.forEachIndexed { index, tab ->
                val on = tab.place == current
                Column(
                    Modifier
                        .place(index)
                        .clip(RoundedCornerShape(round))
                        .selectable(on, role = Role.Tab) { onOpen(tab) }
                        .width(104.dp)
                        .padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    val ink = MaterialTheme.colorScheme.onSurface
                    Glyph(tab.icon, null, tint = ink)
                    Text(
                        stringResource(tab.label),
                        color = ink,
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = if (on) FontWeight.Bold else FontWeight.Medium,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

/** Says what a Spotify import came to, wherever in the app the listener is by then. */
@Composable
private fun ImportResult(actions: Actions) {
    val imported by Fuka.imported.collectAsStateWithLifecycle()
    val done = imported ?: return
    val made = done.outcome as? ImportOutcome.Made
    AlertDialog(
        onDismissRequest = Fuka::importRead,
        title = { Text(stringResource(R.string.import_spotify)) },
        text = { Text(outcomeLine(LocalContext.current, done.outcome)) },
        confirmButton = {
            TextButton({
                Fuka.importRead()
                made?.let { actions.go(Place.Playlist(it.first)) }
            }) { Text(stringResource(if (made == null) R.string.close else R.string.update_open)) }
        },
        dismissButton = made?.let { { TextButton(Fuka::importRead) { Text(stringResource(R.string.close)) } } },
    )
}

@Composable
private fun Draw(place: Place, padding: PaddingValues) = when (place) {
    Place.Home -> HomePage(padding)
    Place.Search -> SearchPage(padding)
    Place.Library -> LibraryPage(padding)
    Place.Settings -> SettingsPage(padding)
    Place.Themes -> ThemesPage(padding)
    Place.GlassLook -> GlassPage(padding)
    Place.Blocked -> BlockedPage(padding)
    is Place.Album -> CollectionPage(place.id, false, padding)
    is Place.Playlist -> CollectionPage(place.id, true, padding)
    is Place.Artist -> ArtistPage(place.id, padding)
    is Place.AddMusic -> AddMusicPage(place.playlist, padding)
}

/** What plays, on a card over the tabs in the cover's colours. It opens the player. */
@Composable
private fun MiniPlayer(playing: Playing, look: CoverLook?, moving: Boolean, onOpen: () -> Unit) {
    val song = playing.now.song ?: return
    val glazed = LocalGlass.current != null
    val round = 22.dp
    val ground = when (glazed) {
        true -> Modifier.glass(round)
        false -> Modifier.background(MaterialTheme.colorScheme.surfaceContainerHigh)
    }
    Box(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp)
            .padding(bottom = 8.dp)
            .clip(RoundedCornerShape(round))
            .then(ground)
            .clickable(onClickLabel = stringResource(R.string.open_player), onClick = onOpen),
    ) {
        if (!glazed) CoverBackdrop(look, Modifier.matchParentSize())
        Column {
            Row(
                Modifier.padding(start = 8.dp, end = 4.dp, top = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Cover(song.cover, 46.dp, shape = RoundedCornerShape(14.dp))
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(song.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (song.artists.isNotEmpty()) {
                        Text(
                            song.artists,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                PlayButton(playing)
                if (glazed) Spacer(Modifier.width(8.dp))
                GlassButton(R.drawable.ic_skip_forward, stringResource(R.string.next), 40.dp, enabled = playing.now.hasNext) {
                    Fuka.next()
                }
            }
            WaveStrip(playing, moving, Modifier.fillMaxWidth().padding(horizontal = 14.dp))
        }
    }
}

@Composable
private fun PlayButton(playing: Playing) = when (playing.active) {
    true -> GlassButton(R.drawable.ic_pause_filled, stringResource(R.string.pause), 40.dp, onClick = Fuka::toggle)
    false -> GlassButton(R.drawable.ic_play_filled, stringResource(R.string.play), 40.dp, onClick = Fuka::toggle)
}
