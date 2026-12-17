package io.github.smolsame.fuka.ui

import android.provider.Settings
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
import androidx.compose.runtime.MutableFloatState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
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
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.sign
import kotlin.math.sin
import kotlin.math.sqrt

/** How tall the fin stands and how much room the sea gets around it. */
private val FIN = 30.dp
private val SEA = 56.dp

/** How long a wave is, how high it stands and how thick its line is, in heights of the fin. */
private const val LENGTH = 2.1f
private const val SWELL = 0.2f
private const val LINE = 0.105f

/** The rest between two frames, for about 40 of them a second, and half as many in the strip. */
private const val REST = 20L
private const val STRIP_REST = 40L

/** The rest where the listener turned animations off and only the fin moves on. */
private const val CALM_REST = 500L

/** On a new song the fin dives, goes back under the water and comes up again, in seconds. */
private const val DOWN = 0.3f
private const val BACK = 0.22f
private const val UP = 0.45f

/** How deep it goes to be out of sight, in its own heights. */
private const val DIVE = 1.35f

/** How fast a finger drags the fin for the fullest splash, in bars a second. */
private const val RUSHED = 0.8f
private const val DROPS = 70f
private const val FLYING = 28

/** What pulls the drops down again, in heights of the fin a second, every second. */
private const val GRAVITY = 18f

private const val TURN = (2 * PI).toFloat()

/** The fin from its tip down its front and up its back, on a foot at 32, 62. It swims right. */
private val FIN_CURVES = listOf(
    floatArrayOf(22f, -2f, 33f, 14f, 38f, 32f),
    floatArrayOf(42f, 48f, 51f, 57f, 64f, 62f),
    floatArrayOf(70f, 64f, 76f, 67f, 82f, 72f),
)
private val FIN_BACK = floatArrayOf(5f, 16f, 3f, 8f, 0f, 2f)

private fun smooth(share: Float): Float {
    val s = share.coerceIn(0f, 1f)
    return s * s * (3 - 2 * s)
}

private fun cut(into: MutableList<Offset>, curve: FloatArray) {
    val from = into.last()
    for (step in 1..8) {
        val t = step / 8f
        val u = 1 - t
        fun along(a: Float, b: Float, c: Float, d: Float) =
            u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d
        into += Offset(
            along(from.x, curve[0], curve[2], curve[4]),
            along(from.y, curve[1], curve[3], curve[5]),
        )
    }
}

private val FIN_OUTLINE: List<Offset> = buildList {
    add(Offset(0f, 2f))
    FIN_CURVES.forEach { cut(this, it) }
    for (step in 0..8) add(Offset(82f - 10 * step, 92f))
    add(Offset(3f, 40f))
    add(Offset(11f, 32f))
    add(Offset(4f, 25f))
    cut(this, FIN_BACK)
}

/** A drop in the air. All but [from] is in heights of the fin. */
private class Drop(val from: Float, var x: Float, var y: Float, val size: Float, val along: Float, var up: Float)

/**
 * What moves in the sea: the water itself, the fin on its way, and what a finger that drags it
 * throws up.
 */
private class Sea(time: Float = 0f, life: Float = 0f, fin: Float = 0f) {
    /** How long the water has run, in seconds, and how far it has come alive, from 0 to 1. */
    var time = time
        private set
    var life = life
        private set

    /** Where the fin is drawn, from 0 to 1. */
    var fin = fin
    var rush = 0f
        private set
    val drops = ArrayList<Drop>()
    private var due = 0f
    private var thrown = 0
    private var behind = false

    /** Where the fin dived and how long ago, or a time below 0 while it is afloat. */
    private var diveFrom = 0f
    private var diving = -1f

    /** How far under the water the fin is, from 0 afloat to 1 out of sight. */
    val under: Float
        get() = when {
            diving < 0 -> 0f
            diving < DOWN -> smooth(diving / DOWN)
            diving < DOWN + BACK -> 1f
            else -> 1 - smooth((diving - DOWN - BACK) / UP)
        }

    /** Whether anything still moves that the music does not. */
    val stirred: Boolean
        get() = diving >= 0 || behind || drops.isNotEmpty() || abs(rush) > 0.01f || life > 0.01f

    fun dive() {
        diveFrom = fin
        diving = 0f
    }

    /** Goes [since] seconds on, with the fin on its way to [target]. */
    fun step(since: Float, target: Float, held: Boolean, sounding: Boolean) {
        behind = abs(target - fin) >= 0.004f
        life += ((if (sounding) 1f else 0f) - life) * (1 - exp(-since / 0.3f))
        time += since * life
        val before = fin
        if (held) diving = -1f
        when {
            diving >= 0 -> {
                diving += since
                fin = diveFrom + (target - diveFrom) * smooth((diving - DOWN) / BACK)
                if (diving > DOWN + BACK + UP) diving = -1f
            }
            held || abs(target - fin) < 0.004f -> fin = target
            else -> fin += (target - fin) * (1 - exp(-since / 0.14f))
        }
        val speed = if (held && since > 0) (fin - before) / since else 0f
        val push = (speed / RUSHED).coerceIn(-1f, 1f)
        val pace = if (abs(push) > abs(rush)) 0.06f else 0.32f
        rush += (push - rush) * (1 - exp(-since / pace))
        if (abs(push) > 0.12f) {
            due += DROPS * abs(push) * since
            while (due >= 1) {
                due -= 1
                throwUp(push)
            }
        }
        drops.forEach { drop ->
            drop.up -= GRAVITY * since
            drop.x += drop.along * since
            drop.y += drop.up * since
        }
        drops.removeAll { it.y <= 0 }
    }

    private fun throwUp(push: Float) {
        if (drops.size >= FLYING) return
        thrown += 1
        // an even spread without a random number generator, by the golden ratio and friends
        fun part(step: Float) = (thrown * step) % 1f
        drops += Drop(
            from = fin,
            x = sign(push) * 0.2f,
            y = 0.05f,
            size = 0.1f + 0.12f * part(0.56984f),
            along = push * (1.2f - 4 * part(0.618034f)),
            up = (2.4f + 3 * part(0.754878f)) * sqrt(abs(push)),
        )
    }

    /** How high the water stands at [x] of a sea [width] wide, for a fin [tall] high at [at]. */
    fun water(x: Float, width: Float, tall: Float, at: Float): Float {
        val length = tall * LENGTH
        val along = x / length
        fun behind(off: Float) = smooth(0.5f + off)
        val off = (at - x) / (tall * 1.6f)
        // a fin that is dragged back leaves its wake on the other side
        val back = (-rush).coerceIn(0f, 1f)
        val wake = behind(off) * (1 - back) + behind(-off) * back
        val near = off / 1.6f
        val churn = 0.9f * abs(rush) * exp(-near * near)
        val ends = (minOf(x, width - x) / length).coerceIn(0f, 1f)
        val run = time * 0.6f
        val wave = sin((along + run) * TURN) + 0.22f * sin((along / 1.73f + run * 0.7f) * TURN)
        // the app has no ear for the music here, so the sea breathes by itself
        val breath = 0.95f + 0.3f * sin(time * 1.9f + along * 0.8f) + 0.15f * sin(time * 3.1f)
        val high = 0.6f + (breath - 0.6f) * life
        return tall * SWELL * wave * high * (0.4f + 0.6f * wake) * (1 + churn) * ends
    }
}

/** Draws the water with its crest around [level], and the fin in it at a height of [tall]. */
private fun DrawScope.drawSea(sea: Sea, paint: Brush, ahead: Color, tall: Float, level: Float) {
    val inset = tall * 0.5f
    val thick = tall * LINE
    // the round ends of the line stay inside
    val from = thick / 2
    val end = size.width - from
    fun way(share: Float) = inset + (size.width - inset * 2) * share
    val fin = way(sea.fin)
    fun water(x: Float) = level + sea.water(x, size.width, tall, fin)
    val prow = (fin + tall * 0.45f).coerceAtMost(end)
    val line = Stroke(thick, cap = StrokeCap.Round)
    fun stretch(from: Float, to: Float) = Path().apply {
        moveTo(from, water(from))
        var x = from + 4
        while (x < to) {
            lineTo(x, water(x))
            x += 4
        }
        lineTo(to, water(to))
    }
    drawPath(stretch(prow, end), ahead, style = line)
    drawPath(stretch(from, prow), paint, style = line)

    if (sea.under < 1) {
        val unit = tall / 62f
        val bob = (0.5f - 0.5f * cos(sea.time * 2.5f)) * 0.3f * sea.life
        val foot = water(fin) + tall * (bob + (DIVE - bob) * sea.under)
        val tip = sin(sea.time * 2.5f) * 0.14f * sea.life + sea.rush * 0.24f
        val path = Path()
        FIN_OUTLINE.forEachIndexed { index, point ->
            val u = point.x - 32f
            val v = point.y - 62f
            val x = fin + unit * (u * cos(tip) - v * sin(tip))
            val y = (foot + unit * (u * sin(tip) + v * cos(tip))).coerceAtMost(water(x))
            if (index == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        path.close()
        drawPath(path, paint)
    }
    sea.drops.forEach { drop ->
        val x = way(drop.from) + tall * drop.x
        val radius = tall * drop.size / 2
        drawCircle(paint, radius, Offset(x, water(x) - tall * drop.y - radius))
    }
}

/**
 * A sea that follows the song. [frames] counts its frames, for whoever draws it to draw it again.
 * It holds still while [moving] is off, and once the music and the water have both come to rest.
 */
@Composable
private fun rememberSea(
    playing: Playing,
    frames: MutableFloatState,
    rest: Long,
    moving: Boolean = true,
    held: Boolean = false,
    place: () -> Float,
): Sea {
    val sea = remember { Sea() }
    val still = animationsOff()
    val song = playing.now.song?.id.orEmpty()
    var last by remember { mutableStateOf(song) }
    LaunchedEffect(song) {
        if (last != song && last.isNotEmpty() && song.isNotEmpty() && !still) sea.dive()
        last = song
    }
    LaunchedEffect(playing, held, still, moving) {
        if (!moving) return@LaunchedEffect
        var then = 0L
        while (true) {
            withFrameNanos { now ->
                val since = if (then == 0L) 0f else ((now - then) / 1e9f).coerceAtMost(0.25f)
                then = now
                when {
                    still -> sea.fin = place()
                    else -> sea.step(since, place(), held, playing.sounding)
                }
                frames.floatValue += 1
            }
            if (!playing.sounding && !held && !sea.stirred) break
            // rests without asking for frames, so a fast screen can slow down meanwhile
            delay(if (still && !held) CALM_REST else rest)
        }
    }
    return sea
}

private fun Playing.share(): Float {
    val length = now.durationMs.toLong()
    return if (length > 0) (position().toFloat() / length).coerceIn(0f, 1f) else 0f
}

/** The water the fin has yet to swim through. */
@Composable
private fun aheadPaint() = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.26f)

/**
 * The song's timeline as a line of water, with a shark's fin swimming where the song is. Tap or
 * drag anywhere on it to seek. The fin dives when the song changes, and dragging it splashes.
 */
@Composable
fun WaveSeek(playing: Playing, onSeek: (Long) -> Unit, modifier: Modifier = Modifier) {
    val length = playing.now.durationMs.toLong()
    val song = playing.now.song?.id.orEmpty()
    var dragged by remember(song) { mutableFloatStateOf(0f) }
    var dragging by remember(song) { mutableStateOf(false) }
    val frames = remember { mutableFloatStateOf(0f) }
    // what the clock and a screen reader say, which changes far less often than the sea moves
    var said by remember { mutableFloatStateOf(0f) }
    val sea = rememberSea(playing, frames, REST, held = dragging) {
        val shown = if (dragging) dragged else playing.share()
        if (clock((shown * length).toLong()) != clock((said * length).toLong())) said = shown
        shown
    }

    val paint = wavePaint()
    val ahead = aheadPaint()
    val seek by rememberUpdatedState(onSeek)
    val label = stringResource(R.string.position)
    val clock = clock((said * length).toLong())

    Column(modifier) {
        Canvas(
            Modifier
                .fillMaxWidth()
                .height(SEA)
                // a layer of its own, so a frame of the sea does not draw the page again
                .graphicsLayer { clip = true }
                .semantics {
                    contentDescription = label
                    stateDescription = clock
                    progressBarRangeInfo = ProgressBarRangeInfo(said, 0f..1f)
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
                        if (finished) seek((dragged * length).toLong())
                        dragging = false
                    }
                },
        ) {
            frames.floatValue
            val tall = FIN.toPx()
            drawSea(sea, paint, ahead, tall, size.height / 2 + tall * 0.34f)
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            val style = MaterialTheme.typography.labelMedium.copy(fontFeatureSettings = "tnum")
            val color = MaterialTheme.colorScheme.onSurfaceVariant
            Text(clock, style = style, color = color)
            Text(clock(length), style = style, color = color)
        }
    }
}

/** The same water, small and only to look at, for the strip over the tabs. */
@Composable
fun WaveStrip(playing: Playing, moving: Boolean, modifier: Modifier = Modifier) {
    val frames = remember { mutableFloatStateOf(0f) }
    val sea = rememberSea(playing, frames, STRIP_REST, moving) { playing.share() }
    val paint = wavePaint()
    val ahead = aheadPaint()
    Canvas(modifier.height(20.dp).graphicsLayer { clip = true }) {
        frames.floatValue
        drawSea(sea, paint, ahead, 13.dp.toPx(), size.height * 0.74f)
    }
}

/** The water in the colours of [skin], standing still, for a picture of the theme. */
@Composable
fun WaveSample(skin: Skin, modifier: Modifier = Modifier) {
    val sea = remember { Sea(time = 1.3f, life = 1f, fin = 0.56f) }
    val ahead = skin.colors.onSurface.copy(alpha = 0.26f)
    Canvas(modifier.height(22.dp)) {
        drawSea(sea, skin.water, ahead, 14.dp.toPx(), size.height * 0.74f)
    }
}

/** Whether the listener turned animations off in the phone's accessibility settings. */
@Composable
private fun animationsOff(): Boolean {
    val resolver = LocalContext.current.contentResolver
    return remember {
        Settings.Global.getFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
}

/** `3:07`, or `1:02:07` from an hour on. */
fun clock(millis: Long): String {
    val seconds = millis / 1000
    val (hours, minutes) = seconds / 3600 to seconds / 60 % 60
    val rest = (seconds % 60).toString().padStart(2, '0')
    return if (hours > 0) "$hours:${minutes.toString().padStart(2, '0')}:$rest" else "$minutes:$rest"
}
