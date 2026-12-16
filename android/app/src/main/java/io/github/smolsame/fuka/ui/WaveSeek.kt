package io.github.smolsame.fuka.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import io.github.smolsame.fuka.Playing
import io.github.smolsame.fuka.R
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.sin
import kotlin.random.Random

private val BAR = 3.dp
private val PITCH = 6.dp

/** How often the clock and the fin move while a song plays. */
private const val TICK = 250L

/** The bars of a song, always the same ones for the same song. They are a drawing, not its sound. */
private fun bars(seed: String): List<Float> {
    val random = Random(seed.hashCode())
    val phase = random.nextFloat() * 6f
    return List(96) { index ->
        val swell = 0.55f + 0.3f * sin(phase + index * 0.21f)
        (swell * (0.55f + 0.45f * random.nextFloat())).coerceIn(0.16f, 1f)
    }
}

/**
 * The song's timeline, drawn as the icon's sound wave with the fin cutting through it where the
 * song is. Tap or drag anywhere on it to seek.
 */
@Composable
fun WaveSeek(playing: Playing, onSeek: (Long) -> Unit, modifier: Modifier = Modifier) {
    val length = playing.now.durationMs.toLong()
    val song = playing.now.song?.id.orEmpty()
    var position by remember(playing) { mutableLongStateOf(playing.position()) }
    var dragged by remember(song) { mutableFloatStateOf(0f) }
    var dragging by remember(song) { mutableStateOf(false) }
    LaunchedEffect(playing) {
        while (playing.sounding) {
            position = playing.position()
            delay(TICK)
        }
    }

    val shown = when {
        dragging -> dragged
        length > 0 -> position.toFloat() / length
        else -> 0f
    }
    val bars = remember(song) { bars(song) }
    val paint = wavePaint()
    val ahead = MaterialTheme.colorScheme.outline.copy(alpha = 0.45f)
    val seek by rememberUpdatedState(onSeek)
    val label = stringResource(R.string.position)
    val clock = clock((shown * length).toLong())

    Column(modifier) {
        Canvas(
            Modifier
                .fillMaxWidth()
                .height(64.dp)
                .semantics {
                    contentDescription = label
                    stateDescription = clock
                    progressBarRangeInfo = ProgressBarRangeInfo(shown, 0f..1f)
                    setProgress { target ->
                        seek((target.coerceIn(0f, 1f) * length).toLong())
                        true
                    }
                }
                .pointerInput(song, length) {
                    if (length <= 0) return@pointerInput
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        down.consume()
                        fun at(x: Float) = (x / size.width).coerceIn(0f, 1f)
                        dragged = at(down.position.x)
                        dragging = true
                        val finished = horizontalDrag(down.id) { change ->
                            change.consume()
                            dragged = at(change.position.x)
                        }
                        if (finished) {
                            position = (dragged * length).toLong()
                            seek(position)
                        }
                        dragging = false
                    }
                },
        ) {
            val pitch = PITCH.toPx()
            val bar = BAR.toPx()
            val count = (size.width / pitch).toInt().coerceAtLeast(1)
            val start = (size.width - (count - 1) * pitch - bar) / 2
            val fin = start + shown * ((count - 1) * pitch) + bar / 2
            val round = CornerRadius(bar / 2)
            repeat(count) { index ->
                val x = start + index * pitch
                // the fin takes the room of the bars it stands on
                if (abs(x + bar / 2 - fin) < pitch) return@repeat
                val tall = size.height * 0.72f * bars[index * bars.size / count]
                val corner = Offset(x, (size.height - tall) / 2)
                when (x + bar / 2 < fin) {
                    true -> drawRoundRect(paint, corner, Size(bar, tall), round)
                    false -> drawRoundRect(ahead, corner, Size(bar, tall), round)
                }
            }
            // the icon's fin, 26 wide and 160 tall there
            val tall = size.height
            val unit = tall / 160f
            val path = Path().apply {
                fun x(value: Float) = fin + (value - 97f) * unit
                fun y(value: Float) = (value - 48f) * unit
                moveTo(x(84f), y(48f))
                quadraticTo(x(104f), y(50f), x(108f), y(56f))
                quadraticTo(x(110f), y(60f), x(110f), y(66f))
                lineTo(x(110f), y(194f))
                quadraticTo(x(110f), y(200f), x(108f), y(203f))
                quadraticTo(x(104f), y(206f), x(84f), y(208f))
                quadraticTo(x(98f), y(172f), x(98f), y(128f))
                quadraticTo(x(98f), y(84f), x(84f), y(48f))
                close()
            }
            drawPath(path, paint)
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            val style = MaterialTheme.typography.labelMedium.copy(fontFeatureSettings = "tnum")
            val color = MaterialTheme.colorScheme.onSurfaceVariant
            Text(clock, style = style, color = color)
            Text(clock(length), style = style, color = color)
        }
    }
}

/** `3:07`, or `1:02:07` from an hour on. */
fun clock(millis: Long): String {
    val seconds = millis / 1000
    val (hours, minutes) = seconds / 3600 to seconds / 60 % 60
    val rest = (seconds % 60).toString().padStart(2, '0')
    return if (hours > 0) "$hours:${minutes.toString().padStart(2, '0')}:$rest" else "$minutes:$rest"
}
