package io.github.smolsame.fuka.ui

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import io.github.smolsame.fuka.Fuka
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin

/** How large a cover is sampled, and how large its blurred picture is kept, in pixels a side. */
private const val SAMPLED = 96
private const val BLURRED = 48

/** How far the blur reaches and how often it runs. Three runs of a box come close to a Gaussian. */
private const val REACH = 4
private const val RUNS = 3

/** How much of the cover shows through a dark theme and a light one. */
private const val ON_DARK = 0.38f
private const val ON_LIGHT = 0.32f

/** The least luminance of a light theme's backdrop. A dark cover would turn it a dull grey. */
private const val PALE = 0.64f

/** What text needs to read on the backdrop, and what a button or the water needs. */
private const val TEXT = 4.5f
private const val SIGN = 3f

/** A hue names the cover once it holds this share of the pixels, weighed by how vivid they are. */
private const val SHARE = 0.01f
private const val BINS = 24

/** The water and what else wears the cover's colour, or `null` where the theme's own shows. */
val LocalAccent = compositionLocalOf<Color?> { null }

/**
 * The colours of a cover: the hue that leads it, and the whole of it as a small blur. The sampling
 * follows the desktop's `palette.rs`, so both name the same hue.
 */
class CoverLook private constructor(private val hue: FloatArray?, private val blur: IntArray) {
    /** How light the cover is on the whole, as the eye takes it. */
    val lightness = blur.map { Color(it).run { 0.2126f * red + 0.7152f * green + 0.0722f * blue } }.average().toFloat()

    /** The cover's hue, light or deep enough to stand out from the backdrop in [skin]. */
    fun accent(skin: Skin): Color? {
        val (angle, vivid) = hue ?: return null
        val saturation = vivid.coerceIn(0.42f, 0.82f)
        val limit = limit(skin)
        var lightness = if (skin.dark) 0.68f else 0.38f
        while (lightness in 0.1f..0.94f) {
            val color = Color.hsl(angle, saturation, lightness)
            if (contrast(color.luminance(), limit) >= SIGN) return color
            lightness += if (skin.dark) 0.02f else -0.02f
        }
        return Color.hsl(angle, saturation, lightness.coerceIn(0.1f, 0.94f))
    }

    /** The blurred cover sunk into the background of [skin], where the skin's text still reads. */
    fun backdrop(skin: Skin): ImageBitmap {
        val ground = skin.colors.background
        val share = if (skin.dark) ON_DARK else ON_LIGHT
        val limit = limit(skin)
        val pixels = IntArray(blur.size) { at ->
            val mixed = lerp(ground, Color(blur[at]), share)
            val light = mixed.luminance()
            val held = when {
                skin.dark && light > limit -> toward(mixed, Color.Black, limit)
                !skin.dark && light < limit -> toward(mixed, Color.White, limit)
                else -> mixed
            }
            held.toArgb()
        }
        return Bitmap.createBitmap(pixels, BLURRED, BLURRED, Bitmap.Config.ARGB_8888).asImageBitmap()
    }

    companion object {
        /** Reads the cover at [url], or answers `null` when it cannot be had. */
        suspend fun of(context: Context, url: String): CoverLook? {
            val request = ImageRequest.Builder(context)
                .data(Fuka.core.coverAt(url, SAMPLED.toUInt()))
                .size(SAMPLED)
                // the pixels of a hardware bitmap cannot be read
                .allowHardware(false)
                .build()
            val result = SingletonImageLoader.get(context).execute(request) as? SuccessResult ?: return null
            return withContext(Dispatchers.Default) {
                val cover = result.image.toBitmap()
                CoverLook(hue(pixels(cover, SAMPLED)), blurred(pixels(cover, BLURRED)))
            }
        }
    }
}

/** The quieter text colour on a backdrop, which is busier than a plain background. */
private fun quiet(skin: Skin) = lerp(skin.colors.onSurfaceVariant, skin.colors.onSurface, 0.5f)

/** How light the backdrop may get in a dark theme, or how dark in a light one. */
private fun limit(skin: Skin): Float {
    val text = quiet(skin).luminance()
    val ground = skin.colors.background.luminance()
    return when (skin.dark) {
        true -> ((text + 0.05f) / TEXT - 0.05f).coerceAtLeast(ground)
        false -> ((text + 0.05f) * TEXT - 0.05f).coerceAtLeast(PALE).coerceAtMost(ground)
    }
}

private fun contrast(one: Float, other: Float) = (maxOf(one, other) + 0.05f) / (minOf(one, other) + 0.05f)

/** [color] moved toward [end] just far enough to have the luminance [goal]. */
private fun toward(color: Color, end: Color, goal: Float): Color {
    var near = 0f
    var far = 1f
    repeat(7) {
        val middle = (near + far) / 2
        val past = (lerp(color, end, middle).luminance() < goal) == (end == Color.Black)
        if (past) far = middle else near = middle
    }
    return lerp(color, end, far)
}

private fun pixels(cover: Bitmap, edge: Int): IntArray {
    // covers of videos are wide, and only their middle shows
    val side = minOf(cover.width, cover.height)
    val square = Bitmap.createBitmap(cover, (cover.width - side) / 2, (cover.height - side) / 2, side, side)
    val scaled = Bitmap.createScaledBitmap(square, edge, edge, true)
    return IntArray(edge * edge).also { scaled.getPixels(it, 0, edge, 0, 0, edge, edge) }
}

/** The leading hue in degrees and its mean saturation, or `null` for a cover with no colour to it. */
private fun hue(pixels: IntArray): FloatArray? {
    val weight = FloatArray(BINS)
    val x = FloatArray(BINS)
    val y = FloatArray(BINS)
    val vivid = FloatArray(BINS)
    val hsl = FloatArray(3)
    pixels.forEach { pixel ->
        hsl(pixel, hsl)
        val (angle, saturation, lightness) = hsl
        if (saturation < 0.14f || lightness !in 0.10f..0.94f) return@forEach
        val bin = (angle / 360 * BINS).toInt().coerceIn(0, BINS - 1)
        // on a dark cover the little light colour is the accent, so light pixels weigh more
        val heft = saturation * (0.3f + 0.7f * lightness)
        val turn = angle / 180 * PI.toFloat()
        weight[bin] += heft
        x[bin] += cos(turn) * heft
        y[bin] += sin(turn) * heft
        vivid[bin] += saturation * heft
    }
    fun near(bin: Int) = listOf(bin, (bin + BINS - 1) % BINS, (bin + 1) % BINS)
    fun score(bin: Int) = weight[bin] + (weight[(bin + BINS - 1) % BINS] + weight[(bin + 1) % BINS]) / 2
    val peak = (0 until BINS).maxBy(::score)
    if (score(peak) < pixels.size * SHARE) return null
    fun FloatArray.around() = near(peak).sumOf { this[it].toDouble() }.toFloat()
    val degrees = atan2(y.around(), x.around()) / PI.toFloat() * 180
    return floatArrayOf((degrees + 360) % 360, vivid.around() / weight.around())
}

private fun hsl(pixel: Int, into: FloatArray) {
    val red = (pixel shr 16 and 0xFF) / 255f
    val green = (pixel shr 8 and 0xFF) / 255f
    val blue = (pixel and 0xFF) / 255f
    val most = maxOf(red, green, blue)
    val least = minOf(red, green, blue)
    val spread = most - least
    into[2] = (most + least) / 2
    if (spread == 0f) {
        into[0] = 0f
        into[1] = 0f
        return
    }
    into[1] = spread / if (into[2] > 0.5f) 2 - most - least else most + least
    into[0] = 60 * when (most) {
        red -> (green - blue) / spread + if (green < blue) 6 else 0
        green -> (blue - red) / spread + 2
        else -> (red - green) / spread + 4
    }
}

/** The picture blurred, and a little more vivid, since a blur greys what it mixes. */
private fun blurred(pixels: IntArray): IntArray {
    val channels = listOf(16, 8, 0).map { shift ->
        var from = FloatArray(pixels.size) { (pixels[it] shr shift and 0xFF) / 255f }
        repeat(RUNS) {
            from = smeared(smeared(from, 1, BLURRED), BLURRED, 1)
        }
        from
    }
    return IntArray(pixels.size) { at ->
        val (red, green, blue) = channels.map { it[at] }
        val grey = 0.2126f * red + 0.7152f * green + 0.0722f * blue
        fun vivid(part: Float) = (grey + (part - grey) * 1.25f).coerceIn(0f, 1f)
        Color(vivid(red), vivid(green), vivid(blue)).toArgb()
    }
}

/** Each value as the mean of those around it along lines of [step], which begin [line] apart. */
private fun smeared(from: FloatArray, step: Int, line: Int): FloatArray {
    val into = FloatArray(from.size)
    for (start in 0 until BLURRED) {
        for (at in 0 until BLURRED) {
            var sum = 0f
            for (off in -REACH..REACH) {
                sum += from[start * line + (at + off).coerceIn(0, BLURRED - 1) * step]
            }
            into[start * line + at * step] = sum / (2 * REACH + 1)
        }
    }
    return into
}

/** The colours of the cover at [url]. The last cover's stay until these have come. */
@Composable
fun coverLook(url: String?): CoverLook? {
    val context = LocalContext.current
    var look by remember { mutableStateOf<CoverLook?>(null) }
    LaunchedEffect(url) { look = url?.let { CoverLook.of(context, it) } }
    return look
}

/** Draws [content] in the cover's colour, for what stands on its [CoverBackdrop]. */
@Composable
fun CoverTheme(look: CoverLook?, content: @Composable () -> Unit) {
    val skin = LocalSkin.current
    val accent = remember(look, skin) { look?.accent(skin) }
    val colors = remember(look, skin, accent) {
        if (look == null) return@remember skin.colors
        val lead = accent ?: skin.colors.primary
        skin.colors.copy(
            primary = lead,
            onPrimary = if (lead.luminance() > 0.3f) Color(0xFF101418) else Color.White,
            onSurfaceVariant = quiet(skin),
        )
    }
    MaterialTheme(colors, typography = MaterialTheme.typography) {
        CompositionLocalProvider(LocalAccent provides accent, content = content)
    }
}

/** The cover's colour for the glass around [content], which keeps the theme's own colours. */
@Composable
fun GlassAccent(look: CoverLook?, content: @Composable () -> Unit) {
    val skin = LocalSkin.current
    val accent = remember(look, skin) { look?.accent(skin) }
    CompositionLocalProvider(LocalAccent provides accent, content = content)
}

/** The cover as a blur that fills [modifier], fading over when the song changes. */
@Composable
fun CoverBackdrop(look: CoverLook?, modifier: Modifier = Modifier) {
    val skin = LocalSkin.current
    Crossfade(look, modifier, tween(700), label = "backdrop") { shown ->
        if (shown == null) return@Crossfade
        val picture = remember(shown, skin) { shown.backdrop(skin) }
        Image(picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
    }
}
