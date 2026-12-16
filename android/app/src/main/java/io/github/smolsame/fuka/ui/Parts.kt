package io.github.smolsame.fuka.ui

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.R
import uniffi.fuka_mobile.Card
import uniffi.fuka_mobile.CardKind
import uniffi.fuka_mobile.Core
import uniffi.fuka_mobile.DownloadState
import uniffi.fuka_mobile.Failure
import uniffi.fuka_mobile.Song

/** Where each downloaded song stands, by its id. */
val LocalDownloads = staticCompositionLocalOf { emptyMap<String, DownloadState>() }

/** A small sign before a song's artists that it is on the phone, or on its way. */
@Composable
private fun DownloadMark(state: DownloadState) {
    val (icon, label) = when (state) {
        DownloadState.DONE -> R.drawable.ic_circle_arrow_down to R.string.downloaded_mark
        DownloadState.FAILED -> return
        DownloadState.WAITING, DownloadState.RUNNING -> R.drawable.ic_clock to R.string.download_pending
    }
    val tint = if (state == DownloadState.DONE) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline
    Icon(painterResource(icon), stringResource(label), Modifier.padding(end = 6.dp).size(14.dp), tint)
}

/** The space between the edge of the screen and what is on it. */
val EDGE = 20.dp

@Composable
fun Glyph(@DrawableRes icon: Int, label: String?, modifier: Modifier = Modifier, tint: Color = LocalContentColor.current) {
    Icon(painterResource(icon), label, modifier.size(22.dp), tint)
}

@Composable
fun GlyphButton(
    @DrawableRes icon: Int,
    label: String,
    modifier: Modifier = Modifier,
    tint: Color = LocalContentColor.current,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    IconButton(onClick, modifier, enabled) {
        Glyph(icon, label, tint = if (enabled) tint else tint.copy(alpha = 0.38f))
    }
}

/** A cover at `size`, asked of YouTube no larger than it is drawn. */
@Composable
fun Cover(url: String?, size: Dp, modifier: Modifier = Modifier, shape: Shape = RoundedCornerShape(8.dp)) {
    val edge = with(LocalDensity.current) { size.roundToPx() }
    Box(
        modifier
            .size(size)
            .clip(shape)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh),
        Alignment.Center,
    ) {
        when (url) {
            null -> Glyph(R.drawable.ic_music, null, tint = MaterialTheme.colorScheme.outline)
            else -> AsyncImage(
                model = remember(url, edge) { Fuka.core.coverAt(url, edge.toUInt()) },
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.Crop,
            )
        }
    }
}

/** One song in a list. A long press or the button at its end opens its menu. */
@Composable
fun SongRow(
    song: Song,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    current: Boolean = false,
    onMenu: (() -> Unit)? = null,
    trailing: @Composable RowScope.() -> Unit = {},
) {
    Row(
        modifier
            .fillMaxWidth()
            .combinedClickable(enabled = song.playable, onLongClick = onMenu, onClick = onClick)
            .alpha(if (song.playable) 1f else 0.4f)
            .padding(start = EDGE, end = if (onMenu == null) EDGE else 8.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(song.cover, 48.dp)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(
                song.title,
                style = MaterialTheme.typography.bodyLarge,
                color = if (current) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                LocalDownloads.current[song.id]?.let { DownloadMark(it) }
                Text(
                    song.artists,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        trailing()
        if (onMenu != null) {
            GlyphButton(
                R.drawable.ic_ellipsis,
                stringResource(R.string.more),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                onClick = onMenu,
            )
        }
    }
}

/** An album, artist or playlist in a list. */
@Composable
fun CardRow(card: Card, onClick: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = EDGE, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(card.cover, 56.dp, shape = shapeOf(card.kind))
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(card.title, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (card.subtitle.isNotEmpty()) {
                Text(
                    card.subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** A card of a shelf that scrolls sideways. */
@Composable
fun CardTile(card: Card, onClick: () -> Unit, onMenu: (() -> Unit)?) {
    val artist = card.kind == CardKind.ARTIST
    Column(
        Modifier
            .width(148.dp)
            .clip(RoundedCornerShape(12.dp))
            .combinedClickable(onLongClick = onMenu, onClick = onClick),
        horizontalAlignment = if (artist) Alignment.CenterHorizontally else Alignment.Start,
    ) {
        Cover(card.cover, 148.dp, shape = if (artist) CircleShape else RoundedCornerShape(12.dp))
        Spacer(Modifier.height(10.dp))
        Text(
            card.title,
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            textAlign = if (artist) TextAlign.Center else TextAlign.Start,
        )
        if (card.subtitle.isNotEmpty()) {
            Text(
                card.subtitle,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

private fun shapeOf(kind: CardKind): Shape =
    if (kind == CardKind.ARTIST) CircleShape else RoundedCornerShape(8.dp)

@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier.padding(start = EDGE, end = EDGE, top = 28.dp, bottom = 12.dp),
        style = MaterialTheme.typography.titleLarge,
    )
}

/** What fills a page that has nothing to list, with a way on when there is one. */
@Composable
fun Message(
    text: String,
    modifier: Modifier = Modifier,
    @DrawableRes icon: Int? = null,
    action: String? = null,
    onAction: () -> Unit = {},
) {
    Column(
        modifier
            .fillMaxWidth()
            .padding(horizontal = 40.dp, vertical = 64.dp),
        Arrangement.spacedBy(20.dp),
        Alignment.CenterHorizontally,
    ) {
        if (icon != null) {
            Icon(painterResource(icon), null, Modifier.size(36.dp), MaterialTheme.colorScheme.outline)
        }
        Text(
            text,
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        if (action != null) Button(onAction) { Text(action) }
    }
}

@Composable
fun Waiting(modifier: Modifier = Modifier) {
    Box(
        modifier
            .fillMaxWidth()
            .padding(64.dp),
        Alignment.Center,
    ) { CircularProgressIndicator(strokeWidth = 3.dp) }
}

@Composable
fun reason(failure: Failure): String =
    stringResource(if (failure is Failure.Offline) R.string.failed_offline else R.string.failed)

/** What a page asks the core for, and how that stands. */
sealed interface Answer<out T> {
    data object Waiting : Answer<Nothing>
    data class Got<T>(val value: T) : Answer<T>
    data class Failed(val failure: Failure) : Answer<Nothing>
}

/** An [Answer] with the way to ask for it again. */
class Asked<T>(val answer: Answer<T>, val again: () -> Unit)

/** Asks the core for something whenever `key` changes, keeping the last answer while asking again. */
@Composable
fun <T> ask(vararg key: Any?, work: suspend Core.() -> T): Asked<T> {
    var round by remember(*key) { mutableIntStateOf(0) }
    var answer by remember(*key) { mutableStateOf<Answer<T>>(Answer.Waiting) }
    LaunchedEffect(*key, round) {
        if (answer is Answer.Failed) answer = Answer.Waiting
        val got = Fuka.asking({ if (answer !is Answer.Got) answer = Answer.Failed(it) }, work)
        if (got != null) answer = Answer.Got(got)
    }
    return Asked(answer) { round++ }
}

/** Shows what [asked] got, or why there is nothing yet. */
@Composable
fun <T> Page(asked: Asked<T>, padding: PaddingValues = PaddingValues(), content: @Composable (T) -> Unit) {
    when (val answer = asked.answer) {
        Answer.Waiting -> Waiting(Modifier.padding(padding))
        is Answer.Failed -> Message(
            reason(answer.failure),
            Modifier.padding(padding),
            if (answer.failure is Failure.Offline) R.drawable.ic_wifi_off else null,
            stringResource(R.string.retry),
            asked.again,
        )
        is Answer.Got -> content(answer.value)
    }
}
