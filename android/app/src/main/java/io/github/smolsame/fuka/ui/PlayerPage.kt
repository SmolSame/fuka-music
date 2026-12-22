package io.github.smolsame.fuka.ui

import android.os.SystemClock
import android.text.format.DateUtils
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.windowInsetsTopHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.Playing
import io.github.smolsame.fuka.R
import io.github.smolsame.fuka.Session
import io.github.smolsame.fuka.play.SleepTimer
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.fuka_mobile.Phase
import uniffi.fuka_mobile.Repeat
import uniffi.fuka_mobile.Song
import java.text.NumberFormat
import kotlin.math.roundToInt

private enum class Panel { Cover, Queue, Lyrics }

/** The player over the whole screen, with the queue and the lyrics in place of the cover. */
@Composable
fun PlayerPage(playing: Playing, look: CoverLook?, onClose: () -> Unit) {
    val song = playing.now.song ?: return
    var panel by rememberSaveable { mutableStateOf(Panel.Cover) }
    var timing by remember { mutableStateOf(false) }
    val close = with(LocalDensity.current) { 72.dp.toPx() }
    val glazed = LocalGlass.current != null
    val backdrop = rememberBackdrop()
    // a phone on its side has the width for two halves and not the height for one over the other
    val wide = LocalWindowInfo.current.containerSize.let { it.width > it.height }
    // the picture runs out behind the glass, or stands beside the controls on a wide screen
    val spread = glazed && !wide && panel == Panel.Cover
    when (glazed) {
        true -> PlayerGround(song, look, spread, backdrop)
        false -> CoverBackdrop(look, Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background))
    }
    val behind = look?.lightness.takeIf { spread }
    val top = @Composable {
        val side = if (glazed) 14.dp else 8.dp
        Row(
            Modifier.fillMaxWidth().padding(horizontal = side, vertical = side - 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            GlassButton(R.drawable.ic_chevron_down, stringResource(R.string.close), 44.dp, floats = true, onClick = onClose)
            val pill = when (glazed && playing.now.from != null) {
                true -> Modifier.padding(horizontal = 12.dp).glass(24.dp).padding(horizontal = 14.dp, vertical = 5.dp)
                false -> Modifier
            }
            Column(Modifier.weight(1f).then(pill), horizontalAlignment = Alignment.CenterHorizontally) {
                playing.now.from?.let { from ->
                    Text(
                        stringResource(R.string.playing_from),
                        style = MaterialTheme.typography.labelMedium,
                        // on clear glass the quieter colour sinks into the cover
                        color = if (glazed) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        from,
                        style = MaterialTheme.typography.titleSmall,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            val actions = LocalActions.current
            GlassButton(R.drawable.ic_ellipsis, stringResource(R.string.more), 44.dp, floats = true) { actions.menu(song, null) }
        }
    }
    val middle = @Composable { modifier: Modifier ->
        Crossfade(panel, modifier, label = "panel") { shown ->
            when (shown) {
                // the picture behind the whole player is the cover otherwise
                Panel.Cover -> if (!glazed || wide) BoxWithConstraints(Modifier.fillMaxSize().padding(horizontal = EDGE), Alignment.Center) {
                    val size: Dp = minOf(maxWidth, maxHeight - 16.dp, 420.dp)
                    val shape = RoundedCornerShape(26.dp)
                    val shade = LocalAccent.current.takeUnless { LocalSkin.current.dark } ?: Color.Black
                    Cover(song.cover, size, Modifier.shadow(20.dp, shape, ambientColor = shade, spotColor = shade), shape)
                }
                Panel.Queue -> QueuePanel()
                Panel.Lyrics -> LyricsPanel(song, playing)
            }
        }
    }
    val foot = @Composable {
        val card = when (glazed) {
            true -> Modifier.padding(horizontal = 14.dp).glass(28.dp).padding(start = 18.dp, end = 12.dp, top = 12.dp, bottom = 12.dp)
            false -> Modifier.padding(start = EDGE, end = 8.dp, top = 20.dp)
        }
        Row(card, verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(song.title, style = MaterialTheme.typography.headlineSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(
                    song.artists,
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            SpeedButton(playing.now.speed.toInt())
            if (glazed) Spacer(Modifier.width(8.dp))
            LikeButton(song, playing.now.liked)
        }
        WaveSeek(
            playing,
            { Fuka.core.seek(it.toULong()) },
            Modifier.padding(start = EDGE, end = EDGE, top = 16.dp),
        )
        Controls(playing)
        if (glazed) {
            PanelTabs(panel, { panel = it }, playing) { timing = true }
        } else Row(Modifier.fillMaxWidth().padding(horizontal = EDGE), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
            PanelButton(R.drawable.ic_mic_vocal, R.string.lyrics, panel == Panel.Lyrics) {
                panel = if (panel == Panel.Lyrics) Panel.Cover else Panel.Lyrics
            }
            PanelButton(R.drawable.ic_moon, sleepLabel(playing), sleeping(playing)) { timing = true }
            PanelButton(R.drawable.ic_list_music, R.string.up_next, panel == Panel.Queue) {
                panel = if (panel == Panel.Queue) Panel.Cover else Panel.Queue
            }
        }
    }
    val page = Modifier
        .fillMaxSize()
        // nothing under the player hears a touch
        .pointerInput(Unit) {
            var moved = 0f
            detectVerticalDragGestures(
                onDragStart = { moved = 0f },
                onDragEnd = { if (moved > close) onClose() },
            ) { _, by -> moved += by }
        }
        .systemBarsPadding()
    CompositionLocalProvider(LocalBackdrop provides backdrop, LocalBehind provides behind) {
        if (wide) {
            Row(page.windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Horizontal))) {
                Column(Modifier.weight(1f)) {
                    top()
                    middle(Modifier.weight(1f).fillMaxWidth())
                }
                // large text can need more height than there is
                Column(
                    Modifier.weight(1.1f).fillMaxHeight().verticalScroll(rememberScrollState()),
                    Arrangement.Center,
                ) { foot() }
            }
        } else {
            Column(page.padding(bottom = 12.dp)) {
                top()
                middle(Modifier.weight(1f).fillMaxWidth())
                foot()
            }
        }
    }
    if (timing) SleepSheet(playing) { timing = false }
}

/** How far down the screen the cover reaches behind the player, before it has melted away. */
private const val ART = 0.64f

/** The cover run out to the edges of the screen over its own blur, for the player's glass to stand on. */
@Composable
private fun PlayerGround(song: Song, look: CoverLook?, shown: Boolean, backdrop: Backdrop) {
    Box(Modifier.fillMaxSize().behindGlass(backdrop).background(MaterialTheme.colorScheme.background)) {
        CoverBackdrop(look, Modifier.fillMaxSize())
        val tall = with(LocalDensity.current) { (LocalWindowInfo.current.containerSize.height * ART).toDp() }
        val seen by animateFloatAsState(if (shown) 1f else 0f, tween(420), label = "art")
        Crossfade(song.cover, Modifier.graphicsLayer { alpha = seen }, tween(500), label = "cover") { cover ->
            BleedingArt(cover, tall)
        }
        val ground = MaterialTheme.colorScheme.background
        Box(
            Modifier
                .fillMaxWidth()
                .windowInsetsTopHeight(WindowInsets.statusBars)
                .background(underClock(ground)),
        )
    }
}

/** What the middle of the player shows, as a capsule with a drop on the one that is open, and the
 * sleep timer beside it. */
@Composable
private fun PanelTabs(panel: Panel, onPick: (Panel) -> Unit, playing: Playing, onSleep: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 14.dp),
        Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        val tabs = listOf(
            Triple(Panel.Cover, R.drawable.ic_disc_3, R.string.cover),
            Triple(Panel.Lyrics, R.drawable.ic_mic_vocal, R.string.lyrics),
            Triple(Panel.Queue, R.drawable.ic_list_music, R.string.up_next),
        )
        val names = tabs.map { stringResource(it.third) }
        val style = MaterialTheme.typography.labelLarge
        val measurer = rememberTextMeasurer()
        BoxWithConstraints(Modifier.weight(1f, fill = false)) {
            // the names stand closer where they have to, and only the open one keeps its where even
            // that is too wide, as in a long language or beside a running timer
            val words = with(LocalDensity.current) { names.map { measurer.measure(it, style, maxLines = 1).size.width.toDp() } }
            fun wide(aside: Dp) = words.fold(8.dp) { sum, word -> sum + word + aside * 2 + 26.dp }
            val aside = if (wide(14.dp) <= maxWidth) 14.dp else 9.dp
            val named = wide(aside) <= maxWidth
            val lone = words.max() + 25.dp + 26.dp + 44.dp * 2 + 8.dp <= maxWidth
            DropletRow(
                tabs.indexOfFirst { it.first == panel },
                24.dp,
                Modifier.glass(26.dp).padding(4.dp).selectableGroup(),
            ) {
                tabs.forEachIndexed { index, (tab, icon, _) ->
                    val shown = named || (lone && tab == panel)
                    Row(
                        Modifier
                            .place(index)
                            // the open one gives way before the others are pushed out
                            .then(if (named || !shown) Modifier else Modifier.weight(1f, fill = false))
                            .clip(CircleShape)
                            .selectable(tab == panel, role = Role.Tab) { onPick(tab) }
                            .heightIn(min = 44.dp)
                            .padding(horizontal = if (named) aside else 13.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val ink = MaterialTheme.colorScheme.onSurface
                        Icon(painterResource(icon), if (shown) null else names[index], Modifier.size(18.dp), ink)
                        if (shown) Text(
                            names[index],
                            Modifier.padding(start = 7.dp),
                            ink,
                            style = style,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
        val on = sleeping(playing)
        val label = sleepLabel(playing)
        if (on) {
            Row(
                Modifier
                    .glass(26.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onSleep)
                    .heightIn(min = 52.dp)
                    .padding(horizontal = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(painterResource(R.drawable.ic_moon), null, Modifier.size(18.dp), MaterialTheme.colorScheme.primary)
                Text(label, Modifier.padding(start = 6.dp), style = MaterialTheme.typography.labelLarge, maxLines = 1)
            }
        } else GlassButton(R.drawable.ic_moon, label, 52.dp, floats = true, onClick = onSleep)
    }
}

@Composable
private fun sleeping(playing: Playing): Boolean {
    val end by SleepTimer.end.collectAsStateWithLifecycle()
    return end != null || playing.now.last
}

/** How long is left until the music stops, or what the button does while no timer runs. */
@Composable
private fun sleepLabel(playing: Playing): String {
    val end by SleepTimer.end.collectAsStateWithLifecycle()
    val until = end ?: return stringResource(if (playing.now.last) R.string.sleep_song_short else R.string.sleep)
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(until) {
        while (true) {
            now = SystemClock.elapsedRealtime()
            delay(1_000)
        }
    }
    return DateUtils.formatElapsedTime((until - now).coerceAtLeast(0) / 1_000)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SleepSheet(playing: Playing, onClose: () -> Unit) {
    val on = sleeping(playing)
    fun pick(work: () -> Unit) {
        work()
        onClose()
    }
    ModalBottomSheet(onClose, sheetState = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))) {
        Text(
            stringResource(R.string.sleep),
            Modifier.padding(horizontal = EDGE).padding(bottom = 12.dp),
            style = MaterialTheme.typography.titleLarge,
        )
        listOf(10, 20, 30, 45, 60, 90).forEach { minutes ->
            Choice(R.drawable.ic_clock, pluralStringResource(R.plurals.minutes, minutes, minutes)) {
                pick { SleepTimer.start(minutes) }
            }
        }
        Choice(R.drawable.ic_music, stringResource(R.string.sleep_song)) { pick(SleepTimer::afterThisSong) }
        if (on) Choice(R.drawable.ic_x, stringResource(R.string.sleep_off)) { pick(SleepTimer::cancel) }
        Spacer(Modifier.height(16.dp))
    }
}

/** The speeds on offer, in percent, the same as on the desktop. */
private val SPEEDS = listOf(50, 75, 100, 125, 150, 175, 200)

private fun speedName(percent: Int) = "${NumberFormat.getInstance().format(percent / 100.0)}×"

/** Opens the speeds to pick from. It is lit while songs play at any but their own. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SpeedButton(speed: Int) {
    var picking by remember { mutableStateOf(false) }
    val colors = MaterialTheme.colorScheme
    val title = stringResource(R.string.speed)
    GlassButton(
        R.drawable.ic_gauge,
        "$title, ${speedName(speed)}",
        42.dp,
        tint = if (speed == 100) colors.onSurface else colors.primary,
    ) { picking = true }
    if (!picking) return
    ModalBottomSheet({ picking = false }, sheetState = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))) {
        Text(
            title,
            Modifier.padding(horizontal = EDGE).padding(bottom = 12.dp),
            style = MaterialTheme.typography.titleLarge,
        )
        SPEEDS.forEach { percent ->
            val name = if (percent == 100) stringResource(R.string.speed_normal) else speedName(percent)
            Choice(if (percent == speed) R.drawable.ic_check else R.drawable.ic_gauge, name) {
                Fuka.core.setSpeed(percent.toUInt())
                picking = false
            }
        }
        Spacer(Modifier.height(16.dp))
    }
}

@Composable
private fun PanelButton(icon: Int, label: Int, on: Boolean, onClick: () -> Unit) =
    PanelButton(icon, stringResource(label), on, onClick)

@Composable
private fun PanelButton(icon: Int, label: String, on: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val ink = if (on) colors.onPrimary else colors.onSurface
    Row(
        Modifier
            .minimumInteractiveComponentSize()
            .clip(CircleShape)
            .background(if (on) colors.primary else colors.onSurface.copy(alpha = 0.1f))
            .toggleable(on, role = Role.Button) { onClick() }
            .heightIn(min = 44.dp)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, Modifier.size(18.dp), ink)
        Text(
            label,
            Modifier.padding(start = 8.dp),
            ink,
            style = MaterialTheme.typography.labelLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun LikeButton(song: Song, liked: Boolean) {
    val session by Fuka.session.collectAsStateWithLifecycle()
    val actions = LocalActions.current
    val guest = (session as? Session.In)?.profile?.guest != false
    val needs = stringResource(R.string.needs_account)
    val failed = stringResource(R.string.failed)
    GlassButton(
        if (liked) R.drawable.ic_heart_filled else R.drawable.ic_heart,
        stringResource(if (liked) R.string.unlike else R.string.like),
        42.dp,
        tint = if (liked) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
    ) {
        val id = song.id ?: return@GlassButton
        if (guest) return@GlassButton actions.say(needs)
        Fuka.scope.launch { Fuka.asking({ actions.say(failed) }) { setLiked(id, !liked) } }
    }
}

@Composable
private fun Controls(playing: Playing) {
    val now = playing.now
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    val lit = MaterialTheme.colorScheme.primary
    val glazed = LocalGlass.current != null
    val side = if (glazed) 60.dp else 56.dp
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
        Arrangement.SpaceBetween,
        Alignment.CenterVertically,
    ) {
        GlyphButton(R.drawable.ic_shuffle, stringResource(R.string.shuffle), tint = if (now.shuffle) lit else quiet) {
            Fuka.core.setShuffle(!now.shuffle)
        }
        GlassButton(R.drawable.ic_skip_back, stringResource(R.string.previous), 60.dp, Modifier.size(side), floats = true) {
            Fuka.core.previous()
        }
        val touch = remember { MutableInteractionSource() }
        val body = when (glazed) {
            true -> Modifier.swelling(touch).glass(38.dp).clip(CircleShape).clickable(touch, ripple(), role = Role.Button, onClick = Fuka::toggle)
            false -> Modifier.clip(CircleShape).background(wavePaint()).clickable(onClick = Fuka::toggle)
        }
        Box(Modifier.size(76.dp).then(body), Alignment.Center) {
            val ink = if (glazed) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.background
            when {
                now.phase == Phase.LOADING -> CircularProgressIndicator(Modifier.size(28.dp), ink, 3.dp)
                playing.active -> Icon(painterResource(R.drawable.ic_pause_filled), stringResource(R.string.pause), Modifier.size(30.dp), ink)
                else -> Icon(painterResource(R.drawable.ic_play_filled), stringResource(R.string.play), Modifier.size(30.dp), ink)
            }
        }
        GlassButton(R.drawable.ic_skip_forward, stringResource(R.string.next), 60.dp, Modifier.size(side), enabled = now.hasNext, floats = true) {
            Fuka.core.next()
        }
        val (icon, label) = when (now.repeat) {
            Repeat.OFF -> R.drawable.ic_repeat to R.string.repeat_off
            Repeat.ALL -> R.drawable.ic_repeat to R.string.repeat_all
            Repeat.ONE -> R.drawable.ic_repeat_one to R.string.repeat_one
        }
        GlyphButton(icon, stringResource(label), tint = if (now.repeat == Repeat.OFF) quiet else lit) {
            Fuka.core.setRepeat(
                when (now.repeat) {
                    Repeat.OFF -> Repeat.ALL
                    Repeat.ALL -> Repeat.ONE
                    Repeat.ONE -> Repeat.OFF
                },
            )
        }
    }
}

@Composable
private fun QueuePanel() {
    val rows by Fuka.queue.collectAsStateWithLifecycle()
    if (rows.isEmpty()) return Message(stringResource(R.string.queue_empty))
    var dragged by remember { mutableIntStateOf(-1) }
    var offset by remember { mutableFloatStateOf(0f) }
    var height by remember { mutableIntStateOf(1) }
    val suggested = rows.indexOfFirst { it.suggested }
    val up = stringResource(R.string.move_up)
    val down = stringResource(R.string.move_down)
    val list = rememberLazyListState()

    LazyColumn(Modifier.fillMaxSize(), list) {
        itemsIndexed(rows, key = { _, row -> row.uid }) { index, row ->
            if (index == suggested) SectionTitle(stringResource(R.string.similar))
            SongRow(
                row.song,
                { Fuka.jumpTo(row.uid) },
                Modifier
                    .graphicsLayer { translationY = if (index == dragged) offset else 0f }
                    .background(
                        if (index == dragged) MaterialTheme.colorScheme.surfaceContainerHigh else Color.Transparent,
                    )
                    .semantics {
                        customActions = listOfNotNull(
                            CustomAccessibilityAction(up) {
                                Fuka.core.moveInQueue(index.toUInt(), (index - 1).toUInt())
                                true
                            }.takeIf { index > 0 },
                            CustomAccessibilityAction(down) {
                                Fuka.core.moveInQueue(index.toUInt(), (index + 1).toUInt())
                                true
                            }.takeIf { index < rows.lastIndex },
                        )
                    },
            ) {
                GlyphButton(
                    R.drawable.ic_x,
                    stringResource(R.string.remove),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                ) { Fuka.core.removeFromQueue(row.uid) }
                Glyph(
                    R.drawable.ic_grip_vertical,
                    stringResource(R.string.move),
                    Modifier.pointerInput(row.uid, index) {
                        detectDragGesturesAfterLongPress(
                            onDragStart = {
                                height = list.layoutInfo.visibleItemsInfo
                                    .firstOrNull { it.key == row.uid }?.size ?: 1
                                offset = 0f
                                dragged = index
                            },
                            onDragEnd = {
                                val to = (index + (offset / height).roundToInt()).coerceIn(0, rows.lastIndex)
                                if (to != index) Fuka.core.moveInQueue(index.toUInt(), to.toUInt())
                                dragged = -1
                            },
                            onDragCancel = { dragged = -1 },
                        ) { change, by ->
                            change.consume()
                            offset += by.y
                        }
                    },
                    MaterialTheme.colorScheme.outline,
                )
            }
        }
    }
}

@Composable
private fun LyricsPanel(song: Song, playing: Playing) {
    val asked = ask(song.id) { lyrics(song) }
    Page(asked) { page ->
        if (page == null || page.rows.isEmpty()) return@Page Message(stringResource(R.string.lyrics_none))
        val timed = page.rows.first().atMs != null
        val list = rememberLazyListState()
        var line by remember(page) { mutableIntStateOf(-1) }
        LaunchedEffect(page, playing) {
            if (!timed) return@LaunchedEffect
            do {
                val at = playing.position()
                line = page.rows.indexOfLast { (it.atMs ?: 0u).toLong() <= at }
                delay(200)
            } while (playing.sounding)
        }
        LaunchedEffect(line) {
            if (line >= 0 && !list.isScrollInProgress) {
                val third = list.layoutInfo.viewportSize.height / 3
                list.animateScrollToItem(line, -third)
            }
        }
        LazyColumn(
            Modifier.fillMaxSize(),
            list,
            PaddingValues(horizontal = EDGE, vertical = 24.dp),
            verticalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            itemsIndexed(page.rows) { index, row ->
                val sung = !timed || index == line
                Text(
                    row.text.ifBlank { "♪" },
                    Modifier
                        .fillMaxWidth()
                        .then(
                            row.atMs?.let { at -> Modifier.clickable { Fuka.core.seek(at) } } ?: Modifier,
                        ),
                    style = if (timed) MaterialTheme.typography.headlineSmall else MaterialTheme.typography.bodyLarge,
                    color = when {
                        sung -> MaterialTheme.colorScheme.onSurface
                        else -> MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f)
                    },
                )
            }
            item {
                Text(
                    stringResource(R.string.lyrics_from, page.source),
                    Modifier.fillMaxWidth().padding(top = 16.dp),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Start,
                )
                Spacer(Modifier.height(24.dp))
            }
        }
    }
}
