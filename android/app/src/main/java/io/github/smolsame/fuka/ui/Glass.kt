package io.github.smolsame.fuka.ui

import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.annotation.DrawableRes
import androidx.annotation.RequiresApi
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.boundsInParent
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

/** How wide the bent edge is at its widest. */
private val BEND_WIDEST = 22.dp

/** How much of the glass's colour goes into a pane, and into one that holds many words. */
private const val TINTED = 0.42f
private const val TINTED_WORDY = 0.2f

/** What a pane keeps of its colour where the phone cannot blur, so what is under it does not show. */
private const val SOLID = 0.94f

/** How much more a pane of a light theme keeps, where dark words have to read over dark covers. */
private const val PALER = 0.14f

/** How much of the ground lies under a button that stands on a bare picture. */
private const val UNDER_SIGN = 0.66f

/** How much a pressed drop of glass swells. */
private const val SWOLLEN = 1.14f

/** The look of the glass around a page, or `null` where the app is drawn without it. */
val LocalGlass = staticCompositionLocalOf<GlassLook?> { null }

/** What lies behind the glass around here. */
val LocalBackdrop = staticCompositionLocalOf<Backdrop?> { null }

/**
 * How light the bare cover is that the glass around here stands on, or `null` where a page lies
 * behind it, whose ground the words read on already.
 */
val LocalBehind = staticCompositionLocalOf<Float?> { null }

/** How dark a cover may be behind dark words and how light behind light ones, and how far its parts
 * are taken to be from its mean. The desktop's `backstage.rs` has the same. */
private const val UNDER_DARK_WORDS = 0.7f
private const val UNDER_LIGHT_WORDS = 0.3f
private const val SPREAD = 0.3f
private const val THICKEST = 0.86f

/** How much of a pane's colour has to lie over a cover [light] light for the words on it to read. */
internal fun veil(dark: Boolean, light: Float): Float {
    val worst = if (dark) minOf(light + SPREAD, 1f) else maxOf(light - SPREAD, 0f)
    val short = if (dark) worst - UNDER_LIGHT_WORDS else UNDER_DARK_WORDS - worst
    val ground = if (dark) 0.08f else 0.95f
    return if (short > 0) minOf(short / kotlin.math.abs(ground - worst), THICKEST) else 0f
}

/** A picture of what is drawn under panes of glass, for them to blur and bend. */
class Backdrop(val layer: GraphicsLayer) {
    /** Where the picture's corner is on the screen. */
    var at by mutableStateOf(Offset.Zero)
}

@Composable
fun rememberBackdrop(): Backdrop {
    val layer = rememberGraphicsLayer()
    return remember(layer) { Backdrop(layer) }
}

/** Keeps what this draws in [backdrop] as well. No glass over that backdrop may be inside it. */
fun Modifier.behindGlass(backdrop: Backdrop): Modifier = this
    .onGloballyPositioned { backdrop.at = it.positionInRoot() }
    .drawWithContent {
        backdrop.layer.record { this@drawWithContent.drawContent() }
        drawLayer(backdrop.layer)
    }

/** The edge of thick glass, the same curve as the desktop's: a quarter circle that throws what is
 * behind it outward, reading towards the middle of the pane. */
private const val EDGE_SHADER = """
uniform shader content;
uniform float2 size;
uniform float radius;
uniform float width;
uniform float split;

const float THROW = 1.7;

float edge(float2 at) {
    float2 q = abs(at - size * 0.5) - size * 0.5 + radius;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - radius;
}

half4 main(float2 at) {
    float depth = edge(at);
    if (width < 1.0 || depth < -width) return content.eval(at);
    float2 slope = float2(
        edge(at + float2(1.0, 0.0)) - edge(at - float2(1.0, 0.0)),
        edge(at + float2(0.0, 1.0)) - edge(at - float2(0.0, 1.0))
    );
    float2 outward = slope / max(length(slope), 0.001);
    float fall = clamp(1.0 + depth / width, 0.0, 1.0);
    float2 thrown = outward * (1.0 - sqrt(1.0 - fall * fall)) * width * THROW;
    half4 middle = content.eval(at - thrown);
    if (split == 0.0) return middle;
    half red = content.eval(at - thrown * (1.0 - split)).r;
    half blue = content.eval(at - thrown * (1.0 + split)).b;
    return half4(red, middle.g, blue, middle.a);
}
"""

private const val SPLIT = 0.12f
private const val THROW = 1.7f

/** The blur of a pane [size] large, and its bent edge where the phone draws one. */
@RequiresApi(Build.VERSION_CODES.S)
private fun effect(size: Size, radius: Float, blur: Float, bend: Float, rainbow: Boolean): RenderEffect {
    val soft = RenderEffect.createBlurEffect(blur, blur, Shader.TileMode.CLAMP)
    val width = minOf(bend, size.minDimension * 0.5f / THROW)
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || width < 1f) return soft
    val shader = RuntimeShader(EDGE_SHADER).apply {
        setFloatUniform("size", size.width, size.height)
        setFloatUniform("radius", radius)
        setFloatUniform("width", width)
        setFloatUniform("split", if (rainbow) SPLIT else 0f)
    }
    return RenderEffect.createChainEffect(RenderEffect.createRuntimeShaderEffect(shader, "content"), soft)
}

/**
 * Makes this a pane of liquid glass rounded by [round] over the [LocalBackdrop]. It draws nothing
 * while the look is off. A [wordy] pane keeps more of its colour.
 */
@Composable
fun Modifier.glass(round: Dp, wordy: Boolean = false): Modifier {
    val look = LocalGlass.current ?: return this
    val backdrop = LocalBackdrop.current ?: return puddle(round)
    val layer = rememberGraphicsLayer()
    var at by remember { mutableStateOf(Offset.Zero) }
    val fill = paneColor(look, wordy)
    val dark = LocalSkin.current.dark
    val made = remember { Made() }
    return this
        .onGloballyPositioned { at = it.positionInRoot() }
        .drawBehind {
            val radius = minOf(round.toPx(), size.minDimension / 2)
            val pane = Path().apply { addRoundRect(RoundRect(Rect(Offset.Zero, size), CornerRadius(radius))) }
            if (GlassLook.BLURS) {
                val blur = look.blur.coerceAtLeast(1f).dp.toPx()
                val bend = BEND_WIDEST.toPx() * look.bend
                made.of(listOf(size, radius, blur, bend, look.rainbow)) {
                    layer.renderEffect = effect(size, radius, blur, bend, look.rainbow).asComposeRenderEffect()
                }
                layer.record {
                    val off = backdrop.at - at
                    translate(off.x, off.y) { drawLayer(backdrop.layer) }
                }
                clipPath(pane) { drawLayer(layer) }
            }
            drawPath(pane, fill)
            rim(radius, look, dark)
        }
}

/** Remembers what the last effect was made of, so one is only built when that changes. */
private class Made {
    private var from: Any? = null

    fun of(key: Any, make: () -> Unit) {
        if (key == from) return
        from = key
        make()
    }
}

@Composable
private fun paneColor(look: GlassLook, wordy: Boolean): Color {
    val film = MaterialTheme.colorScheme.surfaceContainerHigh
    val dark = LocalSkin.current.dark
    val tint = when (look.tint) {
        GlassTint.Clear -> null
        GlassTint.Cover -> LocalAccent.current
        else -> look.tint.color
    }
    val held = tint?.let { if (dark) lerp(it, Color.Black, 0.35f) else lerp(it, Color.White, 0.6f) }
    val mixed = held?.let { lerp(film, it, if (wordy) TINTED_WORDY else TINTED) } ?: film
    val behind = LocalBehind.current?.let { veil(dark, it) } ?: 0f
    return mixed.copy(alpha = if (GlassLook.BLURS) maxOf(look.fill(wordy) + if (dark) 0f else PALER, behind).coerceAtMost(1f) else SOLID)
}

/** The light that a pane's edge catches: bright above to the left, fainter on the far side. */
private fun DrawScope.rim(radius: Float, look: GlassLook, dark: Boolean) {
    val thick = 1.2.dp.toPx()
    val light = look.rim * if (dark) 0.8f else 1f
    val (warm, cold) = when (look.rainbow) {
        true -> Color(0xFFFFD9EC) to Color(0xFFC4ECFF)
        false -> Color.White to Color.White
    }
    val brush = Brush.linearGradient(
        0f to Color.White.copy(alpha = 0.85f * light),
        0.22f to cold.copy(alpha = 0.42f * light),
        0.5f to Color.White.copy(alpha = 0.12f * light),
        0.8f to warm.copy(alpha = 0.26f * light),
        1f to Color.White.copy(alpha = 0.46f * light),
        start = Offset(size.width * 0.3f, 0f),
        end = Offset(size.width * 0.7f, size.height),
    )
    drawRoundRect(
        brush,
        Offset(thick / 2, thick / 2),
        Size(size.width - thick, size.height - thick),
        CornerRadius((radius - thick / 2).coerceAtLeast(0f)),
        style = Stroke(thick),
    )
}

/**
 * A small pane that stands on another one, or on a page it cannot blur since it is part of it: a
 * little white and the light of the edge.
 */
@Composable
fun Modifier.puddle(round: Dp, chosen: Boolean = false): Modifier {
    val look = LocalGlass.current ?: return this
    val dark = LocalSkin.current.dark
    return drawBehind { puddle(Rect(Offset.Zero, size), round.toPx(), look, dark, chosen) }
}

private fun DrawScope.puddle(bounds: Rect, round: Float, look: GlassLook, dark: Boolean, chosen: Boolean) {
    val radius = minOf(round, bounds.width / 2, bounds.height / 2)
    val white = when {
        chosen -> if (dark) 0.22f else 0.86f
        else -> if (dark) 0.16f else 0.62f
    }
    translate(bounds.left, bounds.top) {
        drawRoundRect(Color.White.copy(alpha = white), Offset.Zero, bounds.size, CornerRadius(radius))
        inset(bounds) { rim(radius, look, dark) }
    }
}

/** Draws in a scope as large as [bounds]. */
private fun DrawScope.inset(bounds: Rect, draw: DrawScope.() -> Unit) {
    drawContext.size.let { whole ->
        drawContext.size = bounds.size
        draw()
        drawContext.size = whole
    }
}

/** Swells while [touch] is held, and springs back past its size. */
@Composable
fun Modifier.swelling(touch: MutableInteractionSource): Modifier {
    val held by touch.collectIsPressedAsState()
    val scale by animateFloatAsState(
        if (held) SWOLLEN else 1f,
        spring(if (held) 0.6f else 0.38f, Spring.StiffnessMediumLow),
        label = "swell",
    )
    return graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

/**
 * A round button of glass. [floats] says that nothing but the backdrop is under it, so it blurs
 * that itself. [bare] says that a picture may be right under it, so it keeps some of the ground for
 * its sign to stand out from. While the look is off it is a plain button.
 */
@Composable
fun GlassButton(
    @DrawableRes icon: Int,
    label: String,
    size: Dp,
    modifier: Modifier = Modifier,
    tint: Color = LocalContentColor.current,
    enabled: Boolean = true,
    floats: Boolean = false,
    bare: Boolean = false,
    onClick: () -> Unit,
) {
    if (LocalGlass.current == null) return GlyphButton(icon, label, modifier, tint, enabled, onClick)
    val touch = remember { MutableInteractionSource() }
    Box(
        modifier
            .size(size)
            .swelling(touch)
            .then(if (bare) Modifier.background(MaterialTheme.colorScheme.background.copy(alpha = UNDER_SIGN), CircleShape) else Modifier)
            .then(if (floats) Modifier.glass(size / 2) else Modifier.puddle(size / 2))
            .clip(CircleShape)
            .clickable(touch, ripple(), enabled, role = Role.Button, onClick = onClick),
        Alignment.Center,
    ) { Glyph(icon, label, tint = if (enabled) tint else tint.copy(alpha = 0.38f)) }
}

/**
 * A row in which a drop of glass glides to the [chosen] child, its front edge ahead of its back one.
 * Each child says which it is with [DropletScope.place]. No drop is drawn while the look is off or
 * nothing is chosen.
 */
@Composable
fun DropletRow(chosen: Int?, round: Dp, modifier: Modifier = Modifier, content: @Composable DropletScope.() -> Unit) {
    val look = LocalGlass.current
    val dark = LocalSkin.current.dark
    val places = remember { mutableStateMapOf<Int, Rect>() }
    val left = remember { Animatable(0f) }
    val right = remember { Animatable(0f) }
    var last by remember { mutableStateOf<Int?>(null) }
    val target = chosen?.let(places::get)
    LaunchedEffect(chosen, target) {
        if (target == null) {
            if (chosen == null) last = null
            return@LaunchedEffect
        }
        if (last == null || last == chosen) {
            left.snapTo(target.left)
            right.snapTo(target.right)
        } else {
            val ahead = spring<Float>(0.72f, 520f)
            val behind = spring<Float>(0.78f, 230f)
            val forward = target.left > left.value
            launch { left.animateTo(target.left, if (forward) behind else ahead) }
            launch { right.animateTo(target.right, if (forward) ahead else behind) }
        }
        last = chosen
    }
    Row(
        modifier.drawBehind {
            if (look == null || target == null || last == null) return@drawBehind
            puddle(Rect(left.value, target.top, right.value, target.bottom), round.toPx(), look, dark, true)
        },
        verticalAlignment = Alignment.CenterVertically,
    ) { DropletScope(this, places).content() }
}

class DropletScope(row: RowScope, private val places: MutableMap<Int, Rect>) : RowScope by row {
    /** Tells the row where its child [index] is. */
    fun Modifier.place(index: Int) = onPlaced { places[index] = it.boundsInParent() }
}
