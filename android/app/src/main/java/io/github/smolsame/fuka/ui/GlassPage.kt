package io.github.smolsame.fuka.ui

import androidx.annotation.StringRes
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil3.compose.AsyncImage
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.Picture
import io.github.smolsame.fuka.R
import kotlin.math.roundToInt

private enum class Level(@param:StringRes val label: Int, val look: GlassLook) {
    Soft(R.string.glass_soft, GlassLook.Soft),
    Medium(R.string.glass_medium, GlassLook.Medium),
    Full(R.string.glass_full, GlassLook.Full),
}

private val TINTS = listOf(
    GlassTint.Cover to R.string.glass_tint_cover,
    GlassTint.Clear to R.string.glass_tint_clear,
    GlassTint.Blue to R.string.glass_tint_blue,
    GlassTint.Pink to R.string.glass_tint_pink,
    GlassTint.Orange to R.string.glass_tint_orange,
    GlassTint.Violet to R.string.glass_tint_violet,
)

/** Turns liquid glass on and says how it is made, over a pane of it to look at. */
@Composable
fun GlassPage(padding: PaddingValues) {
    val actions = LocalActions.current
    val context = LocalContext.current
    val look by Glasses.look.collectAsStateWithLifecycle()
    val change = { to: GlassLook -> Glasses.set(context, to) }
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(padding),
    ) {
        Row(Modifier.padding(horizontal = 8.dp)) {
            GlyphButton(R.drawable.ic_chevron_left, stringResource(R.string.back), onClick = actions.back)
        }
        Text(
            stringResource(R.string.glass),
            Modifier.padding(horizontal = EDGE),
            style = MaterialTheme.typography.headlineLarge,
        )
        Toggle(R.string.glass_on, R.string.glass_on_detail, look.on) { change(look.copy(on = it)) }
        if (!look.on) return@Column

        Sample(look)
        Spacer(Modifier.height(16.dp))
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(horizontal = EDGE)) {
            Level.entries.forEachIndexed { index, level ->
                SegmentedButton(
                    look.madeAs(level.look),
                    { change(look.made(level.look)) },
                    SegmentedButtonDefaults.itemShape(index, Level.entries.size),
                ) { Text(stringResource(level.label)) }
            }
        }
        Dial(R.string.glass_clear, R.string.glass_clear_detail, look.clear) { change(look.copy(clear = it)) }
        if (GlassLook.BLURS) {
            Dial(R.string.glass_blur, R.string.glass_blur_detail, look.blur / GlassLook.MOST_BLUR) {
                change(look.copy(blur = (it * GlassLook.MOST_BLUR).roundToInt().toFloat()))
            }
        }
        if (GlassLook.BENDS) {
            Dial(R.string.glass_bend, R.string.glass_bend_detail, look.bend) { change(look.copy(bend = it)) }
        }
        Dial(R.string.glass_rim, R.string.glass_rim_detail, look.rim) { change(look.copy(rim = it)) }
        Toggle(R.string.glass_rainbow, R.string.glass_rainbow_detail, look.rainbow) { change(look.copy(rainbow = it)) }
        Dial(R.string.glass_wash, R.string.glass_wash_detail, look.wash) { change(look.copy(wash = it)) }

        Text(stringResource(R.string.glass_tint), Modifier.padding(horizontal = EDGE, vertical = 8.dp), style = MaterialTheme.typography.bodyLarge)
        FlowRow(
            Modifier.padding(horizontal = EDGE).selectableGroup(),
            Arrangement.spacedBy(8.dp),
        ) {
            TINTS.forEach { (tint, name) ->
                FilterChip(
                    look.tint == tint,
                    { change(look.copy(tint = tint)) },
                    { Text(stringResource(name)) },
                    leadingIcon = tint.color?.let { { Box(Modifier.size(12.dp).clip(CircleShape).background(it)) } },
                )
            }
        }
        Spacer(Modifier.height(24.dp))
    }
}

/** A pane of the glass over the cover that is playing, or over some colours. */
@Composable
private fun Sample(look: GlassLook) {
    val playing by Fuka.playing.collectAsStateWithLifecycle()
    val song = playing?.now?.song
    val cover = song?.cover
    val backdrop = rememberBackdrop()
    val shape = RoundedCornerShape(24.dp)
    Box(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = EDGE, vertical = 8.dp)
            .height(170.dp)
            .clip(shape),
        Alignment.Center,
    ) {
        Box(
            Modifier
                .matchParentSize()
                .behindGlass(backdrop)
                .background(Brush.linearGradient(listOf(Color(0xFF2BE4FF), Color(0xFF1C4DFF), Color(0xFFFF5FA2)))),
        ) {
            if (cover != null) AsyncImage(Picture(cover, 720), null, Modifier.matchParentSize(), contentScale = ContentScale.Crop)
        }
        val shown = coverLook(cover)
        CompositionLocalProvider(
            LocalBackdrop provides backdrop,
            LocalGlass provides look,
            LocalBehind provides (shown?.lightness ?: 0.5f),
        ) {
            GlassAccent(shown) {
                Row(
                    Modifier.padding(horizontal = 18.dp).fillMaxWidth().glass(34.dp).padding(start = 22.dp, end = 12.dp, top = 12.dp, bottom = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(
                            song?.title ?: stringResource(R.string.glass),
                            style = MaterialTheme.typography.titleMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            song?.artists ?: "Fuka",
                            style = MaterialTheme.typography.bodyMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Spacer(Modifier.width(8.dp))
                    when (playing?.active) {
                        true -> GlassButton(R.drawable.ic_pause_filled, stringResource(R.string.pause), 44.dp, onClick = Fuka::toggle)
                        else -> GlassButton(R.drawable.ic_play_filled, stringResource(R.string.play), 44.dp, onClick = Fuka::toggle)
                    }
                }
            }
        }
    }
}

@Composable
private fun Dial(@StringRes title: Int, @StringRes detail: Int, value: Float, onChange: (Float) -> Unit) {
    val name = stringResource(title)
    val amount = "${(value * 100).roundToInt()}%"
    Column(Modifier.padding(horizontal = EDGE, vertical = 8.dp)) {
        Row {
            Text(name, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
            Text(amount, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Text(stringResource(detail), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Slider(
            value,
            onChange,
            Modifier.semantics {
                contentDescription = name
                stateDescription = amount
            },
        )
    }
}
